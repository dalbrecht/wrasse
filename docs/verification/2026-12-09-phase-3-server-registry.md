# Phase 3 Task 3.2 part 4: colonies, testers and expiries — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.2), spec
  sections Server, Retention and Configuration, ADR 0003
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

This is the last of four PRs for Task 3.2, which it completes.

- **`registry`.**
  - `list_colonies` (`GET /v1/colonies`) lists colonies, optionally for one app.
  - `create_colony` (`POST /v1/colonies`) takes `{ app_id, title }`; the title is trimmed
    and must be 1 to 200 characters.
  - `enrol_tester` (`POST /v1/testers`) takes `{ app_id, name }`. It returns the token once
    and stores only its SHA-256. A test shows the token then authenticates.
  - `revoke_tester` (`DELETE /v1/testers/{id}`) keeps the row and the first revocation time.
  - Unknown body fields and apps the server does not accept are refused.
- **`IdSource` port.** New ids and tokens come from the host. The doc requires a
  cryptographically secure source and at least 256 bits per token. `SequentialIds` is the
  predictable test implementation.
- **`expiry::expire`.** It deletes reports stuck `uploading` past `uploading_hours` (24 by
  default), `new` and `triaged` reports past `unreduced_days` (30), and tombstones past
  `tombstone_days` (30).
  - Each report is claimed before anything is deleted (Codex review on PR #29): an open
    report becomes a `dismissed` tombstone through `replace_report_if_current`, so one an
    upload completed or an admin changed after the query is left alone. Then its blobs go,
    then the row with its attachment rows through the new conditional
    `MetaStore::delete_report_if_current` (which replaces `delete_report`). A blob failure
    leaves the tombstone and its rows as the record of what is left.
  - An upload whose blob lands after a reduce or an expiry claimed its report (Codex review
    on PR #29) reads the report again after marking the attachment, finds it reduced or
    gone, deletes its own blob and answers `410` or `404`, so no blob outlives its row.
  - It deletes at most `batch` reports per kind each run and says when there is more.
  - A window longer than the time range keeps everything instead of overflowing.
- **`Retention`** joins `ServerConfig`.
- **Store additions.** `MetaStore` gains the expiry queries, colony listing and tester
  read and replace.

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server` | 106 unit tests and 19 migration tests pass |
| `make ci-rs` | passes; `wrasse-server` 2509 of 2509 lines (floor 100%) |
| Expiry edges | a report exactly 24 h old stays and one second later goes; a failed blob delete keeps the report for the next run |

## Not verified

- The "warn 7 days before" for unreduced reports is the CLI's (`wrasse pull`, Phase 9) and
  is not here.
- No host runs `expire` on a timer yet; the Cron Trigger and its batch size come in
  Task 3.4.
- Expiry deletes a report's blobs through its attachment rows, so it also sweeps blobs that
  an interrupted prune (part 3) left behind a tombstone. A report whose blobs could not be
  deleted is retried only once its tombstone expires (30 days), unless a patch prunes it
  first.
- `has_more` counts deletions, so a run that skipped reports which changed after its query
  can say there is no more when its query was full; the next scheduled run picks them up.
