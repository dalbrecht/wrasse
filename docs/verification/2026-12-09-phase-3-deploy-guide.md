# Phase 3 Task 3.5: example deployment and guide — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.5),
  `docs/guides/deploy-cloudflare.md`, `crates/wrasse-worker/wrangler.example.toml`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`crates/wrasse-worker/wrangler.example.toml`.** A complete deployment with placeholder
  names only (`wrasse-example-db`, `wrasse-example-attachments`, `example-app`, an all-zero
  database id, a commented host). It includes:
  - the `worker-build` build command;
  - the D1 binding, with `migrations/` as its migrations directory;
  - a private R2 bucket;
  - the hourly Cron Trigger;
  - `WRASSE_CONFIG`, in the spec's keys, with every default written out and the spec's email
    redaction rule.

  It holds no secrets. `crates/wrasse-worker/wrangler.toml` and `.wrangler/` are now
  gitignored, so a real configuration or local state can't be committed here.
- **`docs/guides/deploy-cloudflare.md`.** The steps, from creating the D1 database and R2
  bucket to applying migrations, setting the admin token as a secret, deploying, checking
  `/health` and enrolling a tester. It ends with troubleshooting for the `misconfigured`, 401
  and unknown-app responses.
- **`tests/example.test.mjs`.** Runs `wrangler deploy --dry-run` on the example. This runs the
  build command and checks the bindings without a Cloudflare account.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-js` | passes; the dry run builds the deploy build and lists the `DB`, `BLOBS` and `WRASSE_CONFIG` bindings, and a check keeps the commented `routes` above the first table, beside the 16 `wrangler dev` tests |
| `make ci-standards` | passes |

## Not verified

- **A real deployment.** Nothing was deployed to Cloudflare from this repository. The real
  deployment lives in the c65 deployment repository.
- **The guide's `wrangler d1 create`, `r2 bucket create`, `secret put` and `--remote`
  migration steps.** These need an account and were not run.
- **Parsing the example's `WRASSE_CONFIG` through the Worker.** The dry run doesn't start the
  Worker. The test configuration uses the same keys and is parsed on every `wrangler dev` run.
