// Dependency-free static server for this folder. Binds to localhost only and
// never caches, so an edit to the mockup shows on the next reload.
import { createServer } from 'node:http';
import { readFile, stat } from 'node:fs/promises';
import { dirname, extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.PORT) || 4173;
const HOST = '127.0.0.1';
const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
};

/** Maps a request URL to a file inside ROOT, or null when it points outside. */
function locate(url) {
  let path;
  try {
    path = decodeURIComponent(url.split('?')[0]);
  } catch {
    return null;
  }
  if (path.includes('\0')) return null;
  const file = resolve(join(ROOT, path.endsWith('/') ? `${path}index.html` : path));
  return file.startsWith(ROOT + sep) ? file : null;
}

function send(res, status, type, body) {
  res.writeHead(status, { 'Content-Type': type, 'Cache-Control': 'no-store' });
  res.end(body);
}

const server = createServer(async (req, res) => {
  const file = locate(req.url ?? '/');
  if (!file) return send(res, 403, TYPES['.html'], 'Forbidden');
  try {
    if (!(await stat(file)).isFile()) throw new Error('not a file');
    send(res, 200, TYPES[extname(file)] ?? 'application/octet-stream', await readFile(file));
  } catch {
    send(res, 404, TYPES['.html'], 'Not found');
  }
});

server.listen(PORT, HOST, () => console.log(`bigjson mockup: http://localhost:${PORT}`));
