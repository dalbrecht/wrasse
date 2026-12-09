#!/usr/bin/env node
// SPDX-License-Identifier: MIT OR Apache-2.0
// Dependency age gate (sec-01 §5): fails when a registry version this change adds or upgrades in
// pnpm-lock.yaml or Cargo.lock was published less than --max-age-hours ago.
//
// Contract (read by .github/workflows/dep-age-gate.yml): exit 0 when every added version is old
// enough; exit 1 after writing one `<package>@<version>` per line to --offenders and then
// `<offenders>.done`; exit 2 on a lookup or usage error, with no `.done`, because an incomplete
// scan is not a rejection and must not enter the override path. Self-contained (Node built-ins
// only) so the gate can run the base branch's copy without installing anything.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const USER_AGENT = "wrasse-ci-dependency-age-gate";
const LOOKUP_CONCURRENCY = 8;

/** Registry packages under the `packages:` section of a pnpm v9 lockfile. */
export function parsePnpmLock(text) {
  const entries = [];
  let isInPackages = false;
  for (const line of text.split("\n")) {
    if (/^\S/.test(line)) {
      isInPackages = line.trimEnd() === "packages:";
      continue;
    }
    const key = isInPackages ? /^ {2}'?([^\s']+?)'?:\s*$/.exec(line)?.[1] : undefined;
    if (!key) continue;
    const separator = key.lastIndexOf("@");
    if (separator <= 0) continue;
    entries.push({ ecosystem: "npm", name: key.slice(0, separator), version: key.slice(separator + 1) });
  }
  return entries;
}

/** crates.io packages in a Cargo.lock; workspace members and git sources have no registry date. */
export function parseCargoLock(text) {
  return text
    .split(/^\[\[package\]\]$/m)
    .slice(1)
    .map((block) => ({
      name: /^name = "([^"]+)"$/m.exec(block)?.[1],
      version: /^version = "([^"]+)"$/m.exec(block)?.[1],
      source: /^source = "([^"]+)"$/m.exec(block)?.[1] ?? "",
    }))
    .filter((entry) => entry.name && entry.version && entry.source.startsWith("registry+"))
    .map(({ name, version }) => ({ ecosystem: "crates", name, version }));
}

const keyOf = (entry) => `${entry.ecosystem}:${entry.name}@${entry.version}`;

/** Versions present at head and absent at base, without duplicates. */
export function addedVersions(baseEntries, headEntries) {
  const baseKeys = new Set(baseEntries.map(keyOf));
  const seen = new Set();
  return headEntries.filter((entry) => {
    const key = keyOf(entry);
    if (baseKeys.has(key) || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/** Entries whose `publishedAt` is less than `maxAgeHours` before `now` (epoch milliseconds). */
export function findOffenders(entries, now, maxAgeHours) {
  const threshold = now - maxAgeHours * 3_600_000;
  return entries.filter((entry) => Date.parse(entry.publishedAt) > threshold);
}

function registryUrl(entry) {
  if (entry.ecosystem === "npm") return `https://registry.npmjs.org/${entry.name.replace("/", "%2F")}`;
  return `https://crates.io/api/v1/crates/${encodeURIComponent(entry.name)}/${encodeURIComponent(entry.version)}`;
}

function publishDate(entry, document) {
  return entry.ecosystem === "npm" ? document?.time?.[entry.version] : document?.version?.created_at;
}

/**
 * Looks up every added version's publish date and returns the ones younger than the threshold.
 * Throws when a date cannot be found, so a failed lookup never reads as "old enough".
 */
export async function checkDependencyAge({ added, fetchJson, now, maxAgeHours }) {
  const dated = [];
  for (let start = 0; start < added.length; start += LOOKUP_CONCURRENCY) {
    const batch = added.slice(start, start + LOOKUP_CONCURRENCY);
    const lookups = await Promise.all(
      batch.map(async (entry) => ({ entry, document: await fetchJson(registryUrl(entry)) })),
    );
    lookups.forEach(({ entry, document }) => {
      const publishedAt = publishDate(entry, document);
      if (!publishedAt || Number.isNaN(Date.parse(publishedAt))) {
        throw new Error(`no publish date for ${entry.ecosystem} ${entry.name}@${entry.version}`);
      }
      dated.push({ ...entry, publishedAt });
    });
  }
  const offenders = findOffenders(dated, now, maxAgeHours);
  return { checked: dated.length, offenders: offenders.map((entry) => `${entry.name}@${entry.version}`) };
}

/** The working tree's copy, so a local run checks what is about to be committed. */
function readWorkingTree(path) {
  return existsSync(path) ? readFileSync(path, "utf8") : "";
}

function readAt(ref, path) {
  try {
    return execFileSync("git", ["show", `${ref}:${path}`], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  } catch {
    return "";
  }
}

async function fetchJsonFromRegistry(url) {
  const response = await fetch(url, { headers: { "User-Agent": USER_AGENT, Accept: "application/json" } });
  if (!response.ok) throw new Error(`${url} answered HTTP ${response.status}`);
  return response.json();
}

function readArguments(argv) {
  const { values } = parseArgs({
    args: argv,
    options: {
      "max-age-hours": { type: "string", default: "72" },
      offenders: { type: "string", default: "" },
      base: { type: "string", default: process.env.BASE_REF ?? "origin/main" },
    },
  });
  const options = { maxAgeHours: Number(values["max-age-hours"]), offenders: values.offenders, base: values.base };
  if (!options.offenders || !(options.maxAgeHours > 0) || !options.base) {
    throw new Error("usage: dep-age-check.mjs --max-age-hours <n> --offenders <path> [--base <ref>]");
  }
  return options;
}

async function main() {
  const options = readArguments(process.argv.slice(2));
  const added = [
    ...addedVersions(
      parsePnpmLock(readAt(options.base, "pnpm-lock.yaml")),
      parsePnpmLock(readWorkingTree("pnpm-lock.yaml")),
    ),
    ...addedVersions(parseCargoLock(readAt(options.base, "Cargo.lock")), parseCargoLock(readWorkingTree("Cargo.lock"))),
  ];
  const result = await checkDependencyAge({
    added,
    fetchJson: fetchJsonFromRegistry,
    now: Date.now(),
    maxAgeHours: options.maxAgeHours,
  });
  if (result.offenders.length === 0) {
    console.log(
      `dep-age: ${result.checked} added version(s) since ${options.base}, all at least ${options.maxAgeHours} h old`,
    );
    return 0;
  }
  writeFileSync(options.offenders, `${result.offenders.join("\n")}\n`);
  writeFileSync(`${options.offenders}.done`, "");
  console.error(
    `dep-age: these versions were published less than ${options.maxAgeHours} h ago:\n` +
      result.offenders.map((offender) => `  ${offender}`).join("\n") +
      "\nWait until they are old enough, pin an older version, or follow the override in CONTRIBUTING.md.",
  );
  return 1;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  main().then(
    (code) => process.exit(code),
    (error) => {
      console.error(`dep-age: the scan did not complete: ${error.message}. Retry; this is not a rejection.`);
      process.exit(2);
    },
  );
}
