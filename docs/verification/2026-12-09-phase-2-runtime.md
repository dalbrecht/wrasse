# Phase 2 Task 2.1 native runtime — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 2.1), ADR 0007, issue #16
- **Commit verified:** `032f9e8`

## Summary

`wrasse-runtime` implements the core's two ports for native builds.

- `FileQueueStore` keeps entries in `entries/{id}.json`, attachment bytes in
  `blobs/{id}/{att_id}` and the queue-wide cooldown in `halted_until`. Every file is written to
  a `.tmp` sibling, synced and renamed, and every new name's directory is synced. A new
  entry's bytes are written before the entry, and an entry's removal is synced before its
  bytes are deleted; a failed directory sync stops the write with an error. `open` sweeps `.tmp` files and blob directories with no entry. Ids that
  are not a single safe path component are refused.
- `HttpTransport` (ureq, rustls with `ring`, bundled roots) posts reports and puts attachments
  with `Authorization: Bearer <tester token>`. `200`/`201` create; `200`/`201`/`204` store an
  attachment and `410` means the report is already complete. `401`/`403` map to
  `Unauthorized`, `429` to `RateLimited` with an integer `Retry-After`, `408`, `5xx`, any
  redirect, a timeout or no connection to `Unavailable`, any other `4xx` to `Rejected` with the
  server's `{ "error": { "code", "message" } }`. Redirects are never followed and proxy
  environment variables are ignored. Timeouts: 10 s to connect, 120 s per request.

## Tests run

Linux container, Rust 1.99.0.

| Suite | Command | Result |
|-------|---------|--------|
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; workspace 2024 of 2034 lines (99.5%), wrasse-core 100%; deny and audit ok |
| Runtime | `cargo test -p wrasse-runtime` | 21 passed: 8 store integration tests (incl. crash-between-writes sweep and reopen), 8 transport tests against a local stub server, 3 unit tests, 2 doc tests |
| Golden | `make ci-golden` | 13 passed (unchanged) |
| Dependency age | `make ci-deps` | 36 added versions, all at least 72 h old |
| Standards | `make ci-standards` | 20 pass, 1 warn, 0 fail |

## Not verified

- Real TLS: every transport test runs over plain `http` on `127.0.0.1`. The HTTPS path
  (rustls, `ring`, bundled roots) is exercised only once a server exists (Phase 3) and on
  device builds.
- Durability across a real power cut: the crash test simulates the files an interrupted write
  leaves; it does not cut power between `write`, `fsync` and `rename`.
- Windows and Apple file systems: the store is tested on Linux (ext4) only.
- An HTTP-date `Retry-After` is treated as absent (the queue's own backoff applies).
- About 10 runtime lines are I/O failure branches (a failed `read_dir` entry, `fsync`,
  rename) that the tests do not force.
