---
id: report-a-bug
title: Report a bug
status: proposed
actors: [tester]
entry: capture.form
---

**Goal:** A tester who just hit a bug sends a marked-up screenshot and a line about it in under
five seconds, then carries on testing.

```mermaid
flowchart TD
  n0["@capture.form"]
  n1["@capture.markup"]
  n0 -->|"@capture.form#thumbnail"| n1
  n1 -->|"@capture.markup#done"| n0
```

## Steps

1. The tester shakes the device, or answers the prompt after a system screenshot, and
   @capture.form#thumbnail opens with the screen they were on.
2. From @capture.form#thumbnail, they open @capture.markup to circle the problem and blur
   anything private with @capture.markup#tools, then return with @capture.markup#done.
3. In @capture.form#kind they keep Bug, which shows @capture.form#severity.
4. They type or dictate a line in @capture.form#note; @capture.form#logs stays on.
5. @capture.form#send closes the form at once; the report uploads in the background.
