// A package registry for the smoke test: an HTTP server on 127.0.0.1 that
// answers for the given packages only, and 404 for everything else.

import { createHash } from "node:crypto";
import { createServer } from "node:http";

// `packages` is a list of `{ manifest, bytes }`, the bytes of the `.tgz` file.
export async function startRegistry(packages) {
	const documents = new Map();
	const tarballs = new Map();
	const server = createServer((request, response) => {
		const address = request.url.slice(1);
		const tarball = tarballs.get(address);
		if (tarball !== undefined) {
			response.writeHead(200, { "content-type": "application/octet-stream" });
			response.end(tarball);
			return;
		}
		// npm asks for `@scope%2fname`.
		const document = documents.get(address.replace(/%2f/i, "/").replace(/%40/, "@"));
		response.writeHead(document === undefined ? 404 : 200, { "content-type": "application/json" });
		response.end(document ?? '{"error":"Not found"}');
	});
	await new Promise((resolve, reject) => {
		server.on("error", reject);
		server.listen(0, "127.0.0.1", resolve);
	});
	const url = `http://127.0.0.1:${server.address().port}/`;

	packages.forEach(({ manifest, bytes }, index) => {
		const tarball = `-/${index}.tgz`;
		tarballs.set(tarball, bytes);
		const dist = {
			tarball: url + tarball,
			integrity: `sha512-${createHash("sha512").update(bytes).digest("base64")}`,
			shasum: createHash("sha1").update(bytes).digest("hex"),
		};
		documents.set(
			manifest.name,
			JSON.stringify({
				name: manifest.name,
				"dist-tags": { latest: manifest.version },
				versions: { [manifest.version]: { ...manifest, dist } },
			}),
		);
	});

	const close = () => {
		server.closeAllConnections();
		return new Promise((resolve) => server.close(resolve));
	};
	return { url, close };
}
