// The checks before a release:
//
//   node npm/check.mjs [--packages <DIR>]
//   node npm/check.mjs --write-licences <DIR>
//
// The first looks at the packages of `cargo xtask npm` in <DIR> (`target/npm`
// without it), folders or packed `.tgz` files, and at the repository. It asks no
// server but the registry of the crates. It ends with 0 when nothing failed and
// nothing was left out that this machine should be able to do; the rows with
// "look" say what somebody else has to do.
//
// The second writes <DIR>/<platform>/THIRD-PARTY.txt, the licences of what is in
// each program. `cargo xtask npm` puts them into the packages.

import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, readdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { homedir, hostname, networkInterfaces, tmpdir, userInfo } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { gunzipSync } from "node:zlib";

import { ROOT, TARGETS, thirdParty } from "./licences.mjs";
import { packPackages } from "./smoke.mjs";

// Spec, section 16: the size of a compressed platform package.
const PACKAGE_MAX_BYTES = 10_000_000;
const TIME_MAX = 60_000;
const OWN = `${process.platform}-${process.arch}`;

// What a row says. `not run` counts as a failure; `look` does not.
const ok = (text) => ({ result: "ok", lines: [text] });
const look = (...lines) => ({ result: "look", lines });
const notRun = (...lines) => ({ result: "not run", lines });
const judged = (problems, text) => (problems.length > 0 ? { result: "FAILED", lines: problems } : ok(text));

// The entries of a packed package as `{ name, mode, data }`. npm packs plain
// files only: something else stands in the list as what it is, and is then not
// expected there.
export function entriesOf(tarball) {
	const tar = gunzipSync(tarball);
	const text = (from, length) => tar.toString("utf8", from, from + length).split("\0")[0];
	const entries = [];
	for (let at = 0; at + 512 <= tar.length && tar[at] !== 0; ) {
		const size = Number.parseInt(text(at + 124, 12), 8) || 0;
		const type = text(at + 156, 1);
		const prefix = text(at + 345, 155);
		const name = `${prefix === "" ? "" : `${prefix}/`}${text(at, 100)}`;
		entries.push({
			name: ["", "0"].includes(type) ? name.replace(/^package\//, "") : `${name} (entry of type ${type})`,
			mode: Number.parseInt(text(at + 100, 8), 8),
			data: tar.subarray(at + 512, at + 512 + size),
		});
		at += 512 + Math.ceil(size / 512) * 512;
	}
	return entries;
}

// The packages of a folder, as `{ manifest, bytes, entries, platform }`. The
// main one has no platform.
export async function readPackages(dir, work) {
	const names = JSON.parse(readFileSync(path.join(ROOT, "npm/names.json"), "utf8"));
	const packed = await packPackages(dir, work);
	return packed.map(({ manifest, bytes }) => ({
		manifest,
		bytes,
		entries: entriesOf(bytes),
		platform:
			manifest.name === names.package
				? undefined
				: Object.keys(TARGETS).find((platform) => manifest.name === `${names.platformScope}/${platform}`),
	}));
}

const programOf = (platform) => (platform.startsWith("win32-") ? "bigjson.exe" : "bigjson");
const dataOf = (entry, name) => entry.entries.find((found) => found.name === name)?.data;

// The versions of the repository: the three files, one of them has two.
export function sourceVersions(root) {
	const cargo = readFileSync(path.join(root, "Cargo.toml"), "utf8");
	const section = cargo.split("[workspace.package]")[1]?.split("\n[")[0] ?? "";
	const json = (file) => JSON.parse(readFileSync(path.join(root, file), "utf8"));
	const lock = json("web/package-lock.json");
	return {
		"Cargo.toml": /^version = "([^"]*)"/m.exec(section)?.[1],
		"web/package.json": json("web/package.json").version,
		"web/package-lock.json": lock.version,
		"web/package-lock.json, its first package": lock.packages[""].version,
	};
}

// The texts that say how to get bigjson name the package of `npm/names.json`.
export function checkNames(root) {
	const read = (file) => readFileSync(path.join(root, file), "utf8");
	const { package: name } = JSON.parse(read("npm/names.json"));
	const problems = [];
	for (const file of ["README.md", "npm/launcher/README.md", "web/src/banner.ts"]) {
		const commands = [...read(file).matchAll(/npx(?: --yes)? ([\w@/.-]+)|npm install -g ([\w@/.-]+)/g)];
		const named = commands.map((found) => found[1] ?? found[2]).filter((found) => found !== "playwright");
		if (named.length === 0) {
			problems.push(`${file} does not say how to start ${name}`);
		}
		problems.push(...named.filter((found) => found !== name).map((found) => `${file} names ${found}, not ${name}`));
	}
	return judged(problems, `the package is ${name}, and so say the texts`);
}

export function checkVersions(sources, packages) {
	const version = sources["Cargo.toml"];
	const problems = [];
	const all = Object.entries(sources);
	for (const { manifest } of packages) {
		all.push([manifest.name, manifest.version]);
		for (const [name, wanted] of Object.entries(manifest.optionalDependencies ?? {})) {
			all.push([`${manifest.name}, its dependency ${name}`, wanted]);
		}
	}
	for (const [where, found] of all) {
		if (found === undefined || found !== version) {
			problems.push(`${where} has ${found}, Cargo.toml has ${version}`);
		}
	}
	if (problems.length === 0 && version === "0.0.0") {
		return look("all are 0.0.0, which is not a version to publish: the release raises it");
	}
	return judged(problems, version);
}

// `expected(platform)` gives `{ text, problems }`.
export function checkLicences(packages, expected) {
	const problems = [];
	const platforms = packages.map(({ platform }) => platform).filter((platform) => platform !== undefined);
	for (const platform of platforms) {
		const { text, problems: found } = expected(platform);
		problems.push(...found.map((problem) => `${platform}: ${problem}`));
		const shipped = dataOf(
			packages.find((entry) => entry.platform === platform),
			"THIRD-PARTY.txt",
		);
		if (shipped?.toString("utf8") !== text) {
			problems.push(`${platform}: THIRD-PARTY.txt is missing or is not that of these sources`);
		}
	}
	if (platforms.length === 0) {
		problems.push("there is no package of a platform");
	}
	return judged(problems, `${platforms.length} platforms`);
}

// What kind of program this is: its system, its processor, and for Linux
// whether it needs something of the computer that runs it.
export function kindOf(program) {
	const at = (offset, read) => (offset + 8 <= program.length ? read(offset) : undefined);
	if (program.subarray(0, 6).equals(Buffer.from("\x7fELF\x02\x01", "latin1"))) {
		const cpu = { 62: "x64", 183: "arm64" }[program.readUInt16LE(18)];
		const table = Number(program.readBigUInt64LE(32));
		const size = program.readUInt16LE(54);
		const count = program.readUInt16LE(56);
		const needs = [];
		for (let part = table; part < table + size * count; part += size) {
			const type = program.readUInt32LE(part);
			if (type === 3) {
				needs.push("a loader");
			}
			if (type === 2) {
				const from = Number(program.readBigUInt64LE(part + 8));
				const length = Number(program.readBigUInt64LE(part + 32));
				for (let entry = from; entry < from + length; entry += 16) {
					const tag = program.readBigUInt64LE(entry);
					if (tag === 0n) {
						break;
					}
					if (tag === 1n) {
						needs.push("a shared library");
					}
				}
			}
		}
		return { platform: `linux-${cpu}`, needs };
	}
	if (at(0, (offset) => program.readUInt32LE(offset)) === 0xfeedfacf) {
		return { platform: `darwin-${{ 0x01000007: "x64", 0x0100000c: "arm64" }[program.readUInt32LE(4)]}`, needs: [] };
	}
	if (program.subarray(0, 2).toString("latin1") === "MZ") {
		const header = at(0x3c, (offset) => program.readUInt32LE(offset));
		const isPe = header !== undefined && program.toString("latin1", header, header + 4) === "PE\0\0";
		const cpu = isPe ? { 0x8664: "x64", 0xaa64: "arm64" }[program.readUInt16LE(header + 4)] : undefined;
		return { platform: `win32-${cpu}`, needs: [] };
	}
	return { platform: "no known system", needs: [] };
}

export function checkContents(packages, root) {
	const problems = [];
	const say = (entry, problem) => problems.push(`${entry.manifest.name}: ${problem}`);
	const read = (file) => readFileSync(path.join(root, file));
	const known = JSON.parse(read("npm/names.json"));
	const main = packages.filter(({ manifest }) => manifest.name === known.package);
	const others = Object.keys(TARGETS).map((name) => `${known.platformScope}/${name}`);
	if (main.length !== 1) {
		problems.push(`there are ${main.length} main packages`);
	}
	for (const name of Object.keys(TARGETS)) {
		const count = packages.filter(({ platform }) => platform === name).length;
		if (count > 1) {
			problems.push(`there are ${count} packages for ${name}`);
		}
	}
	for (const entry of packages) {
		const { manifest, platform } = entry;
		const isMain = main.includes(entry);
		if (!isMain && platform === undefined) {
			say(entry, "nobody knows this package");
			continue;
		}
		const own = isMain
			? {
					LICENSE: "LICENSE",
					"README.md": "npm/launcher/README.md",
					"bin/bigjson.js": "npm/launcher/bin/bigjson.js",
					"bin/texts.js": "npm/launcher/bin/texts.js",
				}
			: { LICENSE: "LICENSE" };
		const expected = ["package.json", ...Object.keys(own), ...(isMain ? [] : ["THIRD-PARTY.txt", programOf(platform)])];
		const names = entry.entries.map(({ name }) => name);
		for (const name of expected.filter((name) => !names.includes(name))) {
			say(entry, `${name} is missing`);
		}
		for (const name of names.filter((name, index) => !expected.includes(name) || names.indexOf(name) !== index)) {
			say(entry, `${name} does not belong there`);
		}
		// npm packs 644 and 755. Rights of another user, or to write for all, are a fault.
		for (const { name, mode } of entry.entries.filter(({ mode }) => (mode & 0o7022) !== 0)) {
			say(entry, `${name} has the mode ${mode.toString(8)}, which gives too much`);
		}
		for (const [name, file] of Object.entries(own)) {
			if (names.includes(name) && !dataOf(entry, name).equals(read(file))) {
				say(entry, `${name} is not ${file} of the repository`);
			}
		}
		if (manifest.scripts !== undefined) {
			say(entry, "it runs scripts when it is installed");
		}
		if (manifest.private !== undefined) {
			say(entry, "npm publishes no private package");
		}
		const needing = ["dependencies", "peerDependencies", "bundleDependencies", "bundledDependencies"];
		for (const field of isMain ? needing : [...needing, "optionalDependencies"]) {
			if (manifest[field] !== undefined) {
				say(entry, `it needs other packages (${field})`);
			}
		}
		const command = isMain ? "bin/bigjson.js" : programOf(platform);
		const mode = entry.entries.find(({ name }) => name === command)?.mode;
		if (mode !== undefined && (mode & 0o111) !== 0o111) {
			say(entry, `${command} cannot be run by everybody (mode ${mode.toString(8)})`);
		}
		if (isMain) {
			const named = Object.keys(manifest.optionalDependencies ?? {});
			for (const name of others.filter((name) => !named.includes(name))) {
				say(entry, `it does not name ${name}`);
			}
			for (const name of named.filter((name) => !others.includes(name))) {
				say(entry, `it names ${name}, which is no platform of ours`);
			}
			if (JSON.stringify(manifest.bin) !== '{"bigjson":"bin/bigjson.js"}') {
				say(entry, "it does not give the command bigjson");
			}
			continue;
		}
		if (manifest.bin !== undefined) {
			say(entry, "it gives a command, which only the main package does");
		}
		if (`${manifest.os}-${manifest.cpu}` !== platform) {
			say(entry, `it says that it is for ${manifest.os}-${manifest.cpu}`);
		}
		const program = dataOf(entry, programOf(platform));
		if (program !== undefined) {
			const kind = kindOf(program);
			if (kind.platform !== platform) {
				say(entry, `its program is for ${kind.platform}`);
			}
			if (kind.needs.length > 0) {
				say(entry, `the program is not static: it needs ${[...new Set(kind.needs)].join(" and ")}`);
			}
		}
	}
	const absent = Object.keys(TARGETS).filter((name) => !packages.some(({ platform }) => platform === name));
	if (problems.length === 0 && absent.length > 0) {
		return look(`not here: ${absent.join(", ")}. Release on GitHub builds them and checks them all`);
	}
	return judged(problems, `${packages.length} packages`);
}

export function checkSize(packages) {
	const problems = packages.length === 0 ? ["there is no package"] : [];
	for (const { manifest, bytes } of packages) {
		if (bytes.length > PACKAGE_MAX_BYTES) {
			problems.push(`${manifest.name} has ${bytes.length} bytes, above 10 MB`);
		}
		if (bytes.length === 0) {
			problems.push(`${manifest.name} is empty`);
		}
	}
	const largest = Math.max(0, ...packages.map(({ bytes }) => bytes.length));
	return judged(problems, `the largest has ${largest} bytes`);
}

// What must not leave this machine. A name that is also a usual word would be
// found everywhere: those are looked for in paths only.
export function secretsOfThisMachine({
	folders = [ROOT, homedir()],
	words = [userInfo().username, hostname()],
	networks = networkInterfaces(),
} = {}) {
	const usual = ["root", "runner", "user", "admin", "localhost"];
	return {
		folders: folders.map((folder) => folder.replace(/[\\/]$/, "")).filter((folder) => folder !== ""),
		words: words.filter((word) => word.length > 3 && !usual.includes(word.toLowerCase())),
		addresses: Object.values(networks)
			.flat()
			.filter(({ internal }) => !internal)
			.map(({ address }) => address),
	};
}

// Home folders and build folders of any machine: a program is not always built
// on the one that checks it. A separator can be doubled, as in JSON, and Windows
// does not tell capitals from small letters.
const NAME = "[\\w.\\-\\u00a1-\\ufffc]+";
const FOLDERS = [
	new RegExp(`[\\\\/]+(?:home|root)[\\\\/]+${NAME}`, "g"),
	// With a drive before it, it is the next one.
	new RegExp(`(?<![A-Za-z]:[\\\\/]*)[\\\\/]+Users[\\\\/]+${NAME}`, "g"),
	new RegExp(`[a-z]:[\\\\/]+Users[\\\\/]+${NAME}`, "gi"),
	new RegExp(`[a-z]:[\\\\/]+a[\\\\/]+${NAME}(?=[\\\\/])`, "gi"),
];

// Everybody knows the folders of GitHub's machines: they are untidy and no secret.
// `release.yml` takes them out, and nobody pays for another run when one is left.
const GITHUBS = [/^([a-z]:)?\/(home|Users)\/runner(\/|$)/i, /^[a-z]:\/Users\/runneradmin(\/|$)/i, /^[a-z]:\/a\//i];

// What a file says: as it stands, and as Windows writes texts, with two bytes for
// a letter, which can begin at an even or at an odd place.
const readings = (data) => [data.toString("utf8"), data.toString("utf16le"), data.subarray(1).toString("utf16le")];

export function checkSecrets(packages, { folders, words, addresses }) {
	const problems = packages.length === 0 ? ["there is no package"] : [];
	const known = [];
	const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
	const patterns = [
		...FOLDERS,
		// `/root` alone is a usual word too: Windows' explorer has `/separate/root,/select`.
		...folders
			.filter((folder) => folder !== "/root")
			.map((folder) => {
				const parts = folder.split(/[\\/]+/).map(escaped);
				return new RegExp(parts.join("[\\\\/]+"), /^[a-z]:/i.test(folder) ? "gi" : "g");
			}),
		...[...words, ...addresses].map((word) => new RegExp(`(?<![\\w.])${escaped(word)}(?![\\w])`, "g")),
	];
	for (const { manifest, entries } of packages) {
		if (!entries.some(({ data }) => data.length > 0)) {
			problems.push(`${manifest.name} holds nothing`);
		}
		for (const { name, data } of entries) {
			const found = new Map();
			for (const text of readings(data)) {
				for (const pattern of patterns) {
					for (const [match] of text.matchAll(pattern)) {
						const shown = match.replace(/[\\/]+/g, "/");
						found.set(shown, (found.get(shown) ?? 0) + 1);
					}
				}
			}
			// `/home/x` says nothing beside `/home/x/work`.
			const all = [...found.keys()];
			const longest = [...found].filter(([shown]) => !all.some((other) => other.startsWith(`${shown}/`)));
			for (const [shown, count] of longest) {
				const list = GITHUBS.some((pattern) => pattern.test(shown)) ? known : problems;
				list.push(`${manifest.name}: ${name} holds ${shown} (${count} times)`);
			}
		}
	}
	if (problems.length === 0 && known.length > 0) {
		return look(...known, "these are folders of GitHub's machines, and no secret");
	}
	return judged([...problems, ...known], "no home folder, no build folder, no name and no address of this machine");
}

// Runs inside of the new network: the page of a file, and what the program says
// of that file. Prints one line of JSON.
async function insideNoNetwork(program, file) {
	const networks = Object.values(networkInterfaces())
		.flat()
		.filter(({ internal }) => !internal);
	const child = spawn(program, ["--no-open", "--port", "0", file], { stdio: ["ignore", "pipe", "pipe"] });
	const timer = setTimeout(() => child.kill("SIGKILL"), TIME_MAX);
	try {
		const link = await new Promise((resolve, reject) => {
			let said = "";
			const read = (data) => {
				said += data;
				const found = /http:\/\/\S+\?t=[\w-]+(?=\s)/.exec(said);
				if (found) {
					resolve(new URL(found[0]));
				}
			};
			child.stdout.on("data", read);
			child.stderr.on("data", read);
			child.on("error", reject);
			child.on("close", (code) => reject(new Error(`It ended with ${code} and no link: ${said}`)));
		});
		const response = await fetch(link, { redirect: "manual", signal: AbortSignal.timeout(TIME_MAX) });
		const page = await response.text();
		const headers = { cookie: response.headers.get("set-cookie")?.split(";")[0] ?? "", origin: link.origin };
		const hello = await new Promise((resolve, reject) => {
			const socket = new WebSocket(`ws://${link.host}/ws`, { headers });
			socket.onopen = () => socket.send(JSON.stringify({ id: 1, op: "hello" }));
			socket.onerror = () => reject(new Error("The connection was refused"));
			socket.onclose = () => reject(new Error("The connection ended"));
			socket.onmessage = ({ data }) => {
				const message = JSON.parse(data);
				if (message.re === 1) {
					resolve(message);
				}
			};
		});
		console.log(
			JSON.stringify({
				networks: networks.length,
				host: link.hostname,
				page: response.status === 200 && page.includes("<script"),
				sizes: (hello.files ?? []).map(({ size }) => size),
			}),
		);
	} finally {
		clearTimeout(timer);
		child.kill("SIGKILL");
	}
}

// `unshare` gives a network with nothing in it but 127.0.0.1, which is switched
// on through a view of the devices of that network.
const NEW_NETWORK = 'mount -t sysfs none /sys && echo 0x9 > /sys/class/net/lo/flags && exec "$@"';

// The rights come first, and only then the network: the files of a network belong
// to nobody when it is made before its user is known, and then only root may write
// them.
export const isolated = (unshare = "unshare") => [
	unshare,
	["-r", "unshare", "-nm", "sh", "-c", NEW_NETWORK, "sh"],
];

export async function checkNoNetwork(packages, work, unshare = "unshare") {
	const own = packages.find(({ platform }) => platform === OWN);
	if (process.platform !== "linux") {
		return look("only Linux can do this: the run on GitHub does");
	}
	if (own === undefined) {
		return notRun(`there is no package for ${OWN}`);
	}
	const [command, before] = isolated(unshare);
	const possible = spawnSync(command, [...before, "true"], { encoding: "utf8" });
	if (possible.status !== 0) {
		return notRun(`this machine allows no network of its own: ${possible.error?.message ?? possible.stderr.trim()}`);
	}
	const folder = await mkdtemp(path.join(work, "network-"));
	const program = path.join(folder, "bigjson");
	const file = path.join(folder, "two.jsonl");
	const records = '{"a":1}\n{"a":2}\n';
	await writeFile(program, dataOf(own, "bigjson") ?? "");
	chmodSync(program, 0o755);
	await writeFile(file, records);
	const script = fileURLToPath(import.meta.url);
	const run = spawnSync(command, [...before, process.execPath, script, "--inside-no-network", program, file], {
		encoding: "utf8",
		timeout: 2 * TIME_MAX,
		env: { PATH: process.env.PATH, BIGJSON_DATA_DIR: path.join(folder, "data") },
	});
	if (run.status !== 0) {
		return judged([`the program does not work without a network: ${run.stderr.trim() || run.error?.message}`]);
	}
	const { networks, host, page, sizes } = JSON.parse(run.stdout);
	const problems = [];
	if (networks !== 0) {
		problems.push("the check itself is wrong: there was a network");
	}
	if (host !== "127.0.0.1") {
		problems.push(`the link names ${host}`);
	}
	if (!page) {
		problems.push("the link does not give the page");
	}
	if (sizes.length !== 1 || sizes[0] !== records.length) {
		problems.push(`the file is not open: ${JSON.stringify(sizes)}`);
	}
	return judged(problems, "a file opens and the page is there, with no network but 127.0.0.1");
}

export function checkSmoke(packages, dir) {
	if (!packages.some(({ platform }) => platform === OWN)) {
		return notRun(`there is no package for ${OWN}`);
	}
	const script = fileURLToPath(new URL("smoke.mjs", import.meta.url));
	const problems = [];
	for (const level of ["version", "start"]) {
		const run = spawnSync(process.execPath, [script, "--packages", dir, "--level", level], { encoding: "utf8" });
		if (run.status !== 0) {
			problems.push(`level ${level}: ${run.stderr.trim()}`);
		}
	}
	return judged(problems, "both levels");
}

const git = (root, ...args) => spawnSync("git", ["-C", root, ...args], { encoding: "utf8" });

// Old numbers do not stop this release; the person who releases knows them.
export function checkDocuments(root) {
	const folder = path.join(root, "docs/measurements");
	const lines = [];
	for (const name of readdirSync(folder).filter((name) => name.endsWith(".md") && name !== "README.md")) {
		const commit = /^- Commit(?: of the tables)?: (\S+)/m.exec(readFileSync(path.join(folder, name), "utf8"))?.[1];
		if (commit === undefined || !/^[0-9a-f]{7,40}$/.test(commit)) {
			lines.push(`${name} names no commit that can be checked: ${commit}`);
		} else if (git(root, "cat-file", "-e", `${commit}^{commit}`).status !== 0) {
			lines.push(`${name}: the commit ${commit} is not in this checkout, so its age is not known`);
		} else if (git(root, "merge-base", "--is-ancestor", commit, "HEAD").status !== 0) {
			lines.push(`${name}: the commit ${commit} is not part of this history`);
		} else {
			const since = git(root, "rev-list", "--count", "--no-merges", `${commit}..HEAD`, "--", "crates").stdout.trim();
			if (since !== "0") {
				lines.push(`${name} is of ${commit}: ${since} commits have changed crates/ since`);
			}
		}
	}
	return lines.length > 0 ? look(...lines, "for this release a warning, see docs/releasing.md") : ok("no table is old");
}

export function checkTree(root) {
	const status = git(root, "status", "--porcelain");
	if (status.status !== 0) {
		return judged([`git cannot say: ${status.stderr.trim()}`]);
	}
	const changed = status.stdout.split("\n").filter((line) => line !== "");
	return judged(
		changed.map((line) => `not committed: ${line}`),
		"everything is committed",
	);
}

export const passed = (rows) => rows.every(({ result }) => ["ok", "look"].includes(result));

async function check(dir) {
	const work = await mkdtemp(path.join(tmpdir(), "bigjson-check-"));
	const rows = [];
	async function row(name, run) {
		let found;
		try {
			found = await run();
		} catch (error) {
			found = judged([error.message]);
		}
		rows.push(found);
		console.log(`${found.result.padEnd(8)} ${name.padEnd(11)} ${found.lines[0]}`);
		for (const line of found.lines.slice(1)) {
			console.log(`${" ".repeat(21)}${line}`);
		}
	}
	try {
		if (!existsSync(dir)) {
			throw new Error(`${dir} is not there. The packages come from: cargo xtask npm`);
		}
		const packages = await readPackages(dir, work);
		await row("versions", () => checkVersions(sourceVersions(ROOT), packages));
		await row("names", () => checkNames(ROOT));
		await row("licences", () => checkLicences(packages, thirdParty));
		await row("contents", () => checkContents(packages, ROOT));
		await row("size", () => checkSize(packages));
		await row("secrets", () => checkSecrets(packages, secretsOfThisMachine()));
		await row("no network", () => checkNoNetwork(packages, work));
		await row("smoke", () => checkSmoke(packages, dir));
		await row("documents", () => checkDocuments(ROOT));
		await row("tree", () => checkTree(ROOT));
	} finally {
		await rm(work, { recursive: true, force: true, maxRetries: 5 });
	}
	if (!passed(rows)) {
		throw new Error("The packages are not ready.");
	}
	console.log('Nothing failed. The rows with "look" are for a person.');
}

// Writes nothing when anything is wrong.
export async function writeLicences(dir, expected = thirdParty) {
	const all = Object.keys(TARGETS).map((platform) => ({ platform, ...expected(platform) }));
	const problems = all.flatMap(({ platform, problems: found }) => found.map((problem) => `${platform}: ${problem}`));
	if (problems.length > 0) {
		throw new Error(problems.join("\n"));
	}
	for (const { platform, text } of all) {
		await mkdir(path.join(dir, platform), { recursive: true });
		writeFileSync(path.join(dir, platform, "THIRD-PARTY.txt"), text);
	}
}

async function main() {
	if (process.argv[2] === "--inside-no-network") {
		await insideNoNetwork(process.argv[3], process.argv[4]);
		return;
	}
	const { values } = parseArgs({
		options: { packages: { type: "string" }, "write-licences": { type: "string" } },
	});
	if (values["write-licences"] !== undefined) {
		await writeLicences(path.resolve(values["write-licences"]));
	} else {
		await check(path.resolve(values.packages ?? path.join(ROOT, "target/npm")));
	}
}

// The real path, because that is the one of a module. Else a script that is reached through
// a link would do nothing, and that would look like a pass.
if (existsSync(process.argv[1] ?? "") && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
	main().then(
		// A connection of the check may still be open.
		() => process.exit(0),
		(error) => {
			console.error(error.message);
			process.exit(1);
		},
	);
}
