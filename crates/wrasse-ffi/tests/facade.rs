// SPDX-License-Identifier: MIT OR Apache-2.0
//! The exported facade, called the way a Swift or Kotlin shell calls it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use wrasse_ffi::{AttachmentType, LogLevel, ReportForm, Severity, Wrasse, WrasseError};

const REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1X";
const SECOND_REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1Y";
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
fn should_prepare_the_report_without_queueing_it_or_closing_the_draft() {
    let directory = tempfile::tempdir().unwrap();
    let wrasse = Wrasse::new(&config(&closed_endpoint(), directory.path())).unwrap();
    wrasse.log_line(LogLevel::Info, "loaded trip abc");
    let draft = wrasse.begin_report(&trigger(REPORT_ID)).unwrap();
    wrasse
        .attach(
            draft,
            AttachmentType::Screenshot,
            "image/png",
            vec![7; 3],
            Some(true),
        )
        .unwrap();

    let prepared = wrasse.prepare(draft, bug("mail ann@example.com")).unwrap();

    assert_eq!(prepared.report_id, REPORT_ID);
    let report: serde_json::Value = serde_json::from_str(&prepared.report_json).unwrap();
    assert_eq!(report["id"], REPORT_ID);
    assert!(!prepared.report_json.contains("ann@example.com"));
    let ids: Vec<&str> = prepared.attachments.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["att_1", "att_2"]);
    assert_eq!(prepared.attachments[0].bytes, [7, 7, 7]);
    assert_eq!(wrasse.queue_len().unwrap(), 0);

    // The draft is still open: submitting it queues the same report.
    wrasse.submit(draft, bug("mail ann@example.com")).unwrap();
    assert_eq!(wrasse.queue_len().unwrap(), 1);
    let error = wrasse.prepare(draft, bug("again")).unwrap_err();
    assert!(matches!(error, WrasseError::Draft { code, .. } if code == "unknown_draft"));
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

    // The draft survived the failed enqueue: once storage is fixed, the same call succeeds.
    std::fs::remove_file(directory.path().join("entries/broken.json")).unwrap();
    let submitted = wrasse.submit(draft, bug("note")).unwrap();
    assert_eq!(submitted.report_id, REPORT_ID);
    assert_eq!(wrasse.queue_len().unwrap(), 1);
    assert!(matches!(
        wrasse.submit(draft, bug("note")).unwrap_err(),
        WrasseError::Draft { code, .. } if code == "unknown_draft"
    ));
}

/// A server for `requests` requests that holds each until `release` fires, answers the first
/// with `first_status` and the rest with `503`, and reports each request's arrival.
fn held_server(
    requests: usize,
    first_status: &'static str,
) -> (String, mpsc::Receiver<()>, mpsc::Sender<()>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/", listener.local_addr().unwrap());
    let (request_seen, request_arrived) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let server = thread::spawn(move || {
        let mut status = first_status;
        for stream in listener.incoming().take(requests) {
            let mut reader = BufReader::new(stream.unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line.trim_end().is_empty() {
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
            if request_seen.send(()).is_err() || released.recv().is_err() {
                return;
            }
            let reply =
                format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            reader.into_inner().write_all(reply.as_bytes()).unwrap();
            status = "503 Service Unavailable";
        }
    });
    (endpoint, request_arrived, release, server)
}

fn report_id(index: usize) -> String {
    format!("01JF3K8Z9Q4V7M2N5P6R8T{index:04}")
}

#[test]
fn should_queue_and_count_a_report_while_a_flush_waits_on_the_server() {
    let directory = tempfile::tempdir().unwrap();
    let (endpoint, request_arrived, release, server) = held_server(1, "201 Created");
    let wrasse = Wrasse::new(&config(&endpoint, directory.path())).unwrap();
    let first = wrasse.begin_report(&trigger(REPORT_ID)).unwrap();
    let mut without_logs = bug("first");
    without_logs.include_logs = false;
    wrasse.submit(first, without_logs).unwrap();

    let flushing = Arc::clone(&wrasse);
    let flush = thread::spawn(move || flushing.flush_queue(NOW).unwrap());
    request_arrived
        .recv_timeout(Duration::from_secs(10))
        .unwrap();

    // The flush is now blocked on the server; queueing must not wait for it.
    let (queued, queued_in_time) = mpsc::channel();
    let submitting = Arc::clone(&wrasse);
    thread::spawn(move || {
        let draft = submitting.begin_report(&trigger(SECOND_REPORT_ID)).unwrap();
        submitting.submit(draft, bug("second")).unwrap();
        queued.send(submitting.queue_len().unwrap()).unwrap();
    });
    let queue_len = queued_in_time.recv_timeout(Duration::from_secs(10));
    release.send(()).unwrap();
    assert_eq!(queue_len, Ok(2), "submit waited for the flush");

    // The first report went through, and the result still counts the one queued meanwhile.
    let flushed = flush.join().unwrap();
    assert_eq!(flushed.sent, vec![REPORT_ID.to_owned()]);
    assert_eq!(flushed.remaining, 1);
    assert_eq!(flushed.retry_at.as_deref(), Some(NOW));
    drop(release);
    server.join().unwrap();
    assert_eq!(wrasse.queue_len().unwrap(), 1);
}

#[test]
fn should_not_resurrect_a_report_evicted_while_it_uploads() {
    let directory = tempfile::tempdir().unwrap();
    let (endpoint, request_arrived, release, server) = held_server(2, "201 Created");
    let wrasse = Wrasse::new(&config(&endpoint, directory.path())).unwrap();
    // A full queue: 50 reports, the oldest with a screenshot whose upload comes second.
    for index in 0..50 {
        let draft = wrasse.begin_report(&trigger(&report_id(index))).unwrap();
        wrasse
            .attach(
                draft,
                AttachmentType::Screenshot,
                "image/png",
                vec![1],
                None,
            )
            .unwrap();
        wrasse.submit(draft, bug("full")).unwrap();
    }

    let flushing = Arc::clone(&wrasse);
    let flush = thread::spawn(move || flushing.flush_queue(NOW).unwrap());
    request_arrived
        .recv_timeout(Duration::from_secs(10))
        .unwrap();

    // While the oldest report's POST is held, a 51st report evicts it, bytes and all.
    let draft = wrasse.begin_report(&trigger(&report_id(50))).unwrap();
    let submitted = wrasse.submit(draft, bug("one more")).unwrap();
    assert_eq!(submitted.dropped.len(), 1);
    assert_eq!(submitted.dropped[0].id, report_id(0));
    release.send(()).unwrap();
    request_arrived
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
    release.send(()).unwrap();

    let flushed = flush.join().unwrap();
    drop(release);
    server.join().unwrap();
    assert_eq!(flushed.remaining, 50);
    assert_eq!(wrasse.queue_len().unwrap(), 50);
    let evicted = directory
        .path()
        .join(format!("entries/{}.json", report_id(0)));
    assert!(!evicted.exists(), "the flush wrote the evicted entry back");
}
