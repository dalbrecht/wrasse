# @wrasse/web

In-app feedback capture for web apps and previews. The Wrasse core runs in the page as
WebAssembly (`wasm/`, built from `crates/wrasse-wasm`); the capture shell (keyboard shortcut,
DOM capture, the IndexedDB queue and the `<dialog>` form) arrives in Phase 8 of the plan.

## Installation

Not published yet. In this repository it is the `packages/web` workspace package.

## Usage

```ts
import { isWrasseError, loadCore, Wrasse } from "@wrasse/web";

await loadCore(); // fetches wasm/wrasse_wasm_bg.wasm from beside the package's code, once
try {
  const wrasse = new Wrasse(JSON.stringify(config));
} catch (error) {
  if (isWrasseError(error)) console.error(error.kind, error.code, error.field, error.message);
}
```

Where `fetch` cannot reach the module (Node, tests), pass its bytes: `loadCore(bytes)`.
See `crates/wrasse-wasm/README.md` for the recorder's calls.

## Configuration

`Wrasse` takes the same `WrasseConfig` JSON as the native shells. `queue_dir` names the
IndexedDB database the web queue will use; the core never opens it.

## Development

- `make ci-js` checks the committed module against a cold build, then lints, builds, audits and
  tests the workspace with coverage.
- `make wasm` rebuilds `wasm/` after a change to `crates/wrasse-core` or `crates/wrasse-wasm`.
