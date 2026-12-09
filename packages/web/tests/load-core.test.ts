// SPDX-License-Identifier: MIT OR Apache-2.0
// Its own file, so the module starts unloaded: vitest gives every test file a fresh module graph.
import { readFile } from "node:fs/promises";
import { afterEach, describe, expect, it, vi } from "vitest";
import { loadCore, Wrasse } from "../src/index.js";

const MODULE_URL = new URL("../wasm/wrasse_wasm_bg.wasm", import.meta.url);

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("loadCore", () => {
  it("should_fetch_the_module_from_beside_the_package_and_retry_after_a_failure", async () => {
    // Node cannot fetch file URLs; a browser would fetch this one and get a broken module.
    const fetch = vi.fn<typeof globalThis.fetch>(() => Promise.resolve(new Response(new Uint8Array([0, 1, 2]))));
    vi.stubGlobal("fetch", fetch);

    await expect(loadCore()).rejects.toThrow();
    const [requested] = fetch.mock.calls.at(0) ?? [];
    expect(requested instanceof URL ? requested.href : requested).toBe(MODULE_URL.href);

    await expect(loadCore(await readFile(MODULE_URL))).resolves.toBeUndefined();
    expect(() => new Wrasse("{}")).toThrow(/Wrasse config/);
  });
});
