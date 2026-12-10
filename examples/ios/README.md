# Away Team: the Wrasse iOS example

A small crew-roster app that carries WrasseKit the way a real app does. Shake the device (or
tap **Report a Problem**) to open the capture form, mark up the screenshot, and send a report
to a Wrasse server. Use it to walk the form on a simulator or device, and as a reference for
wiring Wrasse into an app: the whole integration is `AwayTeam/ExampleWrasse.swift`.

## What you need

- A Mac with Xcode 16 or later and the Rust toolchain from `rust-toolchain.toml`.
- `make xcframework` run once from the repository root, so the package links the Rust core
  for the simulator and devices.
- A Wrasse server. The quickest is a local `wrangler dev`, below.

## Run a local server

From `crates/wrasse-worker`, following [the deploy guide](../../docs/guides/deploy-cloudflare.md)
but with local storage instead of Cloudflare's:

1. `cp wrangler.example.toml wrangler.toml`, then rename the app `example-app` to `awayteam`.
2. Install the build tools once: `cargo install --locked worker-build@0.9.0` and
   `pnpm install`. `wrangler dev` runs the build itself.
3. Apply the migrations to the local D1: `npx wrangler d1 migrations apply wrasse-example-db --local`.
4. Put an admin token in `.dev.vars` (it is gitignored), for example
   `printf 'WRASSE_ADMIN_TOKEN=%s\n' "$(openssl rand -hex 32)" > .dev.vars`.
5. `npx wrangler dev`. The server answers on `http://localhost:8787`.
6. Create a tester and copy the `token` it returns:

   ```bash
   curl -X POST http://localhost:8787/v1/testers \
     -H "Authorization: Bearer $(sed -n 's/^WRASSE_ADMIN_TOKEN=//p' .dev.vars)" \
     -H 'Content-Type: application/json' \
     -d '{"app_id": "awayteam", "name": "Simulator"}'
   ```

## Run the app

Open `AwayTeam.xcodeproj` and run the **AwayTeam** scheme on a simulator. In **Settings**:

- **Server** defaults to `http://localhost:8787`, which the simulator reaches on your Mac. A
  device can't use your Mac's address over plain HTTP: Wrasse accepts `http://` only for
  `localhost`, `127.0.0.1` and `[::1]`. On a device, enter an `https://` server with a trusted
  certificate, such as a Worker deployed with
  [the deploy guide](../../docs/guides/deploy-cloudflare.md) or an HTTPS tunnel to `wrangler dev`.
- **Tester token**: paste the token from step 6 and tap **Enrol**. Without a token, Wrasse
  stays off, which is how production builds ship.

Then shake (**Device > Shake** in the simulator), take a screenshot, or tap **Report a
Problem**. The report lists under `GET /v1/reports` on the server.

To run on a device, choose your own team under **Signing & Capabilities**; the repository
carries no team id.

## How CI uses it

`make ios-example` builds the app for the simulator, unsigned, with the commit in its
Info.plist (`WRASSE_COMMIT`). CI then launches it on the iPhone 16 simulator and uploads
screenshots of the running app as the `example-screenshots` artifact. See ADR 0012 for why the
project is kept by hand.
