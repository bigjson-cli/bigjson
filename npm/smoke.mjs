// The smoke test of the npm packages:
//
//   node npm/smoke.mjs --packages <DIR> --level version|start [--file <FILE>]
//
// <DIR> holds the folders of `cargo xtask npm`, or packed `.tgz` files, also in
// subfolders. The packages are installed from a registry of their own on this
// computer, with an empty cache and an empty folder for global packages, so
// their names never leave the computer and nothing stays behind.

import { spawn } from "node:child_process";
import { existsSync, realpathSync } from "node:fs";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import http from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { gunzipSync } from "node:zlib";

import { startRegistry } from "./registry.mjs";

// Spec, section 16: the size of a compressed platform package.
const PACKAGE_MAX_BYTES = 10_000_000;
const TIME_MAX = 120_000;
const windows = process.platform === "win32";

// On Windows npm is a `.cmd` file, which only the shell can start. Its name stands
// without quotes: with them, the file would look for its own folder in the current one.
function start(command, args, options) {
	if (!windows) {
		return spawn(command, args, options);
	}
	const name = /^[\w.-]+$/.test(command) ? command : `"${command}"`;
	const line = [name, ...args.map((part) => `"${part}"`)].join(" ");
	return spawn(line, { ...options, shell: true });
}

// Ends a program that this script started, with all programs that it started.
function end(child, signal) {
	if (windows) {
		spawn("taskkill", ["/pid", String(child.pid), "/t", "/f"], { stdio: "ignore" });
		return;
	}
	try {
		process.kill(-child.pid, signal);
	} catch (error) {
		// macOS says EPERM of a group whose programs have all ended.
		if (error.code !== "ESRCH" && error.code !== "EPERM") {
			throw error;
		}
	}
}

// Runs a command to its end and returns what it wrote to standard output.
function output(command, args, options) {
	return new Promise((resolve, reject) => {
		const child = start(command, args, { ...options, detached: !windows, stdio: ["ignore", "pipe", "pipe"] });
		let out = "";
		let errors = "";
		child.stdout.on("data", (data) => {
			out += data;
		});
		child.stderr.on("data", (data) => {
			errors += data;
		});
		const timer = setTimeout(() => end(child, "SIGKILL"), TIME_MAX);
		child.on("error", reject);
		child.on("close", (code) => {
			clearTimeout(timer);
			if (code === 0) {
				resolve(out);
			} else {
				reject(new Error(`${command} ${args.join(" ")} ended with ${code}:\n${out}${errors}`));
			}
		});
	});
}

// The `package.json` of a packed package: an entry of a tar archive is a header
// of 512 bytes and then the data, filled up to a multiple of 512.
function manifestOf(tarball) {
	const tar = gunzipSync(tarball);
	const text = (from, length) => tar.toString("utf8", from, from + length).split("\0")[0];
	for (let at = 0; at + 512 <= tar.length; ) {
		const size = Number.parseInt(text(at + 124, 12), 8) || 0;
		if (text(at, 100) === "package/package.json") {
			return JSON.parse(tar.toString("utf8", at + 512, at + 512 + size));
		}
		at += 512 + Math.ceil(size / 512) * 512;
	}
	throw new Error("A packed package has no package.json");
}

// Every package of `dir` as `{ manifest, bytes }`. Folders are packed with
// `npm pack` into `work`; `.tgz` files are used as they are.
export async function packPackages(dir, work) {
	const files = [];
	const folders = [];
	async function look(folder) {
		for (const entry of await readdir(folder, { withFileTypes: true })) {
			const full = path.resolve(folder, entry.name);
			if (entry.isFile() && entry.name.endsWith(".tgz")) {
				files.push(full);
			} else if (entry.isDirectory() && existsSync(path.join(full, "package.json"))) {
				folders.push(full);
			} else if (entry.isDirectory()) {
				await look(full);
			}
		}
	}
	await look(dir);
	const into = await mkdtemp(path.join(work, "packed-"));
	const env = await npmEnvironment(path.join(into, "npm"), "http://127.0.0.1:9/");
	for (const folder of folders) {
		const out = await output("npm", ["pack", "--json", "--pack-destination", into], { cwd: folder, env });
		const [{ filename }] = JSON.parse(out);
		files.push(path.join(into, filename.replace("@", "").replace("/", "-")));
	}
	return Promise.all(
		files.map(async (file) => {
			const bytes = await readFile(file);
			try {
				return { manifest: manifestOf(bytes), bytes };
			} catch (error) {
				throw new Error(`${file}: its package.json cannot be read: ${error.message}`);
			}
		}),
	);
}

// The environment in which npm knows this registry, this cache and this folder
// for global packages, and nothing that the user has set.
async function npmEnvironment(folder, registry, scripts = true) {
	await mkdir(path.join(folder, "global"), { recursive: true });
	await writeFile(path.join(folder, "npmrc"), "");
	await writeFile(path.join(folder, "globalrc"), "");
	const kept = Object.entries(process.env).filter(([name]) => !/^npm_|_proxy$/i.test(name));
	return {
		...Object.fromEntries(kept),
		npm_config_registry: registry,
		npm_config_userconfig: path.join(folder, "npmrc"),
		npm_config_globalconfig: path.join(folder, "globalrc"),
		npm_config_cache: path.join(folder, "cache"),
		npm_config_prefix: path.join(folder, "global"),
		npm_config_ignore_scripts: String(!scripts),
		npm_config_update_notifier: "false",
		npm_config_audit: "false",
		npm_config_fund: "false",
	};
}

async function expectVersion(command, args, options, expected) {
	const out = await output(command, args, options);
	if (out.trim() !== expected) {
		throw new Error(`Expected "${expected}" from ${command} ${args.join(" ")}, got "${out.trim()}"`);
	}
}

async function levelVersion(main, work, registry) {
	const expected = `bigjson ${main.version}`;
	for (const scripts of [true, false]) {
		const folder = await mkdtemp(path.join(work, "version-"));
		const env = await npmEnvironment(folder, registry, scripts);
		const options = { cwd: folder, env };
		await expectVersion("npx", ["--yes", main.name, "--version"], options, expected);
		await output("npm", ["install", "-g", main.name], options);
		const global = path.join(folder, "global");
		const installed = windows ? path.join(global, "bigjson.cmd") : path.join(global, "bin", "bigjson");
		await expectVersion(installed, ["--version"], options, expected);
		console.log(`${expected}: npx and npm install -g, install scripts ${scripts ? "on" : "off"}`);
	}
}

function get(url) {
	return new Promise((resolve, reject) => {
		const request = http.get(url, { agent: false, timeout: TIME_MAX }, (response) => {
			let body = "";
			response.setEncoding("utf8");
			response.on("data", (data) => {
				body += data;
			});
			response.on("end", () => resolve({ status: response.statusCode, body }));
		});
		request.on("timeout", () => request.destroy(new Error(`No answer from ${url}`)));
		request.on("error", reject);
	});
}

async function levelStart(main, work, registry, file) {
	const folder = await mkdtemp(path.join(work, "start-"));
	const env = await npmEnvironment(folder, registry);
	// So that the program writes nothing into the folders of the user.
	env.BIGJSON_DATA_DIR = path.join(folder, "data");
	const args = ["--yes", main.name, "--no-open", ...(file === undefined ? [] : [path.resolve(file)])];
	const child = start("npx", args, { cwd: folder, env, detached: !windows, stdio: ["ignore", "pipe", "pipe"] });
	let said = "";
	const closed = new Promise((resolve) => child.on("close", resolve));
	const link = new Promise((resolve, reject) => {
		const read = (data) => {
			said += data;
			const found = /http:\/\/\S+\?t=[\w-]+(?=\s)/.exec(said);
			if (found) {
				resolve(found[0]);
			}
		};
		child.stdout.on("data", read);
		child.stderr.on("data", read);
		child.on("error", reject);
		closed.then((code) => reject(new Error(`npx ${args.join(" ")} ended with ${code} and no link:\n${said}`)));
		setTimeout(() => reject(new Error(`No link within ${TIME_MAX} ms:\n${said}`)), TIME_MAX).unref();
	});
	let timer;
	try {
		const url = await link;
		const { status, body } = await get(url);
		if (status !== 200 || !body.includes("<script")) {
			throw new Error(`The link gave status ${status} and:\n${body}`);
		}
		// An interrupt to every process that was started. This is not quite
		// Ctrl+C: without a terminal the launcher also passes it on, so the
		// program can get it twice. Here it only has to end. On Windows the
		// processes are ended instead.
		end(child, "SIGINT");
		await Promise.race([
			closed,
			new Promise((_, reject) => {
				timer = setTimeout(() => reject(new Error("The interrupt did not end the program")), 30_000);
			}),
		]);
		console.log("The link gave the page, and the program ended");
	} finally {
		clearTimeout(timer);
		end(child, "SIGKILL");
	}
}

async function smoke() {
	const { values } = parseArgs({
		options: { packages: { type: "string" }, level: { type: "string" }, file: { type: "string" } },
	});
	if (values.packages === undefined || !["version", "start"].includes(values.level)) {
		throw new Error("Usage: node npm/smoke.mjs --packages <DIR> --level version|start [--file <FILE>]");
	}
	const work = await mkdtemp(path.join(tmpdir(), "bigjson-smoke-"));
	let registry;
	try {
		const packages = await packPackages(values.packages, work);
		const main = packages.find(({ manifest }) => manifest.bin !== undefined)?.manifest;
		if (main === undefined) {
			throw new Error(`No package with a command in ${values.packages}`);
		}
		for (const { manifest, bytes } of packages) {
			console.log(`${manifest.name} ${manifest.version}: ${bytes.length} bytes`);
			if (manifest.bin === undefined && bytes.length > PACKAGE_MAX_BYTES) {
				throw new Error(`${manifest.name} is larger than 10 MB: ${bytes.length} bytes`);
			}
		}
		registry = await startRegistry(packages);
		if (values.level === "version") {
			await levelVersion(main, work, registry.url);
		} else {
			await levelStart(main, work, registry.url, values.file);
		}
	} finally {
		await registry?.close();
		await rm(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
	}
}

// The real path, because that is the one of a module. Else a script that is reached through
// a link would do nothing, and that would look like a pass.
if (existsSync(process.argv[1] ?? "") && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
	smoke().catch((error) => {
		console.error(error.message);
		process.exitCode = 1;
	});
}
