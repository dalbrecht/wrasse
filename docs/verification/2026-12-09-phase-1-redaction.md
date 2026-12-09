# Phase 1 Task 1.2 redaction engine — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 1.2), spec "Core" item 4 and "Security and privacy"
- **Commit verified:** `946e1c1`

## Summary

`wrasse-core::redaction` adds a `Redactor`: built-in rules for emails, bearer tokens, API-key
shapes (Stripe, OpenAI-style, AWS, GitHub, Slack, Google, JWT), `key=value` secrets,
Luhn-checked card numbers and coordinate pairs rounded to 2 decimals, followed by an app's own
regex rules with literal replacements. `redact_report` covers the note, tags, route,
breadcrumbs, every string in `context.state` (with numeric `lat`/`lng`-style keys rounded) and
string feature flags. App rules are rejected when unnamed, empty, over 1,000 characters, over a
1 MB compiled size, unsupported by the `regex` crate, or matching the empty string.

## Tests run

Linux container, Rust 1.99.0.

| Suite | Command | Result |
|-------|---------|--------|
| Rust | `make ci-rs` | fmt and clippy `-D warnings` clean; wrasse-core 594 of 594 lines (100%); deny and audit ok |
| Golden | `make ci-golden` | 7 passed, including 18 built-in text cases, 3 app-rule cases, 7 invalid rule sets and one full report in `conformance/redaction/` |
| Dependency age | `make ci-deps` | 0 added versions (regex and its dependencies were already locked by the `jsonschema` dev-dependency) |
| Standards | `make ci-standards` | 20 pass, 1 warn, 0 fail |

## Known gaps

- Key-shaped fixture inputs start with a JSON `\u` escape (for the `no-secrets` lint, which has
  no allow-list) and share a line with a `trufflehog:ignore` marker (TruffleHog decodes the
  escape). The decoded strings are the real shapes.
- Redaction can lengthen a field (`a@b.c` becomes `[email]`), so validation runs after it.

## Not verified

- The log buffer is redacted through `redact_text` by the draft code in Task 1.4, not here.
- Server-side redaction (the same rules again on ingest) arrives with the server in a later phase.
- No other binding replays `conformance/redaction/` yet (Phase 2).
