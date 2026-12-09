// SPDX-License-Identifier: MIT OR Apache-2.0
//! The SQL migrations in `migrations/`, applied in order to a real SQLite (the engine D1 runs)
//! with foreign keys on, as D1 enforces them. The schema's constraints are checked by writing
//! rows the server must never be able to store, and the indexes by the query plans of the
//! lookups the server makes on every request or Cron run.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};

const REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1X";
const TOMBSTONE_FIELDS: [&str; 7] = [
    "note",
    "payload",
    "route",
    "os",
    "os_version",
    "device",
    "triage_note",
];

fn migration_files() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let mut files: Vec<PathBuf> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "sql"))
        .collect();
    files.sort();
    files
}

fn migrated() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .unwrap();
    for file in migration_files() {
        connection
            .execute_batch(&fs::read_to_string(&file).unwrap())
            .unwrap_or_else(|error| panic!("{} failed: {error}", file.display()));
    }
    connection
}

fn seeded() -> Connection {
    let connection = migrated();
    connection
        .execute(
            "INSERT INTO testers (id, app_id, name, token_hash, created_at)
             VALUES ('tst_1', 'awayteam', 'Robin', ?1, '2026-12-09T10:00:00Z')",
            params!["a".repeat(64)],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO colonies (id, app_id, title, created_at, updated_at)
             VALUES ('col_1', 'awayteam', 'Forecast card overlaps tab bar',
                     '2026-12-09T10:00:00Z', '2026-12-09T10:00:00Z')",
            [],
        )
        .unwrap();
    insert_report(&connection, REPORT_ID, "uploading").unwrap();
    connection
}

fn insert_report(connection: &Connection, id: &str, status: &str) -> rusqlite::Result<usize> {
    connection.execute(
        "INSERT INTO reports (id, app_id, tester_id, status, kind, severity, created_at,
             received_at, updated_at, app_version, app_build, app_commit, app_channel,
             os, os_version, device, route, note, payload, triage_note)
         VALUES (?1, 'awayteam', 'tst_1', ?2, 'bug', 'annoying', '2026-12-08T23:41:07Z',
             '2026-12-09T10:01:00Z', '2026-12-09T10:01:00Z', '1.4.0', '212', '9f2c1ab',
             'testflight', 'ios', '26.1', 'iPhone17,1', 'forecast/detail',
             'Forecast card overlaps the tab bar', '{}', 'Seen on iPhone only')",
        params![id, status],
    )
}

fn tombstone_clears() -> Vec<String> {
    TOMBSTONE_FIELDS
        .iter()
        .map(|field| format!("{field} = NULL"))
        .collect()
}

fn query_plan(connection: &Connection, sql: &str) -> String {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .unwrap();
    let detail_column = statement.column_count() - 1;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(detail_column))
        .unwrap();
    rows.map(Result::unwrap).collect::<Vec<_>>().join("\n")
}

fn assert_uses_index(connection: &Connection, sql: &str, index: &str) {
    let plan = query_plan(connection, sql);
    assert!(
        plan.contains(&format!("INDEX {index}")),
        "expected {index} for `{sql}`, got:\n{plan}"
    );
    assert!(
        !plan.contains("USE TEMP B-TREE"),
        "expected no sort for `{sql}`, got:\n{plan}"
    );
}

#[test]
fn should_number_migrations_in_sequence_from_0001() {
    let names: Vec<String> = migration_files()
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names
            .first()
            .is_some_and(|first| first.starts_with("0001_"))
    );
    for (position, name) in names.iter().enumerate() {
        assert!(
            name.starts_with(&format!("{:04}_", position + 1)),
            "{name} is out of sequence"
        );
    }
}

#[test]
fn should_leave_transactions_and_pragmas_to_the_migration_runner() {
    // D1 runs each migration file in its own transaction and refuses BEGIN/COMMIT inside one.
    for file in migration_files() {
        let sql = fs::read_to_string(&file).unwrap().to_uppercase();
        for statement in ["BEGIN", "COMMIT", "ROLLBACK", "PRAGMA"] {
            assert!(
                !sql.lines()
                    .any(|line| line.trim_start().starts_with(statement)),
                "{} contains {statement}",
                file.display()
            );
        }
    }
}

#[test]
fn should_create_the_four_tables_from_the_spec() {
    let connection = migrated();
    let mut statement = connection
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
        .unwrap();
    let tables: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(tables, ["attachments", "colonies", "reports", "testers"]);
}

#[test]
fn should_store_a_report_with_its_pending_attachments() {
    let connection = seeded();
    connection
        .execute(
            "INSERT INTO attachments (report_id, id, type, mime, bytes, annotated, blob_key)
             VALUES (?1, 'att_1', 'screenshot', 'image/png', 412880, 1,
                     'awayteam/2026/12/01JF3K8Z9Q4V7M2N5P6R8T0W1X/att_1.png')",
            params![REPORT_ID],
        )
        .unwrap();
    let pending: i64 = connection
        .query_row(
            "SELECT count(*) FROM attachments WHERE report_id = ?1 AND uploaded_at IS NULL",
            params![REPORT_ID],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(pending, 1);
}

#[test]
fn should_refuse_a_second_report_with_the_same_id() {
    let connection = seeded();
    assert!(insert_report(&connection, REPORT_ID, "uploading").is_err());
}

#[test]
fn should_refuse_a_status_outside_the_status_machine() {
    let connection = seeded();
    assert!(insert_report(&connection, "01JF3K8Z9Q4V7M2N5P6R8T0W1Y", "archived").is_err());
}

#[test]
fn should_refuse_a_severity_or_channel_outside_its_enum() {
    let connection = seeded();
    for sql in [
        "UPDATE reports SET severity = 'critical' WHERE id = ?1",
        "UPDATE reports SET app_channel = 'production' WHERE id = ?1",
    ] {
        assert!(
            connection.execute(sql, params![REPORT_ID]).is_err(),
            "{sql}"
        );
    }
}

#[test]
fn should_refuse_an_unknown_colony_or_tester() {
    let connection = seeded();
    for sql in [
        "UPDATE reports SET colony_id = 'col_missing' WHERE id = ?1",
        "UPDATE reports SET tester_id = 'tst_missing' WHERE id = ?1",
    ] {
        assert!(
            connection.execute(sql, params![REPORT_ID]).is_err(),
            "{sql}"
        );
    }
}

#[test]
fn should_refuse_an_attachment_over_20_mb_or_of_an_unknown_type() {
    let connection = seeded();
    for (kind, bytes) in [("screenshot", 20 * 1024 * 1024 + 1), ("video", 10)] {
        let result = connection.execute(
            "INSERT INTO attachments (report_id, id, type, mime, bytes, annotated, blob_key)
             VALUES (?1, 'att_9', ?2, 'image/png', ?3, 0, 'key')",
            params![REPORT_ID, kind, bytes],
        );
        assert!(result.is_err(), "{kind} {bytes}");
    }
}

#[test]
fn should_refuse_a_duplicate_token_hash_or_one_that_is_not_sha_256_hex() {
    let connection = seeded();
    for (id, hash) in [
        ("tst_2", "a".repeat(64)),
        ("tst_3", "plaintext-token".into()),
    ] {
        let result = connection.execute(
            "INSERT INTO testers (id, app_id, name, token_hash, created_at)
             VALUES (?1, 'awayteam', 'Sam', ?2, '2026-12-09T10:00:00Z')",
            params![id, hash],
        );
        assert!(result.is_err(), "{id}");
    }
}

#[test]
fn should_refuse_a_reduced_report_that_still_holds_any_of_its_contents() {
    let connection = seeded();
    for field in TOMBSTONE_FIELDS {
        let mut assignments: Vec<String> = TOMBSTONE_FIELDS
            .iter()
            .filter(|other| **other != field)
            .map(|other| format!("{other} = NULL"))
            .collect();
        assignments.push("status = 'dismissed'".into());
        assignments.push("reduced_at = '2026-12-09T11:00:00Z'".into());
        let sql = format!(
            "UPDATE reports SET {} WHERE id = ?1",
            assignments.join(", ")
        );
        assert!(
            connection.execute(&sql, params![REPORT_ID]).is_err(),
            "kept {field}"
        );
    }
}

#[test]
fn should_keep_a_tombstone_once_the_contents_are_cleared() {
    let connection = seeded();
    let sql = format!(
        "UPDATE reports SET {}, status = 'filed', reduced_at = '2026-12-09T11:00:00Z',
             colony_id = 'col_1', issue_url = 'https://example.com/issues/1'
         WHERE id = ?1",
        tombstone_clears().join(", ")
    );
    assert_eq!(connection.execute(&sql, params![REPORT_ID]).unwrap(), 1);
}

#[test]
fn should_set_reduced_at_exactly_when_the_report_is_reduced() {
    let connection = seeded();
    let stamped_but_open = connection.execute(
        "UPDATE reports SET reduced_at = '2026-12-09T11:00:00Z' WHERE id = ?1",
        params![REPORT_ID],
    );
    assert!(stamped_but_open.is_err());
    let reduced_unstamped = connection.execute(
        &format!(
            "UPDATE reports SET {}, status = 'noted' WHERE id = ?1",
            tombstone_clears().join(", ")
        ),
        params![REPORT_ID],
    );
    assert!(reduced_unstamped.is_err());
}

#[test]
fn should_drop_attachment_rows_with_their_report() {
    let connection = seeded();
    connection
        .execute(
            "INSERT INTO attachments (report_id, id, type, mime, bytes, annotated, blob_key)
             VALUES (?1, 'att_1', 'logs', 'text/plain', 10, 0, 'key')",
            params![REPORT_ID],
        )
        .unwrap();
    connection
        .execute("DELETE FROM reports WHERE id = ?1", params![REPORT_ID])
        .unwrap();
    let remaining: i64 = connection
        .query_row("SELECT count(*) FROM attachments", [], |row| row.get(0))
        .unwrap();
    assert_eq!(remaining, 0);
}

#[test]
fn should_look_up_a_tester_by_token_hash_through_an_index() {
    let connection = seeded();
    let plan = query_plan(
        &connection,
        "SELECT id FROM testers WHERE token_hash = 'x' AND revoked_at IS NULL",
    );
    assert!(plan.contains("USING INDEX"), "{plan}");
}

#[test]
fn should_list_reports_in_cursor_order_through_an_index() {
    let connection = seeded();
    assert_uses_index(
        &connection,
        "SELECT id FROM reports WHERE status = 'new' AND (received_at, id) > ('t', 'i')
         ORDER BY received_at, id LIMIT 100",
        "reports_by_status",
    );
    assert_uses_index(
        &connection,
        "SELECT id FROM reports WHERE app_id = 'a' AND status = 'new'
             AND (received_at, id) > ('t', 'i')
         ORDER BY received_at, id LIMIT 100",
        "reports_by_app_status",
    );
    assert_uses_index(
        &connection,
        "SELECT id FROM reports WHERE (received_at, id) > ('t', 'i')
         ORDER BY received_at, id LIMIT 100",
        "reports_by_received",
    );
}

#[test]
fn should_count_a_testers_recent_reports_through_an_index() {
    let connection = seeded();
    assert_uses_index(
        &connection,
        "SELECT count(*) FROM reports WHERE tester_id = 'tst_1' AND received_at >= 't'",
        "reports_by_tester",
    );
}

#[test]
fn should_find_expired_reports_and_tombstones_through_an_index() {
    let connection = seeded();
    assert_uses_index(
        &connection,
        "SELECT id FROM reports WHERE status = 'uploading' AND received_at < 't'",
        "reports_by_status",
    );
    assert_uses_index(
        &connection,
        "SELECT id FROM reports WHERE reduced_at < 't'",
        "reports_by_reduced_at",
    );
}

#[test]
fn should_find_a_colonys_reports_through_an_index() {
    let connection = seeded();
    assert_uses_index(
        &connection,
        "SELECT id FROM reports WHERE colony_id = 'col_1'",
        "reports_by_colony",
    );
}
