# Phase 4 Task 4.3 part 4: snapshot tests — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.3, part 4 of 4),
  `docs/design/passes/001-capture-form/pass.md`, `arch-06` §6
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`SnapshotTests`** (iOS only) render the consent screen, the form for a bug, the form with
  no screenshot and both error messages, and the waiting list, each in light and dark, in an
  iPhone 16-sized window at 2x, and compare them with PNG baselines. A pixel counts as changed
  when a channel moves by more than 8; a screen fails when more than 0.2% of its pixels change.
- **`make ios-snapshots`** runs WrasseKit's tests on the iPhone 16 simulator with `xcodebuild`,
  which compiles the package's colour catalogue, so the snapshots show the reef colours an app
  shows. It is now the last step of `make ci-apple`, so the local gate still mirrors CI.
- **The baseline job** (arch-06 §6): when a snapshot test fails, the Apple lane records new
  baselines on the same runner, then commits them to the PR branch and starts CI on it (with
  the `regen` label) or uploads `snapshots.patch` with the one-line apply command. The changed
  screens are uploaded either way, for review.
- With this part, Task 4.3 is done.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-apple` (CI, `macos-15`), now with `ios-snapshots` | see the PR's evidence table |
| Baselines recorded by the lane and reviewed by eye | see the PR |
| `make ci-standards` | passes locally |

## Not verified

- **Snapshots of markup.** The markup canvas needs PencilKit's tool picker and a first
  responder in a running app; Task 4.4's example app is where it is walked.
- **Other devices, Dynamic Type sizes and iPad.** The baselines are one phone size at the
  default text size.
- **The macOS form.** Only iOS is rendered.
