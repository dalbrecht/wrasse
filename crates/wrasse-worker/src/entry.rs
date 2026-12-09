// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Worker's entry points: the API (spec: Server) and the expiry Cron Trigger.

use futures_util::StreamExt;
use serde_json::{Value, json};
use worker::{
    Context, Env, Headers, Request, Response, Result, ScheduleContext, ScheduledEvent,
    console_error, console_log, event,
};
use wrasse_server::Server;
use wrasse_server::admin::{self, AdminAuth, ReportPatch, StaticTokenAuth, report_json};
use wrasse_server::auth::authenticate_tester;
use wrasse_server::config::ServerConfig;
use wrasse_server::error::ServerError;
use wrasse_server::registry::{self, colony_json, tester_json};
use wrasse_server::sql::SqlMetaStore;
use wrasse_server::{expiry, intake};

use crate::body::LimitedBody;
use crate::config::server_config;
use crate::d1::D1Sql;
use crate::host::{CryptoIds, WorkerClock};
use crate::query::{first, list_params};
use crate::r2::R2Blobs;
use crate::route::{Caller, Route, route};

/// Reports, tombstones and stuck uploads one Cron run deletes per kind, per batch.
const EXPIRY_BATCH: usize = 100;
/// Batches per Cron run, which keeps a run inside the Worker's time limit; the next run
/// carries on.
const EXPIRY_ROUNDS: usize = 10;

/// What every request needs from the environment.
struct Bindings {
    meta: SqlMetaStore<D1Sql>,
    blobs: R2Blobs,
    config: ServerConfig,
}

/// A binding or the configuration is missing or wrong: the deployment is broken, so the
/// response says what to fix and the log carries the detail.
fn misconfigured(detail: &str) -> String {
    format!("the Worker is misconfigured: {detail}; check wrangler.toml and the Worker's secrets")
}

fn bindings(env: &Env) -> std::result::Result<Bindings, String> {
    let meta = env
        .d1("DB")
        .map_err(|error| misconfigured(&format!("D1 binding DB: {error}")))?;
    let blobs = env
        .bucket("BLOBS")
        .map_err(|error| misconfigured(&format!("R2 binding BLOBS: {error}")))?;
    let raw: Value = env
        .object_var("WRASSE_CONFIG")
        .map_err(|error| misconfigured(&format!("variable WRASSE_CONFIG: {error}")))?;
    let config = server_config(raw).map_err(|error| misconfigured(&error.to_string()))?;
    Ok(Bindings {
        meta: SqlMetaStore::new(D1Sql(meta)),
        blobs: R2Blobs(blobs),
        config,
    })
}

fn json_response(status: u16, body: &Value) -> Result<Response> {
    Ok(Response::from_json(body)?.with_status(status))
}

/// One structured log line per failed request: the request id (Cloudflare's ray id), the
/// operation and what may be logged of the error. For a [`ServerError`] that is
/// [`ServerError::to_log`], which leaves out client input; the runtime's own failures are logged
/// in full.
fn log_failure(request_id: &str, operation: &str, status: u16, error: &Value) {
    let line = json!({
        "request_id": request_id,
        "operation": operation,
        "status": status,
        "error": error,
    });
    if status >= 500 {
        console_error!("{line}");
    } else {
        console_log!("{line}");
    }
}

fn error_response(request_id: &str, operation: &str, error: &ServerError) -> Result<Response> {
    let status = error.status();
    log_failure(request_id, operation, status, &error.to_log());
    let response = json_response(status, &error.to_body())?;
    match error.retry_after_secs() {
        Some(seconds) => {
            let headers = Headers::new();
            headers.set("Retry-After", &seconds.to_string())?;
            headers.set("Content-Type", "application/json")?;
            Ok(response.with_headers(headers))
        }
        None => Ok(response),
    }
}

fn internal_error(request_id: &str, operation: &str, detail: &str) -> Result<Response> {
    log_failure(request_id, operation, 500, &json!(detail));
    let body = json!({ "error": { "code": "misconfigured", "message": detail } });
    json_response(500, &body)
}

#[event(fetch)]
async fn fetch(mut request: Request, env: Env, _context: Context) -> Result<Response> {
    let request_id = request
        .headers()
        .get("cf-ray")?
        .unwrap_or_else(|| "local".to_owned());
    let method = request.method().to_string();
    let path = request.path();
    #[cfg(feature = "contract")]
    if method == "POST" && path == "/__contract" {
        return contract::run(&env).await;
    }
    let route = match route(&method, &path) {
        Ok(route) => route,
        Err(miss) => {
            let response = json_response(miss.status(), &miss.to_body())?;
            if let crate::route::Miss::MethodNotAllowed { allow } = miss {
                let headers = Headers::new();
                headers.set("Allow", allow)?;
                headers.set("Content-Type", "application/json")?;
                return Ok(response.with_headers(headers));
            }
            return Ok(response);
        }
    };
    let operation = format!("{method} {path}");
    if route == Route::Health {
        return json_response(200, &json!({ "status": "ok" }));
    }
    let bindings = match bindings(&env) {
        Ok(bindings) => bindings,
        Err(detail) => return internal_error(&request_id, &operation, &detail),
    };
    if route.caller() == Caller::Admin {
        let token = match env.secret("WRASSE_ADMIN_TOKEN") {
            Ok(token) => token.to_string(),
            Err(error) => {
                let detail = misconfigured(&format!("secret WRASSE_ADMIN_TOKEN: {error}"));
                return internal_error(&request_id, &operation, &detail);
            }
        };
        let headers = request.headers().clone();
        let header = |name: &str| headers.get(name).ok().flatten();
        if let Err(error) = StaticTokenAuth::new(&token).authorize(&header).await {
            return error_response(&request_id, &operation, &error);
        }
    }
    match serve(route, &mut request, &bindings).await {
        Ok(response) => Ok(response),
        Err(Failure::Server(error)) => error_response(&request_id, &operation, &error),
        Err(Failure::Runtime(error)) => {
            log_failure(&request_id, &operation, 500, &json!(error.to_string()));
            let body = json!({ "error": { "code": "internal", "message":
                format!("the Worker failed to handle the request; retry, and quote request id {request_id} if it persists") } });
            json_response(500, &body)
        }
    }
}

/// Why a request failed: an answer the spec defines, or the runtime itself.
enum Failure {
    Server(ServerError),
    Runtime(worker::Error),
}

impl From<ServerError> for Failure {
    fn from(error: ServerError) -> Self {
        Self::Server(error)
    }
}

impl From<worker::Error> for Failure {
    fn from(error: worker::Error) -> Self {
        Self::Runtime(error)
    }
}

async fn serve(
    route: Route<'_>,
    request: &mut Request,
    bindings: &Bindings,
) -> std::result::Result<Response, Failure> {
    let server = Server {
        meta: &bindings.meta,
        blobs: &bindings.blobs,
        clock: &WorkerClock,
        config: &bindings.config,
    };
    let response = match route {
        Route::Health => json_response(200, &json!({ "status": "ok" }))?,
        Route::CreateReport | Route::PutAttachment { .. } => {
            let authorization = request.headers().get("authorization")?;
            let tester = authenticate_tester(server.meta, authorization.as_deref()).await?;
            if let Route::PutAttachment {
                report_id,
                attachment_id,
            } = route
            {
                let bytes = read_limited(
                    request,
                    server.config.limits.max_attachment_bytes,
                    "attachment",
                )
                .await?;
                let stored =
                    intake::put_attachment(&server, &tester, report_id, attachment_id, bytes)
                        .await?;
                json_response(200, &stored.to_body())?
            } else {
                let body = read_limited(request, json_body_limit(server.config), "report").await?;
                let created = intake::create_report(&server, &tester, &body).await?;
                json_response(created.http_status(), &created.to_body())?
            }
        }
        Route::ListReports => {
            let pairs: Vec<(String, String)> = request
                .url()?
                .query_pairs()
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            let page = admin::list_reports(&server, &list_params(&pairs)).await?;
            json_response(200, &page.to_body())?
        }
        Route::GetReport { report_id } => {
            let detail = admin::get_report(&server, report_id).await?;
            json_response(200, &detail.to_body())?
        }
        Route::PatchReport { report_id } => {
            let patch = ReportPatch::from_json(&read_json_body(request, server.config).await?)?;
            let report = admin::patch_report(&server, report_id, patch).await?;
            json_response(200, &report_json(&report, true))?
        }
        Route::GetAttachment {
            report_id,
            attachment_id,
        } => {
            let blob = admin::get_attachment(&server, report_id, attachment_id).await?;
            let headers = Headers::new();
            headers.set("Content-Type", &blob.mime)?;
            // Files are tester content: never let a browser render them as a page.
            headers.set("Content-Disposition", "attachment")?;
            headers.set("X-Content-Type-Options", "nosniff")?;
            Response::from_bytes(blob.bytes)?.with_headers(headers)
        }
        Route::ListColonies => {
            let url = request.url()?;
            let pairs: Vec<(String, String)> = url
                .query_pairs()
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            let colonies = registry::list_colonies(&server, first(&pairs, "app")).await?;
            let colonies: Vec<Value> = colonies.iter().map(colony_json).collect();
            json_response(200, &json!({ "colonies": colonies }))?
        }
        Route::CreateColony => {
            let ids = CryptoIds::new().map_err(worker::Error::from)?;
            let colony = registry::create_colony(
                &server,
                &ids,
                &read_json_body(request, server.config).await?,
            )
            .await?;
            json_response(201, &colony_json(&colony))?
        }
        Route::EnrolTester => {
            let ids = CryptoIds::new().map_err(worker::Error::from)?;
            let enrolled = registry::enrol_tester(
                &server,
                &ids,
                &read_json_body(request, server.config).await?,
            )
            .await?;
            json_response(201, &enrolled.to_body())?
        }
        Route::RevokeTester { tester_id } => {
            let tester = registry::revoke_tester(&server, tester_id).await?;
            json_response(200, &tester_json(&tester))?
        }
    };
    Ok(response)
}

/// The largest JSON body the Worker reads: the report limit, the largest one the spec names.
/// Admin bodies (a patch, a colony, a tester) are far smaller, so they share it.
fn json_body_limit(config: &ServerConfig) -> u64 {
    u64::try_from(config.limits.max_report_body_bytes).unwrap_or(u64::MAX)
}

/// Reads an admin JSON body under [`json_body_limit`].
async fn read_json_body(
    request: &mut Request,
    config: &ServerConfig,
) -> std::result::Result<Vec<u8>, Failure> {
    read_limited(request, json_body_limit(config), "request body").await
}

/// Reads the body chunk by chunk and stops as soon as it passes `limit`, so a body sent without
/// a `Content-Length` (chunked) can't make the Worker buffer more than the limit. A declared
/// length over the limit is refused before anything is read.
async fn read_limited(
    request: &mut Request,
    limit: u64,
    what: &'static str,
) -> std::result::Result<Vec<u8>, Failure> {
    let mut body = LimitedBody::new(what, limit);
    body.check_declared(request.headers().get("content-length")?.as_deref())?;
    if request.inner().body().is_none() {
        return Ok(Vec::new());
    }
    let mut chunks = request.stream()?;
    while let Some(chunk) = chunks.next().await {
        body.push(&chunk?)?;
    }
    Ok(body.into_bytes())
}

/// The Cron Trigger: deletes expired reports, tombstones and stuck uploads in batches.
#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, _context: ScheduleContext) {
    let bindings = match bindings(&env) {
        Ok(bindings) => bindings,
        Err(detail) => {
            log_failure("cron", "expire", 500, &json!(detail));
            return;
        }
    };
    let server = Server {
        meta: &bindings.meta,
        blobs: &bindings.blobs,
        clock: &WorkerClock,
        config: &bindings.config,
    };
    for round in 1..=EXPIRY_ROUNDS {
        match expiry::expire(&server, EXPIRY_BATCH).await {
            Ok(outcome) => {
                console_log!(
                    "{}",
                    json!({ "request_id": "cron", "operation": "expire", "round": round, "deleted": outcome.to_body() })
                );
                if !outcome.has_more(EXPIRY_BATCH) {
                    return;
                }
            }
            Err(error) => {
                log_failure("cron", "expire", error.status(), &error.to_log());
                return;
            }
        }
    }
}

/// `POST /__contract`: the store contract against the bound D1 and R2, which must be empty
/// (Task 3.4). Built only with the `contract` feature, for the test harness.
#[cfg(feature = "contract")]
mod contract {
    use serde_json::json;
    use worker::{Env, Response, Result};
    use wrasse_server::contract::{check_blob_store, check_meta_store};
    use wrasse_server::sql::SqlMetaStore;

    use crate::d1::D1Sql;
    use crate::r2::R2Blobs;

    pub async fn run(env: &Env) -> Result<Response> {
        let meta = SqlMetaStore::new(D1Sql(env.d1("DB")?));
        let blobs = R2Blobs(env.bucket("BLOBS")?);
        let outcome = match check_meta_store(&meta).await {
            Ok(()) => check_blob_store(&blobs).await,
            failed => failed,
        };
        match outcome {
            Ok(()) => Response::from_json(&json!({ "passed": true })),
            Err(failure) => {
                let body =
                    json!({ "passed": false, "check": failure.check, "detail": failure.detail });
                Ok(Response::from_json(&body)?.with_status(500))
            }
        }
    }
}
