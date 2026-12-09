// SPDX-License-Identifier: MIT OR Apache-2.0
//! The device routes (spec: Server): `POST /v1/reports` and
//! `PUT /v1/reports/{id}/attachments/{att_id}`, both behind a tester token.
//!
//! Both are idempotent, because devices retry from an offline queue: the same report id again
//! returns `200` and changes nothing, and the same attachment again returns `200` while the
//! report is still uploading. Once every attachment has arrived the report moves to `new`, and
//! later uploads get `410`, which tells the device to drop the report from its queue.

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use wrasse_core::report::{FeedbackReport, ReportError};

use crate::Server;
use crate::config::ServerConfig;
use crate::error::ServerError;
use crate::model::{
    AttachmentRecord, ReportContents, ReportRecord, TesterRecord, blob_key, next_updated_at,
};
use crate::ports::{Blob, BlobStore, Clock, Insert, MetaStore};
use crate::status::ReportStatus;

/// Where a device sends one attachment's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    /// The attachment's id within the report.
    pub attachment_id: String,
    /// The path to `PUT` its bytes to.
    pub path: String,
}

/// The answer to `POST /v1/reports`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedReport {
    /// `true` when this request created the report, `false` for a retry of an existing one.
    pub is_new: bool,
    /// The report's id.
    pub report_id: String,
    /// Its status now.
    pub status: ReportStatus,
    /// The attachments still to upload.
    pub uploads: Vec<Upload>,
}

impl CreatedReport {
    /// `201` for a new report, `200` for a retry.
    #[must_use]
    pub fn http_status(&self) -> u16 {
        if self.is_new { 201 } else { 200 }
    }

    /// The JSON body: the id, status and an upload path per attachment still to send.
    #[must_use]
    pub fn to_body(&self) -> Value {
        let uploads: Vec<Value> = self
            .uploads
            .iter()
            .map(|upload| json!({ "attachment_id": upload.attachment_id, "path": upload.path }))
            .collect();
        json!({ "id": self.report_id, "status": self.status, "uploads": uploads })
    }
}

/// The answer to `PUT .../attachments/{att_id}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAttachment {
    /// The report's id.
    pub report_id: String,
    /// The attachment's id.
    pub attachment_id: String,
    /// The report's status after this upload: `new` once it was the last one.
    pub status: ReportStatus,
}

impl StoredAttachment {
    /// The JSON body.
    #[must_use]
    pub fn to_body(&self) -> Value {
        json!({ "id": self.report_id, "attachment_id": self.attachment_id, "status": self.status })
    }
}

fn upload_path(report_id: &str, attachment_id: &str) -> String {
    format!("/v1/reports/{report_id}/attachments/{attachment_id}")
}

fn pending_uploads(report: &ReportRecord, attachments: &[AttachmentRecord]) -> Vec<Upload> {
    if report.status != ReportStatus::Uploading {
        return Vec::new();
    }
    attachments
        .iter()
        .filter(|attachment| attachment.uploaded_at.is_none())
        .map(|attachment| Upload {
            attachment_id: attachment.id.clone(),
            path: upload_path(&report.id, &attachment.id),
        })
        .collect()
}

fn invalid(field: &str, reason: String) -> ServerError {
    ServerError::InvalidField {
        field: field.to_owned(),
        reason,
    }
}

/// Checks the parts of a valid report that depend on the server and the token: the app, the
/// kind, the tester and the attachment sizes.
fn check_report_for_tester(
    report: &FeedbackReport,
    config: &ServerConfig,
    tester: &TesterRecord,
) -> Result<(), ServerError> {
    if report.app.id != tester.app_id {
        return Err(invalid(
            "app.id",
            format!(
                "is {:?}, but this tester token is for {:?}; send the token issued for this app",
                report.app.id, tester.app_id
            ),
        ));
    }
    let Some(app) = config.app(&report.app.id) else {
        return Err(invalid(
            "app.id",
            format!(
                "is {:?}, which this server does not accept; ask the server's admin to add it",
                report.app.id
            ),
        ));
    };
    if !app.offers_kind(&report.kind) {
        return Err(invalid(
            "kind",
            format!(
                "is {:?}, which {} does not offer (it offers {}); pick one of those",
                report.kind,
                app.id,
                app.kinds.join(", ")
            ),
        ));
    }
    if let Some(claimed) = &report.reporter.tester_id
        && claimed != &tester.id
    {
        return Err(invalid(
            "reporter.tester_id",
            format!("is {claimed:?}, but the token belongs to another tester; leave it out"),
        ));
    }
    let limit = config.limits.max_attachment_bytes;
    if let Some(oversized) = report
        .attachments
        .iter()
        .find(|attachment| attachment.bytes > limit)
    {
        return Err(ServerError::PayloadTooLarge {
            what: "attachment",
            actual: oversized.bytes,
            limit,
        });
    }
    Ok(())
}

/// Refuses a new report when the tester already sent `reports_per_hour` in the last hour, and
/// says how long until the oldest of them leaves the window.
async fn check_rate_limit(
    meta: &impl MetaStore,
    config: &ServerConfig,
    tester: &TesterRecord,
    now: Timestamp,
) -> Result<(), ServerError> {
    let window = SignedDuration::from_hours(1);
    let times = meta.report_times_since(&tester.id, now - window).await?;
    let limit = usize::try_from(config.limits.reports_per_hour).unwrap_or(usize::MAX);
    let Some(over) = times.len().checked_sub(limit) else {
        return Ok(());
    };
    // `times` is oldest first; once `over + 1` reports leave the window, one more fits.
    let leaves_at = times.get(over).map_or(now, |oldest| *oldest + window);
    let wait = leaves_at.duration_since(now).as_secs().max(1);
    Err(ServerError::RateLimited {
        retry_after_secs: u64::try_from(wait).unwrap_or(1),
    })
}

/// Redacts `report` in place and returns it as the JSON to store, so neither the extracted
/// columns nor the stored payload keep anything the rules match, even when the device did not
/// redact.
///
/// A replacement can be longer than what it replaces, so the redacted report is checked again.
///
/// # Errors
/// - [`ServerError::PayloadTooLarge`] when redaction grew the report past the body limit, since
///   the store caps the payload there;
/// - [`ServerError::InvalidReport`] when redaction grew a field past its own limit (the note's
///   4000 characters, say), which the store's column checks would also refuse.
fn redacted_payload(
    report: &mut FeedbackReport,
    config: &ServerConfig,
) -> Result<String, ServerError> {
    config.redactor.redact_report(report);
    // A FeedbackReport is plain data with string keys, so serializing it cannot fail; the
    // default only keeps this function free of a panic path.
    let payload = serde_json::to_string(report).unwrap_or_default();
    let limit = config.limits.max_report_body_bytes;
    if payload.len() > limit {
        return Err(ServerError::PayloadTooLarge {
            what: "redacted report",
            actual: u64::try_from(payload.len()).unwrap_or(u64::MAX),
            limit: u64::try_from(limit).unwrap_or(u64::MAX),
        });
    }
    FeedbackReport::from_json(&payload)?;
    Ok(payload)
}

fn new_records(
    report: &FeedbackReport,
    payload: String,
    tester: &TesterRecord,
    now: Timestamp,
) -> (ReportRecord, Vec<AttachmentRecord>) {
    // wrasse-core's validation already parsed `created_at` with this same parser, so the
    // fallback is never taken; it only keeps this function free of a panic path.
    let created_at: Timestamp = report.created_at.parse().unwrap_or(now);
    let status = if report.attachments.is_empty() {
        ReportStatus::New
    } else {
        ReportStatus::Uploading
    };
    let record = ReportRecord {
        id: report.id.clone(),
        app_id: report.app.id.clone(),
        tester_id: tester.id.clone(),
        status,
        kind: report.kind.clone(),
        severity: report.severity,
        created_at,
        received_at: now,
        updated_at: now,
        reduced_at: None,
        app_version: report.app.version.clone(),
        app_build: report.app.build.clone(),
        app_commit: report.app.commit.clone(),
        app_channel: report.app.channel,
        contents: Some(ReportContents {
            os: report.platform.os,
            os_version: report.platform.os_version.clone(),
            device: report.platform.device.clone(),
            route: report.context.route.clone(),
            note: report.note.clone(),
            payload,
            triage_note: None,
        }),
        colony_id: None,
        issue_url: None,
    };
    let attachments = report
        .attachments
        .iter()
        .map(|attachment| AttachmentRecord {
            report_id: report.id.clone(),
            id: attachment.id.clone(),
            kind: attachment.kind,
            mime: attachment.mime.clone(),
            bytes: attachment.bytes,
            annotated: attachment.annotated.unwrap_or(false),
            blob_key: blob_key(
                &report.app.id,
                now,
                &report.id,
                &attachment.id,
                &attachment.mime,
            ),
            uploaded_at: None,
        })
        .collect();
    (record, attachments)
}

async fn existing_report(
    meta: &impl MetaStore,
    report_id: &str,
    tester: &TesterRecord,
) -> Result<Option<CreatedReport>, ServerError> {
    let Some(existing) = meta.report(report_id).await? else {
        return Ok(None);
    };
    if existing.tester_id != tester.id {
        return Err(invalid(
            "id",
            "is already used by another tester's report; make a new id".to_owned(),
        ));
    }
    let attachments = meta.attachments(report_id).await?;
    Ok(Some(CreatedReport {
        is_new: false,
        report_id: existing.id.clone(),
        status: existing.status,
        uploads: pending_uploads(&existing, &attachments),
    }))
}

/// `POST /v1/reports`: validates the body with wrasse-core and stores the report, as
/// `uploading` when it declares attachments and `new` when it has none.
///
/// # Errors
/// - [`ServerError::PayloadTooLarge`] for a body over the limit, or a declared attachment
///   over the attachment limit;
/// - [`ServerError::InvalidReport`] when wrasse-core rejects the body;
/// - [`ServerError::InvalidField`] for an app the server or the token does not cover, a kind
///   the app does not offer, a `reporter.tester_id` of someone else, or an id another tester's
///   report already has;
/// - [`ServerError::RateLimited`] when the tester sent too many reports in the last hour (a
///   retry of an existing report is never limited);
/// - [`ServerError::Store`] when the metadata store fails.
pub async fn create_report(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    tester: &TesterRecord,
    body: &[u8],
) -> Result<CreatedReport, ServerError> {
    let (meta, config) = (server.meta, server.config);
    let limit = config.limits.max_report_body_bytes;
    if body.len() > limit {
        return Err(ServerError::PayloadTooLarge {
            what: "report body",
            actual: u64::try_from(body.len()).unwrap_or(u64::MAX),
            limit: u64::try_from(limit).unwrap_or(u64::MAX),
        });
    }
    let body = std::str::from_utf8(body).map_err(|_| {
        ServerError::InvalidReport(ReportError::Malformed("the body is not UTF-8".to_owned()))
    })?;
    let mut report = FeedbackReport::from_json(body)?;
    check_report_for_tester(&report, config, tester)?;
    if let Some(retry) = existing_report(meta, &report.id, tester).await? {
        return Ok(retry);
    }
    let now = server.clock.now();
    check_rate_limit(meta, config, tester, now).await?;
    let payload = redacted_payload(&mut report, config)?;
    let (record, attachments) = new_records(&report, payload, tester, now);
    match meta.insert_report(&record, &attachments).await? {
        Insert::Inserted => Ok(CreatedReport {
            is_new: true,
            report_id: record.id.clone(),
            status: record.status,
            uploads: pending_uploads(&record, &attachments),
        }),
        // Two copies of the same retry raced past the read above; answer as the read would have.
        Insert::AlreadyExists => {
            let missing = ServerError::NotFound {
                what: "report",
                id: record.id.clone(),
            };
            existing_report(meta, &record.id, tester)
                .await?
                .ok_or(missing)
        }
    }
}

/// `PUT /v1/reports/{id}/attachments/{att_id}`: stores the bytes under the attachment's blob
/// key, with the MIME type the report declared, and moves the report to `new` once every
/// attachment has arrived.
///
/// # Errors
/// - [`ServerError::PayloadTooLarge`] for bytes over the attachment limit;
/// - [`ServerError::NotFound`] when the report is not this tester's or has no such attachment;
/// - [`ServerError::Gone`] when the report is complete or reduced;
/// - [`ServerError::InvalidField`] when the byte count differs from the declared size;
/// - [`ServerError::Store`] when a store fails.
pub async fn put_attachment(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    tester: &TesterRecord,
    report_id: &str,
    attachment_id: &str,
    bytes: Vec<u8>,
) -> Result<StoredAttachment, ServerError> {
    let meta = server.meta;
    let actual = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let limit = server.config.limits.max_attachment_bytes;
    if actual > limit {
        return Err(ServerError::PayloadTooLarge {
            what: "attachment",
            actual,
            limit,
        });
    }
    let not_found = |what: &'static str, id: &str| ServerError::NotFound {
        what,
        id: id.to_owned(),
    };
    let mut report = match meta.report(report_id).await? {
        Some(report) if report.tester_id == tester.id => report,
        _ => return Err(not_found("report", report_id)),
    };
    let seen_updated_at = report.updated_at;
    if report.status != ReportStatus::Uploading {
        return Err(ServerError::Gone {
            id: report.id,
            status: report.status,
        });
    }
    let attachments = meta.attachments(report_id).await?;
    let Some(attachment) = attachments.iter().find(|row| row.id == attachment_id) else {
        return Err(not_found("attachment", attachment_id));
    };
    let stored = |status| StoredAttachment {
        report_id: report_id.to_owned(),
        attachment_id: attachment_id.to_owned(),
        status,
    };
    if attachment.uploaded_at.is_none() {
        if actual != attachment.bytes {
            return Err(invalid(
                "body",
                format!(
                    "is {actual} bytes, but the report declared {} for {attachment_id}; send the file the report describes",
                    attachment.bytes
                ),
            ));
        }
        let blob = Blob {
            bytes,
            mime: attachment.mime.clone(),
        };
        server.blobs.put(&attachment.blob_key, blob).await?;
        meta.mark_uploaded(report_id, attachment_id, server.clock.now())
            .await?;
        // A reduce or an expiry claims the report (as a tombstone) before it deletes blobs, so
        // a blob written after that delete is caught here: the report reads as reduced or gone,
        // and this upload removes its own blob rather than leave it with no row to find it by.
        match meta.report(report_id).await? {
            Some(current) if !current.status.is_reduced() => {}
            current => {
                server
                    .blobs
                    .delete(std::slice::from_ref(&attachment.blob_key))
                    .await?;
                return Err(match current {
                    Some(current) => ServerError::Gone {
                        id: current.id,
                        status: current.status,
                    },
                    None => not_found("report", report_id),
                });
            }
        }
    }
    // Completion is judged on the rows as stored now, after this upload's mark, not on the
    // snapshot read above: two uploads racing on one report each mark before they read, so the
    // later reader always sees both. A retry of an upload that is already stored runs this
    // too, so a report whose last mark landed but whose move to `new` failed is finished by
    // the device's retry rather than left uploading.
    let is_complete = meta
        .attachments(report_id)
        .await?
        .iter()
        .all(|row| row.uploaded_at.is_some());
    if is_complete {
        report.status = ReportStatus::New;
        report.updated_at = next_updated_at(seen_updated_at, server.clock.now());
        // Conditional, so an upload that read the report before another request completed,
        // reduced or deleted it cannot write its old snapshot back over that change.
        if !meta
            .replace_report_if_current(&report, seen_updated_at)
            .await?
        {
            return match meta.report(report_id).await? {
                Some(current) => Ok(stored(current.status)),
                None => Err(not_found("report", report_id)),
            };
        }
    }
    Ok(stored(report.status))
}

#[cfg(test)]
mod tests;
