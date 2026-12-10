---
id: capture-trigger
noun: Capture trigger
status: proposed
owner: split
cells:
  ios: Shake opens the form (motionEnded on the key window). After a system screenshot (userDidTakeScreenshotNotification), a small prompt offers to report it; it never opens the form unasked. On iPad, Apple Pencil double-tap (UIPencilInteraction) opens it when the host app has not claimed the gesture. The host app can call Wrasse.present() from its own menu. Every trigger is off unless a tester token is present.
  android: Shake (SensorManager accelerometer) opens the form; test builds also post a persistent Report notification. The host app can call Wrasse.present(). Off unless a tester token is present.
  mac: Command-Shift-F and Help > Send Feedback open the form in its own window. Off unless a tester token is present.
  windows: Ctrl+Shift+F and Help > Send Feedback open the form. Off unless a tester token is present.
  web: Ctrl+Shift+F (Command-Shift-F on a Mac), and on preview deploys a floating Report button, open the form. Off unless a tester token is present.
refs: ['@screen:capture.form#thumbnail']
---
The trigger belongs to the host app's platform conventions, so its gesture differs by platform while what it opens does not (split ownership). A trigger never sends anything by itself: it only opens the form, or on iOS after a system screenshot, offers to.

Assertions to add when the iOS tests land (Tasks 4.2 and 4.3):

- `should open the form on a shake when a tester token is present`
- `should ignore every trigger without a tester token`
- `should offer a prompt, not the form, after a system screenshot`
