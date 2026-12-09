// SPDX-License-Identifier: MIT OR Apache-2.0
// The 72-hour dependency age gate (sec-01 §5): which versions a change adds, and which are too young.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  addedVersions,
  checkDependencyAge,
  findOffenders,
  parseCargoLock,
  parsePnpmLock,
} from "../scripts/dep-age-check.mjs";

const PNPM_LOCK = `lockfileVersion: '9.0'

importers:

  .:
    devDependencies:
      eslint:
        specifier: 9.39.5
        version: 9.39.5

packages:

  '@eslint/js@9.39.5':
    resolution: {integrity: sha512-abc}
    engines: {node: '>=18'}

  eslint@9.39.5:
    resolution: {integrity: sha512-def}

snapshots:

  '@eslint/js@9.39.5': {}

  eslint@9.39.5(jiti@2.0.0):
    dependencies:
      '@eslint/js': 9.39.5
`;

const CARGO_LOCK = `version = 4

[[package]]
name = "serde"
version = "1.0.228"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "abc"

[[package]]
name = "wrasse-core"
version = "0.0.0"

[[package]]
name = "forked"
version = "0.1.0"
source = "git+https://example.com/forked#abc"
`;

test("should_read_registry_packages_from_the_pnpm_lock_packages_section_only", () => {
  assert.deepEqual(parsePnpmLock(PNPM_LOCK), [
    { ecosystem: "npm", name: "@eslint/js", version: "9.39.5" },
    { ecosystem: "npm", name: "eslint", version: "9.39.5" },
  ]);
});

test("should_read_only_crates_io_packages_from_cargo_lock", () => {
  assert.deepEqual(parseCargoLock(CARGO_LOCK), [{ ecosystem: "crates", name: "serde", version: "1.0.228" }]);
});

test("should_report_only_versions_the_head_adds_or_upgrades", () => {
  const base = [{ ecosystem: "npm", name: "eslint", version: "9.39.4" }];
  const head = [
    { ecosystem: "npm", name: "eslint", version: "9.39.5" },
    { ecosystem: "npm", name: "globals", version: "17.13.0" },
  ];
  assert.deepEqual(addedVersions(base, [...head, ...base]), head);
});

test("should_flag_versions_published_less_than_the_threshold_ago", () => {
  const now = Date.parse("2026-12-09T00:00:00Z");
  const entries = [
    { ecosystem: "npm", name: "old", version: "1.0.0", publishedAt: "2026-12-05T00:00:00Z" },
    { ecosystem: "npm", name: "young", version: "2.0.0", publishedAt: "2026-12-07T00:00:01Z" },
  ];
  assert.deepEqual(
    findOffenders(entries, now, 72).map((entry) => `${entry.name}@${entry.version}`),
    ["young@2.0.0"],
  );
});

test("should_look_up_npm_and_crates_publish_dates_from_their_registries", async () => {
  const requested = [];
  const fetchJson = async (url) => {
    requested.push(url);
    if (url.startsWith("https://registry.npmjs.org/")) return { time: { "9.39.5": "2026-01-01T00:00:00Z" } };
    return { version: { created_at: "2026-12-08T23:00:00Z" } };
  };
  const result = await checkDependencyAge({
    added: [
      { ecosystem: "npm", name: "@eslint/js", version: "9.39.5" },
      { ecosystem: "crates", name: "serde", version: "1.0.228" },
    ],
    fetchJson,
    now: Date.parse("2026-12-09T00:00:00Z"),
    maxAgeHours: 72,
  });
  assert.deepEqual(requested, [
    "https://registry.npmjs.org/@eslint%2Fjs",
    "https://crates.io/api/v1/crates/serde/1.0.228",
  ]);
  assert.deepEqual(result.offenders, ["serde@1.0.228"]);
});

test("should_fail_closed_when_a_registry_has_no_publish_date", async () => {
  await assert.rejects(
    checkDependencyAge({
      added: [{ ecosystem: "npm", name: "ghost", version: "1.0.0" }],
      fetchJson: async () => ({ time: {} }),
      now: 0,
      maxAgeHours: 72,
    }),
    /no publish date for npm ghost@1.0.0/,
  );
});

test("should_refuse_a_pnpm_lock_whose_packages_are_indented_differently", () => {
  const reindented = PNPM_LOCK.replace(/^ {2}(\S)/gm, "    $1");
  assert.throws(() => parsePnpmLock(reindented), /unsupported pnpm-lock.yaml layout/);
});

test("should_refuse_a_pnpm_lock_of_an_unknown_lockfile_version", () => {
  assert.throws(() => parsePnpmLock(PNPM_LOCK.replace("'9.0'", "'6.0'")), /lockfileVersion '9.0'/);
});

test("should_treat_a_missing_pnpm_lock_as_no_packages", () => {
  assert.deepEqual(parsePnpmLock(""), []);
});

test("should_refuse_a_cargo_lock_package_it_cannot_read", () => {
  const mangled = CARGO_LOCK.replace('name = "serde"', 'name="serde"');
  assert.throws(() => parseCargoLock(mangled), /unsupported Cargo.lock layout/);
});
