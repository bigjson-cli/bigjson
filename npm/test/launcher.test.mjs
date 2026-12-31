// The launcher, run against a platform package in a temporary folder. The
// "binary" of that package is a script. Windows cannot run a script as
// `bigjson.exe`: there it is a copy of Node that runs the script first.

import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { chmod, copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const launcher = fileURLToPath(new URL("../launcher/bin/bigjson.js", import.meta.url));
const texts = fileURLToPath(new URL("../launcher/bin/texts.js", import.meta.url));
const platforms = ["darwin-arm64", "darwin-x64", "linux-x64", "linux-arm64", "win32-x64"];
const own = `${process.platform}-${process.arch}`;
const windows = process.platform === "win32";
const unix = { skip: windows ? "Windows has no signals" : false };

// Prints the arguments it got. The name of the first is that of a file for the
// Windows form, where Node takes it for a script.
const PRINT = `
const path = require("node:path");
const [first, ...rest] = process.argv.slice(process.env.FAKE_FROM);
process.stdout.write(JSON.stringify([path.basename(first), ...rest]) + "\\n");
process.stderr.write("on stderr\\n");
`;

// A package as npm installs it: the launcher, and the platform package in
// node_modules. Without `script` there is no platform package.
async function installed(t, script) {
	const root = await mkdtemp(path.join(tmpdir(), "bigjson-launcher-"));
	t.after(() => rm(root, { recursive: true, force: true }));
	await mkdir(path.join(root, "bin"));
	await copyFile(launcher, path.join(root, "bin", "bigjson.js"));
	await copyFile(texts, path.join(root, "bin", "texts.js"));
	const optionalDependencies = Object.fromEntries(platforms.map((p) => [`@example/${p}`, "1.0.0"]));
	await writeFile(
		path.join(root, "package.json"),
		JSON.stringify({ name: "@example/bigjson", optionalDependencies }),
	);
	const env = { ...process.env };
	if (script !== undefined) {
		const folder = path.join(root, "node_modules", "@example", own);
		await mkdir(folder, { recursive: true });
		await writeFile(path.join(folder, "package.json"), JSON.stringify({ name: `@example/${own}` }));
		if (windows) {
			await copyFile(process.execPath, path.join(folder, "bigjson.exe"));
			const preload = path.join(root, "preload.cjs");
			await writeFile(preload, `if (require("node:path").basename(process.execPath) === "bigjson.exe") {\n${script}\n}\n`);
			env.NODE_OPTIONS = `--require ${JSON.stringify(preload)}`;
			env.FAKE_FROM = "1";
		} else {
			const file = path.join(folder, "bigjson");
			await writeFile(file, `#!${process.execPath}\n${script}`);
			await chmod(file, 0o755);
			env.FAKE_FROM = "2";
		}
	}
	return { file: path.join(root, "bin", "bigjson.js"), env };
}

// Runs the launcher to its end. `ready` is called once the program prints it.
// `detached` starts it without the terminal that the tests may run in.
function run({ file, env }, args = [], ready = undefined, detached = false) {
	const child = spawn(process.execPath, [file, ...args], { env, stdio: "pipe", timeout: 20_000, detached });
	const result = { stdout: "", stderr: "" };
	child.stderr.on("data", (data) => {
		result.stderr += data;
	});
	let called = false;
	child.stdout.on("data", (data) => {
		result.stdout += data;
		if (ready && !called && result.stdout.includes("ready")) {
			called = true;
			ready(child);
		}
	});
	return new Promise((resolve, reject) => {
		child.on("error", reject);
		child.on("close", (code, signal) => resolve({ ...result, code, signal }));
	});
}

test("passes arguments and output on", async (t) => {
	const result = await run(await installed(t, `${PRINT}process.exit(0);`), ["a", "b c", "--x"]);
	assert.equal(result.stdout, '["a","b c","--x"]\n');
	assert.equal(result.stderr, "on stderr\n");
	assert.equal(result.code, 0);
});

test("returns the exit code", async (t) => {
	const result = await run(await installed(t, "process.exit(3);"), ["a"]);
	assert.equal(result.code, 3);
});

test("passes signals on", unix, async (t) => {
	const script = `
process.on("SIGINT", () => {
	process.stdout.write("got SIGINT\\n");
	process.exit(7);
});
process.stdout.write("ready\\n");
// Without its launcher it still ends, and the test with it.
setTimeout(() => process.exit(8), 5000);
`;
	for (const signal of ["SIGINT", "SIGTERM", "SIGHUP", "SIGQUIT"]) {
		const send = (child) => child.kill(signal);
		const result = await run(await installed(t, script.replaceAll("SIGINT", signal)), [], send, true);
		assert.equal(result.stdout, `ready\ngot ${signal}\n`);
		assert.equal(result.code, 7);
	}
});

// On a busy machine the program can be ready before the launcher goes on after the start.
test("passes on a signal that comes with the start", unix, async (t) => {
	const script = `
process.on("SIGTERM", () => {
	process.stdout.write("got SIGTERM\\n");
	process.exit(7);
});
process.stdout.write("ready\\n");
setTimeout(() => process.exit(8), 5000);
`;
	const { file, env } = await installed(t, script);
	const sent = path.join(path.dirname(file), "sent");
	const preload = path.join(path.dirname(file), "preload.cjs");
	// The launcher stands still in its call of `spawn` until the signal was sent.
	const held = `
const { existsSync } = require("node:fs");
const processes = require("node:child_process");
const { spawn } = processes;
processes.spawn = (...all) => {
	const child = spawn(...all);
	const until = Date.now() + 10_000;
	while (!existsSync(${JSON.stringify(sent)}) && Date.now() < until);
	return child;
};
`;
	await writeFile(preload, held);
	env.NODE_OPTIONS = `--require ${JSON.stringify(preload)}`;
	const send = (child) => {
		child.kill("SIGTERM");
		writeFileSync(sent, "");
	};
	const result = await run({ file, env }, [], send, true);
	assert.equal(result.stdout, "ready\ngot SIGTERM\n");
	assert.equal(result.code, 7);
});

// `script` of util-linux runs a command at a terminal of its own.
const terminal = {
	skip:
		process.platform !== "linux" || spawnSync("script", ["--version"]).status !== 0
			? "needs script of util-linux"
			: false,
};

test("one Ctrl+C is one interrupt, also with everything redirected", terminal, async (t) => {
	const script = `
let count = 0;
process.on("SIGINT", () => {
	count += 1;
	// Time for a second interrupt to arrive.
	setTimeout(() => {
		process.stdout.write("interrupts: " + count + "\\n");
		process.exit(0);
	}, 500);
});
process.stdout.write("ready\\n");
setInterval(() => {}, 1000);
`;
	const { file, env } = await installed(t, script);
	const log = path.join(path.dirname(path.dirname(file)), "log");
	const command = `exec '${process.execPath}' '${file}' </dev/null >'${log}' 2>&1`;
	const child = spawn("script", ["-qec", command, "/dev/null"], { env, stdio: "pipe", timeout: 20_000 });
	child.stdout.resume();
	const closed = new Promise((resolve) => child.on("close", resolve));
	const written = () => readFile(log, "utf8").catch(() => "");
	while (!(await written()).includes("ready") && child.exitCode === null) {
		await new Promise((resolve) => setTimeout(resolve, 20));
	}
	// What a terminal gets from Ctrl+C.
	child.stdin.write("\x03");
	await closed;
	assert.equal(await written(), "ready\ninterrupts: 1\n");
});

test("ends by the signal that ended the program", unix, async (t) => {
	const script = `process.kill(process.pid, "SIGTERM");\nsetInterval(() => {}, 1000);\n`;
	const result = await run(await installed(t, script));
	assert.equal(result.signal, "SIGTERM");
});

test("names the platforms when none fits", async (t) => {
	const result = await run(await installed(t, undefined));
	assert.equal(result.code, 1);
	for (const platform of platforms) {
		assert.ok(result.stderr.includes(platform), `${platform} in: ${result.stderr}`);
	}
	assert.ok(result.stderr.includes("https://github.com/bigjson-cli/bigjson/issues"), result.stderr);
});
