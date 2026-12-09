# Phase 3 Task 3.4 part 1: SQL MetaStore — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.4), ADR 0011,
  `migrations/0001_init.sql`, `docs/verification/2026-12-09-phase-3-store-contract.md`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`wrasse_server::sql`.** `SqlMetaStore<D>` implements every `MetaStore` method in SQL
  over the `SqlDatabase` port (`query`, `execute`, atomic `execute_batch`). D1 and a
  self-hosted SQLite will each implement only the port (ADR 0011).
- **Stored forms.** Timestamps are stored as RFC 3339 UTC with three fractional digits, so
  text order is time order. Enums are stored as their wire names (`play-internal`,
  `annoying`). Booleans are stored as 0 or 1.
- **Conditional writes are single statements.** `replace_report_if_current` and
  `link_colony_issue` are one `UPDATE` each, and `delete_report_if_current` is one `DELETE`.
  Each puts its condition in the `WHERE` clause. Attachment rows go by `ON DELETE CASCADE`.
- **Insert.** A report and its attachment rows go in one batch. A retry that finds the id
  already stored gets `AlreadyExists`, and so does a retry that loses a race to its first
  attempt. When any row is refused, nothing is stored.
- **Corrupt rows.** A row that does not decode is reported as a store failure naming the
  value: a bad time, a wrong type, or a payload without its device fields. It is never
  returned half-read.

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server --lib sql` | 8 tests pass; the contract suite passes on SQLite in memory with `migrations/0001_init.sql` applied and foreign keys on |
| `make ci-rs` | passes; `wrasse-server` 3540 of 3540 lines (floor 100%) |

## Not verified

- D1 itself: the D1 adapter and its contract run under `wrangler dev` come in part 2. Local
  D1 is SQLite, but the D1 API's number handling (integers as JavaScript numbers) is untested
  until then.
- Concurrency: the tests run one call at a time. The race on insert is simulated by
  inserting the row just before the batch runs.
- Query plans for the store's own SQL. Task 3.1's migration tests check the plans of the
  same lookups, written by hand.
