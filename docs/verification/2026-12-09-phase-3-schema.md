# Phase 3 Task 3.1 initial server schema — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.1), spec sections
  Server, Storage and Retention, ADR 0002 (one server behind ports), ADR 0003 (prune on reduce)
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- `migrations/0001_init.sql` creates `testers`, `colonies`, `reports` and `attachments` as
  STRICT tables, so a wrong type fails the write instead of being coerced. D1 and the later
  self-hosted SQLite run the same file; it holds no `BEGIN`, `COMMIT` or `PRAGMA`, because
  the migration runner owns the transaction and D1 always enforces foreign keys.
- The schema itself refuses what the server must never store:
  - a status outside the status machine, a severity or channel outside its enum;
  - a second report with the same id (a device retry);
  - a token that is not a lowercase hex SHA-256, or a hash used twice;
  - an attachment over 20 MB or of an unknown type;
  - a reduced report (`filed`, `noted`, `dismissed`) that still holds its note, payload,
    route, device fields or triage note, and a `reduced_at` that disagrees with the status.
    The tombstone keeps id, app, tester, status, kind, severity, build, colony, issue link and
    timestamps.
  - a note over 4,000 characters, a payload over 64 KB.
- The spec names no indexes, so they follow the lookups the server makes: list pages in
  `(received_at, id)` cursor order by status, app and status, or all; the per-tester rate
  limit; the token lookup; a colony's reports; and the uploading and tombstone expiries.
- `crates/wrasse-server/tests/migrations.rs` (19 tests) applies every migration in order to an
  in-memory SQLite with foreign keys on, writes the rows above and checks each is refused, and
  reads `EXPLAIN QUERY PLAN` for each lookup: the named index is used and no temporary sort
  is needed. It also checks the files are numbered from `0001_` in sequence.
- `rusqlite` 0.43.0 (bundled SQLite) is a dev-dependency of `wrasse-server` only. `hashlink`
  is pinned to 0.12.2 because 0.12.3 is younger than the 72-hour dependency age gate.

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server --test migrations` before the migration existed | 18 of 19 failed (red) |
| The same after adding `0001_init.sql` | 19 passed |
| `make ci-rs` (fmt, clippy `-D warnings`, tests, coverage, deny, audit) | passed; the one audit warning (`basic-toml` unmaintained) is the existing allowed one |
| `make ci-deps DEP_AGE_BASE=origin/main` | 9 added versions, all at least 72 h old |

## Not verified

- The file has not been applied to Cloudflare D1, locally or remotely. D1's SQLite version
  can differ from the bundled one; `wrangler dev` with local D1 runs in Task 3.4.
- The query plans are SQLite's for an almost empty table. With real row counts and
  `ANALYZE` statistics the planner could choose differently; Task 3.4's contract suite and
  real traffic are where that would show.
- No migration runner exists yet for the self-hosted host; wrangler's `d1 migrations` is the
  only runner planned so far.
