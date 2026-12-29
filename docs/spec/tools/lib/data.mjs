// The maps and the flows of the working tree.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseMap } from './map.mjs';

const NOT_FEATURES = new Set(['tools', 'skill']);

export function mapsOf(root) {
  const spec = join(root, 'docs/spec');
  if (!existsSync(spec)) return [];
  return readdirSync(spec, { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && !NOT_FEATURES.has(entry.name))
    .map((entry) => ({ feature: entry.name, path: `docs/spec/${entry.name}/map.md` }))
    .filter(({ path }) => existsSync(join(root, path)))
    .sort((a, b) => a.feature.localeCompare(b.feature))
    .map((found) => {
      const map = parseMap(readFileSync(join(root, found.path), 'utf8'));
      // The folder names the feature; `said` is what the first line says.
      return { ...map, ...found, said: map.feature };
    });
}

export function flowsOf(root) {
  const folder = join(root, 'docs/flows');
  if (!existsSync(folder)) return [];
  return readdirSync(folder)
    .filter((name) => name.endsWith('.json'))
    .sort()
    .map((name) => {
      const path = `docs/flows/${name}`;
      const text = readFileSync(join(root, path), 'utf8');
      const flow = { path, file: name.slice(0, -5), text, data: null, error: null };
      try {
        flow.data = JSON.parse(text);
      } catch (error) {
        const at = /position (\d+)/.exec(error.message)?.[1];
        flow.error = { line: at ? text.slice(0, Number(at)).split('\n').length : 1, msg: 'this is no JSON' };
      }
      return flow;
    });
}

/** The line of a flow on which `needle` stands, from `after` on; line 1 if nowhere. */
export function lineOf(text, needle, after = 0) {
  const from = after ? text.indexOf(after) : 0;
  const at = text.indexOf(needle, Math.max(0, from));
  return at < 0 ? 1 : text.slice(0, at).split('\n').length;
}

/** Every function that a map names, with the lines that name it. */
export function namedFunctions(map) {
  const named = new Map();
  const add = (name, line) => {
    const lines = named.get(name) ?? [];
    if (!lines.includes(line)) named.set(name, [...lines, line]);
  };
  for (const block of map.blocks) {
    const fn = block.props.fn;
    for (const name of fn?.value.split(';') ?? []) add(name.trim(), fn.line);
    for (const guard of block.guards) for (const name of guard.fns) add(name, guard.line);
  }
  for (const [section, cell] of [['rules', 2], ['effects', 3]]) {
    for (const row of map.sections[section] ?? []) {
      for (const name of row.cells[cell].split(';')) add(name.trim(), row.line);
    }
  }
  named.delete('');
  return named;
}

export const lockPath = (feature) => `docs/spec/${feature}/map.lock`;
