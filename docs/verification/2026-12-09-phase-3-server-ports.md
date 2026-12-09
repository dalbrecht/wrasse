# Phase 3 Task 3.2 part 1: server ports, errors and status machine — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.2), ADR 0002,
  ADR 0003, ADR 0010
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

This is the first of four PRs for Task 3.2. It adds the server's domain layer, which the
handlers in the next three PRs are written against.

- `status`: the status machine. An admin may move a report from `new` to `triaged`, `noted`
  or `dismissed`, and from `triaged` to `filed`, `noted` or `dismissed`. Nothing else is an
  admin move; `uploading` to `new` happens only when the last attachment arrives.
- `error`: `ServerError`, with an HTTP status, a stable code, the `field` at fault and
  `Retry-After` seconds. Its body is `{ "error": { "code", "message", "field"? } }`. A store
  failure's cause stays out of the body and stays in `Display` for the host's log.
- `model`: `ReportRecord`, `ReportContents` and `AttachmentRecord`, which mirror the
  migration. A report's prunable fields sit in one `Option<ReportContents>`, so a tombstone
  cannot keep some of them. `blob_key` builds the spec's key, and the extension comes from a
  fixed MIME list (`bin` otherwise), so no tester-chosen text enters a key.
- `ports`: `MetaStore` and `BlobStore` as async traits without a `Send` bound (ADR 0010),
  and a synchronous `Clock`.
- `memory`: in-memory stores and a fixed clock. Each store can be set to fail every call.
  `block_on` polls a ready future.

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server` | 21 unit tests and 19 migration tests pass |
| `cargo check -p wrasse-server --target wasm32-unknown-unknown` | builds, which the Worker host needs |
| `make ci-rs` | passes; `wrasse-server` 577 of 577 lines covered (floor 100%), workspace 3010 of 3021 |

## Not verified

- No host implements the ports yet. The D1 and R2 adapters, and whether their futures fit
  these signatures in practice, come in Task 3.4.
- The `Send`-free ports have not been tried on tokio; the self-hosted host comes later
  (ADR 0010 names the options).
