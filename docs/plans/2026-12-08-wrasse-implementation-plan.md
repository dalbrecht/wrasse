# Wrasse — Implementation Plan

- **Status:** Active
- **Date:** 2026-12-08
- **Spec:** `docs/specs/2026-12-08-wrasse-design.md`
- **Related:** ADR 0001–0005, [Monti ticket attachments](https://github.com/dalbrecht/monti/blob/main/docs/plans/2026-12-08-ticket-attachments.md)

This plan is historical from its first commit: tick boxes as work lands, never rewrite.

## Goal

When this plan is done, a tester can shake an iOS, iPadOS or Android phone, press a shortcut
in a Windows or Mac app, or press a button on a web preview, then mark up a screenshot and
send a note. The report reaches a Wrasse server on Cloudflare with the exact build and screen
attached. One triage session groups a week of reports into colonies, files them into
Montipora or GitHub with screenshots, and leaves nothing behind but tombstones. The code is
public under MIT OR Apache-2.0, with packages anyone can deploy from the docs. The spec's
Goals list is the success list.

## Architecture

The spec's diagram holds. What an implementer needs beyond it is the layout below, which
follows the shared-core profile (`arch-07`) and Monti's UIJig setup.

### Created

```
Cargo.toml, Cargo.lock, rust-toolchain.toml, deny.toml       Rust workspace (pinned 1.99.0)
package.json, pnpm-workspace.yaml, pnpm-lock.yaml, .npmrc     pnpm workspace (independent of Cargo)
Makefile                                                      every gate; `make ci` mirrors CI
crates/
  wrasse-core/        pure: schema, validation, redaction, buffers, drafts, queue policy (no I/O)
  wrasse-runtime/     native ports: file-backed QueueStore, HTTP Transport (ureq + rustls)
  wrasse-ffi/         UniFFI facade (Swift, Kotlin); panic-free, clippy disallowed-methods
  wrasse-wasm/        wasm-bindgen facade for the web package; panic-free
  wrasse-server/      pure server logic over MetaStore, BlobStore, AdminAuth, Clock
  wrasse-worker/      workers-rs host: D1, R2, Cron Triggers, /mcp
  wrasse-cli/         `wrasse` binary: pull, colonies, group, file, dismiss, note, tester
  wrasse-sinks/       IssueSink trait + montipora, github, webhook (used by wrasse-cli)
migrations/           SQLite/D1 migrations, shared by every host
conformance/          golden vectors (JSON) + schema; replayed by every binding
platforms/
  apple/              Swift package `WrasseKit` (iOS, iPadOS, macOS) + generated UniFFI Swift
  android/            Kotlin library `dev.wrasse:wrasse` + generated UniFFI Kotlin
  windows/            WinUI 3 package `Wrasse.WinUI` (binding per ADR 0007, Phase 10)
packages/
  web/                npm `@wrasse/web`: shell, IndexedDB QueueStore, fetch Transport, wasm
examples/             one minimal host app per platform, used by CI smoke tests and the docs
design-system/        Wrasse-only tokens and components over the pinned reef-ui base (ADR 0005, 0006)
airframe.yaml, starboard.yaml, gantry.yaml
docs/flows/           Starboard screens and flows (+ generated/)
docs/design/          Gantry rulings, primers, comps (+ generated/)
scripts/uijig.sh      pins airframe, starboard, gantry by source revision (as in Monti)
.github/workflows/    ci.yml (PR lanes), platform lanes, release-please, publish
.github/ci/routing.yml changed-path → lane map
```

The deployment for Don's apps (`wrasse.c65llc.com`, `wrasse.toml`, Worker bindings, secret
names, issue templates) lives in a separate c65 deployment repo, never here.

## Global Constraints

Reviewers check every PR against this list.

- **Coding standards:** `.standards` submodule (c65llc/coding-standards); `make lint-standards`
  passes. Profiles: `shared-core`, `ui-surface`. Role: `library`.
- **TDD:** a failing test first. Coverage: `wrasse-core` and `wrasse-server` 100%; everything
  else ≥ 95%. Untestable platform edges (keychain, window capture, sensors) stay thin and are
  listed in the PR's verification doc.
- **Shared core:** no I/O and no clock, id or locale reads in `wrasse-core` or
  `wrasse-server`; time and ids are parameters (T3). The facade takes and returns plain
  values (T4).
- **Facades are panic-free:** `wrasse-ffi` and `wrasse-wasm` deny
  `clippy::disallowed_methods` (`unwrap`, `expect`, indexing) and map every error to a typed
  error.
- **Generated artifacts are committed and drift-gated from a cold build:** UniFFI Swift and
  Kotlin, the wasm package, Airframe outputs, Starboard and Gantry outputs, the JSON Schema.
  Each gate prints or pushes its fix (arch-06 §6).
- **Golden vectors run through every binding**, not beside it (T5).
- **UI:** every form change is recorded in Starboard and Gantry first (`proposed`), applies to
  every shell unless the PR says why not (T7), and walks the `arch-11` §3 audit on a running
  build before it is called done.
- **Security:** parameterized SQL only; tokens hashed; no secrets in config files; MCP writes
  carry `writes` + `preview` and are audit-logged; report text returned to agents is fenced in
  `<untrusted-data>`.
- **Licensing:** MIT OR Apache-2.0 on every crate and package; `cargo deny` license allow-list;
  no AGPL dependency (Monti is reached over HTTP only).
- **Errors** state what happened and the next step. Late async responses never overwrite
  newer state (the queue tags uploads by report id and attempt).
- Conventional Commits; stacks via `gh stack` when a phase passes ~400 lines.

## Review Focus

1. **Redaction and pruning:** nothing sensitive leaves a device unredacted; nothing survives a
   reduce except the tombstone; `filed` is never set before the sink confirms.
2. **The FFI and wasm boundaries:** golden parity through each binding, panic-free facades,
   committed bindings that match a cold rebuild.
3. **Auth:** tester versus admin separation on every route, token hashing, revocation,
   rate limits.
4. **Platform feel:** each shell's trigger, screenshot and form pass the `arch-11` audit and
   the Gantry rulings, not just the tests.

## Phases

Phases 0–6 deliver the spec's "capture loop on iOS" and "triage" milestones; 7–10 the other
shells; 11 hardening and the open-source release.

### Phase 0: Foundation

- [x] **Task 0.1:** Repo, licenses (`LICENSE-MIT`, `LICENSE-APACHE`), `.standards` submodule,
  `setup.sh --profiles shared-core,ui-surface --role library`, spec, ADR 0001–0005, this plan.
- [x] **Task 0.2:** Cargo workspace with empty crates, `rust-toolchain.toml` (1.99.0, wasm32
  and Apple/Android targets), `[workspace.lints]`, `deny.toml`, `clippy.toml` facade rules —
  test: `make ci-rs` on an empty workspace.
- [x] **Task 0.3:** pnpm workspace (`packages/web`), pinned `packageManager`, prettier,
  eslint, vitest — test: `make ci-js`.
- [x] **Task 0.4:** UIJig: `scripts/uijig.sh` pinning airframe, starboard and gantry by commit
  (copy Monti's), `airframe.yaml` (platforms web, apple, android, windows),
  `starboard.yaml` (platforms ios, android, windows, mac, web), `gantry.yaml` (airframe and
  fidelity gates), empty `design-system/` and `docs/flows/` — test: `make ci-ui`.
- [x] **Task 0.5:** `Makefile` gates (`ci`, `ci-rs`, `ci-js`, `ci-ui`, `ci-apple`,
  `ci-android`, `ci-windows`, `golden`, `lint-standards`, `spdx`), `.github/ci/routing.yml`,
  `ci.yml` with concurrency, timeouts and path scoping; macOS and Windows lanes on PRs that
  touch their paths, all lanes nightly — test: a PR that touches each path runs its lane.
- [x] **Task 0.6:** release-please (one version for every crate and package, fan-out per
  `arch-07` §6), dependabot groups, trufflehog, `docs/README.md` index with live/historical
  status, `CONTRIBUTING.md`, `SECURITY.md`.

### Phase 1: The core (`wrasse-core`)

- [x] **Task 1.1:** Schema types (`FeedbackReport` and parts), serde, field limits; generate
  `conformance/schema/feedback-report.v1.json` — `crates/wrasse-core/src/report.rs` — test:
  `should_reject_note_over_4000_chars`, `should_round_trip_every_golden_report`.
- [x] **Task 1.2:** Redaction engine: built-in rules (email, bearer, API-key shapes,
  card-like numbers, coordinates to 2 decimals) plus configured regex rules, applied to every
  string field, `context.state` and the log buffer — `redaction.rs` — test: golden vectors in
  `conformance/redaction/*.json`.
- [x] **Task 1.3:** Log ring buffer (500 lines / 256 KB) and breadcrumbs (20) — `buffers.rs` —
  test: `should_evict_oldest_line_when_byte_budget_exceeded`.
- [x] **Task 1.4:** Drafts: `begin_report(now, id)` freezes buffers and state;
  `attach`, `submit(form)`, `discard`; kinds validated against config — `draft.rs` — test:
  `should_freeze_breadcrumbs_at_trigger_time`.
- [x] **Task 1.5:** Queue policy as a state machine (enqueue, cap at 50 / 100 MB dropping
  oldest, backoff schedule, `Retry-After`, two-step upload states, idempotent completion) over
  a `QueueStore` port and a `Transport` port, with in-memory fakes — `queue.rs` — test:
  `should_resume_after_attachment_upload_fails`, golden `conformance/queue/*.json` traces.
- [x] **Task 1.6:** `WrasseConfig` parsing and validation — test: every invalid field names
  itself and the fix.

### Phase 2: Runtime and bindings

- [x] **Task 2.1:** `wrasse-runtime`: file-backed `QueueStore` (atomic write, crash-safe),
  HTTP `Transport` (rustls, timeouts, no redirects off-origin) — test: integration tests
  against a local stub server; crash-between-writes test.
- [x] **Task 2.2:** `wrasse-ffi` with UniFFI (version pinned to the crate the core depends
  on); `make gen-bindings` writes `platforms/apple/Sources/WrasseFFI/*.swift` and
  `platforms/android/src/main/kotlin/dev/wrasse/ffi/*.kt`; cold-rebuild drift gate with
  auto-fix (bot commit on the `regen` label, else patch plus apply command) — test: export
  smoke test per symbol from Swift and Kotlin.
- [x] **Task 2.3:** XCFramework build (iOS device, iOS simulator, macOS) and Android AAR via
  `cargo-ndk` (arm64-v8a, armeabi-v7a, x86_64); host triple recorded beside each binding.
- [x] **Task 2.4:** `wrasse-wasm` + `packages/web` wrapper (wasm-pack pinned,
  `--remove-producers-section`, path remapping) — test: vitest loads the package. Built with
  the pinned wasm-bindgen CLI instead of wasm-pack, which cannot pass that flag; the queue waits
  for issue #22 (ADR 0009).
- [x] **Task 2.5:** `make golden`: Rust, Swift (XCTest), Kotlin (JUnit 5) and TypeScript
  (vitest) harnesses replay `conformance/` through each binding — test: one deliberately
  changed vector fails all four. The binding harnesses replay what the facades expose (config
  and draft vectors, through a new `prepare`); Swift uses Swift Testing like the smoke tests.

### Phase 3: The server on Cloudflare

- [x] **Task 3.1:** `migrations/0001_init.sql` (testers, colonies, reports, attachments,
  indexes from the spec). The spec names no indexes, so they follow the server's lookups
  (list pages, rate limit, token, colony, expiries); `crates/wrasse-server/tests/migrations.rs`
  applies the file to a real SQLite and checks constraints and query plans.
- [x] **Task 3.2:** `wrasse-server` handlers as pure functions: create report (idempotent on
  id), put attachment (size cap, last one moves to `new`), list/get/patch, colonies, testers,
  status machine, reduce-and-prune producing tombstones, rate limit decisions, typed errors —
  test: 100% coverage against in-memory `MetaStore`/`BlobStore`. Landed in four PRs: (1) ports,
  errors, status machine and in-memory stores (ADR 0010: async ports without `Send`);
  (2) intake: create, put attachment, tester auth, rate limit; (3) admin report routes: list,
  get, attachment, patch with reduce-and-prune; (4) colonies, testers and the expiries.
- [x] **Task 3.3:** `MetaStore`/`BlobStore` contract test suite every implementation must
  pass.
- [x] **Task 3.4:** `wrasse-worker` (workers-rs): routing, D1 `MetaStore`, R2 `BlobStore`,
  tester-token and admin-token `AdminAuth`, Cron Trigger for expiries, `/health`, size check of
  the wasm build — test: contract suite and HTTP tests under `wrangler dev` with local D1/R2.
  Lands in three PRs: (1) `SqlMetaStore` in `wrasse-server` over a `SqlDatabase` port
  (ADR 0011), held to the contract on a real SQLite; (2) the Worker's D1 and R2 adapters,
  with the contract run under `wrangler dev`; (3) routing, auth, the Cron Trigger, `/health`
  and the wasm size check.
- [x] **Task 3.5:** Example `wrangler.toml` and a deploy guide using placeholder names; the
  real deployment goes in the c65 deployment repo.

### Phase 4: iOS and iPadOS shell (first platform)

- [x] **Task 4.1:** Design pass `docs/design/passes/001-capture-form/pass.md` (template
  `design-pass.md`, filed with `gantry new pass`); Starboard screens `capture.form`, `capture.markup`, `capture.consent`,
  `capture.queued` and flows `report-a-bug`, `report-offline`, `first-run-consent`, all
  `proposed`; Gantry rulings `capture-trigger`, `capture-screenshot`, `capture-markup`,
  `capture-kind-and-severity`, `capture-consent`, `capture-send-and-queue`, one cell per
  platform; Airframe tokens (form tokens only; host theming is at runtime per ADR 0006, not
  `overridable` tokens) and the Apple emitter — test: `make ci-ui`.
- [x] **Task 4.2:** `WrasseKit` package: `Wrasse.configure`, shake trigger, screenshot prompt,
  Pencil double-tap, key-window capture, Keychain token store — test: unit tests for the glue;
  manual verification for sensors and capture.
- [x] **Task 4.3:** Default form in SwiftUI from the Airframe tokens: thumbnail, PencilKit
  markup with blur, kind and severity, note with dictation, logs toggle, consent on first run,
  Send closes at once — test: snapshot tests via the CI baseline job; rulings' assertions.
  Split in four PRs: (1) the form's model, consent flow and colour palette; (2) the SwiftUI
  screens, strings and the UIKit presenter; (3) PencilKit markup with box and blur;
  (4) snapshot tests with the CI baseline job, rendered by an Xcode-built iOS host (a
  `swift test` run on macOS draws the Mac form and can't compile the colour catalogue).
- [ ] **Task 4.4:** `examples/ios` app wired to a dev Worker; flip the iOS cells of the step 4.1
  records to shipped; `arch-11` §3 and `arch-07` §9 audits recorded in the verification doc.
  Split in two PRs: (1) the example app (ADR 0012), its README for a local `wrangler dev`, and
  a CI build that launches it on the simulator and keeps screenshots; (2) the audits walked on
  a running build, then the iOS cells flipped to shipped.
- [ ] **Task 4.5:** Exit check: 10 real reports from a TestFlight build land with screenshots
  and the right commit.

### Phase 5: Triage CLI

- [ ] **Task 5.1:** `wrasse-cli.toml` (admin endpoint, sinks, token env names) and admin
  client.
- [ ] **Task 5.2:** `wrasse pull` into `.wrasse/inbox/{id}/` with `DIGEST.md`; the 7-day expiry
  warning — test: golden digest output.
- [ ] **Task 5.3:** `colonies`, `group`, `dismiss --reason`, `note`, `tester add|revoke`.

### Phase 6: MCP, sinks and pruning end to end

- [ ] **Task 6.1:** MCP on the Worker (`list_reports`, `get_report` with screenshot image
  content, `list_colonies`, `assign_colony`, `set_status`), read-only by default, `writes` +
  `preview` on mutating tools, audit log, `<untrusted-data>` fencing (arch-10).
- [ ] **Task 6.2:** `wrasse-sinks`: `IssueSink` trait and template rendering (default template
  from the spec) — test: golden rendered issues.
- [ ] **Task 6.3:** Montipora sink over REST: ticket create (project per app, risk from
  severity, `platform:<os>` tags, kind), attachment upload with the Wrasse attachment id as
  idempotency key, notes for later reports. **Depends on dalbrecht/monti ticket attachments
  (steps 2–5 of its plan).** Test: against a stub server built from Monti's OpenAPI.
- [ ] **Task 6.4:** GitHub Issues sink (attachments as links to an uploaded gist or the
  repo's issue assets, decided in the PR) and webhook sink (signed JSON).
- [ ] **Task 6.5:** `wrasse file {colony}`: sink write → confirm every attachment → `PATCH`
  `filed` → server prunes. A failed sink write leaves `triaged` — test: fault-injection
  across each step.
- [ ] **Task 6.6:** Saved triage prompt for Claude Code (`docs/triage-with-claude.md`).
- [ ] **Task 6.7:** Exit check: one session turns a week of reports into filed issues and
  dismissals with nothing left in `new`, and every filed report is a tombstone with no blobs.

### Phase 7: Android shell

- [ ] **Task 7.1:** Android cells of the Phase 4 records; Airframe Android emitter (Compose
  `DesignTokens`).
- [ ] **Task 7.2:** Library: shake via `SensorManager`, test-build notification trigger,
  `PixelCopy` capture, Keystore token store, `WorkManager` flush.
- [ ] **Task 7.3:** Compose form; `examples/android`; audits; flip Android cells to shipped.

### Phase 8: Web package

- [ ] **Task 8.1:** Web cells; Airframe CSS output.
- [ ] **Task 8.2:** Shortcut and preview-only floating button; DOM capture and
  `canvas.toBlob()` (WebGL `preserveDrawingBuffer` documented); IndexedDB `QueueStore`;
  `fetch` `Transport`; HTTP-only cookie token for previews.
- [ ] **Task 8.3:** Form as a native `<dialog>`; `examples/web`; audits; flip to shipped.

### Phase 9: Mac shell

- [ ] **Task 9.1:** Mac cells; `WrasseKit` macOS target: Help → Send Feedback,
  Cmd+Shift+F, `bitmapImageRepForCachingDisplay` capture (no screen-recording permission),
  AppKit sheet form, `examples/macos`; audits.

### Phase 10: Windows shell

- [ ] **Task 10.1:** ADR 0007 choosing the Windows binding: `uniffi-bindgen-cs`, a
  hand-written C ABI with C# P/Invoke, or (interim only, recorded as such) the web package in
  WebView2. Run the golden vectors through the chosen binding before any UI.
- [ ] **Task 10.2:** `Wrasse.WinUI`: Ctrl+Shift+F and Help menu, `RenderTargetBitmap`
  capture, Credential Locker token, Airframe WinUI resource dictionary, `examples/windows`;
  audits; flip to shipped.
- [ ] **Task 10.3:** Exit check: one deliberate bug reported from all five platforms lands in
  one colony.

### Phase 11: Hardening and open-source release

- [ ] **Task 11.1:** Tester management end to end; Cloudflare Access option for admin routes;
  retention cron verified against real D1/R2 (filed report leaves a tombstone and no blobs;
  revoked token refused).
- [ ] **Task 11.2:** Config reference generated from the `wrasse.toml` schema; README per
  crate and package; `docs/deploy-cloudflare.md`.
- [ ] **Task 11.3:** Publishing: crates.io (`wrasse-core`, `wrasse-runtime`, `wrasse-ffi`,
  `wrasse-server`, `wrasse-cli`, `wrasse-sinks`), Swift package tag, Maven Central
  (`dev.wrasse:wrasse`), npm (`@wrasse/web`), Worker bundle; the version fan-out enforced by
  the release script.
- [ ] **Task 11.4:** Make the repository public after a secrets scan of full history.
- [ ] **Task 11.5:** Verification doc `docs/wrasse-v1-verification.md` naming what was not
  verified; set the spec's status to Implemented.
- [ ] **Task 11.6:** Exit check: someone outside the c65 setup deploys Wrasse and receives a
  report from an example app using only the docs.

### Later (not in this plan)

Self-hosted host (`wrasse-standalone`: axum, SQLite, filesystem or S3, `cloudflared` tunnel
for device routes, Tailscale identity for admin), short screen recordings, crash-tool links,
"fixed in build N" notices to testers, automatic blackout of marked views.

## PR Map

| PR | Phases | Title | Depends on |
|----|--------|-------|------------|
| 1 | 0.1 | `docs: add spec, ADRs and implementation plan` | — |
| 2 | 0.2–0.6 (stack of 3) | `build: scaffold workspaces, gates and UIJig` | 1 |
| 3 | 1 (stack of 4) | `feat(core): report, redaction, drafts and queue policy` | 2 |
| 4 | 2 (stack of 3) | `feat(ffi): runtime, UniFFI, wasm and golden harnesses` | 3 |
| 5 | 3 (stack of 3) | `feat(server): pure server and Workers host` | 3 |
| 6 | 4 (stack of 3) | `feat(apple): iOS and iPadOS capture` | 4, 5 |
| 7 | 5 | `feat(cli): pull and triage commands` | 5 |
| 8 | 6 (stack of 3) | `feat(triage): MCP, sinks and prune on filing` | 7, Monti attachments |
| 9 | 7 | `feat(android): Android capture` | 6 |
| 10 | 8 | `feat(web): web capture package` | 6 |
| 11 | 9 | `feat(apple): Mac capture` | 6 |
| 12 | 10 | `feat(windows): Windows capture` | 6 |
| 13 | 11 | `chore(release): harden and publish v1` | 8–12 |

PRs 5 and 4 can proceed in parallel after PR 3; PRs 9–12 in any order after PR 6.

## Execution

- **Executor:** Claude Code sessions, one task stack per session, started from this file.
- **Workspace:** `git worktree add .claude/worktrees/<branch> -b <branch>` from the main
  checkout.
- **Progress:** tick tasks here in the same commit as the work; one status line on the
  tracking issue per phase.
- **Re-plan trigger:** any task that needs a change to the spec's architecture, a new ADR, or
  a platform narrowed out of a UI change: stop, update the spec or ADR, then resume.

## Open questions

- Where do `noted` ideas go: a Montipora planning ticket, a doc per app, or a Jesinia page?
- Windows binding (Task 10.1).
- GitHub sink attachments: GitHub has no public API for issue image uploads; decide in
  Task 6.4 between links to the admin API, a repository assets branch, or text only.
