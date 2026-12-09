// SPDX-License-Identifier: MIT OR Apache-2.0
// Runs the built Worker under `wrangler dev` with a fresh local D1 (migrations applied) and R2,
// then holds the D1 and R2 adapters to the store contract (Task 3.4). `pnpm run build` makes
// the `contract` build first.
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";

const crate = new URL("..", import.meta.url).pathname;
const config = join(crate, "tests/wrangler.toml");
const wrangler = join(crate, "node_modules/.bin/wrangler");
const state = mkdtempSync(join(tmpdir(), "wrasse-worker-"));
let server;
let baseUrl;

/** A port nothing is listening on. */
async function freePort() {
  return new Promise((resolve, reject) => {
    const probe = createServer();
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

/** Resolves once `wrangler dev` answers /health, or rejects with its output after a minute. */
async function waitForReady(output) {
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`${baseUrl}/health`);
      if (response.ok) return;
    } catch {
      // Not listening yet.
    }
    if (server.exitCode !== null) break;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`wrangler dev did not start; its output was:\n${output.join("")}`);
}

before(async () => {
  const persist = ["--persist-to", state];
  execFileSync(wrangler, ["d1", "migrations", "apply", "DB", "--local", "--config", config, ...persist], {
    stdio: "pipe",
    env: { ...process.env, CI: "1" },
  });
  const port = await freePort();
  baseUrl = `http://127.0.0.1:${port}`;
  const output = [];
  server = spawn(wrangler, ["dev", "--config", config, "--ip", "127.0.0.1", "--port", String(port), ...persist], {
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, CI: "1", WRANGLER_SEND_METRICS: "false" },
  });
  server.stdout.on("data", (chunk) => output.push(chunk.toString()));
  server.stderr.on("data", (chunk) => output.push(chunk.toString()));
  await waitForReady(output);
});

after(() => {
  server?.kill();
  rmSync(state, { recursive: true, force: true });
});

test("answers /health", async () => {
  const response = await fetch(`${baseUrl}/health`);
  assert.equal(response.status, 200);
  assert.deepEqual(await response.json(), { status: "ok" });
});

test("holds D1 and R2 to the store contract", async () => {
  const response = await fetch(`${baseUrl}/__contract`, { method: "POST" });
  const body = await response.json();
  assert.deepEqual(body, { passed: true });
});

test("fails a second contract run, because the stores are no longer empty", async () => {
  // Proves the run above really wrote to D1: the suite's first insert now finds its rows.
  const response = await fetch(`${baseUrl}/__contract`, { method: "POST" });
  assert.equal(response.status, 500);
  const body = await response.json();
  assert.equal(body.passed, false);
  assert.match(body.check, /\S/);
});

test("answers an unknown route with a JSON error", async () => {
  const response = await fetch(`${baseUrl}/nowhere`);
  assert.equal(response.status, 404);
  const body = await response.json();
  assert.equal(body.error.code, "not_found");
});
