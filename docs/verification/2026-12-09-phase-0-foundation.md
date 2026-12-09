# Phase 0 foundation — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Tasks 0.2–0.6), ADR 0006
- **Commit verified:** `c55292c`

## Summary

Phase 0 adds the Cargo and pnpm workspaces, the UIJig setup over a pinned reef-ui, the Makefile
lanes with matching CI jobs and routing, and the release and security automation. `make ci`
passed locally on Linux. The macOS, Android and Windows lanes have nothing to build yet and say
so when they run. The residual risk is that the CI workflows have not run on GitHub yet.

## Tests run

All run locally in a Linux container, Rust 1.99.0, Node 22.23.5, pnpm 9.15.9, Go 1.27.4.

| Suite | Command | Result |
|-------|---------|--------|
| Full gate | `make ci` (with `UIJIG_BASE_REF=HEAD`) | exit 0 |
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; 4 tests passed (2 unit, 2 binary); `cargo deny` advisories, bans, licenses and sources ok; `cargo audit` no vulnerabilities |
| Web packages | `make ci-js` | eslint (0 warnings) and prettier clean; `tsc -b` built; `pnpm audit --audit-level=high` passed (2 moderate advisories in dev tooling); 1 vitest test passed |
| UIJig | `make ci-ui` | reef-ui `254d15f` fetched; Airframe, Starboard and Gantry fmt, generate and lint: 0 errors; `gantry sweep --gate airframe`: 0 findings over 923 items |
| Repository | `make test-repo` | 9 passed (3 routing, 6 dependency-age checker) (every tracked file routed; every lane has a make target, a CI job and a place in `make ci`) |
| Dependency age | `make ci-deps` | 183 added versions (npm and crates.io) all at least 72 h old; checker unit tests: 6 passed |
| Standards | `make lint-standards`, `make spdx` | 20 pass, 1 warn (no `Package.swift` yet), 0 fail; SPDX headers present |

**Total:** 14 tests run, 14 passed, 0 failed, 0 skipped.

## Coverage per module

| Module | Lines | Target | Notes |
|--------|-------|--------|-------|
| `wrasse-cli` | 100% (30/30) | 95% | — |
| `wrasse-core`, `wrasse-server` | no executable lines | 100% | Empty crates; `scripts/coverage.sh` reports this instead of passing silently. The floor applies from Phase 1. |
| other crates | no executable lines | 95% | Empty crates. |
| `@wrasse/web` | 100% (1/1) | 95% | — |

## Manually verified

- `git ls-files` against the routing table caught a committed `dist/.tsbuildinfo`; `dist/` is
  now ignored and the repository test holds that every tracked file has a lane.
- `make ci-apple ci-android ci-windows ci-golden` each print `skipped, <path> does not exist yet
  (<plan task>)`, so a skipped lane is visible in the log.

## What was NOT verified

- **The dep-age override path** (label, approval comment, body block), the merge-time follow-up
  workflow and the nightly audit were adapted from the coding-standards reference and have not
  run. `DEP_AGE_APPROVERS` is not set yet, so no override can be honored until it is.
- **Swift and Gradle lockfiles** are not age-checked yet; the checker reads `pnpm-lock.yaml` and
  `Cargo.lock`. Pinned GitHub Actions SHAs are not age-checked.

- **The GitHub Actions workflows** (`ci.yml`, `release-please.yml`, `trufflehog.yml`) have not run
  on GitHub. The PR's own checks are the first run. The `macos-15` and `windows-latest` jobs only
  print their skip line until their packages land.
- **Path routing in CI**: `dorny/paths-filter` reading `.github/ci/routing.yml` was not run here.
  The repository test checks the table's coverage, not the action.
- **release-please**: no release PR was simulated (Monti's `test-release.sh` was not ported).
  The first push to `main` is the first run.
- **Apple, Android and Windows Rust targets**: no cross-compile was attempted. The toolchain file
  installs only `wasm32-unknown-unknown`, and the platform lanes add their own targets in Phase 2.
- **`wrasse-wasm` and `wrasse-worker` for wasm32**: built only for the host target.
- **`gantry lint` history rules** ran against `HEAD`, since `origin/main` has no gantry project yet.

## Residual risk

- A workflow syntax or permission error shows up as a failed or missing check on the PR. Fix it
  in this PR before merging.
- Moving the reef-ui pin can change Wrasse's emitted tokens. `make ci-ui` drift-gates the outputs,
  and `airframe extends diff` shows what changed.
