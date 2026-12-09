# Phase 3 Task 3.3: store contract suite — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.3), ADR 0002,
  ADR 0010, `migrations/0001_init.sql`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`wrasse_server::contract`.** `check_meta_store` and `check_blob_store` run every behaviour
  the handlers rely on against an empty store and return the first broken check by name, with
  what the store did instead (`ContractFailure`). A store call that fails ends the run as
  `"every store call succeeds"`.
- **What `check_meta_store` holds a store to.**
  - Testers: duplicate ids and token hashes refused; lookup by hash and id; replace.
  - Reports: insert once (`AlreadyExists` after), exact round trip, attachment rows in id
    order, `mark_uploaded`, `replace_report`, `delete_attachments` keeping the report.
  - Conditional writes: `replace_report_if_current` refuses a stale write and never writes
    over a tombstone; `delete_report_if_current` refuses a stale delete and takes the
    attachment rows with the report.
  - Queries: `list_reports` order (`received_at`, then id), limit, `since`, cursor and each
    filter; `report_times_since`; `reports_received_before` and `tombstones_reduced_before`
    order and limit.
  - Colonies: duplicate id refused, listing per app and overall oldest first, replace, and
    `link_colony_issue` keeping the first link and setting the update time.
- **What `check_blob_store` holds a store to.** Missing keys read as none; bytes and MIME type
  round-trip; `put` replaces; `delete` removes only the keys named, skips missing keys and
  accepts an empty list.
- **SQL-ready records.** Every record the suite writes meets the schema's checks (tombstones
  have no contents, token hashes are 64 hex characters, testers exist before their reports)
  and uses millisecond timestamps, so the D1 store in Task 3.4 can run it unchanged.

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server` | 109 unit tests, 19 migration tests and the module's doctest pass; the in-memory stores pass both suites |
| `make ci-rs` | passes; `wrasse-server` 3095 of 3095 lines (floor 100%) |

## Not verified

- No other store runs the suite yet: D1 and R2 run it in Task 3.4 under `wrangler dev`.
- The suite checks one request at a time. It cannot show that a store's conditional writes
  are atomic under concurrent requests; for SQL stores that rests on each being a single
  `UPDATE` or `DELETE` statement, as the port docs say.
- A store that breaks a check after an earlier failure is not reported: only the first
  broken check is returned.
