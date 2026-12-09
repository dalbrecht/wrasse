// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Worker's entry points.

use serde_json::json;
use worker::{Context, Env, Method, Request, Response, Result, event};

/// Every response is JSON, errors included (spec: Server).
fn error_response(status: u16, code: &str, message: &str) -> Result<Response> {
    let body = json!({ "error": { "code": code, "message": message } });
    Ok(Response::from_json(&body)?.with_status(status))
}

#[event(fetch)]
#[cfg_attr(not(feature = "contract"), allow(unused_variables))]
async fn fetch(request: Request, env: Env, _context: Context) -> Result<Response> {
    let path = request.path();
    match (request.method(), path.as_str()) {
        (Method::Get, "/health") => Response::from_json(&json!({ "status": "ok" })),
        #[cfg(feature = "contract")]
        (Method::Post, "/__contract") => contract::run(&env).await,
        _ => error_response(
            404,
            "not_found",
            "No route matches this method and path; check the URL against the API in the README.",
        ),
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
