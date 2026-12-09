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
  back into integers. These are tested natively.
- `entry`: the fetch handler. So far it serves `GET /health`, plus `POST /__contract` in the
  `contract` build only. The API routes, auth and the expiry Cron Trigger come with Task 3.4
  part 3.

## Usage

Only the wasm build links the Workers runtime:

```bash
cargo install --locked worker-build@0.9.0
pnpm install
pnpm --filter @wrasse/worker run build   # the contract build, into build/contract
```

The example `wrangler.toml` and the deploy guide come with Task 3.5.

## Configuration

| Binding | Kind | Used for |
| --- | --- | --- |
| `DB` | D1 database with `migrations/` applied | Reports, attachments, colonies, testers |
| `BLOBS` | R2 bucket (private) | Attachment files |

## Development

- `make ci-js` runs clippy for the wasm target (with and without `contract`), builds the
  `contract` build, and runs `tests/worker.test.mjs`. That test starts `wrangler dev` with a
  fresh local D1, applies the migrations, and runs the store contract against D1 and R2
  through `POST /__contract`.
- `make ci-rs` tests `values` natively.
