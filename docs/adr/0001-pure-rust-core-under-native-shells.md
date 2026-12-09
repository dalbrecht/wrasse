# ADR 0001: Build Wrasse as a pure Rust core under thin native shells

- **Status:** Accepted
- **Date:** 2026-12-08
- **Related:** `docs/specs/2026-12-08-wrasse-design.md`, `arch-07` (shared-core profile)
- **Supersedes:** —
- **Extends:** —

## Context

Wrasse must produce the same report on iOS, iPadOS, Android, Windows, Mac and web, and its
first consumers are apps that already follow the shared-core profile (a Rust core with
UniFFI bindings for Apple and Android and a wasm build for the web, as in ironheart). The
capture UI has to feel native on each platform (`arch-11`): shake on phones, a menu item and
shortcut on desktops, the platform's own sheet and pencil tools.

Running the `arch-07` §8 decision tree: the product ships inside other native apps, so a web
app or PWA cannot host it; the same logic (schema, redaction, queue policy) runs on six
platforms and must agree byte for byte; each host app already links a Rust core. The profile
applies.

## Decision

- `wrasse-core` holds every rule that must agree across platforms: the report model and
  validation, redaction, log and breadcrumb buffers, draft assembly, and the queue and retry
  policy as a state machine. It does no I/O and reads no ambient state: the shell passes in
  time, ids and locale (T3).
- I/O sits behind ports. `wrasse-runtime` implements them for native builds (file-backed
  queue, HTTP transport); the web package implements them in TypeScript (IndexedDB, `fetch`).
- The facade is coarse and value-based (T4). `wrasse-ffi` exposes it through UniFFI for
  Swift and Kotlin; `wrasse-wasm` through wasm-bindgen. Generated bindings are committed and
  drift-gated from a cold build (T6).
- One golden-vector set under `conformance/` is replayed through every binding (T5).
- Shells (`platforms/apple`, `platforms/android`, `platforms/windows`, `packages/web`) own the
  trigger, the screenshot and the default form only.

## Consequences

- Gives up: a single UI codebase. The form is built five times; UIJig rulings and Airframe
  tokens (ADR 0005) keep the five honest, but each costs its own review (T10).
- Gives up: hot reload for shell work (T9); shells stay thin to limit the slow loop.
- Windows has no first-party UniFFI generator; the binding choice is open (plan, Phase 3).
- Host apps link one more Rust static library; its size is tracked per release.
