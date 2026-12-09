# Wrasse for Android

The Kotlin library. Today it holds `dev.wrasse.ffi`, the generated UniFFI binding over the Rust
core (ADR 0008), tested on the JVM and packaged as an AAR with the native libraries; the shell
(trigger, screenshot, form) follows in Phase 5.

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

`make aar` builds the Android library from the separate Gradle build in `aar/` (it alone needs
the Android SDK and NDK): cargo-ndk compiles `libwrasse_ffi.so` for arm64-v8a, armeabi-v7a and
x86_64 (minSdk 26) into `aar/src/main/jniLibs`, Gradle assembles
`aar/build/outputs/aar/wrasse-ffi-release.aar` with JNA's Android build as a dependency, and
the script checks the AAR's contents and writes `build-info.json` beside it.
