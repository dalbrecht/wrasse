# Wrasse

In-app feedback for testers on iOS, iPadOS, Android, Windows, Mac and web. A tester shakes
the phone, or presses a shortcut, marks up a screenshot and sends a note. The report arrives
with the exact build and screen it came from. A triage pass then groups duplicates and files
them as issues.

> **Status:** pre-alpha. The design is settled; the code is being built phase by phase.
> See the [spec](docs/specs/2026-12-08-wrasse-design.md) and the
> [implementation plan](docs/plans/2026-12-08-wrasse-implementation-plan.md).

## How it fits together

- **`wrasse-core`** (Rust) builds, redacts and queues every report the same way on every
  platform. Swift and Kotlin reach it through UniFFI, the web through wasm.
- **Platform packages** add a trigger, a screenshot and a default form that apps can theme or
  replace: `WrasseKit` (Apple), `dev.wrasse:wrasse` (Android), `Wrasse.WinUI` (Windows),
  `@wrasse/web`.
- **The server** runs as a Cloudflare Worker (D1 and R2), with a self-hosted option later.
  It keeps a report only until it is filed, noted or dismissed.
- **`wrasse` CLI and MCP** pull reports, group them into colonies and file them into
  Montipora, GitHub Issues or a webhook.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any
contribution intentionally submitted for inclusion in Wrasse by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional terms or
conditions.
