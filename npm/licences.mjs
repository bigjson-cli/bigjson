// What the programs are made of, and under which licences: read from `cargo
// metadata`, never guessed. `check.mjs` uses it.

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const ROOT = fileURLToPath(new URL("..", import.meta.url));

// The target of each platform, as in `.github/workflows/release.yml`.
export const TARGETS = {
	"darwin-arm64": "aarch64-apple-darwin",
	"darwin-x64": "x86_64-apple-darwin",
	"linux-x64": "x86_64-unknown-linux-musl",
	"linux-arm64": "aarch64-unknown-linux-musl",
	"win32-x64": "x86_64-pc-windows-msvc",
};

// The licences that fit for code. Another one is looked at by a person before
// it gets a place here.
const FITTING = new Set([
	"MIT",
	"Apache-2.0",
	"BSD-2-Clause",
	"BSD-3-Clause",
	"ISC",
	"Zlib",
	"Unlicense",
	"Unicode-3.0",
	"MPL-2.0",
	"CC0-1.0",
	"BSL-1.0",
]);

// Whether a term such as `(MIT OR Apache-2.0) AND Unicode-3.0` fits. The old
// spelling `MIT/Apache-2.0` means OR. `A WITH B` is a licence of its own, which
// is not in the list. A term that cannot be read does not fit.
export function fits(term) {
	if (typeof term !== "string") {
		return false;
	}
	const words = term.replaceAll("/", " OR ").match(/[()]|[^\s()]+/g) ?? [];
	let at = 0;
	const isName = (word) => word !== undefined && !["(", ")", "OR", "AND", "WITH"].includes(word);
	function one() {
		if (words[at] === "(") {
			at += 1;
			const inner = any();
			if (words[at] !== ")") {
				throw new Error("a bracket is open");
			}
			at += 1;
			return inner;
		}
		const name = words[at];
		if (!isName(name)) {
			throw new Error("a name is missing");
		}
		at += 1;
		if (words[at] !== "WITH") {
			return FITTING.has(name);
		}
		if (!isName(words[at + 1])) {
			throw new Error("a name is missing");
		}
		at += 2;
		return false;
	}
	function all() {
		let result = one();
		while (words[at] === "AND") {
			at += 1;
			result = one() && result;
		}
		return result;
	}
	function any() {
		let result = all();
		while (words[at] === "OR") {
			at += 1;
			result = all() || result;
		}
		return result;
	}
	try {
		const result = any();
		return at === words.length && result;
	} catch {
		return false;
	}
}

// The crates of others that go into `bigjson` for this target, by name. Crates
// that only the compiler runs are among them: one too many does no harm.
export function cratesOf(metadata) {
	const packages = new Map(metadata.packages.map((entry) => [entry.id, entry]));
	const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
	const own = new Set(metadata.workspace_members);
	const start = metadata.packages.find((entry) => own.has(entry.id) && entry.name === "bigjson");
	const seen = new Set([start.id]);
	for (const id of seen) {
		for (const { pkg, dep_kinds } of nodes.get(id).deps) {
			if (dep_kinds.some(({ kind }) => kind === null)) {
				seen.add(pkg);
			}
		}
	}
	return [...seen]
		.filter((id) => !own.has(id))
		.map((id) => packages.get(id))
		.sort((a, b) => (`${a.name} ${a.version}` < `${b.name} ${b.version}` ? -1 : 1));
}

function metadataOf(target) {
	const args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", target];
	return JSON.parse(execFileSync("cargo", args, { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28 }));
}

// The licence files of a crate, also those of code of others inside of it.
function textsOf(folder) {
	const found = [];
	for (const entry of readdirSync(folder, { withFileTypes: true })) {
		const full = path.join(folder, entry.name);
		if (entry.isDirectory()) {
			if (!["tests", "test", "examples", "benches"].includes(entry.name)) {
				found.push(...textsOf(full));
			}
		} else if (
			/^(licen[cs]e|copying|copyright|notice|unlicen[cs]e)([-_.].*)?$/i.test(entry.name) &&
			!/\.(rs|html)$/.test(entry.name)
		) {
			found.push(full);
		}
	}
	return found.sort();
}

const plain = (text) => `${text.replaceAll("\r\n", "\n").trim()}\n`;

// The notice for a crate that has no licence file: what its manifest says, and
// the usual text, if there is one here. Otherwise nothing: also when it needs the
// texts of several licences at once.
function noticeOf(crate) {
	const file = path.join(ROOT, "npm", "licences", "MIT.txt");
	if (!/(^|[\s(/])MIT($|[\s)/])/.test(crate.license) || /\bAND\b/.test(crate.license)) {
		return undefined;
	}
	const authors = crate.authors.map((name) => name.replace(/\s*<[^>]*>/, "")).filter((name) => name !== "");
	const who = authors.length > 0 ? authors.join(", ") : `the authors of ${crate.name}`;
	return `MIT License\n\nCopyright (c) ${who}\n\n${readFileSync(file, "utf8")}`;
}

// The notices of the standard library lie beside each compiler.
function standardLibrary() {
	const sysroot = execFileSync("rustc", ["--print", "sysroot"], { cwd: ROOT, encoding: "utf8" }).trim();
	const html = readFileSync(path.join(sysroot, "share/doc/rust/COPYRIGHT-library.html"), "utf8");
	const signs = { lt: "<", gt: ">", quot: '"', amp: "&" };
	return html
		.replace(/<(style|head)\b[\s\S]*?<\/\1>/g, "")
		.replace(/<[^>]*>/g, "")
		.replace(/&#x([0-9a-f]+);/gi, (_, code) => String.fromCodePoint(Number.parseInt(code, 16)))
		.replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(Number(code)))
		.replace(/&(lt|gt|quot|amp);/g, (_, name) => signs[name])
		.replace(/[ \t]+$/gm, "")
		.replace(/\n{3,}/g, "\n\n");
}

// Each font of the page needs the licence text of its family beside it.
export function fontsOf(folder) {
	const files = readdirSync(folder);
	const families = files.filter((name) => /\.(woff2?|ttf|otf)$/.test(name)).map((name) => name.split("-")[0]);
	const parts = [];
	const problems = [];
	for (const family of [...new Set(families)].sort()) {
		const file = path.join(folder, `${family}-OFL.txt`);
		const text = existsSync(file) ? readFileSync(file, "utf8") : "";
		if (/SIL Open Font License, Version 1\.1/i.test(text)) {
			parts.push({ name: `The font ${family}`, licence: "OFL-1.1", texts: [text] });
		} else {
			problems.push(`the font ${family} has no text of OFL-1.1`);
		}
	}
	return { parts, problems };
}

// The page takes in no npm package. When that changes, somebody has to teach
// this file where their licences are.
export function pageProblems(manifest) {
	const names = Object.keys({ ...manifest.dependencies, ...manifest.optionalDependencies });
	return names.map((name) => `the page takes in ${name}, and nobody has looked at its licence`);
}

export function crateParts(crates) {
	const parts = [];
	const problems = [];
	for (const crate of crates) {
		const name = `${crate.name} ${crate.version}`;
		if (!fits(crate.license)) {
			problems.push(`${name} has the licence ${JSON.stringify(crate.license)}, which is not in the list`);
			continue;
		}
		let texts = textsOf(path.dirname(crate.manifest_path))
			.map((file) => readFileSync(file, "utf8"))
			.filter((text) => text.trim() !== "");
		if (texts.length === 0) {
			const notice = noticeOf(crate);
			if (notice === undefined) {
				problems.push(`${name} has no licence text`);
				continue;
			}
			texts = [notice];
		}
		parts.push({ name, licence: crate.license, texts });
	}
	return { parts, problems };
}

// One text for everything: first what is in the program, then each text once,
// because hundreds of crates share a few.
export function document(parts) {
	const texts = new Map();
	const lines = parts.map(({ name, licence, texts: own }) => {
		const numbers = own.map((text) => {
			const known = plain(text);
			if (!texts.has(known)) {
				texts.set(known, texts.size + 1);
			}
			return texts.get(known);
		});
		return `- ${name}: ${licence}; ${[...new Set(numbers)].map((number) => `[${number}]`).join(" ")}`;
	});
	const blocks = [...texts].map(([text, number]) => `${"=".repeat(78)}\n[${number}]\n\n${text}`);
	return `The program bigjson contains, or was built with, the work of others. This is what\nit is, with the number of each licence text below.\n\n${lines.join("\n")}\n\n${blocks.join("\n")}`;
}

const cratesFor = (target) => cratesOf(metadataOf(target));
const manifestOfPage = () => JSON.parse(readFileSync(path.join(ROOT, "web/package.json"), "utf8"));

// The text for one platform, and what is wrong with it. A test gives crates and a
// page of its own.
export function thirdParty(platform, { crates: find = cratesFor, page = manifestOfPage() } = {}) {
	const crates = crateParts(find(TARGETS[platform]));
	const fonts = fontsOf(path.join(ROOT, "web/src/fonts"));
	const parts = [
		...crates.parts,
		{ name: "The Rust standard library", licence: "MIT OR Apache-2.0, and others", texts: [standardLibrary()] },
		...(platform.startsWith("linux-")
			? [
					{
						name: "musl",
						licence: "MIT, and others",
						texts: [readFileSync(path.join(ROOT, "npm/licences/musl.txt"), "utf8")],
					},
				]
			: []),
		...fonts.parts,
	];
	return { text: document(parts), problems: [...crates.problems, ...fonts.problems, ...pageProblems(page)] };
}
