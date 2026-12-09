# Phase 2 Task 2.5 golden vectors through every binding — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 2.5), ADR 0008,
  ADR 0009, `arch-07` (conformance is golden vectors, through the FFI)
- **Commit verified:** `2da00bc` (this container, and CI run 48343603259 on every lane); the
  broken-vector check ran on `d150786` (CI run 48345717535), reverted in the next commit

## Summary

- The native facade gains `Wrasse.prepare(draft, form)`, which returns the redacted, validated
  report (`PreparedReport`: id, JSON, attachment ids and bytes) without queueing it or closing
  the draft, as the wasm facade's `prepare` already does. The bindings are regenerated.
- Three new harnesses replay `conformance/` through their binding:
  `platforms/apple/Tests/WrasseFFITests/GoldenTests.swift` (Swift Testing, as the smoke tests),
  `platforms/android/src/test/kotlin/dev/wrasse/ffi/GoldenTest.kt` (JUnit 5, kotest,
  kotlinx-serialization-json 1.7.3 for test parsing only) and
  `packages/web/tests/golden.test.ts` (vitest). Each covers what its facade exposes: every
  valid config is accepted, every invalid config fails with its `code` and `field`, and every
  draft trace ends in the same report JSON and logs attachment.
- The replay found one real difference: the wasm facade refused a `logs` attachment with
  `invalid_attachment_type`, where the core and the vector say `reserved_attachment_kind`. It
  now passes `logs` to the core. The Swift and Kotlin bindings cannot express that call at all
  (`AttachmentType` has no logs case), so their harnesses check that the vector expects the
  refusal and skip the call.
- The Kotlin test task declares `conformance/` as an input; before that, Gradle reported a
  changed vector's run as up to date and passed.
- `make golden` runs the Rust replay, then TypeScript, Kotlin and, where `swift` exists, Swift.
  A change under `conformance/` now also routes to the `apple`, `android` and `js` lanes.

## Tests run

| Suite | Where | Result |
|-------|-------|--------|
| `make golden` | Linux container | pass: Rust 13 of 13, TypeScript 3 of 3, Kotlin 3 of 3; Swift skipped here (no toolchain) |
| Changed vector (`expected.report.note` keeps `ORD-7` unredacted) | Linux container | Rust, TypeScript and Kotlin each fail on the draft trace; reverted |
| All lanes at `2da00bc` | CI run 48343603259 | pass; the Swift replay ran on macOS, 3 of 3 |
| Changed vector, all four lanes | CI run 48345717535 at `d150786` | each fails only the draft trace: Rust (`Golden vectors`, golden.rs:351), Swift (`Apple`, GoldenTests.swift:91), Kotlin (`Android`, GoldenTest) and TypeScript (`Web packages`, golden.test.ts); reverted |
| `cargo test -p wrasse-ffi`, `-p wrasse-wasm` | Linux container | pass, including the new prepare test |
| `make ci-rs` | Linux container | pass; workspace coverage 2433 of 2444 lines, `wrasse-core` 100% |
| `make ci-js` | Linux container | pass: wasm drift, lint, build, vitest 10 of 10 with 100% coverage |
| `make ci-android` (JVM part) | Linux container | ktlint, detekt and tests pass; `make aar` needs the Android SDK and runs in CI |
| `make ci-standards`, `make ci-deps` | Linux container | pass |

## Not verified

- The queue vectors (`conformance/queue/`) through Swift, Kotlin and TypeScript: the native
  facade's queue uploads over real HTTP and the web package has no queue yet (issue #22). They
  stay replayed through the Rust core only; issue #22's step API is where they can reach every
  binding.
- The buffer, redaction and report-schema vectors through the bindings: the facades expose no
  call that takes them on their own. They reach the bindings only inside the draft trace.
- Swift locally: the Swift harness compiles and runs only on the macOS runner (it did, above).
- Kotlin's `kotlinx-serialization-json` is outside the dependency-age gate, like every Gradle
  dependency (issue #18); 1.7.3 was released in September 2024.
