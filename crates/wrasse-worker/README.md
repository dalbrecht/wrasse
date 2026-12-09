# wrasse-worker

The Cloudflare Workers host for the Wrasse server (spec: Hosts). It binds D1 for metadata and
R2 for attachment files, and runs the handlers in `wrasse-server`. The adapters stay thin:
`wrasse_server::sql` holds the SQL (ADR 0011), and the handlers hold the logic.

## What is here

- `d1`: D1 as the SQL store's `SqlDatabase`. Values convert to and from JavaScript, and a
  batch runs as one D1 transaction.
- `r2`: R2 as the `BlobStore`. The MIME type is stored as the object's content type, and
  deletes go in batches of 1000 keys.
- `values`: the conversions with logic of their own, such as turning D1's whole-number floats
  back into integers.
- `route`: method and path to a route and who may call it. Misses become 404, or 405 with an
  `Allow` header.
- `config`: reads the `WRASSE_CONFIG` variable, which uses the spec's `wrasse.toml` keys, into
  the server's configuration. Unknown keys are refused.
- `ids` and `host`: ids and tester tokens from `crypto.getRandomValues` (128-bit ids, 256-bit
  tokens prefixed `wrasse_`), and the clock from `Date.now()`.
- `query`: the list routes' query parameters.
- `entry`: the fetch handler for every route in the spec except `/mcp` (Task 6.1), and the expiry Cron
  Trigger, which runs up to 10 batches of 100 per kind on each run. Every failed request logs
  one JSON line with the request id (the `cf-ray` header), the operation and the full error.
  The `contract` build also serves `POST /__contract`.

`route`, `config`, `ids`, `query` and `values` are tested natively. `d1`, `r2`, `host` and
`entry` run only in wasm and are tested over HTTP under `wrangler dev`.

## Usage

Only the wasm build links the Workers runtime:

```bash
cargo install --locked worker-build@0.9.0
pnpm install
pnpm --filter @wrasse/worker run build   # the contract build, into build/contract
```

To deploy, start from `wrangler.example.toml` and follow
[the deploy guide](../../docs/guides/deploy-cloudflare.md).

## Configuration

| Binding | Kind | Used for |
| --- | --- | --- |
| `DB` | D1 database with `migrations/` applied | Reports, attachments, colonies, testers |
| `BLOBS` | R2 bucket (private) | Attachment files |
| `WRASSE_CONFIG` | Variable (a TOML table) | `limits`, `retention`, `apps` and `redaction`, keyed as in the spec's `wrasse.toml`; `apps` is required |
| `WRASSE_ADMIN_TOKEN` | Secret | The admin bearer token for the admin routes |

```toml
[[vars.WRASSE_CONFIG.apps]]
id = "example"

[vars.WRASSE_CONFIG.limits]
reports_per_hour = 60

[triggers]
crons = ["17 * * * *"]
```

A missing binding, variable or secret makes requests fail with 500 and the `misconfigured`
code. The message names what to fix.

## Development

- `make ci-js` runs clippy for the wasm target, with and without `contract`, then builds the
  `contract` build and runs `tests/worker.test.mjs`. That test does the following:
  - starts `wrangler dev` with a fresh local D1 and applies the migrations;
  - runs the store contract against D1 and R2;
  - drives the API as a device and a triage tool would;
  - fires the Cron Trigger;
  - checks that the wasm stays under its size budget (1 MiB gzipped).

  `tests/example.test.mjs` runs `wrangler deploy --dry-run` on `wrangler.example.toml`.
- `make ci-rs` tests the native modules.
