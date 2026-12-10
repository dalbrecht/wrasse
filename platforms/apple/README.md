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

On a Mac with Xcode and the pinned Rust toolchain: `make ci-apple`. It checks the binding for
drift, builds `build/WrasseFFIC.xcframework` (`make xcframework`: iOS devices, the iOS
simulator on arm64 and x86_64, and macOS on arm64 and x86_64, with `build-info.json` naming the
host and toolchain that built it), lints with swift-format (the generated binding opts out with
`swift-format-ignore-file`), builds with warnings as errors, runs the smoke tests on macOS
against the XCFramework and builds the package for an iOS device and the simulator.

Without `build/WrasseFFIC.xcframework` the package links the host library from
`cargo build -p wrasse-ffi` instead, which is quicker for a local edit-test loop on a Mac.
`Sources/WrasseFFI` and `Sources/WrasseFFIC` are generated: change `crates/wrasse-ffi` and run
`make gen-bindings` instead of editing them.

### Snapshot tests

`make ios-snapshots` (the last step of `make ci-apple`) runs WrasseKit's tests on the iPhone 16
simulator through Xcode, which compiles the package's colour catalogue as an app build does.
`SnapshotTests` render the consent screen, the form and the waiting list in light and dark and
compare them with the PNGs in `Tests/WrasseKitTests/__Snapshots__`. Baselines are recorded only
on CI's macOS runner, never from a local run: when a screen changes, the Apple lane records new
ones and either commits them to the PR branch (add the `regen` label) or uploads
`snapshots.patch` with the command that applies it. Review the PNGs in the PR before merging.
