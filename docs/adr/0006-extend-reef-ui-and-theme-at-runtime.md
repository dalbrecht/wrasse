# ADR 0006: Extend reef-ui for tokens and theme the form at runtime

- **Status:** Accepted
- **Date:** 2026-12-09
- **Related:** ADR 0005, `docs/specs/2026-12-08-wrasse-design.md` (Platform shells),
  [reef-ui](https://github.com/dalbrecht/reef-ui), Airframe [`extends`](https://github.com/c65llc/airframe/blob/main/docs/guides/extends.md)
- **Supersedes:** —
- **Extends:** ADR 0005 (replaces its token-ownership and host-theming bullets)

## Context

Wrasse belongs to the reef tools family with Monti and Xenia. The family's shared look,
**Abyss**, lives in reef-ui: one set of semantic roles in light and dark, with invariants for
contrast, a single accent hue, reserved hues and minimum target size. reef-ui's rules say that
an app reads reef roles, may add its own tokens, and never overrides a reef role value.

ADR 0005 had Wrasse own its tokens in `design-system/` and mark the theming tokens
`overridable`, so that a host app's Airframe project could extend Wrasse's. Airframe `extends`
shipped in v0.16 (2026-12-08). A base cannot have an `extends` of its own
(`extends-invalid`), so Wrasse cannot both extend reef-ui and be extended by host apps. Keeping
ADR 0005 as written would mean holding a hand-kept copy of Abyss that drifts.

## Decision

- Wrasse's `airframe.yaml` extends reef-ui, pinned by full commit SHA. Wrasse's
  `design-system/` holds only the tokens and components the feedback form adds, and none of
  them override a reef role. The pin moves in its own PR, reviewed with
  `airframe extends diff`.
- Host apps theme the default form **at runtime**. Each platform package accepts a small
  theme value (accent, corner radius, font family, and optionally surface) that the shell maps
  onto the reef roles it draws with. An app that needs more replaces the form and drives the
  core API from its own UI, as the spec already allows.
- Every Airframe platform output (CSS, SwiftUI and asset catalog, Compose, WinUI) is emitted
  from the combined reef-ui + Wrasse project, committed, and drift-gated by `make ci-ui`.
- The UIJig tool pins in `scripts/uijig.sh` follow Monti's. A PR that moves them says why.

## Consequences

- Wrasse looks like Monti and Xenia by construction. A change to Abyss reaches Wrasse when the
  pin moves, and the reef-ui invariants hold over Wrasse's final values.
- Gives up: host-app theming through Airframe. A host's theme is not lint-checked for contrast
  by Airframe, so each shell checks the runtime theme against the reef contrast invariants
  (accent on surface) and falls back to the reef value with a logged reason when it fails.
  That check is part of Task 4.3 and each later shell task.
- Gives up: Wrasse adding to the reef roles themselves. A role the form needs that Abyss lacks
  is proposed to reef-ui, not declared here under a reef name.
- `make ci-ui` needs network access to fetch reef-ui on a cold cache (`airframe extends fetch`).
  reef-ui is public, so CI needs no token.
