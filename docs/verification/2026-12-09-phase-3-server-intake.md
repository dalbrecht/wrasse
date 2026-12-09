# Phase 3 Task 3.2 part 2: report intake — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-09
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.2), spec
  sections Server and Storage, ADR 0002, ADR 0010
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

This is the second of four PRs for Task 3.2. It adds the device routes, written against the
ports from part 1.

- **`auth`.** `hash_token` gives the lowercase hex SHA-256 that `testers.token_hash` stores.
  `authenticate_tester` reads `Authorization: Bearer <token>` and refuses a missing, unknown
  or revoked token with `401`.
- **`config`.** `ServerConfig` carries the limits (60 reports an hour, 20 MB attachments,
  64 KB bodies by default) and the apps with their kinds.
- **`intake::create_report` (`POST /v1/reports`).**
  - It refuses a body over the limit (`413`) or one that is not UTF-8.
  - It validates the report with wrasse-core, then checks the app, the kind, the reporter
    and the declared attachment sizes (`400` or `413`).
  - The same id from the same tester returns `200` and changes nothing; the answer lists the
    uploads still due. An id that another tester's report already has is refused.
  - A new report counts against the tester's hourly limit. Over it, the answer is `429` with
    the seconds until the oldest report leaves the window. A retry is never limited.
  - A new report is stored as `uploading` with one attachment row and blob key per declared
    attachment, or as `new` when it has none, and answers `201` with an upload path for each
    attachment.
- **Server-side redaction.** `ServerConfig` carries a compiled `wrasse_core` `Redactor`
  (built-ins plus `[[redaction]]`; `Redactor::default()` is the built-ins alone). Every new
  report is redacted before it is stored, and the stored payload is the redacted report
  re-serialized, not the body as sent, so an old or faulty client cannot persist an address or
  token (Codex review on PR #27). A report that redaction grows past the body limit gets `413`, and one whose field it grows
  past that field's limit (the note's 4000 characters) gets `400`, so neither reaches the
  store's column checks as a retryable failure.
- **`intake::put_attachment` (`PUT /v1/reports/{id}/attachments/{att_id}`).**
  - It refuses bytes over the limit (`413`), or a count unlike the declared size (`400`).
  - It answers `404` for another tester's report or an unknown attachment, and `410` once
    the report is complete or reduced.
  - It stores the bytes with the declared MIME type. An attachment already stored returns
    `200` without writing again. The last one moves the report to `new`.
  - It judges completion on the rows as stored after its own mark, not on its first read,
    and a retry of a stored attachment judges it again. Two uploads racing on one report
    therefore cannot both miss the move to `new`, and a move to `new` that failed is
    finished by the device's retry (Codex review on PR #27).
- **`MemoryMetaStore` additions.** It gains tester rows, the rate-limit query and
  `hide_next_report_reads`, which simulates a concurrent insert so the race between the
  existence check and the insert is tested.
- **Dependencies.** `sha2` 0.11.3 is added. `block-buffer` is pinned to 0.12.1 because
  0.12.2 is inside the 72-hour age gate.

## Checks run

| Check | Result |
| --- | --- |
| `cargo test -p wrasse-server` | 56 unit tests and 19 migration tests pass |
| `make ci-rs` | passes; `wrasse-server` 1126 of 1126 lines covered (floor 100%) |
| `make ci-deps DEP_AGE_BASE=origin/main` | 7 added versions, all at least 72 h old |

## Not verified

- No HTTP host calls these handlers yet; routing, headers (`Retry-After`) and body reading
  come in Task 3.4. The client transport's expectations (`200`/`201` on create; `200`, `201`
  or `204` on upload; `410` meaning complete) were read from `wrasse-runtime` and matched,
  not run end to end.
- The rate limit's count and the insert are two calls, so two simultaneous new reports from
  one tester can both pass at the limit. The cost is one report over the limit, so it is
  accepted.
