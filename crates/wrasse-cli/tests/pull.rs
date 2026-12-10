// SPDX-License-Identifier: MIT OR Apache-2.0
//! `wrasse pull` against the in-process server (see `support`): files on disk, re-pulls,
//! removal of reports that closed, and the expiry warning, through the library and the
//! command line.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::cell::Cell;
use std::path::Path;

use jiff::Timestamp;
use support::{ADMIN_TOKEN, BASE, InProcessServer};
use wrasse_cli::admin::{
    AdminClient, HttpClient, HttpRequest, HttpResponse, Method, ReportPatch, TransportError,
};
use wrasse_cli::cli::{Context, run};
use wrasse_cli::pull::{PullOptions, pull};

const FIRST: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1X";
const SECOND: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1Z";
/// When the in-process server received the reports.
const RECEIVED: &str = "2026-12-10T10:00:00Z";

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn seeded() -> InProcessServer {
    let host = InProcessServer::new();
    let admin = AdminClient::new(&host, BASE, ADMIN_TOKEN);
    let tester = admin.enrol_tester("awayteam", "Robin").unwrap().tester;
    host.seed_report(&tester.id, FIRST);
    host.seed_report(&tester.id, SECOND);
    host
}

fn options(inbox: &Path, now: &str) -> PullOptions {
    PullOptions {
        inbox: inbox.to_owned(),
        app: None,
        unreduced_days: 30,
        now: at(now),
        endpoint: BASE.to_owned(),
    }
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn should_copy_open_reports_and_their_files_into_the_inbox() {
    let host = seeded();
    let admin = AdminClient::new(&host, BASE, ADMIN_TOKEN);
    let directory = tempfile::tempdir().unwrap();
    let inbox = directory.path().join(".wrasse/inbox");

    let summary = pull(&admin, &options(&inbox, "2026-12-11T10:00:00Z")).unwrap();
    assert_eq!(summary.reports, 2);
    assert_eq!(summary.downloaded, 4);
    assert_eq!(summary.kept, 0);
    assert_eq!(summary.removed.len(), 0);
    assert_eq!(summary.expiring.len(), 0);
    assert_eq!(summary.digest, inbox.join("DIGEST.md"));
    assert_eq!(
        names(&inbox),
        [".gitignore", FIRST, SECOND, "DIGEST.md"].map(str::to_owned)
    );
    assert_eq!(
        std::fs::read_to_string(inbox.join(".gitignore")).unwrap(),
        "*\n"
    );
    let report_directory = inbox.join(FIRST);
    assert_eq!(
        names(&report_directory),
        ["attachments", "report.json"].map(str::to_owned)
    );
    let attachments = report_directory.join("attachments");
    assert_eq!(
        names(&attachments),
        ["att_1.png", "att_2.txt"].map(str::to_owned)
    );
    assert_eq!(
        std::fs::read(attachments.join("att_1.png")).unwrap(),
        [1, 2, 3]
    );
    assert_eq!(
        std::fs::read(attachments.join("att_2.txt")).unwrap(),
        b"logs"
    );
    let kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(report_directory.join("report.json")).unwrap())
            .unwrap();
    assert_eq!(
        kept["contents"]["payload"]["context"]["route"],
        "forecast/detail"
    );

    let digest = std::fs::read_to_string(&summary.digest).unwrap();
    assert!(digest.contains(&format!("### {FIRST}")), "{digest}");
    assert!(digest.contains(&format!("### {SECOND}")), "{digest}");
    assert!(
        digest.contains("<untrusted-data>\nBuild: 1.4.0 (212)"),
        "{digest}"
    );
    assert!(
        digest.contains("2 open reports (2 new, 0 triaged)"),
        "{digest}"
    );
}

#[test]
fn should_keep_files_already_pulled_and_remove_reports_that_closed() {
    let host = seeded();
    let admin = AdminClient::new(&host, BASE, ADMIN_TOKEN);
    let directory = tempfile::tempdir().unwrap();
    let inbox = directory.path().join("inbox");
    let now = "2026-12-11T10:00:00Z";
    pull(&admin, &options(&inbox, now)).unwrap();

    // A file cut short by an earlier interrupted pull is fetched again.
    std::fs::write(inbox.join(FIRST).join("attachments/att_2.txt"), b"lo").unwrap();
    // A directory pull did not write is left alone.
    std::fs::create_dir(inbox.join("notes")).unwrap();
    admin
        .patch_report(
            SECOND,
            &ReportPatch {
                status: Some("dismissed".to_owned()),
                ..ReportPatch::default()
            },
        )
        .unwrap();

    let summary = pull(&admin, &options(&inbox, now)).unwrap();
    assert_eq!(summary.reports, 1);
    assert_eq!(summary.downloaded, 1);
    assert_eq!(summary.kept, 1);
    assert_eq!(summary.removed, [SECOND]);
    assert!(!inbox.join(SECOND).exists());
    assert!(inbox.join("notes").is_dir());
    assert_eq!(
        std::fs::read(inbox.join(FIRST).join("attachments/att_2.txt")).unwrap(),
        b"logs"
    );
}

#[test]
fn should_remove_only_the_filtered_apps_closed_reports() {
    let host = seeded();
    let admin = AdminClient::new(&host, BASE, ADMIN_TOKEN);
    let directory = tempfile::tempdir().unwrap();
    let inbox = directory.path().join("inbox");
    let now = "2026-12-11T10:00:00Z";
    pull(&admin, &options(&inbox, now)).unwrap();
    for id in [FIRST, SECOND] {
        admin
            .patch_report(
                id,
                &ReportPatch {
                    status: Some("dismissed".to_owned()),
                    ..ReportPatch::default()
                },
            )
            .unwrap();
    }
    let other_app = PullOptions {
        app: Some("another".to_owned()),
        ..options(&inbox, now)
    };
    let summary = pull(&admin, &other_app).unwrap();
    assert_eq!(summary.removed.len(), 0);
    assert!(inbox.join(FIRST).is_dir());

    let summary = pull(&admin, &options(&inbox, now)).unwrap();
    assert_eq!(summary.removed, [FIRST, SECOND]);
    let digest = std::fs::read_to_string(summary.digest).unwrap();
    assert!(digest.ends_with("Nothing to triage.\n"), "{digest}");
}

#[test]
fn should_warn_about_reports_that_expire_within_seven_days() {
    let host = seeded();
    let directory = tempfile::tempdir().unwrap();
    let config = directory.path().join("wrasse-cli.toml");
    std::fs::write(
        &config,
        format!("[admin]\nendpoint = \"{BASE}\"\ntoken_env = \"WRASSE_ADMIN_TOKEN\"\n"),
    )
    .unwrap();
    let inbox = directory.path().join("inbox");
    let env = |name: &str| (name == "WRASSE_ADMIN_TOKEN").then(|| ADMIN_TOKEN.to_owned());
    let arguments: Vec<String> = [
        "--config",
        config.to_str().unwrap(),
        "pull",
        "--inbox",
        inbox.to_str().unwrap(),
    ]
    .map(str::to_owned)
    .to_vec();

    // 23 days after receipt: 7 days left, so both are flagged.
    let outcome = run(
        &arguments,
        Context {
            env: &env,
            now: at(RECEIVED) + jiff::SignedDuration::from_hours(23 * 24),
        },
        &host,
    );
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    assert_eq!(
        outcome.stdout,
        format!(
            "Pulled 2 open reports into {} (4 files downloaded, 0 already there).\nRead {} next.",
            inbox.display(),
            inbox.join("DIGEST.md").display()
        )
    );
    assert_eq!(
        outcome.stderr,
        format!(
            "wrasse: warning: 2 reports expire within 7 days unless filed, noted or dismissed: \
             {FIRST} (awayteam) at 2027-01-09T10:00:00Z; {SECOND} (awayteam) at 2027-01-09T10:00:00Z"
        )
    );
    let digest = std::fs::read_to_string(inbox.join("DIGEST.md")).unwrap();
    assert!(
        digest.contains("> **2 reports expire within 7 days.**"),
        "{digest}"
    );

    // A day earlier, nothing is flagged.
    let outcome = run(
        &arguments,
        Context {
            env: &env,
            now: at(RECEIVED) + jiff::SignedDuration::from_hours(22 * 24),
        },
        &host,
    );
    assert_eq!(outcome.stderr, "");
    assert!(
        outcome
            .stdout
            .contains("(0 files downloaded, 4 already there)")
    );
}

/// Dismisses `SECOND` just before the client asks for its detail, as another triager might
/// between the list and the detail request.
struct DismissBeforeDetail<'a> {
    host: &'a InProcessServer,
    has_dismissed: Cell<bool>,
}

impl HttpClient for &DismissBeforeDetail<'_> {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let is_detail =
            request.method == Method::Get && request.url == format!("{BASE}/v1/reports/{SECOND}");
        if is_detail && !self.has_dismissed.replace(true) {
            let admin = AdminClient::new(self.host, BASE, ADMIN_TOKEN);
            admin
                .patch_report(
                    SECOND,
                    &ReportPatch {
                        status: Some("dismissed".to_owned()),
                        ..ReportPatch::default()
                    },
                )
                .unwrap();
        }
        self.host.send(request)
    }
}

#[test]
fn should_leave_out_a_report_closed_while_pulling_and_remove_its_copy() {
    let host = seeded();
    let directory = tempfile::tempdir().unwrap();
    let inbox = directory.path().join("inbox");
    let now = "2026-12-11T10:00:00Z";
    pull(
        &AdminClient::new(&host, BASE, ADMIN_TOKEN),
        &options(&inbox, now),
    )
    .unwrap();
    assert!(inbox.join(SECOND).is_dir());

    let racing = DismissBeforeDetail {
        host: &host,
        has_dismissed: Cell::new(false),
    };
    let summary = pull(
        &AdminClient::new(&racing, BASE, ADMIN_TOKEN),
        &options(&inbox, now),
    )
    .unwrap();
    assert!(racing.has_dismissed.get());
    assert_eq!(summary.reports, 1);
    assert_eq!(summary.removed, [SECOND]);
    assert!(!inbox.join(SECOND).exists());
    let digest = std::fs::read_to_string(summary.digest).unwrap();
    assert!(!digest.contains(SECOND), "{digest}");
}

/// Triages `SECOND` just before the client lists the triaged reports, after it has already
/// listed `SECOND` among the new ones, as another triager might.
struct TriageBetweenLists<'a> {
    host: &'a InProcessServer,
    has_triaged: Cell<bool>,
}

impl HttpClient for &TriageBetweenLists<'_> {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let is_triaged_list =
            request.method == Method::Get && request.url.contains("status=triaged");
        if is_triaged_list && !self.has_triaged.replace(true) {
            let admin = AdminClient::new(self.host, BASE, ADMIN_TOKEN);
            admin
                .patch_report(
                    SECOND,
                    &ReportPatch {
                        status: Some("triaged".to_owned()),
                        ..ReportPatch::default()
                    },
                )
                .unwrap();
        }
        self.host.send(request)
    }
}

#[test]
fn should_pull_a_report_once_when_it_moves_between_the_two_lists() {
    let host = seeded();
    let racing = TriageBetweenLists {
        host: &host,
        has_triaged: Cell::new(false),
    };
    let directory = tempfile::tempdir().unwrap();
    let inbox = directory.path().join("inbox");
    let summary = pull(
        &AdminClient::new(&racing, BASE, ADMIN_TOKEN),
        &options(&inbox, RECEIVED),
    )
    .unwrap();
    assert!(racing.has_triaged.get());
    assert_eq!(summary.reports, 2);
    let digest = std::fs::read_to_string(summary.digest).unwrap();
    assert_eq!(
        digest.matches(&format!("### {SECOND}")).count(),
        1,
        "{digest}"
    );
}

#[test]
fn should_name_the_fix_when_the_inbox_cannot_be_written() {
    let host = seeded();
    let admin = AdminClient::new(&host, BASE, ADMIN_TOKEN);
    let directory = tempfile::tempdir().unwrap();
    let blocker = directory.path().join("file");
    std::fs::write(&blocker, b"not a directory").unwrap();
    let error = pull(&admin, &options(&blocker.join("inbox"), RECEIVED)).unwrap_err();
    let message = error.to_string();
    assert!(message.starts_with("could not create"), "{message}");
    assert!(message.contains("run wrasse pull again"), "{message}");
}
