// SPDX-License-Identifier: MIT OR Apache-2.0
//! The scheduled expiries (spec: Retention, ADR 0003), run by the host's timer (a Cron Trigger
//! on Cloudflare):
//!
//! - reports stuck `uploading` past `uploading_hours` are deleted with their blobs;
//! - `new` and `triaged` reports past `unreduced_days` are deleted with their blobs;
//! - tombstones past `tombstone_days` are deleted.
//!
//! Each run deletes at most `batch` reports per kind, so it fits a Worker's time limit; the
//! next run continues where this one stopped.

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

use crate::Server;
use crate::error::ServerError;
use crate::model::{ReportRecord, next_updated_at};
use crate::ports::{BlobStore, Clock, MetaStore};
use crate::status::ReportStatus;

/// How many reports one run deleted, per kind of expiry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExpiryOutcome {
    /// Reports stuck uploading.
    pub uploading: usize,
    /// `new` and `triaged` reports never reduced.
    pub unreduced: usize,
    /// Tombstones.
    pub tombstones: usize,
}

impl ExpiryOutcome {
    /// Whether a kind filled its batch, so another run has more to do.
    #[must_use]
    pub fn has_more(&self, batch: usize) -> bool {
        self.uploading == batch || self.unreduced == batch || self.tombstones == batch
    }

    /// The counts as JSON, for the host's log.
    #[must_use]
    pub fn to_body(&self) -> Value {
        json!({
            "uploading": self.uploading,
            "unreduced": self.unreduced,
            "tombstones": self.tombstones,
        })
    }
}

/// `hours` before `now`, or the earliest time there is when the window reaches past it (a
/// window that long keeps everything).
fn cutoff(now: Timestamp, hours: u32, multiplier: i64) -> Timestamp {
    let window = SignedDuration::from_hours(i64::from(hours) * multiplier);
    now.checked_sub(window).unwrap_or(Timestamp::MIN)
}

/// Deletes one report the expiry selected, if it still matches what the query saw.
///
/// An open report is claimed first: a conditional write (on the `updated_at` the query saw)
/// turns it into a `dismissed` tombstone, so an upload that completed it or an admin patch
/// that changed it since the query wins and the report is left alone, and no request can
/// change it once claimed. Its blobs go next, then the row with its attachment rows, again
/// conditionally. A blob failure leaves the tombstone and its attachment rows as the record of
/// what is left, for the next patch or tombstone expiry to finish. Returns whether the report
/// was deleted.
async fn delete_report(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    report: &ReportRecord,
) -> Result<bool, ServerError> {
    let meta = server.meta;
    let mut seen_updated_at = report.updated_at;
    if !report.status.is_reduced() {
        let now = server.clock.now();
        let mut claimed = report.clone();
        claimed.status = ReportStatus::Dismissed;
        claimed.contents = None;
        claimed.reduced_at = Some(now);
        claimed.updated_at = next_updated_at(report.updated_at, now);
        if !meta
            .replace_report_if_current(&claimed, report.updated_at)
            .await?
        {
            return Ok(false);
        }
        seen_updated_at = claimed.updated_at;
    }
    let attachments = meta.attachments(&report.id).await?;
    let keys: Vec<String> = attachments.into_iter().map(|row| row.blob_key).collect();
    server.blobs.delete(&keys).await?;
    Ok(meta
        .delete_report_if_current(&report.id, seen_updated_at)
        .await?)
}

/// Runs every expiry once, deleting at most `batch` reports per kind (the two unreduced
/// statuses count as one kind).
///
/// # Errors
/// [`ServerError::Store`] when a store fails; what was deleted before the failure stays
/// deleted, and the next run picks up the rest.
pub async fn expire(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    batch: usize,
) -> Result<ExpiryOutcome, ServerError> {
    let now = server.clock.now();
    let retention = &server.config.retention;
    let uploading_cutoff = cutoff(now, retention.uploading_hours, 1);
    let unreduced_cutoff = cutoff(now, retention.unreduced_days, 24);
    let tombstone_cutoff = cutoff(now, retention.tombstone_days, 24);
    let mut outcome = ExpiryOutcome::default();

    let stuck = server
        .meta
        .reports_received_before(ReportStatus::Uploading, uploading_cutoff, batch)
        .await?;
    for report in &stuck {
        if delete_report(server, report).await? {
            outcome.uploading += 1;
        }
    }
    let mut remaining = batch;
    for status in [ReportStatus::New, ReportStatus::Triaged] {
        let stale = server
            .meta
            .reports_received_before(status, unreduced_cutoff, remaining)
            .await?;
        for report in &stale {
            if delete_report(server, report).await? {
                outcome.unreduced += 1;
            }
        }
        remaining -= stale.len();
    }
    let tombstones = server
        .meta
        .tombstones_reduced_before(tombstone_cutoff, batch)
        .await?;
    for tombstone in &tombstones {
        if delete_report(server, tombstone).await? {
            outcome.tombstones += 1;
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Fixture, at, report_body, report_with_id};
    use crate::memory::block_on;

    fn run(fixture: &Fixture, batch: usize) -> Result<ExpiryOutcome, ServerError> {
        block_on(expire(&fixture.server(), batch))
    }

    fn set_status(fixture: &Fixture, id: &str, status: ReportStatus, reduced_at: Option<&str>) {
        let mut report = block_on(fixture.meta.report(id)).unwrap().unwrap();
        report.status = status;
        report.reduced_at = reduced_at.map(at);
        if reduced_at.is_some() {
            report.contents = None;
        }
        block_on(fixture.meta.replace_report(&report)).unwrap();
    }

    fn exists(fixture: &Fixture, id: &str) -> bool {
        block_on(fixture.meta.report(id)).unwrap().is_some()
    }

    #[test]
    fn should_delete_a_report_stuck_uploading_after_24_hours_with_its_blobs() {
        let fixture = Fixture::new();
        fixture.create(&report_body()).unwrap();
        fixture.put("att_1", b"png").unwrap();
        fixture.clock.set(at("2026-12-10T10:01:00Z"));
        assert_eq!(run(&fixture, 10).unwrap(), ExpiryOutcome::default());
        fixture.clock.set(at("2026-12-10T10:01:01Z"));
        let outcome = run(&fixture, 10).unwrap();
        assert_eq!(outcome.uploading, 1);
        assert!(!exists(&fixture, crate::fixture::REPORT_ID));
        assert_eq!(fixture.blobs.keys(), Vec::<String>::new());
        assert_eq!(
            block_on(fixture.meta.attachments(crate::fixture::REPORT_ID)).unwrap(),
            []
        );
    }

    #[test]
    fn should_delete_unreduced_reports_and_tombstones_after_30_days() {
        let fixture = Fixture::new();
        let ids = [
            "01JF3K8Z9Q4V7M2N5P6R8T0W2A",
            "01JF3K8Z9Q4V7M2N5P6R8T0W2B",
            "01JF3K8Z9Q4V7M2N5P6R8T0W2C",
            "01JF3K8Z9Q4V7M2N5P6R8T0W2D",
        ];
        for id in ids {
            fixture.create(&report_with_id(id)).unwrap();
        }
        set_status(&fixture, ids[1], ReportStatus::Triaged, None);
        set_status(
            &fixture,
            ids[2],
            ReportStatus::Filed,
            Some("2026-12-20T00:00:00Z"),
        );
        set_status(
            &fixture,
            ids[3],
            ReportStatus::Dismissed,
            Some("2026-12-09T12:00:00Z"),
        );
        fixture.clock.set(at("2027-01-08T12:00:01Z"));
        let outcome = run(&fixture, 10).unwrap();
        assert_eq!(
            outcome,
            ExpiryOutcome {
                uploading: 0,
                unreduced: 2,
                tombstones: 1
            }
        );
        assert_eq!(
            outcome.to_body(),
            serde_json::json!({ "uploading": 0, "unreduced": 2, "tombstones": 1 })
        );
        let kept: Vec<_> = ids.into_iter().filter(|id| exists(&fixture, id)).collect();
        assert_eq!(kept, [ids[2]]);
    }

    #[test]
    fn should_stop_at_the_batch_and_say_there_is_more() {
        let fixture = Fixture::new();
        let ids = [
            "01JF3K8Z9Q4V7M2N5P6R8T0W2A",
            "01JF3K8Z9Q4V7M2N5P6R8T0W2B",
            "01JF3K8Z9Q4V7M2N5P6R8T0W2C",
        ];
        for id in ids {
            fixture.create(&report_with_id(id)).unwrap();
        }
        set_status(&fixture, ids[2], ReportStatus::Triaged, None);
        fixture.clock.set(at("2027-02-01T00:00:00Z"));
        let first = run(&fixture, 2).unwrap();
        assert_eq!(first.unreduced, 2);
        assert!(first.has_more(2));
        let second = run(&fixture, 2).unwrap();
        assert_eq!(second.unreduced, 1);
        assert!(!second.has_more(2));
        assert!(
            ExpiryOutcome {
                uploading: 2,
                ..ExpiryOutcome::default()
            }
            .has_more(2)
        );
        assert!(
            ExpiryOutcome {
                tombstones: 2,
                ..ExpiryOutcome::default()
            }
            .has_more(2)
        );
    }

    #[test]
    fn should_keep_everything_when_a_window_reaches_past_the_earliest_time() {
        let mut fixture = Fixture::new();
        fixture
            .create(&report_with_id(crate::fixture::REPORT_ID))
            .unwrap();
        fixture.config.retention.unreduced_days = u32::MAX;
        fixture.clock.set(at("2099-01-01T00:00:00Z"));
        assert_eq!(run(&fixture, 10).unwrap(), ExpiryOutcome::default());
        assert!(exists(&fixture, crate::fixture::REPORT_ID));
    }

    #[test]
    fn should_keep_a_tombstone_and_its_rows_when_the_blobs_could_not_be_deleted() {
        let fixture = Fixture::new();
        fixture.create(&report_body()).unwrap();
        fixture.clock.set(at("2026-12-11T00:00:00Z"));
        fixture.blobs.set_failing(true);
        assert_eq!(run(&fixture, 10).unwrap_err().status(), 503);
        let claimed = fixture.stored();
        assert_eq!(
            (claimed.status, claimed.contents),
            (ReportStatus::Dismissed, None)
        );
        assert_eq!(
            block_on(fixture.meta.attachments(crate::fixture::REPORT_ID))
                .unwrap()
                .len(),
            2
        );
        fixture.meta.set_failing(true);
        assert_eq!(run(&fixture, 10).unwrap_err().status(), 503);
    }

    #[test]
    fn should_leave_a_report_that_changed_after_the_expiry_selected_it() {
        let fixture = Fixture::new();
        fixture.create(&report_body()).unwrap();
        fixture.put("att_1", b"png").unwrap();
        let selected_while_uploading = fixture.stored();
        fixture.clock.set(at("2026-12-10T10:30:00Z"));
        // The last upload lands between the expiry's query and its delete.
        fixture.put("att_2", b"logs").unwrap();
        let deleted = block_on(delete_report(&fixture.server(), &selected_while_uploading));
        assert!(!deleted.unwrap());
        assert_eq!(fixture.stored().status, ReportStatus::New);
        assert_eq!(fixture.blobs.keys().len(), 2);
    }
}
