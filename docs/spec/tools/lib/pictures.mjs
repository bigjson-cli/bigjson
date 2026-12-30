// What a picture of a flow can show: the functions of the page and the texts of the steps that
// its node names, and the constants of the files of those functions and of the functions of the
// rules of these steps.
import { createHash } from 'node:crypto';
import { list, stepsOf } from './map.mjs';

export const pictureLockPath = (flow) => `docs/flows/${flow}.lock`;

const short = (value) => createHash('sha256').update(value).digest('hex').slice(0, 16);
const onPage = (names) => names.filter((name) => name.includes('#'));

/** `function <name>`, `text <id>` and `constant <name>` of one node, each with its print. */
function itemsOf(node, maps, facts) {
  const items = new Map();
  const files = new Set();
  for (const ref of node.transitions ?? []) {
    const [feature, id] = ref.split(':');
    const map = maps.find((each) => each.feature === feature);
    const block = map?.blocks.find((each) => each.id === id);
    if (!block) continue;
    const named = onPage([...list(block.props.fn?.value ?? ''), ...block.guards.flatMap((guard) => guard.fns)]);
    for (const name of named) {
      items.set(`function ${name}`, short((facts.functions.get(name) ?? []).map((f) => f.print).join()));
    }
    for (const text of block.guards.flatMap((guard) => [...guard.texts, ...guard.pages])) {
      items.set(`text ${text}`, short(JSON.stringify(facts.texts.get(text)?.forms ?? null)));
    }
    const rows = [...(map.sections.rules ?? []), ...(map.sections.effects ?? [])].filter((row) => stepsOf(row).includes(id));
    const noted = rows.flatMap((row) => list(row.cells[row.text.startsWith('R-') ? 2 : 3]));
    for (const name of [...named, ...onPage(noted)]) files.add(name.split('#')[0]);
  }
  for (const file of files) {
    for (const name of facts.used.get(file) ?? []) items.set(`constant ${name}`, short(facts.pageConstants.get(name)));
  }
  return items;
}

/** The items of every picture of a flow, by the name of its file. */
export function picturesOf(flow, maps, facts) {
  const pictures = new Map();
  for (const node of flow.nodes) {
    if (!node.picture) continue;
    const items = pictures.get(node.picture)?.items ?? new Map();
    for (const [key, print] of itemsOf(node, maps, facts)) items.set(key, print);
    pictures.set(node.picture, { node, items });
  }
  return pictures;
}

/** The lines of a lock: `<picture> <function|text|constant> <name> <print>`. */
export function readLock(text) {
  const locked = new Map();
  text.split('\n').forEach((line, at) => {
    const [picture, kind, name, print] = line.split(' ');
    if (!print) return;
    const found = locked.get(picture) ?? { line: at + 1, items: new Map() };
    found.items.set(`${kind} ${name}`, print);
    locked.set(picture, found);
  });
  return locked;
}
