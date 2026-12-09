// SPDX-License-Identifier: MIT OR Apache-2.0
//! The admin report routes against the in-memory stores.

use super::*;
use crate::fixture::{Fixture, NOW, REPORT_ID, TESTER_ID, at, report_body, report_with_id};
use crate::memory::block_on;
use crate::model::{ColonyRecord, ReportContents};

const COLONY_ID: &str = "col_1";
const ISSUE: &str = "https://github.com/example/awayteam/issues/7";

/// A complete (`new`) report with both attachments stored, and one colony.
fn complete() -> Fixture {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.put("att_1", b"png").unwrap();
    fixture.put("att_2", b"logs").unwrap();
    insert_colony(&fixture, COLONY_ID, "awayteam");
    fixture
}

fn insert_colony(fixture: &Fixture, id: &str, app_id: &str) {
    block_on(fixture.meta.insert_colony(&ColonyRecord {
        id: id.to_owned(),
        app_id: app_id.to_owned(),
        title: "Forecast card overlaps tab bar".into(),
        issue_url: None,
        created_at: at(NOW),
        updated_at: at(NOW),
    }))
    .unwrap();
}

fn colony(fixture: &Fixture, id: &str) -> ColonyRecord {
    block_on(fixture.meta.colony(id)).unwrap().unwrap()
}

fn patch(fixture: &Fixture, body: &str) -> Result<ReportRecord, ServerError> {
    let patch = ReportPatch::from_json(body.as_bytes())?;
    block_on(patch_report(&fixture.server(), REPORT_ID, patch))
}

fn list(fixture: &Fixture, params: &ListParams<'_>) -> Result<ReportPage, ServerError> {
    block_on(list_reports(&fixture.server(), params))
}

fn header_with(authorization: Option<&'static str>) -> impl Fn(&str) -> Option<String> {
    move |name: &str| {
        (name == "authorization")
            .then_some(authorization)
            .flatten()
            .map(str::to_owned)
    }
}

#[test]
fn should_accept_only_the_admin_token() {
    let auth = StaticTokenAuth::new("admin-secret");
    assert!(block_on(auth.authorize(&header_with(Some("Bearer admin-secret")))).is_ok());
    for header in [None, Some("Bearer wrong"), Some("Basic admin-secret")] {
        let error = block_on(auth.authorize(&header_with(header))).unwrap_err();
        assert_eq!(error.status(), 401);
        assert!(error.to_string().contains("admin credential"));
    }
}

#[test]
fn should_list_reports_a_page_at_a_time() {
    let fixture = Fixture::new();
    let ids = [
        "01JF3K8Z9Q4V7M2N5P6R8T0W2A",
        "01JF3K8Z9Q4V7M2N5P6R8T0W2B",
        "01JF3K8Z9Q4V7M2N5P6R8T0W2C",
    ];
    for (minute, id) in ids.iter().enumerate() {
        fixture
            .clock
            .set(at(&format!("2026-12-09T10:0{minute}:00Z")));
        fixture.create(&report_with_id(id)).unwrap();
    }
    let first = list(
        &fixture,
        &ListParams {
            limit: Some("2"),
            ..ListParams::default()
        },
    )
    .unwrap();
    assert_eq!(first.reports.len(), 2);
    let cursor = first.next_cursor.clone().unwrap();
    let body = first.to_body();
    assert_eq!(body["reports"][0]["id"], ids[0]);
    assert!(body["reports"][0]["contents"].get("payload").is_none());
    let second = list(
        &fixture,
        &ListParams {
            limit: Some("2"),
            cursor: Some(&cursor),
            ..ListParams::default()
        },
    )
    .unwrap();
    assert_eq!(second.reports[0].id, ids[2]);
    assert_eq!(second.next_cursor, None);
    assert_eq!(second.to_body()["next_cursor"], Value::Null);
}

#[test]
fn should_filter_reports_by_status_app_kind_build_and_time() {
    let fixture = complete();
    let matching = ListParams {
        status: Some("new"),
        app: Some("awayteam"),
        kind: Some("bug"),
        build: Some("212"),
        since: Some(NOW),
        ..ListParams::default()
    };
    assert_eq!(list(&fixture, &matching).unwrap().reports.len(), 1);
    let other_status = ListParams {
        status: Some("triaged"),
        ..matching.clone()
    };
    assert_eq!(list(&fixture, &other_status).unwrap().reports.len(), 0);
    let later = ListParams {
        since: Some("2026-12-09T10:01:01Z"),
        ..matching
    };
    assert_eq!(list(&fixture, &later).unwrap().reports.len(), 0);
    assert_eq!(
        list(&fixture, &ListParams::default())
            .unwrap()
            .reports
            .len(),
        1
    );
}

#[test]
fn should_refuse_malformed_list_parameters() {
    let fixture = Fixture::new();
    let cases = [
        (
            ListParams {
                limit: Some("0"),
                ..ListParams::default()
            },
            "limit",
        ),
        (
            ListParams {
                limit: Some("101"),
                ..ListParams::default()
            },
            "limit",
        ),
        (
            ListParams {
                limit: Some("ten"),
                ..ListParams::default()
            },
            "limit",
        ),
        (
            ListParams {
                status: Some("archived"),
                ..ListParams::default()
            },
            "status",
        ),
        (
            ListParams {
                since: Some("yesterday"),
                ..ListParams::default()
            },
            "since",
        ),
        (
            ListParams {
                cursor: Some("no-separator"),
                ..ListParams::default()
            },
            "cursor",
        ),
        (
            ListParams {
                cursor: Some("not-a-time~id"),
                ..ListParams::default()
            },
            "cursor",
        ),
    ];
    for (params, field) in cases {
        let error = list(&fixture, &params).unwrap_err();
        assert_eq!(
            (error.status(), error.field()),
            (400, Some(field)),
            "{params:?}"
        );
    }
}

#[test]
fn should_get_a_report_with_its_payload_and_attachments() {
    let fixture = complete();
    let detail = block_on(get_report(&fixture.server(), REPORT_ID)).unwrap();
    let body = detail.to_body();
    assert_eq!(body["id"], REPORT_ID);
    assert_eq!(body["tester_id"], TESTER_ID);
    assert_eq!(body["status"], "new");
    assert_eq!(body["severity"], "annoying");
    assert_eq!(body["app"]["channel"], "testflight");
    assert_eq!(body["contents"]["os"], "ios");
    assert_eq!(body["contents"]["payload"]["note"], report_body()["note"]);
    assert_eq!(body["attachments"][0]["type"], "screenshot");
    assert_eq!(body["attachments"][1]["uploaded_at"], NOW);
    assert_eq!(body["reduced_at"], Value::Null);
}

#[test]
fn should_show_a_payload_that_is_not_json_as_text() {
    let report = Fixture::new();
    report.create(&report_with_id(REPORT_ID)).unwrap();
    let mut stored = report.stored();
    let contents: &mut ReportContents = stored.contents.as_mut().unwrap();
    contents.payload = "not json".into();
    assert_eq!(
        report_json(&stored, true)["contents"]["payload"],
        "not json"
    );
}

#[test]
fn should_say_not_found_for_an_unknown_report() {
    let fixture = Fixture::new();
    let error = block_on(get_report(&fixture.server(), REPORT_ID)).unwrap_err();
    assert_eq!(error.status(), 404);
}

#[test]
fn should_serve_a_stored_attachment_with_its_declared_type() {
    let fixture = complete();
    let blob = block_on(get_attachment(&fixture.server(), REPORT_ID, "att_1")).unwrap();
    assert_eq!(
        (blob.bytes.as_slice(), blob.mime.as_str()),
        (&b"png"[..], "image/png")
    );
}

#[test]
fn should_say_not_found_for_an_attachment_missing_unsent_or_gone_from_storage() {
    let fixture = Fixture::new();
    fixture.create(&report_body()).unwrap();
    fixture.put("att_1", b"png").unwrap();
    for attachment_id in ["att_9", "att_2"] {
        let error =
            block_on(get_attachment(&fixture.server(), REPORT_ID, attachment_id)).unwrap_err();
        assert_eq!(error.status(), 404, "{attachment_id}");
    }
    block_on(fixture.blobs.delete(&fixture.blobs.keys())).unwrap();
    let error = block_on(get_attachment(&fixture.server(), REPORT_ID, "att_1")).unwrap_err();
    assert_eq!(error.status(), 404);
}

#[test]
fn should_triage_a_report_into_a_colony_with_a_note() {
    let fixture = complete();
    fixture.clock.set(at("2026-12-09T11:00:00Z"));
    let report = patch(
        &fixture,
        r#"{"status":"triaged","colony_id":"col_1","triage_note":"Same as the iPad one"}"#,
    )
    .unwrap();
    assert_eq!(report.status, ReportStatus::Triaged);
    assert_eq!(report.colony_id.as_deref(), Some(COLONY_ID));
    assert_eq!(report.updated_at, at("2026-12-09T11:00:00Z"));
    assert_eq!(
        report.contents.unwrap().triage_note.as_deref(),
        Some("Same as the iPad one")
    );
    assert_eq!(fixture.stored().status, ReportStatus::Triaged);
    assert_eq!(fixture.blobs.keys().len(), 2);
}

#[test]
fn should_file_a_triaged_report_and_prune_it_to_a_tombstone() {
    let fixture = complete();
    patch(&fixture, r#"{"status":"triaged","colony_id":"col_1"}"#).unwrap();
    fixture.clock.set(at("2026-12-09T12:00:00Z"));
    let report = patch(
        &fixture,
        &format!(r#"{{"status":"filed","issue_url":"{ISSUE}"}}"#),
    )
    .unwrap();
    assert_eq!(report.status, ReportStatus::Filed);
    assert_eq!(report.reduced_at, Some(at("2026-12-09T12:00:00Z")));
    assert_eq!(report.contents, None);
    assert_eq!(fixture.stored(), report);
    assert_eq!(fixture.blobs.keys(), Vec::<String>::new());
    assert_eq!(block_on(fixture.meta.attachments(REPORT_ID)).unwrap(), []);
    let linked = colony(&fixture, COLONY_ID);
    assert_eq!(linked.issue_url.as_deref(), Some(ISSUE));
    assert_eq!(linked.updated_at, at("2026-12-09T12:00:00Z"));
    let tombstone = report_json(&report, true);
    assert_eq!(tombstone["contents"], Value::Null);
    assert_eq!(tombstone["issue_url"], ISSUE);
}

#[test]
fn should_keep_a_colonys_first_issue_link() {
    let fixture = complete();
    let mut linked = colony(&fixture, COLONY_ID);
    linked.issue_url = Some("https://example.com/issues/1".into());
    block_on(fixture.meta.replace_colony(&linked)).unwrap();
    patch(&fixture, r#"{"status":"triaged"}"#).unwrap();
    patch(
        &fixture,
        &format!(r#"{{"status":"filed","colony_id":"col_1","issue_url":"{ISSUE}"}}"#),
    )
    .unwrap();
    assert_eq!(
        colony(&fixture, COLONY_ID).issue_url.as_deref(),
        Some("https://example.com/issues/1")
    );
}

#[test]
fn should_file_a_report_outside_any_colony() {
    let fixture = complete();
    patch(&fixture, r#"{"status":"triaged"}"#).unwrap();
    let report = patch(
        &fixture,
        &format!(r#"{{"status":"filed","issue_url":"{ISSUE}"}}"#),
    )
    .unwrap();
    assert_eq!(report.colony_id, None);
    assert_eq!(colony(&fixture, COLONY_ID).issue_url, None);
}

#[test]
fn should_dismiss_a_new_report_straight_away() {
    let fixture = complete();
    let report = patch(&fixture, r#"{"status":"dismissed"}"#).unwrap();
    assert!(report.status.is_reduced());
    assert_eq!(fixture.blobs.keys(), Vec::<String>::new());
}

#[test]
fn should_refuse_to_change_a_tombstone() {
    let fixture = complete();
    patch(&fixture, r#"{"status":"noted"}"#).unwrap();
    let error = patch(&fixture, r#"{"triage_note":"late"}"#).unwrap_err();
    assert_eq!((error.status(), error.code()), (409, "reduced"));
}

#[test]
fn should_refuse_a_move_the_status_machine_does_not_allow() {
    let fixture = complete();
    let error = patch(
        &fixture,
        &format!(r#"{{"status":"filed","issue_url":"{ISSUE}"}}"#),
    )
    .unwrap_err();
    assert_eq!(error.code(), "invalid_transition");
    let uploading = Fixture::new();
    uploading.create(&report_body()).unwrap();
    let error = patch(&uploading, r#"{"status":"new"}"#).unwrap_err();
    assert_eq!(error.code(), "invalid_transition");
}

#[test]
fn should_refuse_a_bad_patch() {
    let fixture = complete();
    insert_colony(&fixture, "col_other", "otherapp");
    let long_note = format!(r#"{{"triage_note":"{}"}}"#, "x".repeat(4_001));
    let long_url = format!(
        r#"{{"issue_url":"https://example.com/{}"}}"#,
        "x".repeat(2_048)
    );
    let cases = [
        (r#"{"colour":"red"}"#.to_owned(), "body"),
        ("[]".to_owned(), "body"),
        (r#"{"colony_id":"col_missing"}"#.to_owned(), "colony_id"),
        (r#"{"colony_id":"col_other"}"#.to_owned(), "colony_id"),
        (
            r#"{"issue_url":"ftp://example.com/1"}"#.to_owned(),
            "issue_url",
        ),
        (long_url, "issue_url"),
        (long_note, "triage_note"),
        (
            r#"{"status":"dismissed","triage_note":"why"}"#.to_owned(),
            "triage_note",
        ),
    ];
    for (body, field) in cases {
        let error = patch(&fixture, &body).unwrap_err();
        assert_eq!(
            (error.status(), error.field()),
            (400, Some(field)),
            "{body}"
        );
    }
    patch(&fixture, r#"{"status":"triaged"}"#).unwrap();
    let error = patch(&fixture, r#"{"status":"filed"}"#).unwrap_err();
    assert_eq!(error.field(), Some("issue_url"));
    assert_eq!(fixture.stored().status, ReportStatus::Triaged);
}

#[test]
fn should_finish_the_prune_on_retry_when_the_blob_delete_fails() {
    let fixture = complete();
    fixture.blobs.set_failing(true);
    let error = patch(&fixture, r#"{"status":"dismissed"}"#).unwrap_err();
    assert_eq!(error.status(), 503);
    let stored = fixture.stored();
    assert_eq!(
        (stored.status, stored.contents),
        (ReportStatus::Dismissed, None)
    );
    assert_eq!(
        block_on(fixture.meta.attachments(REPORT_ID)).unwrap().len(),
        2
    );
    fixture.blobs.set_failing(false);
    let error = patch(&fixture, r#"{"status":"dismissed"}"#).unwrap_err();
    assert_eq!(error.code(), "reduced");
    assert_eq!(fixture.blobs.keys(), Vec::<String>::new());
    assert_eq!(block_on(fixture.meta.attachments(REPORT_ID)).unwrap(), []);
}

#[test]
fn should_report_store_failures_while_patching() {
    let fixture = complete();
    fixture.meta.set_failing(true);
    assert_eq!(
        patch(&fixture, r#"{"status":"triaged"}"#)
            .unwrap_err()
            .status(),
        503
    );
    assert_eq!(
        list(&fixture, &ListParams::default()).unwrap_err().status(),
        503
    );
    assert_eq!(
        block_on(get_attachment(&fixture.server(), REPORT_ID, "att_1"))
            .unwrap_err()
            .status(),
        503
    );
}

#[test]
fn should_not_bring_back_a_report_another_request_reduced_meanwhile() {
    let fixture = complete();
    let seen_before_the_dismissal = fixture.stored();
    patch(&fixture, r#"{"status":"dismissed"}"#).unwrap();
    fixture
        .meta
        .script_report_reads(vec![Some(seen_before_the_dismissal)]);
    let error = patch(&fixture, r#"{"colony_id":"col_1"}"#).unwrap_err();
    assert_eq!((error.status(), error.code()), (409, "reduced"));
    let stored = fixture.stored();
    assert_eq!(
        (stored.status, stored.contents, stored.colony_id),
        (ReportStatus::Dismissed, None, None)
    );
}

#[test]
fn should_refuse_a_patch_built_on_a_report_another_request_changed() {
    let fixture = complete();
    let seen_before_the_triage = fixture.stored();
    fixture.clock.set(at("2026-12-09T11:00:00Z"));
    patch(&fixture, r#"{"status":"triaged"}"#).unwrap();
    fixture
        .meta
        .script_report_reads(vec![Some(seen_before_the_triage)]);
    fixture.clock.set(at("2026-12-09T11:05:00Z"));
    let error = patch(&fixture, r#"{"triage_note":"stale"}"#).unwrap_err();
    assert_eq!((error.status(), error.code()), (409, "conflict"));
    let stored = fixture.stored();
    assert_eq!(stored.status, ReportStatus::Triaged);
    assert_eq!(stored.updated_at, at("2026-12-09T11:00:00Z"));
    assert_eq!(stored.contents.unwrap().triage_note, None);
}

#[test]
fn should_say_not_found_when_the_report_was_deleted_meanwhile() {
    let fixture = complete();
    let seen_before_the_delete = fixture.stored();
    block_on(
        fixture
            .meta
            .delete_report_if_current(REPORT_ID, seen_before_the_delete.updated_at),
    )
    .unwrap();
    fixture
        .meta
        .script_report_reads(vec![Some(seen_before_the_delete)]);
    let error = patch(&fixture, r#"{"status":"triaged"}"#).unwrap_err();
    assert_eq!(error.status(), 404);
}

#[test]
fn should_link_the_colony_before_the_report_becomes_a_tombstone() {
    let fixture = complete();
    patch(&fixture, r#"{"status":"triaged","colony_id":"col_1"}"#).unwrap();
    let seen_before_the_note = fixture.stored();
    fixture.clock.set(at("2026-12-09T11:00:00Z"));
    patch(&fixture, r#"{"triage_note":"seen on iPad too"}"#).unwrap();
    fixture
        .meta
        .script_report_reads(vec![Some(seen_before_the_note)]);
    let filing = format!(r#"{{"status":"filed","issue_url":"{ISSUE}"}}"#);
    let error = patch(&fixture, &filing).unwrap_err();
    assert_eq!(error.code(), "conflict");
    // The issue exists, so its colony is linked even though this write lost the race; the
    // report is untouched, and filing it again finishes the job.
    assert_eq!(
        colony(&fixture, COLONY_ID).issue_url.as_deref(),
        Some(ISSUE)
    );
    assert_eq!(fixture.stored().status, ReportStatus::Triaged);
    // Losing the race must not cost the report that stays open its attachments.
    assert_eq!(fixture.blobs.keys().len(), 2);
    assert_eq!(
        block_on(fixture.meta.attachments(REPORT_ID)).unwrap().len(),
        2
    );
    let report = patch(&fixture, &filing).unwrap();
    assert_eq!(report.status, ReportStatus::Filed);
    assert_eq!(fixture.stored(), report);
}

#[test]
fn should_refuse_a_stale_patch_even_when_the_clock_has_not_moved() {
    let fixture = complete();
    let seen_before_the_triage = fixture.stored();
    patch(&fixture, r#"{"status":"triaged"}"#).unwrap();
    assert!(fixture.stored().updated_at > seen_before_the_triage.updated_at);
    fixture
        .meta
        .script_report_reads(vec![Some(seen_before_the_triage)]);
    let error = patch(&fixture, r#"{"colony_id":"col_1"}"#).unwrap_err();
    assert_eq!(error.code(), "conflict");
    assert_eq!(fixture.stored().colony_id, None);
}
