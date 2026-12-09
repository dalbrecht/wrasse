// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ingest API over HTTPS: a blocking [`Transport`] on `ureq` with rustls and `ring`.
//!
//! Status codes map to the core's [`TransportError`] so the queue policy can decide what to
//! retry: `401`/`403` are an unusable tester token, `429` is a cooldown, `408`, `5xx`, a
//! redirect, a timeout or no answer at all are an unavailable server, and any other `4xx` is a
//! report the server will never accept. Redirects are never followed: the device sends its
//! tester token only to the configured endpoint.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use ureq::http::Response;
use ureq::tls::{TlsConfig, TlsProvider};
use wrasse_core::config::WrasseConfig;
use wrasse_core::queue::{AttachmentOutcome, Transport, TransportError};
use wrasse_core::report::AttachmentRef;

/// How long to wait for a connection before calling the server unavailable.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one request may take in all, sized for a 20 MB attachment on a slow link.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// Most bytes of an error body read, enough for `{ "error": { "code", "message" } }`.
const ERROR_BODY_BYTES: u64 = 16 * 1024;
/// Longest server message kept in a [`TransportError`].
const MESSAGE_CHARS: usize = 200;

/// A [`Transport`] that talks to a Wrasse server.
#[derive(Debug)]
pub struct HttpTransport {
    agent: Agent,
    base: String,
    authorization: Option<String>,
}

impl HttpTransport {
    /// A transport for the config's endpoint and tester token, with the default timeouts.
    ///
    /// The endpoint is not checked again here: `WrasseConfig::activate` has already required
    /// `https`, or `http` on a loopback host.
    ///
    /// # Examples
    /// ```
    /// use wrasse_runtime::HttpTransport;
    ///
    /// let transport = HttpTransport::new("https://wrasse.example.com/", Some("tok_0123456789abcdef"));
    /// assert_eq!(transport.base(), "https://wrasse.example.com");
    /// ```
    #[must_use]
    pub fn new(endpoint: &str, tester_token: Option<&str>) -> Self {
        Self::with_timeouts(endpoint, tester_token, CONNECT_TIMEOUT, REQUEST_TIMEOUT)
    }

    /// A transport for a checked config.
    #[must_use]
    pub fn from_config(config: &WrasseConfig) -> Self {
        Self::new(&config.endpoint, config.tester_token.as_deref())
    }

    /// A transport with explicit timeouts, for slow networks and for tests.
    #[must_use]
    pub fn with_timeouts(
        endpoint: &str,
        tester_token: Option<&str>,
        connect: Duration,
        request: Duration,
    ) -> Self {
        // TODO(#16): ring has no post-quantum key exchange, which is why rustls deprecates it;
        // it is kept so the mobile and Windows lanes avoid the aws-lc-sys build.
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
            // Proxy settings from the environment do not apply to an embedded SDK.
            .proxy(None)
            .timeout_connect(Some(connect))
            .timeout_global(Some(request))
            .user_agent(concat!("wrasse/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent();
        Self {
            agent,
            base: endpoint.trim_end_matches('/').to_owned(),
            authorization: tester_token.map(|token| format!("Bearer {token}")),
        }
    }

    /// The endpoint every request goes to, without a trailing slash.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }
}

impl Transport for HttpTransport {
    fn create_report(&mut self, report_json: &str) -> Result<(), TransportError> {
        let mut request = self
            .agent
            .post(format!("{}/v1/reports", self.base))
            .header("Content-Type", "application/json");
        if let Some(authorization) = &self.authorization {
            request = request.header("Authorization", authorization);
        }
        let response = request
            .send(report_json)
            .map_err(|error| unavailable(&error))?;
        match response.status().as_u16() {
            200 | 201 => Ok(()),
            _ => Err(classify(response)),
        }
    }

    fn upload_attachment(
        &mut self,
        report_id: &str,
        attachment: &AttachmentRef,
        bytes: &[u8],
    ) -> Result<AttachmentOutcome, TransportError> {
        let mut request = self
            .agent
            .put(format!(
                "{}/v1/reports/{report_id}/attachments/{}",
                self.base, attachment.id
            ))
            .header("Content-Type", &attachment.mime);
        if let Some(authorization) = &self.authorization {
            request = request.header("Authorization", authorization);
        }
        let response = request.send(bytes).map_err(|error| unavailable(&error))?;
        match response.status().as_u16() {
            200 | 201 | 204 => Ok(AttachmentOutcome::Stored),
            // The report is already complete or reduced on the server: nothing more to send.
            410 => Ok(AttachmentOutcome::ReportComplete),
            _ => Err(classify(response)),
        }
    }
}

fn unavailable(error: &ureq::Error) -> TransportError {
    TransportError::Unavailable {
        message: error.to_string(),
    }
}

fn classify(mut response: Response<ureq::Body>) -> TransportError {
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get("Retry-After")
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.trim().parse::<i64>().ok())
        .filter(|seconds| *seconds >= 0);
    let location = response
        .headers()
        .get("Location")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = response
        .body_mut()
        .with_config()
        .limit(ERROR_BODY_BYTES)
        .read_to_string()
        .unwrap_or_default();
    let (code, message) = error_fields(status, &body);
    match status {
        401 | 403 => TransportError::Unauthorized { message },
        429 => TransportError::RateLimited {
            retry_after_seconds: retry_after,
        },
        300..=399 => TransportError::Unavailable {
            message: format!(
                "the server redirected to {}; redirects are not followed, so set endpoint to the server's final URL",
                location.as_deref().unwrap_or("another address")
            ),
        },
        408 | 500..=599 => TransportError::Unavailable {
            message: format!("{status} {code}: {message}"),
        },
        _ => TransportError::Rejected {
            status,
            code,
            message,
        },
    }
}

/// The `{ "error": { "code", "message" } }` fields of an error body, or a code made from the
/// status and the start of the body when the server sent something else.
fn error_fields(status: u16, body: &str) -> (String, String) {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let error = parsed.as_ref().and_then(|value| value.get("error"));
    let field = |name: &str| {
        error
            .and_then(|error| error.get(name))
            .and_then(Value::as_str)
            .map(shorten)
    };
    let code = field("code").unwrap_or_else(|| format!("http_{status}"));
    let message = field("message").unwrap_or_else(|| {
        let text = shorten(body.trim());
        if text.is_empty() {
            format!("the server answered {status} with no explanation")
        } else {
            text
        }
    });
    (code, message)
}

fn shorten(text: &str) -> String {
    text.chars().take(MESSAGE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_read_the_error_envelope() {
        let body = r#"{"error":{"code":"too_large","message":"note is over 4000 characters"}}"#;
        assert_eq!(
            error_fields(413, body),
            (
                "too_large".to_owned(),
                "note is over 4000 characters".to_owned()
            )
        );
    }

    #[test]
    fn should_fall_back_to_the_status_and_body_text() {
        assert_eq!(
            error_fields(400, " bad request "),
            ("http_400".to_owned(), "bad request".to_owned())
        );
        assert_eq!(
            error_fields(404, ""),
            (
                "http_404".to_owned(),
                "the server answered 404 with no explanation".to_owned()
            )
        );
        assert_eq!(error_fields(400, &"x".repeat(500)).1.len(), MESSAGE_CHARS);
    }

    #[test]
    fn should_drop_the_trailing_slash_and_keep_a_path_prefix() {
        let transport = HttpTransport::new("https://wrasse.example.com:8443/team-a/", None);
        assert_eq!(transport.base(), "https://wrasse.example.com:8443/team-a");
        assert!(transport.authorization.is_none());
    }
}
