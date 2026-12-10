// SPDX-License-Identifier: MIT OR Apache-2.0
//! The admin client against the real server logic (see `support`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use support::{ADMIN_TOKEN, BASE, InProcessServer};
use wrasse_cli::admin::{AdminClient, AdminError, ReportFilter, ReportPatch};

#[test]
fn should_drive_a_report_from_new_to_a_filed_tombstone() {
    let host = InProcessServer::new();
    let admin = AdminClient::new(&host, &format!("{BASE}/"), ADMIN_TOKEN);

    let enrolled = admin.enrol_tester("awayteam", "Robin").unwrap();
    assert_eq!(enrolled.tester.name, "Robin");
    assert_ne!(enrolled.token.len(), 0);
    host.seed_report(&enrolled.tester.id, "01JF3K8Z9Q4V7M2N5P6R8T0W1X");
    host.seed_report(&enrolled.tester.id, "01JF3K8Z9Q4V7M2N5P6R8T0W1Z");

    let filter = ReportFilter {
        status: Some("new".to_owned()),
        app: Some("awayteam".to_owned()),
        limit: Some(1),
        ..ReportFilter::default()
    };
    let first_page = admin.list_reports(&filter, None).unwrap();
    assert_eq!(first_page.reports.len(), 1);
    assert!(first_page.next_cursor.is_some());
    let reports = admin.all_reports(&filter).unwrap();
    let ids: Vec<&str> = reports.iter().map(|report| report.id.as_str()).collect();
    assert_eq!(
        ids,
        ["01JF3K8Z9Q4V7M2N5P6R8T0W1X", "01JF3K8Z9Q4V7M2N5P6R8T0W1Z"]
    );
    let listed = &reports[0];
    assert_eq!(listed.status, "new");
    assert_eq!(listed.app_id, "awayteam");
    assert!(listed.contents.as_ref().unwrap().payload.is_none());
    assert_eq!(listed.attachments.len(), 0);

    let report = admin.report(&listed.id).unwrap();
    assert_eq!(report.app.commit, listed.app.commit);
    let contents = report.contents.as_ref().unwrap();
    assert!(contents.payload.is_some());
    let kinds: Vec<&str> = report.attachments.iter().map(|a| a.kind.as_str()).collect();
    assert_eq!(kinds, ["screenshot", "logs"]);
    assert!(report.attachments.iter().all(|a| a.uploaded_at.is_some()));

    let screenshot = admin.attachment(&report.id, "att_1").unwrap();
    assert_eq!(screenshot.mime, "image/png");
    assert_eq!(screenshot.bytes, vec![1, 2, 3]);

    let colony = admin
        .create_colony("awayteam", "Crash on the missions list")
        .unwrap();
    assert_eq!(
        admin.colonies(Some("awayteam")).unwrap(),
        vec![colony.clone()]
    );
    assert_eq!(admin.colonies(Some("another")).unwrap().len(), 0);

    let triaged = admin
        .patch_report(
            &report.id,
            &ReportPatch {
                status: Some("triaged".to_owned()),
                colony_id: Some(colony.id.clone()),
                triage_note: Some("Same crash as the other one".to_owned()),
                ..ReportPatch::default()
            },
        )
        .unwrap();
    assert_eq!(triaged.status, "triaged");
    assert_eq!(triaged.colony_id.as_deref(), Some(colony.id.as_str()));

    let filed = admin
        .patch_report(
            &report.id,
            &ReportPatch {
                status: Some("filed".to_owned()),
                issue_url: Some("https://github.com/acme/app/issues/1".to_owned()),
                ..ReportPatch::default()
            },
        )
        .unwrap();
    assert_eq!(filed.status, "filed");
    assert!(filed.contents.is_none());
    assert!(filed.reduced_at.is_some());
    assert_eq!(
        admin.colonies(None).unwrap()[0].issue_url.as_deref(),
        Some("https://github.com/acme/app/issues/1")
    );
    let error = admin.attachment(&report.id, "att_1").unwrap_err();
    assert!(matches!(error, AdminError::Refused { .. }), "{error}");

    let revoked = admin.revoke_tester(&enrolled.tester.id).unwrap();
    assert!(revoked.revoked_at.is_some());
}

#[test]
fn should_surface_the_servers_refusals() {
    let host = InProcessServer::new();
    let admin = AdminClient::new(&host, BASE, ADMIN_TOKEN);
    let error = admin.report("01JF3K8Z9Q4V7M2N5P6R8T0W1X").unwrap_err();
    assert!(
        matches!(&error, AdminError::Refused { status: 404, code, .. } if code == "not_found"),
        "{error:?}"
    );
    let error = admin.create_colony("unknown-app", "Title").unwrap_err();
    assert!(
        matches!(&error, AdminError::Refused { status: 400, field: Some(field), .. } if field == "app_id"),
        "{error:?}"
    );
    let error = admin
        .list_reports(
            &ReportFilter {
                since: Some("yesterday".to_owned()),
                ..ReportFilter::default()
            },
            None,
        )
        .unwrap_err();
    assert!(error.to_string().contains("since"), "{error}");

    let intruder = AdminClient::new(&host, BASE, "not-the-admin-token");
    let error = intruder.colonies(None).unwrap_err();
    assert!(
        matches!(error, AdminError::Unauthorized { status: 401, .. }),
        "{error:?}"
    );
}
