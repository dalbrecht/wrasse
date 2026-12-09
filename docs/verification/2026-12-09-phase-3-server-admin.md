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
  - A move to `filed`, `noted` or `dismissed` reduces the report: its blobs are deleted
    first, then it becomes a tombstone (`contents` cleared, `reduced_at` set), then its
    attachment rows are dropped.
  - Filing gives the report's colony the issue link if the colony has none yet.
  - A tombstone refuses every change with `409 reduced`.
- **`ServerError::Reduced`** is new (409).
- **Store additions.** `MetaStore` gains `list_reports` and colony reads and writes, and
  `model` gains `ColonyRecord` and `ReportQuery`.
- **Tests.** The handler tests share `src/fixture.rs` (test-only).

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server` | 78 unit tests and 19 migration tests pass |
| coverage | `make ci-rs` passes; `wrasse-server` 1731 of 1731 lines (`admin.rs` 322 of 322) |
| A blob delete that fails during a reduce | the report stays as it was (`new`, contents kept); repeating the patch finishes the reduce |

## Not verified

- Reducing takes three store calls (blob delete, tombstone write, attachment-row delete),
  with no transaction across the blob store and D1. A failure after the tombstone write
  leaves attachment rows whose blobs are gone. They are harmless, because a tombstone serves
  no attachments, and the tombstone expiry deletes them with the report (part 4).
- Nothing here filters by the admin's identity; every admin sees every app.
