// SPDX-License-Identifier: MIT OR Apache-2.0
//! The parts of `wrasse.toml` the handlers read (spec: Configuration): limits, the apps the
//! server accepts and the redaction rules. Hosts load the file; the handlers take the parsed
//! values.

use wrasse_core::redaction::Redactor;
use wrasse_core::report::limits::REPORT_BYTES;

/// Request limits (`[limits]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Reports one tester token may create per hour (`reports_per_hour`).
    pub reports_per_hour: u32,
    /// Largest attachment, in bytes (`max_attachment_mb`).
    pub max_attachment_bytes: u64,
    /// Largest `POST /v1/reports` body, in bytes.
    pub max_report_body_bytes: usize,
}

impl Default for Limits {
    /// The spec's limits: 60 reports per hour, 20 MB attachments, 64 KB report bodies.
    fn default() -> Self {
        Self {
            reports_per_hour: 60,
            max_attachment_bytes: 20 * 1024 * 1024,
            max_report_body_bytes: REPORT_BYTES,
        }
    }
}

/// How long the server keeps what it holds (`[retention]`, ADR 0003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retention {
    /// Days an unreduced (`new` or `triaged`) report is kept (`unreduced_days`).
    pub unreduced_days: u32,
    /// Days a tombstone is kept (`tombstone_days`).
    pub tombstone_days: u32,
    /// Hours a report may stay `uploading` (`uploading_hours`).
    pub uploading_hours: u32,
}

impl Default for Retention {
    /// The spec's windows: 30 days, 30 days and 24 hours.
    fn default() -> Self {
        Self {
            unreduced_days: 30,
            tombstone_days: 30,
            uploading_hours: 24,
        }
    }
}

/// One app the server accepts reports for (`[[apps]]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    /// The app's id, as reports carry it in `app.id`.
    pub id: String,
    /// The report kinds the app offers.
    pub kinds: Vec<String>,
}

impl AppConfig {
    /// An app offering the spec's default kinds: `bug`, `idea`, `ux`, `question`.
    #[must_use]
    pub fn with_default_kinds(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            kinds: ["bug", "idea", "ux", "question"]
                .map(str::to_owned)
                .to_vec(),
        }
    }

    /// Whether the app offers `kind`.
    #[must_use]
    pub fn offers_kind(&self, kind: &str) -> bool {
        self.kinds.iter().any(|offered| offered == kind)
    }
}

/// What the handlers need from the server's configuration.
#[derive(Debug, Default)]
pub struct ServerConfig {
    /// Request limits.
    pub limits: Limits,
    /// Retention windows.
    pub retention: Retention,
    /// The apps reports may come from.
    pub apps: Vec<AppConfig>,
    /// The built-in rules plus the `[[redaction]]` rules, compiled once at startup. The server
    /// applies them to every report it stores, whatever the device already did (spec: Security
    /// and privacy), because an old or faulty client may send a report unredacted.
    pub redactor: Redactor,
}

impl ServerConfig {
    /// The app with id `app_id`, if the server accepts it.
    #[must_use]
    pub fn app(&self, app_id: &str) -> Option<&AppConfig> {
        self.apps.iter().find(|app| app.id == app_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_default_to_the_spec_limits() {
        let limits = Limits::default();
        assert_eq!(limits.reports_per_hour, 60);
        assert_eq!(limits.max_attachment_bytes, 20_971_520);
        assert_eq!(limits.max_report_body_bytes, 65_536);
    }

    #[test]
    fn should_default_to_the_spec_retention() {
        let retention = Retention::default();
        assert_eq!(
            (
                retention.unreduced_days,
                retention.tombstone_days,
                retention.uploading_hours
            ),
            (30, 30, 24)
        );
    }

    #[test]
    fn should_find_an_app_and_its_kinds() {
        let config = ServerConfig {
            apps: vec![AppConfig::with_default_kinds("awayteam")],
            ..ServerConfig::default()
        };
        let app = config.app("awayteam").unwrap();
        assert!(app.offers_kind("ux"));
        assert!(!app.offers_kind("rant"));
        assert_eq!(config.app("other"), None);
    }
}
