// SPDX-License-Identifier: MIT OR Apache-2.0
//! In-memory `MetaStore`, `BlobStore` and `Clock`, for tests and as the reference the
//! contract suite (Task 3.3) holds every host's stores to. Each store can be switched to fail
//! every call, so callers' store-failure paths can be tested.

// The ports are async because D1 and R2 are; a map never waits, so these bodies have no await.
#![allow(clippy::unused_async_trait_impl)]

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use jiff::Timestamp;

use crate::model::{AttachmentRecord, ColonyRecord, ReportQuery, ReportRecord, TesterRecord};
use crate::ports::{Blob, BlobStore, Clock, IdSource, Insert, MetaStore, StoreError};
use crate::status::ReportStatus;

/// Runs a future to completion on the calling thread. Meant for the in-memory stores, whose
/// futures are ready at once; a future that waits on real I/O would spin here, so hosts use
/// their own runtime instead.
pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::yield_now();
    }
}

/// A clock that reads a settable time.
#[derive(Debug)]
pub struct FixedClock(Cell<Timestamp>);

impl FixedClock {
    /// A clock stopped at `now`.
    #[must_use]
    pub fn new(now: Timestamp) -> Self {
        Self(Cell::new(now))
    }

    /// Moves the clock to `now`.
    pub fn set(&self, now: Timestamp) {
        self.0.set(now);
    }
}

impl Clock for FixedClock {
    fn now(&self) -> Timestamp {
        self.0.get()
    }
}

/// Ids and tokens counted up from 1 (`col_1`, `token-1`), so tests can predict them.
#[derive(Debug, Default)]
pub struct SequentialIds(Cell<u32>);

impl SequentialIds {
    /// A counter at 0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn next(&self) -> u32 {
        let next = self.0.get() + 1;
        self.0.set(next);
        next
    }
}

impl IdSource for SequentialIds {
    fn new_id(&self, prefix: &str) -> String {
        format!("{prefix}{}", self.next())
    }

    fn new_token(&self) -> String {
        format!("token-{}", self.next())
    }
}

#[derive(Debug, Default)]
struct MetaState {
    reports: BTreeMap<String, ReportRecord>,
    // Keyed by (report id, attachment id), so a report's rows come out in id order.
    attachments: BTreeMap<(String, String), AttachmentRecord>,
    testers: BTreeMap<String, TesterRecord>,
    colonies: BTreeMap<String, ColonyRecord>,
}

/// A `MetaStore` in a map.
#[derive(Debug, Default)]
pub struct MemoryMetaStore {
    state: RefCell<MetaState>,
    is_failing: Cell<bool>,
    hidden_report_reads: Cell<u32>,
    scripted_report_reads: RefCell<VecDeque<Option<ReportRecord>>>,
}

impl MemoryMetaStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every later call fail (`true`) or work again (`false`).
    pub fn set_failing(&self, is_failing: bool) {
        self.is_failing.set(is_failing);
    }

    /// Makes the next `count` calls to `report` answer "no such report", as if another request
    /// inserted it just after each read: the way to test a handler's insert race.
    pub fn hide_next_report_reads(&self, count: u32) {
        self.hidden_report_reads.set(count);
    }

    /// Makes the next calls to `report` answer `answers`, one each, instead of the stored row,
    /// as if other requests changed or deleted the report around this one's reads: the way to
    /// test a handler's lost-update guard.
    pub fn script_report_reads(&self, answers: Vec<Option<ReportRecord>>) {
        *self.scripted_report_reads.borrow_mut() = answers.into();
    }

    fn check(&self) -> Result<(), StoreError> {
        if self.is_failing.get() {
            Err(StoreError::Unavailable {
                store: "meta",
                reason: "the in-memory store was set to fail".to_owned(),
            })
        } else {
            Ok(())
        }
    }
}

impl MetaStore for MemoryMetaStore {
    async fn insert_report(
        &self,
        report: &ReportRecord,
        attachments: &[AttachmentRecord],
    ) -> Result<Insert, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        if state.reports.contains_key(&report.id) {
            return Ok(Insert::AlreadyExists);
        }
        state.reports.insert(report.id.clone(), report.clone());
        for attachment in attachments {
            state.attachments.insert(
                (attachment.report_id.clone(), attachment.id.clone()),
                attachment.clone(),
            );
        }
        Ok(Insert::Inserted)
    }

    async fn report(&self, id: &str) -> Result<Option<ReportRecord>, StoreError> {
        self.check()?;
        let hidden = self.hidden_report_reads.get();
        if hidden > 0 {
            self.hidden_report_reads.set(hidden - 1);
            return Ok(None);
        }
        if let Some(answer) = self.scripted_report_reads.borrow_mut().pop_front() {
            return Ok(answer);
        }
        Ok(self.state.borrow().reports.get(id).cloned())
    }

    async fn list_reports(&self, query: &ReportQuery) -> Result<Vec<ReportRecord>, StoreError> {
        self.check()?;
        let mut page: Vec<ReportRecord> = self
            .state
            .borrow()
            .reports
            .values()
            .filter(|report| query.matches(report))
            .cloned()
            .collect();
        page.sort_by(|left, right| {
            (left.received_at, &left.id).cmp(&(right.received_at, &right.id))
        });
        page.truncate(query.limit);
        Ok(page)
    }

    async fn replace_report(&self, report: &ReportRecord) -> Result<bool, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        Ok(match state.reports.get_mut(&report.id) {
            Some(stored) => {
                *stored = report.clone();
                true
            }
            None => false,
        })
    }

    async fn replace_report_if_current(
        &self,
        report: &ReportRecord,
        seen_updated_at: Timestamp,
    ) -> Result<bool, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        Ok(match state.reports.get_mut(&report.id) {
            Some(stored) if stored.updated_at == seen_updated_at && stored.reduced_at.is_none() => {
                *stored = report.clone();
                true
            }
            _ => false,
        })
    }

    async fn delete_report_if_current(
        &self,
        id: &str,
        seen_updated_at: Timestamp,
    ) -> Result<bool, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        let is_current = state
            .reports
            .get(id)
            .is_some_and(|stored| stored.updated_at == seen_updated_at);
        if is_current {
            state.reports.remove(id);
            state
                .attachments
                .retain(|(report_id, _), _| report_id != id);
        }
        Ok(is_current)
    }

    async fn attachments(&self, report_id: &str) -> Result<Vec<AttachmentRecord>, StoreError> {
        self.check()?;
        Ok(self
            .state
            .borrow()
            .attachments
            .values()
            .filter(|attachment| attachment.report_id == report_id)
            .cloned()
            .collect())
    }

    async fn mark_uploaded(
        &self,
        report_id: &str,
        attachment_id: &str,
        at: Timestamp,
    ) -> Result<bool, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        let key = (report_id.to_owned(), attachment_id.to_owned());
        Ok(match state.attachments.get_mut(&key) {
            Some(attachment) => {
                attachment.uploaded_at = Some(at);
                true
            }
            None => false,
        })
    }

    async fn delete_attachments(&self, report_id: &str) -> Result<(), StoreError> {
        self.check()?;
        self.state
            .borrow_mut()
            .attachments
            .retain(|(owner, _), _| owner != report_id);
        Ok(())
    }

    async fn report_times_since(
        &self,
        tester_id: &str,
        since: Timestamp,
    ) -> Result<Vec<Timestamp>, StoreError> {
        self.check()?;
        let mut times: Vec<Timestamp> = self
            .state
            .borrow()
            .reports
            .values()
            .filter(|report| report.tester_id == tester_id && report.received_at >= since)
            .map(|report| report.received_at)
            .collect();
        times.sort_unstable();
        Ok(times)
    }

    async fn insert_tester(&self, tester: &TesterRecord) -> Result<(), StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        let is_duplicate = state
            .testers
            .values()
            .any(|existing| existing.id == tester.id || existing.token_hash == tester.token_hash);
        if is_duplicate {
            return Err(StoreError::Unavailable {
                store: "meta",
                reason: format!("tester {} or its token hash already exists", tester.id),
            });
        }
        state.testers.insert(tester.id.clone(), tester.clone());
        Ok(())
    }

    async fn reports_received_before(
        &self,
        status: ReportStatus,
        before: Timestamp,
        limit: usize,
    ) -> Result<Vec<ReportRecord>, StoreError> {
        self.check()?;
        let mut rows: Vec<ReportRecord> = self
            .state
            .borrow()
            .reports
            .values()
            .filter(|report| report.status == status && report.received_at < before)
            .cloned()
            .collect();
        rows.sort_by_key(|report| report.received_at);
        rows.truncate(limit);
        Ok(rows)
    }

    async fn tombstones_reduced_before(
        &self,
        before: Timestamp,
        limit: usize,
    ) -> Result<Vec<ReportRecord>, StoreError> {
        self.check()?;
        let mut rows: Vec<ReportRecord> = self
            .state
            .borrow()
            .reports
            .values()
            .filter(|report| {
                report
                    .reduced_at
                    .is_some_and(|reduced_at| reduced_at < before)
            })
            .cloned()
            .collect();
        rows.sort_by_key(|report| report.reduced_at);
        rows.truncate(limit);
        Ok(rows)
    }

    async fn insert_colony(&self, colony: &ColonyRecord) -> Result<(), StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        if state.colonies.contains_key(&colony.id) {
            return Err(StoreError::Unavailable {
                store: "meta",
                reason: format!("colony {} already exists", colony.id),
            });
        }
        state.colonies.insert(colony.id.clone(), colony.clone());
        Ok(())
    }

    async fn colony(&self, id: &str) -> Result<Option<ColonyRecord>, StoreError> {
        self.check()?;
        Ok(self.state.borrow().colonies.get(id).cloned())
    }

    async fn list_colonies(&self, app_id: Option<&str>) -> Result<Vec<ColonyRecord>, StoreError> {
        self.check()?;
        let mut colonies: Vec<ColonyRecord> = self
            .state
            .borrow()
            .colonies
            .values()
            .filter(|colony| app_id.is_none_or(|app_id| colony.app_id == app_id))
            .cloned()
            .collect();
        colonies
            .sort_by(|left, right| (left.created_at, &left.id).cmp(&(right.created_at, &right.id)));
        Ok(colonies)
    }

    async fn replace_colony(&self, colony: &ColonyRecord) -> Result<bool, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        Ok(match state.colonies.get_mut(&colony.id) {
            Some(stored) => {
                *stored = colony.clone();
                true
            }
            None => false,
        })
    }

    async fn link_colony_issue(
        &self,
        id: &str,
        issue_url: &str,
        at: Timestamp,
    ) -> Result<bool, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        Ok(match state.colonies.get_mut(id) {
            Some(stored) if stored.issue_url.is_none() => {
                stored.issue_url = Some(issue_url.to_owned());
                stored.updated_at = at;
                true
            }
            _ => false,
        })
    }

    async fn tester(&self, id: &str) -> Result<Option<TesterRecord>, StoreError> {
        self.check()?;
        Ok(self.state.borrow().testers.get(id).cloned())
    }

    async fn replace_tester(&self, tester: &TesterRecord) -> Result<bool, StoreError> {
        self.check()?;
        let mut state = self.state.borrow_mut();
        Ok(match state.testers.get_mut(&tester.id) {
            Some(stored) => {
                *stored = tester.clone();
                true
            }
            None => false,
        })
    }

    async fn tester_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<TesterRecord>, StoreError> {
        self.check()?;
        Ok(self
            .state
            .borrow()
            .testers
            .values()
            .find(|tester| tester.token_hash == token_hash)
            .cloned())
    }
}

/// A `BlobStore` in a map.
#[derive(Debug, Default)]
pub struct MemoryBlobStore {
    blobs: RefCell<BTreeMap<String, Blob>>,
    is_failing: Cell<bool>,
}

impl MemoryBlobStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every later call fail (`true`) or work again (`false`).
    pub fn set_failing(&self, is_failing: bool) {
        self.is_failing.set(is_failing);
    }

    /// Every stored key, in order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.blobs.borrow().keys().cloned().collect()
    }

    fn check(&self) -> Result<(), StoreError> {
        if self.is_failing.get() {
            Err(StoreError::Unavailable {
                store: "blob",
                reason: "the in-memory store was set to fail".to_owned(),
            })
        } else {
            Ok(())
        }
    }
}

impl BlobStore for MemoryBlobStore {
    async fn put(&self, key: &str, blob: Blob) -> Result<(), StoreError> {
        self.check()?;
        self.blobs.borrow_mut().insert(key.to_owned(), blob);
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<Option<Blob>, StoreError> {
        self.check()?;
        Ok(self.blobs.borrow().get(key).cloned())
    }

    async fn delete(&self, keys: &[String]) -> Result<(), StoreError> {
        self.check()?;
        let mut blobs = self.blobs.borrow_mut();
        for key in keys {
            blobs.remove(key);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use wrasse_core::report::{AttachmentKind, Channel};

    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn report(id: &str) -> ReportRecord {
        ReportRecord {
            id: id.to_owned(),
            app_id: "awayteam".into(),
            tester_id: "tst_1".into(),
            status: ReportStatus::Uploading,
            kind: "bug".into(),
            severity: None,
            created_at: at("2026-12-08T23:41:07Z"),
            received_at: at("2026-12-09T10:01:00Z"),
            updated_at: at("2026-12-09T10:01:00Z"),
            reduced_at: None,
            app_version: "1.4.0".into(),
            app_build: "212".into(),
            app_commit: "9f2c1ab".into(),
            app_channel: Channel::Testflight,
            contents: None,
            colony_id: None,
            issue_url: None,
        }
    }

    fn attachment(report_id: &str, id: &str) -> AttachmentRecord {
        AttachmentRecord {
            report_id: report_id.to_owned(),
            id: id.to_owned(),
            kind: AttachmentKind::Logs,
            mime: "text/plain".into(),
            bytes: 4,
            annotated: false,
            blob_key: format!("awayteam/2026/12/{report_id}/{id}.txt"),
            uploaded_at: None,
        }
    }

    #[test]
    fn should_poll_a_future_again_until_it_is_ready() {
        let mut polls = 0;
        let output = block_on(std::future::poll_fn(|_| {
            polls += 1;
            if polls < 3 {
                Poll::Pending
            } else {
                Poll::Ready(polls)
            }
        }));
        assert_eq!(output, 3);
    }

    #[test]
    fn should_read_and_move_the_fixed_clock() {
        let clock = FixedClock::new(at("2026-12-09T10:00:00Z"));
        assert_eq!(clock.now(), at("2026-12-09T10:00:00Z"));
        clock.set(at("2026-12-09T11:00:00Z"));
        assert_eq!(clock.now(), at("2026-12-09T11:00:00Z"));
    }

    #[test]
    fn should_insert_a_report_once_and_keep_the_first_copy() {
        let store = MemoryMetaStore::new();
        let first = report("r1");
        let attachments = [attachment("r1", "att_2"), attachment("r1", "att_1")];
        assert_eq!(
            block_on(store.insert_report(&first, &attachments)).unwrap(),
            Insert::Inserted
        );
        let mut retry = first.clone();
        retry.kind = "idea".into();
        assert_eq!(
            block_on(store.insert_report(&retry, &[])).unwrap(),
            Insert::AlreadyExists
        );
        assert_eq!(block_on(store.report("r1")).unwrap(), Some(first));
        let ids: Vec<_> = block_on(store.attachments("r1"))
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect();
        assert_eq!(ids, ["att_1", "att_2"]);
        assert_eq!(block_on(store.report("r2")).unwrap(), None);
    }

    #[test]
    fn should_hide_only_the_requested_number_of_report_reads() {
        let store = MemoryMetaStore::new();
        block_on(store.insert_report(&report("r1"), &[])).unwrap();
        store.hide_next_report_reads(2);
        assert_eq!(block_on(store.report("r1")).unwrap(), None);
        assert_eq!(block_on(store.report("r1")).unwrap(), None);
        assert!(block_on(store.report("r1")).unwrap().is_some());
    }

    #[test]
    fn should_replace_only_an_existing_report() {
        let store = MemoryMetaStore::new();
        let mut stored = report("r1");
        assert!(!block_on(store.replace_report(&stored)).unwrap());
        block_on(store.insert_report(&stored, &[])).unwrap();
        stored.status = ReportStatus::New;
        assert!(block_on(store.replace_report(&stored)).unwrap());
        assert_eq!(block_on(store.report("r1")).unwrap(), Some(stored));
    }

    #[test]
    fn should_delete_a_report_with_its_attachments_only() {
        let store = MemoryMetaStore::new();
        block_on(store.insert_report(&report("r1"), &[attachment("r1", "att_1")])).unwrap();
        block_on(store.insert_report(&report("r2"), &[attachment("r2", "att_1")])).unwrap();
        let seen = report("r1").updated_at;
        let later = at("2026-12-09T12:00:00Z");
        assert!(!block_on(store.delete_report_if_current("r1", later)).unwrap());
        assert_eq!(block_on(store.attachments("r1")).unwrap().len(), 1);
        assert!(block_on(store.delete_report_if_current("r1", seen)).unwrap());
        assert!(!block_on(store.delete_report_if_current("r1", seen)).unwrap());
        assert_eq!(block_on(store.attachments("r1")).unwrap(), []);
        assert_eq!(block_on(store.attachments("r2")).unwrap().len(), 1);
    }

    #[test]
    fn should_mark_an_attachment_uploaded_and_delete_a_reports_rows() {
        let store = MemoryMetaStore::new();
        block_on(store.insert_report(&report("r1"), &[attachment("r1", "att_1")])).unwrap();
        block_on(store.insert_report(&report("r2"), &[attachment("r2", "att_1")])).unwrap();
        let now = at("2026-12-09T10:02:00Z");
        assert!(block_on(store.mark_uploaded("r1", "att_1", now)).unwrap());
        assert!(!block_on(store.mark_uploaded("r1", "att_9", now)).unwrap());
        assert_eq!(
            block_on(store.attachments("r1")).unwrap()[0].uploaded_at,
            Some(now)
        );
        block_on(store.delete_attachments("r1")).unwrap();
        assert_eq!(block_on(store.attachments("r1")).unwrap(), []);
        assert_eq!(block_on(store.attachments("r2")).unwrap().len(), 1);
        assert!(block_on(store.report("r1")).unwrap().is_some());
    }

    fn tester(id: &str, token_hash: &str) -> TesterRecord {
        TesterRecord {
            id: id.to_owned(),
            app_id: "awayteam".into(),
            name: "Robin".into(),
            token_hash: token_hash.to_owned(),
            created_at: at("2026-12-09T09:00:00Z"),
            revoked_at: None,
        }
    }

    #[test]
    fn should_list_a_testers_report_times_in_the_window_oldest_first() {
        let store = MemoryMetaStore::new();
        for (id, tester_id, received) in [
            ("r1", "tst_1", "2026-12-09T10:30:00Z"),
            ("r2", "tst_1", "2026-12-09T10:10:00Z"),
            ("r3", "tst_1", "2026-12-09T08:00:00Z"),
            ("r4", "tst_2", "2026-12-09T10:20:00Z"),
        ] {
            let mut row = report(id);
            row.tester_id = tester_id.to_owned();
            row.received_at = at(received);
            block_on(store.insert_report(&row, &[])).unwrap();
        }
        let times =
            block_on(store.report_times_since("tst_1", at("2026-12-09T10:00:00Z"))).unwrap();
        assert_eq!(
            times,
            [at("2026-12-09T10:10:00Z"), at("2026-12-09T10:30:00Z")]
        );
    }

    #[test]
    fn should_enrol_testers_once_and_find_them_by_token_hash() {
        let store = MemoryMetaStore::new();
        let enrolled = tester("tst_1", "aa");
        block_on(store.insert_tester(&enrolled)).unwrap();
        assert!(block_on(store.insert_tester(&tester("tst_1", "bb"))).is_err());
        assert!(block_on(store.insert_tester(&tester("tst_2", "aa"))).is_err());
        assert_eq!(
            block_on(store.tester_by_token_hash("aa")).unwrap(),
            Some(enrolled)
        );
        assert_eq!(block_on(store.tester_by_token_hash("bb")).unwrap(), None);
    }

    fn colony(id: &str) -> ColonyRecord {
        ColonyRecord {
            id: id.to_owned(),
            app_id: "awayteam".into(),
            title: "Forecast card overlaps tab bar".into(),
            issue_url: None,
            created_at: at("2026-12-09T10:00:00Z"),
            updated_at: at("2026-12-09T10:00:00Z"),
        }
    }

    fn query(limit: usize) -> ReportQuery {
        ReportQuery {
            status: None,
            app_id: None,
            kind: None,
            build: None,
            since: None,
            after: None,
            limit,
        }
    }

    #[test]
    fn should_list_matching_reports_in_receipt_order_up_to_the_limit() {
        let store = MemoryMetaStore::new();
        for (id, received, kind) in [
            ("r3", "2026-12-09T10:00:00Z", "bug"),
            ("r1", "2026-12-09T11:00:00Z", "bug"),
            ("r2", "2026-12-09T10:00:00Z", "bug"),
            ("r4", "2026-12-09T09:00:00Z", "idea"),
        ] {
            let mut row = report(id);
            row.received_at = at(received);
            row.kind = kind.to_owned();
            block_on(store.insert_report(&row, &[])).unwrap();
        }
        let ids = |rows: Vec<ReportRecord>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();
        assert_eq!(
            ids(block_on(store.list_reports(&query(10))).unwrap()),
            ["r4", "r2", "r3", "r1"]
        );
        let bugs = ReportQuery {
            kind: Some("bug".into()),
            ..query(2)
        };
        assert_eq!(
            ids(block_on(store.list_reports(&bugs)).unwrap()),
            ["r2", "r3"]
        );
        let next = ReportQuery {
            after: Some((at("2026-12-09T10:00:00Z"), "r3".into())),
            ..bugs
        };
        assert_eq!(ids(block_on(store.list_reports(&next)).unwrap()), ["r1"]);
    }

    #[test]
    fn should_insert_read_and_replace_colonies() {
        let store = MemoryMetaStore::new();
        let mut stored = colony("col_1");
        assert!(!block_on(store.replace_colony(&stored)).unwrap());
        block_on(store.insert_colony(&stored)).unwrap();
        assert!(block_on(store.insert_colony(&stored)).is_err());
        stored.issue_url = Some("https://example.com/issues/1".into());
        assert!(block_on(store.replace_colony(&stored)).unwrap());
        assert_eq!(block_on(store.colony("col_1")).unwrap(), Some(stored));
        assert_eq!(block_on(store.colony("col_2")).unwrap(), None);
    }

    #[test]
    fn should_link_a_colony_to_an_issue_only_while_it_has_none() {
        let store = MemoryMetaStore::new();
        let now = at("2026-12-09T12:00:00Z");
        let first = "https://example.com/issues/1";
        assert!(!block_on(store.link_colony_issue("col_1", first, now)).unwrap());
        block_on(store.insert_colony(&colony("col_1"))).unwrap();
        assert!(block_on(store.link_colony_issue("col_1", first, now)).unwrap());
        let later = at("2026-12-09T12:01:00Z");
        let second = "https://example.com/issues/2";
        assert!(!block_on(store.link_colony_issue("col_1", second, later)).unwrap());
        let stored = block_on(store.colony("col_1")).unwrap().unwrap();
        assert_eq!(
            (stored.issue_url.as_deref(), stored.updated_at),
            (Some(first), now)
        );
    }

    #[test]
    fn should_count_ids_and_tokens_up_from_one() {
        let ids = SequentialIds::new();
        assert_eq!(ids.new_id("col_"), "col_1");
        assert_eq!(ids.new_token(), "token-2");
        assert_eq!(ids.new_id("tst_"), "tst_3");
    }

    #[test]
    fn should_find_expired_reports_and_tombstones_oldest_first_up_to_the_limit() {
        let store = MemoryMetaStore::new();
        for (id, status, received, reduced) in [
            ("r1", ReportStatus::Uploading, "2026-12-01T03:00:00Z", None),
            ("r2", ReportStatus::Uploading, "2026-12-01T01:00:00Z", None),
            ("r3", ReportStatus::Uploading, "2026-12-01T02:00:00Z", None),
            ("r4", ReportStatus::Uploading, "2026-12-09T10:00:00Z", None),
            ("r5", ReportStatus::New, "2026-12-01T00:00:00Z", None),
            (
                "r6",
                ReportStatus::Dismissed,
                "2026-11-01T00:00:00Z",
                Some("2026-11-02T00:00:00Z"),
            ),
            (
                "r7",
                ReportStatus::Filed,
                "2026-11-01T00:00:00Z",
                Some("2026-11-01T12:00:00Z"),
            ),
            (
                "r8",
                ReportStatus::Noted,
                "2026-11-01T00:00:00Z",
                Some("2026-12-09T00:00:00Z"),
            ),
        ] {
            let mut row = report(id);
            row.status = status;
            row.received_at = at(received);
            row.reduced_at = reduced.map(at);
            block_on(store.insert_report(&row, &[])).unwrap();
        }
        let ids = |rows: Vec<ReportRecord>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();
        let cutoff = at("2026-12-08T00:00:00Z");
        let uploading =
            block_on(store.reports_received_before(ReportStatus::Uploading, cutoff, 2)).unwrap();
        assert_eq!(ids(uploading), ["r2", "r3"]);
        let tombstones = block_on(store.tombstones_reduced_before(cutoff, 10)).unwrap();
        assert_eq!(ids(tombstones), ["r7", "r6"]);
        let one = block_on(store.tombstones_reduced_before(cutoff, 1)).unwrap();
        assert_eq!(ids(one), ["r7"]);
    }

    #[test]
    fn should_list_colonies_of_one_app_or_all_oldest_first() {
        let store = MemoryMetaStore::new();
        for (id, app_id, created) in [
            ("col_b", "awayteam", "2026-12-09T11:00:00Z"),
            ("col_a", "awayteam", "2026-12-09T10:00:00Z"),
            ("col_c", "other", "2026-12-09T09:00:00Z"),
        ] {
            let mut row = colony(id);
            row.app_id = app_id.to_owned();
            row.created_at = at(created);
            block_on(store.insert_colony(&row)).unwrap();
        }
        let ids = |rows: Vec<ColonyRecord>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();
        assert_eq!(
            ids(block_on(store.list_colonies(Some("awayteam"))).unwrap()),
            ["col_a", "col_b"]
        );
        assert_eq!(
            ids(block_on(store.list_colonies(None)).unwrap()),
            ["col_c", "col_a", "col_b"]
        );
    }

    #[test]
    fn should_replace_a_report_only_while_it_is_unreduced_and_unchanged() {
        let store = MemoryMetaStore::new();
        let seen = report("r1");
        assert!(!block_on(store.replace_report_if_current(&seen, seen.updated_at)).unwrap());
        block_on(store.insert_report(&seen, &[])).unwrap();
        let mut changed = seen.clone();
        changed.updated_at = at("2026-12-09T12:00:00Z");
        assert!(block_on(store.replace_report_if_current(&changed, seen.updated_at)).unwrap());
        assert!(!block_on(store.replace_report_if_current(&seen, seen.updated_at)).unwrap());
        let mut reduced = changed.clone();
        reduced.reduced_at = Some(changed.updated_at);
        block_on(store.replace_report(&reduced)).unwrap();
        assert!(!block_on(store.replace_report_if_current(&changed, changed.updated_at)).unwrap());
    }

    #[test]
    fn should_read_and_replace_a_tester() {
        let store = MemoryMetaStore::new();
        let mut stored = tester("tst_1", "aa");
        assert!(!block_on(store.replace_tester(&stored)).unwrap());
        block_on(store.insert_tester(&stored)).unwrap();
        stored.revoked_at = Some(at("2026-12-09T12:00:00Z"));
        assert!(block_on(store.replace_tester(&stored)).unwrap());
        assert_eq!(block_on(store.tester("tst_1")).unwrap(), Some(stored));
        assert_eq!(block_on(store.tester("tst_2")).unwrap(), None);
    }

    #[test]
    fn should_fail_every_meta_call_while_set_to_fail() {
        let store = MemoryMetaStore::new();
        store.set_failing(true);
        let now = at("2026-12-09T10:02:00Z");
        let errors = [
            block_on(store.insert_report(&report("r1"), &[])).map(|_| ()),
            block_on(store.report("r1")).map(|_| ()),
            block_on(store.replace_report(&report("r1"))).map(|_| ()),
            block_on(store.delete_report_if_current("r1", now)).map(|_| ()),
            block_on(store.attachments("r1")).map(|_| ()),
            block_on(store.mark_uploaded("r1", "att_1", now)).map(|_| ()),
            block_on(store.delete_attachments("r1")),
            block_on(store.report_times_since("tst_1", now)).map(|_| ()),
            block_on(store.insert_tester(&tester("tst_1", "aa"))),
            block_on(store.tester_by_token_hash("aa")).map(|_| ()),
            block_on(store.list_reports(&query(1))).map(|_| ()),
            block_on(store.insert_colony(&colony("col_1"))),
            block_on(store.colony("col_1")).map(|_| ()),
            block_on(store.replace_colony(&colony("col_1"))).map(|_| ()),
            block_on(store.link_colony_issue("col_1", "https://example.com/1", now)).map(|_| ()),
            block_on(store.replace_report_if_current(&report("r1"), now)).map(|_| ()),
            block_on(store.reports_received_before(ReportStatus::New, now, 1)).map(|_| ()),
            block_on(store.tombstones_reduced_before(now, 1)).map(|_| ()),
            block_on(store.list_colonies(None)).map(|_| ()),
            block_on(store.tester("tst_1")).map(|_| ()),
            block_on(store.replace_tester(&tester("tst_1", "aa"))).map(|_| ()),
        ];
        for result in errors {
            let error = result.unwrap_err();
            assert!(error.to_string().contains("meta store failed"), "{error}");
        }
        store.set_failing(false);
        assert!(block_on(store.report("r1")).is_ok());
    }

    #[test]
    fn should_put_get_and_delete_blobs() {
        let store = MemoryBlobStore::new();
        let blob = Blob {
            bytes: b"png".to_vec(),
            mime: "image/png".into(),
        };
        block_on(store.put("a/1.png", blob.clone())).unwrap();
        block_on(store.put("a/2.png", blob.clone())).unwrap();
        assert_eq!(block_on(store.get("a/1.png")).unwrap(), Some(blob));
        assert_eq!(store.keys(), ["a/1.png", "a/2.png"]);
        block_on(store.delete(&["a/1.png".into(), "a/9.png".into()])).unwrap();
        assert_eq!(store.keys(), ["a/2.png"]);
        assert_eq!(block_on(store.get("a/1.png")).unwrap(), None);
    }

    #[test]
    fn should_fail_every_blob_call_while_set_to_fail() {
        let store = MemoryBlobStore::new();
        store.set_failing(true);
        let blob = Blob {
            bytes: vec![],
            mime: "text/plain".into(),
        };
        let errors = [
            block_on(store.put("k", blob)),
            block_on(store.get("k")).map(|_| ()),
            block_on(store.delete(&["k".into()])),
        ];
        for result in errors {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("blob store failed")
            );
        }
        store.set_failing(false);
        assert!(block_on(store.get("k")).unwrap().is_none());
    }
}
