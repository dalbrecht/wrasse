# Phase 1 Task 1.6 WrasseConfig — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 1.6), spec "Core" and "Configuration"
- **Commit verified:** `cdf0aba`

## Summary

`wrasse-core::config` parses a `WrasseConfig` (endpoint, app info, optional tester token, queue
directory, app redaction rules and report kinds) from JSON with unknown fields rejected, and
`activate` validates it into an `ActiveConfig` that holds the compiled `Redactor`. The endpoint
must be `https`, or `http` on a loopback host, with a well-formed host name or IP literal, an optional port from 1 to 65535, and no credentials, query or fragment. A tester
token is 16 to 512 printable characters. Kinds default to bug, idea, ux and question; at most 20,
each a unique slug. Errors are typed (`Malformed`, `Invalid`, `App`, `Redaction`) and name the
field and the fix.

## Tests run

Linux container, Rust 1.99.0.

| Suite | Command | Result |
|-------|---------|--------|
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; wrasse-core 1009 of 1009 lines (100%); deny and audit ok |
| Golden | `make ci-golden` | 11 passed, including 5 valid and 28 invalid configs in `conformance/config/` |
| Dependency age | `make ci-deps` | 0 added versions |
| Standards | `make ci-standards` | 20 pass, 1 warn, 0 fail |

## Not verified

- Loading the config from a file, bundle or platform settings is a shell concern (Phase 2 onward).
- The queue directory is checked only for being non-empty; whether it exists or is writable is
  checked by the shell's queue store.
- No other binding replays `conformance/config/` yet (Phase 2).
