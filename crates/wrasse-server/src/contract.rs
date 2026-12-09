// SPDX-License-Identifier: MIT OR Apache-2.0
//! The contract every `MetaStore` and `BlobStore` must keep (Task 3.3). The handlers rely on
//! these behaviours, so each host runs the suite against its own stores: the in-memory stores
//! in this crate's tests, D1 and R2 in `wrasse-worker` under `wrangler dev`, and any
//! self-hosted store in its own tests.
//!
//! The suite is plain async code over the ports, so a host runs it on its own runtime. It needs
//! an empty store and leaves its rows behind. Every record it writes satisfies the schema in
//! `migrations/0001_init.sql`, timestamps have millisecond precision, and tester token hashes
//! are 64 hex characters, so a SQL store can run it unchanged.
//!
//! ```
//! use wrasse_server::contract::{check_blob_store, check_meta_store};
//! use wrasse_server::memory::{MemoryBlobStore, MemoryMetaStore, block_on};
//!
//! block_on(check_meta_store(&MemoryMetaStore::new())).unwrap();
//! block_on(check_blob_store(&MemoryBlobStore::new())).unwrap();
//! ```

use std::fmt::Debug;

use jiff::Timestamp;
use wrasse_core::report::{AttachmentKind, Channel, Os, Severity};

use crate::model::{
    AttachmentRecord, ColonyRecord, ReportContents, ReportQuery, ReportRecord, TesterRecord,
};
use crate::ports::{Blob, BlobStore, Insert, MetaStore, StoreError};
use crate::status::ReportStatus;

/// The first check a store failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("store contract check {check:?} failed: {detail}")]
pub struct ContractFailure {
    /// What was checked, such as `"insert_report refuses a duplicate id"`.
    pub check: &'static str,
    /// What the store did instead.
    pub detail: String,
}

impl From<StoreError> for ContractFailure {
    fn from(error: StoreError) -> Self {
        Self {
            check: "every store call succeeds",
            detail: error.to_string(),
        }
    }
}

/// The checks of one run: it keeps the first one the store broke and lets the rest run, so
/// each check is one statement.
#[derive(Debug, Default)]
struct Checks {
    first_failure: Option<ContractFailure>,
}

impl Checks {
    /// Records `check` as broken unless `is_kept`, with `detail` saying what the store did.
    fn expect(&mut self, check: &'static str, is_kept: bool, detail: String) {
        if !is_kept && self.first_failure.is_none() {
            self.first_failure = Some(ContractFailure { check, detail });
        }
    }

    /// Records `check` as broken unless `actual` equals `expected`.
    fn expect_eq<T: PartialEq + Debug>(&mut self, check: &'static str, actual: &T, expected: &T) {
        self.expect(
            check,
            actual == expected,
            format!("got {actual:?}, expected {expected:?}"),
        );
    }

    /// The first broken check, if any.
    fn finish(self) -> Result<(), ContractFailure> {
        self.first_failure.map_or(Ok(()), Err)
    }
}

fn at(text: &str) -> Timestamp {
    // The suite's own literals, all valid; a host never reaches the fallback.
    text.parse().unwrap_or(Timestamp::UNIX_EPOCH)
}

fn tester(id: &str, token_hash_digit: char) -> TesterRecord {
    TesterRecord {
        id: id.to_owned(),
        app_id: "contract".to_owned(),
        name: "Contract tester".to_owned(),
        token_hash: token_hash_digit.to_string().repeat(64),
        created_at: at("2026-12-01T00:00:00Z"),
        revoked_at: None,
    }
}

fn open_report(id: &str, received_at: &str) -> ReportRecord {
    ReportRecord {
        id: id.to_owned(),
        app_id: "contract".to_owned(),
        tester_id: "tst_contract_1".to_owned(),
        status: ReportStatus::New,
        kind: "bug".to_owned(),
        severity: Some(Severity::Annoying),
        created_at: at("2026-12-01T00:00:00.250Z"),
        received_at: at(received_at),
        updated_at: at(received_at),
        reduced_at: None,
        app_version: "1.4.0".to_owned(),
        app_build: "212".to_owned(),
        app_commit: "9f2c1ab".to_owned(),
        app_channel: Channel::Testflight,
        contents: Some(ReportContents {
            os: Os::Ios,
            os_version: "18.2".to_owned(),
            device: "iPhone16,1".to_owned(),
            route: "forecast/detail".to_owned(),
            note: "Forecast card overlaps the tab bar".to_owned(),
            payload: "{\"schema\":1}".to_owned(),
            triage_note: None,
        }),
        colony_id: None,
        issue_url: None,
    }
}

fn tombstone(mut report: ReportRecord, reduced_at: &str) -> ReportRecord {
    report.status = ReportStatus::Dismissed;
    report.reduced_at = Some(at(reduced_at));
    report.updated_at = at(reduced_at);
    report.contents = None;
    report
}

fn attachment(report_id: &str, id: &str) -> AttachmentRecord {
    AttachmentRecord {
        report_id: report_id.to_owned(),
        id: id.to_owned(),
        kind: AttachmentKind::Screenshot,
        mime: "image/png".to_owned(),
        bytes: 3,
        annotated: true,
        blob_key: format!("contract/2026/12/{report_id}/{id}.png"),
        uploaded_at: None,
    }
}

fn colony(id: &str, app_id: &str, created_at: &str) -> ColonyRecord {
    ColonyRecord {
        id: id.to_owned(),
        app_id: app_id.to_owned(),
        title: "Forecast card overlaps tab bar".to_owned(),
        issue_url: None,
        created_at: at(created_at),
        updated_at: at(created_at),
    }
}

fn ids(reports: &[ReportRecord]) -> Vec<&str> {
    reports.iter().map(|report| report.id.as_str()).collect()
}

/// Runs every `MetaStore` check against an empty store.
///
/// # Errors
/// The first [`ContractFailure`]: a check the store broke, or a store call that failed.
pub async fn check_meta_store(store: &impl MetaStore) -> Result<(), ContractFailure> {
    let mut checks = Checks::default();
    check_testers(store, &mut checks).await?;
    check_report_rows(store, &mut checks).await?;
    check_conditional_writes(store, &mut checks).await?;
    check_report_queries(store, &mut checks).await?;
    check_colonies(store, &mut checks).await?;
    checks.finish()
}

async fn check_testers(store: &impl MetaStore, checks: &mut Checks) -> Result<(), ContractFailure> {
    let mut first = tester("tst_contract_1", 'a');
    store.insert_tester(&first).await?;
    store.insert_tester(&tester("tst_contract_2", 'b')).await?;
    checks.expect(
        "insert_tester refuses a duplicate id",
        store
            .insert_tester(&tester("tst_contract_1", 'c'))
            .await
            .is_err(),
        "a second tester with the same id was stored".to_owned(),
    );
    checks.expect(
        "insert_tester refuses a duplicate token hash",
        store
            .insert_tester(&tester("tst_contract_3", 'a'))
            .await
            .is_err(),
        "a second tester with the same token hash was stored".to_owned(),
    );
    let by_hash = store.tester_by_token_hash(&"a".repeat(64)).await?;
    checks.expect_eq(
        "tester_by_token_hash finds the tester",
        &by_hash,
        &Some(first.clone()),
    );
    let missing = store.tester_by_token_hash(&"f".repeat(64)).await?;
    checks.expect_eq(
        "tester_by_token_hash misses an unknown hash",
        &missing,
        &None,
    );
    first.revoked_at = Some(at("2026-12-02T00:00:00.500Z"));
    let is_replaced = store.replace_tester(&first).await?;
    checks.expect_eq("replace_tester replaces a tester", &is_replaced, &true);
    let read = store.tester("tst_contract_1").await?;
    checks.expect_eq(
        "tester reads the replaced tester",
        &read,
        &Some(first.clone()),
    );
    let is_replaced = store.replace_tester(&tester("tst_contract_9", 'e')).await?;
    checks.expect_eq(
        "replace_tester misses an unknown tester",
        &is_replaced,
        &false,
    );
    let missing = store.tester("tst_contract_9").await?;
    checks.expect_eq("tester misses an unknown id", &missing, &None);
    Ok(())
}

async fn check_report_rows(
    store: &impl MetaStore,
    checks: &mut Checks,
) -> Result<(), ContractFailure> {
    let report = open_report("rpt_contract_rows", "2026-12-01T10:00:00Z");
    let rows = [
        attachment(&report.id, "att_2"),
        attachment(&report.id, "att_1"),
    ];
    let inserted = store.insert_report(&report, &rows).await?;
    checks.expect_eq(
        "insert_report stores a new report",
        &inserted,
        &Insert::Inserted,
    );
    let mut changed = report.clone();
    "idea".clone_into(&mut changed.kind);
    let again = store.insert_report(&changed, &[]).await?;
    checks.expect_eq(
        "insert_report refuses a duplicate id",
        &again,
        &Insert::AlreadyExists,
    );
    let read = store.report(&report.id).await?;
    checks.expect_eq(
        "report reads back exactly what was inserted",
        &read,
        &Some(report.clone()),
    );
    let missing = store.report("rpt_contract_missing").await?;
    checks.expect_eq("report misses an unknown id", &missing, &None);
    let read_rows = store.attachments(&report.id).await?;
    let mut expected_rows = vec![rows[1].clone(), rows[0].clone()];
    checks.expect_eq(
        "attachments lists a report's rows in id order",
        &read_rows,
        &expected_rows,
    );
    let uploaded_at = at("2026-12-01T10:00:01.125Z");
    let is_marked = store
        .mark_uploaded(&report.id, "att_1", uploaded_at)
        .await?;
    checks.expect_eq("mark_uploaded marks a row", &is_marked, &true);
    let is_marked = store
        .mark_uploaded(&report.id, "att_9", uploaded_at)
        .await?;
    checks.expect_eq("mark_uploaded misses an unknown row", &is_marked, &false);
    expected_rows[0].uploaded_at = Some(uploaded_at);
    let read_rows = store.attachments(&report.id).await?;
    checks.expect_eq(
        "mark_uploaded sets only that row's time",
        &read_rows,
        &expected_rows,
    );
    let mut triaged = report.clone();
    triaged.status = ReportStatus::Triaged;
    triaged.updated_at = at("2026-12-01T11:00:00Z");
    let is_replaced = store.replace_report(&triaged).await?;
    checks.expect_eq("replace_report replaces a report", &is_replaced, &true);
    let read = store.report(&report.id).await?;
    checks.expect_eq(
        "report reads the replaced report",
        &read,
        &Some(triaged.clone()),
    );
    let unknown = open_report("rpt_contract_missing", "2026-12-01T10:00:00Z");
    let is_replaced = store.replace_report(&unknown).await?;
    checks.expect_eq(
        "replace_report misses an unknown report",
        &is_replaced,
        &false,
    );
    store.delete_attachments(&report.id).await?;
    let read_rows = store.attachments(&report.id).await?;
    checks.expect_eq("delete_attachments drops the rows", &read_rows, &Vec::new());
    let read = store.report(&report.id).await?;
    checks.expect_eq("delete_attachments keeps the report", &read, &Some(triaged));
    Ok(())
}

async fn check_conditional_writes(
    store: &impl MetaStore,
    checks: &mut Checks,
) -> Result<(), ContractFailure> {
    let report = open_report("rpt_contract_cas", "2026-12-01T12:00:00Z");
    store
        .insert_report(&report, &[attachment(&report.id, "att_1")])
        .await?;
    let seen = report.updated_at;
    let mut first = report.clone();
    first.status = ReportStatus::Triaged;
    first.updated_at = at("2026-12-01T12:00:00.001Z");
    let is_written = store.replace_report_if_current(&first, seen).await?;
    checks.expect_eq(
        "replace_report_if_current writes over the row it saw",
        &is_written,
        &true,
    );
    let mut stale = report.clone();
    "idea".clone_into(&mut stale.kind);
    stale.updated_at = at("2026-12-01T12:00:00.002Z");
    let is_written = store.replace_report_if_current(&stale, seen).await?;
    checks.expect_eq(
        "replace_report_if_current refuses a stale write",
        &is_written,
        &false,
    );
    let reduced = tombstone(first.clone(), "2026-12-01T12:00:01Z");
    let is_written = store
        .replace_report_if_current(&reduced, first.updated_at)
        .await?;
    checks.expect_eq(
        "replace_report_if_current reduces the row it saw",
        &is_written,
        &true,
    );
    let mut revived = first.clone();
    revived.updated_at = reduced.updated_at;
    let is_written = store
        .replace_report_if_current(&revived, reduced.updated_at)
        .await?;
    checks.expect_eq(
        "replace_report_if_current never writes over a tombstone",
        &is_written,
        &false,
    );
    let read = store.report(&report.id).await?;
    checks.expect_eq(
        "a refused conditional write changes nothing",
        &read,
        &Some(reduced.clone()),
    );
    let is_deleted = store.delete_report_if_current(&report.id, seen).await?;
    checks.expect_eq(
        "delete_report_if_current refuses a stale delete",
        &is_deleted,
        &false,
    );
    let is_deleted = store
        .delete_report_if_current(&report.id, reduced.updated_at)
        .await?;
    checks.expect_eq(
        "delete_report_if_current deletes the row it saw",
        &is_deleted,
        &true,
    );
    let read = store.report(&report.id).await?;
    checks.expect_eq("delete_report_if_current removes the report", &read, &None);
    let read_rows = store.attachments(&report.id).await?;
    checks.expect_eq(
        "delete_report_if_current removes the attachment rows",
        &read_rows,
        &Vec::new(),
    );
    let is_deleted = store
        .delete_report_if_current(&report.id, reduced.updated_at)
        .await?;
    checks.expect_eq(
        "delete_report_if_current misses a deleted report",
        &is_deleted,
        &false,
    );
    Ok(())
}

async fn check_report_queries(
    store: &impl MetaStore,
    checks: &mut Checks,
) -> Result<(), ContractFailure> {
    let mut rows = vec![
        open_report("rpt_q_a", "2026-11-01T00:00:00Z"),
        open_report("rpt_q_b", "2026-11-01T00:00:00Z"),
        open_report("rpt_q_c", "2026-11-02T00:00:00Z"),
        open_report("rpt_q_d", "2026-11-03T00:00:00Z"),
        tombstone(
            open_report("rpt_q_e", "2026-10-01T00:00:00Z"),
            "2026-10-05T00:00:00Z",
        ),
        tombstone(
            open_report("rpt_q_f", "2026-10-02T00:00:00Z"),
            "2026-10-03T00:00:00Z",
        ),
    ];
    for row in &mut rows {
        "queries".clone_into(&mut row.app_id);
    }
    "idea".clone_into(&mut rows[1].kind);
    rows[1].severity = None;
    rows[2].status = ReportStatus::Uploading;
    "213".clone_into(&mut rows[3].app_build);
    "tst_contract_2".clone_into(&mut rows[3].tester_id);
    for row in &rows {
        store.insert_report(row, &[]).await?;
    }
    let everything = ReportQuery {
        status: None,
        app_id: Some("queries".to_owned()),
        kind: None,
        build: None,
        since: Some(at("2026-09-01T00:00:00Z")),
        after: None,
        limit: 100,
    };
    let page = store.list_reports(&everything).await?;
    checks.expect_eq(
        "list_reports orders by received time, then id",
        &ids(&page),
        &vec![
            "rpt_q_e", "rpt_q_f", "rpt_q_a", "rpt_q_b", "rpt_q_c", "rpt_q_d",
        ],
    );
    let first_page = ReportQuery {
        limit: 2,
        since: Some(at("2026-11-01T00:00:00Z")),
        ..everything.clone()
    };
    let page = store.list_reports(&first_page).await?;
    checks.expect_eq(
        "list_reports keeps to the limit and the since bound",
        &ids(&page),
        &vec!["rpt_q_a", "rpt_q_b"],
    );
    let next_page = ReportQuery {
        after: Some((at("2026-11-01T00:00:00Z"), "rpt_q_a".to_owned())),
        ..first_page.clone()
    };
    let page = store.list_reports(&next_page).await?;
    checks.expect_eq(
        "list_reports continues after the cursor, breaking ties by id",
        &ids(&page),
        &vec!["rpt_q_b", "rpt_q_c"],
    );
    check_report_filters(store, &everything, checks).await?;
    check_expiry_queries(store, checks).await
}

/// Each `list_reports` filter alone, over the rows `check_report_queries` inserted.
async fn check_report_filters(
    store: &impl MetaStore,
    everything: &ReportQuery,
    checks: &mut Checks,
) -> Result<(), ContractFailure> {
    let filtered = [
        (
            ReportQuery {
                status: Some(ReportStatus::Uploading),
                ..everything.clone()
            },
            vec!["rpt_q_c"],
        ),
        (
            ReportQuery {
                kind: Some("idea".to_owned()),
                ..everything.clone()
            },
            vec!["rpt_q_b"],
        ),
        (
            ReportQuery {
                build: Some("213".to_owned()),
                ..everything.clone()
            },
            vec!["rpt_q_d"],
        ),
        (
            ReportQuery {
                app_id: Some("other".to_owned()),
                ..everything.clone()
            },
            vec![],
        ),
    ];
    for (query, expected) in &filtered {
        let page = store.list_reports(query).await?;
        checks.expect_eq(
            "list_reports applies the status, kind, build and app filters",
            &ids(&page),
            expected,
        );
    }
    Ok(())
}

/// The rate-limit and expiry queries, over the rows `check_report_queries` inserted.
async fn check_expiry_queries(
    store: &impl MetaStore,
    checks: &mut Checks,
) -> Result<(), ContractFailure> {
    let times = store
        .report_times_since("tst_contract_1", at("2026-11-01T00:00:00Z"))
        .await?;
    checks.expect_eq(
        "report_times_since lists one tester's times from the bound on, oldest first",
        &times,
        &vec![
            at("2026-11-01T00:00:00Z"),
            at("2026-11-01T00:00:00Z"),
            at("2026-11-02T00:00:00Z"),
            at("2026-12-01T10:00:00Z"),
        ],
    );
    let stale = store
        .reports_received_before(ReportStatus::New, at("2026-11-03T00:00:00Z"), 10)
        .await?;
    checks.expect_eq(
        "reports_received_before lists one status before the bound, oldest first",
        &ids(&stale),
        &vec!["rpt_q_a", "rpt_q_b"],
    );
    let one = store
        .reports_received_before(ReportStatus::New, at("2026-11-04T00:00:00Z"), 1)
        .await?;
    checks.expect_eq(
        "reports_received_before keeps to the limit",
        &ids(&one),
        &vec!["rpt_q_a"],
    );
    let old = store
        .tombstones_reduced_before(at("2026-10-05T00:00:00Z"), 10)
        .await?;
    checks.expect_eq(
        "tombstones_reduced_before lists tombstones reduced before the bound, oldest first",
        &ids(&old),
        &vec!["rpt_q_f"],
    );
    let old = store
        .tombstones_reduced_before(at("2026-10-06T00:00:00Z"), 1)
        .await?;
    checks.expect_eq(
        "tombstones_reduced_before keeps to the limit",
        &ids(&old),
        &vec!["rpt_q_f"],
    );
    Ok(())
}

async fn check_colonies(
    store: &impl MetaStore,
    checks: &mut Checks,
) -> Result<(), ContractFailure> {
    let rows = [
        colony("col_contract_b", "contract", "2026-12-01T02:00:00Z"),
        colony("col_contract_a", "contract", "2026-12-01T01:00:00Z"),
        colony("col_contract_c", "other", "2026-12-01T00:00:00Z"),
    ];
    for row in &rows {
        store.insert_colony(row).await?;
    }
    checks.expect(
        "insert_colony refuses a duplicate id",
        store.insert_colony(&rows[0]).await.is_err(),
        "a second colony with the same id was stored".to_owned(),
    );
    let listed: Vec<String> = store
        .list_colonies(Some("contract"))
        .await?
        .into_iter()
        .map(|row| row.id)
        .collect();
    checks.expect_eq(
        "list_colonies lists one app's colonies, oldest first",
        &listed,
        &vec!["col_contract_a".to_owned(), "col_contract_b".to_owned()],
    );
    let listed: Vec<String> = store
        .list_colonies(None)
        .await?
        .into_iter()
        .map(|row| row.id)
        .collect();
    checks.expect_eq(
        "list_colonies lists every colony, oldest first",
        &listed,
        &vec![
            "col_contract_c".to_owned(),
            "col_contract_a".to_owned(),
            "col_contract_b".to_owned(),
        ],
    );
    let mut renamed = rows[0].clone();
    "Tab bar overlap".clone_into(&mut renamed.title);
    renamed.updated_at = at("2026-12-02T00:00:00Z");
    let is_replaced = store.replace_colony(&renamed).await?;
    checks.expect_eq("replace_colony replaces a colony", &is_replaced, &true);
    let read = store.colony(&renamed.id).await?;
    checks.expect_eq(
        "colony reads the replaced colony",
        &read,
        &Some(renamed.clone()),
    );
    let is_replaced = store
        .replace_colony(&colony(
            "col_contract_9",
            "contract",
            "2026-12-01T00:00:00Z",
        ))
        .await?;
    checks.expect_eq(
        "replace_colony misses an unknown colony",
        &is_replaced,
        &false,
    );
    let missing = store.colony("col_contract_9").await?;
    checks.expect_eq("colony misses an unknown id", &missing, &None);
    check_colony_links(store, renamed, checks).await
}

/// `link_colony_issue` over the colony `check_colonies` renamed.
async fn check_colony_links(
    store: &impl MetaStore,
    mut renamed: ColonyRecord,
    checks: &mut Checks,
) -> Result<(), ContractFailure> {
    let linked_at = at("2026-12-03T00:00:00Z");
    let first_issue = "https://example.com/issues/1";
    let is_linked = store
        .link_colony_issue(&renamed.id, first_issue, linked_at)
        .await?;
    checks.expect_eq(
        "link_colony_issue links an unlinked colony",
        &is_linked,
        &true,
    );
    let is_linked = store
        .link_colony_issue(
            &renamed.id,
            "https://example.com/issues/2",
            at("2026-12-04T00:00:00Z"),
        )
        .await?;
    checks.expect_eq("link_colony_issue keeps the first link", &is_linked, &false);
    let is_linked = store
        .link_colony_issue("col_contract_9", first_issue, linked_at)
        .await?;
    checks.expect_eq(
        "link_colony_issue misses an unknown colony",
        &is_linked,
        &false,
    );
    renamed.issue_url = Some(first_issue.to_owned());
    renamed.updated_at = linked_at;
    let read = store.colony(&renamed.id).await?;
    checks.expect_eq(
        "link_colony_issue sets the link and the update time",
        &read,
        &Some(renamed),
    );
    Ok(())
}

/// Runs every `BlobStore` check against an empty store.
///
/// # Errors
/// The first [`ContractFailure`]: a check the store broke, or a store call that failed.
pub async fn check_blob_store(store: &impl BlobStore) -> Result<(), ContractFailure> {
    let mut checks = Checks::default();
    let key = "contract/2026/12/rpt_contract/att_1.png".to_owned();
    let other = "contract/2026/12/rpt_contract/att_2.txt".to_owned();
    let missing = store.get(&key).await?;
    checks.expect_eq("get misses a key with no file", &missing, &None);
    let first = Blob {
        bytes: vec![0x89, b'P', b'N', b'G', 0, 255],
        mime: "image/png".to_owned(),
    };
    store.put(&key, first.clone()).await?;
    let read = store.get(&key).await?;
    checks.expect_eq(
        "get reads back the bytes and the MIME type",
        &read,
        &Some(first),
    );
    let second = Blob {
        bytes: b"replaced".to_vec(),
        mime: "text/plain".to_owned(),
    };
    store.put(&key, second.clone()).await?;
    let read = store.get(&key).await?;
    checks.expect_eq("put replaces a file at the key", &read, &Some(second));
    let kept = Blob {
        bytes: Vec::new(),
        mime: "text/plain".to_owned(),
    };
    store.put(&other, kept.clone()).await?;
    store
        .delete(&[key.clone(), "contract/never-written".to_owned()])
        .await?;
    let read = store.get(&key).await?;
    checks.expect_eq("delete removes the files named", &read, &None);
    let read = store.get(&other).await?;
    checks.expect_eq(
        "delete keeps files it was not given, even empty ones",
        &read,
        &Some(kept),
    );
    store.delete(&[]).await?;
    store.delete(&[key]).await?;
    checks.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{MemoryBlobStore, MemoryMetaStore, block_on};

    #[test]
    fn should_hold_the_in_memory_stores_to_the_contract() {
        assert_eq!(block_on(check_meta_store(&MemoryMetaStore::new())), Ok(()));
        assert_eq!(block_on(check_blob_store(&MemoryBlobStore::new())), Ok(()));
    }

    #[test]
    fn should_report_a_failing_store_as_a_failed_call() {
        let meta = MemoryMetaStore::new();
        meta.set_failing(true);
        let failure = block_on(check_meta_store(&meta)).unwrap_err();
        assert_eq!(failure.check, "every store call succeeds");
        assert!(
            failure.to_string().contains("meta store failed"),
            "{failure}"
        );
        let blobs = MemoryBlobStore::new();
        blobs.set_failing(true);
        let failure = block_on(check_blob_store(&blobs)).unwrap_err();
        assert!(failure.detail.contains("blob store failed"), "{failure}");
    }

    #[test]
    fn should_name_the_first_broken_check_and_what_the_store_did() {
        let mut checks = Checks::default();
        checks.expect_eq("insert_report stores a new report", &1, &1);
        checks.expect_eq("insert_report stores a new report", &1, &2);
        checks.expect("report misses an unknown id", false, "found one".to_owned());
        let failure = checks.finish().unwrap_err();
        assert_eq!(
            failure.to_string(),
            "store contract check \"insert_report stores a new report\" failed: got 1, expected 2"
        );
    }
}
