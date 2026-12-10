// SPDX-License-Identifier: MIT OR Apache-2.0
//! The admin client against the real server logic: requests are routed in process to
//! `wrasse-server`'s handlers, the same ones the Worker runs, so a change to the server's JSON
//! that the client cannot read fails here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use wrasse_cli::admin::{
    AdminClient, AdminError, HttpClient, HttpRequest, HttpResponse, Method, ReportFilter,
    ReportPatch, TransportError,
};
use wrasse_server::Server;
use wrasse_server::admin::{
    AdminAuth, ListParams, ReportPatch as ServerPatch, StaticTokenAuth, get_attachment, get_report,
    list_reports, patch_report, report_json,
};
use wrasse_server::config::{AppConfig, ServerConfig};
use wrasse_server::error::ServerError;
use wrasse_server::intake::{create_report, put_attachment};
use wrasse_server::memory::{
    FixedClock, MemoryBlobStore, MemoryMetaStore, SequentialIds, block_on,
};
use wrasse_server::ports::MetaStore;
use wrasse_server::registry::{
    colony_json, create_colony, enrol_tester, list_colonies, revoke_tester, tester_json,
};

const ADMIN_TOKEN: &str = "admin-token-for-tests";
const BASE: &str = "https://wrasse.test";

/// The server's handlers behind an [`HttpClient`], routed as the Worker routes them.
struct InProcessServer {
    meta: MemoryMetaStore,
    blobs: MemoryBlobStore,
    clock: FixedClock,
    config: ServerConfig,
    ids: SequentialIds,
    auth: StaticTokenAuth,
}

impl InProcessServer {
    fn new() -> Self {
        Self {
            meta: MemoryMetaStore::new(),
            blobs: MemoryBlobStore::new(),
            clock: FixedClock::new("2026-12-10T10:00:00Z".parse().unwrap()),
            config: ServerConfig {
                apps: vec![AppConfig::with_default_kinds("awayteam")],
                ..ServerConfig::default()
            },
            ids: SequentialIds::new(),
            auth: StaticTokenAuth::new(ADMIN_TOKEN),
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

    /// Sends the spec's example report as tester `tester_id`, with `id`, and uploads its
    /// attachments so it reaches `new`.
    fn seed_report(&self, tester_id: &str, id: &str) {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../conformance/reports/valid/spec-example.json"
        );
        let mut body: Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        body["id"] = id.into();
        body["reporter"]["tester_id"] = tester_id.into();
        body["attachments"][0]["bytes"] = 3.into();
        body["attachments"][1]["bytes"] = 4.into();
        let tester = block_on(self.meta.tester(tester_id)).unwrap().unwrap();
        let server = self.server();
        block_on(create_report(&server, &tester, body.to_string().as_bytes())).unwrap();
        block_on(put_attachment(&server, &tester, id, "att_1", vec![1, 2, 3])).unwrap();
        block_on(put_attachment(
            &server,
            &tester,
            id,
            "att_2",
            b"logs".to_vec(),
        ))
        .unwrap();
    }

    fn route(&self, request: &HttpRequest) -> Result<(u16, Option<String>, Vec<u8>), ServerError> {
        let header = |name: &str| {
            name.eq_ignore_ascii_case("authorization")
                .then(|| request.authorization.clone())
        };
        block_on(self.auth.authorize(&header))?;
        let path_and_query = request.url.strip_prefix(BASE).unwrap();
        let (path, query) = path_and_query
            .split_once('?')
            .unwrap_or((path_and_query, ""));
        let pairs: Vec<(String, String)> = query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (key, value) = pair.split_once('=').unwrap();
                (decode(key), decode(value))
            })
            .collect();
        let first = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        let segments: Vec<String> = path.split('/').skip(1).map(decode).collect();
        let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
        let body = request.json_body.clone().unwrap_or_default();
        let server = self.server();
        let json = |status: u16, value: Value| Ok((status, None, value.to_string().into_bytes()));
        match (request.method, segments.as_slice()) {
            (Method::Get, ["v1", "reports"]) => {
                let params = ListParams {
                    status: first("status"),
                    app: first("app"),
                    kind: first("kind"),
                    since: first("since"),
                    build: first("build"),
                    cursor: first("cursor"),
                    limit: first("limit"),
                };
                json(200, block_on(list_reports(&server, &params))?.to_body())
            }
            (Method::Get, ["v1", "reports", id]) => {
                json(200, block_on(get_report(&server, id))?.to_body())
            }
            (Method::Patch, ["v1", "reports", id]) => {
                let server_patch = ServerPatch::from_json(&body)?;
                let report = block_on(patch_report(&server, id, server_patch))?;
                json(200, report_json(&report, true))
            }
            (Method::Get, ["v1", "reports", id, "attachments", attachment]) => {
                let blob = block_on(get_attachment(&server, id, attachment))?;
                Ok((200, Some(blob.mime), blob.bytes))
            }
            (Method::Get, ["v1", "colonies"]) => {
                let colonies = block_on(list_colonies(&server, first("app")))?;
                let colonies: Vec<Value> = colonies.iter().map(colony_json).collect();
                json(200, serde_json::json!({ "colonies": colonies }))
            }
            (Method::Post, ["v1", "colonies"]) => {
                let colony = block_on(create_colony(&server, &self.ids, &body))?;
                json(201, colony_json(&colony))
            }
            (Method::Post, ["v1", "testers"]) => json(
                201,
                block_on(enrol_tester(&server, &self.ids, &body))?.to_body(),
            ),
            (Method::Delete, ["v1", "testers", id]) => {
                json(200, tester_json(&block_on(revoke_tester(&server, id))?))
            }
            _ => panic!("no route for {} {path}", request.method.as_str()),
        }
    }
}

impl HttpClient for &InProcessServer {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let (status, content_type, body) = match self.route(request) {
            Ok((status, mime, body)) => (
                status,
                Some(mime.unwrap_or_else(|| "application/json".to_owned())),
                body,
            ),
            Err(error) => (
                error.status(),
                Some("application/json".to_owned()),
                error.to_body().to_string().into_bytes(),
            ),
        };
        Ok(HttpResponse {
            status,
            content_type,
            location: None,
            body,
        })
    }
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap();
            decoded.push(u8::from_str_radix(hex, 16).unwrap());
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap()
}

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
