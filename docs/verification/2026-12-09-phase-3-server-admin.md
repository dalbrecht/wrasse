# Phase 3 Task 3.2 part 3: admin report routes and reduce-and-prune — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.2), spec
  sections Server and Retention, ADR 0003, ADR 0010
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

This is the third of four PRs for Task 3.2.

- **`AdminAuth` and `StaticTokenAuth`.** `AdminAuth` is the spec's port. `StaticTokenAuth` is
  the `token` scheme: it keeps only the token's SHA-256 and compares hashes in constant time.
  Cloudflare Access, OIDC and Tailscale schemes belong to the hosts.
- **`list_reports` (`GET /v1/reports`).**
  - Filters: `status`, `app`, `kind`, `build` and `since`.
  - Pages are read in `(received_at, id)` order, through an opaque `cursor`, with a `limit`
    from 1 to 100 (50 by default).
  - A malformed parameter is refused with its name.
  - Payloads are left out of list pages.
- **`get_report` (`GET /v1/reports/{id}`).** Returns the report with its payload and its
  attachments' metadata. A tombstone shows `"contents": null`.
- **`get_attachment` (`GET /v1/reports/{id}/attachments/{att_id}`).** Serves the bytes with
  the declared MIME type. **The spec named `/v1/attachments/{att_id}`, but attachment ids
  (`att_1`) are unique only within a report, so the route now names both; the spec row is
  amended.**
- **`patch_report` (`PATCH /v1/reports/{id}`).**
  - Sets `status`, `colony_id` (a colony of the same app), `issue_url` (http or https, at most
    2,048 characters) and `triage_note` (at most 4,000 characters). Unknown fields are
    refused.
  - `filed` needs an issue link.
  - A move to `filed`, `noted` or `dismissed` reduces the report: it becomes a tombstone
    first (`contents` cleared, `reduced_at` set), which claims the reduction, then its blobs
    are deleted, then its attachment rows. A patch that loses a race deletes nothing.
  - Filing gives the report's colony the issue link if the colony has none yet.
  - A tombstone refuses every change with `409 reduced`.
- **`ServerError::Reduced`** is new (409).
- **Lost-update guard (Codex review on PR #28).** `patch_report` writes through the new
  `MetaStore::replace_report_if_current`, which overwrites the row only while it is unreduced
  and its `updated_at` is the one the request read. A patch built on a stale read answers
  `409 reduced` when another request reduced the report meanwhile (so a stale write can never
  bring a tombstone's contents back), `409 conflict` (`ServerError::Conflict`, new) when it
  was otherwise changed, or `404` when it is gone. `MemoryMetaStore::script_report_reads`
  simulates the race in tests. Every write moves `updated_at` on by at least a millisecond
  (`model::next_updated_at`), so the guard holds even when the clock has not moved.
- **Uploads use the same guard (Codex review on PR #28).** `put_attachment`'s move to `new`
  now goes through `replace_report_if_current` too, so an upload that read the report before
  another request completed, reduced or deleted it answers with the current status (or `404`)
  instead of writing its old snapshot back over a tombstone.
- **Colony link first (Codex review on PR #28).** Filing links the colony before the report
  becomes a tombstone, so a store failure there can be retried rather than leaving the colony
  without the issue for good. The link goes through the new
  `MetaStore::link_colony_issue`, which sets it only while the colony has none, so two
  reports filed into one colony at once keep the first link.
- **Prune after the claim (Codex review on PR #28).** If deleting blobs or rows fails after
  the tombstone is written, the attachment rows stay as the record of what is left, and any
  later patch of the report finishes the prune before it answers `409 reduced`.
- **Store additions.** `MetaStore` gains `list_reports` and colony reads and writes, and
  `model` gains `ColonyRecord` and `ReportQuery`.
- **Tests.** The handler tests share `src/fixture.rs` (test-only).

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server` | 87 unit tests and 19 migration tests pass |
| coverage | `make ci-rs` passes; `wrasse-server` 1832 of 1832 lines |
| A blob delete that fails during a reduce | the report is already a tombstone; repeating the patch deletes the blobs and rows and answers `409 reduced` |

## Not verified

- Reducing takes three store calls (tombstone write, blob delete, attachment-row delete),
  with no transaction across the blob store and D1. A failure after the tombstone write
  leaves blobs and rows until the next patch of that report; nothing else sweeps them yet
  (the expiries in part 4 should).
- Nothing here filters by the admin's identity; every admin sees every app.
