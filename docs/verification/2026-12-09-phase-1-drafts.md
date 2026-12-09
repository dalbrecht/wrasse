# Phase 1 Task 1.4 drafts and the recorder — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 1.4), spec "Core" items 1 to 3
- **Commit verified:** `9d5baff`

## Summary

`wrasse-core::draft` adds a `Recorder` that owns one app's log buffer, breadcrumb trail and open
drafts. `begin_report` takes a `Trigger` (shell clock time, shell-minted ULID, platform, state
snapshot and feature flags), validates the id and time, and freezes the logs, breadcrumbs and
state before the form opens. `attach` adds up to 9 user attachments of at most 20 MB each and rejects the `logs` kind, which only the recorder adds.
`submit` adds the form, redacts every free-text field and the log text with the config's
`Redactor`, adds the logs as a `text/plain; charset=utf-8` attachment, validates the finished
`FeedbackReport` and returns a `Submission` for the upload queue. A draft that fails validation
stays open so the tester can fix the named field. The core keeps no global state.

## Tests run

Linux container, Rust 1.99.0.

| Suite | Command | Result |
|-------|---------|--------|
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; wrasse-core 1287 of 1287 lines (100%); deny and audit ok |
| Golden | `make ci-golden` | 12 passed, including the trigger-to-submission trace in `conformance/drafts/` |
| Dependency age | `make ci-deps` | 0 added versions |
| Standards | `make ci-standards` | 20 pass, 1 warn, 0 fail |

## Not verified

- Screenshot capture, markup and the form itself are shell work (Phase 2 onward); the trace
  uses attachment references, not real image bytes.
- The upload queue that takes a `Submission` is Task 1.5.
- No other binding replays `conformance/drafts/` yet (Phase 2).
