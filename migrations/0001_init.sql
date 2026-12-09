-- SPDX-License-Identifier: MIT OR Apache-2.0
-- Initial Wrasse server schema (spec: Server, Storage, Retention). D1 and the self-hosted SQLite
-- run this same file. Ids are text (report ids are device-made ULIDs), timestamps RFC 3339 UTC
-- text, enums lowercase text. Tables are STRICT so a wrong type fails the write instead of
-- being coerced. No BEGIN/COMMIT or PRAGMA here: the migration runner owns the transaction,
-- and D1 always enforces foreign keys.

-- Tokens are stored only as the lowercase hex SHA-256 of the token. Revoking keeps the row, so
-- tombstones and reports still name the tester that sent them.
CREATE TABLE testers (
    id TEXT PRIMARY KEY NOT NULL,
    app_id TEXT NOT NULL,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE
        CHECK (length(token_hash) = 64 AND token_hash NOT GLOB '*[^0-9a-f]*'),
    created_at TEXT NOT NULL,
    revoked_at TEXT
) STRICT;

-- A colony keeps only a title and its issue link, so later reports can join a filed issue.
CREATE TABLE colonies (
    id TEXT PRIMARY KEY NOT NULL,
    app_id TEXT NOT NULL,
    title TEXT NOT NULL CHECK (length(title) > 0),
    issue_url TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX colonies_by_app ON colonies (app_id, created_at);

-- Status: uploading -> new -> triaged -> filed | noted | dismissed. The last three are reduced:
-- reduced_at is set, the blobs are gone and the contents below are cleared, leaving a
-- tombstone (id, app, status, colony, issue link, timestamps and the build it came from) that
-- stops a device retry from recreating the report. `payload` is the report JSON as received.
CREATE TABLE reports (
    id TEXT PRIMARY KEY NOT NULL,
    app_id TEXT NOT NULL,
    tester_id TEXT NOT NULL REFERENCES testers (id),
    status TEXT NOT NULL
        CHECK (status IN ('uploading', 'new', 'triaged', 'filed', 'noted', 'dismissed')),
    kind TEXT NOT NULL,
    severity TEXT CHECK (severity IS NULL OR severity IN ('blocker', 'annoying', 'cosmetic')),
    created_at TEXT NOT NULL,
    received_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    reduced_at TEXT,
    app_version TEXT NOT NULL,
    app_build TEXT NOT NULL,
    app_commit TEXT NOT NULL,
    app_channel TEXT NOT NULL
        CHECK (app_channel IN ('dev', 'testflight', 'play-internal', 'direct', 'web-preview')),
    os TEXT,
    os_version TEXT,
    device TEXT,
    route TEXT,
    note TEXT CHECK (note IS NULL OR length(note) <= 4000),
    payload TEXT CHECK (payload IS NULL OR length(payload) <= 65536),
    colony_id TEXT REFERENCES colonies (id),
    issue_url TEXT,
    triage_note TEXT,
    CHECK ((status IN ('filed', 'noted', 'dismissed')) = (reduced_at IS NOT NULL)),
    CHECK (reduced_at IS NOT NULL OR payload IS NOT NULL),
    CHECK (
        reduced_at IS NULL OR (
            note IS NULL AND payload IS NULL AND route IS NULL AND os IS NULL
            AND os_version IS NULL AND device IS NULL AND triage_note IS NULL
        )
    )
) STRICT;
-- GET /v1/reports pages in (received_at, id) order, filtered by status and app; the uploading
-- expiry scans by status too.
CREATE INDEX reports_by_status ON reports (status, received_at, id);
CREATE INDEX reports_by_app_status ON reports (app_id, status, received_at, id);
CREATE INDEX reports_by_received ON reports (received_at, id);
-- The 60-per-hour rate limit counts a tester's recent reports.
CREATE INDEX reports_by_tester ON reports (tester_id, received_at);
CREATE INDEX reports_by_colony ON reports (colony_id) WHERE colony_id IS NOT NULL;
-- The tombstone expiry.
CREATE INDEX reports_by_reduced_at ON reports (reduced_at) WHERE reduced_at IS NOT NULL;

-- One row per attachment the report declared; uploaded_at is set when its bytes land in blob
-- storage under blob_key. Rows go when the report is pruned or expires.
CREATE TABLE attachments (
    report_id TEXT NOT NULL REFERENCES reports (id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('screenshot', 'logs', 'recording', 'file')),
    mime TEXT NOT NULL,
    bytes INTEGER NOT NULL CHECK (bytes BETWEEN 0 AND 20971520),
    annotated INTEGER NOT NULL CHECK (annotated IN (0, 1)),
    blob_key TEXT NOT NULL,
    uploaded_at TEXT,
    PRIMARY KEY (report_id, id)
) STRICT;
