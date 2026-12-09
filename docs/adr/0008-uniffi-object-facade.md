# ADR 0008: A UniFFI object facade, bindings generated from source

- **Status:** Accepted
- **Date:** 2026-12-09
- **Related:** ADR 0001, ADR 0007, `docs/specs/2026-12-08-wrasse-design.md` (Core),
  `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 2.2), `arch-07` (drift gate)
- **Supersedes:** —
- **Extends:** ADR 0001

## Context

The Swift and Kotlin shells reach the core through `wrasse-ffi`, a UniFFI facade. The spec
sketches the facade as free functions (`init`, `log_line`, `submit`, ...) over hidden global
state, but the core has none (shared-core tenet T3) and the standards forbid singleton state.
Uploads block on the network (ADR 0007), while `log_line` is called from every thread of the
host app. UniFFI itself is MPL-2.0, and `deny.toml` allowed no copyleft at all. The generated
Swift and Kotlin are committed and must not drift from the Rust they call.

## Decision

- Export one object, `Wrasse`, built from the config JSON. It owns the recorder (logs,
  breadcrumbs, drafts), the `FileQueueStore` and the `HttpTransport`, each behind its own lock.
  A flush holds only the transport's lock across the network and takes the store's lock per
  store call, so a slow server never stalls `log_line`, `begin_report` or `submit`, and two
  flushes never run at once. `submit` closes the draft only after the report is stored, so a
  storage failure leaves it open to retry (`Recorder::prepare`). The spec's functions are its
  methods; `init` is its constructor.
- Pass records, enums and strings. The trigger stays JSON (`Trigger`, the same shape the
  golden vectors use), because its platform and state fields are open-ended. Errors cross as
  `WrasseError { Config | Draft | Queue }` carrying the core's stable `code` and a `reason`
  that says what to do next. (`reason`, not `message`: Kotlin's `Throwable` has one.)
- Generate the bindings with the pinned `uniffi-bindgen` binary in `wrasse-ffi`, from the Rust
  sources (`src:wrasse-ffi`) and unformatted. Every host then emits the same bytes, so one
  generation is the artifact for both platforms, a warm `target/` cannot mask drift (nothing
  is read from a built library), and no formatter version enters the diff.
- `make check-bindings` is the drift gate. It runs first in the `apple` and `android` lanes,
  and a failure triggers the auto-fix: with the `regen` label the lane pushes the regenerated
  binding to the PR branch, otherwise it uploads a staged `git diff --binary` patch and prints
  the `gh run download ... && git apply regen.patch` command.
- Allow MPL-2.0 for the `uniffi*` crates only, as per-crate exceptions in `deny.toml`. It is
  file-level copyleft: it covers UniFFI's own files and leaves Wrasse MIT OR Apache-2.0.

## Consequences

- A shell holds one `Wrasse` per app and passes it around; there is no global to reset in
  tests, and two instances over different queue directories are independent.
- **Gives up:** the spec's exact free-function API. Shells call methods on an object instead.
- **Gives up:** compile-time checking of the trigger's shape in Swift and Kotlin: a malformed
  trigger is a runtime `Draft` error with code `invalid_trigger`.
- **Gives up:** the absolute no-copyleft rule. Any change to UniFFI's own files would have to
  be published under MPL-2.0; Wrasse does not patch them.
- **Gives up:** formatted bindings. The generated files are excluded from swift-format, ktlint
  and detekt and are checked by the drift gate instead.
- The Swift package links the XCFramework from `make xcframework` when it exists, and
  otherwise the host's `target/debug/libwrasse_ffi.a` for a quick local loop. The Kotlin tests
  load the host `libwrasse_ffi` through JNA on the JVM; the AAR (`make aar`) is a separate
  Gradle build in `platforms/android/aar`, so the JVM build never needs the Android SDK.
