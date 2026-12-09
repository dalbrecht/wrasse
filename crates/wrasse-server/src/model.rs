// SPDX-License-Identifier: MIT OR Apache-2.0
//! The rows the server keeps (spec: Storage), as the `MetaStore` port reads and writes them.
//! They mirror `migrations/0001_init.sql` column for column; the hosts map them to SQL.

use jiff::Timestamp;
use wrasse_core::report::{AttachmentKind, Channel, Os, Severity};

use crate::status::ReportStatus;

/// One report: the full row while it is open, a tombstone once reduced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportRecord {
    /// Device-made ULID.
    pub id: String,
    /// The app it came from.
    pub app_id: String,
    /// The tester whose token sent it.
    pub tester_id: String,
    /// Where it is in the status machine.
    pub status: ReportStatus,
    /// `bug`, `idea`, `ux`, `question` or an app's own.
    pub kind: String,
    /// How bad a bug is.
    pub severity: Option<Severity>,
    /// When the tester started it (device clock).
    pub created_at: Timestamp,
    /// When the server accepted it (server clock); list pages and windows use this.
    pub received_at: Timestamp,
    /// Last change.
    pub updated_at: Timestamp,
    /// When it was reduced; set exactly when the status is reduced.
    pub reduced_at: Option<Timestamp>,
    /// Marketing version.
    pub app_version: String,
    /// Build number.
    pub app_build: String,
    /// Short git SHA.
    pub app_commit: String,
    /// Distribution channel.
    pub app_channel: Channel,
    /// The report's contents, cleared when it is reduced.
    pub contents: Option<ReportContents>,
    /// The colony it was grouped into.
    pub colony_id: Option<String>,
    /// The issue it was filed to.
    pub issue_url: Option<String>,
}

/// What a report holds beyond its tombstone. Pruning drops all of it at once, so the schema's
/// rule that a reduced report holds none of these is kept by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportContents {
    /// Operating system.
    pub os: Os,
    /// Its version.
    pub os_version: String,
    /// Device model.
    pub device: String,
    /// Stable screen id.
    pub route: String,
    /// The tester's note.
    pub note: String,
    /// The report JSON as received.
    pub payload: String,
    /// The admin's triage note.
    pub triage_note: Option<String>,
}

/// One attachment a report declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRecord {
    /// The report it belongs to.
    pub report_id: String,
    /// Its id within the report.
    pub id: String,
    /// What it is.
    pub kind: AttachmentKind,
    /// MIME type.
    pub mime: String,
    /// Declared size in bytes.
    pub bytes: u64,
    /// Whether the tester marked up the screenshot.
    pub annotated: bool,
    /// Where its bytes live in blob storage.
    pub blob_key: String,
    /// When its bytes arrived.
    pub uploaded_at: Option<Timestamp>,
}

/// A tester enrolled for one app. The token itself is never stored, only its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TesterRecord {
    /// Tester id (`tst_...`).
    pub id: String,
    /// The app the token is for.
    pub app_id: String,
    /// Who the tester is, for the admin.
    pub name: String,
    /// Lowercase hex SHA-256 of the token.
    pub token_hash: String,
    /// When the tester was enrolled.
    pub created_at: Timestamp,
    /// When the token was revoked.
    pub revoked_at: Option<Timestamp>,
}

/// The blob key for an attachment: `{app_id}/{yyyy}/{mm}/{report_id}/{att_id}.{ext}` (spec:
/// Storage), dated by when the server received the report.
#[must_use]
pub fn blob_key(
    app_id: &str,
    received_at: Timestamp,
    report_id: &str,
    attachment_id: &str,
    mime: &str,
) -> String {
    format!(
        "{app_id}/{}/{report_id}/{attachment_id}.{}",
        received_at.strftime("%Y/%m"),
        extension_for(mime)
    )
}

/// The file extension for a MIME type; `bin` for anything unlisted, so a key never carries
/// tester-chosen text beyond the ids.
#[must_use]
pub fn extension_for(mime: &str) -> &'static str {
    let essence = mime.split(';').next().unwrap_or_default().trim();
    match essence.to_ascii_lowercase().as_str() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/heic" => "heic",
        "image/webp" => "webp",
        "text/plain" => "txt",
        "application/json" => "json",
        "video/mp4" => "mp4",
        "video/quicktime" => "mov",
        "video/webm" => "webm",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        _ => "bin",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_build_the_spec_blob_key_dated_by_receipt() {
        let received_at: Timestamp = "2026-12-09T10:01:00Z".parse().unwrap();
        assert_eq!(
            blob_key(
                "awayteam",
                received_at,
                "01JF3K8Z9Q4V7M2N5P6R8T0W1X",
                "att_1",
                "image/png"
            ),
            "awayteam/2026/12/01JF3K8Z9Q4V7M2N5P6R8T0W1X/att_1.png"
        );
    }

    #[test]
    fn should_map_known_mime_types_and_fall_back_to_bin() {
        let cases = [
            ("image/png", "png"),
            ("IMAGE/JPEG", "jpg"),
            ("image/heic", "heic"),
            ("image/webp", "webp"),
            ("text/plain; charset=utf-8", "txt"),
            ("application/json", "json"),
            ("video/mp4", "mp4"),
            ("video/quicktime", "mov"),
            ("video/webm", "webm"),
            ("application/pdf", "pdf"),
            ("application/zip", "zip"),
            ("application/x-../../etc", "bin"),
        ];
        for (mime, extension) in cases {
            assert_eq!(extension_for(mime), extension, "{mime}");
        }
    }
}
