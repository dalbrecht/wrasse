# Phase 1 Task 1.3 log and breadcrumb buffers — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 1.3), spec "Core" item 2
- **Commit verified:** `0a9fc9b`

## Summary

`wrasse-core::buffers` adds a `LogBuffer` that keeps the newest 500 lines and 256 KB of message
bytes (the oldest evicted first, a single line over the byte cap truncated on a character
boundary), and a `Breadcrumbs` trail of the newest 20 routes that skips empty routes and
repeats of the current one and truncates a route at 256 characters. `render_lines` gives the
plain-text log attachment (`LEVEL message`, one per line).

## Tests run

Linux container, Rust 1.99.0.

| Suite | Command | Result |
|-------|---------|--------|
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; wrasse-core 845 of 845 lines (100%); deny and audit ok |
| Golden | `make ci-golden` | 9 passed, including 4 log cases and 3 breadcrumb cases in `conformance/buffers/` |
| Dependency age | `make ci-deps` | 0 added versions |
| Standards | `make ci-standards` | 20 pass, 1 warn, 0 fail |

## Not verified

- Nothing calls the buffers yet: the recorder that freezes them into a draft is Task 1.4.
- Log lines are stored as given; redaction runs when the draft is submitted (Task 1.4).
- No other binding replays `conformance/buffers/` yet (Phase 2).
