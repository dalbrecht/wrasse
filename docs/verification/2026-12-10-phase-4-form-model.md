# Phase 4 Task 4.3 part 1: form model, consent and palette — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.3, part 1 of 3),
  `docs/design/passes/001-capture-form/pass.md`, rulings `capture-*`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`ReportFormModel`** holds the form's rules with no UI: the app's kinds (labels for the
  core's defaults, an app's own kinds as configured), severity only for a bug and cleared on
  leaving it, the 4,000-character note limit counted as the core counts it, the logs toggle
  on by default, and the screenshot the tester approves (the marked-up copy replaces the
  original). Send attaches that screenshot once, queues the report, closes the form and starts
  an upload in the background; a refused screenshot is left out and the report still goes.
  Cancel discards the draft. Once a Send has attached the screenshot, markup locks: the core
  can't replace an attachment, so a retry after a failed Send never shows a blurred thumbnail
  over unblurred pixels in the draft.
- **`CaptureFlow`** puts consent before the first report on a device for an app: Continue
  records it (`UserDefaultsConsentStore`, one key per app) and opens the form; Not now, or
  dismissing the sheet, discards the draft and asks again next time.
- **`WrassePalette`** reads the reef colour roles from WrasseKit's own catalogue in
  `Bundle.module`, which the package now builds as a resource; this settles the pass's first
  open question. `WrasseTokens` is now compiled into WrasseKit for spacing, radius and sizes.
- **Facade:** `Wrasse.configuration`, `offeredKinds` and `waitingReportCount()` for the form
  and its banner.
- **Gantry:** `gantry.yaml` gives iOS its test globs, and each `capture-*` ruling gains a dated
  amendment listing its iOS assertions (14, all resolved). The `capture-trigger` iOS cell now
  says shake uses Core Motion, as built in Task 4.2.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-apple` (CI, `macos-15`) | see the PR's evidence table |
| `make ci-ui` | passes locally: `gantry lint` resolves all 14 assertions |
| `make ci-standards` | passes locally |

## Not verified

- **The screens.** Nothing draws the form yet; part 2 adds the SwiftUI views, strings and
  snapshot baselines, and part 3 the markup canvas.
- **Colours at run time.** `swift build` copies the package's asset catalogue without compiling
  it; only an Xcode build runs actool. The test therefore checks that every palette name has a
  colourset in the catalogue's source, and Task 4.4's example app (built by Xcode) is where the
  colours are first seen resolving.
- **The background upload.** Send starts a flush on a detached task; a background
  `URLSession` that survives the app being suspended is not built yet.
