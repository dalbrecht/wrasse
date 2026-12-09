# ADR 0002: Write the server once in Rust and host it on Workers first

- **Status:** Accepted
- **Date:** 2026-12-08
- **Related:** `docs/specs/2026-12-08-wrasse-design.md`, ADR 0001
- **Supersedes:** —
- **Extends:** ADR 0001

## Context

The server must run on Cloudflare (Worker, D1, R2) now and self-hosted (a container with
SQLite and a filesystem or S3 store) later, from the same code. It validates the same
`FeedbackReport` the clients build. Ironheart's server is a TypeScript Worker with a wasm
module; following it here would give Wrasse two server implementations once self-hosting
arrives.

## Decision

- `wrasse-server` holds the request handling, validation, status machine, retention and
  pruning as pure logic over ports: `MetaStore`, `BlobStore`, `AdminAuth`, `Clock`. It reuses
  `wrasse-core`'s schema types, so client and server cannot disagree on a field.
- `wrasse-worker` hosts it on Cloudflare with `workers-rs`: D1 for `MetaStore`, R2 for
  `BlobStore`, Cron Triggers for scheduled pruning. This host ships first.
- `wrasse-standalone` (axum, SQLite, filesystem or S3) comes later and reuses the same crate
  and the same SQL migrations, since D1 is SQLite.
- Contract tests run every `MetaStore`/`BlobStore` implementation against one suite.

## Consequences

- Gives up: alignment with ironheart's TypeScript Worker and its Vitest pool tooling; Wrasse
  tests the Worker host with `wrangler dev` integration tests instead (T10).
- `workers-rs` lags the TypeScript runtime for new Cloudflare features; anything missing is
  isolated in `wrasse-worker`.
- Wasm size limits on Workers apply; the server build is size-checked in CI.
