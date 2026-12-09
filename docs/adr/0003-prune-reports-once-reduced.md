# ADR 0003: Delete report data as soon as it is reduced

- **Status:** Accepted
- **Date:** 2026-12-08
- **Related:** `docs/specs/2026-12-08-wrasse-design.md` (Retention)
- **Supersedes:** —
- **Extends:** —

## Context

Reports carry screenshots, logs and app state from testers' devices. Once a report is filed
to a tracker, noted or dismissed, Wrasse has no further use for it, and every day it is kept
is exposure without benefit. A device that retries an upload must still not recreate a
report that was already handled.

## Decision

- A report is **reduced** when it reaches `filed`, `noted` or `dismissed`. Reducing it deletes
  its blobs and clears its note, payload, route and device fields, leaving a tombstone: id,
  app, status, colony, issue link and timestamps.
- `filed` is set only after the sink confirms every write, attachments included; a failed
  sink write leaves the report `triaged` and intact.
- Tombstones expire after 30 days; unreduced reports after 30 days (with a warning 7 days
  before); reports stuck uploading after 24 hours. All windows are configurable.

## Consequences

- Wrasse is not an archive. History lives in the tracker the report was filed to.
- A tracker that cannot hold attachments forces a choice per sink: Montipora gained
  attachments for this reason (dalbrecht/monti, ticket attachments spec).
- Re-triaging a reduced report is impossible by design; the tombstone only links to its issue.
