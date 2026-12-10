---
id: report-offline
title: Report while offline
status: proposed
actors: [tester]
entry: capture.form
---

**Goal:** A tester with no connection sends a report exactly as they would online, and can see
that it is waiting rather than lost.

```mermaid
flowchart TD
  n0["@capture.form"]
  n1["@capture.queued"]
  n0 -->|"@capture.form#waiting"| n1
  n1 -->|"@capture.queued#done"| n0
```

## Steps

1. Offline, the tester fills in @capture.form#note and taps @capture.form#send; the form
   closes at once and the report waits on the device.
2. The next time the form opens, @capture.form#waiting says how many reports are waiting.
3. From @capture.form#waiting, @capture.queued#reports lists them, and @capture.queued#status
   says they send by themselves once the device is online.
4. @capture.queued#retry tries at once; @capture.queued#done returns to the form.
