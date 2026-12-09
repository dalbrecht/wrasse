# wrasse-wasm

The wasm-bindgen facade over `wrasse-core` for the `@wrasse/web` package (ADR 0009). It owns the
recorder (logs, breadcrumbs, drafts) and never panics: every failure is thrown as an `Error`
named `WrasseError` with the core's `kind`, stable `code` and, for config errors, `field`. The
offline queue is not here yet: the web package stores what `prepare` returns (issue #22).

## Usage

```ts
import { loadCore, Wrasse } from "@wrasse/web";

await loadCore();
const wrasse = new Wrasse(JSON.stringify(config)); // WrasseConfig
wrasse.screenChanged("/trips/abc");
wrasse.logLine("info", "loaded trip abc");
const draft = wrasse.beginReport(JSON.stringify(trigger)); // freezes logs, breadcrumbs, state
wrasse.attach(draft, "screenshot", "image/png", png, true);
const prepared = wrasse.prepare(draft, JSON.stringify({ kind: "bug", note: "Card overlaps" }));
// store prepared.reportJson and prepared.attachmentBytes(id) for each prepared.attachmentIds
wrasse.discard(draft);
```

## Development

- `src/facade.rs` holds the logic and its tests (`cargo test -p wrasse-wasm`); `src/wasm.rs`
  is compiled for `wasm32` only and maps it to JavaScript.
- `make wasm` builds the module into `packages/web/wasm` with the pinned wasm-bindgen CLI
  (`cargo install --locked wasm-bindgen-cli@<version in Cargo.lock>`). Commit the result.
- `make check-wasm` fails when the committed module differs from a cold build; `make ci-js` runs
  it, then `cargo clippy -p wrasse-wasm --target wasm32-unknown-unknown`, then the web tests.
