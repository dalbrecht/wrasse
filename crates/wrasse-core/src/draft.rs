// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drafts: a report from the moment the trigger fires until the tester submits or discards it.
//!
//! [`Recorder`] owns the log buffer, the breadcrumb trail and the open drafts for one app.
//! [`Recorder::begin_report`] freezes the logs, breadcrumbs, state and platform at trigger
//! time, before the form opens, so what the tester does in the form never leaks into the
//! report. [`Recorder::submit`] adds the form, redacts everything, validates the result and
//! hands back a [`Submission`] for the upload queue.
//!
//! The core holds no global state: the platform facade (Phase 2) owns one `Recorder` and
//! supplies the clock, the report id and the app's state snapshot (shared-core tenet T3).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

use crate::buffers::{Breadcrumbs, Level, LogBuffer, LogLine, render_lines};
use crate::config::ActiveConfig;
use crate::report::{
    AttachmentKind, AttachmentRef, FeedbackReport, PlatformInfo, ReportContext, ReportError,
    Reporter, SCHEMA_VERSION, Severity, limits, validate_timestamp, validate_ulid,
};

/// Largest single attachment, in bytes (the server's default `max_attachment_mb`).
pub const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;
/// The route a report carries when the shell never announced a screen.
pub const UNKNOWN_ROUTE: &str = "unknown";

/// Names an open draft. Ids count up from 1 within one [`Recorder`] and are never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DraftId(pub u64);

/// What the shell knows at the moment the trigger fires.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trigger {
    /// RFC 3339 time from the shell's clock.
    pub now: String,
    /// A ULID minted by the shell, so a retry never creates a duplicate.
    pub id: String,
    /// The device, screen and appearance right now.
    pub platform: PlatformInfo,
    /// The app's state snapshot from its state provider; redacted before it leaves.
    #[serde(default)]
    pub state: Map<String, Value>,
    /// Feature flags in effect.
    #[serde(default)]
    pub feature_flags: BTreeMap<String, Value>,
}

/// What the tester entered in the form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormInput {
    /// One of the config's kinds.
    pub kind: String,
    /// How bad, for bugs.
    #[serde(default)]
    pub severity: Option<Severity>,
    /// The tester's note.
    #[serde(default)]
    pub note: String,
    /// Tags the tester picked.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Whether to send the log buffer (the per-report logs toggle).
    #[serde(default)]
    pub include_logs: bool,
}

/// An attachment's metadata and bytes, ready for the upload queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAttachment {
    /// The reference the report carries.
    pub reference: AttachmentRef,
    /// The bytes to upload.
    pub bytes: Vec<u8>,
}

/// A submitted, redacted and validated report with its attachments.
#[derive(Debug, Clone, PartialEq)]
pub struct Submission {
    /// The report, ready to send.
    pub report: FeedbackReport,
    /// Its attachments, in the report's order.
    pub attachments: Vec<PendingAttachment>,
}

/// Why a draft operation failed. Every message says what to do next.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DraftError {
    /// No open draft has this id: it was submitted, discarded or never begun.
    #[error("there is no open draft {0:?}; begin a new report")]
    UnknownDraft(DraftId),
    /// The trigger's id or time is not usable.
    #[error("the report could not begin: {0}")]
    Trigger(ReportError),
    /// The form chose a kind the config does not offer.
    #[error(
        "kind {kind:?} is not offered by this app; pick one of its kinds or add it to the config"
    )]
    KindNotOffered {
        /// The kind the form chose.
        kind: String,
    },
    /// The draft already holds the most attachments a report may carry.
    #[error(
        "a report carries at most {} attachments, one kept for logs; remove one before adding another",
        limits::ATTACHMENTS
    )]
    TooManyAttachments,
    /// The shell tried to attach logs itself. The recorder adds the logs at submit, after
    /// redaction and only when the tester agrees, so a logs attachment from outside would
    /// skip both.
    #[error("logs are attached by the recorder at submit; forward log lines with log_line instead")]
    ReservedAttachmentKind,
    /// The attachment is larger than [`MAX_ATTACHMENT_BYTES`].
    #[error(
        "the attachment is {actual} bytes, over the limit of {MAX_ATTACHMENT_BYTES}; send a smaller file"
    )]
    AttachmentTooLarge {
        /// Its size.
        actual: usize,
    },
    /// The attachment or the finished report breaks a schema rule.
    #[error(transparent)]
    Report(#[from] ReportError),
}

impl DraftError {
    /// A stable, language-neutral code for the error, used by the golden vectors.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownDraft(_) => "unknown_draft",
            Self::Trigger(_) => "invalid_trigger",
            Self::KindNotOffered { .. } => "kind_not_offered",
            Self::TooManyAttachments => "too_many_attachments",
            Self::ReservedAttachmentKind => "reserved_attachment_kind",
            Self::AttachmentTooLarge { .. } => "attachment_too_large",
            Self::Report(error) => error.code(),
        }
    }
}

#[derive(Debug)]
struct Draft {
    trigger: Trigger,
    route: String,
    breadcrumbs: Vec<String>,
    logs: Vec<LogLine>,
    attachments: Vec<PendingAttachment>,
}

/// One app's recorder: its config, log buffer, breadcrumbs and open drafts.
#[derive(Debug)]
pub struct Recorder {
    config: ActiveConfig,
    logs: LogBuffer,
    breadcrumbs: Breadcrumbs,
    drafts: BTreeMap<DraftId, Draft>,
    last_draft: u64,
}

impl Recorder {
    /// A recorder for an activated config, with empty buffers.
    #[must_use]
    pub fn new(config: ActiveConfig) -> Self {
        Self {
            config,
            logs: LogBuffer::new(),
            breadcrumbs: Breadcrumbs::new(),
            drafts: BTreeMap::new(),
            last_draft: 0,
        }
    }

    /// The config this recorder runs with.
    #[must_use]
    pub fn config(&self) -> &ActiveConfig {
        &self.config
    }

    /// Records a navigation (`screen_changed`).
    pub fn screen_changed(&mut self, route: &str) {
        self.breadcrumbs.push(route);
    }

    /// Forwards a log line (`log_line`).
    pub fn log_line(&mut self, level: Level, message: &str) {
        self.logs.push(level, message);
    }

    /// Opens a draft, freezing the logs, breadcrumbs, state and platform as they are now.
    ///
    /// # Errors
    /// [`DraftError::Trigger`] when the id is not a ULID or the time is not RFC 3339.
    pub fn begin_report(&mut self, trigger: Trigger) -> Result<DraftId, DraftError> {
        validate_ulid("id", &trigger.id).map_err(DraftError::Trigger)?;
        validate_timestamp("created_at", &trigger.now).map_err(DraftError::Trigger)?;
        self.last_draft += 1;
        let id = DraftId(self.last_draft);
        let draft = Draft {
            route: self
                .breadcrumbs
                .current()
                .unwrap_or(UNKNOWN_ROUTE)
                .to_owned(),
            breadcrumbs: self.breadcrumbs.snapshot(),
            logs: self.logs.snapshot(),
            attachments: Vec::new(),
            trigger,
        };
        self.drafts.insert(id, draft);
        Ok(id)
    }

    /// Adds an attachment (a screenshot, recording or file) to an open draft.
    ///
    /// # Errors
    /// [`DraftError::UnknownDraft`], [`DraftError::ReservedAttachmentKind`] for
    /// [`AttachmentKind::Logs`], [`DraftError::TooManyAttachments`],
    /// [`DraftError::AttachmentTooLarge`], or [`DraftError::Report`] for an empty attachment, a
    /// bad MIME type or `annotated` on anything but a screenshot.
    pub fn attach(
        &mut self,
        draft: DraftId,
        kind: AttachmentKind,
        mime: &str,
        bytes: Vec<u8>,
        annotated: Option<bool>,
    ) -> Result<(), DraftError> {
        let open = self
            .drafts
            .get_mut(&draft)
            .ok_or(DraftError::UnknownDraft(draft))?;
        if kind == AttachmentKind::Logs {
            return Err(DraftError::ReservedAttachmentKind);
        }
        // The logs attachment is added at submit, so it needs a free slot too.
        if open.attachments.len() + 1 >= limits::ATTACHMENTS {
            return Err(DraftError::TooManyAttachments);
        }
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            return Err(DraftError::AttachmentTooLarge {
                actual: bytes.len(),
            });
        }
        let reference = AttachmentRef {
            id: format!("att_{}", open.attachments.len() + 1),
            kind,
            mime: mime.to_owned(),
            bytes: bytes.len() as u64,
            annotated,
        };
        reference.validate()?;
        open.attachments
            .push(PendingAttachment { reference, bytes });
        Ok(())
    }

    /// Closes a draft without sending it. Discarding an unknown draft does nothing.
    pub fn discard(&mut self, draft: DraftId) {
        self.drafts.remove(&draft);
    }

    /// How many drafts are open.
    #[must_use]
    pub fn open_drafts(&self) -> usize {
        self.drafts.len()
    }

    /// Builds the report from a draft and the form, redacts it and the logs, validates it and
    /// closes the draft. On an error the draft stays open so the tester can fix the form.
    ///
    /// # Errors
    /// [`DraftError::UnknownDraft`], [`DraftError::KindNotOffered`], or [`DraftError::Report`]
    /// naming the field the finished report breaks.
    pub fn submit(&mut self, draft: DraftId, form: FormInput) -> Result<Submission, DraftError> {
        let submission = self.prepare(draft, form)?;
        self.drafts.remove(&draft);
        Ok(submission)
    }

    /// Builds the submission exactly as [`Recorder::submit`] does but leaves the draft open, for
    /// a shell that closes it with [`Recorder::discard`] only once the submission is durably
    /// queued, so a storage failure never loses what the tester wrote.
    ///
    /// # Errors
    /// The same as [`Recorder::submit`].
    pub fn prepare(&self, draft: DraftId, form: FormInput) -> Result<Submission, DraftError> {
        let open = self
            .drafts
            .get(&draft)
            .ok_or(DraftError::UnknownDraft(draft))?;
        if !self.config.allows_kind(&form.kind) {
            return Err(DraftError::KindNotOffered { kind: form.kind });
        }
        let redactor = &self.config.redactor;
        let mut attachments = open.attachments.clone();
        if form.include_logs && !open.logs.is_empty() {
            let redacted: Vec<LogLine> = open
                .logs
                .iter()
                .map(|line| LogLine {
                    level: line.level,
                    message: redactor.redact_text(&line.message),
                })
                .collect();
            let bytes = render_lines(&redacted).into_bytes();
            let reference = AttachmentRef {
                id: format!("att_{}", attachments.len() + 1),
                kind: AttachmentKind::Logs,
                mime: "text/plain; charset=utf-8".to_owned(),
                bytes: bytes.len() as u64,
                annotated: None,
            };
            attachments.push(PendingAttachment { reference, bytes });
        }
        let mut report = FeedbackReport {
            schema: SCHEMA_VERSION,
            id: open.trigger.id.clone(),
            created_at: open.trigger.now.clone(),
            kind: form.kind,
            severity: form.severity,
            note: form.note,
            tags: form.tags,
            app: self.config.config.app.clone(),
            platform: open.trigger.platform.clone(),
            context: ReportContext {
                route: open.route.clone(),
                breadcrumbs: open.breadcrumbs.clone(),
                state: open.trigger.state.clone(),
                feature_flags: open.trigger.feature_flags.clone(),
            },
            reporter: Reporter::default(),
            attachments: attachments
                .iter()
                .map(|attachment| attachment.reference.clone())
                .collect(),
        };
        redactor.redact_report(&mut report);
        report.validate()?;
        Ok(Submission {
            report,
            attachments,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WrasseConfig;

    fn recorder() -> Recorder {
        let json = include_str!("../../../conformance/config/valid/full.json");
        Recorder::new(WrasseConfig::from_json(json).unwrap().activate().unwrap())
    }

    fn trigger() -> Trigger {
        let report = FeedbackReport::from_json(include_str!(
            "../../../conformance/reports/valid/minimal.json"
        ))
        .unwrap();
        Trigger {
            now: report.created_at,
            id: report.id,
            platform: report.platform,
            state: Map::new(),
            feature_flags: BTreeMap::new(),
        }
    }

    fn form(kind: &str) -> FormInput {
        FormInput {
            kind: kind.to_owned(),
            severity: None,
            note: String::new(),
            tags: Vec::new(),
            include_logs: true,
        }
    }

    #[test]
    fn should_freeze_breadcrumbs_at_trigger_time() {
        let mut recorder = recorder();
        recorder.screen_changed("home");
        recorder.screen_changed("trip/abc");
        recorder.log_line(Level::Info, "before");
        let draft = recorder.begin_report(trigger()).unwrap();
        recorder.screen_changed("feedback/form");
        recorder.log_line(Level::Info, "after");
        let submission = recorder.submit(draft, form("bug")).unwrap();
        assert_eq!(submission.report.context.route, "trip/abc");
        assert_eq!(submission.report.context.breadcrumbs, ["home", "trip/abc"]);
        let logs = submission.attachments.last().unwrap();
        assert_eq!(String::from_utf8_lossy(&logs.bytes), "INFO before\n");
    }

    #[test]
    fn should_use_the_unknown_route_and_skip_empty_logs() {
        let mut recorder = recorder();
        let draft = recorder.begin_report(trigger()).unwrap();
        let submission = recorder.submit(draft, form("idea")).unwrap();
        assert_eq!(submission.report.context.route, UNKNOWN_ROUTE);
        assert_eq!(submission.attachments.len(), 0);
        assert_eq!(recorder.open_drafts(), 0);
    }

    #[test]
    fn should_prepare_the_same_submission_and_keep_the_draft_open() {
        let mut recorder = recorder();
        let draft = recorder.begin_report(trigger()).unwrap();
        let prepared = recorder.prepare(draft, form("bug")).unwrap();
        assert_eq!(recorder.open_drafts(), 1);
        assert_eq!(recorder.submit(draft, form("bug")).unwrap(), prepared);
        assert_eq!(recorder.open_drafts(), 0);
    }

    #[test]
    fn should_reject_a_kind_the_config_does_not_offer_and_keep_the_draft() {
        let mut recorder = recorder();
        let draft = recorder.begin_report(trigger()).unwrap();
        let error = recorder.submit(draft, form("question")).unwrap_err();
        assert_eq!(error.code(), "kind_not_offered");
        assert!(error.to_string().contains("add it to the config"));
        assert_eq!(recorder.open_drafts(), 1);
        assert!(recorder.config().allows_kind("perf"));
    }

    #[test]
    fn should_keep_the_draft_open_when_the_report_is_invalid() {
        let mut recorder = recorder();
        let draft = recorder.begin_report(trigger()).unwrap();
        let mut idea = form("idea");
        idea.severity = Some(Severity::Blocker);
        assert_eq!(
            recorder.submit(draft, idea).unwrap_err().code(),
            "severity_without_bug"
        );
        assert_eq!(recorder.open_drafts(), 1);
        recorder.discard(draft);
        assert_eq!(
            recorder.submit(draft, form("bug")).unwrap_err(),
            DraftError::UnknownDraft(draft)
        );
    }

    #[test]
    fn should_reject_a_trigger_without_a_ulid_or_time() {
        let mut recorder = recorder();
        let mut bad_id = trigger();
        bad_id.id = "not-a-ulid".to_owned();
        assert_eq!(
            recorder.begin_report(bad_id).unwrap_err().code(),
            "invalid_trigger"
        );
        let mut bad_time = trigger();
        bad_time.now = "yesterday".to_owned();
        let error = recorder.begin_report(bad_time).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("the report could not begin: created_at")
        );
    }

    #[test]
    fn should_bound_attachments() {
        let mut recorder = recorder();
        let draft = recorder.begin_report(trigger()).unwrap();
        assert_eq!(
            recorder
                .attach(DraftId(99), AttachmentKind::File, "a/b", vec![1], None)
                .unwrap_err()
                .code(),
            "unknown_draft"
        );
        let error = recorder.attach(
            draft,
            AttachmentKind::File,
            "a/b",
            vec![0; MAX_ATTACHMENT_BYTES + 1],
            None,
        );
        assert_eq!(error.unwrap_err().code(), "attachment_too_large");
        let error = recorder.attach(
            draft,
            AttachmentKind::File,
            "text/plain",
            vec![1],
            Some(true),
        );
        assert_eq!(error.unwrap_err().code(), "invalid");
        let error = recorder.attach(draft, AttachmentKind::Logs, "text/plain", vec![1], None);
        assert_eq!(error.unwrap_err().code(), "reserved_attachment_kind");
        for _ in 0..limits::ATTACHMENTS - 1 {
            recorder
                .attach(
                    draft,
                    AttachmentKind::File,
                    "application/pdf",
                    vec![1],
                    None,
                )
                .unwrap();
        }
        let error = recorder
            .attach(
                draft,
                AttachmentKind::File,
                "application/pdf",
                vec![1],
                None,
            )
            .unwrap_err();
        assert_eq!(error.code(), "too_many_attachments");
        assert!(error.to_string().contains("at most 10 attachments"));
        assert!(
            DraftError::AttachmentTooLarge { actual: 1 }
                .to_string()
                .contains("send a smaller file")
        );
    }
}
