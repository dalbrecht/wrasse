# Phase 2 Task 2.3 XCFramework and AAR — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 2.3), ADR 0008
- **Commit verified:** `be4839a` (CI run 48307296678, macOS and Ubuntu runners)

## Summary

- `make xcframework` (`scripts/build-xcframework.sh`, macOS) builds `wrasse-ffi` as a static
  library for `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `x86_64-apple-ios`,
  `aarch64-apple-darwin` and `x86_64-apple-darwin`, joins the simulator and macOS pairs with
  `lipo` and packages `platforms/apple/build/WrasseFFIC.xcframework` with the generated header
  and module map. `Package.swift` uses it as a binary target when it exists and otherwise links
  the host debug library.
- `make ios-build` builds the Swift package with `swift build` for `arm64-apple-ios17.0` and
  `arm64-apple-ios17.0-simulator` against the XCFramework, warnings as errors.
- `make aar` (`scripts/build-aar.sh`) builds `libwrasse_ffi.so` for arm64-v8a, armeabi-v7a and
  x86_64 (API 26) with cargo-ndk 4.1.2, assembles `platforms/android/aar` (AGP 8.11.1,
  compileSdk 36, JNA's Android AAR as a dependency, consumer ProGuard rules for JNA and the
  binding) and fails unless the AAR holds `classes.jar` with `dev/wrasse/ffi/Wrasse.class` and
  all three libraries. The AAR is its own Gradle build sharing the version catalog, so the JVM
  build and its tests never need the Android SDK.
- Each artifact gets a `build-info.json` beside it: host triple, `rustc`, Xcode or NDK version,
  targets or ABIs, and the commit.

## Tests run

| Suite | Where | Result |
|-------|-------|--------|
| Kotlin JVM | Linux container, `./gradlew ktlintCheck detekt test` | pass, 4 of 4 smoke tests, unchanged by the separate AAR build |
| Routing and SPDX | Linux container, `make ci-standards` | pass |
| `ci-apple` | macOS CI runner (Xcode 16.4) | pass: XCFramework built, Swift lint and build with warnings as errors, 4 of 4 Swift tests against the macOS slice, iOS device and simulator builds, no linker deployment-target warnings |
| `ci-android` | Ubuntu CI runner | pass: drift check, ktlint, detekt, 4 of 4 JVM tests, AAR with arm64-v8a, armeabi-v7a and x86_64 libraries, contents verified by `build-aar.sh` |

## Not verified

- Neither artifact can be built in this container: there is no Xcode, and Google's Maven
  repository (AGP) is unreachable. Both are built and checked only on the CI runners.
- Nothing runs on a device or emulator: the iOS slices are only compiled and linked, and the
  Android libraries only packaged. The Swift smoke tests run against the macOS slice. Running
  on a device starts with the shells in Phases 4 and 5.
- The AAR is not published to a Maven repository, and the XCFramework is not attached to a
  release; that is release work for a later phase.
- Binary size and symbol stripping of the release libraries are not measured.
