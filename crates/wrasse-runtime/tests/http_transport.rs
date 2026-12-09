// SPDX-License-Identifier: MIT OR Apache-2.0
//! The HTTP transport against a local stub server that plays back scripted responses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use wrasse_core::queue::{AttachmentOutcome, Transport, TransportError};
use wrasse_core::report::{AttachmentKind, AttachmentRef};
use wrasse_runtime::HttpTransport;

const TOKEN: &str = "tester-token-0123456789";

/// One request as the stub saw it.
#[derive(Debug)]
struct Seen {
    request_line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Serves one scripted response per connection, then returns what it saw.
fn stub(responses: Vec<String>) -> (String, JoinHandle<Vec<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/team-a/", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        responses
            .into_iter()
            .map(|response| {
                let (stream, _) = listener.accept().unwrap();
                answer(stream, &response)
            })
            .collect()
    });
    (base, handle)
}

fn answer(stream: TcpStream, response: &str) -> Seen {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).unwrap();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap();
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    let length = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, value)| value.parse::<usize>().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let mut stream = reader.into_inner();
    stream.write_all(response.as_bytes()).unwrap();
    stream.flush().unwrap();
    Seen {
        request_line: request_line.trim_end().to_owned(),
        headers,
        body,
    }
}

fn reply(status: &str, extra_headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n{body}",
        body.len()
    )
}

fn screenshot() -> AttachmentRef {
    AttachmentRef {
        id: "att_1".to_owned(),
        kind: AttachmentKind::Screenshot,
        mime: "image/png".to_owned(),
        bytes: 3,
        annotated: Some(true),
    }
}

#[test]
fn should_post_the_report_with_the_tester_token() {
    let (base, server) = stub(vec![
        reply("201 Created", "", "{}"),
        reply("200 OK", "", "{}"),
    ]);
    let mut transport = HttpTransport::new(&base, Some(TOKEN));
    transport.create_report(r#"{"id":"r1"}"#).unwrap();
    transport.create_report(r#"{"id":"r1"}"#).unwrap();
    let seen = server.join().unwrap();
    assert_eq!(seen[0].request_line, "POST /team-a/v1/reports HTTP/1.1");
    assert_eq!(
        seen[0].header("authorization"),
        Some("Bearer tester-token-0123456789")
    );
    assert_eq!(seen[0].header("content-type"), Some("application/json"));
    assert!(seen[0].header("user-agent").unwrap().starts_with("wrasse/"));
    assert_eq!(seen[0].body, br#"{"id":"r1"}"#);
}

#[test]
fn should_put_attachment_bytes_and_read_both_outcomes() {
    let (base, server) = stub(vec![
        reply("201 Created", "", ""),
        reply("204 No Content", "", ""),
        reply("410 Gone", "", ""),
    ]);
    let mut transport = HttpTransport::new(&base, Some(TOKEN));
    let attachment = screenshot();
    let first = transport
        .upload_attachment("r1", &attachment, b"png")
        .unwrap();
    let again = transport
        .upload_attachment("r1", &attachment, b"png")
        .unwrap();
    let complete = transport
        .upload_attachment("r1", &attachment, b"png")
        .unwrap();
    assert_eq!(first, AttachmentOutcome::Stored);
    assert_eq!(again, AttachmentOutcome::Stored);
    assert_eq!(complete, AttachmentOutcome::ReportComplete);
    let seen = server.join().unwrap();
    assert_eq!(
        seen[0].request_line,
        "PUT /team-a/v1/reports/r1/attachments/att_1 HTTP/1.1"
    );
    assert_eq!(seen[0].header("content-type"), Some("image/png"));
    assert_eq!(seen[0].body, b"png");
}

#[test]
fn should_send_no_authorization_without_a_token() {
    let (base, server) = stub(vec![reply("201 Created", "", "")]);
    HttpTransport::new(&base, None).create_report("{}").unwrap();
    assert_eq!(server.join().unwrap()[0].header("authorization"), None);
}

#[test]
fn should_map_refusals_to_the_queue_policy() {
    let envelope = |code: &str, message: &str| {
        format!(r#"{{"error":{{"code":"{code}","message":"{message}"}}}}"#)
    };
    let (base, server) = stub(vec![
        reply(
            "401 Unauthorized",
            "",
            &envelope("unauthorized", "token revoked"),
        ),
        reply("403 Forbidden", "", ""),
        reply("429 Too Many Requests", "Retry-After: 120\r\n", ""),
        reply("429 Too Many Requests", "", ""),
        reply(
            "429 Too Many Requests",
            "Retry-After: Wed, 09 Dec 2026 10:02:00 GMT\r\n",
            "",
        ),
        reply(
            "503 Service Unavailable",
            "",
            &envelope("maintenance", "back soon"),
        ),
        reply("408 Request Timeout", "", ""),
        reply(
            "413 Content Too Large",
            "",
            &envelope("too_large", "body over 64 KB"),
        ),
        reply("404 Not Found", "", "no such route"),
    ]);
    let mut transport = HttpTransport::new(&base, Some(TOKEN));
    let mut next = || transport.create_report("{}").unwrap_err();
    assert_eq!(
        next(),
        TransportError::Unauthorized {
            message: "token revoked".to_owned()
        }
    );
    assert_eq!(
        next(),
        TransportError::Unauthorized {
            message: "the server answered 403 with no explanation".to_owned()
        }
    );
    assert_eq!(
        next(),
        TransportError::RateLimited {
            retry_after_seconds: Some(120)
        }
    );
    assert_eq!(
        next(),
        TransportError::RateLimited {
            retry_after_seconds: None
        }
    );
    assert_eq!(
        next(),
        TransportError::RateLimited {
            retry_after_seconds: None
        }
    );
    assert_eq!(
        next(),
        TransportError::Unavailable {
            message: "503 maintenance: back soon".to_owned()
        }
    );
    assert!(
        matches!(next(), TransportError::Unavailable { message } if message.starts_with("408 http_408"))
    );
    assert_eq!(
        next(),
        TransportError::Rejected {
            status: 413,
            code: "too_large".to_owned(),
            message: "body over 64 KB".to_owned()
        }
    );
    assert_eq!(
        next(),
        TransportError::Rejected {
            status: 404,
            code: "http_404".to_owned(),
            message: "no such route".to_owned()
        }
    );
    assert_eq!(server.join().unwrap().len(), 9);
}

#[test]
fn should_refuse_to_follow_a_redirect() {
    let (base, server) = stub(vec![
        reply(
            "302 Found",
            "Location: https://elsewhere.example/v1/reports\r\n",
            "",
        ),
        reply("301 Moved Permanently", "", ""),
    ]);
    let mut transport = HttpTransport::new(&base, Some(TOKEN));
    let attachment = screenshot();
    let first = transport.create_report("{}").unwrap_err();
    let second = transport
        .upload_attachment("r1", &attachment, b"png")
        .unwrap_err();
    assert!(
        matches!(&first, TransportError::Unavailable { message } if message.contains("https://elsewhere.example/v1/reports") && message.contains("set endpoint")),
        "{first:?}"
    );
    assert!(
        matches!(&second, TransportError::Unavailable { message } if message.contains("another address")),
        "{second:?}"
    );
    // Exactly the two scripted requests: neither redirect was followed.
    assert_eq!(server.join().unwrap().len(), 2);
}

#[test]
fn should_call_an_absent_server_unavailable() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let mut transport = HttpTransport::new(&format!("http://{address}"), Some(TOKEN));
    let error = transport.create_report("{}").unwrap_err();
    assert!(
        matches!(error, TransportError::Unavailable { .. }),
        "{error:?}"
    );
}

#[test]
fn should_give_up_on_a_server_that_never_answers() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let holder = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        thread::sleep(Duration::from_secs(3));
        drop(stream);
    });
    let mut transport = HttpTransport::with_timeouts(
        &format!("http://{address}"),
        Some(TOKEN),
        Duration::from_secs(1),
        Duration::from_millis(500),
    );
    let error = transport.create_report("{}").unwrap_err();
    assert!(
        matches!(&error, TransportError::Unavailable { message } if message.contains("timeout")),
        "{error:?}"
    );
    holder.join().unwrap();
}

#[test]
fn should_build_from_a_checked_config() {
    let config: wrasse_core::config::WrasseConfig = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../conformance/config/valid/full.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let transport = HttpTransport::from_config(&config);
    assert_eq!(transport.base(), config.endpoint.trim_end_matches('/'));
}
