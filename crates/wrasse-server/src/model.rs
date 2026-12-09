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

/// A group of reports about the same problem, which becomes one issue. It keeps only a title
/// and the issue link, so later reports can join an issue already filed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColonyRecord {
    /// Colony id (`col_...`).
    pub id: String,
    /// The app its reports come from.
    pub app_id: String,
    /// What the problem is.
    pub title: String,
    /// The issue it was filed as.
    pub issue_url: Option<String>,
    /// When it was made.
    pub created_at: Timestamp,
    /// Last change.
    pub updated_at: Timestamp,
}

/// Which reports `GET /v1/reports` asks for, one page at a time in `(received_at, id)` order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportQuery {
    /// Only this status.
    pub status: Option<ReportStatus>,
    /// Only this app.
    pub app_id: Option<String>,
    /// Only this kind.
    pub kind: Option<String>,
    /// Only this build.
    pub build: Option<String>,
    /// Only reports received at or after this time.
    pub since: Option<Timestamp>,
    /// Only reports after this `(received_at, id)` position: the previous page's last row.
    pub after: Option<(Timestamp, String)>,
    /// At most this many rows.
    pub limit: usize,
}

impl ReportQuery {
    /// Whether a report matches every filter and lies after the cursor. The in-memory store
    /// uses this; SQL hosts express the same conditions in a `WHERE` clause.
    #[must_use]
    pub fn matches(&self, report: &ReportRecord) -> bool {
        self.status.is_none_or(|status| report.status == status)
            && self.app_id.as_ref().is_none_or(|app| &report.app_id == app)
            && self.kind.as_ref().is_none_or(|kind| &report.kind == kind)
            && self
                .build
                .as_ref()
                .is_none_or(|build| &report.app_build == build)
            && self.since.is_none_or(|since| report.received_at >= since)
            && self.after.as_ref().is_none_or(|(received_at, id)| {
                (report.received_at, report.id.as_str()) > (*received_at, id.as_str())
            })
    }
}

/// The `updated_at` for a write that replaces a row last updated at `seen`: `now`, but always
/// at least a millisecond after `seen`. Conditional writes compare `updated_at`, so every write
/// must change it, even when the clock has not moved (or moved back) since the last one.
#[must_use]
pub fn next_updated_at(seen: Timestamp, now: Timestamp) -> Timestamp {
    let next = seen
        .checked_add(jiff::SignedDuration::from_millis(1))
        .unwrap_or(seen);
    now.max(next)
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
    fn should_move_updated_at_on_even_when_the_clock_has_not() {
        let seen: Timestamp = "2026-12-09T10:00:00Z".parse().unwrap();
        let later: Timestamp = "2026-12-09T10:05:00Z".parse().unwrap();
        assert_eq!(next_updated_at(seen, later), later);
        let just_after: Timestamp = "2026-12-09T10:00:00.001Z".parse().unwrap();
        assert_eq!(next_updated_at(seen, seen), just_after);
        assert_eq!(
            next_updated_at(later, seen),
            "2026-12-09T10:05:00.001Z".parse().unwrap()
        );
        assert_eq!(next_updated_at(Timestamp::MAX, seen), Timestamp::MAX);
    }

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

    fn report(id: &str, received_at: &str) -> ReportRecord {
        ReportRecord {
            id: id.to_owned(),
            app_id: "awayteam".into(),
            tester_id: "tst_1".into(),
            status: ReportStatus::New,
            kind: "bug".into(),
            severity: None,
            created_at: received_at.parse().unwrap(),
            received_at: received_at.parse().unwrap(),
            updated_at: received_at.parse().unwrap(),
            reduced_at: None,
            app_version: "1.4.0".into(),
            app_build: "212".into(),
            app_commit: "9f2c1ab".into(),
            app_channel: Channel::Testflight,
            contents: None,
            colony_id: None,
            issue_url: None,
        }
    }

    #[test]
    fn should_match_a_report_against_each_filter_and_the_cursor() {
        let row = report("r2", "2026-12-09T10:00:00Z");
        let everything = ReportQuery {
            status: None,
            app_id: None,
            kind: None,
            build: None,
            since: None,
            after: None,
            limit: 10,
        };
        assert!(everything.matches(&row));
        let all_set = ReportQuery {
            status: Some(ReportStatus::New),
            app_id: Some("awayteam".into()),
            kind: Some("bug".into()),
            build: Some("212".into()),
            since: Some("2026-12-09T10:00:00Z".parse().unwrap()),
            after: Some(("2026-12-09T10:00:00Z".parse().unwrap(), "r1".into())),
            limit: 10,
        };
        assert!(all_set.matches(&row));
        let misses = [
            ReportQuery {
                status: Some(ReportStatus::Triaged),
                ..all_set.clone()
            },
            ReportQuery {
                app_id: Some("other".into()),
                ..all_set.clone()
            },
            ReportQuery {
                kind: Some("idea".into()),
                ..all_set.clone()
            },
            ReportQuery {
                build: Some("213".into()),
                ..all_set.clone()
            },
            ReportQuery {
                since: Some("2026-12-09T10:00:01Z".parse().unwrap()),
                ..all_set.clone()
            },
            ReportQuery {
                after: Some(("2026-12-09T10:00:00Z".parse().unwrap(), "r2".into())),
                ..all_set.clone()
            },
            ReportQuery {
                after: Some(("2026-12-09T10:00:01Z".parse().unwrap(), "r0".into())),
                ..all_set.clone()
            },
        ];
        for query in misses {
            assert!(!query.matches(&row), "{query:?}");
        }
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
