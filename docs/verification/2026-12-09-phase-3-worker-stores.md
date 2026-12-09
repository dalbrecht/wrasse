# Phase 3 Task 3.4 part 2: Worker D1 and R2 adapters — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.4), ADR 0010,
  ADR 0011, `docs/verification/2026-12-09-phase-3-sql-store.md`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`wrasse-worker` links `worker` 0.9.0 (workers-rs), for the wasm build only.** Native builds
  compile only `values`, so `make ci-rs` and coverage run without the Workers runtime.
- **D1 adapter (`d1`).** It implements `SqlDatabase` for the `DB` binding, so the Worker's
  `MetaStore` is `SqlMetaStore<D1Sql>`. Parameters bind as JavaScript null, numbers or
  strings. Rows come back with whole-number floats made integers again. `execute_batch` is one
  `D1Database::batch`, which D1 runs as a transaction.
- **R2 adapter (`r2`).** It implements `BlobStore` for the `BLOBS` binding. The MIME type is
  the object's content type. Deletes go 1000 keys per call, R2's limit.
- **Contract under `wrangler dev`.** The `contract` feature adds `POST /__contract`, which
  runs `check_meta_store` and `check_blob_store` against the bound D1 and R2.
  `crates/wrasse-worker/tests/worker.test.mjs` does the following:
  - applies `migrations/` to a fresh local D1;
  - starts `wrangler dev` 4.171.0 and runs the contract;
  - checks that a second run fails, which proves the first run wrote to D1;
  - checks `/health` and the JSON 404.
- **CI.** The Web packages lane (`make ci-js`) runs the Worker's clippy for wasm32 with and
  without `contract`, then builds and runs these tests. Routing now sends `crates/wrasse-server`,
  `crates/wrasse-worker` and `migrations/` to that lane. The CI job installs `worker-build`
  0.9.0.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-js` | passes; the 4 Worker tests pass, the contract included |
| `make ci-rs` | passes; workspace 6038 of 6050 lines, `wrasse-server` 100%; `cargo deny` licenses ok |
| `make ci-standards` | passes |
| `make ci-deps DEP_AGE_BASE=origin/main` | 173 added versions, all at least 72 h old |

## Not verified

- **Real Cloudflare.** Everything ran against wrangler's local D1 and R2 (Miniflare). The
  deployment comes with Task 3.5.
- **Adapter code under native coverage.** `d1`, `r2` and `entry` only run in wasm. The contract
  run under `wrangler dev` is their test, and no coverage number is measured for them.
- **`cargo audit` warnings.** It now reports `chrono` as unmaintained (RUSTSEC-2026-0543),
  pulled in by `worker`, as an allowed warning beside the existing `basic-toml` one. No fixed
  version exists.
- **Downloads during the build.** `worker-build` downloads wasm-opt and esbuild at build time,
  at versions it pins itself.
- **What isn't in this PR.** The API routes, tester and admin auth, the Cron Trigger and the
  wasm size check are part 3.
