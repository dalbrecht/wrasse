# Phase 5 Task 5.1: wrasse-cli.toml and the admin client — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 5.1),
  `docs/specs/2026-12-08-wrasse-design.md` (Triage, Configuration), `crates/wrasse-cli/README.md`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`wrasse-cli.toml`** (`config`): `[admin]` with `endpoint` and `token_env`, and
  `[[sinks]]` with `name`, `type` (montipora, github or webhook), an optional `token_env`,
  `apps`, and any other keys kept as the sink's settings for Phase 6. The endpoint must be
  `https://`, or `http://` on a loopback host. Every `token_env` must be an environment
  variable name. A secret written in the file (`token`, `password`, `secret`, `api_key`,
  `apikey` or `authorization`) is refused with the fix. An example ships as
  `crates/wrasse-cli/wrasse-cli.example.toml`, and a test loads it.
- **Admin client** (`admin`): typed calls for every admin route (list a page, follow every
  page with a 1,000-page stop, get one report, download an attachment, patch, list and create
  colonies, enrol and revoke testers) over an `HttpClient` port. Path segments and query
  values are percent-encoded. Errors keep the server's code, message and field, and name the
  next step. A `401`/`403` points at `admin.token_env`; a redirect is refused, not followed.
  An enrolled tester's token stays out of `Debug`.
- **`UreqClient`** (`http`): the same `ureq` and rustls `ring` stack as `wrasse-runtime`,
  with no redirects, a 10 s connect and 120 s total timeout, and a 32 MiB answer cap.
- **`wrasse check`**: loads the config, reads the token, lists colonies and prints the
  endpoint, the variable, the colony count and the sinks. Exit codes are 0, 1 (with the fix)
  and 2 (usage).

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-cli`: 29 unit, 2 in-process server, 5 stub server, 2 binary, 1 doc | pass |
| `tests/admin_api.rs`: enrol, two reports through intake, paging with `limit=1`, detail, attachment bytes, colony, triage, file to a tombstone, revoke, refusals and a wrong token, all against `wrasse-server`'s handlers | pass |
| `make ci-rs` (fmt, clippy `-D warnings`, tests, coverage, deny, audit) | pass; coverage unchanged in strict crates (100%), workspace 99.8% |

## Not verified

- **A deployed server.** The client ran against `wrasse-server`'s handlers in process and a
  local stub, not against a Worker under `wrangler dev` or Cloudflare. The routing in between
  is the Worker's, which `make ci-js` covers on its own.
- **HTTPS and proxies.** The stub tests use plain HTTP on 127.0.0.1. TLS goes through the
  same agent setup as `wrasse-runtime`, and proxy settings from the environment were not
  exercised.
- **Sink settings.** Sinks are parsed and checked, but nothing reads their settings until
  Phase 6.
