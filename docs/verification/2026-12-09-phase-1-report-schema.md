# Phase 1 Task 1.1 report schema — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 1.1), spec "Report schema (v1)"
- **Commit verified:** the PR's head commit (gate run on the working tree over `06c17ef`)

## Summary

`wrasse-core` gains the schema 1 `FeedbackReport` types, the field limits, typed validation
errors with stable codes, and a JSON Schema generated from the types. 34 golden vectors under
`conformance/reports/` (4 valid, 30 invalid, each naming its expected error code and field) are
replayed by `crates/wrasse-core/tests/golden.rs`, which also fails when the committed schema
drifts from the types (`make gen-schema` rewrites it). `make ci` passed except the
dependency-age lane, which flags `serde_json@1.0.157` (see below).

## Tests run

Linux container, Rust 1.99.0, Node 22, pnpm 10.34.9, Go 1.27.4.

| Suite | Command | Result |
|-------|---------|--------|
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; 14 tests passed (6 report unit, 3 golden, 1 doctest, 4 CLI); coverage: wrasse-core 304 of 304 lines (100%), workspace 334 of 334; `cargo deny` ok; `cargo audit` no vulnerabilities |
| Golden | `make ci-golden` | 3 passed: every valid vector round-trips, every invalid vector fails with its expected code and field, committed schema matches |
| Web, UIJig, standards, repository | `make ci-js ci-ui ci-standards` | unchanged from Phase 0; all passed |
| Dependency age | `make ci-deps` | **fails until 2026-12-10 03:08 UTC**: `serde_json@1.0.157` was published 2026-12-07 03:08 UTC |

## Known gaps

- `serde_json` 1.0.154 (the newest version past the 72-hour window) carries RUSTSEC-2026-0649,
  -0650 and -0659, so `cargo audit` fails on it. 1.0.157 fixes all three but is younger than
  72 hours until 2026-12-10 03:08 UTC. The PR pins 1.0.157 and its dependency-age check is
  re-run after that time rather than overridden. RUSTSEC-2026-0650 (stack overflow parsing a
  deeply nested `Value`) matters to Wrasse: `context.state` and feature flags are parsed from
  untrusted input.

## Not verified

- No other binding replays the vectors yet: UniFFI (Swift, Kotlin) and wasm arrive in Phase 2,
  and `make ci-golden` will then replay through them too.
- The JSON Schema is checked for drift only; no third-party validator runs the golden vectors
  against it, so a rule enforced in `validate()` but not expressible in the schema (for example
  "severity only on bugs", unique attachment ids, the 8 KB state limit) is enforced by the core
  alone.
- The macOS, Android and Windows lanes still have nothing to build.
