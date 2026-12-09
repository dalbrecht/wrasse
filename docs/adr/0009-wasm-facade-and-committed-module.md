# ADR 0009: A wasm recorder facade and a committed, reproducible module

- **Status:** Accepted
- **Date:** 2026-12-09
- **Related:** ADR 0001, ADR 0008, issue #22, `docs/plans/2026-12-08-wrasse-implementation-plan.md`
  (Task 2.4), `arch-07` (generated artifacts are committed and drift-gated)
- **Supersedes:** —
- **Extends:** ADR 0008

## Context

The web package reaches the core through `wrasse-wasm`. The native facade (ADR 0008) owns the
recorder, the queue store and the transport, but its ports are synchronous, and a browser's
IndexedDB and `fetch` only answer asynchronously. The plan names wasm-pack with
`--remove-producers-section` and path remapping, so the committed module is the same from any
host; wasm-pack cannot pass that flag to wasm-bindgen. The shared-core profile wants the built
module committed and checked against a cold build.

## Decision

- Export a `Wrasse` class that owns only the recorder: `screenChanged`, `logLine`,
  `beginReport`, `attach`, `discard`, `openDrafts`, and `prepare`, which returns the redacted,
  validated report and its attachments and leaves the draft open until the web package has
  stored them. The queue stays out until issue #22 gives the web shell the core's policy.
- Keep the logic in `facade.rs`, plain Rust tested natively, and compile `wasm.rs` for
  `wasm32` only. It maps errors to an `Error` named `WrasseError` with the core's `kind`,
  `code` and `field`. String enums (`"info"`, `"screenshot"`) replace UniFFI's enums.
- Build with `cargo` and the wasm-bindgen CLI directly (`scripts/build-wasm.sh`), not
  wasm-pack: the `wasm-release` profile (one codegen unit, fat LTO), `--remap-path-prefix` for
  the checkout and Cargo's home, `--remove-producers-section` and `--remove-name-section`, and
  no wasm-opt. The CLI version must equal the `wasm-bindgen` crate in `Cargo.lock`.
- Commit the output in `packages/web/wasm`. `make check-wasm` rebuilds it in a fresh target
  directory and fails on any difference; it runs first in `make ci-js`.

## Consequences

- The web package can record and prepare reports today, and its tests load the real module.
- **Gives up:** wasm-pack's conveniences (its `package.json`, `wasm-opt`, test runner). The
  web package already has its own manifest and vitest; the module is about 1.2 MB unoptimized.
- **Gives up:** queueing on the web until issue #22. Phase 8 cannot upload before it lands.
- **Gives up:** typed enums in TypeScript. A bad level or attachment type is a runtime
  `WrasseError` (`invalid_level`, `invalid_attachment_type`).
- **Gives up:** function names in wasm stack traces (the name section is removed).
- Every `ci-js` run is a cold wasm build (about half a minute) plus installing the pinned CLI.
