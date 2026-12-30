// Waits until the packages of all platforms can be installed:
//
//   node npm/wait.mjs --version <VERSION> [--registry <URL>] [--every <SECONDS>] [--at-most <SECONDS>]
//
// npm looks through each new version before it shows it. Whoever installs the main
// package before that gets no program. `release.yml` calls this before it publishes
// the main package.

import { existsSync, readFileSync, realpathSync } from "node:fs";
import path from "node:path";
import { setTimeout as pause } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import { ROOT, TARGETS } from "./licences.mjs";

export function platformPackages() {
	const { platformScope } = JSON.parse(readFileSync(path.join(ROOT, "npm/names.json"), "utf8"));
	return Object.keys(TARGETS).map((platform) => `${platformScope}/${platform}`);
}

// Whether the registry shows this version. No answer, and one that is no JSON,
// means: not yet.
async function isShown(registry, name, version, timeMax) {
	try {
		const response = await fetch(`${registry}/${name.replace("/", "%2f")}`, {
			// What npm itself asks for when it installs, and not from a cache.
			headers: { accept: "application/vnd.npm.install-v1+json", "cache-control": "no-cache" },
			signal: AbortSignal.timeout(timeMax),
		});
		const found = response.ok ? await response.json() : undefined;
		await response.body?.cancel().catch(() => {});
		return found?.versions?.[version] !== undefined;
	} catch {
		return false;
	}
}

async function waitFor(names, { version, registry, every, atMost }) {
	const end = Date.now() + atMost;
	let left = names;
	while (true) {
		const timeMax = Math.max(1, Math.min(30_000, end - Date.now()));
		const seen = await Promise.all(left.map((name) => isShown(registry, name, version, timeMax)));
		for (const name of left.filter((_, index) => seen[index])) {
			console.log(`${name} ${version} is there`);
		}
		left = left.filter((_, index) => !seen[index]);
		if (left.length === 0 || Date.now() + every > end) {
			return left;
		}
		await pause(every);
	}
}

async function main() {
	const { values } = parseArgs({
		options: {
			version: { type: "string" },
			registry: { type: "string", default: "https://registry.npmjs.org" },
			every: { type: "string", default: "30" },
			"at-most": { type: "string", default: "1800" },
		},
	});
	const { version, registry } = values;
	const [every, atMost] = [values.every, values["at-most"]].map((seconds) => Number(seconds) * 1000);
	if (version === undefined || !(every > 0) || !(atMost > 0)) {
		throw new Error("Usage: node npm/wait.mjs --version <VERSION> [--every <SECONDS>] [--at-most <SECONDS>]");
	}
	const left = await waitFor(platformPackages(), { version, registry, every, atMost });
	if (left.length > 0) {
		throw new Error(
			[
				`Not to be seen yet: ${left.map((name) => `${name} ${version}`).join(", ")}.`,
				"npm may still be looking through it. The main package is not published.",
				"Do not run this job again: npm refuses what is published already.",
				'When npm shows all five, download "packages" from the page of this run, unpack it, and in that folder:',
				"npm publish ./main/*.tgz --access public",
			].join("\n"),
		);
	}
}

// The real path, because that is the one of a module. Else a script that is reached through
// a link would do nothing, and that would look like a pass.
if (existsSync(process.argv[1] ?? "") && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
	main().then(
		() => process.exit(0),
		(error) => {
			console.error(error.message);
			process.exit(1);
		},
	);
}
