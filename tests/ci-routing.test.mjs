// SPDX-License-Identifier: MIT OR Apache-2.0
// Holds the CI routing table to its promise: every tracked file runs at least one lane, and
// every lane is a make target and a CI job (plan Task 0.5).
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { matchesGlob } from "node:path";
import { test } from "node:test";
import assert from "node:assert/strict";

const root = new URL("..", import.meta.url).pathname;

/** Parses the routing table's `lane:` and `  - "glob"` lines into a map of lane → globs. */
function readRoutingTable() {
  const lanes = new Map();
  let lane;
  for (const line of readFileSync(`${root}.github/ci/routing.yml`, "utf8").split("\n")) {
    const laneMatch = /^([a-z][a-z0-9-]*):/.exec(line);
    const globMatch = /^\s+-\s+"([^"]+)"/.exec(line);
    if (laneMatch) {
      lane = laneMatch[1];
      lanes.set(lane, []);
    } else if (globMatch && lane) {
      lanes.get(lane).push(globMatch[1]);
    }
  }
  return lanes;
}

const lanes = readRoutingTable();
const laneNames = [...lanes.keys()].filter((name) => name !== "shared");

test("should_route_every_tracked_file_to_a_lane", () => {
  const files = execFileSync("git", ["ls-files"], { cwd: root, encoding: "utf8" }).split("\n").filter(Boolean);
  const globs = [...lanes.values()].flat();
  const unrouted = files.filter((file) => !globs.some((glob) => matchesGlob(file, glob)));
  assert.deepEqual(unrouted, [], "add these paths to a lane in .github/ci/routing.yml");
});

test("should_have_a_make_target_for_every_lane", () => {
  const makefile = readFileSync(`${root}Makefile`, "utf8");
  const missing = laneNames.filter((name) => !new RegExp(`^ci-${name}:`, "m").test(makefile));
  assert.deepEqual(missing, [], "add a ci-<lane> target to the Makefile");
});

test("should_run_every_lane_in_ci_and_in_make_ci", () => {
  const workflow = readFileSync(`${root}.github/workflows/ci.yml`, "utf8");
  const makefile = readFileSync(`${root}Makefile`, "utf8");
  const ciTarget = /^ci:([^#\n]*)/m.exec(makefile)?.[1] ?? "";
  const missingJobs = laneNames.filter((name) => !workflow.includes(`make ci-${name}`));
  const missingFromMakeCi = laneNames.filter((name) => !ciTarget.split(/\s+/).includes(`ci-${name}`));
  assert.deepEqual(missingJobs, [], "add a job that runs make ci-<lane> to .github/workflows/ci.yml");
  assert.deepEqual(missingFromMakeCi, [], "add ci-<lane> to the ci target in the Makefile");
});
