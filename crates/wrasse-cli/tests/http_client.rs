// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `ureq` client and the `wrasse` binary against a local stub server that plays back
//! scripted responses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use wrasse_cli::admin::{AdminClient, AdminError, HttpClient, HttpRequest, Method, ReportPatch};
use wrasse_cli::http::UreqClient;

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
    let base = format!("http://{}/team-a", listener.local_addr().unwrap());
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

const COLONY: &str = r#"{"id":"col_1","app_id":"awayteam","title":"Title","issue_url":null,"created_at":"x","updated_at":"x"}"#;
const TESTER: &str = r#"{"id":"tst_1","app_id":"awayteam","name":"Sam","created_at":"2026-12-10T10:00:00Z","revoked_at":null}"#;

#[test]
fn should_send_each_method_with_the_admin_token() {
    let report = r#"{"id":"r1","app_id":"awayteam","tester_id":"tst_1","status":"triaged","kind":"bug","severity":null,"created_at":"x","received_at":"x","updated_at":"x","reduced_at":null,"app":{"version":"1.0","build":"7","commit":"abc1234","channel":null},"colony_id":"col_1","issue_url":null,"contents":null}"#;
    let (base, server) = stub(vec![
        reply(
            "200 OK",
            "Content-Type: application/json\r\n",
            r#"{"colonies":[]}"#,
        ),
        reply("201 Created", "", COLONY),
        reply("200 OK", "", report),
        reply("200 OK", "", TESTER),
    ]);
    let admin = AdminClient::new(UreqClient::default(), &base, "admin-secret");
    assert_eq!(admin.colonies(None).unwrap().len(), 0);
    assert_eq!(
        admin.create_colony("awayteam", "Title").unwrap().id,
        "col_1"
    );
    let patched = admin
        .patch_report(
            "r1",
            &ReportPatch {
                colony_id: Some("col_1".to_owned()),
                ..ReportPatch::default()
            },
        )
        .unwrap();
    assert_eq!(patched.colony_id.as_deref(), Some("col_1"));
    admin.revoke_tester("tst_1").unwrap();

    let seen = server.join().unwrap();
    let lines: Vec<&str> = seen.iter().map(|seen| seen.request_line.as_str()).collect();
    assert_eq!(
        lines,
        [
            "GET /team-a/v1/colonies HTTP/1.1",
            "POST /team-a/v1/colonies HTTP/1.1",
            "PATCH /team-a/v1/reports/r1 HTTP/1.1",
            "DELETE /team-a/v1/testers/tst_1 HTTP/1.1",
        ]
    );
    assert!(
        seen.iter()
            .all(|seen| seen.header("authorization") == Some("Bearer admin-secret"))
    );
    assert!(
        seen[0]
            .header("user-agent")
            .unwrap()
            .starts_with("wrasse-cli/")
    );
    assert_eq!(seen[1].header("content-type"), Some("application/json"));
    assert_eq!(seen[1].body, br#"{"app_id":"awayteam","title":"Title"}"#);
    assert_eq!(seen[2].body, br#"{"colony_id":"col_1"}"#);
}

#[test]
fn should_not_follow_redirects() {
    let (base, server) = stub(vec![reply(
        "302 Found",
        "Location: https://elsewhere.example.com/\r\n",
        "",
    )]);
    let admin = AdminClient::new(UreqClient::default(), &base, "admin-secret");
    let error = admin.colonies(None).unwrap_err();
    assert_eq!(
        error,
        AdminError::Redirected {
            location: "https://elsewhere.example.com/".to_owned()
        }
    );
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn should_report_a_server_that_does_not_answer() {
    // Bind, then close, so the port is very likely refused.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let client = UreqClient::with_timeouts(Duration::from_secs(2), Duration::from_secs(5));
    let error = client
        .send(&HttpRequest {
            method: Method::Get,
            url: format!("http://127.0.0.1:{port}/v1/colonies"),
            authorization: "Bearer x".to_owned(),
            json_body: None,
        })
        .unwrap_err();
    assert_ne!(error.0.len(), 0);
}

#[test]
fn should_report_an_answer_cut_short() {
    let (base, server) = stub(vec![
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nshort".to_owned(),
    ]);
    let error = UreqClient::default()
        .send(&HttpRequest {
            method: Method::Get,
            url: format!("{base}/v1/colonies"),
            authorization: "Bearer x".to_owned(),
            json_body: None,
        })
        .unwrap_err();
    assert!(error.0.starts_with("could not read the answer"), "{error}");
    server.join().unwrap();
}

#[test]
fn should_check_the_connection_from_the_binary() {
    let (base, server) = stub(vec![reply(
        "200 OK",
        "Content-Type: application/json\r\n",
        &format!(r#"{{"colonies":[{COLONY}]}}"#),
    )]);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("wrasse-cli.toml");
    std::fs::write(
        &path,
        format!("[admin]\nendpoint = \"{base}\"\ntoken_env = \"WRASSE_TEST_ADMIN_TOKEN\"\n"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_wrasse"))
        .args(["--config", path.to_str().unwrap(), "check"])
        .env("WRASSE_TEST_ADMIN_TOKEN", "admin-secret")
        .output()
        .expect("the wrasse binary runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        stdout.trim_end(),
        format!(
            "Connected to {base} with the token in WRASSE_TEST_ADMIN_TOKEN: 1 colony; no sinks configured."
        )
    );
    let seen = server.join().unwrap();
    assert_eq!(seen[0].header("authorization"), Some("Bearer admin-secret"));
}
