// SPDX-License-Identifier: MIT OR Apache-2.0
import { readFile } from "node:fs/promises";
import { beforeAll, describe, expect, it } from "vitest";
import { isWrasseError, loadCore, REPORT_SCHEMA_VERSION, Wrasse } from "../src/index.js";

// Node has no fetch for file URLs, so the tests hand the core its bytes.
const MODULE_URL = new URL("../wasm/wrasse_wasm_bg.wasm", import.meta.url);

const CONFIG = JSON.stringify({
  endpoint: "https://wrasse.example.com",
  app: { id: "com.example.app", version: "1.0", build: "1", commit: "abc1234", channel: "web-preview" },
  queue_dir: "indexeddb:wrasse",
});

const REPORT_ID = "01JF3K8Z9Q4V7M2N5P6R8T0001";

function trigger(id: string): string {
  return JSON.stringify({
    now: "2026-12-09T10:00:00Z",
    id,
    platform: {
      os: "web",
      os_version: "Firefox 150",
      device: "desktop",
      locale: "en-US",
      screen: { w: 1440, h: 900, scale: 2, orientation: "landscape" },
      theme: "light",
    },
    state: { contact: "ann@example.com" },
  });
}

function thrown(action: () => unknown): unknown {
  try {
    action();
  } catch (error) {
    return error;
  }
  throw new Error("expected the call to throw");
}

describe("@wrasse/web", () => {
  beforeAll(async () => {
    await loadCore(await readFile(MODULE_URL));
  });

  it("should_send_schema_version_1_reports", () => {
    expect(REPORT_SCHEMA_VERSION).toBe(1);
  });

  it("should_load_the_core_once_and_reuse_it", async () => {
    await expect(loadCore()).resolves.toBeUndefined();
  });

  it("should_prepare_a_redacted_report_and_keep_the_draft_until_discarded", () => {
    const wrasse = new Wrasse(CONFIG);
    wrasse.screenChanged("/trips/abc");
    wrasse.logLine("info", "loaded trip abc for ann@example.com");
    const draft = wrasse.beginReport(trigger(REPORT_ID));
    wrasse.attach(draft, "screenshot", "image/png", new Uint8Array([1, 2, 3]), true);

    const prepared = wrasse.prepare(
      draft,
      JSON.stringify({ kind: "bug", severity: "blocker", note: "stuck", include_logs: true }),
    );

    expect(prepared.reportId).toBe(REPORT_ID);
    const report = JSON.parse(prepared.reportJson) as { schema: number; context: { route: string } };
    expect(report.schema).toBe(REPORT_SCHEMA_VERSION);
    expect(report.context.route).toBe("/trips/abc");
    expect(prepared.reportJson).not.toContain("ann@example.com");
    expect(prepared.attachmentIds).toEqual(["att_1", "att_2"]);
    expect(prepared.attachmentBytes("att_1")).toEqual(new Uint8Array([1, 2, 3]));
    expect(new TextDecoder().decode(prepared.attachmentBytes("att_2"))).not.toContain("ann@example.com");
    expect(prepared.attachmentBytes("att_9")).toBeUndefined();
    expect(wrasse.openDrafts).toBe(1);
    wrasse.discard(draft);
    expect(wrasse.openDrafts).toBe(0);
    prepared.free();
    wrasse.free();
  });

  it("should_throw_a_config_error_naming_the_field", () => {
    const error = thrown(() => new Wrasse(CONFIG.replace("https://", "ftp://")));
    expect(isWrasseError(error)).toBe(true);
    expect(error).toMatchObject({ name: "WrasseError", kind: "config", code: "invalid", field: "endpoint" });
  });

  it("should_throw_draft_errors_with_stable_codes_and_no_field", () => {
    const wrasse = new Wrasse(CONFIG);
    expect(thrown(() => wrasse.beginReport("{"))).toMatchObject({
      kind: "draft",
      code: "invalid_trigger",
      field: null,
    });
    expect(
      thrown(() => {
        wrasse.logLine("fatal", "boom");
      }),
    ).toMatchObject({ code: "invalid_level" });
    const draft = wrasse.beginReport(trigger(REPORT_ID));
    expect(thrown(() => wrasse.prepare(draft, JSON.stringify({ kind: "rant" })))).toMatchObject({
      code: "kind_not_offered",
    });
    expect(
      thrown(() => {
        wrasse.attach(draft + 1n, "file", "text/plain", new Uint8Array([1]), undefined);
      }),
    ).toMatchObject({ code: "unknown_draft" });
    wrasse.free();
  });

  it("should_tell_wrasse_errors_from_other_errors", () => {
    expect(isWrasseError(new Error("other"))).toBe(false);
    expect(isWrasseError("WrasseError")).toBe(false);
    const named = new Error("renamed");
    named.name = "WrasseError";
    expect(isWrasseError(named)).toBe(false);
  });
});
