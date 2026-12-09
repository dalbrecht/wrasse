# Wrasse for Android

The Kotlin library. Today it holds `dev.wrasse.ffi`, the generated UniFFI binding over the Rust
core (ADR 0008), tested on the JVM; Task 2.3 packages it as an AAR with the native libraries,
and the shell (trigger, screenshot, form) follows in Phase 5.

## Usage

```kotlin
import dev.wrasse.ffi.Wrasse

Wrasse(config).use { wrasse ->
    wrasse.logLine(LogLevel.INFO, "loaded trip abc")
    val draft = wrasse.beginReport(trigger)
}
```

## Development

`make ci-android` checks the binding for drift, builds the host `libwrasse_ffi`, then runs
`./gradlew ktlintCheck detekt test` here (JDK 21; JNA loads the library from `../../target/debug`,
or `$CARGO_TARGET_DIR/debug`). `src/main/kotlin/dev/wrasse/ffi/wrasse_ffi.kt` is generated and
excluded from ktlint and detekt: change `crates/wrasse-ffi` and run `make gen-bindings` instead.
Versions live in `gradle/libs.versions.toml`.
