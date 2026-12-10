---
id: capture-send-and-queue
noun: Capture send and queue
status: proposed
owner: system
cells:
  ios: Send hands the report to the core queue and dismisses the sheet at once, with no spinner and no confirmation dialog; upload happens in the background (a background URLSession task). A failed or offline upload stays queued and retries with the core's backoff. When reports are waiting, the form shows a banner with the count that opens the waiting list. A rejected report (401, 413) shows a local notification that names the next step.
  android: Send queues and closes at once; WorkManager uploads with a network constraint. The same banner and waiting list.
  mac: Send queues and closes the window at once; uploads in the background. The same banner and waiting list.
  windows: Send queues and closes at once; uploads in the background. The same banner and waiting list.
  web: 'Send queues in IndexedDB and closes at once; uploads when online (see issue #22). The same banner and waiting list.'
refs:
  - '@screen:capture.form#send'
  - '@screen:capture.form#waiting'
  - '@screen:capture.queued#reports'
  - '@screen:capture.queued#retry'
---
The tester's time is the budget: Send never waits on the network. Waiting reports are visible, never silently lost.

Assertions to add when the iOS tests land (Tasks 4.2 and 4.3):

- `should dismiss the form as soon as the report is queued`
- `should show the waiting banner with the queued count`
- `should name the next step when the server rejects a report`
