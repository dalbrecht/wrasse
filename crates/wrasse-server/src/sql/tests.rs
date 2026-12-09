// SPDX-License-Identifier: MIT OR Apache-2.0
//! The SQL store against a real SQLite with `migrations/` applied, the engine D1 runs.
// The SQLite calls are synchronous; the port is async because D1 is.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::unused_async_trait_impl
)]

use std::cell::{Cell, RefCell};

use rusqlite::Connection;
use rusqlite::types::{Value as SqliteValue, ValueRef};

use super::*;
use crate::contract::check_meta_store;
use crate::memory::block_on;

/// SQLite in memory, as a host's [`SqlDatabase`] would wrap it, with two hooks: fail every
/// call, and run some SQL just before the next batch (another request getting there first).
struct SqliteDatabase {
    connection: Connection,
    is_failing: Cell<bool>,
    before_next_batch: RefCell<Option<String>>,
}

impl SqliteDatabase {
    fn migrated() -> Self {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .unwrap();
        connection
            .execute_batch(include_str!("../../../../migrations/0001_init.sql"))
            .unwrap();
        Self {
            connection,
            is_failing: Cell::new(false),
            before_next_batch: RefCell::new(None),
        }
    }

    fn check(&self) -> Result<(), StoreError> {
        if self.is_failing.get() {
            return Err(failure("the database is unreachable"));
        }
        Ok(())
    }

    fn raw(&self, sql: &str) {
        self.connection.execute_batch(sql).unwrap();
    }
}

fn failure(reason: impl std::fmt::Display) -> StoreError {
    StoreError::Unavailable {
        store: "meta",
        reason: reason.to_string(),
    }
}

fn to_sqlite(value: &Value) -> SqliteValue {
    match value {
        Value::Null => SqliteValue::Null,
        Value::Number(number) => SqliteValue::Integer(number.as_i64().unwrap()),
        Value::String(text) => SqliteValue::Text(text.clone()),
        other => panic!("the store bound {other}, which is not null, an integer or text"),
    }
}

fn from_sqlite(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => Value::from(number),
        ValueRef::Text(text) => Value::from(String::from_utf8_lossy(text).into_owned()),
        other => panic!("the schema stores no {other:?}"),
    }
}

impl SqlDatabase for SqliteDatabase {
    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<SqlRow>, StoreError> {
        self.check()?;
        let mut statement = self.connection.prepare(sql).map_err(failure)?;
        let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
        let params = rusqlite::params_from_iter(params.iter().map(to_sqlite));
        let mut rows = statement.query(params).map_err(failure)?;
        let mut result = Vec::new();
        while let Some(row) = rows.next().map_err(failure)? {
            let mut map = SqlRow::new();
            for (index, name) in names.iter().enumerate() {
                map.insert(name.clone(), from_sqlite(row.get_ref(index).unwrap()));
            }
            result.push(map);
        }
        Ok(result)
    }

    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, StoreError> {
        self.check()?;
        let params = rusqlite::params_from_iter(params.iter().map(to_sqlite));
        let changed = self.connection.execute(sql, params).map_err(failure)?;
        Ok(u64::try_from(changed).unwrap())
    }

    async fn execute_batch(&self, statements: &[(&str, Vec<Value>)]) -> Result<(), StoreError> {
        self.check()?;
        if let Some(sql) = self.before_next_batch.take() {
            self.raw(&sql);
        }
        let transaction = self.connection.unchecked_transaction().map_err(failure)?;
        for (sql, params) in statements {
            let params = rusqlite::params_from_iter(params.iter().map(to_sqlite));
            transaction.execute(sql, params).map_err(failure)?;
        }
        transaction.commit().map_err(failure)
    }
}

fn store() -> SqlMetaStore<SqliteDatabase> {
    SqlMetaStore::new(SqliteDatabase::migrated())
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

const TOKEN_HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn tester() -> TesterRecord {
    TesterRecord {
        id: "tst_1".into(),
        app_id: "example".into(),
        name: "Ada".into(),
        token_hash: TOKEN_HASH.into(),
        created_at: at("2026-12-09T10:00:00Z"),
        revoked_at: None,
    }
}

fn report(id: &str) -> ReportRecord {
    ReportRecord {
        id: id.into(),
        app_id: "example".into(),
        tester_id: "tst_1".into(),
        status: ReportStatus::Uploading,
        kind: "bug".into(),
        severity: Some(Severity::Annoying),
        created_at: at("2026-12-09T10:00:00Z"),
        received_at: at("2026-12-09T10:00:01.5Z"),
        updated_at: at("2026-12-09T10:00:01.5Z"),
        reduced_at: None,
        app_version: "1.0".into(),
        app_build: "7".into(),
        app_commit: "abc1234".into(),
        app_channel: Channel::PlayInternal,
        contents: Some(ReportContents {
            os: Os::Android,
            os_version: "16".into(),
            device: "Pixel".into(),
            route: "settings".into(),
            note: "It froze".into(),
            payload: "{}".into(),
            triage_note: None,
        }),
        colony_id: None,
        issue_url: None,
    }
}

fn attachment(report_id: &str, id: &str, bytes: u64) -> AttachmentRecord {
    AttachmentRecord {
        report_id: report_id.into(),
        id: id.into(),
        kind: AttachmentKind::Screenshot,
        mime: "image/png".into(),
        bytes,
        annotated: true,
        blob_key: format!("example/2026/12/{report_id}/{id}.png"),
        uploaded_at: None,
    }
}

fn seeded() -> SqlMetaStore<SqliteDatabase> {
    let store = store();
    block_on(store.insert_tester(&tester())).unwrap();
    store
}

#[test]
fn should_hold_the_sql_store_to_the_contract_on_sqlite() {
    block_on(check_meta_store(&store())).unwrap();
}

#[test]
fn should_store_times_with_milliseconds_so_text_order_is_time_order() {
    assert_eq!(
        time_text(at("2026-12-09T10:00:01Z")),
        "2026-12-09T10:00:01.000Z"
    );
    assert_eq!(
        time_text(at("2026-12-09T10:00:01.25Z")),
        "2026-12-09T10:00:01.250Z"
    );
    let store = seeded();
    block_on(store.insert_report(&report("r1"), &[])).unwrap();
    let rows = block_on(store.database().query(
        "SELECT received_at, severity, app_channel, os FROM reports",
        &[],
    ))
    .unwrap();
    assert_eq!(
        Value::Object(rows[0].clone()),
        serde_json::json!({
            "received_at": "2026-12-09T10:00:01.500Z",
            "severity": "annoying",
            "app_channel": "play-internal",
            "os": "android",
        })
    );
}

#[test]
fn should_say_already_exists_when_another_request_stores_the_id_first() {
    let store = seeded();
    let first = report("r1");
    let insert_first = format!(
        "INSERT INTO reports (id, app_id, tester_id, status, kind, created_at, received_at, \
         updated_at, app_version, app_build, app_commit, app_channel, payload) VALUES ('r1', \
         'example', 'tst_1', 'uploading', 'bug', '{t}', '{t}', '{t}', '1.0', '7', 'abc1234', \
         'dev', '{{}}')",
        t = "2026-12-09T09:00:00.000Z"
    );
    store
        .database()
        .before_next_batch
        .replace(Some(insert_first));
    let outcome = block_on(store.insert_report(&first, &[attachment("r1", "a1", 10)])).unwrap();
    assert_eq!(outcome, Insert::AlreadyExists);
    assert_eq!(block_on(store.attachments("r1")).unwrap(), []);
}

#[test]
fn should_store_nothing_when_one_attachment_row_is_refused() {
    let store = seeded();
    let too_big = attachment("r1", "a2", 30_000_000);
    let error =
        block_on(store.insert_report(&report("r1"), &[attachment("r1", "a1", 10), too_big]))
            .unwrap_err();
    assert!(
        error.to_string().contains("CHECK constraint failed"),
        "{error}"
    );
    assert_eq!(block_on(store.report("r1")).unwrap(), None);
    assert_eq!(block_on(store.attachments("r1")).unwrap(), []);
}

#[test]
fn should_refuse_a_report_row_that_breaks_the_stored_form() {
    let store = seeded();
    block_on(store.insert_report(&report("r1"), &[attachment("r1", "a1", 10)])).unwrap();
    store
        .database()
        .raw("UPDATE reports SET device = NULL WHERE id = 'r1'");
    let error = block_on(store.report("r1")).unwrap_err();
    assert!(
        error.to_string().contains("lacks a device field"),
        "{error}"
    );

    store
        .database()
        .raw("UPDATE reports SET device = 'Pixel', created_at = 'yesterday' WHERE id = 'r1'");
    let error = block_on(store.report("r1")).unwrap_err();
    assert!(
        error.to_string().contains("\"yesterday\" did not parse"),
        "{error}"
    );

    store
        .database()
        .raw("UPDATE attachments SET uploaded_at = 'later' WHERE report_id = 'r1'");
    let error = block_on(store.attachments("r1")).unwrap_err();
    assert!(
        error.to_string().contains("\"later\" did not parse"),
        "{error}"
    );
}

#[test]
fn should_refuse_a_row_whose_values_have_the_wrong_type() {
    let mut row = block_on(store().database().query(
        "SELECT 'r1' AS report_id, 'a1' AS id, 'logs' AS type, 'text/plain' AS mime, \
         0 AS annotated, 'k' AS blob_key, NULL AS uploaded_at",
        &[],
    ))
    .unwrap()
    .remove(0);
    row.insert("bytes".into(), serde_json::json!(1.5));
    let error = decode::<AttachmentRow>(row).err().unwrap();
    assert!(error.to_string().contains("did not decode"), "{error}");
}

#[test]
fn should_refuse_stored_tester_colony_and_rate_limit_times_that_do_not_parse() {
    let store = seeded();
    let colony = ColonyRecord {
        id: "col_1".into(),
        app_id: "example".into(),
        title: "Freezes".into(),
        issue_url: None,
        created_at: at("2026-12-09T10:00:00Z"),
        updated_at: at("2026-12-09T10:00:00Z"),
    };
    block_on(store.insert_colony(&colony)).unwrap();
    block_on(store.insert_report(&report("r1"), &[])).unwrap();
    store.database().raw(
        "UPDATE testers SET created_at = 'then'; UPDATE colonies SET updated_at = 'then'; \
         UPDATE reports SET received_at = 'then'",
    );
    assert!(block_on(store.tester("tst_1")).is_err());
    assert!(block_on(store.colony("col_1")).is_err());
    let times = block_on(store.report_times_since("tst_1", at("2026-01-01T00:00:00Z")));
    assert!(
        times
            .unwrap_err()
            .to_string()
            .contains("\"then\" did not parse")
    );
}

#[test]
fn should_pass_on_every_database_failure() {
    let store = seeded();
    let report = report("r1");
    let now = at("2026-12-09T11:00:00Z");
    store.database().is_failing.set(true);
    let query = ReportQuery {
        status: None,
        app_id: None,
        kind: None,
        build: None,
        since: None,
        after: None,
        limit: 10,
    };
    let colony = ColonyRecord {
        id: "col_1".into(),
        app_id: "example".into(),
        title: "Freezes".into(),
        issue_url: None,
        created_at: now,
        updated_at: now,
    };
    let failures = [
        block_on(store.insert_report(&report, &[])).err(),
        block_on(store.report("r1")).err(),
        block_on(store.list_reports(&query)).err(),
        block_on(store.replace_report(&report)).err(),
        block_on(store.replace_report_if_current(&report, now)).err(),
        block_on(store.delete_report_if_current("r1", now)).err(),
        block_on(store.attachments("r1")).err(),
        block_on(store.mark_uploaded("r1", "a1", now)).err(),
        block_on(store.delete_attachments("r1")).err(),
        block_on(store.report_times_since("tst_1", now)).err(),
        block_on(store.insert_tester(&tester())).err(),
        block_on(store.reports_received_before(ReportStatus::New, now, 10)).err(),
        block_on(store.tombstones_reduced_before(now, 10)).err(),
        block_on(store.insert_colony(&colony)).err(),
        block_on(store.colony("col_1")).err(),
        block_on(store.list_colonies(None)).err(),
        block_on(store.replace_colony(&colony)).err(),
        block_on(store.link_colony_issue("col_1", "https://example.com/1", now)).err(),
        block_on(store.tester("tst_1")).err(),
        block_on(store.replace_tester(&tester())).err(),
        block_on(store.tester_by_token_hash(TOKEN_HASH)).err(),
    ];
    for failure in failures {
        assert_eq!(
            failure,
            Some(super::tests::failure("the database is unreachable"))
        );
    }
}
