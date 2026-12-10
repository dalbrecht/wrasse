// SPDX-License-Identifier: MIT OR Apache-2.0
//! A client for the server's admin API (spec: Server): reports, attachments, colonies and
//! testers, over any [`HttpClient`].
//!
//! Every answer is parsed into the types below, which mirror the JSON `wrasse-server` writes.
//! An error answer becomes an [`AdminError`] that keeps the server's code and message.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Most pages [`AdminClient::all_reports`] follows before it stops, so a cursor loop on a
/// misbehaving server cannot run forever. At the server's 100 rows a page, 100,000 reports.
pub const MAX_PAGES: usize = 1_000;

/// An HTTP method the admin API uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// `GET`.
    Get,
    /// `POST`.
    Post,
    /// `PATCH`.
    Patch,
    /// `DELETE`.
    Delete,
}

impl Method {
    /// The method's name on the wire.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

/// One request to the admin API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// The method.
    pub method: Method,
    /// The full URL, query included.
    pub url: String,
    /// The `Authorization` header's value.
    pub authorization: String,
    /// A JSON body, for `POST` and `PATCH`.
    pub json_body: Option<Vec<u8>>,
}

/// One answer from the admin API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// The `Content-Type` header, when there is one.
    pub content_type: Option<String>,
    /// The `Location` header, when there is one.
    pub location: Option<String>,
    /// The body.
    pub body: Vec<u8>,
}

/// Why a request got no answer at all.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct TransportError(pub String);

/// Sends one request and returns the answer, whatever its status. Implemented over `ureq` by
/// [`crate::http::UreqClient`], and by in-process servers in tests.
pub trait HttpClient {
    /// Sends `request`.
    ///
    /// # Errors
    /// [`TransportError`] when the server could not be reached or the answer could not be read.
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError>;
}

/// Why an admin call failed. Each message says what happened and what to do next.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AdminError {
    /// No answer: the endpoint is wrong, or the network or server is down.
    #[error("could not reach {url}: {reason}; check admin.endpoint and that the server is running")]
    Unreachable {
        /// The URL asked for.
        url: String,
        /// The cause.
        reason: String,
    },
    /// The server refused the admin token.
    #[error(
        "the server refused the admin token ({status} {code}: {message}); check that the variable admin.token_env names holds the server's admin token"
    )]
    Unauthorized {
        /// `401` or `403`.
        status: u16,
        /// The server's error code.
        code: String,
        /// The server's message.
        message: String,
    },
    /// The server answered with a redirect, which the client never follows so the token goes
    /// only to the configured endpoint.
    #[error("the server redirected to {location}; set admin.endpoint to the server's final URL")]
    Redirected {
        /// Where it pointed.
        location: String,
    },
    /// The server refused the request; its message says why.
    #[error("the server answered {status} {code}: {message}")]
    Refused {
        /// The status code.
        status: u16,
        /// The server's error code, such as `not_found` or `invalid_transition`.
        code: String,
        /// The server's message.
        message: String,
        /// The field it names, when it names one.
        field: Option<String>,
    },
    /// The answer was not the JSON the admin API sends.
    #[error(
        "the server's answer to {operation} was not what this wrasse expects ({reason}); check that admin.endpoint is a Wrasse server of a matching version"
    )]
    UnexpectedAnswer {
        /// The call, such as `GET /v1/reports`.
        operation: String,
        /// What did not parse.
        reason: String,
    },
    /// [`AdminClient::all_reports`] stopped after [`MAX_PAGES`] pages.
    #[error(
        "stopped after {pages} pages of reports; narrow the request with --app, --status or --since"
    )]
    TooManyPages {
        /// Pages read.
        pages: usize,
    },
}

/// The app build a report came from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AppBuild {
    /// The marketing version.
    pub version: String,
    /// The build number.
    pub build: String,
    /// The source commit.
    pub commit: String,
    /// The release channel, such as `testflight`.
    pub channel: Option<String>,
}

/// What an open report says. A tombstone has none.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReportContents {
    /// The operating system.
    pub os: String,
    /// Its version.
    pub os_version: String,
    /// The device model.
    pub device: String,
    /// The screen or route the tester was on.
    pub route: Option<String>,
    /// The tester's note.
    pub note: String,
    /// The triager's note.
    pub triage_note: Option<String>,
    /// The report as the device sent it; only in a single report's answer.
    pub payload: Option<Value>,
}

/// A report as the admin API returns it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Report {
    /// The report id.
    pub id: String,
    /// The app.
    pub app_id: String,
    /// The tester who sent it.
    pub tester_id: String,
    /// `uploading`, `new`, `triaged`, `filed`, `noted` or `dismissed`.
    pub status: String,
    /// `bug`, `idea`, `ux` or `question`.
    pub kind: String,
    /// The tester's severity, when they gave one.
    pub severity: Option<String>,
    /// When the device made it (RFC 3339).
    pub created_at: String,
    /// When the server received it.
    pub received_at: String,
    /// When it last changed.
    pub updated_at: String,
    /// When it was reduced to a tombstone.
    pub reduced_at: Option<String>,
    /// The build.
    pub app: AppBuild,
    /// The colony it is grouped into.
    pub colony_id: Option<String>,
    /// The issue it was filed as.
    pub issue_url: Option<String>,
    /// Its contents; `None` for a tombstone.
    pub contents: Option<ReportContents>,
    /// Its attachments' metadata; only in a single report's answer, and empty once reduced.
    #[serde(default)]
    pub attachments: Vec<AttachmentInfo>,
}

/// An attachment's metadata.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AttachmentInfo {
    /// The attachment id.
    pub id: String,
    /// `screenshot`, `log` or another kind the core defines.
    #[serde(rename = "type")]
    pub kind: String,
    /// Its MIME type.
    pub mime: String,
    /// Its size.
    pub bytes: u64,
    /// Whether the tester marked it up.
    pub annotated: bool,
    /// When its bytes arrived; `None` while still uploading.
    pub uploaded_at: Option<String>,
}

/// One page of `GET /v1/reports`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReportPage {
    /// The reports, oldest received first.
    pub reports: Vec<Report>,
    /// Pass to the next request for the next page.
    pub next_cursor: Option<String>,
}

/// An attachment's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentBytes {
    /// The MIME type the server sent.
    pub mime: String,
    /// The bytes.
    pub bytes: Vec<u8>,
}

/// A colony: reports grouped as one issue.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Colony {
    /// The colony id.
    pub id: String,
    /// The app.
    pub app_id: String,
    /// The issue title.
    pub title: String,
    /// The issue it was filed as.
    pub issue_url: Option<String>,
    /// When it was made.
    pub created_at: String,
    /// When it last changed.
    pub updated_at: String,
}

/// A tester.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Tester {
    /// The tester id.
    pub id: String,
    /// The app.
    pub app_id: String,
    /// The name the operator gave.
    pub name: String,
    /// When it was enrolled.
    pub created_at: String,
    /// When its token was revoked.
    pub revoked_at: Option<String>,
}

/// A newly enrolled tester and its token, which the server shows only once.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct EnrolledTester {
    /// The tester.
    #[serde(flatten)]
    pub tester: Tester,
    /// The token for the tester's build.
    pub token: String,
}

impl std::fmt::Debug for EnrolledTester {
    // The token is a credential; keep it out of debug output and logs.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EnrolledTester")
            .field("tester", &self.tester)
            .field("token", &"<redacted>")
            .finish()
    }
}

/// Which reports to list. Unset fields do not filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReportFilter {
    /// A status.
    pub status: Option<String>,
    /// An app.
    pub app: Option<String>,
    /// A kind.
    pub kind: Option<String>,
    /// A build number.
    pub build: Option<String>,
    /// Received at or after this RFC 3339 time.
    pub since: Option<String>,
    /// Rows per page, 1 to 100; the server's default when unset.
    pub limit: Option<u16>,
}

/// A change to a report (`PATCH /v1/reports/{id}`). Unset fields are left alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReportPatch {
    /// The status to move to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// The colony to group it into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colony_id: Option<String>,
    /// The issue it was filed as.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_url: Option<String>,
    /// The triager's note.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub triage_note: Option<String>,
}

/// The admin API of one server.
#[derive(Debug)]
pub struct AdminClient<H> {
    http: H,
    base: String,
    authorization: String,
}

impl<H: HttpClient> AdminClient<H> {
    /// A client for the server at `endpoint` (a checked `admin.endpoint`), sending `token`.
    #[must_use]
    pub fn new(http: H, endpoint: &str, token: &str) -> Self {
        Self {
            http,
            base: endpoint.trim_end_matches('/').to_owned(),
            authorization: format!("Bearer {token}"),
        }
    }

    /// One page of reports, starting after `cursor`.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails.
    pub fn list_reports(
        &self,
        filter: &ReportFilter,
        cursor: Option<&str>,
    ) -> Result<ReportPage, AdminError> {
        let limit = filter.limit.map(|limit| limit.to_string());
        let query = query_string(&[
            ("status", filter.status.as_deref()),
            ("app", filter.app.as_deref()),
            ("kind", filter.kind.as_deref()),
            ("build", filter.build.as_deref()),
            ("since", filter.since.as_deref()),
            ("limit", limit.as_deref()),
            ("cursor", cursor),
        ]);
        self.call_json(
            Method::Get,
            &format!("/v1/reports{query}"),
            "GET /v1/reports",
            None,
        )
    }

    /// Every report the filter matches, following cursors.
    ///
    /// # Errors
    /// [`AdminError`] when a page fails, or [`AdminError::TooManyPages`] after [`MAX_PAGES`].
    pub fn all_reports(&self, filter: &ReportFilter) -> Result<Vec<Report>, AdminError> {
        let mut reports = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let page = self.list_reports(filter, cursor.as_deref())?;
            reports.extend(page.reports);
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => return Ok(reports),
            }
        }
        Err(AdminError::TooManyPages { pages: MAX_PAGES })
    }

    /// One report with its payload and attachments' metadata.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails; [`AdminError::Refused`] with `not_found` when there
    /// is no such report.
    pub fn report(&self, report_id: &str) -> Result<Report, AdminError> {
        self.report_document(report_id).map(|(report, _)| report)
    }

    /// One report, both parsed and as the JSON the server sent, so a caller can keep every
    /// field, including ones this version does not know.
    ///
    /// # Errors
    /// As [`Self::report`].
    pub fn report_document(&self, report_id: &str) -> Result<(Report, Value), AdminError> {
        const OPERATION: &str = "GET /v1/reports/{id}";
        let document: Value = self.call_json(
            Method::Get,
            &format!("/v1/reports/{}", encode(report_id)),
            OPERATION,
            None,
        )?;
        let report =
            Report::deserialize(&document).map_err(|error| AdminError::UnexpectedAnswer {
                operation: OPERATION.to_owned(),
                reason: error.to_string(),
            })?;
        Ok((report, document))
    }

    /// An attachment's bytes.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails.
    pub fn attachment(
        &self,
        report_id: &str,
        attachment_id: &str,
    ) -> Result<AttachmentBytes, AdminError> {
        let response = self.call(
            Method::Get,
            &format!(
                "/v1/reports/{}/attachments/{}",
                encode(report_id),
                encode(attachment_id)
            ),
            None,
        )?;
        Ok(AttachmentBytes {
            mime: response
                .content_type
                .unwrap_or_else(|| "application/octet-stream".to_owned()),
            bytes: response.body,
        })
    }

    /// Groups, links, annotates or moves a report, and returns it as it now is.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails; the server's code says why it refused (for example
    /// `invalid_transition`, `reduced` or `conflict`).
    pub fn patch_report(&self, report_id: &str, patch: &ReportPatch) -> Result<Report, AdminError> {
        self.call_json(
            Method::Patch,
            &format!("/v1/reports/{}", encode(report_id)),
            "PATCH /v1/reports/{id}",
            Some(to_json(patch)),
        )
    }

    /// Every colony, of one app when `app` is given.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails.
    pub fn colonies(&self, app: Option<&str>) -> Result<Vec<Colony>, AdminError> {
        #[derive(Deserialize)]
        struct Colonies {
            colonies: Vec<Colony>,
        }
        let query = query_string(&[("app", app)]);
        let answer: Colonies = self.call_json(
            Method::Get,
            &format!("/v1/colonies{query}"),
            "GET /v1/colonies",
            None,
        )?;
        Ok(answer.colonies)
    }

    /// A new colony for `app_id`.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails.
    pub fn create_colony(&self, app_id: &str, title: &str) -> Result<Colony, AdminError> {
        let body = serde_json::json!({ "app_id": app_id, "title": title });
        self.call_json(
            Method::Post,
            "/v1/colonies",
            "POST /v1/colonies",
            Some(body.to_string().into_bytes()),
        )
    }

    /// Enrols a tester for `app_id`; the answer holds its token, shown only this once.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails.
    pub fn enrol_tester(&self, app_id: &str, name: &str) -> Result<EnrolledTester, AdminError> {
        let body = serde_json::json!({ "app_id": app_id, "name": name });
        self.call_json(
            Method::Post,
            "/v1/testers",
            "POST /v1/testers",
            Some(body.to_string().into_bytes()),
        )
    }

    /// Revokes a tester's token at once.
    ///
    /// # Errors
    /// [`AdminError`] when the call fails.
    pub fn revoke_tester(&self, tester_id: &str) -> Result<Tester, AdminError> {
        self.call_json(
            Method::Delete,
            &format!("/v1/testers/{}", encode(tester_id)),
            "DELETE /v1/testers/{id}",
            None,
        )
    }

    fn call_json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        operation: &str,
        body: Option<Vec<u8>>,
    ) -> Result<T, AdminError> {
        let response = self.call(method, path, body)?;
        serde_json::from_slice(&response.body).map_err(|error| AdminError::UnexpectedAnswer {
            operation: operation.to_owned(),
            reason: error.to_string(),
        })
    }

    fn call(
        &self,
        method: Method,
        path: &str,
        json_body: Option<Vec<u8>>,
    ) -> Result<HttpResponse, AdminError> {
        let url = format!("{}{path}", self.base);
        let request = HttpRequest {
            method,
            url,
            authorization: self.authorization.clone(),
            json_body,
        };
        let response = self
            .http
            .send(&request)
            .map_err(|error| AdminError::Unreachable {
                url: request.url.clone(),
                reason: error.0,
            })?;
        match response.status {
            200..=299 => Ok(response),
            300..=399 => Err(AdminError::Redirected {
                location: response
                    .location
                    .unwrap_or_else(|| "another address".to_owned()),
            }),
            status => {
                let (code, message, field) = error_fields(status, &response.body);
                Err(if matches!(status, 401 | 403) {
                    AdminError::Unauthorized {
                        status,
                        code,
                        message,
                    }
                } else {
                    AdminError::Refused {
                        status,
                        code,
                        message,
                        field,
                    }
                })
            }
        }
    }
}

/// The `{ "error": { "code", "message", "field" } }` of an error answer, or a code made from
/// the status and the start of the body when the server sent something else.
fn error_fields(status: u16, body: &[u8]) -> (String, String, Option<String>) {
    let parsed: Option<Value> = serde_json::from_slice(body).ok();
    let error = parsed.as_ref().and_then(|value| value.get("error"));
    let text = |name: &str| {
        error
            .and_then(|error| error.get(name))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    if let (Some(code), Some(message)) = (text("code"), text("message")) {
        (code, message, text("field"))
    } else {
        let start: String = String::from_utf8_lossy(body).chars().take(200).collect();
        (format!("http_{status}"), start.trim().to_owned(), None)
    }
}

fn to_json(patch: &ReportPatch) -> Vec<u8> {
    // A struct of optional strings always serializes.
    serde_json::to_vec(patch).unwrap_or_default()
}

/// `?a=1&b=2` for the parameters that are set, or nothing.
fn query_string(parameters: &[(&str, Option<&str>)]) -> String {
    let pairs: Vec<String> = parameters
        .iter()
        .filter_map(|(name, value)| value.map(|value| format!("{name}={}", encode(value))))
        .collect();
    if pairs.is_empty() {
        String::new()
    } else {
        format!("?{}", pairs.join("&"))
    }
}

/// Percent-encodes everything but RFC 3986's unreserved characters, so an id or a filter can
/// never add a path segment or a query parameter.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;

    /// Plays back scripted answers and records the requests.
    #[derive(Default)]
    struct Scripted {
        answers: RefCell<VecDeque<Result<HttpResponse, TransportError>>>,
        seen: RefCell<Vec<HttpRequest>>,
    }

    impl Scripted {
        fn answering(answers: Vec<Result<HttpResponse, TransportError>>) -> Self {
            Self {
                answers: RefCell::new(answers.into()),
                seen: RefCell::default(),
            }
        }
    }

    impl HttpClient for &Scripted {
        fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
            self.seen.borrow_mut().push(request.clone());
            self.answers.borrow_mut().pop_front().unwrap()
        }
    }

    // The script holds results, so a scripted success is an `Ok` too.
    #[allow(clippy::unnecessary_wraps)]
    fn answer(status: u16, body: &str) -> Result<HttpResponse, TransportError> {
        Ok(HttpResponse {
            status,
            content_type: Some("application/json".to_owned()),
            location: None,
            body: body.as_bytes().to_vec(),
        })
    }

    fn client(script: &Scripted) -> AdminClient<&Scripted> {
        AdminClient::new(script, "https://wrasse.example.com/", "admin-secret")
    }

    #[test]
    fn should_encode_filters_and_cursor_into_the_query() {
        let script = Scripted::answering(vec![answer(200, r#"{"reports":[],"next_cursor":null}"#)]);
        let filter = ReportFilter {
            status: Some("new".to_owned()),
            app: Some("away team".to_owned()),
            since: Some("2026-12-09T10:00:00+01:00".to_owned()),
            limit: Some(100),
            ..ReportFilter::default()
        };
        let page = client(&script)
            .list_reports(&filter, Some("a~b&c"))
            .unwrap();
        assert_eq!(page.reports.len(), 0);
        let seen = script.seen.borrow();
        assert_eq!(seen[0].method, Method::Get);
        assert_eq!(
            seen[0].url,
            "https://wrasse.example.com/v1/reports?status=new&app=away%20team&since=2026-12-09T10%3A00%3A00%2B01%3A00&limit=100&cursor=a~b%26c"
        );
        assert_eq!(seen[0].authorization, "Bearer admin-secret");
        assert_eq!(seen[0].json_body, None);
    }

    #[test]
    fn should_follow_cursors_until_the_last_page() {
        let script = Scripted::answering(vec![
            answer(200, r#"{"reports":[],"next_cursor":"c1"}"#),
            answer(200, r#"{"reports":[],"next_cursor":null}"#),
        ]);
        client(&script)
            .all_reports(&ReportFilter::default())
            .unwrap();
        let seen = script.seen.borrow();
        assert_eq!(seen.len(), 2);
        assert_eq!(
            seen[1].url,
            "https://wrasse.example.com/v1/reports?cursor=c1"
        );
    }

    #[test]
    fn should_stop_after_the_page_limit() {
        let pages = (0..MAX_PAGES)
            .map(|_| answer(200, r#"{"reports":[],"next_cursor":"again"}"#))
            .collect();
        let script = Scripted::answering(pages);
        let error = client(&script)
            .all_reports(&ReportFilter::default())
            .unwrap_err();
        assert_eq!(error, AdminError::TooManyPages { pages: MAX_PAGES });
        assert!(error.to_string().contains("--app"));
    }

    #[test]
    fn should_encode_ids_so_they_stay_one_path_segment() {
        let script = Scripted::answering(vec![answer(404, "")]);
        let _ = client(&script).report("../testers/x?y");
        assert_eq!(
            script.seen.borrow()[0].url,
            "https://wrasse.example.com/v1/reports/..%2Ftesters%2Fx%3Fy"
        );
    }

    #[test]
    fn should_send_only_the_patch_fields_that_are_set() {
        let script = Scripted::answering(vec![answer(200, "{}")]);
        let patch = ReportPatch {
            status: Some("triaged".to_owned()),
            colony_id: Some("col_1".to_owned()),
            ..ReportPatch::default()
        };
        let error = client(&script).patch_report("r1", &patch).unwrap_err();
        let seen = script.seen.borrow();
        assert_eq!(seen[0].method, Method::Patch);
        assert_eq!(
            seen[0].json_body.as_deref(),
            Some(br#"{"status":"triaged","colony_id":"col_1"}"#.as_slice())
        );
        assert!(matches!(
            error,
            AdminError::UnexpectedAnswer { ref operation, .. } if operation == "PATCH /v1/reports/{id}"
        ));
        assert!(error.to_string().contains("matching version"));
    }

    #[test]
    fn should_keep_the_servers_code_message_and_field() {
        let script = Scripted::answering(vec![answer(
            422,
            r#"{"error":{"code":"invalid_field","message":"title is blank","field":"title"}}"#,
        )]);
        let error = client(&script).create_colony("awayteam", " ").unwrap_err();
        assert_eq!(
            error,
            AdminError::Refused {
                status: 422,
                code: "invalid_field".to_owned(),
                message: "title is blank".to_owned(),
                field: Some("title".to_owned()),
            }
        );
        assert_eq!(
            error.to_string(),
            "the server answered 422 invalid_field: title is blank"
        );
    }

    #[test]
    fn should_describe_an_error_answer_that_is_not_json() {
        let script = Scripted::answering(vec![answer(502, "<html>Bad gateway</html>")]);
        let error = client(&script).colonies(None).unwrap_err();
        assert_eq!(
            error,
            AdminError::Refused {
                status: 502,
                code: "http_502".to_owned(),
                message: "<html>Bad gateway</html>".to_owned(),
                field: None,
            }
        );
    }

    #[test]
    fn should_tell_the_operator_to_check_the_token_on_401_and_403() {
        for status in [401, 403] {
            let script = Scripted::answering(vec![answer(
                status,
                r#"{"error":{"code":"unauthorized","message":"no admin credential"}}"#,
            )]);
            let error = client(&script).colonies(Some("awayteam")).unwrap_err();
            assert!(matches!(error, AdminError::Unauthorized { .. }), "{status}");
            assert!(error.to_string().contains("admin.token_env"), "{status}");
        }
    }

    #[test]
    fn should_refuse_to_follow_a_redirect() {
        let script = Scripted::answering(vec![Ok(HttpResponse {
            status: 301,
            content_type: None,
            location: Some("https://elsewhere.example.com/".to_owned()),
            body: Vec::new(),
        })]);
        let error = client(&script).revoke_tester("tst_1").unwrap_err();
        assert_eq!(
            error.to_string(),
            "the server redirected to https://elsewhere.example.com/; set admin.endpoint to the server's final URL"
        );
        let script = Scripted::answering(vec![answer(302, "")]);
        let error = client(&script).revoke_tester("tst_1").unwrap_err();
        assert!(error.to_string().contains("another address"));
    }

    #[test]
    fn should_name_the_url_when_the_server_cannot_be_reached() {
        let script =
            Scripted::answering(vec![Err(TransportError("connection refused".to_owned()))]);
        let error = client(&script).enrol_tester("awayteam", "Sam").unwrap_err();
        assert_eq!(
            error.to_string(),
            "could not reach https://wrasse.example.com/v1/testers: connection refused; check admin.endpoint and that the server is running"
        );
    }

    #[test]
    fn should_return_attachment_bytes_with_their_mime() {
        let script = Scripted::answering(vec![
            Ok(HttpResponse {
                status: 200,
                content_type: Some("image/png".to_owned()),
                location: None,
                body: vec![1, 2, 3],
            }),
            Ok(HttpResponse {
                status: 200,
                content_type: None,
                location: None,
                body: vec![4],
            }),
        ]);
        let admin = client(&script);
        let attachment = admin.attachment("r1", "a1").unwrap();
        assert_eq!(attachment.mime, "image/png");
        assert_eq!(attachment.bytes, vec![1, 2, 3]);
        assert_eq!(
            admin.attachment("r1", "a2").unwrap().mime,
            "application/octet-stream"
        );
        assert_eq!(
            script.seen.borrow()[0].url,
            "https://wrasse.example.com/v1/reports/r1/attachments/a1"
        );
    }

    #[test]
    fn should_keep_an_enrolled_token_out_of_debug_output() {
        let enrolled = EnrolledTester {
            tester: Tester {
                id: "tst_1".to_owned(),
                app_id: "awayteam".to_owned(),
                name: "Sam".to_owned(),
                created_at: "2026-12-10T10:00:00Z".to_owned(),
                revoked_at: None,
            },
            token: "secret-value".to_owned(),
        };
        let debug = format!("{enrolled:?}");
        assert!(!debug.contains("secret-value"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }

    #[test]
    fn should_name_every_method_on_the_wire() {
        let names: Vec<&str> = [Method::Get, Method::Post, Method::Patch, Method::Delete]
            .into_iter()
            .map(Method::as_str)
            .collect();
        assert_eq!(names, ["GET", "POST", "PATCH", "DELETE"]);
    }
}
