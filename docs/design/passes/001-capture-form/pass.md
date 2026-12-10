---
id: "001"
title: Capture form
date: "2026-12-10"
status: open
---
# Capture form — Design Pass

- **Status:** Draft
- **Date:** 2026-12-10
- **Related:** plan Task 4.1, `docs/specs/2026-12-08-wrasse-design.md` (Platform shells,
  Security and privacy), ADR 0005, ADR 0006
- **Reference designs:** the Starboard wireframes in `docs/flows/generated/wireframes/`
  (`capture.form`, `capture.markup`, `capture.consent`, `capture.queued`); no comps yet

This pass covers Wrasse's default feedback form on every platform. iOS and iPadOS build it
first (Tasks 4.2 to 4.4); each later shell builds the same screens and flows and fills in its
cells of the rulings below.

## Identity prompts

- **Who is standing in front of this?** A tester using a pre-release build of someone else's
  app: a teammate, a client or a beta user, on their own phone, tablet or computer, often in
  the middle of something else. A secondary user is the developer reading the report later,
  who needs the build, screen and a clear picture.
- **What are they trying to finish?** Tell the team "this is wrong, here" and get back to
  testing, in under five seconds.
- **What does it feel like when it works?** Instant, light, native. The first thing they
  notice is their own screen, already captured, in the thumbnail.
- **What does it feel like when it fails?** Nothing is lost. Offline, the form still closes at
  once and a banner later shows what is waiting. A rejected report names the next step in a
  system notification.
- **What existing surface is this most like?** The system share sheet and Mail's markup on
  iOS; TestFlight's own feedback screen. Wrasse reuses the platform's drawing tools and
  pickers rather than inventing its own.

## Hard constraints

- **Speed.** Trigger to Send in under five seconds for a one-line bug report; Send never waits
  on the network (spec Goals; ruling `capture-send-and-queue`).
- **Platform owns the controls.** Pickers, toggles, dictation, the drawing tool picker, sheets
  and notifications are the platform primitives (arch-11 §2; UI Surface profile). The form adds
  only box and blur where the platform lacks them.
- **Privacy.** Consent before the first report; the logs toggle on every report; blur is baked
  into the uploaded pixels; nothing is sent from Not now (spec Security and privacy).
- **Accessibility.** Every control has a label and is reachable by VoiceOver, Switch Control
  and keyboard; Escape (or the system dismiss gesture) cancels; Dynamic Type to the largest
  accessibility size without clipping Send; targets at least `control-target` (44 pt).
- **Copy.** Every error says what happened and the next step.
- **Theming.** Colours, radius and type read reef roles only; a host app's runtime theme maps
  onto them and falls back to the reef value when it fails the contrast invariants (ADR 0006).
- **Never in the picture.** The screenshot is taken before the form appears.

## Deliverables

| Deliverable | Location | Owner | Done when |
|-------------|----------|-------|-----------|
| Screens and flows | `docs/flows/screens.yaml`, `docs/flows/flows/` | design | `starboard lint` passes; all `proposed` |
| Rulings | `docs/design/rulings/capture-*.md` | design | One cell per platform; `gantry lint` passes |
| Wireframe per screen | `docs/flows/generated/wireframes/` | Starboard | Generated, every form factor |
| Copy deck | this file, below | design | Every visible string, errors included |
| Token list | this file, below; `design-system/tokens/capture.tokens.json` | design | New tokens named; reef roles reused |
| Apple token output | `platforms/apple/Sources/WrasseKit/Generated/`, `Resources/WrasseTokens.xcassets` | Airframe | Emitted, drift-gated by `make ci-ui` |
| Accessibility notes | this file, below | design | Focus order and labels per screen |
| Open questions resolved | this file, below | design | Each has an owner and a task |

## State inventory

| State | Trigger | What the tester sees | Copy / next step | Reference |
|-------|---------|----------------------|------------------|-----------|
| Empty | n/a: the form always opens with a screenshot or the no-screenshot state | — | — | — |
| Loading | n/a: the screenshot is taken before the form appears; nothing loads | — | — | — |
| Ready | Trigger fired, token present | Thumbnail, Bug selected, empty note, logs on | Note placeholder: "What happened?" | `capture.form` |
| Bug severity | Kind is Bug | Severity picker under the kinds | — | `capture.form#severity` |
| No screenshot | Capture failed | Placeholder in place of the thumbnail; markup unavailable | "No screenshot this time. Your note still goes with the build and screen." | `capture.form#thumbnail` |
| Note over limit | Note passes the configured `max_note_chars` | Count under the note; Send unavailable | "Shorten the note to 4,000 characters to send." | `capture.form#note` |
| Not enrolled | No tester token | The trigger does nothing; no form | n/a: the form never opens | ruling `capture-trigger` |
| Streaming | n/a: nothing streams into the form | — | — | — |
| Pending write / waiting to send | Reports queued, offline or retrying | Banner on the form with the count | "2 reports waiting to send." | `capture.form#waiting`, `capture.queued` |
| Sync paused / runner unavailable | Server unreachable | Same as waiting to send | `capture.queued#status`: "They send by themselves when you're back online." | `capture.queued` |
| Rejected | Server answers 401 or 413 | System notification after the form closed | 401: "Wrasse couldn't send your report: this build's tester token was revoked. Ask the team for a new one." 413: "Your report was too large to send. Try again with a shorter note or without logs." | ruling `capture-send-and-queue` |
| First run | First trigger on this device and app | Consent sheet before the form | See the copy deck | `capture.consent` |
| Markup | Thumbnail tapped | Full canvas, system tool picker plus box and blur | — | `capture.markup` |

## Copy deck

| Where | String |
|-------|--------|
| Form title | Send Feedback |
| Cancel / Send | Cancel / Send |
| Kinds (default config) | Bug, Idea, UX, Question |
| Severity label and values | Severity: Not set, Blocker, Annoying, Cosmetic |
| Note placeholder | What happened? |
| Logs toggle | Include logs |
| Waiting banner | 1 report waiting to send. / {n} reports waiting to send. |
| Markup title / Done | Mark Up / Done |
| Markup tools added | Box, Blur |
| Markup canvas (VoiceOver) | Screenshot, marked up / Draw with the tool picker, or choose Box or Blur and drag over the screenshot. |
| Thumbnail hint (VoiceOver) | Opens the screenshot to mark it up. |
| Markup not saved | Wrasse couldn't save your markup, so the screenshot hasn't changed. Tap Done to try again. / OK |
| Consent title | Before your first report |
| Consent body | A report sends a screenshot you can mark up, your note, the app's version and build, the screen you were on, your device model and OS, and, if you leave them on, recent app logs. It goes to {app name}'s team and is deleted once they have dealt with it. |
| Consent actions | Continue / Not now |
| Queued title | Waiting to send |
| Queued status (offline) | They send by themselves when you're back online. |
| Queued empty | Nothing is waiting. |
| Queued actions | Try Now / Done |
| Screenshot prompt (iOS) | Report this screenshot? / Send it to the team with a note about what you saw. / Not now / Report |
| Errors | See the state inventory |

Severity values and kinds come from the core and the app configuration; the strings above are
the defaults. Every string is localised through the platform's string catalogue (Task 4.3).

## Tokens

The form reads reef roles: `surface`, `ink`, `ink-muted`, `accent`, `on-accent`, `border`,
`radius-medium`, `space-*`, `control-target` and `font-body`. Wrasse adds three tokens in
`design-system/tokens/capture.tokens.json`, none overriding a reef role:

- `capture-thumbnail-height` (120 pt): tall enough to see the marks, short enough to keep the
  note and Send above the keyboard on a phone.
- `markup-ink` (aliases `status-danger-ink`): the stroke colour where Wrasse draws its own
  markup layer. Red stands out on most screenshots and is not the accent.
- `markup-stroke-width` (aliases `line-2`).

On iOS, PencilKit's tool picker supplies the ink colours, so `markup-ink` is used only for the
box and blur outline. The Apple emitter writes `WrasseTokens` (named so it can't clash with a
host app's own Airframe `DesignTokens`) and a colour catalogue into `WrasseKit`. The form uses
the system font on Apple platforms; `font-body`'s web stack is not read there.

## Accessibility notes

- **Form focus order:** Cancel, Send, thumbnail ("Screenshot. Double-tap to mark up."), kind,
  severity, note, logs, waiting banner. Send is the default action (Return with a keyboard).
- **Markup:** the canvas is labelled "Screenshot, marked up" with a hint naming the tools; box
  and blur are buttons with labels; Done is reachable without drawing.
- **Consent:** the heading is announced first; Continue is the default action.
- **Waiting list:** each row reads kind, the start of the note and the time it was made.
- Dismissing the form by swipe or Escape behaves as Cancel and keeps nothing.

## Open questions

- [x] Airframe's Swift output reads colours from the main bundle (`Color("Tokens/X")`), but
  WrasseKit is a Swift package whose catalogue is in `Bundle.module`. Either Airframe gains a
  bundle option or WrasseKit wraps the generated colours. Owner: Task 4.3. **Resolved:**
  `WrassePalette` reads the roles the form uses from `Bundle.module`, a test checks each name
  against the catalogue, and `WrasseTokens` still supplies every non-colour token.
- [ ] Pencil double-tap is the user's system-wide preference (switch tool, eraser, palette).
  Taking it for Wrasse only when the host app has not claimed it may still surprise testers;
  confirm on device. Owner: Task 4.4 audit.
