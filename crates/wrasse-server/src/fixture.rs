// SPDX-License-Identifier: MIT OR Apache-2.0
//! The fixture the handler tests share: in-memory stores, a fixed clock, one enrolled tester
//! and the spec's example report.

use jiff::Timestamp;
use serde_json::Value;

use crate::Server;
use crate::auth::hash_token;
use crate::config::{AppConfig, Limits, Retention, ServerConfig};
use crate::error::ServerError;
use crate::intake::{CreatedReport, StoredAttachment, create_report, put_attachment};
use crate::memory::{FixedClock, MemoryBlobStore, MemoryMetaStore, block_on};
use crate::model::{ReportRecord, TesterRecord};
use crate::ports::MetaStore;

pub(crate) const REPORT_ID: &str = "01JF3K8Z9Q4V7M2N5P6R8T0W1X";
pub(crate) const TESTER_ID: &str = "tst_01JF3K8Z9Q4V7M2N5P6R8T0W1Y";
pub(crate) const NOW: &str = "2026-12-09T10:01:00Z";

pub(crate) fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

pub(crate) struct Fixture {
    pub(crate) meta: MemoryMetaStore,
    pub(crate) blobs: MemoryBlobStore,
    pub(crate) clock: FixedClock,
    pub(crate) config: ServerConfig,
    pub(crate) tester: TesterRecord,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let tester = tester(TESTER_ID, "awayteam");
        let meta = MemoryMetaStore::new();
        block_on(meta.insert_tester(&tester)).unwrap();
        Self {
            meta,
            blobs: MemoryBlobStore::new(),
            clock: FixedClock::new(at(NOW)),
            config: ServerConfig {
                limits: Limits::default(),
                retention: Retention::default(),
                apps: vec![AppConfig::with_default_kinds("awayteam")],
                ..ServerConfig::default()
            },
            tester,
        }
    }

    pub(crate) fn server(&self) -> Server<'_, MemoryMetaStore, MemoryBlobStore, FixedClock> {
        Server {
            meta: &self.meta,
            blobs: &self.blobs,
            clock: &self.clock,
            config: &self.config,
        }
    }

    pub(crate) fn create(&self, body: &Value) -> Result<CreatedReport, ServerError> {
        block_on(create_report(
            &self.server(),
            &self.tester,
            body.to_string().as_bytes(),
        ))
    }

    pub(crate) fn put(
        &self,
        attachment_id: &str,
        bytes: &[u8],
    ) -> Result<StoredAttachment, ServerError> {
        block_on(put_attachment(
            &self.server(),
            &self.tester,
            REPORT_ID,
            attachment_id,
            bytes.to_vec(),
        ))
    }

    pub(crate) fn stored(&self) -> ReportRecord {
        block_on(self.meta.report(REPORT_ID)).unwrap().unwrap()
    }
}

pub(crate) fn tester(id: &str, app_id: &str) -> TesterRecord {
    TesterRecord {
        id: id.to_owned(),
        app_id: app_id.to_owned(),
        name: "Robin".into(),
        token_hash: hash_token(id),
        created_at: at("2026-12-09T09:00:00Z"),
        revoked_at: None,
    }
}

/// The spec example, with attachment sizes small enough to send in a test.
pub(crate) fn report_body() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../conformance/reports/valid/spec-example.json"
    );
    let mut body: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    body["attachments"][0]["bytes"] = 3.into();
    body["attachments"][1]["bytes"] = 4.into();
    body
}

pub(crate) fn report_with_id(id: &str) -> Value {
    let mut body = report_body();
    body["id"] = id.into();
    body["attachments"] = Value::Array(vec![]);
    body
}
