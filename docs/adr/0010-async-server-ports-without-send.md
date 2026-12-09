# ADR 0010: Make the server's store ports async, without a `Send` bound

- **Status:** Accepted
- **Date:** 2026-12-09
- **Related:** ADR 0002, `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 3.2)
- **Supersedes:** —
- **Extends:** ADR 0002

## Context

ADR 0002 puts the server's logic in `wrasse-server` behind `MetaStore`, `BlobStore`,
`AdminAuth` and `Clock` ports. The core's own ports (`QueueStore`, `Transport`) are
synchronous, because native shells can block. The server's first host cannot block:
`workers-rs` exposes D1 and R2 only as futures, and those futures are not `Send`, because a
Worker isolate is single-threaded. The self-hosted host (axum, later) runs on tokio, where a
task spawned with `tokio::spawn` must be `Send`.

The options were these:

1. Sync ports. These cannot be implemented on Workers.
2. A sans-IO design, where handlers return effects for the host to run. Each handler would
   become a state machine, a large cost for what are mostly single store calls.
3. Async ports with a `Send` bound. D1 and R2 futures could not satisfy it.
4. Async ports without a `Send` bound, as native `async fn` in traits.

## Decision

- The store ports are traits with native `async fn` methods and no `Send` bound (option 4).
  `Clock` stays synchronous.
- Handlers are `async fn`s generic over the ports. They hold no state between calls, so they
  are pure apart from the port calls.
- `wrasse_server::memory` provides in-memory stores and a fixed clock, plus a `block_on` that
  polls a ready future. Unit tests use these, and Task 3.3's contract suite holds every host's
  stores to the same behaviour.

## Consequences

- Gives up: spawning server work onto a multi-threaded tokio runtime. The standalone host
  will serve each request on a `LocalSet` or a current-thread runtime, or add a `Send`
  variant of the ports then (T10).
- Gives up: object safety. The ports are used as generics (`impl MetaStore`), not
  `dyn MetaStore`, which also keeps dispatch static in the Worker's wasm.
- The `async_fn_in_trait` lint is allowed in `ports.rs`, with the reason stated beside it.
