// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * `@wrasse/web`: in-app feedback capture for web apps and previews.
 *
 * The capture shell (shortcut, DOM capture, IndexedDB queue and the `<dialog>` form) arrives in
 * Phase 8 of the implementation plan; the core reaches this package through wasm in Phase 2.
 *
 * @packageDocumentation
 */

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
