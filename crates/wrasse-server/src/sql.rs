// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `MetaStore` for every SQL host: the SQL for `migrations/0001_init.sql`, written once over
//! a small [`SqlDatabase`] port. D1 implements the port in `wrasse-worker`; a self-hosted
//! server implements it over a SQLite file. This crate's tests run the store contract against
//! a real SQLite with the migration applied.
//!
//! Timestamps are stored as RFC 3339 UTC text with exactly three fractional digits, so text
//! order is time order and the conditional writes can compare `updated_at` as text. Enums are
//! stored as their lowercase wire names.

// Implemented by the hosts in this workspace only, which never need `Send` futures (ADR 0010).
#![allow(async_fn_in_trait)]

#[cfg(test)]
mod tests;

use jiff::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use wrasse_core::report::{AttachmentKind, Channel, Os, Severity};

use crate::model::{
    AttachmentRecord, ColonyRecord, ReportContents, ReportQuery, ReportRecord, TesterRecord,
};
use crate::ports::{Insert, MetaStore, StoreError};
use crate::status::ReportStatus;

/// One result row: column name to value (`null`, an integer or text).
pub type SqlRow = Map<String, Value>;

/// The SQL a host's database runs. Parameters are positional (`?`) and are `null`, integers or
/// text; rows come back the same way, with integers as JSON integers.
pub trait SqlDatabase {
    /// Runs a query and returns its rows.
    ///
    /// # Errors
    /// [`StoreError`] when the database fails.
    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<SqlRow>, StoreError>;

    /// Runs one statement and returns how many rows it changed.
    ///
    /// # Errors
    /// [`StoreError`] when the database fails, including a broken constraint.
    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, StoreError>;

    /// Runs statements in one transaction: all of them take effect, or none.
    ///
    /// # Errors
    /// [`StoreError`] when any statement fails; then none took effect.
    async fn execute_batch(&self, statements: &[(&str, Vec<Value>)]) -> Result<(), StoreError>;
}

/// A [`MetaStore`] over any [`SqlDatabase`] that has `migrations/` applied.
#[derive(Debug)]
pub struct SqlMetaStore<D> {
    database: D,
}

impl<D> SqlMetaStore<D> {
    /// A store over `database`.
    #[must_use]
    pub fn new(database: D) -> Self {
        Self { database }
    }

    /// The database underneath.
    #[must_use]
    pub fn database(&self) -> &D {
        &self.database
    }
}

const REPORT_COLUMNS: &str = "id, app_id, tester_id, status, kind, severity, created_at, \
    received_at, updated_at, reduced_at, app_version, app_build, app_commit, app_channel, os, \
    os_version, device, route, note, payload, colony_id, issue_url, triage_note";
const INSERT_REPORT: &str = "INSERT INTO reports (id, app_id, tester_id, status, kind, \
    severity, created_at, received_at, updated_at, reduced_at, app_version, app_build, \
    app_commit, app_channel, os, os_version, device, route, note, payload, colony_id, issue_url, \
    triage_note) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";
// The same columns in the same order as `report_params`, which puts the id last for these.
const UPDATE_REPORT: &str = "UPDATE reports SET app_id = ?, tester_id = ?, status = ?, \
    kind = ?, severity = ?, created_at = ?, received_at = ?, updated_at = ?, reduced_at = ?, \
    app_version = ?, app_build = ?, app_commit = ?, app_channel = ?, os = ?, os_version = ?, \
    device = ?, route = ?, note = ?, payload = ?, colony_id = ?, issue_url = ?, \
    triage_note = ? WHERE id = ?";
const ATTACHMENT_COLUMNS: &str =
    "report_id, id, type, mime, bytes, annotated, blob_key, uploaded_at";
const TESTER_COLUMNS: &str = "id, app_id, name, token_hash, created_at, revoked_at";
const COLONY_COLUMNS: &str = "id, app_id, title, issue_url, created_at, updated_at";

/// A timestamp as stored: RFC 3339 UTC with milliseconds, so text order is time order.
#[must_use]
pub fn time_text(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn time_value(at: Timestamp) -> Value {
    Value::from(time_text(at))
}

fn optional_time_value(at: Option<Timestamp>) -> Value {
    at.map_or(Value::Null, time_value)
}

fn limit_value(limit: usize) -> Value {
    Value::from(i64::try_from(limit).unwrap_or(i64::MAX))
}

fn enum_value<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn corrupt(reason: String) -> StoreError {
    StoreError::Unavailable {
        store: "meta",
        reason,
    }
}

fn parse_time(text: &str) -> Result<Timestamp, StoreError> {
    text.parse()
        .map_err(|error| corrupt(format!("a stored time {text:?} did not parse: {error}")))
}

fn parse_optional_time(text: Option<&str>) -> Result<Option<Timestamp>, StoreError> {
    text.map(parse_time).transpose()
}

fn decode<T: DeserializeOwned>(row: SqlRow) -> Result<T, StoreError> {
    serde_json::from_value(Value::Object(row))
        .map_err(|error| corrupt(format!("a stored row did not decode: {error}")))
}

fn report_params(report: &ReportRecord) -> Vec<Value> {
    let contents = report.contents.as_ref();
    let text = |field: fn(&ReportContents) -> &str| {
        contents.map_or(Value::Null, |contents| Value::from(field(contents)))
    };
    vec![
        Value::from(report.app_id.as_str()),
        Value::from(report.tester_id.as_str()),
        Value::from(report.status.as_str()),
        Value::from(report.kind.as_str()),
        report.severity.as_ref().map_or(Value::Null, enum_value),
        time_value(report.created_at),
        time_value(report.received_at),
        time_value(report.updated_at),
        optional_time_value(report.reduced_at),
        Value::from(report.app_version.as_str()),
        Value::from(report.app_build.as_str()),
        Value::from(report.app_commit.as_str()),
        enum_value(&report.app_channel),
        contents.map_or(Value::Null, |contents| enum_value(&contents.os)),
        text(|contents| &contents.os_version),
        text(|contents| &contents.device),
        text(|contents| &contents.route),
        text(|contents| &contents.note),
        text(|contents| &contents.payload),
        Value::from(report.colony_id.clone()),
        Value::from(report.issue_url.clone()),
        Value::from(contents.and_then(|contents| contents.triage_note.clone())),
        Value::from(report.id.as_str()),
    ]
}

fn insert_report_params(report: &ReportRecord) -> Vec<Value> {
    let mut params = report_params(report);
    params.rotate_right(1);
    params
}

#[derive(Deserialize)]
struct ReportRow {
    id: String,
    app_id: String,
    tester_id: String,
    status: ReportStatus,
    kind: String,
    severity: Option<Severity>,
    created_at: String,
    received_at: String,
    updated_at: String,
    reduced_at: Option<String>,
    app_version: String,
    app_build: String,
    app_commit: String,
    app_channel: Channel,
    os: Option<Os>,
    os_version: Option<String>,
    device: Option<String>,
    route: Option<String>,
    note: Option<String>,
    payload: Option<String>,
    colony_id: Option<String>,
    issue_url: Option<String>,
    triage_note: Option<String>,
}

impl ReportRow {
    fn into_record(self) -> Result<ReportRecord, StoreError> {
        let contents = match (
            self.os,
            self.os_version,
            self.device,
            self.route,
            self.note,
            self.payload,
        ) {
            (_, _, _, _, _, None) => None,
            (Some(os), Some(os_version), Some(device), Some(route), Some(note), Some(payload)) => {
                Some(ReportContents {
                    os,
                    os_version,
                    device,
                    route,
                    note,
                    payload,
                    triage_note: self.triage_note,
                })
            }
            _ => {
                let reason = format!("report {} has a payload but lacks a device field", self.id);
                return Err(corrupt(reason));
            }
        };
        Ok(ReportRecord {
            created_at: parse_time(&self.created_at)?,
            received_at: parse_time(&self.received_at)?,
            updated_at: parse_time(&self.updated_at)?,
            reduced_at: parse_optional_time(self.reduced_at.as_deref())?,
            id: self.id,
            app_id: self.app_id,
            tester_id: self.tester_id,
            status: self.status,
            kind: self.kind,
            severity: self.severity,
            app_version: self.app_version,
            app_build: self.app_build,
            app_commit: self.app_commit,
            app_channel: self.app_channel,
            contents,
            colony_id: self.colony_id,
            issue_url: self.issue_url,
        })
    }
}

fn attachment_params(attachment: &AttachmentRecord) -> Vec<Value> {
    vec![
        Value::from(attachment.report_id.as_str()),
        Value::from(attachment.id.as_str()),
        enum_value(&attachment.kind),
        Value::from(attachment.mime.as_str()),
        Value::from(attachment.bytes),
        Value::from(i64::from(attachment.annotated)),
        Value::from(attachment.blob_key.as_str()),
        optional_time_value(attachment.uploaded_at),
    ]
}

#[derive(Deserialize)]
struct AttachmentRow {
    report_id: String,
    id: String,
    #[serde(rename = "type")]
    kind: AttachmentKind,
    mime: String,
    bytes: u64,
    annotated: i64,
    blob_key: String,
    uploaded_at: Option<String>,
}

impl AttachmentRow {
    fn into_record(self) -> Result<AttachmentRecord, StoreError> {
        Ok(AttachmentRecord {
            uploaded_at: parse_optional_time(self.uploaded_at.as_deref())?,
            report_id: self.report_id,
            id: self.id,
            kind: self.kind,
            mime: self.mime,
            bytes: self.bytes,
            annotated: self.annotated != 0,
            blob_key: self.blob_key,
        })
    }
}

fn tester_params(tester: &TesterRecord) -> Vec<Value> {
    vec![
        Value::from(tester.app_id.as_str()),
        Value::from(tester.name.as_str()),
        Value::from(tester.token_hash.as_str()),
        time_value(tester.created_at),
        optional_time_value(tester.revoked_at),
        Value::from(tester.id.as_str()),
    ]
}

#[derive(Deserialize)]
struct TesterRow {
    id: String,
    app_id: String,
    name: String,
    token_hash: String,
    created_at: String,
    revoked_at: Option<String>,
}

impl TesterRow {
    fn into_record(self) -> Result<TesterRecord, StoreError> {
        Ok(TesterRecord {
            created_at: parse_time(&self.created_at)?,
            revoked_at: parse_optional_time(self.revoked_at.as_deref())?,
            id: self.id,
            app_id: self.app_id,
            name: self.name,
            token_hash: self.token_hash,
        })
    }
}

fn colony_params(colony: &ColonyRecord) -> Vec<Value> {
    vec![
        Value::from(colony.app_id.as_str()),
        Value::from(colony.title.as_str()),
        Value::from(colony.issue_url.clone()),
        time_value(colony.created_at),
        time_value(colony.updated_at),
        Value::from(colony.id.as_str()),
    ]
}

#[derive(Deserialize)]
struct ColonyRow {
    id: String,
    app_id: String,
    title: String,
    issue_url: Option<String>,
    created_at: String,
    updated_at: String,
}

impl ColonyRow {
    fn into_record(self) -> Result<ColonyRecord, StoreError> {
        Ok(ColonyRecord {
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
            id: self.id,
            app_id: self.app_id,
            title: self.title,
            issue_url: self.issue_url,
        })
    }
}

fn reports_from(rows: Vec<SqlRow>) -> Result<Vec<ReportRecord>, StoreError> {
    rows.into_iter()
        .map(|row| decode::<ReportRow>(row)?.into_record())
        .collect()
}

/// The `WHERE` clause and parameters for a list page.
fn list_filter(query: &ReportQuery) -> (String, Vec<Value>) {
    let mut conditions = Vec::new();
    let mut params = Vec::new();
    let mut add = |condition: &str, values: Vec<Value>| {
        conditions.push(condition.to_owned());
        params.extend(values);
    };
    if let Some(status) = query.status {
        add("status = ?", vec![Value::from(status.as_str())]);
    }
    if let Some(app_id) = &query.app_id {
        add("app_id = ?", vec![Value::from(app_id.as_str())]);
    }
    if let Some(kind) = &query.kind {
        add("kind = ?", vec![Value::from(kind.as_str())]);
    }
    if let Some(build) = &query.build {
        add("app_build = ?", vec![Value::from(build.as_str())]);
    }
    if let Some(since) = query.since {
        add("received_at >= ?", vec![time_value(since)]);
    }
    if let Some((received_at, id)) = &query.after {
        let values = vec![
            time_value(*received_at),
            time_value(*received_at),
            Value::from(id.as_str()),
        ];
        add("(received_at > ? OR (received_at = ? AND id > ?))", values);
    }
    if conditions.is_empty() {
        return (String::new(), params);
    }
    (format!(" WHERE {}", conditions.join(" AND ")), params)
}

impl<D: SqlDatabase> SqlMetaStore<D> {
    async fn report_exists(&self, id: &str) -> Result<bool, StoreError> {
        let sql = "SELECT id FROM reports WHERE id = ?";
        let rows = self.database.query(sql, &[Value::from(id)]).await?;
        Ok(!rows.is_empty())
    }

    async fn testers_where(
        &self,
        condition: &str,
        param: &str,
    ) -> Result<Option<TesterRecord>, StoreError> {
        let sql = format!("SELECT {TESTER_COLUMNS} FROM testers WHERE {condition} = ?");
        let rows = self.database.query(&sql, &[Value::from(param)]).await?;
        let row = rows.into_iter().next();
        row.map(|row| decode::<TesterRow>(row)?.into_record())
            .transpose()
    }
}

impl<D: SqlDatabase> MetaStore for SqlMetaStore<D> {
    async fn insert_report(
        &self,
        report: &ReportRecord,
        attachments: &[AttachmentRecord],
    ) -> Result<Insert, StoreError> {
        if self.report_exists(&report.id).await? {
            return Ok(Insert::AlreadyExists);
        }
        let insert_attachment = format!(
            "INSERT INTO attachments ({ATTACHMENT_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
        );
        let mut statements = vec![(INSERT_REPORT, insert_report_params(report))];
        for attachment in attachments {
            statements.push((insert_attachment.as_str(), attachment_params(attachment)));
        }
        let Err(error) = self.database.execute_batch(&statements).await else {
            return Ok(Insert::Inserted);
        };
        // Another request may have stored the same id since the check above; a device retry
        // racing its first attempt still gets "already exists" rather than an error.
        if self.report_exists(&report.id).await? {
            return Ok(Insert::AlreadyExists);
        }
        Err(error)
    }

    async fn report(&self, id: &str) -> Result<Option<ReportRecord>, StoreError> {
        let sql = format!("SELECT {REPORT_COLUMNS} FROM reports WHERE id = ?");
        let rows = self.database.query(&sql, &[Value::from(id)]).await?;
        Ok(reports_from(rows)?.pop())
    }

    async fn list_reports(&self, query: &ReportQuery) -> Result<Vec<ReportRecord>, StoreError> {
        let (filter, mut params) = list_filter(query);
        params.push(limit_value(query.limit));
        let sql = format!(
            "SELECT {REPORT_COLUMNS} FROM reports{filter} ORDER BY received_at, id LIMIT ?"
        );
        reports_from(self.database.query(&sql, &params).await?)
    }

    async fn replace_report(&self, report: &ReportRecord) -> Result<bool, StoreError> {
        let changed = self
            .database
            .execute(UPDATE_REPORT, &report_params(report))
            .await?;
        Ok(changed > 0)
    }

    async fn replace_report_if_current(
        &self,
        report: &ReportRecord,
        seen_updated_at: Timestamp,
    ) -> Result<bool, StoreError> {
        let sql = format!("{UPDATE_REPORT} AND updated_at = ? AND reduced_at IS NULL");
        let mut params = report_params(report);
        params.push(time_value(seen_updated_at));
        Ok(self.database.execute(&sql, &params).await? > 0)
    }

    async fn delete_report_if_current(
        &self,
        id: &str,
        seen_updated_at: Timestamp,
    ) -> Result<bool, StoreError> {
        // The attachment rows go with it: `ON DELETE CASCADE`, which D1 always enforces and
        // self-hosted hosts turn on with `PRAGMA foreign_keys = ON`.
        let sql = "DELETE FROM reports WHERE id = ? AND updated_at = ?";
        let params = [Value::from(id), time_value(seen_updated_at)];
        Ok(self.database.execute(sql, &params).await? > 0)
    }

    async fn attachments(&self, report_id: &str) -> Result<Vec<AttachmentRecord>, StoreError> {
        let sql =
            format!("SELECT {ATTACHMENT_COLUMNS} FROM attachments WHERE report_id = ? ORDER BY id");
        let rows = self.database.query(&sql, &[Value::from(report_id)]).await?;
        rows.into_iter()
            .map(|row| decode::<AttachmentRow>(row)?.into_record())
            .collect()
    }

    async fn mark_uploaded(
        &self,
        report_id: &str,
        attachment_id: &str,
        at: Timestamp,
    ) -> Result<bool, StoreError> {
        let sql = "UPDATE attachments SET uploaded_at = ? WHERE report_id = ? AND id = ?";
        let params = [
            time_value(at),
            Value::from(report_id),
            Value::from(attachment_id),
        ];
        Ok(self.database.execute(sql, &params).await? > 0)
    }

    async fn delete_attachments(&self, report_id: &str) -> Result<(), StoreError> {
        let sql = "DELETE FROM attachments WHERE report_id = ?";
        self.database
            .execute(sql, &[Value::from(report_id)])
            .await?;
        Ok(())
    }

    async fn report_times_since(
        &self,
        tester_id: &str,
        since: Timestamp,
    ) -> Result<Vec<Timestamp>, StoreError> {
        let sql = "SELECT received_at FROM reports WHERE tester_id = ? AND received_at >= ? \
            ORDER BY received_at";
        let params = [Value::from(tester_id), time_value(since)];
        let rows = self.database.query(sql, &params).await?;
        rows.into_iter()
            .map(|row| {
                let text = row.get("received_at").and_then(Value::as_str);
                parse_time(text.unwrap_or_default())
            })
            .collect()
    }

    async fn insert_tester(&self, tester: &TesterRecord) -> Result<(), StoreError> {
        let sql = format!("INSERT INTO testers ({TESTER_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?)");
        let mut params = tester_params(tester);
        params.rotate_right(1);
        self.database.execute(&sql, &params).await?;
        Ok(())
    }

    async fn reports_received_before(
        &self,
        status: ReportStatus,
        before: Timestamp,
        limit: usize,
    ) -> Result<Vec<ReportRecord>, StoreError> {
        let sql = format!(
            "SELECT {REPORT_COLUMNS} FROM reports WHERE status = ? AND received_at < ? \
             ORDER BY received_at, id LIMIT ?"
        );
        let params = [
            Value::from(status.as_str()),
            time_value(before),
            limit_value(limit),
        ];
        reports_from(self.database.query(&sql, &params).await?)
    }

    async fn tombstones_reduced_before(
        &self,
        before: Timestamp,
        limit: usize,
    ) -> Result<Vec<ReportRecord>, StoreError> {
        let sql = format!(
            "SELECT {REPORT_COLUMNS} FROM reports WHERE reduced_at IS NOT NULL \
             AND reduced_at < ? ORDER BY reduced_at, id LIMIT ?"
        );
        let params = [time_value(before), limit_value(limit)];
        reports_from(self.database.query(&sql, &params).await?)
    }

    async fn insert_colony(&self, colony: &ColonyRecord) -> Result<(), StoreError> {
        let sql = format!("INSERT INTO colonies ({COLONY_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?)");
        let mut params = colony_params(colony);
        params.rotate_right(1);
        self.database.execute(&sql, &params).await?;
        Ok(())
    }

    async fn colony(&self, id: &str) -> Result<Option<ColonyRecord>, StoreError> {
        let sql = format!("SELECT {COLONY_COLUMNS} FROM colonies WHERE id = ?");
        let rows = self.database.query(&sql, &[Value::from(id)]).await?;
        let row = rows.into_iter().next();
        row.map(|row| decode::<ColonyRow>(row)?.into_record())
            .transpose()
    }

    async fn list_colonies(&self, app_id: Option<&str>) -> Result<Vec<ColonyRecord>, StoreError> {
        let sql = format!(
            "SELECT {COLONY_COLUMNS} FROM colonies WHERE ? IS NULL OR app_id = ? \
             ORDER BY created_at, id"
        );
        let rows = self
            .database
            .query(&sql, &[Value::from(app_id), Value::from(app_id)])
            .await?;
        rows.into_iter()
            .map(|row| decode::<ColonyRow>(row)?.into_record())
            .collect()
    }

    async fn replace_colony(&self, colony: &ColonyRecord) -> Result<bool, StoreError> {
        let sql = "UPDATE colonies SET app_id = ?, title = ?, issue_url = ?, created_at = ?, \
            updated_at = ? WHERE id = ?";
        Ok(self.database.execute(sql, &colony_params(colony)).await? > 0)
    }

    async fn link_colony_issue(
        &self,
        id: &str,
        issue_url: &str,
        at: Timestamp,
    ) -> Result<bool, StoreError> {
        let sql = "UPDATE colonies SET issue_url = ?, updated_at = ? \
            WHERE id = ? AND issue_url IS NULL";
        let params = [Value::from(issue_url), time_value(at), Value::from(id)];
        Ok(self.database.execute(sql, &params).await? > 0)
    }

    async fn tester(&self, id: &str) -> Result<Option<TesterRecord>, StoreError> {
        self.testers_where("id", id).await
    }

    async fn replace_tester(&self, tester: &TesterRecord) -> Result<bool, StoreError> {
        let sql = "UPDATE testers SET app_id = ?, name = ?, token_hash = ?, created_at = ?, \
            revoked_at = ? WHERE id = ?";
        Ok(self.database.execute(sql, &tester_params(tester)).await? > 0)
    }

    async fn tester_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<TesterRecord>, StoreError> {
        self.testers_where("token_hash", token_hash).await
    }
}
