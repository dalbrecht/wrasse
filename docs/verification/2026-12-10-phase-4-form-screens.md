# Phase 4 Task 4.3 part 2: form screens, strings and presenter — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.3, part 2 of 4),
  `docs/design/passes/001-capture-form/pass.md`, rulings `capture-*`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`CaptureSheet`** is the SwiftUI root a host can present itself: the consent screen, then
  the report form, and it calls `onClose` when the flow ends. The form is a native `Form`
  with the waiting banner, the screenshot thumbnail, a segmented kind picker, a severity menu
  shown only for a bug, a growing note field with the over-limit message, the logs toggle and
  the send failure's next step. Cancel and Send sit in the toolbar as the cancel and default
  actions, so Escape and Return work with a keyboard. The banner opens the waiting list (count,
  offline status, Try Now, Done); the list of individual reports waits on issue #38.
- **`WrasseStrings`** holds every string in the copy deck through `String(localized:bundle:)`
  against WrasseKit's bundle, so a string catalogue can translate them without code changes.
  The copy deck gains the iOS screenshot prompt and the severity's "Not set".
- **`WrasseForm.install(appName:)`** (UIKit) is the default presenter: it hosts the sheet over
  the frontmost view controller, treats a swipe-down as Cancel, and asks "Report this
  screenshot?" with a system alert after a screenshot. With no window to present over, it
  discards the draft and logs why.
- **`CaptureFlow.isClosed`** lets the sheet notice that the flow ended.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-apple` (CI, `macos-15`): swift-format, build with warnings as errors, tests, iOS builds | see the PR's evidence table |
| `make ci-ui` | passes locally |
| `make ci-standards` | passes locally |

## Not verified

- **How the screens look.** There are no snapshot tests yet; part 3 adds them with the CI
  baseline job. Nobody has seen the form on a device or simulator; Task 4.4's example app and
  the `arch-11` §3 audit are where it is first walked.
- **Translations.** WrasseKit ships no string catalogue yet, so every string falls back to its
  English key.
- **The presenter.** `WrasseForm` needs a running UIKit app (window scenes, sheet dismissal,
  alerts), so no unit test drives it; its logic is kept to wiring and is walked in Task 4.4.
- **macOS.** The AppKit shell has no default presenter yet; a Mac app can present
  `CaptureSheet` itself.
