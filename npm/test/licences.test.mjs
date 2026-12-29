// What fits, what is found, and that nothing is guessed.

import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

import {
	crateParts,
	cratesOf,
	document,
	fits,
	fontsOf,
	pageProblems,
	ROOT,
	TARGETS,
	thirdParty,
} from "../licences.mjs";

async function folder(t) {
	const made = await mkdtemp(path.join(tmpdir(), "bigjson-licences-"));
	t.after(() => rm(made, { recursive: true, force: true }));
	return made;
}

test("licences that fit", () => {
	for (const term of [
		"MIT",
		"CC0-1.0",
		"BSL-1.0",
		"MIT/Apache-2.0",
		"GPL-3.0-only OR MIT",
		"(MIT OR Apache-2.0) AND Unicode-3.0",
		"Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
		// AND binds more than OR.
		"MIT OR GPL-3.0-only AND ISC",
		"((MIT))",
	]) {
		assert.equal(fits(term), true, term);
	}
});

test("licences that do not fit", () => {
	for (const term of [
		undefined,
		null,
		"",
		"GPL-3.0-only",
		"mit",
		"MIT License",
		"MIT AND GPL-3.0-only",
		"GPL-3.0-only AND MIT",
		"(MIT OR GPL-3.0-only) AND GPL-2.0-only",
		"Apache-2.0 WITH LLVM-exception",
		"MIT WITH",
		"MIT OR",
		"OR MIT",
		"(MIT",
		"(MIT ISC",
		"MIT OR OR",
		"MIT OR ISC WITH AND",
		"MIT)",
		"MIT ISC",
		// Fits for a font, not for code.
		"OFL-1.1",
	]) {
		assert.equal(fits(term), false, String(term));
	}
});

test("only crates that are built in are looked at", () => {
	const crate = (name) => ({ id: name, name, version: "1.0.0" });
	const dep = (pkg, ...kinds) => ({ pkg, dep_kinds: kinds.map((kind) => ({ kind })) });
	const found = cratesOf({
		packages: ["bigjson", "own", "xtask", "a", "b", "for-tests", "for-builds"].map(crate),
		workspace_members: ["bigjson", "own", "xtask"],
		resolve: {
			nodes: [
				{ id: "bigjson", deps: [dep("own", null), dep("for-tests", "dev"), dep("b", "dev", null)] },
				{ id: "own", deps: [dep("a", null)] },
				{ id: "a", deps: [dep("bigjson", "dev"), dep("for-builds", "build")] },
				{ id: "b", deps: [] },
			],
		},
	});
	assert.deepEqual(
		found.map(({ name }) => name),
		["a", "b"],
	);
});

test("a crate needs a licence that fits and its text", async (t) => {
	const root = await folder(t);
	async function crate(name, license, files = {}) {
		await mkdir(path.join(root, name, "tests"), { recursive: true });
		await mkdir(path.join(root, name, "c"), { recursive: true });
		for (const [file, text] of Object.entries(files)) {
			await writeFile(path.join(root, name, file), text);
		}
		return {
			name,
			version: "1.0.0",
			license,
			authors: ["A <a@example.com>"],
			manifest_path: path.join(root, name, "Cargo.toml"),
		};
	}
	const { parts, problems } = crateParts([
		await crate("with-files", "MIT", {
			"LICENSE-MIT": "one",
			"c/COPYING": "two",
			"tests/LICENSE": "three",
			"licence.rs": "four",
		}),
		await crate("mit", "Zlib OR MIT"),
		await crate("isc", "ISC"),
		await crate("gpl", "GPL-3.0-only", { LICENSE: "five" }),
		await crate("nothing", null, { LICENSE: "six" }),
		await crate("both", "MIT AND BSD-3-Clause"),
		await crate("empty", "ISC", { COPYRIGHT: " \n" }),
		await crate("empty-and-whole", "ISC", { COPYRIGHT: "", LICENSE: "seven" }),
	]);
	assert.deepEqual(parts[0].texts.sort(), ["one", "two"]);
	assert.equal(parts.length, 3);
	assert.deepEqual(parts[2].texts, ["seven"]);
	assert.match(parts[1].texts[0], /^MIT License\n\nCopyright \(c\) A\n\nPermission is hereby granted/);
	assert.equal(problems.length, 5);
	assert.match(problems[0], /isc 1\.0\.0 has no licence text/);
	assert.match(problems[1], /gpl 1\.0\.0 .*GPL-3\.0-only/);
	assert.match(problems[2], /nothing 1\.0\.0 .*null/);
	assert.match(problems[3], /both 1\.0\.0 has no licence text/);
	assert.match(problems[4], /empty 1\.0\.0 has no licence text/);
});

test("a font needs its text", async (t) => {
	const root = await folder(t);
	for (const name of ["one-400.woff2", "one-600.woff2", "two-400.woff2", "three-400.ttf"]) {
		await writeFile(path.join(root, name), "");
	}
	await writeFile(path.join(root, "one-OFL.txt"), "the SIL Open Font License, Version 1.1.");
	await writeFile(path.join(root, "two-OFL.txt"), "All rights reserved.");
	const { parts, problems } = fontsOf(root);
	assert.deepEqual(
		parts.map(({ name, licence }) => [name, licence]),
		[["The font one", "OFL-1.1"]],
	);
	assert.deepEqual(problems, ["the font three has no text of OFL-1.1", "the font two has no text of OFL-1.1"]);
});

test("the fonts of the page have their texts", () => {
	const { parts, problems } = fontsOf(path.join(ROOT, "web/src/fonts"));
	assert.deepEqual(problems, []);
	assert.deepEqual(
		parts.map(({ name }) => name),
		["The font lora", "The font poppins"],
	);
});

test("a package that the page takes in is noticed", () => {
	assert.deepEqual(pageProblems({ devDependencies: { vite: "1" } }), []);
	assert.equal(pageProblems({ dependencies: { something: "1" } }).length, 1);
	assert.equal(pageProblems({ optionalDependencies: { something: "1" } }).length, 1);
});

test("each text stands once", () => {
	const text = document([
		{ name: "a", licence: "MIT", texts: ["same\r\nend\r\n", "other"] },
		{ name: "b", licence: "ISC", texts: ["same\nend"] },
	]);
	assert.match(text, /^- a: MIT; \[1\] \[2\]$/m);
	assert.match(text, /^- b: ISC; \[1\]$/m);
	assert.equal(text.match(/^same$/gm).length, 1);
	assert.equal(text.match(/^other$/gm).length, 1);
});

test("the targets are those of the workflow", async () => {
	const workflow = await readFile(path.join(ROOT, ".github/workflows/release.yml"), "utf8");
	const pairs = [...workflow.matchAll(/- platform: (\S+)\n\s+os: \S+\n\s+target: (\S+)/g)];
	assert.deepEqual(Object.fromEntries(pairs.map(([, platform, target]) => [platform, target])), TARGETS);
});

test("everything that is in a program is named", () => {
	const crates = () => [];
	const linux = thirdParty("linux-arm64", { crates });
	assert.deepEqual(linux.problems, []);
	assert.match(linux.text, /^- musl: MIT, and others; \[\d\]$/m);
	assert.match(linux.text, /^musl libc is part of the static programs for Linux\.$/m);
	assert.match(linux.text, /^- The Rust standard library: /m);
	assert.match(linux.text, /^Copyright notices for The Rust Standard Library$/m);
	assert.doesNotMatch(linux.text, /<\/?(div|p|pre|h1)>|&#?\w+;/);
	assert.match(linux.text, /^- The font lora: OFL-1\.1; /m);
	assert.match(linux.text, /^- The font poppins: OFL-1\.1; /m);
	const mac = thirdParty("darwin-arm64", { crates });
	assert.doesNotMatch(mac.text, /musl libc is part/);
	assert.match(mac.text, /^- The Rust standard library: /m);
});

test("what is wrong with a program is told", () => {
	const crates = (target) => [
		{ name: target, version: "1.0.0", license: "GPL-3.0-only", authors: [], manifest_path: "/none/Cargo.toml" },
	];
	const { problems } = thirdParty("win32-x64", { crates, page: { dependencies: { something: "1" } } });
	assert.equal(problems.length, 2);
	assert.match(problems[0], /^x86_64-pc-windows-msvc 1\.0\.0 has the licence "GPL-3\.0-only"/);
	assert.match(problems[1], /the page takes in something/);
});
