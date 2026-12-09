# ADR 0007: A blocking ureq transport with rustls and ring

- **Status:** Accepted
- **Date:** 2026-12-09
- **Related:** ADR 0001, `docs/specs/2026-12-08-wrasse-design.md` (Core, item 6),
  `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 2.1), issue #16
- **Supersedes:** —
- **Extends:** —

## Context

`wrasse-runtime` implements the core's `Transport` port for the native shells (iOS, iPadOS,
Mac, Android, Windows) behind UniFFI. The port is synchronous: the queue policy calls
`create_report` and `upload_attachment` and gets an answer back, and the shell decides which
thread a flush runs on. The library ships inside other people's apps, so its size, its build
requirements on mobile toolchains and its TLS stack all matter.

Monti, the sibling project, uses `reqwest` on `tokio` because it is an async server and CLI.
Wrasse's transport has no other async work to share a runtime with.

## Decision

- Use `ureq` 3 (blocking, no async runtime) with `default-features = false` and the
  `rustls-no-provider` and `rustls-webpki-roots` features.
- Install rustls's `ring` crypto provider explicitly. `ring` needs only a C compiler on the
  iOS, Android and Windows lanes; ureq's default `aws-lc-rs` provider adds the aws-lc-sys
  build, which needs cmake on some of those targets.
- Trust the bundled Mozilla roots (`webpki-roots`), not the platform verifier, so behaviour is
  the same on every platform (shared-core tenet: a platform difference is a bug).
- Never follow redirects, ignore proxy environment variables, and bound every request
  (10 s to connect, 120 s in all).

## Consequences

- No async runtime is linked into host apps, and the shells keep control of threading.
- **Gives up:** post-quantum key exchange. rustls deprecates its `ring` provider for this
  reason, so the call carries `#[allow(deprecated)]`; issue #16 tracks moving to `aws-lc-rs`
  once the mobile lanes build it cleanly.
- **Gives up:** alignment with Monti's HTTP stack (`reqwest`). The two never share code at
  this layer, so the cost is a second client to know.
- **Gives up:** enterprise TLS interception and system proxies. A device whose network
  requires a custom root or a proxy cannot upload; the bundled roots and `proxy(None)` are a
  deliberate choice to revisit if testers hit it.
