# Phase 3 Task 3.4 part 3: Worker API, auth and Cron — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.4),
  `docs/specs/2026-12-08-wrasse-design.md` (Server, Configuration),
  `docs/verification/2026-12-09-phase-3-worker-stores.md`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **Routing (`route`).** Every route in the spec's table except `/mcp`, which is Task 6.1. Each
  route names its caller: anyone (`/health`), a tester (create report, upload attachment) or
  the admin (everything else). An unknown path gets 404. A known path with the wrong method
  gets 405 with an `Allow` header. Both use the spec's JSON error body.
- **Auth.** Tester routes use `authenticate_tester` with the bearer token. Admin routes use
  `StaticTokenAuth` with the `WRASSE_ADMIN_TOKEN` secret. A missing secret is a 500 with the
  `misconfigured` code. It never opens the admin routes.
- **Configuration (`config`).** The `WRASSE_CONFIG` variable is a TOML table in
  `wrangler.toml` with the spec's `wrasse.toml` keys. Unknown keys and an empty `apps` are
  refused. A bad redaction rule is refused too. Each error message names `wrangler.toml` as
  the place to fix it.
- **Ids and tokens (`ids`, `host`).** They are drawn from `crypto.getRandomValues`: ids are
  128 bits as hex after the prefix, and tokens are 256 bits as hex after `wrasse_`. If the
  runtime can't supply randomness, the request fails rather than minting a guessable token.
- **Responses.** Errors use the server's status, code and body, plus `Retry-After` when rate
  limited. Attachments are served with their stored MIME type, `Content-Disposition:
  attachment` and `nosniff`. A declared `Content-Length` over the limit is refused with 413
  before the body is read. Every body (report, attachment, admin JSON) is read chunk by chunk
  and refused with 413 as soon as the bytes read pass the limit, so a chunked body without a
  length can't make the Worker buffer more than the limit.
- **Logs.** A failed request logs one JSON line with the request id, the route template (never
  the path, whose ids come from the client), status and
  `ServerError::to_log`: the code and field name only for a client error, since its message can
  quote unredacted client input, and the full cause for a store failure.
- **Cron Trigger.** Each run expires stuck uploads, unreduced reports and tombstones, at most
  10 batches of 100 per kind. It logs one JSON line per batch.
- **Logging.** Every failed request logs one JSON line: request id (`cf-ray`), operation,
  status and the full error. Errors of 500 and up go to `console.error`.
- **Size budget.** The wasm must stay under 1 MiB gzipped. The test reads the built file. At
  this commit it is 2.65 MB raw and 0.86 MB gzipped. Workers allows 3 MB gzipped on the free
  plan.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-js` | passes; 16 Worker tests under `wrangler dev` (contract, auth, full report lifecycle, colonies, tester revoke, Cron expiry, 404/405, size budget, 413 for a declared and for a chunked oversized report) |
| `make ci-rs` | passes; workspace 6360 of 6372 lines; `wrasse-server` 100% |
| `make ci-standards` | passes |

The HTTP tests follow a report from start to finish:

1. Enrol a tester with the admin token.
2. Create the spec's example report with the tester token. A retry returns 200.
3. Upload its screenshot. The report moves to `new`.
4. List it, read it and download the file.
5. Group it into a colony, triage it, then dismiss it. It becomes a tombstone, its file is
   gone, and a further patch gets 409 `reduced`.
6. A second report never uploads. The Cron Trigger expires it, and the tombstone survives.
7. Revoke the tester. Its token is refused at once.

## Not verified

- **Real Cloudflare.** All of this ran in wrangler's local runtime with local D1 and R2. The
  deployment is Task 3.5.
- **Rate limiting and the attachment 413 over HTTP.** The server crate's unit tests cover rate
  limiting, and the body reader's unit tests cover the byte count; the HTTP tests don't send 61
  reports or a 20 MB attachment. wrangler's local proxy may add a length to the chunked test
  body, so that test shows a 413 but not which of the two checks gave it.
- **The `misconfigured` responses.** They aren't exercised, because the test config is always
  complete.
- **Size of the deploy build.** The budget is checked on the `contract` build, which is
  slightly larger.
- **The Cron Trigger's time limit.** With 10 rounds of 100 per kind, a run is expected to stay
  inside a Worker's CPU limit. A full backlog was not timed.
