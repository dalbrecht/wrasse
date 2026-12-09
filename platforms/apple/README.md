# Wrasse for Apple platforms

The Swift package for iOS, iPadOS and macOS. Today it holds `WrasseFFI`, the generated UniFFI
binding over the Rust core (ADR 0008); `WrasseKit` (trigger, screenshot, form) follows in
Phase 4.

## Usage

```swift
import WrasseFFI

let wrasse = try Wrasse(configJson: config)
wrasse.logLine(level: .info, message: "loaded trip abc")
let draft = try wrasse.beginReport(triggerJson: trigger)
```

## Development

On a Mac with the pinned Rust toolchain: `make ci-apple`. It checks the binding for drift,
builds `libwrasse_ffi.a` for the host, lints with swift-format (the generated binding opts out
with `swift-format-ignore-file`), builds with warnings as errors and runs the smoke tests.
`Sources/WrasseFFI` and `Sources/WrasseFFIC` are generated: change `crates/wrasse-ffi` and run
`make gen-bindings` instead of editing them. Task 2.3 replaces the host library with an
XCFramework.
