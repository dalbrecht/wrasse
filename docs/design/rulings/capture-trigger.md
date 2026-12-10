---
id: capture-trigger
noun: Capture trigger
status: proposed
owner: split
cells:
  ios: 'Shake opens the form: Core Motion samples run through a shake detector (three jolts over 2 g that change direction within 0.8 s), because UIKit''s motionEnded only reaches the app''s own responders and Wrasse never swizzles them. After a system screenshot (userDidTakeScreenshotNotification), a small prompt offers to report it; it never opens the form unasked. On iPad, Apple Pencil double-tap (UIPencilInteraction) opens it when the host app has not claimed the gesture. The host app can call Wrasse.present() from its own menu. Every trigger is off unless a tester token is present.'
  android: Shake (SensorManager accelerometer) opens the form; test builds also post a persistent Report notification. The host app can call Wrasse.present(). Off unless a tester token is present.
  mac: Command-Shift-F and Help > Send Feedback open the form in its own window. Off unless a tester token is present.
  windows: Ctrl+Shift+F and Help > Send Feedback open the form. Off unless a tester token is present.
  web: Ctrl+Shift+F (Command-Shift-F on a Mac), and on preview deploys a floating Report button, open the form. Off unless a tester token is present.
refs: ['@screen:capture.form#thumbnail']
amendments:
  - date: "2026-12-10"
    pass: "001"
    by: design
    summary: "iOS shake uses Core Motion and a shake detector, since motionEnded only reaches the app's own responders; iOS assertions added with WrasseKit (Task 4.2/4.3)."
    change: answer
    replaces: none
    assertions:
      - kind: unit-test
        ref: TriggerGateTests.shouldOpenTheFormOnAShakeWhenATesterTokenIsPresent
        platform: ios
      - kind: unit-test
        ref: TriggerGateTests.shouldIgnoreEveryTriggerWithoutATesterToken
        platform: ios
      - kind: unit-test
        ref: TriggerGateTests.shouldOfferAPromptNotTheFormAfterASystemScreenshot
        platform: ios
      - kind: unit-test
        ref: WrasseTests.shouldLeaveTheSensorsOffUntilATesterEnrols
        platform: ios
---
The trigger belongs to the host app's platform conventions, so its gesture differs by platform while what it opens does not (split ownership). A trigger never sends anything by itself: it only opens the form, or on iOS after a system screenshot, offers to.
