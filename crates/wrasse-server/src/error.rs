// SPDX-License-Identifier: MIT OR Apache-2.0
//! The server's typed errors and their HTTP form: a status code and the spec's body
//! `{ "error": { "code", "message" } }`, plus `field` when one field is at fault.

use serde_json::{Value, json};
use thiserror::Error;
use wrasse_core::report::ReportError;

use crate::ports::StoreError;
use crate::status::ReportStatus;

/// Why a request failed. Every message says what happened and what to do next.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ServerError {
    /// No credential, or one the server does not accept.
    #[error("the request has no valid {credential}; send it as a bearer token")]
    Unauthorized {
        /// `tester token` or `admin credential`.
        credential: &'static str,
    },
    /// The named thing does not exist.
    #[error("no {what} has id {id:?}; check the id")]
    NotFound {
        /// `report`, `attachment`, `colony` or `tester`.
        what: &'static str,
        /// The id asked for.
        id: String,
    },
    /// The report body breaks the schema (wrasse-core's validation).
    #[error("{0}")]
    InvalidReport(ReportError),
    /// A request field other than the report body is wrong.
    #[error("{field} {reason}; fix {field}")]
    InvalidField {
        /// Dotted path of the field.
        field: String,
        /// What is wrong with it.
        reason: String,
    },
    /// The body is over its size limit.
    #[error("the {what} is {actual} bytes, over the limit of {limit}; send a smaller {what}")]
    PayloadTooLarge {
        /// `report body` or `attachment`.
        what: &'static str,
        /// Its size.
        actual: u64,
        /// The limit.
        limit: u64,
    },
    /// The tester sent too many reports in the last hour.
    #[error("this tester sent too many reports in the last hour; retry after {retry_after_secs} s")]
    RateLimited {
        /// Seconds until the oldest report in the window leaves it.
        retry_after_secs: u64,
    },
    /// The report no longer takes uploads: it is complete or already reduced.
    #[error("report {id:?} is {status} and takes no more uploads; drop it from the device queue")]
    Gone {
        /// The report.
        id: String,
        /// Its status.
        status: ReportStatus,
    },
    /// The report was reduced to a tombstone and can no longer change.
    #[error(
        "report {id:?} is {status} and was pruned to a tombstone; make further changes in its issue"
    )]
    Reduced {
        /// The report.
        id: String,
        /// Its status.
        status: ReportStatus,
    },
    /// Another request changed the report between this request's read and its write.
    #[error("report {id:?} changed while this request was applied; read it again and retry")]
    Conflict {
        /// The report.
        id: String,
    },
    /// The status machine does not allow this move.
    #[error(
        "a report cannot move from {from} to {to}; follow uploading, new, triaged, then filed, noted or dismissed"
    )]
    InvalidTransition {
        /// The report's status.
        from: ReportStatus,
        /// The status asked for.
        to: ReportStatus,
    },
    /// A metadata or blob store failed. The cause is kept for the log, not the client.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl ServerError {
    /// The HTTP status code.
    #[must_use]
    pub fn status(&self) -> u16 {
        match self {
            Self::InvalidReport(_) | Self::InvalidField { .. } => 400,
            Self::Unauthorized { .. } => 401,
            Self::NotFound { .. } => 404,
            Self::InvalidTransition { .. } | Self::Reduced { .. } | Self::Conflict { .. } => 409,
            Self::Gone { .. } => 410,
            Self::PayloadTooLarge { .. } => 413,
            Self::RateLimited { .. } => 429,
            Self::Store(_) => 503,
        }
    }

    /// A stable code for clients and tests.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized { .. } => "unauthorized",
            Self::NotFound { .. } => "not_found",
            Self::InvalidReport(_) => "invalid_report",
            Self::InvalidField { .. } => "invalid_field",
            Self::PayloadTooLarge { .. } => "payload_too_large",
            Self::RateLimited { .. } => "rate_limited",
            Self::Gone { .. } => "gone",
            Self::InvalidTransition { .. } => "invalid_transition",
            Self::Reduced { .. } => "reduced",
            Self::Conflict { .. } => "conflict",
            Self::Store(_) => "store_unavailable",
        }
    }

    /// The field at fault, when there is one.
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        match self {
            Self::InvalidReport(error) => error.field(),
            Self::InvalidField { field, .. } => Some(field),
            _ => None,
        }
    }

    /// Seconds a client should wait before retrying, for the `Retry-After` header.
    #[must_use]
    pub fn retry_after_secs(&self) -> Option<u64> {
        match self {
            Self::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        }
    }

    /// What the host may log about this error. A client error's message can quote the client's
    /// own input (serde names the bad value of an enum field, which may be an email or a token),
    /// and that input hasn't been redacted yet, so only the code and the field name go to the
    /// log. A store failure's cause is the server's own text and is logged in full.
    #[must_use]
    pub fn to_log(&self) -> Value {
        match self {
            Self::Store(error) => json!({ "code": self.code(), "cause": error.to_string() }),
            _ => match self.field() {
                Some(field) => json!({ "code": self.code(), "field": field }),
                None => json!({ "code": self.code() }),
            },
        }
    }

    /// The JSON body sent to the client. A store failure's cause stays out of it (it may name
    /// tables or bindings) and goes to the host's log through [`std::fmt::Display`] instead.
    #[must_use]
    pub fn to_body(&self) -> Value {
        let message = match self {
            Self::Store(_) => {
                "the server could not reach its storage; retry in a minute, and if it persists check the server's logs"
                    .to_owned()
            }
            other => other.to_string(),
        };
        let mut error = json!({ "code": self.code(), "message": message });
        if let (Some(field), Some(object)) = (self.field(), error.as_object_mut()) {
            object.insert("field".to_owned(), Value::String(field.to_owned()));
        }
        json!({ "error": error })
    }
}

impl From<ReportError> for ServerError {
    fn from(error: ReportError) -> Self {
        Self::InvalidReport(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_variant() -> Vec<ServerError> {
        vec![
            ServerError::Unauthorized {
                credential: "tester token",
            },
            ServerError::NotFound {
                what: "report",
                id: "r1".into(),
            },
            ServerError::InvalidReport(ReportError::SeverityWithoutBug {
                kind: "idea".into(),
            }),
            ServerError::InvalidField {
                field: "limit".into(),
                reason: "is 0".into(),
            },
            ServerError::PayloadTooLarge {
                what: "attachment",
                actual: 30,
                limit: 20,
            },
            ServerError::RateLimited {
                retry_after_secs: 90,
            },
            ServerError::Gone {
                id: "r1".into(),
                status: ReportStatus::New,
            },
            ServerError::InvalidTransition {
                from: ReportStatus::Filed,
                to: ReportStatus::New,
            },
            ServerError::Reduced {
                id: "r1".into(),
                status: ReportStatus::Filed,
            },
            ServerError::Conflict { id: "r1".into() },
            ServerError::Store(StoreError::Unavailable {
                store: "meta",
                reason: "D1_ERROR: no such table: reports".into(),
            }),
        ]
    }

    #[test]
    fn should_map_every_error_to_its_status_and_code() {
        let mapped: Vec<_> = every_variant()
            .iter()
            .map(|error| (error.status(), error.code()))
            .collect();
        assert_eq!(
            mapped,
            [
                (401, "unauthorized"),
                (404, "not_found"),
                (400, "invalid_report"),
                (400, "invalid_field"),
                (413, "payload_too_large"),
                (429, "rate_limited"),
                (410, "gone"),
                (409, "invalid_transition"),
                (409, "reduced"),
                (409, "conflict"),
                (503, "store_unavailable"),
            ]
        );
    }

    #[test]
    fn should_give_retry_after_only_when_rate_limited() {
        let waits: Vec<_> = every_variant()
            .iter()
            .filter_map(ServerError::retry_after_secs)
            .collect();
        assert_eq!(waits, [90]);
    }

    #[test]
    fn should_name_the_field_in_the_body_when_one_is_at_fault() {
        let body = ServerError::from(ReportError::SeverityWithoutBug {
            kind: "idea".into(),
        })
        .to_body();
        assert_eq!(body["error"]["code"], "invalid_report");
        assert_eq!(body["error"]["field"], "severity");
        assert!(
            body["error"]["message"]
                .as_str()
                .unwrap()
                .contains("remove severity")
        );
        let body = every_variant()[1].to_body();
        assert!(body["error"].get("field").is_none());
        assert_eq!(every_variant()[3].field(), Some("limit"));
    }

    #[test]
    fn should_keep_a_store_failure_cause_out_of_the_body_but_in_the_log_text() {
        let error = every_variant().pop().unwrap();
        let body = error.to_body().to_string();
        assert!(!body.contains("no such table"), "{body}");
        assert!(body.contains("retry in a minute"));
        assert!(error.to_string().contains("no such table"));
    }

    #[test]
    fn should_log_a_client_error_without_the_client_input_it_quotes() {
        let quoted = ServerError::from(
            wrasse_core::report::FeedbackReport::from_json(r#"{"severity":"ada@example.com"}"#)
                .unwrap_err(),
        );
        assert!(quoted.to_string().contains("ada@example.com"));
        assert!(!quoted.to_log().to_string().contains("ada@example.com"));
        for error in every_variant() {
            let line = error.to_log();
            assert_eq!(line["code"], error.code());
            assert_eq!(line["field"].as_str(), error.field());
            if error.status() < 500 {
                assert!(line.get("cause").is_none(), "{line}");
            } else {
                assert!(line["cause"].as_str().unwrap().contains("no such table"));
            }
        }
    }

    #[test]
    fn should_say_what_to_do_next_in_every_message() {
        for error in every_variant() {
            let message = error.to_body()["error"]["message"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(message.contains(';'), "{message}");
        }
    }
}
