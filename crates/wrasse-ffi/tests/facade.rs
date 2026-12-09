// SPDX-License-Identifier: MIT OR Apache-2.0
//! The exported facade, called the way a Swift or Kotlin shell calls it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread::{self, JoinHandle};

use wrasse_ffi::{AttachmentType, LogLevel, ReportForm, Severity, Wrasse, WrasseError};

const REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1X";
const NOW: &str = "2026-12-08T23:41:07Z";

fn config(endpoint: &str, queue_dir: &Path) -> String {
    serde_json::json!({
        "endpoint": endpoint,
        "app": {
            "id": "awayteam",
            "version": "1.4.0",
            "build": "212",
            "commit": "9f2c1ab",
            "channel": "testflight"
        },
        "tester_token": "tester-token-0123456789",
        "queue_dir": queue_dir.to_str().unwrap()
    })
    .to_string()
}

fn trigger(id: &str) -> String {
    serde_json::json!({
        "now": NOW,
        "id": id,
        "platform": {
            "os": "ios",
            "os_version": "26.1",
            "device": "iPhone17,1",
            "locale": "en-US",
            "screen": { "w": 402, "h": 874, "scale": 3.0, "orientation": "portrait" },
            "theme": "dark"
        },
        "state": { "contact": "ann@example.com" }
    })
    .to_string()
}

fn bug(note: &str) -> ReportForm {
    ReportForm {
        kind: "bug".to_owned(),
        severity: Some(Severity::Annoying),
        note: note.to_owned(),
        tags: vec!["layout".to_owned()],
        include_logs: true,
    }
}

/// Answers every connection with `201 Created` and an empty body, and counts the requests.
fn accepting_server(requests: usize) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        (0..requests)
            .map(|_| {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim_end().is_empty() {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let mut stream = reader.into_inner();
                stream
                    .write_all(
                        b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .unwrap();
                request_line.trim_end().to_owned()
            })
            .collect()
    });
    (endpoint, handle)
}

/// A loopback address nothing listens on.
fn closed_endpoint() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}/", listener.local_addr().unwrap())
}

#[test]
fn should_record_queue_and_upload_a_report() {
    let directory = tempfile::tempdir().unwrap();
    let (endpoint, server) = accepting_server(3);
    let wrasse = Wrasse::new(&config(&endpoint, directory.path())).unwrap();
    wrasse.screen_changed("trip/abc");
    wrasse.log_line(LogLevel::Trace, "trace");
    wrasse.log_line(LogLevel::Debug, "debug");
    wrasse.log_line(LogLevel::Info, "loaded trip abc");
    wrasse.log_line(LogLevel::Warn, "slow");
    wrasse.log_line(LogLevel::Error, "failed");
    let draft = wrasse.begin_report(&trigger(REPORT_ID)).unwrap();
    wrasse
        .attach(
            draft,
            AttachmentType::Screenshot,
            "image/png",
            vec![1, 2, 3],
            Some(true),
        )
        .unwrap();
    let submitted = wrasse
        .submit(draft, bug("Card overlaps the tab bar"))
        .unwrap();
    assert_eq!(submitted.report_id, REPORT_ID);
    assert_eq!(submitted.dropped, vec![]);
    assert_eq!(wrasse.queue_len().unwrap(), 1);

    let flushed = wrasse.flush_queue(NOW).unwrap();
    assert_eq!(flushed.sent, vec![REPORT_ID.to_owned()]);
    assert_eq!(flushed.dropped, vec![]);
    assert_eq!(flushed.remaining, 0);
    assert_eq!(flushed.retry_at, None);
    assert_eq!(wrasse.queue_len().unwrap(), 0);
    assert_eq!(
        server.join().unwrap(),
        vec![
            "POST /v1/reports HTTP/1.1".to_owned(),
            format!("PUT /v1/reports/{REPORT_ID}/attachments/att_1 HTTP/1.1"),
            format!("PUT /v1/reports/{REPORT_ID}/attachments/att_2 HTTP/1.1"),
        ]
    );
}

#[test]
fn should_keep_the_report_queued_while_the_server_is_unreachable() {
    let directory = tempfile::tempdir().unwrap();
    let wrasse = Wrasse::new(&config(&closed_endpoint(), directory.path())).unwrap();
    let draft = wrasse.begin_report(&trigger(REPORT_ID)).unwrap();
    wrasse
        .attach(
            draft,
            AttachmentType::Recording,
            "video/mp4",
            vec![0; 8],
            None,
        )
        .unwrap();
    wrasse
        .attach(
            draft,
            AttachmentType::File,
            "application/json",
            b"{}".to_vec(),
            None,
        )
        .unwrap();
    let mut form = bug("no network");
    form.severity = Some(Severity::Blocker);
    wrasse.submit(draft, form).unwrap();

    let flushed = wrasse.flush_queue(NOW).unwrap();
    assert_eq!(flushed.sent, Vec::<String>::new());
    assert_eq!(flushed.remaining, 1);
    assert!(flushed.retry_at.is_some());

    // A second Wrasse over the same directory, as after an app restart, still has it.
    drop(wrasse);
    let reopened = Wrasse::new(&config(&closed_endpoint(), directory.path())).unwrap();
    assert_eq!(reopened.queue_len().unwrap(), 1);
}

#[test]
fn should_name_the_config_field_at_fault() {
    let directory = tempfile::tempdir().unwrap();
    let error = Wrasse::new(&config("ftp://wrasse.example.com", directory.path())).unwrap_err();
    let WrasseError::Config {
        code,
        field,
        reason,
    } = error.clone()
    else {
        panic!("expected a config error, got {error:?}");
    };
    assert_eq!(code, "invalid");
    assert_eq!(field.as_deref(), Some("endpoint"));
    assert_eq!(error.to_string(), reason);

    let malformed = Wrasse::new("{").unwrap_err();
    assert!(
        matches!(&malformed, WrasseError::Config { code, field: None, .. } if code == "malformed"),
        "{malformed:?}"
    );
}

#[test]
fn should_report_a_queue_directory_that_cannot_be_opened() {
    let directory = tempfile::tempdir().unwrap();
    let blocker = directory.path().join("queue");
    std::fs::write(&blocker, b"a file, not a directory").unwrap();
    let error = Wrasse::new(&config(&closed_endpoint(), &blocker)).unwrap_err();
    assert!(
        matches!(&error, WrasseError::Queue { code, .. } if code == "store"),
        "{error:?}"
    );
}

#[test]
fn should_return_draft_errors_with_their_codes() {
    let directory = tempfile::tempdir().unwrap();
    let wrasse = Wrasse::new(&config(&closed_endpoint(), directory.path())).unwrap();
    let draft_code = |error: WrasseError| match error {
        WrasseError::Draft { code, .. } => code,
        other => panic!("expected a draft error, got {other:?}"),
    };

    assert_eq!(
        draft_code(wrasse.begin_report("[]").unwrap_err()),
        "invalid_trigger"
    );
    assert_eq!(
        draft_code(wrasse.begin_report(&trigger("not-a-ulid")).unwrap_err()),
        "invalid_trigger"
    );
    assert_eq!(
        draft_code(
            wrasse
                .attach(99, AttachmentType::File, "text/plain", vec![1], None)
                .unwrap_err()
        ),
        "unknown_draft"
    );

    let draft = wrasse.begin_report(&trigger(REPORT_ID)).unwrap();
    let mut form = bug("note");
    form.kind = "praise".to_owned();
    assert_eq!(
        draft_code(wrasse.submit(draft, form).unwrap_err()),
        "kind_not_offered"
    );

    wrasse.discard(draft);
    assert_eq!(
        draft_code(wrasse.submit(draft, bug("note")).unwrap_err()),
        "unknown_draft"
    );
    assert_eq!(wrasse.queue_len().unwrap(), 0);
}

#[test]
fn should_reject_a_time_that_is_not_rfc_3339() {
    let directory = tempfile::tempdir().unwrap();
    let wrasse = Wrasse::new(&config(&closed_endpoint(), directory.path())).unwrap();
    let error = wrasse.flush_queue("yesterday").unwrap_err();
    assert!(
        matches!(&error, WrasseError::Queue { code, reason } if code == "invalid_time" && reason.contains("yesterday")),
        "{error:?}"
    );
}

#[test]
fn should_report_a_queue_store_that_fails() {
    let directory = tempfile::tempdir().unwrap();
    let wrasse = Wrasse::new(&config(&closed_endpoint(), directory.path())).unwrap();
    std::fs::write(directory.path().join("entries/broken.json"), b"{not json").unwrap();
    let error = wrasse.queue_len().unwrap_err();
    assert!(
        matches!(&error, WrasseError::Queue { code, reason } if code == "store" && reason.contains("broken.json")),
        "{error:?}"
    );
    let draft = wrasse.begin_report(&trigger(REPORT_ID)).unwrap();
    assert!(matches!(
        wrasse.submit(draft, bug("note")).unwrap_err(),
        WrasseError::Queue { .. }
    ));
}
