// SPDX-License-Identifier: MIT OR Apache-2.0
//! The web facade's logic in plain Rust, so it is tested natively: JSON and string inputs in,
//! typed [`FacadeError`]s out. `wasm.rs` only maps these types to JavaScript.
//!
//! The queue and transport are not here. On native shells they are blocking ports
//! (`wrasse-runtime`); on the web, `IndexedDB` and `fetch` are asynchronous, so the web package
//! stores what [`Facade::prepare`] returns and drives the upload itself (issue #22).

use wrasse_core::buffers::Level;
use wrasse_core::config::{ConfigError, WrasseConfig};
use wrasse_core::draft::{DraftError, DraftId, FormInput, Recorder, Submission, Trigger};
use wrasse_core::report::AttachmentKind;

/// Which part of the facade rejected a call; the JavaScript error's `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The config JSON.
    Config,
    /// A draft, trigger, attachment or form.
    Draft,
}

impl ErrorKind {
    /// The lowercase name JavaScript sees.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Config => "config",
            Self::Draft => "draft",
        }
    }
}

/// Why a call failed: the same stable codes as the native facade and the golden vectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeError {
    /// Which part rejected the call.
    pub kind: ErrorKind,
    /// Stable code, such as `invalid` or `unknown_draft`.
    pub code: String,
    /// The config field at fault, for config errors that name one.
    pub field: Option<String>,
    /// What is wrong and what to do next.
    pub reason: String,
}

impl From<ConfigError> for FacadeError {
    fn from(error: ConfigError) -> Self {
        Self {
            kind: ErrorKind::Config,
            code: error.code().to_owned(),
            field: error.field().map(str::to_owned),
            reason: error.to_string(),
        }
    }
}

impl From<DraftError> for FacadeError {
    fn from(error: DraftError) -> Self {
        draft_error(error.code(), error.to_string())
    }
}

fn draft_error(code: &str, reason: String) -> FacadeError {
    FacadeError {
        kind: ErrorKind::Draft,
        code: code.to_owned(),
        field: None,
        reason,
    }
}

/// One attachment of a prepared report, ready for the web queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedAttachment {
    /// The id the report's `attachments[]` uses.
    pub id: String,
    /// The bytes to upload.
    pub bytes: Vec<u8>,
}

/// A redacted, validated report and its attachments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// The report's id (a ULID).
    pub report_id: String,
    /// The report as JSON, ready to send.
    pub report_json: String,
    /// Its attachments, in the report's order.
    pub attachments: Vec<PreparedAttachment>,
}

impl From<Submission> for Prepared {
    fn from(submission: Submission) -> Self {
        Self {
            report_id: submission.report.id.clone(),
            report_json: submission.report.to_json(),
            attachments: submission
                .attachments
                .into_iter()
                .map(|attachment| PreparedAttachment {
                    id: attachment.reference.id,
                    bytes: attachment.bytes,
                })
                .collect(),
        }
    }
}

/// One web app's recorder: logs, breadcrumbs and open drafts.
#[derive(Debug)]
pub struct Facade {
    recorder: Recorder,
}

impl Facade {
    /// Checks the config JSON (`WrasseConfig`). The web package passes a `queue_dir` naming its
    /// `IndexedDB` database; the core never opens it.
    ///
    /// # Errors
    /// A config error naming the field at fault.
    pub fn new(config_json: &str) -> Result<Self, FacadeError> {
        let active = WrasseConfig::from_json(config_json)?.activate()?;
        Ok(Self {
            recorder: Recorder::new(active),
        })
    }

    /// Records a navigation; the last 20 routes travel with the next report.
    pub fn screen_changed(&mut self, route: &str) {
        self.recorder.screen_changed(route);
    }

    /// Adds a line to the log buffer. `level` is `trace`, `debug`, `info`, `warn` or `error`.
    ///
    /// # Errors
    /// `invalid_level` for any other level; the line is not recorded.
    pub fn log_line(&mut self, level: &str, message: &str) -> Result<(), FacadeError> {
        let level = match level {
            "trace" => Level::Trace,
            "debug" => Level::Debug,
            "info" => Level::Info,
            "warn" => Level::Warn,
            "error" => Level::Error,
            other => {
                return Err(draft_error(
                    "invalid_level",
                    format!("{other:?} is not a log level; use trace, debug, info, warn or error"),
                ));
            }
        };
        self.recorder.log_line(level, message);
        Ok(())
    }

    /// Opens a draft as the trigger fires, freezing logs, breadcrumbs and state.
    ///
    /// # Errors
    /// `invalid_trigger` when the JSON, the id or the time is not usable.
    pub fn begin_report(&mut self, trigger_json: &str) -> Result<u64, FacadeError> {
        let trigger: Trigger = serde_json::from_str(trigger_json).map_err(|error| {
            draft_error(
                "invalid_trigger",
                format!("the trigger is not valid ({error}); compare it with Trigger in the docs"),
            )
        })?;
        Ok(self.recorder.begin_report(trigger)?.0)
    }

    /// Adds a `screenshot`, `recording` or `file` to an open draft.
    ///
    /// # Errors
    /// `invalid_attachment_type` for any other type, or the core's draft errors: an unknown
    /// draft, too many or too large attachments, an empty one, a bad MIME type, or `annotated`
    /// on anything but a screenshot.
    pub fn attach(
        &mut self,
        draft: u64,
        kind: &str,
        mime: &str,
        bytes: Vec<u8>,
        annotated: Option<bool>,
    ) -> Result<(), FacadeError> {
        let kind = match kind {
            "screenshot" => AttachmentKind::Screenshot,
            "recording" => AttachmentKind::Recording,
            "file" => AttachmentKind::File,
            // Named so the core refuses it with the same `reserved_attachment_kind` as on every
            // other platform (the golden draft trace checks).
            "logs" => AttachmentKind::Logs,
            other => {
                return Err(draft_error(
                    "invalid_attachment_type",
                    format!("{other:?} cannot be attached; use screenshot, recording or file"),
                ));
            }
        };
        Ok(self
            .recorder
            .attach(DraftId(draft), kind, mime, bytes, annotated)?)
    }

    /// Closes a draft without sending it. Discarding an unknown draft does nothing.
    pub fn discard(&mut self, draft: u64) {
        self.recorder.discard(DraftId(draft));
    }

    /// How many drafts are open.
    #[must_use]
    pub fn open_drafts(&self) -> usize {
        self.recorder.open_drafts()
    }

    /// Builds, redacts and validates the report and leaves the draft open: the web package
    /// discards it once the report is safely in `IndexedDB`, so a storage failure never loses
    /// what the tester wrote. `form_json` is a `FormInput`.
    ///
    /// # Errors
    /// `invalid_form` when the JSON is not a form, or the core's draft errors: an unknown draft,
    /// a kind the config does not offer, or a finished report that breaks the schema.
    pub fn prepare(&self, draft: u64, form_json: &str) -> Result<Prepared, FacadeError> {
        let form: FormInput = serde_json::from_str(form_json).map_err(|error| {
            draft_error(
                "invalid_form",
                format!("the form is not valid ({error}); compare it with FormInput in the docs"),
            )
        })?;
        Ok(self.recorder.prepare(DraftId(draft), form)?.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"{
        "endpoint": "https://wrasse.example.com",
        "app": {"id": "com.example.app", "version": "1.0", "build": "1", "commit": "abc1234", "channel": "web-preview"},
        "queue_dir": "indexeddb:wrasse"
    }"#;

    fn trigger(id: &str) -> String {
        serde_json::json!({
            "now": "2026-12-09T10:00:00Z",
            "id": id,
            "platform": {
                "os": "web",
                "os_version": "Chrome 140",
                "device": "desktop",
                "locale": "en-US",
                "screen": { "w": 1440, "h": 900, "scale": 2.0, "orientation": "landscape" },
                "theme": "dark"
            }
        })
        .to_string()
    }

    const REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0001";
    const FORM: &str = r#"{"kind": "bug", "severity": "annoying", "note": "write to me@example.com", "include_logs": true}"#;

    fn facade() -> Facade {
        Facade::new(CONFIG).unwrap()
    }

    #[test]
    fn should_prepare_a_redacted_report_with_its_attachments_and_keep_the_draft_open() {
        let mut facade = facade();
        facade.screen_changed("/checkout");
        facade.log_line("info", "paid").unwrap();
        let draft = facade.begin_report(&trigger(REPORT_ID)).unwrap();
        facade
            .attach(draft, "screenshot", "image/png", vec![1, 2, 3], Some(true))
            .unwrap();

        let prepared = facade.prepare(draft, FORM).unwrap();

        assert_eq!(prepared.report_id, REPORT_ID);
        let report: serde_json::Value = serde_json::from_str(&prepared.report_json).unwrap();
        assert_eq!(report["id"], REPORT_ID);
        assert_eq!(report["context"]["route"], "/checkout");
        assert!(!prepared.report_json.contains("me@example.com"));
        let ids: Vec<&str> = prepared.attachments.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["att_1", "att_2"]);
        assert_eq!(prepared.attachments[0].bytes, [1, 2, 3]);
        assert_eq!(facade.open_drafts(), 1);
        facade.discard(draft);
        assert_eq!(facade.open_drafts(), 0);
    }

    #[test]
    fn should_attach_recordings_and_files() {
        let mut facade = facade();
        let draft = facade.begin_report(&trigger(REPORT_ID)).unwrap();
        facade
            .attach(draft, "recording", "video/mp4", vec![1], None)
            .unwrap();
        facade
            .attach(draft, "file", "text/plain", vec![2], None)
            .unwrap();
        let prepared = facade.prepare(draft, r#"{"kind": "idea"}"#).unwrap();
        assert_eq!(prepared.attachments.len(), 2);
    }

    #[test]
    fn should_accept_every_log_level() {
        let mut facade = facade();
        for level in ["trace", "debug", "info", "warn", "error"] {
            facade.log_line(level, "line").unwrap();
        }
    }

    #[test]
    fn should_name_the_config_field_at_fault() {
        let error = Facade::new(&CONFIG.replace("https://", "ftp://")).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Config);
        assert_eq!(error.kind.as_str(), "config");
        assert_eq!(error.code, "invalid");
        assert_eq!(error.field.as_deref(), Some("endpoint"));
    }

    #[test]
    fn should_reject_an_unknown_log_level_with_the_levels_it_takes() {
        let error = facade().log_line("fatal", "boom").unwrap_err();
        assert_eq!(error.kind.as_str(), "draft");
        assert_eq!(error.code, "invalid_level");
        assert!(error.reason.contains("trace, debug, info, warn or error"));
    }

    #[test]
    fn should_reject_a_trigger_that_is_not_json() {
        let error = facade().begin_report("{").unwrap_err();
        assert_eq!(error.code, "invalid_trigger");
    }

    #[test]
    fn should_reject_a_trigger_the_core_refuses() {
        let error = facade().begin_report(&trigger("not-a-ulid")).unwrap_err();
        assert_eq!(error.code, "invalid_trigger");
    }

    #[test]
    fn should_reject_attaching_logs_or_an_unknown_type() {
        let mut facade = facade();
        let draft = facade.begin_report(&trigger(REPORT_ID)).unwrap();
        let error = facade
            .attach(draft, "logs", "text/plain", vec![1], None)
            .unwrap_err();
        assert_eq!(error.code, "reserved_attachment_kind");
        let error = facade
            .attach(draft, "video", "video/mp4", vec![1], None)
            .unwrap_err();
        assert_eq!(error.code, "invalid_attachment_type");
        let error = facade
            .attach(draft + 1, "file", "text/plain", vec![1], None)
            .unwrap_err();
        assert_eq!(error.code, "unknown_draft");
    }

    #[test]
    fn should_reject_a_form_that_is_not_json_or_not_offered() {
        let mut facade = facade();
        let draft = facade.begin_report(&trigger(REPORT_ID)).unwrap();
        assert_eq!(
            facade.prepare(draft, "[]").unwrap_err().code,
            "invalid_form"
        );
        assert_eq!(
            facade
                .prepare(draft, r#"{"kind": "rant"}"#)
                .unwrap_err()
                .code,
            "kind_not_offered"
        );
    }
}
