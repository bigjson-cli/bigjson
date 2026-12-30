// The smoke test itself, on packages whose "binary" is a script. So both levels
// are tried before the program can serve a page.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { chmod, mkdir, mkdtemp, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const smoke = fileURLToPath(new URL("../smoke.mjs", import.meta.url));
const launcher = fileURLToPath(new URL("../launcher/bin/bigjson.js", import.meta.url));
const texts = fileURLToPath(new URL("../launcher/bin/texts.js", import.meta.url));
const own = `${process.platform}-${process.arch}`;
const unix = { skip: process.platform === "win32" ? "Windows cannot run a script as bigjson.exe" : false };

// A program that prints its version, or serves one page until it is interrupted.
function program(version) {
	return `#!${process.execPath}
if (process.argv.includes("--version")) {
	console.log("bigjson ${version}");
} else {
	const server = require("node:http").createServer((request, response) => {
		response.statusCode = request.url === "/?t=abc" ? 200 : 401;
		response.end('<html lang="en"><script src="a.js"></script></html>');
	});
	server.listen(0, "127.0.0.1", () => console.log(\`http://127.0.0.1:\${server.address().port}/?t=abc\`));
	process.on("SIGINT", () => process.exit(0));
}
`;
}

// The folders that `cargo xtask npm --only` writes, for this system.
async function packages(t, binary) {
	const root = await mkdtemp(path.join(tmpdir(), "bigjson-smoke-test-"));
	t.after(() => rm(root, { recursive: true, force: true }));
	const platform = `@example/${own}`;
	const main = path.join(root, "bigjson");
	await mkdir(path.join(main, "bin"), { recursive: true });
	await writeFile(
		path.join(main, "package.json"),
		JSON.stringify({
			name: "@example/bigjson",
			version: "1.2.3",
			bin: { bigjson: "bin/bigjson.js" },
			optionalDependencies: { [platform]: "1.2.3", "@example/aix-ppc64": "1.2.3" },
		}),
	);
	const { readFile } = await import("node:fs/promises");
	await writeFile(path.join(main, "bin", "bigjson.js"), await readFile(launcher));
	await writeFile(path.join(main, "bin", "texts.js"), await readFile(texts));
	const folder = path.join(root, own);
	await mkdir(folder);
	await writeFile(
		path.join(folder, "package.json"),
		JSON.stringify({ name: platform, version: "1.2.3", os: [process.platform], cpu: [process.arch] }),
	);
	await writeFile(path.join(folder, "bigjson"), binary);
	await chmod(path.join(folder, "bigjson"), 0o755);
	return root;
}

function run(folder, level, more = []) {
	return spawnSync(process.execPath, [smoke, "--packages", folder, "--level", level, ...more], {
		encoding: "utf8",
		timeout: 120_000,
	});
}

test("smoke runs both levels", unix, async (t) => {
	const folder = await packages(t, program("1.2.3"));
	for (const level of ["version", "start"]) {
		const result = run(folder, level);
		assert.equal(result.status, 0, `${level}: ${result.stdout}${result.stderr}`);
	}
});

test("smoke fails on a wrong version", unix, async (t) => {
	const result = run(await packages(t, program("9.9.9")), "version");
	assert.equal(result.status, 1, result.stdout);
	assert.match(result.stderr, /9\.9\.9/);
});

test("smoke fails on a package above 10 MB", unix, async (t) => {
	const result = run(await packages(t, randomBytes(10_500_000)), "version");
	assert.equal(result.status, 1, result.stdout);
	assert.match(result.stderr, /10 MB/);
});

test("smoke refuses wrong options", async () => {
	assert.equal(run("nowhere", "all").status, 1);
});

test("a script that is reached through a link does its work", async (t) => {
	const root = await mkdtemp(path.join(tmpdir(), "bigjson-smoke-test-"));
	t.after(() => rm(root, { recursive: true, force: true }));
	const linked = path.join(root, "npm");
	// Windows lets every user make a junction, and only some of them another link.
	await symlink(path.dirname(smoke), linked, "junction");
	for (const name of ["smoke.mjs", "check.mjs", "wait.mjs"]) {
		const result = spawnSync(process.execPath, [path.join(linked, name), "--no-such-option"], {
			encoding: "utf8",
			timeout: 120_000,
		});
		assert.notEqual(result.status, 0, `${name} did nothing`);
	}
});
