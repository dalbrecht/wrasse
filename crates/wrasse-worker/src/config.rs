// SPDX-License-Identifier: MIT OR Apache-2.0
//! The server's configuration on Workers: the `WRASSE_CONFIG` variable in `wrangler.toml`,
//! an object with the same `limits`, `retention`, `apps` and `redaction` keys as the spec's
//! `wrasse.toml`. Workers has no file system, and wrangler hands a TOML table to the Worker as
//! an object, so the deploy file is the configuration.
//!
//! ```toml
//! [vars.WRASSE_CONFIG.limits]
//! reports_per_hour = 60
//!
//! [[vars.WRASSE_CONFIG.apps]]
//! id = "example"
//! kinds = ["bug", "idea", "ux", "question"]
//! ```

use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;
use wrasse_core::redaction::{RedactionRule, Redactor};
use wrasse_server::config::{AppConfig, Limits, Retention, ServerConfig};

/// The configuration could not be used.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// A key is missing, unknown or of the wrong type.
    #[error("WRASSE_CONFIG is not valid: {0}; fix it in wrangler.toml")]
    Invalid(String),
    /// A redaction rule did not compile.
    #[error("WRASSE_CONFIG has a bad redaction rule: {0}; fix it in wrangler.toml")]
    Redaction(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    limits: RawLimits,
    #[serde(default)]
    retention: RawRetention,
    apps: Vec<RawApp>,
    #[serde(default)]
    redaction: Vec<RedactionRule>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLimits {
    reports_per_hour: Option<u32>,
    max_attachment_mb: Option<u64>,
    // The core enforces the note limit on every report; the key is accepted so one
    // configuration serves both.
    #[allow(dead_code)]
    max_note_chars: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRetention {
    // Pruning on reduce is always on in v1 (ADR 0003); the key is accepted for the same reason.
    #[allow(dead_code)]
    prune_on_reduce: Option<bool>,
    unreduced_days: Option<u32>,
    tombstone_days: Option<u32>,
    uploading_hours: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApp {
    id: String,
    // Shown to admins only; the server keys everything by id.
    #[allow(dead_code)]
    name: Option<String>,
    kinds: Option<Vec<String>>,
}

/// Reads `WRASSE_CONFIG`.
///
/// # Errors
/// [`ConfigError`] when a key is missing, unknown or mistyped, when no app is listed, or when a
/// redaction rule does not compile.
pub fn server_config(value: Value) -> Result<ServerConfig, ConfigError> {
    let raw: RawConfig =
        serde_json::from_value(value).map_err(|error| ConfigError::Invalid(error.to_string()))?;
    if raw.apps.is_empty() {
        return Err(ConfigError::Invalid("apps lists no app".to_owned()));
    }
    let defaults = (Limits::default(), Retention::default());
    let limits = Limits {
        reports_per_hour: raw
            .limits
            .reports_per_hour
            .unwrap_or(defaults.0.reports_per_hour),
        max_attachment_bytes: raw
            .limits
            .max_attachment_mb
            .map_or(defaults.0.max_attachment_bytes, |mb| {
                mb.saturating_mul(1024 * 1024)
            }),
        ..defaults.0
    };
    let retention = Retention {
        unreduced_days: raw
            .retention
            .unreduced_days
            .unwrap_or(defaults.1.unreduced_days),
        tombstone_days: raw
            .retention
            .tombstone_days
            .unwrap_or(defaults.1.tombstone_days),
        uploading_hours: raw
            .retention
            .uploading_hours
            .unwrap_or(defaults.1.uploading_hours),
    };
    let apps = raw
        .apps
        .into_iter()
        .map(|app| match app.kinds {
            Some(kinds) => AppConfig { id: app.id, kinds },
            None => AppConfig::with_default_kinds(&app.id),
        })
        .collect();
    let redactor =
        Redactor::new(&raw.redaction).map_err(|error| ConfigError::Redaction(error.to_string()))?;
    Ok(ServerConfig {
        limits,
        retention,
        apps,
        redactor,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn should_read_the_spec_shape_with_defaults_for_what_is_left_out() {
        let config = server_config(json!({
            "limits": { "reports_per_hour": 10, "max_attachment_mb": 5, "max_note_chars": 4000 },
            "retention": { "prune_on_reduce": true, "tombstone_days": 7 },
            "apps": [
                { "id": "example", "name": "Example" },
                { "id": "other", "kinds": ["bug"] }
            ],
            "redaction": [{ "name": "pin", "pattern": "PIN-\\d+", "replace": "[pin]" }]
        }))
        .unwrap();
        assert_eq!(config.limits.reports_per_hour, 10);
        assert_eq!(config.limits.max_attachment_bytes, 5 * 1024 * 1024);
        assert_eq!(
            config.limits.max_report_body_bytes,
            Limits::default().max_report_body_bytes
        );
        assert_eq!(
            (
                config.retention.unreduced_days,
                config.retention.tombstone_days,
                config.retention.uploading_hours
            ),
            (30, 7, 24)
        );
        assert!(config.app("example").unwrap().offers_kind("ux"));
        assert_eq!(config.app("other").unwrap().kinds, ["bug"]);
        assert_eq!(config.redactor.redact_text("call PIN-1234"), "call [pin]");
    }

    #[test]
    fn should_take_the_spec_defaults_when_only_apps_are_given() {
        let config = server_config(json!({ "apps": [{ "id": "example" }] })).unwrap();
        assert_eq!(config.limits, Limits::default());
        assert_eq!(config.retention, Retention::default());
    }

    #[test]
    fn should_refuse_a_configuration_it_cannot_use() {
        let cases = [
            (json!({}), "missing field `apps`"),
            (json!({ "apps": [] }), "apps lists no app"),
            (
                json!({ "apps": [{ "id": "a" }], "limit": {} }),
                "unknown field `limit`",
            ),
            (
                json!({ "apps": [{ "id": "a", "kind": [] }] }),
                "unknown field `kind`",
            ),
            (json!("apps"), "invalid type"),
        ];
        for (value, expected) in cases {
            let error = server_config(value).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
            assert!(error.ends_with("fix it in wrangler.toml"), "{error}");
        }
        let bad_rule = json!({
            "apps": [{ "id": "a" }],
            "redaction": [{ "name": "broken", "pattern": "(", "replace": "x" }]
        });
        let error = server_config(bad_rule).unwrap_err();
        assert!(matches!(error, ConfigError::Redaction(_)), "{error}");
    }
}
