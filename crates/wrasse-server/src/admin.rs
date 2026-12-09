// SPDX-License-Identifier: MIT OR Apache-2.0
//! The admin routes for reports (spec: Server, Retention): `GET /v1/reports`,
//! `GET /v1/reports/{id}`, `GET /v1/reports/{id}/attachments/{att_id}` and
//! `PATCH /v1/reports/{id}`, behind the admin credential.
//!
//! A `PATCH` that moves a report to `filed`, `noted` or `dismissed` reduces it (ADR 0003): its
//! blobs are deleted, its contents cleared and its attachment rows dropped, leaving a
//! tombstone that only links to its issue.

// The trait is implemented by the hosts in this workspace only, which never need a `Send`
// bound on the future (ADR 0010).
#![allow(async_fn_in_trait)]

use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Server;
use crate::auth::{bearer_token, hash_token};
use crate::error::ServerError;
use crate::model::{AttachmentRecord, ReportQuery, ReportRecord, next_updated_at};
use crate::ports::{Blob, BlobStore, Clock, MetaStore};
use crate::status::ReportStatus;

/// Rows per page when the request names no `limit`.
pub const DEFAULT_PAGE_SIZE: usize = 50;
/// The most rows one page may hold (spec).
pub const MAX_PAGE_SIZE: usize = 100;
/// Longest triage note, in characters (the same bound as a tester's note).
pub const TRIAGE_NOTE_CHARS: usize = 4_000;
/// Longest issue link, in characters.
pub const ISSUE_URL_CHARS: usize = 2_048;

/// Checks the admin credential on a request (spec: `AdminAuth`). Hosts pick an
/// implementation from `[auth] admin` in `wrasse.toml`: a static token here, Cloudflare Access,
/// OIDC or Tailscale identity in the hosts that support them.
pub trait AdminAuth {
    /// Allows the request, or refuses it with [`ServerError::Unauthorized`].
    ///
    /// `header` returns a request header's value by case-insensitive name.
    ///
    /// # Errors
    /// [`ServerError::Unauthorized`] when the request does not carry a valid admin credential.
    async fn authorize(&self, header: &dyn Fn(&str) -> Option<String>) -> Result<(), ServerError>;
}

/// The `token` admin scheme: one bearer token, held here only as its SHA-256.
#[derive(Debug, Clone)]
pub struct StaticTokenAuth {
    token_hash: String,
}

impl StaticTokenAuth {
    /// Accepts `token` as the admin credential.
    #[must_use]
    pub fn new(token: &str) -> Self {
        Self {
            token_hash: hash_token(token),
        }
    }
}

impl AdminAuth for StaticTokenAuth {
    // The port is async for schemes that fetch keys (Cloudflare Access, OIDC); a token check
    // needs no I/O.
    #[allow(clippy::unused_async_trait_impl)]
    async fn authorize(&self, header: &dyn Fn(&str) -> Option<String>) -> Result<(), ServerError> {
        let authorization = header("authorization");
        let presented = bearer_token(authorization.as_deref()).map(hash_token);
        // Both hashes are 64 hex characters, so comparing every byte takes the same time
        // whatever the token, and a timing probe learns nothing about the stored hash.
        let is_match = presented.is_some_and(|hash| {
            hash.bytes()
                .zip(self.token_hash.bytes())
                .fold(0_u8, |difference, (left, right)| {
                    difference | (left ^ right)
                })
                == 0
        });
        if is_match {
            Ok(())
        } else {
            Err(ServerError::Unauthorized {
                credential: "admin credential",
            })
        }
    }
}

/// The raw query parameters of `GET /v1/reports`, as the host read them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListParams<'a> {
    /// `status`.
    pub status: Option<&'a str>,
    /// `app`.
    pub app: Option<&'a str>,
    /// `kind`.
    pub kind: Option<&'a str>,
    /// `since`, RFC 3339.
    pub since: Option<&'a str>,
    /// `build`.
    pub build: Option<&'a str>,
    /// `cursor`, from the previous page's `next_cursor`.
    pub cursor: Option<&'a str>,
    /// `limit`, 1 to 100.
    pub limit: Option<&'a str>,
}

/// One page of reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportPage {
    /// The reports, in `(received_at, id)` order.
    pub reports: Vec<ReportRecord>,
    /// The cursor for the next page, when there may be one.
    pub next_cursor: Option<String>,
}

impl ReportPage {
    /// The JSON body: `{ "reports": [...], "next_cursor": ... }`, without payloads.
    #[must_use]
    pub fn to_body(&self) -> Value {
        let reports: Vec<Value> = self
            .reports
            .iter()
            .map(|report| report_json(report, false))
            .collect();
        json!({ "reports": reports, "next_cursor": self.next_cursor })
    }
}

/// One report with its attachment rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportDetail {
    /// The report.
    pub report: ReportRecord,
    /// Its attachments (none once reduced).
    pub attachments: Vec<AttachmentRecord>,
}

impl ReportDetail {
    /// The JSON body: the report with its payload and its attachments' metadata.
    #[must_use]
    pub fn to_body(&self) -> Value {
        let mut body = report_json(&self.report, true);
        let attachments: Vec<Value> = self
            .attachments
            .iter()
            .map(|attachment| {
                json!({
                    "id": attachment.id,
                    "type": attachment.kind,
                    "mime": attachment.mime,
                    "bytes": attachment.bytes,
                    "annotated": attachment.annotated,
                    "uploaded_at": attachment.uploaded_at.map(|at| at.to_string()),
                })
            })
            .collect();
        if let Some(object) = body.as_object_mut() {
            object.insert("attachments".to_owned(), Value::Array(attachments));
        }
        body
    }
}

/// A report as JSON. A tombstone has `"contents": null`; `payload` (the report as received)
/// is included only when asked for.
#[must_use]
pub fn report_json(report: &ReportRecord, should_include_payload: bool) -> Value {
    let contents = report.contents.as_ref().map(|contents| {
        let mut value = json!({
            "os": contents.os,
            "os_version": contents.os_version,
            "device": contents.device,
            "route": contents.route,
            "note": contents.note,
            "triage_note": contents.triage_note,
        });
        if should_include_payload && let Some(object) = value.as_object_mut() {
            let payload = serde_json::from_str(&contents.payload)
                .unwrap_or_else(|_| Value::String(contents.payload.clone()));
            object.insert("payload".to_owned(), payload);
        }
        value
    });
    json!({
        "id": report.id,
        "app_id": report.app_id,
        "tester_id": report.tester_id,
        "status": report.status,
        "kind": report.kind,
        "severity": report.severity,
        "created_at": report.created_at.to_string(),
        "received_at": report.received_at.to_string(),
        "updated_at": report.updated_at.to_string(),
        "reduced_at": report.reduced_at.map(|at| at.to_string()),
        "app": {
            "version": report.app_version,
            "build": report.app_build,
            "commit": report.app_commit,
            "channel": report.app_channel,
        },
        "colony_id": report.colony_id,
        "issue_url": report.issue_url,
        "contents": contents,
    })
}

fn invalid(field: &str, reason: String) -> ServerError {
    ServerError::InvalidField {
        field: field.to_owned(),
        reason,
    }
}

fn parse_time(field: &str, value: &str) -> Result<Timestamp, ServerError> {
    value.parse().map_err(|_| {
        invalid(
            field,
            format!("is {value:?}, not an RFC 3339 time such as 2026-12-09T10:00:00Z"),
        )
    })
}

/// The cursor after `report`: opaque to clients, `{received_at}~{id}` inside.
fn cursor_after(report: &ReportRecord) -> String {
    format!("{}~{}", report.received_at, report.id)
}

fn parse_cursor(cursor: &str) -> Result<(Timestamp, String), ServerError> {
    let not_ours = || {
        invalid(
            "cursor",
            "is not a cursor this server issued; pass next_cursor from the previous page"
                .to_owned(),
        )
    };
    let (received_at, id) = cursor.split_once('~').ok_or_else(not_ours)?;
    let received_at = received_at.parse().map_err(|_| not_ours())?;
    Ok((received_at, id.to_owned()))
}

fn parse_limit(limit: Option<&str>) -> Result<usize, ServerError> {
    let Some(text) = limit else {
        return Ok(DEFAULT_PAGE_SIZE);
    };
    match text.parse::<usize>() {
        Ok(limit) if (1..=MAX_PAGE_SIZE).contains(&limit) => Ok(limit),
        _ => Err(invalid(
            "limit",
            format!("is {text:?}, not a whole number from 1 to {MAX_PAGE_SIZE}"),
        )),
    }
}

/// `GET /v1/reports`: one page of reports, filtered by status, app, kind, build and receipt
/// time.
///
/// # Errors
/// [`ServerError::InvalidField`] for a malformed parameter; [`ServerError::Store`] when the
/// store fails.
pub async fn list_reports(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    params: &ListParams<'_>,
) -> Result<ReportPage, ServerError> {
    let limit = parse_limit(params.limit)?;
    let query = ReportQuery {
        status: params.status.map(str::parse).transpose()?,
        app_id: params.app.map(str::to_owned),
        kind: params.kind.map(str::to_owned),
        build: params.build.map(str::to_owned),
        since: params
            .since
            .map(|since| parse_time("since", since))
            .transpose()?,
        after: params.cursor.map(parse_cursor).transpose()?,
        limit,
    };
    let reports = server.meta.list_reports(&query).await?;
    let next_cursor = if reports.len() == limit {
        reports.last().map(cursor_after)
    } else {
        None
    };
    Ok(ReportPage {
        reports,
        next_cursor,
    })
}

async fn find_report(meta: &impl MetaStore, report_id: &str) -> Result<ReportRecord, ServerError> {
    meta.report(report_id)
        .await?
        .ok_or_else(|| ServerError::NotFound {
            what: "report",
            id: report_id.to_owned(),
        })
}

/// `GET /v1/reports/{id}`: one report, open or tombstone, with its attachments' metadata.
///
/// # Errors
/// [`ServerError::NotFound`] when there is no such report; [`ServerError::Store`] when the
/// store fails.
pub async fn get_report(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    report_id: &str,
) -> Result<ReportDetail, ServerError> {
    let report = find_report(server.meta, report_id).await?;
    let attachments = server.meta.attachments(report_id).await?;
    Ok(ReportDetail {
        report,
        attachments,
    })
}

/// `GET /v1/reports/{id}/attachments/{att_id}`: an attachment's bytes, served with the MIME
/// type the report declared. Attachment ids are unique only within a report, so the route
/// names both.
///
/// # Errors
/// [`ServerError::NotFound`] when there is no such report or attachment, or its bytes have not
/// arrived (or were pruned); [`ServerError::Store`] when a store fails.
pub async fn get_attachment(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    report_id: &str,
    attachment_id: &str,
) -> Result<Blob, ServerError> {
    let not_found = ServerError::NotFound {
        what: "attachment",
        id: attachment_id.to_owned(),
    };
    let attachments = server.meta.attachments(report_id).await?;
    let Some(attachment) = attachments
        .into_iter()
        .find(|row| row.id == attachment_id && row.uploaded_at.is_some())
    else {
        return Err(not_found);
    };
    server
        .blobs
        .get(&attachment.blob_key)
        .await?
        .ok_or(not_found)
}

/// The body of `PATCH /v1/reports/{id}`. Every field is optional; unknown fields are refused,
/// so a typo is not silently ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportPatch {
    /// The status to move to.
    pub status: Option<ReportStatus>,
    /// The colony to group the report into.
    pub colony_id: Option<String>,
    /// The issue the report was filed as.
    pub issue_url: Option<String>,
    /// The admin's note.
    pub triage_note: Option<String>,
}

impl ReportPatch {
    /// Parses a `PATCH` body.
    ///
    /// # Errors
    /// [`ServerError::InvalidField`] naming `body` when it is not a patch object.
    pub fn from_json(body: &[u8]) -> Result<Self, ServerError> {
        serde_json::from_slice(body).map_err(|error| {
            invalid(
                "body",
                format!(
                    "is not a report patch ({error}); send an object with status, colony_id, issue_url or triage_note"
                ),
            )
        })
    }
}

fn check_issue_url(url: &str) -> Result<(), ServerError> {
    let has_scheme = url.starts_with("https://") || url.starts_with("http://");
    if !has_scheme || url.chars().count() > ISSUE_URL_CHARS {
        return Err(invalid(
            "issue_url",
            format!("must be an http or https link of at most {ISSUE_URL_CHARS} characters"),
        ));
    }
    Ok(())
}

/// `PATCH /v1/reports/{id}`: groups, links, annotates or moves a report. Moving it to
/// `filed`, `noted` or `dismissed` reduces it: the report becomes a tombstone first, which
/// claims the reduction, then its blobs and attachment rows are deleted. Filing needs an issue
/// link, and sets the colony's link when the colony has none yet.
///
/// # Errors
/// - [`ServerError::NotFound`] when there is no such report;
/// - [`ServerError::Reduced`] when the report is already a tombstone;
/// - [`ServerError::InvalidTransition`] for a move the status machine refuses;
/// - [`ServerError::InvalidField`] for an unknown colony or one of another app, a malformed or
///   missing issue link, or a triage note that is too long or set on a report being reduced;
/// - [`ServerError::Conflict`] when another request changed the report while this one was
///   applied (or [`ServerError::Reduced`] when that request reduced it); nothing is written,
///   so the client reads the report again and retries;
/// - [`ServerError::Store`] when a store fails. A failure after the tombstone was written
///   leaves attachment rows behind; any later patch of the report deletes their blobs and
///   rows before it answers `409 reduced`, so repeating the request finishes the prune.
///
/// Nothing is deleted until this request's tombstone write wins, so a patch that loses a race
/// never destroys the attachments of a report that stays open. The colony is linked before
/// that write, because a filed report refuses every later patch: a failure there can be
/// retried, and the link is right even if the report write then loses, since the issue
/// already exists.
pub async fn patch_report(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    report_id: &str,
    patch: ReportPatch,
) -> Result<ReportRecord, ServerError> {
    let meta = server.meta;
    let mut report = find_report(meta, report_id).await?;
    let seen_updated_at = report.updated_at;
    if report.status.is_reduced() {
        prune_attachments(server, report_id).await?;
        return Err(ServerError::Reduced {
            id: report.id,
            status: report.status,
        });
    }
    if let Some(next) = patch.status {
        report.status.check_admin_move(next)?;
    }
    if let Some(colony_id) = &patch.colony_id {
        let found = meta.colony(colony_id).await?;
        match found {
            Some(found) if found.app_id == report.app_id => {}
            _ => {
                return Err(invalid(
                    "colony_id",
                    format!(
                        "is {colony_id:?}, which is not a colony of {}; create it first or pick another",
                        report.app_id
                    ),
                ));
            }
        }
        report.colony_id = Some(colony_id.clone());
    }
    if let Some(url) = &patch.issue_url {
        check_issue_url(url)?;
        report.issue_url = Some(url.clone());
    }
    let is_reducing = patch.status.is_some_and(ReportStatus::is_reduced);
    if let Some(note) = patch.triage_note {
        if is_reducing {
            return Err(invalid(
                "triage_note",
                "would be pruned at once with the report; put the note in the issue instead"
                    .to_owned(),
            ));
        }
        let length = note.chars().count();
        if length > TRIAGE_NOTE_CHARS {
            return Err(invalid(
                "triage_note",
                format!("is {length} characters, over the limit of {TRIAGE_NOTE_CHARS}"),
            ));
        }
        if let Some(contents) = report.contents.as_mut() {
            contents.triage_note = Some(note);
        }
    }
    if patch.status == Some(ReportStatus::Filed) && report.issue_url.is_none() {
        return Err(invalid(
            "issue_url",
            "is required to mark a report filed; send the link the sink returned".to_owned(),
        ));
    }
    let now = server.clock.now();
    report.updated_at = next_updated_at(seen_updated_at, now);
    if let Some(next) = patch.status {
        report.status = next;
    }
    if is_reducing {
        report.contents = None;
        report.reduced_at = Some(now);
    }
    if let (ReportStatus::Filed, Some(colony_id), Some(url)) =
        (report.status, &report.colony_id, &report.issue_url)
    {
        // `false` means the colony already has its first link, which stays.
        meta.link_colony_issue(colony_id, url, now).await?;
    }
    if !meta
        .replace_report_if_current(&report, seen_updated_at)
        .await?
    {
        return Err(changed_meanwhile(meta, report_id).await);
    }
    if is_reducing {
        prune_attachments(server, report_id).await?;
    }
    Ok(report)
}

/// Deletes a reduced report's blobs, then its attachment rows. The rows go last because they
/// are the record of which blobs may still exist: a failure part way leaves them for the next
/// call to finish.
async fn prune_attachments(
    server: &Server<'_, impl MetaStore, impl BlobStore, impl Clock>,
    report_id: &str,
) -> Result<(), ServerError> {
    let attachments = server.meta.attachments(report_id).await?;
    if attachments.is_empty() {
        return Ok(());
    }
    let keys: Vec<String> = attachments.into_iter().map(|row| row.blob_key).collect();
    server.blobs.delete(&keys).await?;
    server.meta.delete_attachments(report_id).await?;
    Ok(())
}

/// The error for a patch whose report changed between its read and its write: `404` when the
/// report is gone, `409 reduced` when it was reduced, otherwise `409 conflict`.
async fn changed_meanwhile(meta: &impl MetaStore, report_id: &str) -> ServerError {
    match find_report(meta, report_id).await {
        Ok(current) if current.status.is_reduced() => ServerError::Reduced {
            id: current.id,
            status: current.status,
        },
        Ok(current) => ServerError::Conflict { id: current.id },
        Err(error) => error,
    }
}

#[cfg(test)]
mod tests;
