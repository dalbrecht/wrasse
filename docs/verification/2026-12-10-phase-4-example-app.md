# Phase 4 Task 4.4 part 1: the iOS example app — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.4, part 1 of 2),
  ADR 0012, `examples/ios/README.md`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`examples/ios` (Away Team)**: a SwiftUI app with a missions list, a mission screen,
  Settings (server address and tester token) and a Report a Problem button. It starts
  WrasseKit at launch with the build's version, build number and commit, installs the default
  form, records screen changes and writes a log line per mission opened. The integration is
  one file, `ExampleWrasse.swift`. Every error it shows says what to do next.
- **Server**: the README walks a local `wrangler dev` with local D1 and R2, an `awayteam` app,
  an admin token in `.dev.vars` and a tester created with `POST /v1/testers`. The app defaults
  to `http://localhost:8787` and allows local networking only (`NSAllowsLocalNetworking`).
- **Project**: a hand-kept Xcode 16 project with one target and a local package reference
  (ADR 0012). `make ios-example` builds it unsigned for the simulator, with the commit stamped
  in Info.plist, and is now the last step of `make ci-apple`. In CI it also launches the app
  on the iPhone 16 simulator, in light and dark, and uploads the screenshots.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-apple` (CI, `macos-15`), now with `ios-example` | see the PR's evidence table |
| The app installs and launches on the iPhone 16 simulator, and `simctl` captures light and dark screenshots | passes in CI |
| `make ci-standards` | passes locally |

## Not verified

- **What the launch screenshots show.** CI uploads them as the `example-screenshots`
  artifact, but this session's network can't download artifacts, so nobody has looked at them
  yet. Part 2's walk covers the same screens.
- **A report end to end.** No server runs in CI next to the simulator, and shaking, the
  screenshot prompt and the form need a person at the simulator or a device. Part 2 walks
  them, with the `arch-11` §3 and `arch-07` §9 audits.
- **A device build.** Signing needs a team; the README says where to set it.
- **The local server steps.** The README's `wrangler dev` steps follow the deploy guide and the
  Worker's tests but were not run end to end with the app.
