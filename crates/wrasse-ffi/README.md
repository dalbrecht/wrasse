# wrasse-ffi

The UniFFI facade over `wrasse-core` and `wrasse-runtime` for the Swift and Kotlin shells
(ADR 0008). It is the only Rust a shell calls, and it never panics: every failure comes back
as a `WrasseError` with a stable `code` and a `reason` that says what to do next.

## Usage

```kotlin
val wrasse = Wrasse(configJson)                 // WrasseConfig as JSON
wrasse.screenChanged("trip/abc")
wrasse.logLine(LogLevel.INFO, "loaded trip abc")
val draft = wrasse.beginReport(triggerJson)     // freezes logs, breadcrumbs and state
wrasse.attach(draft, AttachmentType.SCREENSHOT, "image/png", png, annotated = true)
val form = ReportForm("bug", Severity.ANNOYING, "Card overlaps", listOf(), true)
wrasse.prepare(draft, form)                     // optional: the report as it will be sent
wrasse.submit(draft, form)
wrasse.flushQueue(now)                          // blocks on the network: background thread
```

Swift is the same with Swift naming (`try Wrasse(configJson:)`, `wrasse.logLine(level:message:)`).

## Development

- `make gen-bindings` regenerates `platforms/apple/Sources/WrasseFFI*` and
  `platforms/android/src/main/kotlin/dev/wrasse/ffi/` with the pinned generator
  (`cargo run -p wrasse-ffi --features bindgen --bin uniffi-bindgen`). Commit the result.
- `make check-bindings` fails when a committed binding differs from a fresh generation; CI runs
  it in the `apple` and `android` lanes and offers the fix (the `regen` label, or a patch).
- `cargo test -p wrasse-ffi` runs the facade tests; `make ci-apple` and `make ci-android` run
  the Swift and Kotlin smoke tests against the host build of the library.
