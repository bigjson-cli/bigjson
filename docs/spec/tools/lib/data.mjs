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
      let text = null;
      try {
        text = readFileSync(join(root, found.path), 'utf8');
      } catch {
        // Told by the checker; the others are read all the same.
      }
      const map = parseMap(text ?? '');
      // The folder names the feature; `said` is what the first line says.
      return { ...map, ...found, said: map.feature, unreadable: text === null };
    });
}

const isObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);
const isTexts = (value) => Array.isArray(value) && value.every((item) => typeof item === 'string');

/** The flow with everything left out that has not its form, and a finding for each of those. */
function shaped(data, text) {
  const errors = [];
  const wrong = (msg, near) => errors.push({ line: lineOf(text, near), msg });
  if (!isObject(data)) return { data: null, errors: [{ line: 1, msg: 'the flow is no object' }] };
  const listOf = (key) => {
    if (data[key] === undefined && key === 'not_shown') return [];
    if (Array.isArray(data[key])) return data[key];
    wrong(`\`${key}\` is no list`, `"${key}"`);
    return [];
  };
  if (typeof data.root !== 'string') wrong('`root` is no text', '"root"');
  const nodes = listOf('nodes').filter((node) => {
    if (!isObject(node)) wrong('a node is no object', '"nodes"');
    else if (typeof node.id !== 'string') wrong('a node has no id', typeof node.name === 'string' ? `"name": ${JSON.stringify(node.name)}` : '"nodes"');
    else return true;
    return false;
  }).map((node) => {
    const kept = { ...node };
    const drop = (key, form) => {
      wrong(`\`${key}\` of \`${node.id}\` is no ${form}`, `"id": "${node.id}"`);
      delete kept[key];
    };
    for (const key of ['types', 'transitions']) if (key in kept && !isTexts(kept[key])) drop(key, 'list of texts');
    for (const key of ['name', 'actor', 'status', 'detail', 'picture', 'no_shot']) if (key in kept && typeof kept[key] !== 'string') drop(key, 'text');
    return kept;
  });
  const edges = listOf('edges').filter((edge) => {
    const right = isObject(edge) && typeof edge.from === 'string' && typeof edge.to === 'string';
    if (!right) wrong('an edge wants `from` and `to`', '"edges"');
    return right;
  }).map((edge) => (typeof edge.label === 'string' ? edge : { ...edge, label: '' }));
  const notShown = listOf('not_shown').filter((entry) => {
    const right = isObject(entry) && typeof entry.value === 'string' && typeof entry.reason === 'string';
    if (!right) wrong('an entry of `not_shown` wants `value` and `reason`', '"not_shown"');
    return right;
  });
  return { data: { ...data, nodes, edges, not_shown: notShown }, errors };
}

export function flowsOf(root) {
  const folder = join(root, 'docs/flows');
  if (!existsSync(folder)) return [];
  return readdirSync(folder)
    .filter((name) => name.endsWith('.json'))
    .sort()
    .map((name) => {
      const path = `docs/flows/${name}`;
      const flow = { path, file: name.slice(0, -5), text: '', data: null, errors: [] };
      try {
        flow.text = readFileSync(join(root, path), 'utf8');
      } catch {
        return { ...flow, errors: [{ line: 1, msg: 'this file cannot be read' }] };
      }
      try {
        return { ...flow, ...shaped(JSON.parse(flow.text), flow.text) };
      } catch (error) {
        const at = /position (\d+)/.exec(error.message)?.[1];
        const line = at ? flow.text.slice(0, Number(at)).split('\n').length : 1;
        return { ...flow, errors: [{ line, msg: 'this is no JSON' }] };
      }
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
