# ADR 0012: Build the iOS example app from a small hand-kept Xcode project

- **Status:** Accepted
- **Date:** 2026-12-10
- **Related:** ADR 0001, `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.4)
- **Supersedes:** —
- **Extends:** —

## Context

Task 4.4 needs `examples/ios`, a real iOS app that carries WrasseKit, so the form can be walked
on a device and so CI can build and launch it. SwiftPM can't build an iOS app bundle, so the
example needs an Xcode project. The coding standards allow a project generator (XcodeGen,
Tuist) only when an app needs an asset catalogue, entitlements or multi-target signing. The
example needs none of those. A generator would also be another pinned tool to install on the
macOS runner, and this repository's sandboxed sessions can't download it.

## Decision

`examples/ios/AwayTeam.xcodeproj` is committed and kept by hand. It holds one app target and
one local package reference to `platforms/apple`. The target reads its Swift files from a
folder Xcode keeps in sync (an Xcode 16 file-system synchronised group), so adding a file needs
no project edit. Info.plist values the build fills in (`WRASSE_ENDPOINT`, `WRASSE_COMMIT`) are
build settings, so `make ios-example` stamps each build with its commit. The project has a
shared scheme for `xcodebuild`. CI builds it unsigned, launches it on the simulator and keeps
screenshots of the running app.

## Consequences

- No generator to install or pin, and the project file stays small (one target, no file list).
- The project needs Xcode 16 or later. That is the CI runner's Xcode and the version Apple
  requires for App Store uploads.
- Gives up: a generator's checked spec. A hand edit to `project.pbxproj` that Xcode rejects
  only shows up when CI builds it. If the example grows targets (an extension, UI tests),
  revisit this and move to XcodeGen with a pinned version.
- Signing for a device or TestFlight (Task 4.5) is set in Xcode by whoever builds it, with
  their own team. The repository carries no team id.
