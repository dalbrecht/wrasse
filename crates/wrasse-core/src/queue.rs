// SPDX-License-Identifier: MIT OR Apache-2.0
//! The offline upload queue's policy, as a state machine over two ports.
//!
//! [`QueueStore`] keeps entries and attachment bytes (a file-backed store in `wrasse-runtime`,
//! `IndexedDB` on web, [`MemoryQueueStore`] in tests); [`Transport`] talks to the ingest API
//! (native HTTP, `fetch`, or a fake). This module decides what to send, in what order, when to
//! retry and what to drop, and touches neither disk nor network itself.
//!
//! An upload has two steps: `POST /v1/reports` creates the report, then one
//! `PUT /v1/reports/{id}/attachments/{att_id}` per attachment. The entry remembers which steps
//! finished, so a retry resumes where it stopped instead of starting over. Both steps are
//! idempotent on the server, so repeating one after a lost response is safe.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::draft::Submission;
use crate::report::{AttachmentRef, FeedbackReport};

/// Most reports the queue keeps; the oldest is dropped first (spec).
pub const MAX_QUEUED_REPORTS: usize = 50;
/// Most bytes the queue keeps, report JSON and attachments together (spec).
pub const MAX_QUEUED_BYTES: u64 = 100 * 1024 * 1024;
/// Waits before each retry, in seconds; the last repeats. No jitter: the core has no
/// randomness, and one device's retries do not synchronise with others'.
pub const BACKOFF_SECONDS: [i64; 7] = [30, 60, 120, 300, 900, 1_800, 3_600];
/// Longest `Retry-After` honoured, in seconds, so a bad header cannot park the queue for days.
pub const MAX_RETRY_AFTER_SECONDS: i64 = 6 * 3_600;

/// Where an entry's upload stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum UploadState {
    /// The report has not been created on the server yet.
    Pending,
    /// The server has the report; these attachment ids are uploaded too.
    Created {
        /// Attachment ids the server confirmed.
        uploaded: Vec<String>,
    },
}

/// One queued report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueEntry {
    /// Order of arrival; the oldest entry has the smallest.
    pub sequence: u64,
    /// The redacted, validated report.
    pub report: FeedbackReport,
    /// Report JSON plus attachment bytes, for the queue's byte cap.
    pub bytes: u64,
    /// How far the upload got.
    pub state: UploadState,
    /// Failed attempts so far.
    pub attempts: u32,
    /// RFC 3339 time before which the entry is not retried; `None` means now.
    pub not_before: Option<String>,
    /// The last failure, kept so it can be shown and logged.
    pub last_error: Option<String>,
}

impl QueueEntry {
    /// The report's id, which names the entry in the store.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.report.id
    }
}

/// A store failure, with the store's own description of the cause.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("the upload queue's storage failed ({0}); check free space and permissions, then retry")]
pub struct StoreError(pub String);

/// Persistence for queue entries and attachment bytes. Implementations write atomically: an
/// entry is either fully stored or absent.
pub trait QueueStore {
    /// Every entry, in any order.
    ///
    /// # Errors
    /// [`StoreError`] when the store cannot be read.
    fn entries(&self) -> Result<Vec<QueueEntry>, StoreError>;
    /// Stores a new entry with its attachment bytes, or replaces an entry's metadata when
    /// `attachments` is empty.
    ///
    /// # Errors
    /// [`StoreError`] when the entry cannot be written.
    fn put(
        &mut self,
        entry: &QueueEntry,
        attachments: &[(String, Vec<u8>)],
    ) -> Result<(), StoreError>;
    /// One attachment's bytes.
    ///
    /// # Errors
    /// [`StoreError`] when they cannot be read.
    fn attachment(&self, report_id: &str, attachment_id: &str) -> Result<Vec<u8>, StoreError>;
    /// Removes an entry and its attachments. Removing an absent entry succeeds.
    ///
    /// # Errors
    /// [`StoreError`] when it cannot be removed.
    fn remove(&mut self, report_id: &str) -> Result<(), StoreError>;
    /// The RFC 3339 time before which no entry is sent, set when the server was unavailable
    /// or rate-limiting, so the cooldown outlives one flush and an app restart.
    ///
    /// # Errors
    /// [`StoreError`] when the store cannot be read.
    fn halted_until(&self) -> Result<Option<String>, StoreError>;
    /// Stores or clears the queue-wide cooldown.
    ///
    /// # Errors
    /// [`StoreError`] when it cannot be written.
    fn set_halted_until(&mut self, until: Option<&str>) -> Result<(), StoreError>;
}

/// How the ingest API answered a failed request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TransportError {
    /// No answer, a timeout or a 5xx: try again later.
    Unavailable {
        /// What happened.
        message: String,
    },
    /// `429`: try again after the server's `Retry-After`, when it sent one.
    RateLimited {
        /// `Retry-After`, in seconds.
        retry_after_seconds: Option<i64>,
    },
    /// `401` or `403`: the tester token is missing, wrong or revoked. Kept and retried with
    /// backoff, since a new token may arrive.
    Unauthorized {
        /// The server's error message.
        message: String,
    },
    /// Any other `4xx`, including `413`: the server will never accept this report as it is.
    Rejected {
        /// The HTTP status.
        status: u16,
        /// The server's error code.
        code: String,
        /// The server's error message.
        message: String,
    },
}

impl TransportError {
    fn describe(&self) -> String {
        match self {
            Self::Unavailable { message } => format!("server unavailable: {message}"),
            Self::RateLimited { .. } => "rate limited by the server".to_owned(),
            Self::Unauthorized { message } => format!("tester token refused: {message}"),
            Self::Rejected {
                status,
                code,
                message,
            } => format!("rejected with {status} {code}: {message}"),
        }
    }
}

/// What `PUT .../attachments/{att_id}` reported on success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentOutcome {
    /// The server stored the bytes.
    Stored,
    /// The server already has the whole report (a retry after a lost response, or a report
    /// already reduced): nothing more to send.
    ReportComplete,
}

/// The ingest API, as the queue needs it.
pub trait Transport {
    /// `POST /v1/reports`. `201` and `200` (same id again) both succeed.
    ///
    /// # Errors
    /// [`TransportError`] describing the failure.
    fn create_report(&mut self, report_json: &str) -> Result<(), TransportError>;
    /// `PUT /v1/reports/{report_id}/attachments/{attachment_id}`.
    ///
    /// # Errors
    /// [`TransportError`] describing the failure.
    fn upload_attachment(
        &mut self,
        report_id: &str,
        attachment: &AttachmentRef,
        bytes: &[u8],
    ) -> Result<AttachmentOutcome, TransportError>;
}

/// Why a queue operation failed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum QueueError {
    /// The store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A time passed in by the shell is not RFC 3339.
    #[error(
        "{0:?} is not an RFC 3339 time; pass the shell clock's time, such as 2026-12-08T23:41:07Z"
    )]
    InvalidTime(String),
}

/// A report the queue gave up on, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dropped {
    /// The report's id.
    pub id: String,
    /// Why: `queue_full` or `rejected`.
    pub reason: String,
    /// Details for logs.
    pub detail: String,
}

/// The result of one [`flush`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlushOutcome {
    /// Reports fully uploaded and removed from the queue.
    pub sent: Vec<String>,
    /// Reports the server rejected, removed from the queue.
    pub dropped: Vec<Dropped>,
    /// Reports still queued.
    pub remaining: usize,
    /// The earliest RFC 3339 time worth flushing again, when anything remains.
    pub retry_at: Option<String>,
}

/// Adds a submission to the queue, then drops the oldest entries until the queue holds at
/// most [`MAX_QUEUED_REPORTS`] reports and [`MAX_QUEUED_BYTES`] bytes. Returns what it dropped.
/// A submission larger than the whole byte cap is dropped at once.
///
/// # Errors
/// [`QueueError::Store`] when the store fails.
pub fn enqueue(
    store: &mut dyn QueueStore,
    submission: Submission,
) -> Result<Vec<Dropped>, QueueError> {
    let mut entries = store.entries()?;
    let report_json = submission.report.to_json();
    let bytes = report_json.len() as u64
        + submission
            .attachments
            .iter()
            .map(|pending| pending.reference.bytes)
            .sum::<u64>();
    let entry = QueueEntry {
        sequence: entries
            .iter()
            .map(|entry| entry.sequence)
            .max()
            .map_or(1, |last| last + 1),
        report: submission.report,
        bytes,
        state: UploadState::Pending,
        attempts: 0,
        not_before: None,
        last_error: None,
    };
    if entries.iter().any(|existing| existing.id() == entry.id()) {
        // Submitting the same report twice is a retry, not a new report.
        return Ok(Vec::new());
    }
    if entry.bytes > MAX_QUEUED_BYTES {
        // Too big to ever fit: drop it rather than evicting every older report for nothing.
        return Ok(vec![queue_full(entry.id())]);
    }
    let attachments: Vec<(String, Vec<u8>)> = submission
        .attachments
        .into_iter()
        .map(|pending| (pending.reference.id, pending.bytes))
        .collect();
    store.put(&entry, &attachments)?;
    entries.push(entry);
    entries.sort_by_key(|entry| entry.sequence);
    let mut dropped = Vec::new();
    let mut total: u64 = entries.iter().map(|entry| entry.bytes).sum();
    let mut count = entries.len();
    for oldest in &entries {
        if count <= MAX_QUEUED_REPORTS && total <= MAX_QUEUED_BYTES {
            break;
        }
        store.remove(oldest.id())?;
        count -= 1;
        total -= oldest.bytes;
        dropped.push(queue_full(oldest.id()));
    }
    Ok(dropped)
}

fn queue_full(id: &str) -> Dropped {
    Dropped {
        id: id.to_owned(),
        reason: "queue_full".to_owned(),
        detail: format!(
            "the queue keeps at most {MAX_QUEUED_REPORTS} reports and {MAX_QUEUED_BYTES} bytes"
        ),
    }
}

/// Sends every entry that is due at `now`, oldest first, resuming each where it stopped.
/// A rate limit or an unreachable server stops the flush, since the next entry would fail the
/// same way; a rejected report is dropped and the flush goes on.
///
/// # Errors
/// [`QueueError::InvalidTime`] for a bad `now`, or [`QueueError::Store`] when the store fails.
pub fn flush(
    store: &mut dyn QueueStore,
    transport: &mut dyn Transport,
    now: &str,
) -> Result<FlushOutcome, QueueError> {
    let now_time = parse_time(now)?;
    let mut entries = store.entries()?;
    entries.sort_by_key(|entry| entry.sequence);
    let mut outcome = FlushOutcome::default();
    // A cooldown from an earlier flush still holds every entry, new ones included.
    let stored_halt = match store.halted_until()? {
        Some(text) => Some(parse_time(&text)?),
        None => None,
    };
    let mut halted_until = stored_halt.filter(|until| *until > now_time);
    if stored_halt.is_some() && halted_until.is_none() {
        store.set_halted_until(None)?;
    }
    for mut entry in entries {
        if halted_until.is_some() || !is_due(&entry, now_time) {
            continue;
        }
        match send(store, transport, &mut entry)? {
            Step::Done => {
                store.remove(entry.id())?;
                outcome.sent.push(entry.report.id);
            }
            Step::Failed(error @ TransportError::Rejected { .. }) => {
                store.remove(entry.id())?;
                outcome.dropped.push(Dropped {
                    id: entry.report.id,
                    reason: "rejected".to_owned(),
                    detail: error.describe(),
                });
            }
            Step::Failed(error) => {
                let halts = matches!(
                    error,
                    TransportError::Unavailable { .. } | TransportError::RateLimited { .. }
                );
                let retry_after = match error {
                    TransportError::RateLimited {
                        retry_after_seconds,
                    } => retry_after_seconds,
                    _ => None,
                };
                schedule_retry(store, &mut entry, now_time, retry_after, error.describe())?;
                if halts {
                    let until = due_time(&entry, now_time);
                    store.set_halted_until(Some(&until.to_string()))?;
                    halted_until = Some(until);
                }
            }
            Step::Unreadable(error) => {
                schedule_retry(store, &mut entry, now_time, None, error.to_string())?;
            }
        }
    }
    // Read back rather than counting this flush's own entries: a shell may queue reports while
    // a flush waits on the network, and those must be counted and scheduled too.
    (outcome.remaining, outcome.retry_at) = pending(store, now)?;
    Ok(outcome)
}

/// How many reports wait in the store and the earliest RFC 3339 time worth flushing again, as of
/// `now`: each entry's own backoff, but never before a queue-wide cooldown ends. `None` when the
/// queue is empty.
///
/// # Errors
/// [`QueueError::InvalidTime`] for a bad `now` or stored cooldown, or [`QueueError::Store`].
pub fn pending(store: &dyn QueueStore, now: &str) -> Result<(usize, Option<String>), QueueError> {
    let now_time = parse_time(now)?;
    let entries = store.entries()?;
    // Entries wait for a server that is down or limiting to recover.
    let floor = match store.halted_until()? {
        Some(text) => parse_time(&text)?.max(now_time),
        None => now_time,
    };
    let retry_at = entries
        .iter()
        .map(|entry| due_time(entry, now_time).max(floor))
        .min()
        .map(|time| time.to_string());
    Ok((entries.len(), retry_at))
}

enum Step {
    Done,
    Failed(TransportError),
    /// The store could not read an attachment: retried later without halting the flush, so
    /// one damaged entry cannot block the others.
    Unreadable(StoreError),
}

fn send(
    store: &mut dyn QueueStore,
    transport: &mut dyn Transport,
    entry: &mut QueueEntry,
) -> Result<Step, QueueError> {
    let mut uploaded = match &entry.state {
        UploadState::Created { uploaded } => uploaded.clone(),
        UploadState::Pending => {
            if let Err(error) = transport.create_report(&entry.report.to_json()) {
                return Ok(Step::Failed(error));
            }
            entry.state = UploadState::Created {
                uploaded: Vec::new(),
            };
            store.put(entry, &[])?;
            Vec::new()
        }
    };
    let report_id = entry.report.id.clone();
    for attachment in entry.report.attachments.clone() {
        if uploaded.contains(&attachment.id) {
            continue;
        }
        let bytes = match store.attachment(&report_id, &attachment.id) {
            Ok(bytes) => bytes,
            Err(error) => return Ok(Step::Unreadable(error)),
        };
        match transport.upload_attachment(&report_id, &attachment, &bytes) {
            Ok(AttachmentOutcome::ReportComplete) => return Ok(Step::Done),
            Ok(AttachmentOutcome::Stored) => {
                uploaded.push(attachment.id);
                entry.state = UploadState::Created {
                    uploaded: uploaded.clone(),
                };
                store.put(entry, &[])?;
            }
            Err(error) => return Ok(Step::Failed(error)),
        }
    }
    Ok(Step::Done)
}

fn parse_time(text: &str) -> Result<Timestamp, QueueError> {
    text.parse()
        .map_err(|_| QueueError::InvalidTime(text.to_owned()))
}

/// When an entry is next due; an unreadable `not_before` (a hand-edited store) counts as now so
/// it cannot wedge the entry forever.
fn due_time(entry: &QueueEntry, now: Timestamp) -> Timestamp {
    entry
        .not_before
        .as_deref()
        .and_then(|text| text.parse::<Timestamp>().ok())
        .unwrap_or(now)
}

fn is_due(entry: &QueueEntry, now: Timestamp) -> bool {
    due_time(entry, now) <= now
}

fn schedule_retry(
    store: &mut dyn QueueStore,
    entry: &mut QueueEntry,
    now: Timestamp,
    retry_after_seconds: Option<i64>,
    error: String,
) -> Result<(), QueueError> {
    entry.attempts = entry.attempts.saturating_add(1);
    let wait = retry_after_seconds.map_or_else(
        || backoff_seconds(entry.attempts),
        |seconds| seconds.clamp(0, MAX_RETRY_AFTER_SECONDS),
    );
    entry.not_before = Some(
        now.saturating_add(SignedDuration::from_secs(wait))
            .unwrap_or(now)
            .to_string(),
    );
    entry.last_error = Some(error);
    store.put(entry, &[])?;
    Ok(())
}

/// The backoff wait before retry number `attempts` (1-based), in seconds.
#[must_use]
pub fn backoff_seconds(attempts: u32) -> i64 {
    let index = usize::try_from(attempts.saturating_sub(1)).unwrap_or(usize::MAX);
    BACKOFF_SECONDS
        .get(index)
        .or(BACKOFF_SECONDS.last())
        .copied()
        .unwrap_or_default()
}

/// A [`QueueStore`] in memory, for tests and for hosts with no persistent storage.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryQueueStore {
    entries: BTreeMap<String, QueueEntry>,
    attachments: BTreeMap<(String, String), Vec<u8>>,
    halted_until: Option<String>,
}

impl MemoryQueueStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl QueueStore for MemoryQueueStore {
    fn entries(&self) -> Result<Vec<QueueEntry>, StoreError> {
        Ok(self.entries.values().cloned().collect())
    }

    fn put(
        &mut self,
        entry: &QueueEntry,
        attachments: &[(String, Vec<u8>)],
    ) -> Result<(), StoreError> {
        for (attachment_id, bytes) in attachments {
            self.attachments.insert(
                (entry.id().to_owned(), attachment_id.clone()),
                bytes.clone(),
            );
        }
        self.entries.insert(entry.id().to_owned(), entry.clone());
        Ok(())
    }

    fn attachment(&self, report_id: &str, attachment_id: &str) -> Result<Vec<u8>, StoreError> {
        self.attachments
            .get(&(report_id.to_owned(), attachment_id.to_owned()))
            .cloned()
            .ok_or_else(|| {
                StoreError(format!(
                    "attachment {attachment_id} of report {report_id} is missing"
                ))
            })
    }

    fn remove(&mut self, report_id: &str) -> Result<(), StoreError> {
        self.entries.remove(report_id);
        self.attachments.retain(|(owner, _), _| owner != report_id);
        Ok(())
    }

    fn halted_until(&self) -> Result<Option<String>, StoreError> {
        Ok(self.halted_until.clone())
    }

    fn set_halted_until(&mut self, until: Option<&str>) -> Result<(), StoreError> {
        self.halted_until = until.map(str::to_owned);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::PendingAttachment;

    struct FailingTransport;

    impl Transport for FailingTransport {
        fn create_report(&mut self, _report_json: &str) -> Result<(), TransportError> {
            Ok(())
        }

        fn upload_attachment(
            &mut self,
            _report_id: &str,
            attachment: &AttachmentRef,
            _bytes: &[u8],
        ) -> Result<AttachmentOutcome, TransportError> {
            if attachment.id == "att_2" {
                Err(TransportError::Unavailable {
                    message: "offline".to_owned(),
                })
            } else {
                Ok(AttachmentOutcome::Stored)
            }
        }
    }

    fn submission() -> Submission {
        let report = FeedbackReport::from_json(include_str!(
            "../../../conformance/reports/valid/spec-example.json"
        ))
        .unwrap();
        let attachments = report
            .attachments
            .iter()
            .map(|reference| PendingAttachment {
                reference: reference.clone(),
                bytes: vec![7; 3],
            })
            .collect();
        Submission {
            report,
            attachments,
        }
    }

    #[test]
    fn should_resume_after_attachment_upload_fails() {
        let mut store = MemoryQueueStore::new();
        enqueue(&mut store, submission()).unwrap();
        let outcome = flush(&mut store, &mut FailingTransport, "2026-12-09T10:00:00Z").unwrap();
        assert_eq!(outcome.remaining, 1);
        let entry = store.entries().unwrap().remove(0);
        assert_eq!(
            entry.state,
            UploadState::Created {
                uploaded: vec!["att_1".to_owned()]
            }
        );
        assert_eq!(entry.attempts, 1);
        assert_eq!(entry.not_before.as_deref(), Some("2026-12-09T10:00:30Z"));
        assert_eq!(
            entry.last_error.as_deref(),
            Some("server unavailable: offline")
        );
    }

    #[test]
    fn should_retry_an_unreadable_attachment_without_halting() {
        let mut store = MemoryQueueStore::new();
        enqueue(&mut store, submission()).unwrap();
        let mut entry = store.entries().unwrap().remove(0);
        store.remove(entry.id()).unwrap();
        entry.state = UploadState::Created {
            uploaded: Vec::new(),
        };
        store.put(&entry, &[]).unwrap();
        let outcome = flush(&mut store, &mut FailingTransport, "2026-12-09T10:00:00Z").unwrap();
        assert_eq!(outcome.retry_at.as_deref(), Some("2026-12-09T10:00:30Z"));
        let entry = store.entries().unwrap().remove(0);
        let error = entry.last_error.unwrap();
        assert!(error.contains("attachment att_1 of report"), "{error}");
        assert!(
            error.ends_with("check free space and permissions, then retry"),
            "{error}"
        );
    }

    #[test]
    fn should_treat_an_unreadable_not_before_as_due() {
        let mut store = MemoryQueueStore::new();
        enqueue(&mut store, submission()).unwrap();
        let mut entry = store.entries().unwrap().remove(0);
        entry.not_before = Some("garbled".to_owned());
        store.put(&entry, &[]).unwrap();
        let outcome = flush(&mut store, &mut FailingTransport, "2026-12-09T10:00:00Z").unwrap();
        assert_eq!(store.entries().unwrap().remove(0).attempts, 1);
        assert_eq!(outcome.remaining, 1);
    }

    #[test]
    fn should_reject_a_time_that_is_not_rfc_3339() {
        let error = flush(&mut MemoryQueueStore::new(), &mut FailingTransport, "now").unwrap_err();
        assert!(error.to_string().contains("pass the shell clock's time"));
    }

    #[test]
    fn should_cap_backoff_and_retry_after() {
        assert_eq!(backoff_seconds(0), 30);
        assert_eq!(backoff_seconds(7), 3_600);
        assert_eq!(backoff_seconds(u32::MAX), 3_600);
        let mut store = MemoryQueueStore::new();
        enqueue(&mut store, submission()).unwrap();
        let mut entry = store.entries().unwrap().remove(0);
        let now = "2026-12-09T10:00:00Z".parse().unwrap();
        schedule_retry(
            &mut store,
            &mut entry,
            now,
            Some(i64::MAX),
            "limited".to_owned(),
        )
        .unwrap();
        assert_eq!(entry.not_before.as_deref(), Some("2026-12-09T16:00:00Z"));
    }

    #[test]
    fn should_describe_every_transport_error() {
        let unauthorized = TransportError::Unauthorized {
            message: "revoked".to_owned(),
        };
        assert_eq!(unauthorized.describe(), "tester token refused: revoked");
        let limited = TransportError::RateLimited {
            retry_after_seconds: None,
        };
        assert_eq!(limited.describe(), "rate limited by the server");
    }
}
