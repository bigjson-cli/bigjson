// The functions of the program and the page by the names of a map, with a fingerprint of each.
import { createHash } from 'node:crypto';
import { parseRust } from './rust.mjs';
import { parseTs } from './ts.mjs';

const CRATES = { 'crates/bigjson/src/': [], 'crates/bigjson-core/src/': ['core'] };
const PAGE = 'web/src/';

/** The signature and the body without comments and white space: a changed string counts. */
const fingerprint = (tokens) =>
  createHash('sha256').update(tokens.map((t) => t.v).join('\x1f')).digest('hex').slice(0, 16);

/** The variants of `ErrorCode` that stand in the tokens of a function. */
const errorCodes = (tokens) =>
  new Set(tokens.flatMap((t, i) => (t.v === 'ErrorCode' && tokens[i + 1]?.v === '::' ? [tokens[i + 2]?.v] : [])));

/** The module path of a Rust file of the program or the core, or null for any other file. */
export function moduleOf(path) {
  const crate = Object.keys(CRATES).find((root) => path.startsWith(root));
  if (!crate || !path.endsWith('.rs')) return null;
  const parts = path.slice(crate.length, -3).split('/');
  if (parts.includes('tests')) return null;
  if (['mod', 'lib', 'main'].includes(parts.at(-1))) parts.pop();
  return [...CRATES[crate], ...parts];
}

export const isPage = (path) => path.startsWith(PAGE) && path.endsWith('.ts') && !path.endsWith('.d.ts');

export function functionsOf(path, text) {
  let found;
  const modules = moduleOf(path);
  if (modules) found = parseRust(text, modules).functions;
  else if (isPage(path)) {
    const file = path.slice(PAGE.length, -3);
    found = parseTs(text).map((f) => ({ ...f, name: `${file}#${f.name}` }));
  } else return [];
  return found.map(({ tokens, ...f }) => ({ ...f, path, print: fingerprint(tokens), sets: errorCodes(tokens) }));
}

/**
 * All functions by name. A function inside of another one has no name of its own: `inside`
 * gives for its name the one that stands around it.
 */
export function index(files) {
  const byName = new Map();
  byName.inside = new Map();
  for (const [path, text] of files) {
    const all = functionsOf(path, text);
    for (const f of all) {
      if (f.nested) {
        const around = all.find((o) => !o.nested && o.start <= f.start && f.end <= o.end);
        if (around) {
          byName.inside.set(f.name, around.name);
          continue;
        }
      }
      const list = byName.get(f.name);
      if (list) list.push(f);
      else byName.set(f.name, [f]);
    }
  }
  return byName;
}
