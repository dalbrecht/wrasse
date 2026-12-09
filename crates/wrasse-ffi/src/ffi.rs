// SPDX-License-Identifier: MIT OR Apache-2.0
//! The exported boundary. A panic here would abort the host app, so `unwrap`, `expect`,
//! `panic!` and indexing are compile errors in this module (`clippy.toml`).
#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    unsafe_code
)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use wrasse_core::buffers::Level;
use wrasse_core::config::{ConfigError, WrasseConfig};
use wrasse_core::draft::{DraftError, DraftId, FormInput, Recorder, Trigger};
use wrasse_core::queue::{self, Dropped, FlushOutcome, QueueError, QueueStore};
use wrasse_core::report::{self, AttachmentKind};
use wrasse_runtime::{FileQueueStore, HttpTransport};

/// Why a call failed. `code` is the core's stable, language-neutral code (the golden vectors
/// use the same ones), and `reason` says what happened and what to do next; it is also the
/// error's message. (Not `message`: Kotlin's `Throwable` already has one.)
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum WrasseError {
    /// The config JSON was rejected; `field` names the dotted path at fault, when there is one.
    #[error("{reason}")]
    Config {
        /// Stable error code, such as `invalid` or `malformed`.
        code: String,
        /// The config field at fault.
        field: Option<String>,
        /// What is wrong and how to fix it.
        reason: String,
    },
    /// A draft call was rejected: an unknown draft, a bad trigger, attachment or form.
    #[error("{reason}")]
    Draft {
        /// Stable error code, such as `unknown_draft` or `kind_not_offered`.
        code: String,
        /// What is wrong and how to fix it.
        reason: String,
    },
    /// The offline queue's storage failed, or the shell passed a time that is not RFC 3339.
    #[error("{reason}")]
    Queue {
        /// `store` or `invalid_time`.
        code: String,
        /// What failed and what to do next.
        reason: String,
    },
}

impl From<ConfigError> for WrasseError {
    fn from(error: ConfigError) -> Self {
        Self::Config {
            code: error.code().to_owned(),
            field: error.field().map(str::to_owned),
            reason: error.to_string(),
        }
    }
}

impl From<DraftError> for WrasseError {
    fn from(error: DraftError) -> Self {
        Self::Draft {
            code: error.code().to_owned(),
            reason: error.to_string(),
        }
    }
}

impl From<QueueError> for WrasseError {
    fn from(error: QueueError) -> Self {
        let code = match error {
            QueueError::Store(_) => "store",
            QueueError::InvalidTime(_) => "invalid_time",
        };
        Self::Queue {
            code: code.to_owned(),
            reason: error.to_string(),
        }
    }
}

impl From<queue::StoreError> for WrasseError {
    fn from(error: queue::StoreError) -> Self {
        QueueError::Store(error).into()
    }
}

/// A log line's level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LogLevel {
    /// Very detailed tracing.
    Trace,
    /// Debugging detail.
    Debug,
    /// Normal operation.
    Info,
    /// Something unexpected that the app recovered from.
    Warn,
    /// A failure.
    Error,
}

impl From<LogLevel> for Level {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Trace => Self::Trace,
            LogLevel::Debug => Self::Debug,
            LogLevel::Info => Self::Info,
            LogLevel::Warn => Self::Warn,
            LogLevel::Error => Self::Error,
        }
    }
}

/// What a shell may attach. Logs are not here: the recorder attaches them at submit, after
/// redaction and only when the tester agrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AttachmentType {
    /// A screenshot, possibly marked up.
    Screenshot,
    /// A screen recording.
    Recording,
    /// Any other file.
    File,
}

impl From<AttachmentType> for AttachmentKind {
    fn from(kind: AttachmentType) -> Self {
        match kind {
            AttachmentType::Screenshot => Self::Screenshot,
            AttachmentType::Recording => Self::Recording,
            AttachmentType::File => Self::File,
        }
    }
}

/// How bad a bug is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Severity {
    /// The tester cannot continue.
    Blocker,
    /// Works, badly.
    Annoying,
    /// Looks wrong.
    Cosmetic,
}

impl From<Severity> for report::Severity {
    fn from(severity: Severity) -> Self {
        match severity {
            Severity::Blocker => Self::Blocker,
            Severity::Annoying => Self::Annoying,
            Severity::Cosmetic => Self::Cosmetic,
        }
    }
}

/// What the tester entered in the form.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReportForm {
    /// One of the config's kinds, such as `bug`.
    pub kind: String,
    /// How bad, for bugs.
    pub severity: Option<Severity>,
    /// The tester's note.
    pub note: String,
    /// Tags the tester picked.
    pub tags: Vec<String>,
    /// Whether to send the log buffer.
    pub include_logs: bool,
}

impl From<ReportForm> for FormInput {
    fn from(form: ReportForm) -> Self {
        Self {
            kind: form.kind,
            severity: form.severity.map(Into::into),
            note: form.note,
            tags: form.tags,
            include_logs: form.include_logs,
        }
    }
}

/// A report the queue gave up on.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DroppedReport {
    /// The report's id.
    pub id: String,
    /// `queue_full` or `rejected`.
    pub reason: String,
    /// Details for logs.
    pub detail: String,
}

impl From<Dropped> for DroppedReport {
    fn from(dropped: Dropped) -> Self {
        Self {
            id: dropped.id,
            reason: dropped.reason,
            detail: dropped.detail,
        }
    }
}

/// The result of [`Wrasse::submit`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SubmitResult {
    /// The queued report's id.
    pub report_id: String,
    /// Older reports dropped to make room (or this one, when it alone is over the cap).
    pub dropped: Vec<DroppedReport>,
}

/// The result of [`Wrasse::flush_queue`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FlushResult {
    /// Reports fully uploaded and removed from the queue.
    pub sent: Vec<String>,
    /// Reports the server rejected, removed from the queue.
    pub dropped: Vec<DroppedReport>,
    /// Reports still queued.
    pub remaining: u32,
    /// The earliest RFC 3339 time worth flushing again, when anything remains.
    pub retry_at: Option<String>,
}

impl From<FlushOutcome> for FlushResult {
    fn from(outcome: FlushOutcome) -> Self {
        Self {
            sent: outcome.sent,
            dropped: outcome.dropped.into_iter().map(Into::into).collect(),
            remaining: saturate(outcome.remaining),
            retry_at: outcome.retry_at,
        }
    }
}

#[derive(Debug)]
struct Uploads {
    store: FileQueueStore,
    transport: HttpTransport,
}

/// One app's Wrasse: the recorder (logs, breadcrumbs, open drafts) and the offline queue.
///
/// The recorder and the queue have separate locks, so a flush blocked on the network never
/// holds up `log_line` or a report being written.
#[derive(Debug, uniffi::Object)]
pub struct Wrasse {
    recorder: Mutex<Recorder>,
    uploads: Mutex<Uploads>,
}

#[uniffi::export]
impl Wrasse {
    /// Checks the config JSON (`WrasseConfig`) and opens the offline queue in its `queue_dir`.
    ///
    /// # Errors
    /// [`WrasseError::Config`] naming the field at fault, or [`WrasseError::Queue`] when the
    /// queue directory cannot be created or read.
    #[uniffi::constructor]
    pub fn new(config_json: &str) -> Result<Arc<Self>, WrasseError> {
        let active = WrasseConfig::from_json(config_json)?.activate()?;
        let store = FileQueueStore::open(&active.config.queue_dir)?;
        let transport = HttpTransport::from_config(&active.config);
        Ok(Arc::new(Self {
            recorder: Mutex::new(Recorder::new(active)),
            uploads: Mutex::new(Uploads { store, transport }),
        }))
    }

    /// Records a navigation; the last 20 routes travel with the next report.
    pub fn screen_changed(&self, route: &str) {
        lock(&self.recorder).screen_changed(route);
    }

    /// Adds a line to the log buffer (the last 500 lines or 256 KB are kept).
    pub fn log_line(&self, level: LogLevel, message: &str) {
        lock(&self.recorder).log_line(level.into(), message);
    }

    /// Opens a draft at the moment the trigger fires, freezing logs, breadcrumbs and state.
    /// `trigger_json` is a `Trigger`: the shell's time and a fresh ULID, the platform, and the
    /// app's state snapshot and feature flags. Returns the draft's id.
    ///
    /// # Errors
    /// [`WrasseError::Draft`] with code `invalid_trigger` when the JSON, the id or the time is
    /// not usable.
    pub fn begin_report(&self, trigger_json: &str) -> Result<u64, WrasseError> {
        let trigger: Trigger =
            serde_json::from_str(trigger_json).map_err(|error| WrasseError::Draft {
                code: "invalid_trigger".to_owned(),
                reason: format!(
                    "the trigger is not valid ({error}); compare it with Trigger in the docs"
                ),
            })?;
        Ok(lock(&self.recorder).begin_report(trigger)?.0)
    }

    /// Adds a screenshot, recording or file to an open draft.
    ///
    /// # Errors
    /// [`WrasseError::Draft`] for an unknown draft, too many or too large attachments, an
    /// empty attachment, a bad MIME type, or `annotated` on anything but a screenshot.
    pub fn attach(
        &self,
        draft: u64,
        kind: AttachmentType,
        mime: &str,
        bytes: Vec<u8>,
        annotated: Option<bool>,
    ) -> Result<(), WrasseError> {
        Ok(lock(&self.recorder).attach(DraftId(draft), kind.into(), mime, bytes, annotated)?)
    }

    /// Closes a draft without sending it. Discarding an unknown draft does nothing.
    pub fn discard(&self, draft: u64) {
        lock(&self.recorder).discard(DraftId(draft));
    }

    /// Builds, redacts and validates the report, and puts it in the offline queue. Nothing is
    /// sent until [`Wrasse::flush_queue`]. On an error the draft stays open.
    ///
    /// # Errors
    /// [`WrasseError::Draft`] for an unknown draft or a form the config does not allow, or
    /// [`WrasseError::Queue`] when the queue's storage fails.
    pub fn submit(&self, draft: u64, form: ReportForm) -> Result<SubmitResult, WrasseError> {
        let submission = lock(&self.recorder).submit(DraftId(draft), form.into())?;
        let report_id = submission.report.id.clone();
        let dropped = queue::enqueue(&mut lock(&self.uploads).store, submission)?;
        Ok(SubmitResult {
            report_id,
            dropped: dropped.into_iter().map(Into::into).collect(),
        })
    }

    /// Uploads every queued report that is due at `now` (RFC 3339 from the shell's clock).
    /// Blocks on the network: call it from a background thread.
    ///
    /// # Errors
    /// [`WrasseError::Queue`] for a time that is not RFC 3339 or a storage failure. A server
    /// that is down or rejects a report is not an error: see the result.
    pub fn flush_queue(&self, now: &str) -> Result<FlushResult, WrasseError> {
        let mut uploads = lock(&self.uploads);
        let Uploads { store, transport } = &mut *uploads;
        Ok(queue::flush(store, transport, now)?.into())
    }

    /// How many reports wait in the offline queue.
    ///
    /// # Errors
    /// [`WrasseError::Queue`] when the queue's storage cannot be read.
    pub fn queue_len(&self) -> Result<u32, WrasseError> {
        Ok(saturate(lock(&self.uploads).store.entries()?.len()))
    }
}

/// Locks even after a panic elsewhere poisoned the mutex: the guarded state is only changed
/// through methods that leave it consistent, and refusing every later call would turn one
/// panic into a dead feedback button.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn saturate(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}
