// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ports every host implements (ADR 0002, ADR 0010): metadata, blobs and the clock.
//!
//! The store ports are `async` because D1 and R2 are; their futures are not `Send`, because
//! the Workers runtime is single-threaded and `workers-rs` futures are not `Send` either.

// The traits are implemented by the hosts in this workspace only, which never need a `Send`
// bound on the futures (ADR 0010), so the `async fn` form is the intended one.
#![allow(async_fn_in_trait)]

use jiff::Timestamp;
use thiserror::Error;

use crate::model::{AttachmentRecord, ColonyRecord, ReportQuery, ReportRecord, TesterRecord};
use crate::status::ReportStatus;

/// A store failed. The reason is for the host's log; clients see a generic message.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StoreError {
    /// The store could not be reached or refused the operation.
    #[error("the {store} store failed: {reason}; retry, and check the host's {store} binding")]
    Unavailable {
        /// `meta` or `blob`.
        store: &'static str,
        /// The store's own message.
        reason: String,
    },
}

/// The outcome of inserting a report: device retries send the same id again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insert {
    /// The report and its attachments were stored.
    Inserted,
    /// A report with that id already exists; nothing changed.
    AlreadyExists,
}

/// The server's clock (the core never reads one; neither does the server logic).
pub trait Clock {
    /// Now, in UTC.
    fn now(&self) -> Timestamp;
}

/// New ids and tester tokens. Hosts draw both from a cryptographically secure source
/// (`crypto.getRandomValues` on Workers, the OS generator self-hosted); a token carries at
/// least 256 random bits.
pub trait IdSource {
    /// A new unique id starting with `prefix` (`col_`, `tst_`).
    fn new_id(&self, prefix: &str) -> String;

    /// A new tester token. It is shown once and stored only as its hash.
    fn new_token(&self) -> String;
}

/// Reports, attachments, colonies and testers (D1 on Cloudflare, SQLite self-hosted).
pub trait MetaStore {
    /// Stores a report and its attachment rows together, or nothing if the id exists.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn insert_report(
        &self,
        report: &ReportRecord,
        attachments: &[AttachmentRecord],
    ) -> Result<Insert, StoreError>;

    /// One report, open or tombstone.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn report(&self, id: &str) -> Result<Option<ReportRecord>, StoreError>;

    /// One page of reports matching `query`, in `(received_at, id)` order, at most
    /// `query.limit` rows.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn list_reports(&self, query: &ReportQuery) -> Result<Vec<ReportRecord>, StoreError>;

    /// Overwrites a report's row. Returns `false` when there is no report with its id.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn replace_report(&self, report: &ReportRecord) -> Result<bool, StoreError>;

    /// Overwrites a report's row only while it is still the row a request read: not reduced,
    /// and with `updated_at` equal to `seen_updated_at` (in SQL, `UPDATE … WHERE id = ? AND
    /// updated_at = ? AND reduced_at IS NULL`). Returns `false` when the row is gone or another
    /// request changed it first, so a stale write can never bring back a tombstone's contents.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn replace_report_if_current(
        &self,
        report: &ReportRecord,
        seen_updated_at: Timestamp,
    ) -> Result<bool, StoreError>;

    /// Deletes a report and its attachment rows, only while the report is still the row a
    /// request read: its `updated_at` equals `seen_updated_at` (in SQL, `DELETE … WHERE id = ?
    /// AND updated_at = ?`). Returns `false` when it is gone or another request changed it
    /// first, so a report an expiry selected is not deleted after it stopped matching.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn delete_report_if_current(
        &self,
        id: &str,
        seen_updated_at: Timestamp,
    ) -> Result<bool, StoreError>;

    /// A report's attachment rows, in id order.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn attachments(&self, report_id: &str) -> Result<Vec<AttachmentRecord>, StoreError>;

    /// Records that an attachment's bytes arrived. Returns `false` when there is no such row.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn mark_uploaded(
        &self,
        report_id: &str,
        attachment_id: &str,
        at: Timestamp,
    ) -> Result<bool, StoreError>;

    /// Deletes a report's attachment rows, keeping the report (pruning to a tombstone).
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn delete_attachments(&self, report_id: &str) -> Result<(), StoreError>;

    /// When each of a tester's reports received at or after `since` arrived, oldest first.
    /// The rate limit counts them and waits for the oldest to leave the window.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn report_times_since(
        &self,
        tester_id: &str,
        since: Timestamp,
    ) -> Result<Vec<Timestamp>, StoreError>;

    /// Enrols a tester.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails, including a duplicate id or token hash.
    async fn insert_tester(&self, tester: &TesterRecord) -> Result<(), StoreError>;

    /// Up to `limit` reports in `status` received before `before`, oldest first (the
    /// uploading and unreduced expiries).
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn reports_received_before(
        &self,
        status: ReportStatus,
        before: Timestamp,
        limit: usize,
    ) -> Result<Vec<ReportRecord>, StoreError>;

    /// Up to `limit` tombstones reduced before `before`, oldest first (the tombstone expiry).
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn tombstones_reduced_before(
        &self,
        before: Timestamp,
        limit: usize,
    ) -> Result<Vec<ReportRecord>, StoreError>;

    /// Stores a colony.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails, including a duplicate id.
    async fn insert_colony(&self, colony: &ColonyRecord) -> Result<(), StoreError>;

    /// One colony.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn colony(&self, id: &str) -> Result<Option<ColonyRecord>, StoreError>;

    /// Every colony, of one app or of all, oldest first.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn list_colonies(&self, app_id: Option<&str>) -> Result<Vec<ColonyRecord>, StoreError>;

    /// Overwrites a colony's row. Returns `false` when there is no colony with its id.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn replace_colony(&self, colony: &ColonyRecord) -> Result<bool, StoreError>;

    /// Sets a colony's issue link only while it has none (in SQL, `UPDATE … WHERE id = ? AND
    /// issue_url IS NULL`), so two reports filed into one colony at once cannot replace the
    /// first link. Returns `false` when the colony is gone or already linked.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn link_colony_issue(
        &self,
        id: &str,
        issue_url: &str,
        at: Timestamp,
    ) -> Result<bool, StoreError>;

    /// One tester, revoked or not.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn tester(&self, id: &str) -> Result<Option<TesterRecord>, StoreError>;

    /// Overwrites a tester's row (revoking). Returns `false` when there is no such tester.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn replace_tester(&self, tester: &TesterRecord) -> Result<bool, StoreError>;

    /// The tester whose token hashes to `token_hash`, revoked or not.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn tester_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<TesterRecord>, StoreError>;
}

/// A stored file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blob {
    /// Its bytes.
    pub bytes: Vec<u8>,
    /// Its MIME type.
    pub mime: String,
}

/// Attachment bytes (R2 on Cloudflare, a directory or S3 self-hosted). The bucket is private;
/// files are read only through the server.
pub trait BlobStore {
    /// Stores a file, replacing any file at the key.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn put(&self, key: &str, blob: Blob) -> Result<(), StoreError>;

    /// Reads a file.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn get(&self, key: &str) -> Result<Option<Blob>, StoreError>;

    /// Deletes files; keys with no file are skipped.
    ///
    /// # Errors
    /// [`StoreError`] when the store fails.
    async fn delete(&self, keys: &[String]) -> Result<(), StoreError>;
}
