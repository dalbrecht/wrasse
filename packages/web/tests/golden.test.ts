// SPDX-License-Identifier: MIT OR Apache-2.0
// Replays the language-neutral golden vectors in conformance/ through the WebAssembly binding,
// the same files the Rust, Swift and Kotlin harnesses replay (`make golden`). It covers what the
// facade exposes: config validation and the draft trace up to the finished report.
import { readdir, readFile } from "node:fs/promises";
import { beforeAll, describe, expect, it } from "vitest";
import { loadCore, type PreparedReport, Wrasse } from "../src/index.js";

const CONFORMANCE = new URL("../../../conformance/", import.meta.url);
const MODULE_URL = new URL("../wasm/wrasse_wasm_bg.wasm", import.meta.url);

type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
type JsonObject = Record<string, Json>;

interface Step extends JsonObject {
  op: string;
}

async function vectors(relative: string): Promise<[string, JsonObject][]> {
  const directory = new URL(`${relative}/`, CONFORMANCE);
  const names = (await readdir(directory)).filter((name) => name.endsWith(".json")).sort();
  expect(names, `no golden vectors in conformance/${relative}`).not.toHaveLength(0);
  return Promise.all(
    names.map(async (name): Promise<[string, JsonObject]> => {
      const text = await readFile(new URL(name, directory), "utf8");
      return [name, JSON.parse(text) as JsonObject];
    }),
  );
}

function text(object: JsonObject, key: string): string {
  const value = new Map(Object.entries(object)).get(key);
  if (typeof value !== "string") throw new Error(`expected a string at ${key}`);
  return value;
}

function thrown(action: () => unknown): unknown {
  try {
    action();
  } catch (error) {
    return error;
  }
  throw new Error("expected the call to throw");
}

function replay(wrasse: Wrasse, steps: Step[]): PreparedReport {
  let draft: bigint | undefined;
  const open = (): bigint => {
    if (draft === undefined) throw new Error("a step needs a draft before begin_report");
    return draft;
  };
  for (const step of steps) {
    switch (step.op) {
      case "screen_changed":
        wrasse.screenChanged(text(step, "route"));
        break;
      case "log_line":
        wrasse.logLine(text(step, "level"), text(step, "message"));
        break;
      case "begin_report":
        draft = wrasse.beginReport(JSON.stringify(step.trigger));
        break;
      case "attach": {
        const bytes = new Uint8Array(Number(step.bytes));
        const annotated = typeof step.annotated === "boolean" ? step.annotated : undefined;
        const attach = (): void => {
          wrasse.attach(open(), text(step, "kind"), text(step, "mime"), bytes, annotated);
        };
        if (typeof step.error === "string") {
          expect(thrown(attach)).toMatchObject({ code: step.error });
        } else {
          attach();
        }
        break;
      }
      case "submit":
        return wrasse.prepare(open(), JSON.stringify(step.form));
      default:
        throw new Error(`unknown draft step ${step.op}`);
    }
  }
  throw new Error("the trace never submits");
}

describe("golden vectors through the wasm binding", () => {
  beforeAll(async () => {
    await loadCore(await readFile(MODULE_URL));
  });

  it("should_accept_every_valid_golden_config", async () => {
    for (const [name, vector] of await vectors("config/valid")) {
      expect(() => {
        new Wrasse(JSON.stringify(vector)).free();
      }, name).not.toThrow();
    }
  });

  it("should_reject_every_invalid_golden_config_naming_its_field", async () => {
    for (const [name, vector] of await vectors("config/invalid")) {
      const expected = vector.error as JsonObject;
      expect(
        thrown(() => new Wrasse(JSON.stringify(vector.config))),
        name,
      ).toMatchObject({
        kind: "config",
        code: expected.code,
        field: expected.field ?? null,
      });
    }
  });

  it("should_replay_every_golden_draft_trace_to_the_same_report", async () => {
    for (const [name, vector] of await vectors("drafts")) {
      const wrasse = new Wrasse(JSON.stringify(vector.config));
      const prepared = replay(wrasse, vector.steps as Step[]);
      const expected = vector.expected as JsonObject;
      expect(JSON.parse(prepared.reportJson), name).toEqual(expected.report);
      const logs = prepared.attachmentBytes(prepared.attachmentIds.at(-1) ?? "");
      expect(new TextDecoder().decode(logs), name).toBe(expected.logs);
      prepared.free();
      wrasse.free();
    }
  });
});
