# Phase 1 Task 1.5 upload queue policy — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 1.5), spec "Core" item 5 and "Offline queue"
- **Commit verified:** `5498d70`

## Summary

`wrasse-core::queue` is the offline upload queue's policy as a state machine over two ports:
`QueueStore` (entries, attachment bytes and the queue-wide cooldown) and `Transport` (the ingest API). `enqueue` stores
a `Submission`, ignores a duplicate report id, and drops the oldest entries past 50 reports or
100 MB. `flush` sends due entries oldest first in two resumable steps (create the report, then
one upload per attachment), recording which steps finished. Failures back off 30 s, 1 m, 2 m,
5 m, 15 m, 30 m, then hourly, and a `Retry-After` is honoured up to 6 hours. When the server
is unavailable or rate-limiting, the store keeps a queue-wide cooldown until the failed
entry's next retry time, and every flush before then sends nothing, including reports queued
after the failure. A rejected report is dropped with the server's reason; an
entry whose attachment the store can no longer read is retried on its own schedule without
holding up the entries behind it. `MemoryQueueStore` is the
in-memory store for tests. The module touches neither disk nor network.

## Tests run

Linux container, Rust 1.99.0.

| Suite | Command | Result |
|-------|---------|--------|
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; wrasse-core 1648 of 1648 lines (100%); deny and audit ok |
| Golden | `make ci-golden` | 13 passed, including 10 queue traces in `conformance/queue/` replayed against a scripted transport |
| Dependency age | `make ci-deps` | 0 added versions |
| Standards | `make ci-standards` | 20 pass, 1 warn, 0 fail |

## Not verified

- No real store or transport exists yet: the file-backed store and HTTP transport arrive with
  `wrasse-runtime`, and the web store with the web package (later phases).
- Wall-clock behaviour (timers, waking the app to flush) is the shell's job.
- No other binding replays `conformance/queue/` yet (Phase 2).
