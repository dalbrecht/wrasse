---
id: first-run-consent
title: Agree on the first report
status: proposed
actors: [tester]
entry: capture.consent
---

**Goal:** The first time a tester triggers a report, they learn what it sends before anything
is sent, and agree once.

```mermaid
flowchart TD
  n0["@capture.consent"]
  n1["@capture.form"]
  n0 -->|"@capture.consent#continue"| n1
```

## Steps

1. On the first trigger, @capture.consent#contents lists what a report carries and
   @capture.consent#destination says where it goes and how long it is kept.
2. @capture.consent#continue records the agreement and opens @capture.form.
3. @capture.consent#not-now closes without sending anything; the next trigger asks again.
