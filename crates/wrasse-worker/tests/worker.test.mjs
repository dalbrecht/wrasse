// SPDX-License-Identifier: MIT OR Apache-2.0
// Runs the built Worker under `wrangler dev` with a fresh local D1 (migrations applied) and R2:
// first the store contract against the D1 and R2 adapters, then the API over HTTP, as a device
// and a triage tool use it, and the expiry Cron Trigger (Task 3.4). `pnpm run build` makes the
// `contract` build first. The tests run in order and share one server.
import { spawn, execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";

const crate = new URL("..", import.meta.url).pathname;
const config = join(crate, "tests/wrangler.toml");
const wrangler = join(crate, "node_modules/.bin/wrangler");
const state = mkdtempSync(join(tmpdir(), "wrasse-worker-"));
const adminToken = randomBytes(24).toString("hex");
const report = JSON.parse(readFileSync(join(crate, "../../conformance/reports/valid/spec-example.json"), "utf8"));
const screenshot = Buffer.from("not really a png, but the server stores bytes as given");
let server;
let baseUrl;
let tester;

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
  const flags = [
    "--ip",
    "127.0.0.1",
    "--port",
    String(port),
    "--test-scheduled",
    "--var",
    `WRASSE_ADMIN_TOKEN:${adminToken}`,
  ];
  server = spawn(wrangler, ["dev", "--config", config, ...flags, ...persist], {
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

/** Calls the API with a bearer token; a JSON body is sent as JSON. */
async function call(method, path, { token, body, headers = {} } = {}) {
  const init = { method, headers: { ...headers } };
  if (token) init.headers.authorization = `Bearer ${token}`;
  if (body instanceof Uint8Array) init.body = body;
  else if (body !== undefined) {
    init.body = JSON.stringify(body);
    init.headers["content-type"] = "application/json";
  }
  const response = await fetch(`${baseUrl}${path}`, init);
  const type = response.headers.get("content-type") ?? "";
  const payload = type.includes("json") ? await response.json() : Buffer.from(await response.arrayBuffer());
  return { status: response.status, headers: response.headers, body: payload };
}

test("refuses admin routes without the admin token", async () => {
  assert.equal((await call("GET", "/v1/reports")).status, 401);
  const wrong = await call("GET", "/v1/reports", { token: "not-the-token" });
  assert.equal(wrong.status, 401);
  assert.equal(wrong.body.error.code, "unauthorized");
});

test("enrols a tester and shows the token once", async () => {
  const enrolled = await call("POST", "/v1/testers", {
    token: adminToken,
    body: { app_id: "awayteam", name: "Ada" },
  });
  assert.equal(enrolled.status, 201);
  assert.match(enrolled.body.id, /^tst_[0-9a-f]{32}$/);
  assert.match(enrolled.body.token, /^wrasse_[0-9a-f]{64}$/);
  tester = enrolled.body;
});

test("takes a report and its attachment from a device", async () => {
  delete report.reporter;
  report.attachments = [{ id: "att_1", type: "screenshot", mime: "image/png", bytes: screenshot.length }];
  const created = await call("POST", "/v1/reports", { token: tester.token, body: report });
  assert.equal(created.status, 201);
  assert.equal(created.body.status, "uploading");
  const retried = await call("POST", "/v1/reports", { token: tester.token, body: report });
  assert.equal(retried.status, 200);

  const path = `/v1/reports/${report.id}/attachments/att_1`;
  const uploaded = await call("PUT", path, { token: tester.token, body: screenshot });
  assert.equal(uploaded.status, 200);
  assert.equal(uploaded.body.status, "new");
});

test("refuses a device without a valid tester token", async () => {
  assert.equal((await call("POST", "/v1/reports", { body: report })).status, 401);
  assert.equal((await call("POST", "/v1/reports", { token: adminToken, body: report })).status, 401);
});

test("stops reading a report body sent without a length once it passes the limit", async () => {
  // A chunked body declares no Content-Length, so only counting the bytes as they arrive
  // keeps the Worker from buffering it whole.
  const chunk = new Uint8Array(16 * 1024).fill(0x20);
  let sent = 0;
  const body = new ReadableStream({
    pull(controller) {
      if (sent >= 8) controller.close();
      else {
        sent += 1;
        controller.enqueue(chunk);
      }
    },
  });
  const response = await fetch(`${baseUrl}/v1/reports`, {
    method: "POST",
    headers: { authorization: `Bearer ${tester.token}`, "content-type": "application/json" },
    body,
    duplex: "half",
  });
  assert.equal(response.status, 413);
  const payload = await response.json();
  assert.equal(payload.error.code, "payload_too_large");
});

test("refuses a declared length over the limit", async () => {
  const oversized = await call("POST", "/v1/reports", {
    token: tester.token,
    body: new Uint8Array(64 * 1024 + 1),
  });
  assert.equal(oversized.status, 413);
  assert.equal(oversized.body.error.code, "payload_too_large");
});

test("lists, reads and serves the report to a triage tool", async () => {
  const page = await call("GET", "/v1/reports?app=awayteam&status=new&limit=10", { token: adminToken });
  assert.equal(page.status, 200);
  assert.deepEqual(
    page.body.reports.map((listed) => listed.id),
    [report.id],
  );

  const detail = await call("GET", `/v1/reports/${report.id}`, { token: adminToken });
  assert.equal(detail.status, 200);
  assert.equal(detail.body.contents.note, report.note);
  assert.deepEqual(
    detail.body.attachments.map((attachment) => attachment.id),
    ["att_1"],
  );

  const file = await call("GET", `/v1/reports/${report.id}/attachments/att_1`, { token: adminToken });
  assert.equal(file.status, 200);
  assert.equal(file.headers.get("content-type"), "image/png");
  assert.equal(file.headers.get("content-disposition"), "attachment");
  assert.deepEqual(file.body, screenshot);
});

test("groups the report into a colony and prunes it once dismissed", async () => {
  const colony = await call("POST", "/v1/colonies", {
    token: adminToken,
    body: { app_id: "awayteam", title: "Forecast card overlaps the tab bar" },
  });
  assert.equal(colony.status, 201);
  assert.match(colony.body.id, /^col_[0-9a-f]{32}$/);
  const colonies = await call("GET", "/v1/colonies?app=awayteam", { token: adminToken });
  assert.deepEqual(
    colonies.body.colonies.map((listed) => listed.id),
    [colony.body.id],
  );

  const triaged = await call("PATCH", `/v1/reports/${report.id}`, {
    token: adminToken,
    body: { status: "triaged", colony_id: colony.body.id },
  });
  assert.equal(triaged.status, 200);
  assert.equal(triaged.body.colony_id, colony.body.id);

  const dismissed = await call("PATCH", `/v1/reports/${report.id}`, {
    token: adminToken,
    body: { status: "dismissed" },
  });
  assert.equal(dismissed.status, 200);
  assert.equal(dismissed.body.contents, null);
  assert.notEqual(dismissed.body.reduced_at, null);

  const file = await call("GET", `/v1/reports/${report.id}/attachments/att_1`, { token: adminToken });
  assert.equal(file.status, 404);
  const again = await call("PATCH", `/v1/reports/${report.id}`, { token: adminToken, body: { status: "triaged" } });
  assert.equal(again.status, 409);
  assert.equal(again.body.error.code, "reduced");
});

test("expires a report stuck uploading on the Cron Trigger", async () => {
  const stuck = { ...report, id: "01JF3K8Z9Q4V7M2N5P6R8T0W3B" };
  assert.equal((await call("POST", "/v1/reports", { token: tester.token, body: stuck })).status, 201);
  const ran = await fetch(`${baseUrl}/__scheduled?cron=${encodeURIComponent("17 * * * *")}`);
  assert.equal(ran.status, 200);
  assert.equal((await call("GET", `/v1/reports/${stuck.id}`, { token: adminToken })).status, 404);
  assert.equal((await call("GET", `/v1/reports/${report.id}`, { token: adminToken })).status, 200);
});

test("revokes a tester, whose token stops working at once", async () => {
  const revoked = await call("DELETE", `/v1/testers/${tester.id}`, { token: adminToken });
  assert.equal(revoked.status, 200);
  assert.notEqual(revoked.body.revoked_at, null);
  const refused = await call("POST", "/v1/reports", { token: tester.token, body: report });
  assert.equal(refused.status, 401);
});

test("says which methods a path takes", async () => {
  const response = await call("DELETE", "/v1/reports");
  assert.equal(response.status, 405);
  assert.equal(response.headers.get("allow"), "GET, POST");
  assert.equal(response.body.error.code, "method_not_allowed");
});

test("keeps the Worker well under the Workers size limit", () => {
  // Workers takes 3 MB gzipped on the free plan; staying under a third of it leaves room for
  // the MCP endpoint and later features. Raise the budget deliberately, in review.
  const budget = 1024 * 1024;
  const wasm = readFileSync(join(crate, "build/contract/index_bg.wasm"));
  const gzipped = gzipSync(wasm, { level: 9 }).length;
  assert.ok(gzipped < budget, `the wasm is ${gzipped} bytes gzipped, over the ${budget}-byte budget`);
});

test("answers an unknown route with a JSON error", async () => {
  const response = await fetch(`${baseUrl}/nowhere`);
  assert.equal(response.status, 404);
  const body = await response.json();
  assert.equal(body.error.code, "not_found");
});
