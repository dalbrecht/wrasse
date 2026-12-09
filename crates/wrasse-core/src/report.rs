// SPDX-License-Identifier: MIT OR Apache-2.0
//! The feedback report every platform sends (schema v1), its field limits and validation.
//!
//! The types mirror `docs/specs/2026-12-08-wrasse-design.md` (Report schema). New fields are
//! optional and ignored by older readers; removing or renaming one is schema 2. The JSON Schema
//! in `conformance/schema/feedback-report.v1.json` is generated from these types.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

/// The only schema version this crate reads and writes.
pub const SCHEMA_VERSION: u32 = 1;

/// Field limits. The spec fixes the note, breadcrumb and state limits; the rest are Wrasse's own
/// bounds so that a report always fits the ingest API's size cap.
pub mod limits {
    /// Longest note, in characters (spec).
    pub const NOTE_CHARS: usize = 4_000;
    /// Most breadcrumbs kept (spec).
    pub const BREADCRUMBS: usize = 20;
    /// Largest serialized `context.state`, in bytes (spec).
    pub const STATE_BYTES: usize = 8 * 1024;
    /// Longest route or breadcrumb, in characters.
    pub const ROUTE_CHARS: usize = 256;
    /// Longest kind, in characters.
    pub const KIND_CHARS: usize = 32;
    /// Most tags on one report.
    pub const TAGS: usize = 10;
    /// Longest tag, in characters.
    pub const TAG_CHARS: usize = 32;
    /// Longest short identifier or version string, in characters.
    pub const SHORT_TEXT_CHARS: usize = 64;
    /// Longest device model name, in characters.
    pub const DEVICE_CHARS: usize = 128;
    /// Longest locale tag, in characters (BCP 47).
    pub const LOCALE_CHARS: usize = 35;
    /// Most feature flags on one report.
    pub const FEATURE_FLAGS: usize = 100;
    /// Most attachments on one report.
    pub const ATTACHMENTS: usize = 10;
    /// Longest MIME type, in characters.
    pub const MIME_CHARS: usize = 127;
    /// Longest string value of a feature flag, in characters.
    pub const FEATURE_FLAG_VALUE_CHARS: usize = 256;
    /// Largest screen scale factor accepted.
    pub const MAX_SCREEN_SCALE: f64 = 10.0;
    /// Largest serialized report, in bytes: the ingest API's `POST /v1/reports` body limit (spec).
    pub const REPORT_BYTES: usize = 64 * 1024;
}

/// A tester's feedback report, as built by the core and serialized to JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FeedbackReport {
    /// Schema version; always 1 for this type.
    #[schemars(range(min = 1, max = 1))]
    pub schema: u32,
    /// ULID made on the device, so a retry never creates a duplicate.
    #[schemars(regex(pattern = r"^[0-7][0-9A-HJKMNP-TV-Z]{25}$"))]
    pub id: String,
    /// RFC 3339 time the report was started, passed in by the shell.
    #[schemars(extend("format" = "date-time"))]
    pub created_at: String,
    /// The report's kind: `bug`, `idea`, `ux`, `question` or an app's own.
    #[schemars(length(min = 1, max = 32), regex(pattern = r"^[a-z0-9][a-z0-9-]*$"))]
    pub kind: String,
    /// How bad a bug is; only on bugs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    /// The tester's note.
    #[schemars(length(max = 4000))]
    pub note: String,
    /// Free-form tags.
    #[serde(default)]
    #[schemars(length(max = 10), inner(length(min = 1, max = 32)))]
    pub tags: Vec<String>,
    /// The build the report came from.
    pub app: AppInfo,
    /// The device and screen the report came from.
    pub platform: PlatformInfo,
    /// Where in the app the tester was.
    pub context: ReportContext,
    /// Who sent it.
    #[serde(default)]
    pub reporter: Reporter,
    /// Attachments, uploaded separately and referenced by id.
    #[serde(default)]
    #[schemars(length(max = 10))]
    pub attachments: Vec<AttachmentRef>,
}

/// How bad a bug is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The tester cannot continue.
    Blocker,
    /// Works, badly.
    Annoying,
    /// Looks wrong.
    Cosmetic,
}

/// The build a report came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AppInfo {
    /// The app's id in Wrasse.
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
    /// Marketing version.
    #[schemars(length(min = 1, max = 64))]
    pub version: String,
    /// Build number.
    #[schemars(length(min = 1, max = 64))]
    pub build: String,
    /// Short git SHA baked in at build time.
    #[schemars(regex(pattern = r"^[0-9a-f]{4,40}$"))]
    pub commit: String,
    /// Distribution channel.
    pub channel: Channel,
}

/// Where a build was distributed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    /// A developer's own build.
    Dev,
    /// `TestFlight`.
    Testflight,
    /// Google Play internal testing.
    PlayInternal,
    /// A direct download.
    Direct,
    /// A web preview deploy.
    WebPreview,
}

/// The device and screen a report came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlatformInfo {
    /// Operating system.
    pub os: Os,
    /// Operating system version.
    #[schemars(length(min = 1, max = 64))]
    pub os_version: String,
    /// Device model identifier.
    #[schemars(length(min = 1, max = 128))]
    pub device: String,
    /// BCP 47 locale.
    #[schemars(length(min = 1, max = 35))]
    pub locale: String,
    /// The screen or window the report was taken on.
    pub screen: Screen,
    /// The appearance in use.
    pub theme: Theme,
}

/// Operating systems Wrasse ships a shell for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    /// iOS.
    Ios,
    /// iPadOS.
    Ipados,
    /// Android.
    Android,
    /// macOS.
    Macos,
    /// Windows.
    Windows,
    /// A web browser.
    Web,
}

/// Screen or window geometry, in points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Screen {
    /// Width in points.
    #[schemars(range(min = 1))]
    pub w: u32,
    /// Height in points.
    #[schemars(range(min = 1))]
    pub h: u32,
    /// Pixels per point.
    #[schemars(range(max = 10.0), extend("exclusiveMinimum" = 0))]
    pub scale: f64,
    /// Orientation.
    pub orientation: Orientation,
}

/// Screen orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    /// Taller than wide.
    Portrait,
    /// Wider than tall.
    Landscape,
}

/// Light or dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Light appearance.
    Light,
    /// Dark appearance.
    Dark,
}

/// Where in the app the tester was when the report started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReportContext {
    /// Stable screen id from the shell's router, not a class name.
    #[schemars(length(min = 1, max = 256))]
    pub route: String,
    /// The last routes visited, oldest first.
    #[serde(default)]
    #[schemars(length(max = 20), inner(length(min = 1, max = 256)))]
    pub breadcrumbs: Vec<String>,
    /// App-chosen snapshot, redacted before send; at most 8 KB serialized.
    #[serde(default)]
    pub state: Map<String, Value>,
    /// Feature flags in effect; values are booleans, numbers or strings of at most 256 characters.
    #[serde(default)]
    #[schemars(extend(
        "maxProperties" = 100,
        "propertyNames" = { "minLength": 1, "maxLength": 64 },
        "additionalProperties" = { "type": ["boolean", "number", "string"], "maxLength": 256 }
    ))]
    pub feature_flags: BTreeMap<String, Value>,
}

/// Who sent the report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reporter {
    /// The tester's id, when the build carries a tester token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64))]
    pub tester_id: Option<String>,
}

/// An attachment uploaded separately and referenced by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AttachmentRef {
    /// Attachment id, unique within the report.
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
    /// What the attachment is.
    #[serde(rename = "type")]
    pub kind: AttachmentKind,
    /// MIME type.
    #[schemars(length(min = 3, max = 127), regex(pattern = "/"))]
    pub mime: String,
    /// Size in bytes.
    #[schemars(range(min = 1))]
    pub bytes: u64,
    /// Whether the tester marked up the screenshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotated: Option<bool>,
}

/// What an attachment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    /// A screenshot, possibly marked up.
    Screenshot,
    /// The log buffer.
    Logs,
    /// A screen recording.
    Recording,
    /// Any other file.
    File,
}

/// Why a report was rejected. Every message names the field and the fix.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReportError {
    /// The JSON does not match the schema's shape.
    #[error("the report is not a valid schema 1 report ({0}); send a report built by wrasse-core")]
    Malformed(String),
    /// The `schema` field names a version this reader does not understand.
    #[error(
        "schema is {found}, but this reader understands only schema 1; upgrade the reader or send schema 1"
    )]
    UnsupportedSchema {
        /// The version the report claimed.
        found: u32,
    },
    /// A field is longer than its limit.
    #[error("{field} is {actual} {unit} long, over the limit of {limit}; shorten {field}")]
    TooLong {
        /// Dotted path of the field.
        field: String,
        /// Its length.
        actual: usize,
        /// The limit.
        limit: usize,
        /// `characters` or `bytes`.
        unit: &'static str,
    },
    /// A list has more items than its limit.
    #[error(
        "{field} has {actual} items, over the limit of {limit}; drop the oldest or least useful"
    )]
    TooMany {
        /// Dotted path of the field.
        field: String,
        /// How many items it has.
        actual: usize,
        /// The limit.
        limit: usize,
    },
    /// A field's value breaks its rule.
    #[error("{field} {reason}; fix {field}")]
    Invalid {
        /// Dotted path of the field.
        field: String,
        /// What is wrong with it.
        reason: String,
    },
    /// `severity` was set on a report that is not a bug.
    #[error(
        "severity is only allowed on bugs, but kind is {kind:?}; remove severity or set kind to \"bug\""
    )]
    SeverityWithoutBug {
        /// The report's kind.
        kind: String,
    },
}

impl ReportError {
    /// A stable, language-neutral code for the error, used by the golden vectors.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed",
            Self::UnsupportedSchema { .. } => "unsupported_schema",
            Self::TooLong { .. } => "too_long",
            Self::TooMany { .. } => "too_many",
            Self::Invalid { .. } => "invalid",
            Self::SeverityWithoutBug { .. } => "severity_without_bug",
        }
    }

    /// The dotted path of the field at fault, when there is one.
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        match self {
            Self::TooLong { field, .. }
            | Self::TooMany { field, .. }
            | Self::Invalid { field, .. } => Some(field),
            Self::UnsupportedSchema { .. } => Some("schema"),
            Self::SeverityWithoutBug { .. } => Some("severity"),
            Self::Malformed(_) => None,
        }
    }
}

impl FeedbackReport {
    /// Parses and validates a report from JSON. Unknown fields are ignored, as schema 1
    /// promises older readers.
    ///
    /// # Errors
    /// [`ReportError::Malformed`] when the JSON does not have the report's shape, or the
    /// error [`FeedbackReport::validate`] returns.
    ///
    /// # Examples
    /// ```
    /// let json = std::fs::read_to_string(concat!(
    ///     env!("CARGO_MANIFEST_DIR"),
    ///     "/../../conformance/reports/valid/minimal.json"
    /// )).unwrap();
    /// let report = wrasse_core::report::FeedbackReport::from_json(&json).unwrap();
    /// assert_eq!(report.kind, "bug");
    /// ```
    pub fn from_json(json: &str) -> Result<Self, ReportError> {
        let report: Self = serde_json::from_str(json)
            .map_err(|error| ReportError::Malformed(error.to_string()))?;
        report.validate()?;
        Ok(report)
    }

    /// Serializes the report to compact JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        // Every field is a string, number, bool, enum, map with string keys or JSON value, so
        // serialization cannot fail; the fallback exists only to avoid a panic path.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Checks every field rule in the spec and in [`limits`].
    ///
    /// # Errors
    /// The first rule the report breaks, naming the field and the fix.
    pub fn validate(&self) -> Result<(), ReportError> {
        if self.schema != SCHEMA_VERSION {
            return Err(ReportError::UnsupportedSchema { found: self.schema });
        }
        validate_ulid("id", &self.id)?;
        validate_timestamp("created_at", &self.created_at)?;
        validate_kind(&self.kind)?;
        if self.severity.is_some() && self.kind != "bug" {
            return Err(ReportError::SeverityWithoutBug {
                kind: self.kind.clone(),
            });
        }
        check_chars("note", &self.note, 0, limits::NOTE_CHARS)?;
        check_count("tags", self.tags.len(), limits::TAGS)?;
        for tag in &self.tags {
            check_chars("tags[]", tag, 1, limits::TAG_CHARS)?;
        }
        self.app.validate()?;
        self.platform.validate()?;
        self.context.validate()?;
        if let Some(tester_id) = &self.reporter.tester_id {
            check_chars("reporter.tester_id", tester_id, 1, limits::SHORT_TEXT_CHARS)?;
        }
        check_count("attachments", self.attachments.len(), limits::ATTACHMENTS)?;
        let mut seen_ids = Vec::with_capacity(self.attachments.len());
        for attachment in &self.attachments {
            attachment.validate()?;
            if seen_ids.contains(&attachment.id.as_str()) {
                return Err(invalid(
                    "attachments[].id",
                    "repeats an id already used in this report",
                ));
            }
            seen_ids.push(&attachment.id);
        }
        // Every field can sit under its own limit while the whole report still exceeds the
        // ingest body limit, so the serialized size is checked last.
        let report_bytes = self.to_json().len();
        if report_bytes > limits::REPORT_BYTES {
            return Err(ReportError::TooLong {
                field: "report".to_owned(),
                actual: report_bytes,
                limit: limits::REPORT_BYTES,
                unit: "bytes",
            });
        }
        Ok(())
    }
}

impl AppInfo {
    pub(crate) fn validate(&self) -> Result<(), ReportError> {
        check_chars("app.id", &self.id, 1, limits::SHORT_TEXT_CHARS)?;
        check_chars("app.version", &self.version, 1, limits::SHORT_TEXT_CHARS)?;
        check_chars("app.build", &self.build, 1, limits::SHORT_TEXT_CHARS)?;
        let is_short_sha = (4..=40).contains(&self.commit.len())
            && self
                .commit
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        if !is_short_sha {
            return Err(invalid(
                "app.commit",
                "must be 4 to 40 lowercase hex characters of a git SHA",
            ));
        }
        Ok(())
    }
}

impl PlatformInfo {
    fn validate(&self) -> Result<(), ReportError> {
        check_chars(
            "platform.os_version",
            &self.os_version,
            1,
            limits::SHORT_TEXT_CHARS,
        )?;
        check_chars("platform.device", &self.device, 1, limits::DEVICE_CHARS)?;
        check_chars("platform.locale", &self.locale, 1, limits::LOCALE_CHARS)?;
        if self.screen.w == 0 || self.screen.h == 0 {
            return Err(invalid(
                "platform.screen",
                "must have a width and height above zero",
            ));
        }
        let scale = self.screen.scale;
        if !(scale > 0.0 && scale <= limits::MAX_SCREEN_SCALE) {
            return Err(invalid(
                "platform.screen.scale",
                "must be above 0 and at most 10",
            ));
        }
        Ok(())
    }
}

impl ReportContext {
    fn validate(&self) -> Result<(), ReportError> {
        check_chars("context.route", &self.route, 1, limits::ROUTE_CHARS)?;
        check_count(
            "context.breadcrumbs",
            self.breadcrumbs.len(),
            limits::BREADCRUMBS,
        )?;
        for breadcrumb in &self.breadcrumbs {
            check_chars("context.breadcrumbs[]", breadcrumb, 1, limits::ROUTE_CHARS)?;
        }
        let state_bytes = serde_json::to_string(&self.state).map_or(usize::MAX, |json| json.len());
        if state_bytes > limits::STATE_BYTES {
            return Err(ReportError::TooLong {
                field: "context.state".to_owned(),
                actual: state_bytes,
                limit: limits::STATE_BYTES,
                unit: "bytes",
            });
        }
        check_count(
            "context.feature_flags",
            self.feature_flags.len(),
            limits::FEATURE_FLAGS,
        )?;
        for (name, value) in &self.feature_flags {
            check_chars("context.feature_flags{}", name, 1, limits::SHORT_TEXT_CHARS)?;
            match value {
                Value::Bool(_) | Value::Number(_) => {}
                Value::String(text) => {
                    check_chars(
                        "context.feature_flags{}",
                        text,
                        0,
                        limits::FEATURE_FLAG_VALUE_CHARS,
                    )?;
                }
                _ => {
                    return Err(invalid(
                        "context.feature_flags{}",
                        "values must be booleans, numbers or strings",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl AttachmentRef {
    pub(crate) fn validate(&self) -> Result<(), ReportError> {
        check_chars("attachments[].id", &self.id, 1, limits::SHORT_TEXT_CHARS)?;
        check_chars("attachments[].mime", &self.mime, 3, limits::MIME_CHARS)?;
        if !self.mime.contains('/') {
            return Err(invalid(
                "attachments[].mime",
                "must be a MIME type such as image/png",
            ));
        }
        if self.bytes == 0 {
            return Err(invalid(
                "attachments[].bytes",
                "must be above zero; an empty attachment is not sent",
            ));
        }
        if self.annotated.is_some() && self.kind != AttachmentKind::Screenshot {
            return Err(invalid(
                "attachments[].annotated",
                "is only allowed on screenshots",
            ));
        }
        Ok(())
    }
}

/// The JSON Schema for schema 1, generated from these types and committed as
/// `conformance/schema/feedback-report.v1.json` (pretty-printed, newline-terminated).
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(FeedbackReport);
    // A schemars schema is a JSON value, so serialization cannot fail; see `to_json`.
    let mut text = serde_json::to_string_pretty(&schema).unwrap_or_default();
    text.push('\n');
    text
}

fn invalid(field: &str, reason: &str) -> ReportError {
    ReportError::Invalid {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}

fn check_chars(field: &str, value: &str, min: usize, max: usize) -> Result<(), ReportError> {
    let length = value.chars().count();
    if length < min {
        return Err(invalid(field, "must not be empty"));
    }
    if length > max {
        return Err(ReportError::TooLong {
            field: field.to_owned(),
            actual: length,
            limit: max,
            unit: "characters",
        });
    }
    Ok(())
}

fn check_count(field: &str, actual: usize, limit: usize) -> Result<(), ReportError> {
    if actual > limit {
        return Err(ReportError::TooMany {
            field: field.to_owned(),
            actual,
            limit,
        });
    }
    Ok(())
}

pub(crate) fn validate_kind(kind: &str) -> Result<(), ReportError> {
    check_chars("kind", kind, 1, limits::KIND_CHARS)?;
    let is_slug = kind.bytes().enumerate().all(|(index, byte)| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || (byte == b'-' && index > 0)
    });
    if !is_slug {
        return Err(invalid(
            "kind",
            "must be lowercase letters, digits and hyphens, such as \"bug\"",
        ));
    }
    Ok(())
}

/// A ULID: 26 characters of Crockford base32, the first at most `7` so it fits 128 bits.
pub(crate) fn validate_ulid(field: &str, value: &str) -> Result<(), ReportError> {
    const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let bytes = value.as_bytes();
    let is_ulid = bytes.len() == 26
        && bytes.iter().all(|byte| CROCKFORD.contains(byte))
        && bytes.first().is_some_and(|first| *first <= b'7');
    if !is_ulid {
        return Err(invalid(
            field,
            "must be a ULID: 26 uppercase Crockford base32 characters",
        ));
    }
    Ok(())
}

pub(crate) fn validate_timestamp(field: &str, value: &str) -> Result<(), ReportError> {
    value.parse::<jiff::Timestamp>().map(|_| ()).map_err(|_| {
        invalid(
            field,
            "must be an RFC 3339 time with an offset, such as 2026-12-08T23:41:07Z",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal() -> FeedbackReport {
        FeedbackReport::from_json(include_str!(
            "../../../conformance/reports/valid/minimal.json"
        ))
        .expect("the minimal golden report is valid")
    }

    #[test]
    fn should_reject_note_over_4000_chars() {
        let mut report = minimal();
        report.note = "é".repeat(4_001);
        let error = report.validate().unwrap_err();
        assert_eq!(error.code(), "too_long");
        assert_eq!(error.field(), Some("note"));
        assert!(
            error
                .to_string()
                .contains("4001 characters long, over the limit of 4000; shorten note")
        );
    }

    #[test]
    fn should_accept_a_note_of_exactly_4000_multibyte_chars() {
        let mut report = minimal();
        report.note = "é".repeat(4_000);
        assert_eq!(report.validate(), Ok(()));
    }

    #[test]
    fn should_round_trip_through_json() {
        let report = minimal();
        assert_eq!(FeedbackReport::from_json(&report.to_json()), Ok(report));
    }

    #[test]
    fn should_name_the_field_for_every_error_with_one() {
        let malformed = ReportError::Malformed("eof".to_owned());
        assert_eq!((malformed.code(), malformed.field()), ("malformed", None));
        let schema = ReportError::UnsupportedSchema { found: 2 };
        assert_eq!(
            (schema.code(), schema.field()),
            ("unsupported_schema", Some("schema"))
        );
        assert!(schema.to_string().contains("upgrade the reader"));
        let severity = ReportError::SeverityWithoutBug {
            kind: "idea".to_owned(),
        };
        assert_eq!(
            (severity.code(), severity.field()),
            ("severity_without_bug", Some("severity"))
        );
        assert!(severity.to_string().contains("remove severity"));
        let many = ReportError::TooMany {
            field: "tags".to_owned(),
            actual: 11,
            limit: 10,
        };
        assert!(many.to_string().contains("11 items, over the limit of 10"));
        assert!(
            malformed
                .to_string()
                .contains("send a report built by wrasse-core")
        );
    }

    #[test]
    fn should_reject_a_duplicate_attachment_id() {
        let mut report = minimal();
        let attachment = AttachmentRef {
            id: "att_1".to_owned(),
            kind: AttachmentKind::Logs,
            mime: "text/plain".to_owned(),
            bytes: 10,
            annotated: None,
        };
        report.attachments = vec![attachment.clone(), attachment];
        let error = report.validate().unwrap_err();
        assert_eq!(error.field(), Some("attachments[].id"));
    }

    #[test]
    fn should_reject_state_over_8_kb() {
        let mut report = minimal();
        report
            .context
            .state
            .insert("blob".to_owned(), Value::String("x".repeat(8 * 1024)));
        let error = report.validate().unwrap_err();
        assert_eq!(
            (error.code(), error.field()),
            ("too_long", Some("context.state"))
        );
        assert!(error.to_string().contains("bytes"));
    }
}
