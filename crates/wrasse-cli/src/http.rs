// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`HttpClient`] over `ureq` with rustls and `ring`, the same TLS stack as
//! `wrasse-runtime`. Redirects are never followed, so the admin token goes only to the
//! configured endpoint.

use std::sync::Arc;
use std::time::Duration;

use ureq::Agent;
use ureq::http::Response;
use ureq::tls::{TlsConfig, TlsProvider};

use crate::admin::{HttpClient, HttpRequest, HttpResponse, Method, TransportError};

/// How long to wait for a connection.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one request may take in all, sized for a 20 MB attachment on a slow link.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// Most bytes of one answer read: the server's 20 MB attachment cap with room to spare.
pub const MAX_ANSWER_BYTES: u64 = 32 * 1024 * 1024;

/// The admin API over HTTPS.
#[derive(Debug)]
pub struct UreqClient {
    agent: Agent,
}

impl Default for UreqClient {
    fn default() -> Self {
        Self::with_timeouts(CONNECT_TIMEOUT, REQUEST_TIMEOUT)
    }
}

impl UreqClient {
    /// A client with explicit timeouts, for tests and slow links.
    #[must_use]
    pub fn with_timeouts(connect: Duration, request: Duration) -> Self {
        // TODO(#16): ring has no post-quantum key exchange, which is why rustls deprecates it;
        // it is kept to match wrasse-runtime's TLS stack on every lane.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(provider))
            .build();
        let agent = Agent::config_builder()
            .tls_config(tls)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(connect))
            .timeout_global(Some(request))
            .user_agent(concat!("wrasse-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent();
        Self { agent }
    }
}

impl HttpClient for UreqClient {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let authorization = request.authorization.as_str();
        let result = match (request.method, &request.json_body) {
            (Method::Get, _) => self
                .agent
                .get(&request.url)
                .header("Authorization", authorization)
                .call(),
            (Method::Delete, _) => self
                .agent
                .delete(&request.url)
                .header("Authorization", authorization)
                .call(),
            (Method::Post, body) => self
                .agent
                .post(&request.url)
                .header("Authorization", authorization)
                .header("Content-Type", "application/json")
                .send(body.as_deref().unwrap_or_default()),
            (Method::Patch, body) => self
                .agent
                .patch(&request.url)
                .header("Authorization", authorization)
                .header("Content-Type", "application/json")
                .send(body.as_deref().unwrap_or_default()),
        };
        let response = result.map_err(|error| TransportError(error.to_string()))?;
        read(response)
    }
}

fn read(mut response: Response<ureq::Body>) -> Result<HttpResponse, TransportError> {
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let status = response.status().as_u16();
    let content_type = header("Content-Type");
    let location = header("Location");
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER_BYTES)
        .read_to_vec()
        .map_err(|error| TransportError(format!("could not read the answer: {error}")))?;
    Ok(HttpResponse {
        status,
        content_type,
        location,
        body,
    })
}
