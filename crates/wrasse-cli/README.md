# wrasse-cli

`wrasse`, the triage command line. It runs on the operator's machine, reads
`wrasse-cli.toml`, talks to the server's admin API and, from Phase 6, files colonies through
issue sinks (spec: Triage). The server never holds tracker credentials.

## What is here

- `config`: loads and checks `wrasse-cli.toml`. The admin endpoint must be `https://`, or
  `http://` on `localhost`, `127.0.0.1` or `[::1]`, because the admin token goes in every
  request. Secrets are named by environment variable (`token_env`); a key such as `token` or
  `password` in the file is refused.
- `admin`: `AdminClient`, typed calls for every admin route (list and page reports, get one
  with its attachments, download an attachment, patch, colonies, testers). Errors keep the
  server's code, message and field, and say what to check next. Redirects are never followed.
- `http`: `UreqClient`, the HTTPS client (`ureq`, rustls with `ring`, like `wrasse-runtime`).
  It honours `HTTPS_PROXY` and `NO_PROXY`.
- `cli`: argument parsing and the commands. The binary only passes in the real environment
  and HTTP client.

## Install

```bash
cargo install --path crates/wrasse-cli
```

## Usage

Copy [`wrasse-cli.example.toml`](wrasse-cli.example.toml) to `wrasse-cli.toml` in the
directory you triage from, set the endpoint, export the admin token under the name
`token_env` gives, and check the connection:

```toml
[admin]
endpoint  = "https://wrasse.example.com"
token_env = "WRASSE_ADMIN_TOKEN"
```

```bash
export WRASSE_ADMIN_TOKEN=...   # the server's admin token
wrasse check                    # or: wrasse --config path/to/wrasse-cli.toml check
```

`check` prints the endpoint, the variable the token came from, the number of colonies and the
configured sinks. Exit codes: `0` success, `1` the command failed (the message says what to
fix), `2` a usage error.

The triage commands (`pull`, `colonies`, `group`, `file`, `dismiss`, `note`, `tester`) arrive
with Tasks 5.2 and 5.3 of the implementation plan.

## Development

```bash
cargo test -p wrasse-cli
```

`tests/admin_api.rs` routes the client's requests in process to `wrasse-server`'s handlers,
the same ones the Worker runs, so a change to the server's JSON that the client can't read
fails there. `tests/http_client.rs` runs `UreqClient` and the binary against a local stub
server.
