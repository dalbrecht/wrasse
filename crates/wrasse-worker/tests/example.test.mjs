// SPDX-License-Identifier: MIT OR Apache-2.0
// Holds wrangler.example.toml to working (Task 3.5): `wrangler deploy --dry-run` runs its build
// command and checks its bindings, without a Cloudflare account. The deploy guide promises this.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import assert from "node:assert/strict";

const crate = new URL("..", import.meta.url).pathname;
const wrangler = join(crate, "node_modules/.bin/wrangler");

test("builds and checks the example deployment without deploying", () => {
  const outdir = mkdtempSync(join(tmpdir(), "wrasse-dry-run-"));
  try {
    const output = execFileSync(
      wrangler,
      ["deploy", "--dry-run", "--config", join(crate, "wrangler.example.toml"), "--outdir", outdir],
      { cwd: crate, encoding: "utf8", stdio: "pipe", env: { ...process.env, CI: "1", WRANGLER_SEND_METRICS: "false" } },
    );
    assert.match(output, /--dry-run: exiting now/);
    assert.match(output, /env\.DB \(wrasse-example-db\)/);
    assert.match(output, /env\.BLOBS \(wrasse-example-attachments\)/);
    assert.match(output, /env\.WRASSE_CONFIG/);
  } finally {
    rmSync(outdir, { recursive: true, force: true });
  }
});

test("keeps the commented custom-domain route at the top level of the example", () => {
  // A key after a [table] header belongs to that table, so `routes` uncommented below [build]
  // would configure nothing. Step 6 of the deploy guide uncomments it.
  const lines = readFileSync(join(crate, "wrangler.example.toml"), "utf8").split("\n");
  const route = lines.findIndex((line) => /^# routes = /.test(line));
  const firstTable = lines.findIndex((line) => /^\[/.test(line));
  assert.ok(route >= 0, "the example has a commented routes line");
  assert.ok(route < firstTable, `routes is on line ${route + 1}, after the first table on line ${firstTable + 1}`);
});
