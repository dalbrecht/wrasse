# Wrasse — feedback capture spec

- **Status:** Accepted
- **Date:** 2026-12-08
- **Design history:** [Wrasse — Feedback Capture Spec](https://claude.ai/artifact/YE93PK4dzwSNNkWjiKggZf) (the working doc this file was cut from)

Wrasse gives app teams one capture flow on iOS, iPadOS, Android, Windows, Mac and web, one
server, and one command that turns a batch of tester notes into drafted issues. Reports
about the same problem are grouped into a **colony**, and each colony becomes one issue.

## Problem

TestFlight feedback is iOS only: a screenshot and a line of text, kept in App Store Connect,
with no quick way into a tracker. Android, Windows, Mac and web each need a different
channel, so feedback ends up scattered.

## Goals

- The same report format and capture flow on every platform.
- Capture in under 5 seconds: trigger, mark up the screenshot, type or dictate a note, send.
- Every report pinned to an exact build (version, build number, git commit) and screen.
- Works offline: reports queue and upload when the device reconnects.
- One command pulls every new report, groups duplicates and drafts issues for review.
- Only enrolled testers can file reports.
- Runs on Cloudflare first; the same code can be self-hosted later.
- Open source (MIT OR Apache-2.0): every deployment detail is configuration, not code.

## Non-goals (v1)

Build distribution (TestFlight, Play internal testing and direct downloads stay as they
are), crash and error monitoring (a crash tool can sit alongside; reports can link to it),
session replay video, a public support desk, and opt-in reporting from production users.

## Architecture

```
 iOS/iPadOS   Android   Windows   Mac   Web          (thin native shells)
      \          |         |       |    /
       +------ wrasse core (Rust: UniFFI / wasm) -----+   report, redaction, queue, upload
                         |  HTTPS + tester token
              wrasse server (Cloudflare Worker; later self-hosted)
                 |                         |
            metadata (D1)            files (R2)
                         |  admin API / MCP
              wrasse-cli  ·  an agent over MCP     (triage, on the operator's machine)
                         |
              issue sink: Montipora, GitHub Issues or a webhook
```

Shells own only the trigger, the screenshot and the form. The core builds, redacts and
queues each report. The server stores it until it is reduced. Triage groups reports into
colonies and files them through a sink.

## Report schema (v1)

Every platform sends the same `FeedbackReport`, built by the core and serialized as JSON.
Attachments upload separately and are referenced by id.

```json
{
  "schema": 1,
  "id": "01JF3K8Z9Q4V7M2N5P6R8T0W1X",
  "created_at": "2026-12-08T23:41:07Z",
  "kind": "bug",
  "severity": "annoying",
  "note": "Forecast card overlaps the tab bar after rotating",
  "tags": ["layout"],
  "app": { "id": "awayteam", "version": "1.4.0", "build": "212", "commit": "9f2c1ab", "channel": "testflight" },
  "platform": {
    "os": "ios", "os_version": "26.1", "device": "iPhone17,1", "locale": "en-US",
    "screen": { "w": 402, "h": 874, "scale": 3, "orientation": "landscape" },
    "theme": "dark"
  },
  "context": {
    "route": "forecast/detail",
    "breadcrumbs": ["home", "trip/abc", "forecast/detail"],
    "state": { "trip_id": "abc", "units": "imperial" },
    "feature_flags": { "new_cards": true }
  },
  "reporter": { "tester_id": "tst_01JF…" },
  "attachments": [
    { "id": "att_1", "type": "screenshot", "mime": "image/png", "bytes": 412880, "annotated": true },
    { "id": "att_2", "type": "logs", "mime": "text/plain", "bytes": 18220 }
  ]
}
```

| Field | Type | Rule |
| --- | --- | --- |
| `id` | ULID | Made on the device, so a retry never creates a duplicate |
| `created_at` | RFC 3339 | Passed in by the shell (the core never reads the clock) |
| `kind` | string | Default `bug`, `idea`, `ux`, `question`; each app sets its own list |
| `severity` | enum, optional | `blocker`, `annoying`, `cosmetic`; bugs only |
| `note` | string | At most 4,000 characters |
| `app.commit` | string | Short git SHA baked in at build time |
| `app.channel` | enum | `dev`, `testflight`, `play-internal`, `direct`, `web-preview` |
| `context.route` | string | Stable screen id from the shell's router, not a class name |
| `context.breadcrumbs` | string[] | Last 20 routes |
| `context.state` | object | App-chosen snapshot; at most 8 KB; redacted before send |
| `attachments[].type` | enum | `screenshot`, `logs`, `recording`, `file` |

New fields are optional and ignored by older readers; removing or renaming one is `schema: 2`.
A JSON Schema file and golden vectors are generated from the Rust types and committed.

## Core (Rust)

Wrasse follows the shared-core profile (`arch-07`): the core is pure and does no I/O.
`wrasse-core` owns the report model, validation, redaction, the log and breadcrumb buffers,
draft assembly, and the queue and retry *policy* as a state machine. Disk and network sit
behind ports: `wrasse-runtime` implements them for native builds (a file-backed queue and an
HTTP transport), and the web package implements them in TypeScript (IndexedDB and `fetch`).
The shells own only the trigger, the screenshot and the form UI.

What the core and its runtime provide:

1. **Log ring buffer:** the last 500 lines or 256 KB; shells forward their logs with `log_line`.
2. **Breadcrumbs:** `screen_changed(route)` on every navigation; the last 20 kept.
3. **State snapshot:** an app-registered provider returns a small JSON object at trigger time.
4. **Redaction:** every string field and the log buffer pass configured rules before anything
   leaves memory: emails, bearer tokens, API keys, card-like numbers, precise coordinates
   (rounded to 2 decimals), plus app rules.
5. **Offline queue:** finished reports are kept in a `QueueStore` (at most 50 reports or
   100 MB, oldest dropped first) and retried with backoff, honouring `Retry-After`. The policy
   is core; the store is a port.
6. **Upload:** two steps against the ingest API through a `Transport` port (native HTTP in
   `wrasse-runtime`, `fetch` on web, a fake in tests).

The facade is coarse and value-based (records, enums, strings). Ambient inputs (time, ids,
locale) are injected by the shell. `begin_report` freezes logs, breadcrumbs and state the
moment the trigger fires, before the form opens.

```rust
pub fn init(config: WrasseConfig) -> Result<(), WrasseError>;
pub fn set_state_provider(provider: Box<dyn StateProvider>);
pub fn screen_changed(route: String);
pub fn log_line(level: Level, message: String);
pub fn begin_report(now: Timestamp, id: ReportId) -> DraftId;
pub fn attach(draft: DraftId, kind: AttachmentKind, mime: String, bytes: Vec<u8>) -> Result<(), WrasseError>;
pub fn submit(draft: DraftId, form: FormInput) -> Result<ReportId, WrasseError>;
pub fn discard(draft: DraftId);
pub fn flush_queue(now: Timestamp) -> FlushOutcome;
pub fn queue_len() -> u32;
```

The native facade (`wrasse-ffi`) exposes these as methods on one `Wrasse` object built from
the config, with `init` as its constructor (ADR 0008).

`WrasseConfig` carries the endpoint, app id, version, build, commit, channel, tester token,
queue directory, redaction rules and enabled kinds. Nothing about a deployment is compiled in.

## Platform shells

| Platform | Trigger | Screenshot | Markup |
| --- | --- | --- | --- |
| iOS / iPadOS | Shake; a prompt after a system screenshot; Pencil double-tap on iPad | `UIGraphicsImageRenderer` + `drawHierarchy` on the key window | PencilKit over the image |
| Android | Shake (`SensorManager`); a persistent "Report" notification in test builds | `PixelCopy` of the window | Compose canvas layer |
| Windows | Ctrl+Shift+F; Help → Send Feedback | `RenderTargetBitmap` of the root (WinUI 3) | Ink canvas over the image |
| Mac | Cmd+Shift+F; Help → Send Feedback | `bitmapImageRepForCachingDisplay` on the content view (no screen-recording permission) | Draw layer; PencilKit where available |
| Web | Ctrl/Cmd+Shift+F; a floating button on preview deploys | DOM-to-image; `canvas.toBlob()` for canvas or WebGL (`preserveDrawingBuffer`) | Canvas layer |

**The default form, on every platform:** screenshot thumbnail (tap to mark up: pen, box,
arrow, blur), kind picker (Bug shows severity), note with system dictation, an "Include logs"
toggle (on by default), and Send, which closes at once while the core uploads in the
background. The first time it opens it states what will be sent. Apps can theme the form
at runtime (accent, corner radius, font; ADR 0006) or replace it entirely and drive the core API from their own UI.

**When it is active:** compiled into dev, TestFlight, Play internal, direct-download and
preview builds. In production builds it is off unless a tester token is present.

## Server

One server serves devices (tester token) and triage tools (admin credential). Versioned
under `/v1`, JSON, typed errors `{ "error": { "code", "message" } }`.

| Method | Path | Auth | Purpose |
| --- | --- | --- | --- |
| POST | `/v1/reports` | tester | Create from `FeedbackReport`; `201` with an upload path per attachment; the same `id` again returns `200` and changes nothing |
| PUT | `/v1/reports/{id}/attachments/{att_id}` | tester | Raw bytes to blob storage, at most 20 MB; the last one moves the report from `uploading` to `new`; the same attachment again returns `200`, and `410` means the report is already complete or reduced |
| GET | `/v1/reports` | admin | Filters `status`, `app`, `kind`, `since`, `build`; `cursor`, `limit` ≤ 100 |
| GET | `/v1/reports/{id}` | admin | One report with attachment metadata |
| GET | `/v1/reports/{id}/attachments/{att_id}` | admin | Streams the file. Attachment ids are unique only within a report, so the path names both (amended 2026-12-09, Task 3.2) |
| PATCH | `/v1/reports/{id}` | admin | `status`, `colony_id`, `issue_url`, `triage_note` |
| GET, POST | `/v1/colonies` | admin | List; create with a title |
| POST, DELETE | `/v1/testers`, `/v1/testers/{id}` | admin | Enrol (token returned once); revoke |
| POST | `/mcp` | admin | MCP: `list_reports`, `get_report` (screenshot as image content), `list_colonies`, `assign_colony`, `set_status` |
| GET | `/health` | none | Liveness |

**Status:** `uploading` → `new` → `triaged` → `filed`, `noted` or `dismissed`. The last three
are **reduced**.

**Limits:** 60 reports per hour per tester token; `POST /v1/reports` body ≤ 64 KB; over a
limit returns `429` with `Retry-After` or `413`.

### Storage

Metadata (testers, colonies, reports, attachments) lives in SQLite (D1 on Cloudflare);
files live in blob storage (R2) under `{app_id}/{yyyy}/{mm}/{report_id}/{att_id}.{ext}`.
Tokens are stored as SHA-256 hashes only. The bucket is private; files are read only
through the server.

### Retention: prune on reduce

Wrasse holds a report only until it is reduced. When a reduce succeeds the server deletes
its blobs and clears its note, payload, route and device fields, leaving a **tombstone**
(id, app, status, colony, issue link, timestamps). Filing copies screenshots and context
into the sink first; only a confirmed sink write lets the report be marked `filed`.

- Tombstones exist so a device retry cannot recreate a report; deleted after 30 days.
- Colonies keep only a title and issue link, so new reports can match a filed issue.
- Unreduced reports expire after 30 days; `wrasse pull` warns 7 days before.
- Reports stuck in `uploading` expire after 24 hours.

All four windows are configurable.

### Hosts

Server logic is one Rust crate behind ports (`MetaStore`, `BlobStore`, `AdminAuth`,
`Clock`). Hosts:

| Host | Runtime | Metadata | Files | Scheduled work |
| --- | --- | --- | --- | --- |
| Cloudflare (first) | `workers-rs` Worker | D1 | R2 | Cron Triggers |
| Self-hosted (later) | axum binary in one container image | SQLite file | Local directory or S3-compatible | In-process timer |

D1 is SQLite, so both hosts run the same migrations. A self-hosted server can publish only
the device routes through a Cloudflare Tunnel (`cloudflared` sidecar, ingress limited to
`^/v1/reports(/.*)?$`) and keep admin routes on a private network, trusting Tailscale
identity. Devices only know the configured base URL, so switching hosts is a DNS change.

## Triage

One pass turns every `new` report into reviewed issues: pull, group into colonies, draft,
the operator approves, file.

**CLI (`wrasse`):** `pull` (into `.wrasse/inbox/{id}/` plus `DIGEST.md`), `colonies`,
`group`, `file {colony}`, `dismiss {id} --reason`, `note {id}`, `tester add|revoke`.

**Sinks run on the triage side.** `IssueSink` lives in `wrasse-cli`, which reads the
`[[sinks]]` config; the server never holds tracker credentials, and trackers on private
networks (such as Montipora) stay reachable. Built in: Montipora, GitHub Issues, a generic
webhook.

**Montipora sink:** files as a dedicated agent actor with a write-scoped token. App →
project; colony title → ticket title; rendered template → ticket spec (the ticket starts in
`planning`); severity → risk (high, medium, low); platforms → `platform:<os>` resource tags;
kind → `agent` by default; a later report joining a filed colony → a note on that ticket.
Screenshots upload as Monti ticket attachments
([monti spec](https://github.com/dalbrecht/monti/blob/main/docs/specs/2026-12-08-ticket-attachments.md)),
with the Wrasse attachment id as the idempotency key. Monti is AGPL-3.0, so Wrasse talks to it
only over HTTP and never depends on its crates.

**Issue template:** Markdown per app with `{{colony.title}}`, `{{reports}}`, `{{build}}` and
similar fields; a default ships with Wrasse.

**Ideas and UX notes** are `noted` into a planning document by default; a note links to an
issue once it becomes work.

## Configuration

The server reads `wrasse.toml`; apps pass `WrasseConfig`; the CLI reads `wrasse-cli.toml`
(sinks, admin endpoint). Secrets are named by environment variable (`token_env`), never
written in a file.

```toml
[server]
base_url = "https://wrasse.example.com"
host = "cloudflare"            # cloudflare | standalone

[storage]
meta  = "d1"                    # d1 | sqlite
blobs = "r2"                    # r2 | fs | s3

[auth]
admin = "token"                 # token | cloudflare-access | oidc | tailscale

[limits]
reports_per_hour  = 60
max_attachment_mb = 20
max_note_chars    = 4000

[retention]
prune_on_reduce = true
unreduced_days  = 30
tombstone_days  = 30
uploading_hours = 24

[[apps]]
id    = "example"
name  = "Example"
kinds = ["bug", "idea", "ux", "question"]

[[redaction]]
name    = "email"
pattern = '[\w.+-]+@[\w-]+\.[\w.]+'
replace = "[email]"
```

| Trait | Built-ins | Used for |
| --- | --- | --- |
| `MetaStore` | D1, SQLite | Reports, colonies, testers |
| `BlobStore` | R2, filesystem, S3-compatible | Attachments |
| `AdminAuth` | Static token, Cloudflare Access, OIDC, Tailscale identity | Admin API and MCP |
| `IssueSink` | Montipora, GitHub Issues, webhook | Filing colonies (in `wrasse-cli`) |
| `Redactor` | Regex rules from config | Before upload and again on the server |

## Security and privacy

- Per-tester tokens in the platform keystore (Keychain, Android Keystore, Windows
  Credential Locker; an HTTP-only cookie on web previews); hashes on the server; revocation
  takes effect at once.
- The admin credential never ships in an app build.
- Redaction in the core and again on the server; testers redact screenshots themselves with
  blur and box in the markup step (automatic blackout of marked views is deferred).
- Consent text on first use; the logs toggle on every report.
- HTTPS only; private bucket; data deleted on reduce; rate limits and size caps per token.
- MCP tools fence report text in `<untrusted-data>`; writes carry a `writes` flag and
  `preview`, and every call is audit-logged (arch-10).

## Open questions

- Where do the planning documents for `noted` ideas live?
- Windows bindings: UniFFI has no first-party C# generator. Choose between
  `uniffi-bindgen-cs`, a hand-written C ABI with a C# P/Invoke wrapper, or the web shell in
  WebView2 as an interim (see the plan, Phase 3).
