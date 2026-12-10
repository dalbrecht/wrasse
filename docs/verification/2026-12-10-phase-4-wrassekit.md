# Phase 4 Task 4.2: WrasseKit package — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.2),
  `docs/design/passes/001-capture-form/pass.md`, rulings `capture-trigger` and
  `capture-screenshot`, ADR 0006
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

`platforms/apple` gains a `WrasseKit` library over `WrasseFFI`: everything an app calls,
without the form (Task 4.3).

- **`Wrasse`** (main actor): `configure(_:tokenStore:)`, `enrol(testerToken:tokenStore:)`,
  `present()`, `formDidClose()`, `screenChanged(_:)` and `log(_:level:)`. An app's form, or the
  default form in Task 4.3, plugs in through `formPresenter`; the system-screenshot prompt
  through `screenshotPrompt`. A form finishes the report through the public `attach`,
  `prepare`, `submit` and `discard`, and `flushQueue()` uploads off the main actor; a call
  before `configure` throws `WrasseKitError.notConfigured`, which says what to do.
- **Enrolment.** `enrol` builds the new session first, so the core rejects a malformed token
  before it is saved and a working enrolment survives a bad link. Each `PendingReport`
  carries its session's id; draft ids restart with every session, so a report opened before
  enrolling again throws `WrasseKitError.reportFromEarlierSession` instead of writing into a
  newer report's draft.
- **`WrasseConfiguration`** writes the core's `WrasseConfig` JSON. The queue defaults to
  `Application Support/Wrasse/queue`.
- **`KeychainTokenStore`** keeps the tester token as a generic password with
  `AfterFirstUnlockThisDeviceOnly`, so it is never synced or restored to another device. Its
  errors name the operation and the next step.
- **Triggers.** `TriggerGate` holds the rules from `capture-trigger`: nothing fires without a
  tester token or while the form is up, the sensors don't even start without a token, a system screenshot offers a prompt instead of opening
  the form, and an app can turn Pencil double-tap off. `ShakeDetector` asks for three jolts
  over 2 g that change direction within 0.8 s, then rests 1.5 s. On iOS, `TriggerMonitor` feeds
  it from Core Motion at 30 Hz, watches `userDidTakeScreenshotNotification` and, from iOS 17.5,
  adds a `UIPencilInteraction` to the key window.
- **Capture.** The key window is drawn with `drawHierarchy(afterScreenUpdates: false)` before
  anything else, so the form never appears in its own screenshot. After a system screenshot
  the window is captured when the prompt is offered, not when the tester accepts it, so the
  report shows the screen they took rather than the prompt or a later screen. The image
  travels in the `PendingReport` but is not attached to the draft: the form attaches the
  version the tester approves, original or marked up, so blurred pixels never reach the queue
  (`capture-markup`). Sending without a screenshot the core refuses is the form's job
  (Task 4.3).
- **`ReportSession`** mints the ULID (`SecRandomCopyBytes`), builds the trigger JSON with the
  device, screen, orientation and appearance, and opens the draft.
- The Mac shell is a stub until Phase 9: no capture and no triggers, so the tests run there.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-apple` (CI, `macos-15`) | see the PR's evidence table: swift-format, `swift build -warnings-as-errors`, `swift test` (WrasseKit and golden tests), iOS device and simulator builds |
| `make ci-standards` | passes locally |
| `make ci-ui` | passes locally |

The unit tests cover the configuration JSON byte for byte, the Keychain query and attributes,
every trigger rule, ULID vectors, the shake detector, the trigger JSON byte for byte, the
session against the real core (open, submit to the queue, the screenshot left unattached),
only the approved screenshot reaching the report, and
the facade's flow on the main actor: sensors off without a tester, the screenshot kept from the
prompt, a bad token leaving the saved one alone, a report from an earlier session refused, and a custom form's attach, prepare, submit, discard and flush through the public API
alone (`PublicAPITests.swift` has no `@testable` import).

## Not verified

- **Sensors and capture on a device.** Shake, the screenshot notification, Pencil double-tap
  and `drawHierarchy` need hardware and a running app; Task 4.4 walks them on the example app.
  No local machine here builds Swift, so the macOS CI lane is the only compiler.
- **The system screenshot itself.** WrasseKit captures its own window at the moment iOS
  reports the screenshot; reading the system image would need photo-library access. Task 4.4
  checks on a device that the two match.
- **The Keychain.** `SecItem*` calls need a signed app with a Keychain entitlement; the tests
  check the query and attributes, not the calls.
- **Device model and locale helpers** (`modelIdentifier`, `localeIdentifier`,
  `systemVersion`) are read from the OS and only checked by eye.
- **The form and its tokens.** The Airframe outputs stay out of the build until Task 4.3.
