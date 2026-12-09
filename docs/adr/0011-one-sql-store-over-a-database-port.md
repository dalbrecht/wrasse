# ADR 0011: Write the SQL `MetaStore` once, over a small database port

- **Status:** Accepted
- **Date:** 2026-12-09
- **Related:** ADR 0002, ADR 0010, `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.4)
- **Supersedes:** —
- **Extends:** ADR 0002

## Context

Both hosts keep metadata in SQLite: D1 on Cloudflare, a SQLite file self-hosted (spec: Hosts).
They run the same `migrations/`, so they need the same SQL. If each host wrote its own
`MetaStore`, the SQL would exist twice. Code in `wrasse-worker` also only runs inside the
Workers runtime: `cargo test` can't run it, and native line coverage can't measure it.

The options were these:

1. One `MetaStore` per host, with its SQL in the host crate.
2. One `SqlMetaStore` in `wrasse-server`, generic over a `SqlDatabase` port with three
   methods: `query`, `execute` and an atomic `execute_batch`. Each host implements only the
   port.

## Decision

- `wrasse_server::sql` holds `SqlDatabase`, `SqlMetaStore<D>` and all of the SQL (option 2).
  Values cross the port as JSON values (`null`, integers, text), which is also what D1 takes
  and returns.
- Timestamps are stored as RFC 3339 UTC text with exactly three fractional digits. That way
  text order is time order, and conditional writes can compare `updated_at` as text.
- A conditional write is a single `UPDATE` or `DELETE` with the condition in its `WHERE`
  clause. Inserting a report and its attachment rows is one `execute_batch`. Deleting a report
  removes its attachment rows through `ON DELETE CASCADE`, so the host's database must enforce
  foreign keys. D1 always does. Self-hosted hosts set `PRAGMA foreign_keys = ON`.
- The crate's tests run the store contract (Task 3.3) against a real SQLite with the migration
  applied, so the SQL is covered by `make ci-rs`. The D1 adapter in `wrasse-worker` converts
  values only. It runs the same contract under `wrangler dev`.

## Consequences

- Gives up: per-host SQL tuning, such as D1-specific statements. A host that needs one
  overrides that method with its own `MetaStore` wrapper.
- `wrasse-server` now holds SQL text. It still does no I/O: the port runs the SQL.
- A database that returns integers as floats (JavaScript numbers) must convert integral
  values back to integers in its adapter. Otherwise the row decode reports the row as corrupt.
