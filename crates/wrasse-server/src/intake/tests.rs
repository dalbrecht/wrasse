// SPDX-License-Identifier: MIT OR Apache-2.0
//! The device routes against the in-memory stores.

use jiff::Timestamp;
use serde_json::Value;
use wrasse_core::redaction::{RedactionRule, Redactor};
use wrasse_core::report::Os;

use super::*;
use crate::auth::hash_token;
use crate::config::{AppConfig, Limits};
use crate::memory::{FixedClock, MemoryBlobStore, MemoryMetaStore, block_on};

const REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1X";
const TESTER_ID: &str = "tst_01JF3K8Z9Q4V7M2N5P6R8T0W1Y";
const NOW: &str = "2026-12-09T10:01:00Z";

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

struct Fixture {
    meta: MemoryMetaStore,
    blobs: MemoryBlobStore,
    clock: FixedClock,
    config: ServerConfig,
    tester: TesterRecord,
}

impl Fixture {
    fn new() -> Self {
        let tester = tester(TESTER_ID, "awayteam");
        let meta = MemoryMetaStore::new();
        block_on(meta.insert_tester(&tester)).unwrap();
        Self {
            meta,
            blobs: MemoryBlobStore::new(),
            clock: FixedClock::new(at(NOW)),
            config: ServerConfig {
                limits: Limits::default(),
                apps: vec![AppConfig::with_default_kinds("awayteam")],
                ..ServerConfig::default()
            },
            tester,
        }
    }

    fn server(&self) -> Server<'_, MemoryMetaStore, MemoryBlobStore, FixedClock> {
        Server {
            meta: &self.meta,
            blobs: &self.blobs,
            clock: &self.clock,
            config: &self.config,
        }
    }

    fn create(&self, body: &Value) -> Result<CreatedReport, ServerError> {
        block_on(create_report(
            &self.server(),
            &self.tester,
            body.to_string().as_bytes(),
        ))
    }

    fn put(&self, attachment_id: &str, bytes: &[u8]) -> Result<StoredAttachment, ServerError> {
        block_on(put_attachment(
            &self.server(),
            &self.tester,
            REPORT_ID,
            attachment_id,
            bytes.to_vec(),
        ))
    }

    fn stored(&self) -> ReportRecord {
        block_on(self.meta.report(REPORT_ID)).unwrap().unwrap()
    }
}

fn tester(id: &str, app_id: &str) -> TesterRecord {
    TesterRecord {
        id: id.to_owned(),
        app_id: app_id.to_owned(),
        name: "Robin".into(),
        token_hash: hash_token(id),
        created_at: at("2026-12-09T09:00:00Z"),
        revoked_at: None,
    }
}

/// The spec example, with attachment sizes small enough to send in a test.
fn report_body() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../conformance/reports/valid/spec-example.json"
    );
    let mut body: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    body["attachments"][0]["bytes"] = 3.into();
    body["attachments"][1]["bytes"] = 4.into();
    body
}

fn report_with_id(id: &str) -> Value {
    let mut body = report_body();
    body["id"] = id.into();
    body["attachments"] = Value::Array(vec![]);
    body
}

#[test]
fn should_create_an_uploading_report_with_an_upload_path_per_attachment() {
    let fixture = Fixture::new();
    let created = fixture.create(&report_body()).unwrap();
    assert_eq!(created.http_status(), 201);
    assert_eq!(
        created.to_body(),
        serde_json::json!({
            "id": REPORT_ID,
            "status": "uploading",
            "uploads": [
                { "attachment_id": "att_1", "path": format!("/v1/reports/{REPORT_ID}/attachments/att_1") },
                { "attachment_id": "att_2", "path": format!("/v1/reports/{REPORT_ID}/attachments/att_2") },
            ],
        })
    );
    let stored = fixture.stored();
    assert_eq!(stored.tester_id, TESTER_ID);
    assert_eq!(stored.received_at, at(NOW));
    assert_eq!(stored.created_at, at("2026-12-08T23:41:07Z"));
    let contents = stored.contents.unwrap();
    assert_eq!(contents.os, Os::Ios);
    assert_eq!(contents.route, "forecast/detail");
    assert_eq!(
        FeedbackReport::from_json(&contents.payload).unwrap(),
        FeedbackReport::from_json(&report_body().to_string()).unwrap()
    );
    let attachments = block_on(fixture.meta.attachments(REPORT_ID)).unwrap();
    assert_eq!(
        attachments[0].blob_key,
        format!("awayteam/2026/12/{REPORT_ID}/att_1.png")
    );
    assert!(attachments[0].annotated);
    assert!(!attachments[1].annotated);
}

#[test]
fn should_create_a_report_without_attachments_as_new() {
    let fixture = Fixture::new();
    let created = fixture.create(&report_with_id(REPORT_ID)).unwrap();
    assert_eq!(created.status, ReportStatus::New);
    assert_eq!(created.uploads, []);
}

#[test]
fn should_answer_a_retry_with_200_and_change_nothing() {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.put("att_1", b"png").unwrap();
    let mut retry = report_body();
    retry["note"] = "edited on the device".into();
    fixture.clock.set(at("2026-12-09T10:05:00Z"));
    let answer = fixture.create(&retry).unwrap();
    assert_eq!(answer.http_status(), 200);
    assert_eq!(answer.uploads.len(), 1);
    assert_eq!(answer.uploads[0].attachment_id, "att_2");
    let stored = fixture.stored();
    assert_eq!(stored.received_at, at(NOW));
    assert_eq!(
        stored.contents.unwrap().note,
        "Forecast card overlaps the tab bar after rotating"
    );
}

#[test]
fn should_list_no_uploads_when_a_retried_report_is_complete() {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.put("att_1", b"png").unwrap();
    fixture.put("att_2", b"logs").unwrap();
    let answer = fixture.create(&report_body()).unwrap();
    assert_eq!(answer.status, ReportStatus::New);
    assert_eq!(answer.uploads, []);
}

#[test]
fn should_refuse_an_id_another_tester_already_used() {
    let fixture = Fixture::new();
    fixture.create(&report_with_id(REPORT_ID)).unwrap();
    let other = tester("tst_2", "awayteam");
    let mut body = report_with_id(REPORT_ID);
    body["reporter"] = serde_json::json!({});
    let error = block_on(create_report(
        &fixture.server(),
        &other,
        body.to_string().as_bytes(),
    ))
    .unwrap_err();
    assert_eq!(error.field(), Some("id"));
}

#[test]
fn should_refuse_a_body_over_the_limit_or_not_utf_8_or_invalid() {
    let fixture = Fixture::new();
    let oversized = vec![b' '; 65_537];
    let error = block_on(create_report(
        &fixture.server(),
        &fixture.tester,
        &oversized,
    ))
    .unwrap_err();
    assert_eq!((error.status(), error.code()), (413, "payload_too_large"));

    let error = block_on(create_report(
        &fixture.server(),
        &fixture.tester,
        &[0xff, 0xfe],
    ))
    .unwrap_err();
    assert_eq!(error.code(), "invalid_report");
    assert!(error.to_string().contains("UTF-8"));

    let mut idea_with_severity = report_body();
    idea_with_severity["kind"] = "idea".into();
    let error = fixture.create(&idea_with_severity).unwrap_err();
    assert_eq!(
        (error.code(), error.field()),
        ("invalid_report", Some("severity"))
    );
}

#[test]
fn should_refuse_an_app_the_token_or_the_server_does_not_cover() {
    let fixture = Fixture::new();
    let mut other_app = report_body();
    other_app["app"]["id"] = "otherapp".into();
    let error = fixture.create(&other_app).unwrap_err();
    assert_eq!(error.field(), Some("app.id"));
    assert!(error.to_string().contains("token"));

    let mut unconfigured = Fixture::new();
    unconfigured.config.apps.clear();
    let error = unconfigured.create(&report_body()).unwrap_err();
    assert_eq!(error.field(), Some("app.id"));
    assert!(error.to_string().contains("does not accept"));
}

#[test]
fn should_refuse_a_kind_the_app_does_not_offer() {
    let fixture = Fixture::new();
    let mut body = report_body();
    body["kind"] = "rant".into();
    body.as_object_mut().unwrap().remove("severity");
    let error = fixture.create(&body).unwrap_err();
    assert_eq!(error.field(), Some("kind"));
    assert!(error.to_string().contains("bug, idea, ux, question"));
}

#[test]
fn should_refuse_a_reporter_id_that_is_not_the_tokens_tester() {
    let fixture = Fixture::new();
    let mut body = report_body();
    body["reporter"]["tester_id"] = "tst_someone_else".into();
    let error = fixture.create(&body).unwrap_err();
    assert_eq!(error.field(), Some("reporter.tester_id"));
}

#[test]
fn should_accept_a_report_with_no_reporter_id() {
    let fixture = Fixture::new();
    let mut body = report_body();
    body["reporter"] = serde_json::json!({});
    assert!(fixture.create(&body).is_ok());
}

#[test]
fn should_refuse_a_declared_attachment_over_the_limit() {
    let fixture = Fixture::new();
    let mut body = report_body();
    body["attachments"][1]["bytes"] = 20_971_521.into();
    let error = fixture.create(&body).unwrap_err();
    assert_eq!(error.code(), "payload_too_large");
    assert!(error.to_string().contains("attachment"));
}

#[test]
fn should_rate_limit_new_reports_but_never_retries() {
    let mut fixture = Fixture::new();
    fixture.config.limits.reports_per_hour = 2;
    let ids = [
        "01JF3K8Z9Q4V7M2N5P6R8T0W2A",
        "01JF3K8Z9Q4V7M2N5P6R8T0W2B",
        "01JF3K8Z9Q4V7M2N5P6R8T0W2C",
    ];
    fixture.clock.set(at("2026-12-09T10:00:00Z"));
    fixture.create(&report_with_id(ids[0])).unwrap();
    fixture.clock.set(at("2026-12-09T10:20:00Z"));
    fixture.create(&report_with_id(ids[1])).unwrap();
    fixture.clock.set(at("2026-12-09T10:30:00Z"));
    let error = fixture.create(&report_with_id(ids[2])).unwrap_err();
    assert_eq!(error.status(), 429);
    assert_eq!(error.retry_after_secs(), Some(30 * 60));
    assert_eq!(
        fixture
            .create(&report_with_id(ids[0]))
            .unwrap()
            .http_status(),
        200
    );
    fixture.clock.set(at("2026-12-09T11:00:01Z"));
    assert_eq!(
        fixture
            .create(&report_with_id(ids[2]))
            .unwrap()
            .http_status(),
        201
    );
}

#[test]
fn should_wait_at_least_a_second_when_the_window_is_about_to_open() {
    let mut fixture = Fixture::new();
    fixture.config.limits.reports_per_hour = 0;
    let error = fixture.create(&report_with_id(REPORT_ID)).unwrap_err();
    assert_eq!(error.retry_after_secs(), Some(1));
}

#[test]
fn should_report_a_store_failure_while_creating() {
    let fixture = Fixture::new();
    fixture.meta.set_failing(true);
    let error = fixture.create(&report_body()).unwrap_err();
    assert_eq!(error.status(), 503);
}

fn race(hidden_reads: u32) -> Result<CreatedReport, ServerError> {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.meta.hide_next_report_reads(hidden_reads);
    block_on(create_report(
        &fixture.server(),
        &fixture.tester,
        report_body().to_string().as_bytes(),
    ))
}

#[test]
fn should_answer_a_racing_retry_as_a_retry() {
    let answer = race(1).unwrap();
    assert_eq!(answer.http_status(), 200);
    assert_eq!(answer.uploads.len(), 2);
}

#[test]
fn should_say_not_found_when_a_racing_copy_vanished_again() {
    assert_eq!(race(2).unwrap_err().status(), 404);
}

#[test]
fn should_store_each_attachment_and_move_to_new_after_the_last() {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.clock.set(at("2026-12-09T10:02:00Z"));
    let first = fixture.put("att_1", b"png").unwrap();
    assert_eq!(first.status, ReportStatus::Uploading);
    assert_eq!(fixture.stored().status, ReportStatus::Uploading);
    fixture.clock.set(at("2026-12-09T10:03:00Z"));
    let last = fixture.put("att_2", b"logs").unwrap();
    assert_eq!(
        last.to_body(),
        serde_json::json!({ "id": REPORT_ID, "attachment_id": "att_2", "status": "new" })
    );
    let stored = fixture.stored();
    assert_eq!(stored.status, ReportStatus::New);
    assert_eq!(stored.updated_at, at("2026-12-09T10:03:00Z"));
    let blob = block_on(
        fixture
            .blobs
            .get(&format!("awayteam/2026/12/{REPORT_ID}/att_1.png")),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (blob.bytes.as_slice(), blob.mime.as_str()),
        (&b"png"[..], "image/png")
    );
    let uploaded: Vec<_> = block_on(fixture.meta.attachments(REPORT_ID))
        .unwrap()
        .into_iter()
        .map(|row| row.uploaded_at)
        .collect();
    assert_eq!(
        uploaded,
        [
            Some(at("2026-12-09T10:02:00Z")),
            Some(at("2026-12-09T10:03:00Z"))
        ]
    );
}

#[test]
fn should_answer_a_repeated_upload_with_200_while_uploading_and_410_once_complete() {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.put("att_1", b"png").unwrap();
    fixture.blobs.set_failing(true);
    assert_eq!(
        fixture.put("att_1", b"png").unwrap().status,
        ReportStatus::Uploading
    );
    fixture.blobs.set_failing(false);
    fixture.put("att_2", b"logs").unwrap();
    let error = fixture.put("att_2", b"logs").unwrap_err();
    assert_eq!((error.status(), error.code()), (410, "gone"));
}

#[test]
fn should_refuse_an_upload_for_an_unknown_or_someone_elses_report_or_attachment() {
    let fixture = Fixture::new();
    assert_eq!(fixture.put("att_1", b"png").unwrap_err().status(), 404);
    fixture.create(&report_body()).unwrap();
    let error = fixture.put("att_9", b"png").unwrap_err();
    assert_eq!(error.status(), 404);
    assert!(error.to_string().contains("attachment"));
    let other = tester("tst_2", "awayteam");
    let error = block_on(put_attachment(
        &fixture.server(),
        &other,
        REPORT_ID,
        "att_1",
        b"png".to_vec(),
    ))
    .unwrap_err();
    assert_eq!(error.status(), 404);
}

#[test]
fn should_refuse_bytes_over_the_limit_or_unlike_the_declared_size() {
    let mut fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.config.limits.max_attachment_bytes = 3;
    let error = fixture.put("att_2", b"logs").unwrap_err();
    assert_eq!(error.status(), 413);
    let error = fixture.put("att_1", b"pn").unwrap_err();
    assert_eq!(
        (error.code(), error.field()),
        ("invalid_field", Some("body"))
    );
    assert_eq!(fixture.blobs.keys(), Vec::<String>::new());
}

#[test]
fn should_report_store_failures_while_uploading() {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.blobs.set_failing(true);
    assert_eq!(fixture.put("att_1", b"png").unwrap_err().status(), 503);
    fixture.blobs.set_failing(false);
    fixture.meta.set_failing(true);
    assert_eq!(fixture.put("att_1", b"png").unwrap_err().status(), 503);
}

#[test]
fn should_finish_a_report_whose_last_mark_landed_without_the_move_to_new() {
    // Both rows marked with the report still uploading is where two racing uploads that each
    // judged completion on a stale snapshot, or a last upload whose move to `new` failed, would
    // leave the report; the device's next upload or retry must finish it.
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    let marked = at("2026-12-09T10:02:00Z");
    block_on(fixture.meta.mark_uploaded(REPORT_ID, "att_1", marked)).unwrap();
    block_on(fixture.meta.mark_uploaded(REPORT_ID, "att_2", marked)).unwrap();
    assert_eq!(fixture.stored().status, ReportStatus::Uploading);
    fixture.clock.set(at("2026-12-09T10:05:00Z"));
    let retried = fixture.put("att_2", b"logs").unwrap();
    assert_eq!(retried.status, ReportStatus::New);
    let stored = fixture.stored();
    assert_eq!(
        (stored.status, stored.updated_at),
        (ReportStatus::New, at("2026-12-09T10:05:00Z"))
    );
    assert_eq!(fixture.blobs.keys(), Vec::<String>::new());
}

#[test]
fn should_redact_what_the_device_sent_unredacted_before_storing_it() {
    let mut fixture = Fixture::new();
    fixture.config.redactor = Redactor::new(&[RedactionRule {
        name: "order".to_owned(),
        pattern: r"ORD-\d+".to_owned(),
        replace: "[order]".to_owned(),
    }])
    .unwrap();
    let mut body = report_with_id(REPORT_ID);
    body["note"] = "ann@example.com saw it on ORD-42".into();
    body["context"]["route"] = "orders/ORD-42".into();
    body["context"]["state"]["contact"] = "ann@example.com".into();
    fixture.create(&body).unwrap();
    let contents = fixture.stored().contents.unwrap();
    assert_eq!(
        (contents.note.as_str(), contents.route.as_str()),
        ("[email] saw it on [order]", "orders/[order]")
    );
    let stored: Value = serde_json::from_str(&contents.payload).unwrap();
    assert_eq!(stored["note"], "[email] saw it on [order]");
    assert_eq!(stored["context"]["state"]["contact"], "[email]");
    assert!(!contents.payload.contains("ann@example.com"));
    assert!(!contents.payload.contains("ORD-42"));
}

#[test]
fn should_refuse_a_report_that_redaction_grows_past_the_body_limit() {
    let mut fixture = Fixture::new();
    let mut body = report_with_id(REPORT_ID);
    // Each six-character address becomes the seven-character `[email]`.
    body["note"] = "a@b.cc ".repeat(40).into();
    let sent = body.to_string().len();
    fixture.config.limits.max_report_body_bytes = sent;
    let error = fixture.create(&body).unwrap_err();
    assert_eq!((error.status(), error.code()), (413, "payload_too_large"));
    assert!(error.to_string().contains("redacted report"));
    assert_eq!(block_on(fixture.meta.report(REPORT_ID)).unwrap(), None);
}

#[test]
fn should_refuse_a_report_that_redaction_grows_a_field_past_its_limit() {
    let fixture = Fixture::new();
    let mut body = report_with_id(REPORT_ID);
    // 571 six-character addresses fit the note's 4000 characters; as `[email]` they do not.
    body["note"] = "a@b.cc ".repeat(571).trim_end().into();
    let error = fixture.create(&body).unwrap_err();
    assert_eq!(
        (error.status(), error.code(), error.field()),
        (400, "invalid_report", Some("note"))
    );
    assert_eq!(block_on(fixture.meta.report(REPORT_ID)).unwrap(), None);
}
