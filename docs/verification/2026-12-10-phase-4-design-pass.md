# Phase 4 Task 4.1: capture form design pass — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.1),
  `docs/design/passes/001-capture-form/pass.md`, ADR 0005, ADR 0006
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **Design pass** `docs/design/passes/001-capture-form/pass.md`, from the `design-pass.md`
  template and filed as Gantry pass 001. It has the identity prompts, hard constraints,
  deliverables, a state inventory (common rows marked n/a with a reason), a copy deck, the
  token list, accessibility notes and two open questions, each owned by a later task.
- **Starboard.** `docs/flows/screens.yaml` registers `capture.form`, `capture.markup`,
  `capture.consent` and `capture.queued`, all `proposed` on every platform. The flows
  `report-a-bug`, `report-offline` and `first-run-consent` are `proposed`, and every step has
  a reference. Wireframes for each screen and form factor are generated.
- **Gantry.** Six rulings: `capture-trigger`, `capture-screenshot`, `capture-markup`,
  `capture-kind-and-severity`, `capture-consent` and `capture-send-and-queue`. Each is
  `proposed` and has a cell for every platform. The iOS assertions are listed in each ruling's
  body; they join the front matter when the iOS tests exist, because Gantry refuses an
  assertion that resolves to no test (`assertion-unresolved`).
- **Airframe.**
  - `design-system/tokens/capture.tokens.json` adds `capture-thumbnail-height`, `markup-ink`
    and `markup-stroke-width`, plus the `size-120` primitive behind the first. None overrides a
    reef role.
  - The new `apple` platform emits `WrasseTokens.swift` and a colour catalogue into
    `platforms/apple/Sources/WrasseKit/`. The Swift type is named `WrasseTokens` so it can't
    clash with a host app's Airframe `DesignTokens`.
  - The plan's `overridable` theming tokens are dropped: ADR 0006 moved host theming to run
    time, and the plan line now says so.
- **Build plumbing.**
  - `make ci-apple` runs swift-format on every Swift file except `*/Generated/*`, because the
    generated file isn't formatted to the project's 100-column limit.
  - `.github/ci/routing.yml` also routes the Apple token outputs to the `ui` lane, so a stale
    output is caught there.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-ui` | passes: Airframe lint (no findings, Apple outputs current), `starboard lint` and `gantry lint` with 0 errors and 0 warnings |
| `node --test tests/*.test.mjs` | passes, including the CI routing test |
| `make ci-standards` | passes; the SPDX check now skips `*/Generated/*` as it already skipped `*/generated/*`, since Airframe writes the Swift file without a licence line |

## Not verified

- **The Apple outputs in a build.** `WrasseKit` isn't a SwiftPM target until Task 4.2, so no
  build compiles `WrasseTokens.swift` or loads the catalogue. The main-bundle lookup in the
  generated Swift is an open question in the pass.
- **The swift-format change.** It runs only on the macOS runner; CI's Apple lane is the check.
- **Wireframes against real screens.** There is no shell yet; Task 4.4 walks the arch-11 §3 and
  arch-07 §9 audits on the running app.
- **The copy with testers.** The copy deck is a first draft.
