---
id: capture-consent
noun: Capture consent
status: proposed
owner: system
cells:
  ios: The first trigger presents a sheet listing what a report carries (screenshot, note, build, screen, device and, when on, logs), where it goes and how long it is kept, with Continue and Not now. Continue stores the agreement on the device and opens the form; Not now closes and sends nothing, and the next trigger asks again. The wording comes from one copy deck shared by every platform.
  android: The same content as a full-screen dialog before the first form.
  mac: The same content as a sheet on the form window before the first form.
  windows: The same content as a ContentDialog before the first form.
  web: The same content as a native dialog element before the first form.
refs:
  - '@screen:capture.consent#contents'
  - '@screen:capture.consent#continue'
  - '@screen:capture.consent#not-now'
amendments:
  - date: "2026-12-10"
    pass: "001"
    by: design
    summary: "iOS assertions added with WrasseKit and its form model (Tasks 4.2 and 4.3); the answer is unchanged."
    change: none
    replaces: none
    assertions:
      - kind: unit-test
        ref: CaptureFlowTests.shouldAskForConsentBeforeTheFirstReportOnly
        platform: ios
      - kind: unit-test
        ref: CaptureFlowTests.shouldSendNothingWhenTheTesterPicksNotNow
        platform: ios
---
Consent is per device and per app. The logs toggle on every report is the ongoing choice; consent covers the rest.
