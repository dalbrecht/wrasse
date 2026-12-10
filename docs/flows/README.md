# Flows

Starboard records the feedback form's screens (`capture.form`, `capture.markup`,
`capture.consent`, `capture.queued`) and flows (report a bug, report offline, first-run consent)
here, each `proposed` until its shell ships (ADR 0005, plan Task 4.1): the registry is
`screens.yaml` and the flows are in `flows/`. `starboard.yaml` names
the platforms; the files under `generated/` are written by `make ui-generate`.
