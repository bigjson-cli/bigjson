// Each check fails on packages or a folder that were made wrong for it.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, networkInterfaces, tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

import {
	checkContents,
	checkDocuments,
	checkLicences,
	checkNames,
	checkNoNetwork,
	checkSecrets,
	checkSize,
	checkSmoke,
	checkTree,
	checkVersions,
	entriesOf,
	isolated,
	kindOf,
	passed,
	readPackages,
	secretsOfThisMachine,
	sourceVersions,
	writeLicences,
} from "../check.mjs";
import { ROOT, TARGETS } from "../licences.mjs";

const script = fileURLToPath(new URL("../check.mjs", import.meta.url));
const linux = { skip: process.platform === "linux" ? false : "only Linux has it" };
const own = `${process.platform}-${process.arch}`;

function folder(t) {
	const made = mkdtempSync(path.join(tmpdir(), "bigjson-check-test-"));
	t.after(() => rmSync(made, { recursive: true, force: true }));
	return made;
}

// The head of an ELF program for this processor, with these program headers.
function elf(machine, parts = []) {
	const file = Buffer.alloc(1024);
	file.write("\x7fELF\x02\x01\x01", "latin1");
	file.writeUInt16LE(machine, 18);
	file.writeBigUInt64LE(64n, 32);
	file.writeUInt16LE(56, 54);
	file.writeUInt16LE(parts.length, 56);
	parts.forEach(({ type, tags = [] }, index) => {
		const at = 64 + 56 * index;
		file.writeUInt32LE(type, at);
		file.writeBigUInt64LE(512n, at + 8);
		file.writeBigUInt64LE(BigInt(16 * tags.length), at + 32);
		tags.forEach((tag, row) => {
			file.writeBigUInt64LE(BigInt(tag), 512 + 16 * row);
		});
	});
	return file;
}

function macho(cpu) {
	const file = Buffer.alloc(64);
	file.writeUInt32LE(0xfeedfacf, 0);
	file.writeUInt32LE(cpu, 4);
	return file;
}

function pe(machine) {
	const file = Buffer.alloc(256);
	file.write("MZ", "latin1");
	file.writeUInt32LE(128, 0x3c);
	file.write("PE\0\0", 128, "latin1");
	file.writeUInt16LE(machine, 132);
	return file;
}

const PROGRAMS = {
	"darwin-arm64": macho(0x0100000c),
	"darwin-x64": macho(0x01000007),
	// A static program can have a dynamic part that needs nothing. What stands
	// behind its end counts no more.
	"linux-x64": elf(62, [{ type: 1 }, { type: 2, tags: [5, 0, 1] }]),
	"linux-arm64": elf(183),
	"win32-x64": pe(0x8664),
};

function packed(manifest, files) {
	const entries = Object.entries({ "package.json": JSON.stringify(manifest), ...files }).map(([name, data]) => ({
		name,
		mode: /^bin\/bigjson\.js$|^bigjson/.test(name) ? 0o755 : 0o644,
		data: Buffer.from(data),
	}));
	return { manifest, entries, bytes: Buffer.alloc(1000) };
}

const NAME = JSON.parse(readFileSync(path.join(ROOT, "npm/names.json"), "utf8")).package;
const read = (name) => readFileSync(path.join(ROOT, name));

// The six packages as they should be.
function packages() {
	const platforms = Object.keys(TARGETS);
	const names = platforms.map((platform) => `@bigjson/${platform}`);
	const main = packed(
		{
			name: NAME,
			version: "1.2.3",
			bin: { bigjson: "bin/bigjson.js" },
			optionalDependencies: Object.fromEntries(names.map((name) => [name, "1.2.3"])),
		},
		{
			LICENSE: read("LICENSE"),
			"README.md": read("npm/launcher/README.md"),
			"bin/bigjson.js": read("npm/launcher/bin/bigjson.js"),
			"bin/texts.js": read("npm/launcher/bin/texts.js"),
		},
	);
	const others = platforms.map((platform) => {
		const [os, cpu] = platform.split("-");
		const made = packed(
			{ name: `@bigjson/${platform}`, version: "1.2.3", os: [os], cpu: [cpu] },
			{
				LICENSE: read("LICENSE"),
				"THIRD-PARTY.txt": `licences of ${platform}\n`,
				[os === "win32" ? "bigjson.exe" : "bigjson"]: PROGRAMS[platform],
			},
		);
		return { ...made, platform };
	});
	return [main, ...others];
}

const entry = (one, name) => one.entries.find((found) => found.name === name);
const without = (one, name) => {
	one.entries = one.entries.filter((found) => found.name !== name);
};

function failed(row, pattern) {
	assert.equal(row.result, "FAILED", JSON.stringify(row));
	assert.match(row.lines.join("\n"), pattern);
	assert.equal(passed([row]), false);
}

test("names", (t) => {
	// Also the texts of this repository.
	const good = checkNames(ROOT);
	assert.equal(good.result, "ok", good.lines.join("\n"));
	const root = folder(t);
	const write = (file, text) => {
		mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
		writeFileSync(path.join(root, file), text);
	};
	const files = ["README.md", "npm/launcher/README.md", "web/src/banner.ts"];
	write("npm/names.json", '{"package":"@example/tool"}');
	for (const file of files) {
		write(file, "npx @example/tool [FILES]\nnpx playwright install\nnpm install -g @example/tool\n");
	}
	assert.equal(checkNames(root).result, "ok");
	for (const file of files) {
		const before = readFileSync(path.join(root, file), "utf8");
		for (const [text, pattern] of [
			["npx tool a.jsonl", /names tool, not @example\/tool/],
			["npx --yes @example/tools", /names @example\/tools/],
			["npm install -g tool", /names tool/],
			["npx playwright install", /does not say how to start/],
		]) {
			write(file, text);
			const row = checkNames(root);
			failed(row, pattern);
			assert.ok(row.lines[0].startsWith(file));
		}
		write(file, before);
	}
});

const VERSIONS = { "Cargo.toml": "1.2.3", "web/package.json": "1.2.3" };

test("versions", () => {
	assert.equal(checkVersions(VERSIONS, packages()).result, "ok");
	for (const spoil of [
		([main]) => {
			main.manifest.version = "1.2.4";
		},
		([, , other]) => {
			other.manifest.version = "1.2.4";
		},
		([main]) => {
			main.manifest.optionalDependencies["@bigjson/linux-x64"] = "1.2.4";
		},
	]) {
		const all = packages();
		spoil(all);
		failed(checkVersions(VERSIONS, all), /1\.2\.4/);
	}
	failed(checkVersions({ ...VERSIONS, "web/package.json": "1.2.4" }, packages()), /web\/package\.json has 1\.2\.4/);
	failed(checkVersions({ "Cargo.toml": undefined }, []), /undefined/);
	const zero = checkVersions({ "Cargo.toml": "0.0.0" }, []);
	assert.equal(zero.result, "look");
});

test("the versions of the repository are read from all places", (t) => {
	const root = folder(t);
	mkdirSync(path.join(root, "web"));
	writeFileSync(
		path.join(root, "Cargo.toml"),
		'[other]\nversion = "9"\n[workspace.package]\nedition = "2024"\nversion = "1"\n[more]\nversion = "8"\n',
	);
	writeFileSync(path.join(root, "web/package.json"), '{"version":"2"}');
	writeFileSync(path.join(root, "web/package-lock.json"), '{"version":"3","packages":{"":{"version":"4"}}}');
	assert.deepEqual(Object.values(sourceVersions(root)), ["1", "2", "3", "4"]);
});

test("licences", () => {
	const expected = (platform) => ({ text: `licences of ${platform}\n`, problems: [] });
	assert.equal(checkLicences(packages(), expected).result, "ok");
	failed(checkLicences(packages().slice(0, 1), expected), /no package of a platform/);
	const problems = (platform) => ({ ...expected(platform), problems: ["x has the licence GPL"] });
	failed(checkLicences(packages(), problems), /linux-x64: x has the licence GPL/);
	const old = packages();
	entry(old[3], "THIRD-PARTY.txt").data = Buffer.from("of last year");
	failed(checkLicences(old, expected), /linux-x64: THIRD-PARTY\.txt/);
	const none = packages();
	without(none[3], "THIRD-PARTY.txt");
	failed(checkLicences(none, expected), /linux-x64: THIRD-PARTY\.txt/);
});

test("contents", () => {
	const good = checkContents(packages(), ROOT);
	assert.equal(good.result, "ok", good.lines.join("\n"));
	const [MAIN, MAC, LINUX, WINDOWS] = [0, 1, 3, 5];
	const add = (at, name) => (all) => {
		all[at].entries.push({ name, mode: 0o644, data: Buffer.from("") });
	};
	const drop = (at, name) => (all) => without(all[at], name);
	const change = (at, name, data) => (all) => {
		entry(all[at], name).data = Buffer.from(data);
	};
	const cases = [
		[add(MAIN, "notes.txt"), /@bigjson\/cli: notes\.txt does not belong there/],
		[add(LINUX, ".env"), /linux-x64: \.env does not belong there/],
		[add(LINUX, "bigjson"), /linux-x64: bigjson does not belong there/],
		[add(WINDOWS, "bigjson"), /win32-x64: bigjson does not belong there/],
		[drop(MAIN, "LICENSE"), /@bigjson\/cli: LICENSE is missing/],
		[drop(MAC, "LICENSE"), /darwin-arm64: LICENSE is missing/],
		[drop(MAIN, "bin/texts.js"), /bin\/texts\.js is missing/],
		[drop(LINUX, "THIRD-PARTY.txt"), /THIRD-PARTY\.txt is missing/],
		[drop(WINDOWS, "bigjson.exe"), /bigjson\.exe is missing/],
		[change(MAC, "LICENSE", "all rights reserved"), /LICENSE is not LICENSE of the repository/],
		[change(MAIN, "bin/bigjson.js", "old"), /bin\/bigjson\.js is not npm\/launcher/],
		[change(LINUX, "bigjson", elf(62, [{ type: 3 }])), /not static: it needs a loader/],
		[change(LINUX, "bigjson", elf(62, [{ type: 2, tags: [5, 1, 0] }])), /needs a shared library/],
		[change(LINUX, "bigjson", elf(183)), /its program is for linux-arm64/],
		[change(MAC, "bigjson", macho(0x01000007)), /its program is for darwin-x64/],
		[change(WINDOWS, "bigjson.exe", pe(0xaa64)), /its program is for win32-arm64/],
		[change(WINDOWS, "bigjson.exe", ""), /its program is for no known system/],
		[
			(all) => {
				entry(all[LINUX], "bigjson").mode = 0o644;
			},
			/linux-x64: bigjson cannot be run by everybody \(mode 644\)/,
		],
		...[0o6777, 0o4755, 0o2755, 0o1755, 0o775, 0o757].map((mode) => [
			(all) => {
				entry(all[LINUX], "bigjson").mode = mode;
			},
			new RegExp(`linux-x64: bigjson has the mode ${mode.toString(8)}, which gives too much`),
		]),
		[
			(all) => {
				entry(all[MAIN], "LICENSE").mode = 0o666;
			},
			/cli: LICENSE has the mode 666/,
		],
		[
			(all) => {
				all[MAIN].manifest.scripts = { postinstall: "node x.js" };
			},
			/it runs scripts/,
		],
		[
			(all) => {
				all[LINUX].manifest.cpu = ["arm64"];
			},
			/it says that it is for linux-arm64/,
		],
		[
			(all) => {
				delete all[MAIN].manifest.optionalDependencies["@bigjson/linux-x64"];
			},
			/does not name @bigjson\/linux-x64/,
		],
		[
			(all) => {
				const names = all[MAIN].manifest.optionalDependencies;
				delete names["@bigjson/win32-x64"];
				names["@bigjson/win32-x86"] = "1.2.3";
			},
			/does not name @bigjson\/win32-x64[\s\S]*names @bigjson\/win32-x86, which is no platform of ours/,
		],
		[
			(all) => {
				all[WINDOWS].manifest.optionalDependencies = { other: "1" };
			},
			/win32-x64: it needs other packages \(optionalDependencies\)/,
		],
		...[MAIN, WINDOWS].flatMap((at) =>
			["dependencies", "peerDependencies", "bundleDependencies", "bundledDependencies"].map((field) => [
				(all) => {
					all[at].manifest[field] = { other: "1" };
				},
				new RegExp(`it needs other packages \\(${field}\\)`),
			]),
		),
		[(all) => all.push(all[WINDOWS]), /there are 2 packages for win32-x64/],
		...[undefined, "bin/bigjson.js", { other: "bin/bigjson.js" }, { bigjson: "bin/texts.js" }].map((bin) => [
			(all) => {
				all[MAIN].manifest.bin = bin;
			},
			/cli: it does not give the command bigjson/,
		]),
		[
			(all) => {
				all[LINUX].manifest.bin = { bigjson: "bigjson" };
			},
			/linux-x64: it gives a command/,
		],
		...[MAIN, LINUX].map((at) => [
			(all) => {
				all[at].manifest.private = true;
			},
			/npm publishes no private package/,
		]),
		[
			(all) => {
				all[LINUX].manifest.name = "@bigjson/linux-mips";
				all[LINUX].platform = undefined;
			},
			/linux-mips: nobody knows this package/,
		],
		[(all) => all.shift(), /there are 0 main packages/],
	];
	for (const [spoil, pattern] of cases) {
		const all = packages();
		spoil(all);
		failed(checkContents(all, ROOT), pattern);
	}
	const some = checkContents(packages().slice(0, 4), ROOT);
	assert.equal(some.result, "look");
	assert.match(some.lines[0], /linux-arm64, win32-x64/);
});

test("what is no program has no kind", () => {
	for (const bytes of ["", "MZ", "\x7fEL", "#!/bin/sh\n"]) {
		assert.doesNotMatch(kindOf(Buffer.from(bytes, "latin1")).platform, /-(x64|arm64)$/);
	}
});

test("size", () => {
	const all = packages();
	all[2].bytes = Buffer.alloc(10_000_000);
	assert.equal(checkSize(all).result, "ok");
	all[2].bytes = Buffer.alloc(10_000_001);
	failed(checkSize(all), /darwin-x64 has 10000001 bytes/);
	failed(checkSize([]), /there is no package/);
	all[2].bytes = Buffer.alloc(0);
	failed(checkSize(all), /darwin-x64 is empty/);
});

test("secrets", () => {
	const machine = { folders: ["/srv/build", "/root", "E:\\srv\\a"], words: ["somebody"], addresses: ["192.0.2.7"] };
	const holding = (text) => {
		const all = packages();
		entry(all[3], "bigjson").data = Buffer.concat([PROGRAMS["linux-x64"], Buffer.from(`\0${text}\0`)]);
		return checkSecrets(all, machine);
	};
	for (const fine of [
		"nothing",
		"/homepage/x",
		"/separate/root,/select",
		"nosomebody",
		"somebodyelse",
		"1192.0.2.7",
		"192.0.2.70",
	]) {
		assert.equal(holding(fine).result, "ok", fine);
	}
	for (const [bad, said] of [
		["/home/abc/.cargo/x.rs", /linux-x64: bigjson holds \/home\/abc \(1 times\)/],
		["/Users/abc/x", /holds \/Users\/abc/],
		["/root/.cargo/x and /root/.cargo/y", /holds \/root\/\.cargo \(2 times\)/],
		["C:\\Users\\abc\\x", /holds C:\/Users\/abc /],
		["C:\\\\Users\\\\abc\\\\x", /holds C:\/Users\/abc /],
		["c:/users/abc/x", /holds c:\/users\/abc /],
		["E:\\srv\\a\\x", /holds E:\/srv\/a /],
		["e:/SRV/a/x", /holds e:\/SRV\/a /],
		["/home/\u00e9milie/x", /holds \/home\/\u00e9milie /],
		["/home/\u5c0f\u660e", /holds \/home\/\u5c0f\u660e /],
		// One is no part of the other, though it begins like it.
		["/home/run/x /home/runner/x", /holds \/home\/run \(/],
		["/home/ab/x /home/abc/x", /holds \/home\/ab \([\s\S]*holds \/home\/abc \(/],
		["file:/home/abc/x", /holds \/home\/abc /],
		["file:/Users/abc/x", /holds e:\/Users\/abc /],
		["/home/runners/x", /holds \/home\/runners/],
		["/srv/build/x", /holds \/srv\/build/],
		["by somebody.", /holds somebody/],
		["at 192.0.2.7:80", /holds 192\.0\.2\.7/],
	]) {
		failed(holding(bad), said);
	}
	for (const known of [
		"/home/runner/x",
		"/Users/runner/x",
		// Here the letter before the colon looks like a drive.
		"file:///Users/runner/x",
		"PATH=/usr/bin:/Users/runner/x",
		"C:\\Users\\runneradmin\\x",
		"D:\\a\\bigjson\\bigjson",
	]) {
		const row = holding(known);
		assert.equal(row.result, "look", known);
		assert.equal(passed([row]), true);
	}
	failed(holding("/home/runner/x /home/abc/x"), /\/home\/abc[\s\S]*\/home\/runner/);
	// As Windows writes texts, at an even and at an odd place.
	for (const before of ["", "x"]) {
		for (const [text, said] of [
			["C:\\Users\\abc\\x", /holds C:\/Users\/abc \(1 times\)/],
			["C:\\Users\\\u5c0f", /holds C:\/Users\/\u5c0f /],
			["by somebody.", /holds somebody/],
		]) {
			const all = packages();
			entry(all[5], "bigjson.exe").data = Buffer.concat([
				PROGRAMS["win32-x64"],
				Buffer.from(before),
				Buffer.from(`\0${text}\0more`, "utf16le"),
			]);
			failed(checkSecrets(all, machine), said);
		}
	}
	// Texts that lie behind each other are no longer one.
	assert.equal(holding("/home/runner\0abc").result, "look");
	failed(checkSecrets([], machine), /there is no package/);
	const empty = packages();
	empty[3].entries = [];
	failed(checkSecrets(empty, machine), /linux-x64 holds nothing/);
	// What is a part of something longer is not said twice.
	machine.folders.push("/home/abc/build");
	assert.deepEqual(holding("/home/abc/build/x").lines, ["@bigjson/linux-x64: bigjson holds /home/abc/build (1 times)"]);
});

// A program that is a script. It serves what the real one would, or not.
function serving({
	host = "127.0.0.1",
	status = 200,
	page = "<script>",
	size = "fs.statSync(process.argv.at(-1)).size",
} = {}) {
	const script = `
const fs = require("node:fs"), { createHash } = require("node:crypto");
const server = require("node:http").createServer((request, response) => {
	response.statusCode = ${status};
	response.setHeader("set-cookie", "a=b; Path=/");
	response.end(${JSON.stringify(page)});
});
server.on("upgrade", (request, socket) => {
	const accept = createHash("sha1").update(request.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
	socket.write("HTTP/1.1 101 x\\r\\nUpgrade: websocket\\r\\nConnection: Upgrade\\r\\nSec-WebSocket-Accept: " + accept + "\\r\\n\\r\\n");
	socket.on("data", () => {
		const text = JSON.stringify({ re: 1, files: [{ size: ${size} }] });
		socket.write(Buffer.concat([Buffer.from([0x81, text.length]), Buffer.from(text)]));
	});
	socket.on("error", () => {});
});
server.listen(0, ${JSON.stringify(host)}, () => console.log(\`http://${host}:\${server.address().port}/?t=abc\`));`;
	return `#!${process.execPath}\n${script}`;
}

const of = (program) => [{ platform: own, manifest: {}, entries: [{ name: "bigjson", data: Buffer.from(program) }] }];

test("no network", linux, async (t) => {
	const work = folder(t);
	const possible = spawnSync("unshare", ["-rnm", "mount", "-t", "sysfs", "none", "/sys"]).status === 0;
	if (!possible) {
		// Then the check has to say so, which the next test looks at.
		t.skip("this machine allows no network of its own");
		return;
	}
	const good = await checkNoNetwork(of(serving()), work);
	assert.equal(good.result, "ok", good.lines.join("\n"));
	failed(await checkNoNetwork(of(serving({ page: "nothing" })), work), /does not give the page/);
	failed(await checkNoNetwork(of(serving({ status: 401 })), work), /does not give the page/);
	failed(await checkNoNetwork(of(serving({ size: "0" })), work), /the file is not open: \[0\]/);
	failed(await checkNoNetwork(of(serving({ host: "127.0.0.2" })), work), /the link names 127\.0\.0\.2/);
	failed(await checkNoNetwork(of("#!/bin/sh\nexit 3\n"), work), /ended with 3 and no link/);
	// One that makes no new network, on a machine that has one.
	const useless = path.join(work, "useless");
	writeFileSync(useless, '#!/bin/sh\nshift 7\nexec "$@"\n');
	chmodSync(useless, 0o755);
	const hasNetwork = Object.values(networkInterfaces())
		.flat()
		.some(({ internal }) => !internal);
	if (hasNetwork) {
		failed(await checkNoNetwork(of(serving()), work, useless), /there was a network/);
	}
});

test("a user without any rights gets a network of its own", linux, (t) => {
	const nobody = ["--reuid=65534", "--regid=65534", "--clear-groups"];
	const asNobody = (command, args) =>
		process.getuid() === 0
			? spawnSync("setpriv", [...nobody, command, ...args], { cwd: "/", encoding: "utf8" })
			: spawnSync(command, args, { cwd: "/", encoding: "utf8" });
	// AppArmor can allow such a user and still take the rights away.
	if (asNobody("unshare", ["-r", "unshare", "-n", "true"]).status !== 0) {
		t.skip("this machine gives a user without rights no network of its own");
		return;
	}
	const [command, before] = isolated();
	const run = asNobody(command, [...before, "cat", "/sys/class/net/lo/flags"]);
	assert.equal(run.stdout.trim(), "0x9", run.stderr);
});

test("a check that cannot be done does not pass", linux, async (t) => {
	const work = folder(t);
	const forbidden = path.join(work, "unshare");
	writeFileSync(forbidden, "#!/bin/sh\necho 'Operation not permitted' >&2\nexit 1\n");
	chmodSync(forbidden, 0o755);
	for (const row of [
		await checkNoNetwork(of(serving()), work, forbidden),
		await checkNoNetwork(of(serving()), work, path.join(work, "none")),
		await checkNoNetwork([], work),
		checkSmoke([], work),
	]) {
		assert.equal(row.result, "not run");
		assert.equal(passed([row]), false);
	}
});

test("smoke", (t) => {
	const root = folder(t);
	failed(checkSmoke(of(""), root), /level version: No package[\s\S]*level start: No package/);
});

function repository(t) {
	const root = folder(t);
	const git = (...args) => {
		const run = spawnSync(
			"git",
			["-C", root, "-c", "user.name=a", "-c", "user.email=a@example.com", "-c", "commit.gpgsign=false", ...args],
			{ encoding: "utf8" },
		);
		assert.equal(run.status, 0, run.stderr);
		return run.stdout.trim();
	};
	git("init", "-q");
	const commit = (file) => {
		mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
		writeFileSync(path.join(root, file), "x", { flag: "a" });
		git("add", ".");
		git("commit", "-qm", "x");
		return git("rev-parse", "HEAD");
	};
	return { root, git, commit };
}

test("tree", (t) => {
	const { root, commit } = repository(t);
	commit("a");
	assert.equal(checkTree(root).result, "ok");
	writeFileSync(path.join(root, "b"), "");
	failed(checkTree(root), /not committed: \?\? b/);
	failed(checkTree(path.join(root, "none")), /git cannot say/);
});

test("documents", (t) => {
	const { root, git, commit } = repository(t);
	const measured = commit("crates/a.rs");
	const table = (text) => {
		mkdirSync(path.join(root, "docs/measurements"), { recursive: true });
		writeFileSync(path.join(root, "docs/measurements/targets.md"), text);
		return checkDocuments(root);
	};
	assert.equal(table(`- Commit: ${measured.slice(0, 12)}\n`).result, "ok");
	commit("docs/more.md");
	assert.equal(table(`- Commit of the tables: ${measured}\n`).result, "ok");
	assert.equal(table(`- Commit: ${measured}\n`).result, "ok");
	// An old number is a warning, and stops nothing.
	const warned = (row, pattern) => {
		assert.equal(row.result, "look", JSON.stringify(row));
		assert.match(row.lines.join("\n"), pattern);
		assert.equal(passed([row]), true);
	};
	const newest = commit("crates/b.rs");
	warned(table(`- Commit: ${measured}\n`), /1 commits have changed crates\/ since/);
	warned(table("no commit"), /names no commit/);
	warned(table(`- Commit: ${measured.slice(0, 12)}+\n`), /names no commit that can be checked/);
	warned(table(`- Commit: ${"0".repeat(40)}\n`), /is not in this checkout/);
	git("checkout", "-q", "--orphan", "other");
	const elsewhere = commit("crates/c.rs");
	git("checkout", "-qf", newest);
	warned(table(`- Commit: ${elsewhere}\n`), /is not part of this history/);
});

test("a packed file is read whole", () => {
	const head = (name, size, type, prefix = "") => {
		const block = Buffer.alloc(512);
		block.write(name, 0);
		block.write("0000755\0", 100);
		block.write(`${size.toString(8).padStart(11, "0")}\0`, 124);
		block.write(type, 156);
		block.write(prefix, 345);
		return block;
	};
	const data = Buffer.alloc(1024);
	data.write("a".repeat(600));
	const tar = Buffer.concat([
		head("package/a", 600, "0"),
		data,
		head("b", 0, "0", "package/deep"),
		head("package/link", 0, "2"),
		Buffer.alloc(1024),
	]);
	const entries = entriesOf(gzipSync(tar));
	assert.deepEqual(
		entries.map(({ name, mode, data: { length } }) => [name, mode, length]),
		[
			["a", 0o755, 600],
			["deep/b", 0o755, 0],
			["package/link (entry of type 2)", 0o755, 0],
		],
	);
});

test("the packages of a folder are read", async (t) => {
	const root = folder(t);
	for (const [name, file] of [
		[NAME, "a"],
		["@bigjson/linux-x64", "b"],
		["@other/linux-x64", "c"],
	]) {
		mkdirSync(path.join(root, file));
		writeFileSync(path.join(root, file, "package.json"), JSON.stringify({ name, version: "1.0.0" }));
	}
	const work = path.join(root, "work");
	mkdirSync(work);
	const found = await readPackages(root, work);
	assert.deepEqual(found.map(({ manifest, platform }) => [manifest.name, platform]).sort(), [
		["@bigjson/cli", undefined],
		["@bigjson/linux-x64", "linux-x64"],
		["@other/linux-x64", undefined],
	]);
});

test("what is a secret of this machine", () => {
	const told = secretsOfThisMachine({
		folders: ["/srv/build/", "/", "C:\\work\\"],
		words: ["somebody", "Runner", "root", "abc"],
		networks: { lo: [{ address: "127.0.0.1", internal: true }], eth0: [{ address: "192.0.2.7", internal: false }] },
	});
	assert.deepEqual(told, { folders: ["/srv/build", "C:\\work"], words: ["somebody"], addresses: ["192.0.2.7"] });
	const { folders } = secretsOfThisMachine();
	assert.ok(folders.includes(path.resolve(ROOT)));
	assert.ok(folders.includes(homedir()));
});

test("licences with a problem are not written in silence", async (t) => {
	const into = path.join(folder(t), "in");
	await writeLicences(into, (platform) => ({ text: platform, problems: [] }));
	for (const platform of Object.keys(TARGETS)) {
		assert.equal(readFileSync(path.join(into, platform, "THIRD-PARTY.txt"), "utf8"), platform);
	}
	const other = path.join(folder(t), "in");
	const bad = (platform) => ({ text: "", problems: platform === "win32-x64" ? ["x has the licence GPL"] : [] });
	await assert.rejects(writeLicences(other, bad), /^Error: win32-x64: x has the licence GPL$/);
	// Nobody can take the others for whole.
	assert.equal(existsSync(other), false);
});

test("the command fails when a row fails", (t) => {
	const root = folder(t);
	mkdirSync(path.join(root, "a"));
	writeFileSync(path.join(root, "a/package.json"), '{"name":"@other/a","version":"9.9.9"}');
	const run = spawnSync(process.execPath, [script, "--packages", root], { encoding: "utf8" });
	assert.match(run.stdout, /^FAILED +versions/m);
	assert.match(run.stdout, /^FAILED +contents/m);
	assert.match(run.stderr, /not ready/);
	assert.equal(run.status, 1);
});

test("a package that cannot be read is named", (t) => {
	const root = folder(t);
	for (const [name, text, pattern] of [
		["broken", "{ no JSON", /broken\.tgz: its package\.json cannot be read/],
		["none", undefined, /none\.tgz: its package\.json cannot be read: .*no package\.json/],
	]) {
		const dir = path.join(root, name);
		mkdirSync(path.join(dir, "package"), { recursive: true });
		writeFileSync(path.join(dir, "package", text === undefined ? "other" : "package.json"), text ?? "");
		mkdirSync(path.join(dir, "packed"));
		const packed = spawnSync("tar", ["-czf", `packed/${name}.tgz`, "package"], { cwd: dir, encoding: "utf8" });
		assert.equal(packed.status, 0, packed.stderr);
		const run = spawnSync(process.execPath, [script, "--packages", path.join(dir, "packed")], { encoding: "utf8" });
		assert.equal(run.status, 1);
		assert.match(run.stderr, pattern);
	}
});

test("the command fails without packages", (t) => {
	const run = spawnSync(process.execPath, [script, "--packages", path.join(folder(t), "none")], { encoding: "utf8" });
	assert.equal(run.status, 1);
	assert.match(run.stderr, /is not there/);
});
