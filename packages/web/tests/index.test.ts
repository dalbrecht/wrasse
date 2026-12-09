// SPDX-License-Identifier: MIT OR Apache-2.0
import { describe, expect, it } from "vitest";
import { REPORT_SCHEMA_VERSION } from "../src/index.js";

describe("@wrasse/web", () => {
  it("should_send_schema_version_1_reports", () => {
    expect(REPORT_SCHEMA_VERSION).toBe(1);
  });
});
