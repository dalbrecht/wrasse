# wrasse-server

The Wrasse server's logic, written once and hosted by `wrasse-worker` on Cloudflare (and,
later, by a self-hosted binary). It has no I/O of its own: request handling, validation, the
report status machine and prune-on-reduce run over ports that each host implements
(ADR 0002, ADR 0010).

## What is here

- `status`: the report status machine (`uploading` → `new` → `triaged` → `filed`, `noted` or
  `dismissed`).
- `error`: `ServerError`, its HTTP status, stable code and the spec's JSON error body. A store
  failure's cause is kept for the log and left out of the body.
- `model`: the rows the server keeps, matching `migrations/0001_init.sql`, and the blob key
  layout.
- `ports`: `MetaStore`, `BlobStore` (async, not `Send`) and `Clock`.
- `contract`: `check_meta_store` and `check_blob_store`, the behaviour every store must keep.
  Each host runs them against its own stores, starting empty; the in-memory stores pass them
  in this crate's tests.
- `sql`: `SqlMetaStore`, the `MetaStore` for D1 and self-hosted SQLite, written once over the
  `SqlDatabase` port (ADR 0011). Its tests run the contract against a real SQLite with
  `migrations/` applied.
- `memory`: in-memory stores and a fixed clock for tests, plus a `block_on` for their
  always-ready futures.
- `config`: the limits and apps from `wrasse.toml` that the handlers read.
- `auth`: tester tokens, stored and looked up only as their SHA-256.
- `intake`: the device routes, `POST /v1/reports` and `PUT /v1/reports/{id}/attachments/{att_id}`.
- `admin`: the admin report routes (list, get, attachment, patch) and the `AdminAuth` port
  with its static-token scheme. A patch that moves a report to `filed`, `noted` or `dismissed`
  prunes it to a tombstone.
- `registry`: colonies (list, create) and testers (enrol with a one-time token, revoke).
- `expiry`: the scheduled deletes of reports stuck uploading, unreduced reports and old
  tombstones, in batches.
- `Server`: the ports and configuration that every handler takes. Handlers that mint ids or
  tokens also take an `IdSource`.

## Usage

Hosts implement the ports over their storage, build a `Server` per request and call the
handlers. A handler returns a value with `http_status()` and `to_body()`, or a `ServerError`
with `status()`, `retry_after_secs()` and `to_body()`:

```rust
let tester = wrasse_server::auth::authenticate_tester(&meta, authorization).await?;
let server = Server { meta: &meta, blobs: &blobs, clock: &clock, config: &config };
let created = wrasse_server::intake::create_report(&server, &tester, &body).await?;
respond(created.http_status(), created.to_body());
```

## Development

`make ci-rs` runs this crate's tests, including `tests/migrations.rs`, which applies the SQL
migrations to SQLite. Coverage for this crate must stay at 100%.
