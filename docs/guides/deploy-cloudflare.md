# Deploy the Wrasse server on Cloudflare

This guide sets up the Wrasse server as a Cloudflare Worker with D1 for metadata and R2 for
attachment files (spec: Hosts). It uses placeholder names throughout. Keep your real
`wrangler.toml` in your own deployment repository, not in this one.

## What you need

- A Cloudflare account with Workers, D1 and R2 enabled.
- The Rust toolchain pinned in `rust-toolchain.toml`, with the `wasm32-unknown-unknown` target.
- `worker-build` 0.9.0: `cargo install --locked worker-build@0.9.0`.
- Node 22 and pnpm. Run `pnpm install` at the repository root; it installs the pinned
  `wrangler` into `crates/wrasse-worker`.
- `wrangler login`, or a `CLOUDFLARE_API_TOKEN` with Workers, D1 and R2 edit rights.

The commands below run from `crates/wrasse-worker`, with `npx wrangler` resolving the pinned
version.

## 1. Copy the example configuration

```bash
cp wrangler.example.toml wrangler.toml
```

Replace each placeholder as you go: the `wrasse-example-*` names, the `example-app` app, the
all-zero database id and the host in angle brackets. `wrangler.toml` is yours to keep; the
example stays as the reference.

## 2. Create the D1 database and apply the migrations

```bash
npx wrangler d1 create wrasse-example-db
```

Copy the printed `database_id` into `wrangler.toml`, then apply `migrations/`:

```bash
npx wrangler d1 migrations apply wrasse-example-db --remote
```

Run the same command after every Wrasse upgrade that adds a migration, before deploying it.

## 3. Create the R2 bucket

```bash
npx wrangler r2 bucket create wrasse-example-attachments
```

Leave the bucket private. Do not add a public domain or `r2.dev` access, because files are read
only through the server.

## 4. List your apps

Under `[[vars.WRASSE_CONFIG.apps]]`, give each app that sends reports its `id`. The id is the
`app.id` its builds put in every report. Add `kinds` only to change the default four. The other
tables (`limits`, `retention` and `redaction`) use the spec's `wrasse.toml` keys. The Worker
refuses an unknown key and names it in the error, so a typo fails loudly rather than being
ignored.

## 5. Set the admin token

Generate a long random token, save it in your password manager, then store the same value as
a secret. Save it first: Cloudflare never shows a secret again once it is set. It never goes in
a file.

```bash
WRASSE_ADMIN_TOKEN="$(openssl rand -hex 32)"
echo "$WRASSE_ADMIN_TOKEN"   # copy this into your password manager now
printf '%s' "$WRASSE_ADMIN_TOKEN" | npx wrangler secret put WRASSE_ADMIN_TOKEN
```

Step 7 uses `$WRASSE_ADMIN_TOKEN`; in a new shell, set it again from your password manager.
`wrasse-cli` and agents send the token as `Authorization: Bearer <token>` on the admin routes.
To rotate it, generate and save a new one, put it, and update the clients.

## 6. Deploy

To serve the API on your own host, first uncomment `routes` in `wrangler.toml` and set your
domain; the deploy creates the custom domain. Then deploy:

```bash
npx wrangler deploy
```

Check that the Worker answers on that host:

```bash
curl https://<wrasse.example.com>/health
```

The response is `{"status":"ok"}`. The Cron Trigger runs the expiries every hour, at minute 17.
Its log lines show under the Worker's logs, with `"operation": "expire"`.

## 7. Enrol testers

Each tester gets a token for one app. The token is shown once:

```bash
curl -X POST https://<wrasse.example.com>/v1/testers \
  -H "Authorization: Bearer $WRASSE_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"app_id": "example-app", "name": "<tester name>"}'
```

Replace `<tester name>` with who the tester is. Put the returned `token` in that tester's build
configuration (`WrasseConfig`). To revoke it, send `DELETE /v1/testers/{id}`. The token stops working at once.

## Troubleshooting

- **500 with `"code": "misconfigured"`.** A binding, `WRASSE_CONFIG` or the admin secret is
  missing or wrong. The message names which one; fix it in `wrangler.toml` or with
  `wrangler secret put`, then deploy again.
- **401 on admin routes.** The bearer token doesn't match `WRASSE_ADMIN_TOKEN`.
- **400 naming `app_id`.** The app is not in `[[vars.WRASSE_CONFIG.apps]]`.

## Checking the example without an account

`make ci-js` runs `wrangler deploy --dry-run` on `wrangler.example.toml`. That builds the Worker
and checks the configuration without touching Cloudflare.
