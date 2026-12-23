// The registry of the smoke test answers for its own packages and no others.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

import { startRegistry } from "../registry.mjs";
import { packPackages } from "../smoke.mjs";

test("answers for its packages only", async (t) => {
	const root = await mkdtemp(path.join(tmpdir(), "bigjson-registry-"));
	t.after(() => rm(root, { recursive: true, force: true }));
	const folder = path.join(root, "in", "linux-x64");
	await mkdir(folder, { recursive: true });
	await writeFile(path.join(folder, "package.json"), JSON.stringify({ name: "@example/linux-x64", version: "1.2.3" }));

	const registry = await startRegistry(await packPackages(path.join(root, "in"), root));
	t.after(() => registry.close());
	assert.match(registry.url, /^http:\/\/127\.0\.0\.1:\d+\/$/);

	const document = await (await fetch(`${registry.url}@example%2flinux-x64`)).json();
	assert.equal(document["dist-tags"].latest, "1.2.3");
	const { dist } = document.versions["1.2.3"];
	const tarball = Buffer.from(await (await fetch(dist.tarball)).arrayBuffer());
	assert.equal(dist.integrity, `sha512-${createHash("sha512").update(tarball).digest("base64")}`);
	const manifest = execFileSync("tar", ["-xzOf", "-", "package/package.json"], { input: tarball });
	assert.equal(JSON.parse(manifest).name, "@example/linux-x64");

	// A packed file is used as it is.
	const packed = path.join(root, "tgz", "platforms");
	await mkdir(packed, { recursive: true });
	await writeFile(path.join(packed, "a.tgz"), tarball);
	const [again] = await packPackages(path.join(root, "tgz"), root);
	assert.deepEqual(again.bytes, await readFile(path.join(packed, "a.tgz")));
	assert.equal(again.manifest.name, "@example/linux-x64");

	for (const unknown of ["", "@example%2fother", "bigjson", "-/other.tgz", "../package.json"]) {
		assert.equal((await fetch(`${registry.url}${unknown}`)).status, 404, unknown);
	}
});
