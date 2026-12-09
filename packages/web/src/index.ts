// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * `@wrasse/web`: in-app feedback capture for web apps and previews.
 *
 * The Wrasse core runs here as WebAssembly (`crates/wrasse-wasm`, built into `../wasm` by
 * `make wasm`): call {@link loadCore} once, then create a {@link Wrasse}. The capture shell
 * (shortcut, DOM capture, IndexedDB queue and the `<dialog>` form) arrives in Phase 8 of the
 * implementation plan.
 *
 * @packageDocumentation
 */
import initialize, { type InitInput, PreparedReport, Wrasse } from "../wasm/wrasse_wasm.js";

export { PreparedReport, Wrasse };
export type { InitInput };

/**
 * The version of the feedback report schema this package sends (`schema` in every report).
 *
 * @example
 * ```ts
 * import { REPORT_SCHEMA_VERSION } from "@wrasse/web";
 * console.log(REPORT_SCHEMA_VERSION); // 1
 * ```
 */
export const REPORT_SCHEMA_VERSION = 1;

/** Which part of the core rejected a call. */
export type WrasseErrorKind = "config" | "draft";

/**
 * What every core call throws: an `Error` named `WrasseError` whose `message` says what is wrong
 * and what to do next. `code` is the core's stable code, the same on every platform.
 */
export interface WrasseError extends Error {
  readonly name: "WrasseError";
  readonly kind: WrasseErrorKind;
  /** Stable code, such as `invalid`, `unknown_draft` or `kind_not_offered`. */
  readonly code: string;
  /** The config field at fault, for config errors that name one; otherwise `null`. */
  readonly field: string | null;
}

/**
 * Tells a {@link WrasseError} from any other thrown value.
 *
 * @param error - What a `catch` received.
 * @returns Whether it is an error the core threw.
 *
 * @example
 * ```ts
 * try {
 *   new Wrasse(configJson);
 * } catch (error) {
 *   if (isWrasseError(error) && error.kind === "config") showConfigProblem(error.field, error.message);
 * }
 * ```
 */
export function isWrasseError(error: unknown): error is WrasseError {
  return error instanceof Error && error.name === "WrasseError" && "code" in error && "kind" in error;
}

let loading: Promise<void> | undefined;

/**
 * Loads the core's WebAssembly module. Call it once before creating a {@link Wrasse}; later
 * calls return the first call's promise, so the module is fetched and compiled only once.
 *
 * @param source - Where the module comes from. Leave it out in a browser: the module is fetched
 *   from beside this package's code. Pass its bytes or a compiled `WebAssembly.Module` where
 *   `fetch` cannot reach it, such as Node.
 * @returns Resolves once the core is ready.
 * @throws When the module cannot be fetched or compiled. The promise is forgotten then, so a
 *   later call tries again.
 *
 * @example
 * ```ts
 * import { loadCore, Wrasse } from "@wrasse/web";
 * await loadCore();
 * const wrasse = new Wrasse(JSON.stringify(config));
 * ```
 */
export function loadCore(source?: InitInput): Promise<void> {
  loading ??= initialize(source === undefined ? undefined : { module_or_path: source }).then(
    () => undefined,
    (error: unknown) => {
      loading = undefined;
      throw error;
    },
  );
  return loading;
}
