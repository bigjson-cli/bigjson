// Waits for a registry of this test, which shows a package only after some questions.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { TARGETS } from "../licences.mjs";
import { platformPackages } from "../wait.mjs";

const script = fileURLToPath(new URL("../wait.mjs", import.meta.url));

// `answer(name, times)` gives `[status, body]` for the question of this number.
async function wait(t, answer, atMost) {
	const asked = new Map();
	const server = createServer((request, response) => {
		const name = decodeURIComponent(request.url.slice(1));
		asked.set(name, (asked.get(name) ?? 0) + 1);
		const [status, body] = answer(name, asked.get(name));
		response.writeHead(status, { "content-type": "application/json" });
		response.end(typeof body === "string" ? body : JSON.stringify(body));
	});
	await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
	t.after(() => server.close());
	const registry = `http://127.0.0.1:${server.address().port}`;
	const args = [script, "--version", "1.2.3", "--registry", registry, "--every", "0.02", "--at-most", String(atMost)];
	const child = spawn(process.execPath, args, { stdio: ["ignore", "pipe", "pipe"], timeout: 30_000 });
	let said = "";
	for (const stream of [child.stdout, child.stderr]) {
		stream.on("data", (data) => {
			said += data;
		});
	}
	const code = await new Promise((resolve) => child.on("close", resolve));
	return { code, said, asked };
}

const shown = [200, { versions: { "1.2.2": {}, "1.2.3": {} } }];

test("the packages are those of the platforms", () => {
	assert.deepEqual(
		platformPackages(),
		Object.keys(TARGETS).map((platform) => `@bigjson/${platform}`),
	);
});

test("it ends when each package shows this version", async (t) => {
	const { code, said, asked } = await wait(
		t,
		(name, times) => {
			if (name === "@bigjson/linux-x64" && times < 5) {
				// Not there, only the old one, and a registry that is not well.
				return [
					[404, "{}"],
					[200, { versions: { "1.2.2": {} } }],
					[200, "no JSON"],
					[500, shown[1]],
				][times - 1];
			}
			return shown;
		},
		20,
	);
	assert.equal(code, 0, said);
	assert.equal(asked.get("@bigjson/linux-x64"), 5);
	assert.deepEqual([...asked.keys()].sort(), platformPackages().sort());
	// Whoever was seen is not asked for again.
	assert.equal(asked.get("@bigjson/win32-x64"), 1);
});

test("it stops, and says how to go on by hand", async (t) => {
	const { code, said, asked } = await wait(
		t,
		(name) => (name === "@bigjson/win32-x64" ? [200, { versions: { "1.2.2": {} } }] : shown),
		// Time for two questions on a busy machine, and far less than the 30 s after which it is ended from outside.
		3,
	);
	assert.equal(code, 1, said);
	assert.match(said, /Not to be seen yet: @bigjson\/win32-x64 1\.2\.3\./);
	assert.match(said, /Do not run this job again/);
	assert.match(said, /npm publish \.\/main\/\*\.tgz --access public/);
	assert.ok(asked.get("@bigjson/win32-x64") > 1);
});

test("a registry that does not answer is waited for, and no longer than that", async (t) => {
	const server = createServer(() => {});
	await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
	t.after(() => {
		server.closeAllConnections();
		server.close();
	});
	const args = ["--version", "1.2.3", "--registry", `http://127.0.0.1:${server.address().port}`];
	const child = spawn(process.execPath, [script, ...args, "--every", "0.05", "--at-most", "0.3"], {
		stdio: ["ignore", "ignore", "pipe"],
		timeout: 20_000,
	});
	let said = "";
	child.stderr.on("data", (data) => {
		said += data;
	});
	assert.equal(await new Promise((resolve) => child.on("close", resolve)), 1);
	assert.match(said, /linux-x64 1\.2\.3, @bigjson\/linux-arm64/);
});

test("it needs a version", async () => {
	const child = spawn(process.execPath, [script], { stdio: "ignore" });
	assert.equal(await new Promise((resolve) => child.on("close", resolve)), 1);
});
