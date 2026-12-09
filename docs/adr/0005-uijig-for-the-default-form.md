# ADR 0005: Record and theme the default form with the UIJig tools

- **Status:** Accepted; token ownership and host theming amended by ADR 0006
- **Date:** 2026-12-08
- **Related:** `docs/specs/2026-12-08-wrasse-design.md` (Platform shells), ADR 0001, `arch-11`
- **Supersedes:** —
- **Extends:** ADR 0001

## Context

Wrasse ships a default feedback form on five platforms, and host apps must be able to make it
look like their own. Without a shared record, five forms drift apart one platform at a time,
and theming turns into per-platform patching.

## Decision

- **Airframe** owns Wrasse's tokens in `design-system/` and emits CSS, Apple (SwiftUI and
  asset catalog), Android (Compose) and Windows (WinUI resource dictionary) outputs, committed
  and drift-gated. The theming tokens (accent, surface, corner radius, font) are marked
  `overridable`, so a host app's Airframe project can extend Wrasse's at a pinned commit and
  override them with a stated reason.
- **Starboard** records the form's screens (`capture.form`, `capture.markup`,
  `capture.consent`, `capture.queued`) and flows (report a bug, report offline, first-run
  consent) in `starboard.yaml` and `docs/flows/`, each `proposed` until its shell ships.
- **Gantry** holds the rulings (`docs/design/rulings/`) the forms answer to (trigger,
  screenshot, markup, kind and severity, consent, send and queue feedback) with one cell per
  platform and the tests that hold each, and runs the Airframe and fidelity gates.
- `make ci-ui` runs all three, pinned by source revision as in Monti's `scripts/uijig.sh`.

## Consequences

- Gives up: freedom to restyle one platform quickly; a visual change goes through tokens and a
  ruling (T7, T10).
- The UIJig tools need Go 1.27 on every machine that runs `make ci-ui`.
- Host apps that replace the form entirely skip the tokens but still get the core's behaviour.
