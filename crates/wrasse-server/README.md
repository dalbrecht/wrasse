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
- `memory`: in-memory stores and a fixed clock for tests, plus a `block_on` for their
  always-ready futures.

The handlers arrive in the following Task 3.2 PRs.

## Usage

Hosts implement the ports over their storage and call the handlers. Tests use the in-memory
stores:

```rust
use wrasse_server::memory::{MemoryMetaStore, block_on};
use wrasse_server::ports::MetaStore;

let store = MemoryMetaStore::new();
assert_eq!(block_on(store.report("01JF3K8Z9Q4V7M2N5P6R8T0W1X")).unwrap(), None);
```

## Development

`make ci-rs` runs this crate's tests, including `tests/migrations.rs`, which applies the SQL
migrations to SQLite. Coverage for this crate must stay at 100%.
