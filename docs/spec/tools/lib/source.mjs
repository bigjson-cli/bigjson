// The files of the code, from the working tree or from a commit.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const SKIPPED = new Set(['node_modules', 'target', 'dist', '.git']);

function walk(root, folder, into) {
  if (!existsSync(join(root, folder))) return into;
  for (const entry of readdirSync(join(root, folder), { withFileTypes: true })) {
    if (SKIPPED.has(entry.name)) continue;
    const path = `${folder}/${entry.name}`;
    if (entry.isDirectory()) walk(root, path, into);
    else into.push(path);
  }
  return into;
}

export function diskSource(root) {
  return {
    list: () => ['crates', 'web/src'].flatMap((folder) => walk(root, folder, [])).sort(),
    read: (path) => (existsSync(join(root, path)) ? readFileSync(join(root, path), 'utf8') : null),
    bytes: (path) => (existsSync(join(root, path)) ? readFileSync(join(root, path)) : null),
  };
}

export function gitSource(root, ref) {
  const git = (args, encoding) =>
    execFileSync('git', ['-C', root, ...args], { encoding, maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'pipe'] });
  let commit;
  try {
    commit = git(['rev-parse', '--verify', '--end-of-options', `${ref}^{commit}`], 'utf8').trim();
  } catch {
    throw new Error(`no commit \`${ref}\``);
  }
  const listed = git(['ls-tree', '-r', '-z', '--name-only', commit, '--', 'crates', 'web/src'], 'utf8');
  const paths = new Set(listed.split('\0').filter(Boolean));
  const show = (path, encoding) => (paths.has(path) ? git(['show', `${commit}:${path}`], encoding) : null);
  return {
    list: () => [...paths].sort(),
    read: (path) => show(path, 'utf8'),
    bytes: (path) => show(path, 'buffer'),
  };
}
