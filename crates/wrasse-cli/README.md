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
- `pull`: `wrasse pull`, the inbox and `DIGEST.md` (below).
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

### Pull

```bash
wrasse pull                 # every open report, into ./.wrasse/inbox
wrasse pull --app awayteam  # one app's reports
wrasse pull --inbox /tmp/inbox
```

`pull` copies every open report (`new` and `triaged`) into `.wrasse/inbox/{id}/`:
`report.json` (the report as the server sent it, payload included), and each uploaded
attachment as `attachments/{attachment id}.{png,jpg,txt,json,...}`. Then it writes
`.wrasse/inbox/DIGEST.md`, which lists the reports by app, oldest first, with links to
their files.

- Running it again fetches only attachments that are missing or the wrong size.
- A report directory whose report is no longer open (filed, noted, dismissed or expired) is
  removed, so local copies don't outlive the server's prune-on-reduce. With `--app`, only
  that app's directories are considered. Directories `pull` didn't write are left alone.
- The server deletes an unreduced report `unreduced_days` after it arrives (30 by default; set
  `[retention] unreduced_days` in `wrasse-cli.toml` if the server uses another value).
  Reports within 7 days of that are flagged at the top of the digest and on standard error.
- Everything the device or tester wrote (build, device, screen, notes) appears in the digest
  inside `<untrusted-data>`, for the agent that reads it.
- The inbox gets a `.gitignore` of `*`, so tester data is never committed.

The other triage commands (`colonies`, `group`, `file`, `dismiss`, `note`, `tester`) arrive
with Task 5.3 of the implementation plan.

## Development

```bash
cargo test -p wrasse-cli
```

`tests/support` routes the client's requests in process to `wrasse-server`'s handlers, the
same ones the Worker runs, so a change to the server's JSON that the client can't read fails
the tests. `tests/admin_api.rs` drives a report through it, and `tests/pull.rs` pulls from it
into a temporary inbox. `tests/digest.rs` compares the digest with
`tests/golden/DIGEST.md.golden`; after a deliberate format change, regenerate that with
`WRASSE_UPDATE_GOLDEN=1 cargo test -p wrasse-cli --test digest` and review the diff.
`tests/http_client.rs` runs `UreqClient` and the binary against a local stub server.
