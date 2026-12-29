// Small answers from the maps, for agents.
// node docs/spec/skill/lookup.mjs features
//   | steps <feature> | step <feature> <id or label>
//   | code <feature> "<message as seen>" | find <feature> "<text>" | find-all "<text>"
import { main, readArgs, sourceOf } from '../tools/lib/args.mjs';
import { mapsOf } from '../tools/lib/data.mjs';
import { factsOf } from '../tools/lib/facts.mjs';

const USAGE = 'usage: lookup.mjs features | steps <feature> | step <feature> <id or label> | code <feature> "<message>" | find <feature> "<text>" | find-all "<text>"';

const count = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;

const headline = (block) => {
  const way = block.from.length ? ` ${block.from.join(',')}${block.to ? `>${block.to}` : ''}` : '';
  const who = block.props.actor?.value ?? '?';
  const when = block.props.when ? `: ${block.props.when.value}` : '';
  return `${block.id}${way}${block.label ? ` "${block.label}"` : ''} (${who}${when})`;
};

const forms = (facts, id) => (facts.texts.get(id)?.forms ?? []).map((form) => `"${form}"`).join(' / ');
const said = (facts, ids) => ids.map((id) => forms(facts, id)).join(' / ');

function step(map, facts, wanted) {
  const lower = wanted.toLowerCase();
  return map.blocks
    .filter((block) => block.id.toLowerCase() === lower || block.label?.toLowerCase() === lower)
    .flatMap((block) =>
      block.lines.flatMap(({ line, text }) => {
        const guard = block.guards.find((g) => g.line === line);
        if (!guard) return [text];
        const shown = guard.pages.length ? [`   the page shows: ${said(facts, guard.pages)}`] : [];
        return [text, `   message: ${said(facts, guard.texts) || 'nothing is shown'}`, ...shown];
      }),
    );
}

const plain = (value) => value.replace(/\s+/g, ' ').trim().replace(/\.$/, '');

/** A message of the catalogue as a pattern: any value stands in the place of `{name}`, and a
 * value that is itself a text, `{name:text}`, is kept to be looked up. */
function patternOf(form) {
  const parts = plain(form).split(/(\{\{|\}\}|\{[^{}]*\})/);
  let fixed = 0;
  const source = parts.map((part) => {
    if (/^\{[^{}]+:text\}$/.test(part)) return '(.+?)';
    if (/^\{[^{}]+\}$/.test(part)) return '.+?';
    const text = part === '{{' ? '{' : part === '}}' ? '}' : part;
    fixed += text.length;
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  });
  return { source: source.join(''), fixed };
}

/** The texts of a map that the seen message can be, the closest ones first. */
function textsFor(map, facts, seen) {
  const ids = new Set();
  for (const block of map.blocks) for (const guard of block.guards) for (const id of [...guard.texts, ...guard.pages]) ids.add(id);
  for (const row of map.sections.codes ?? []) ids.add(row.cells[2]);
  for (const row of map.sections.events ?? []) {
    for (const [id, text] of facts.texts) if (text.forms.includes(row.cells[1].slice(1, -1))) ids.add(id);
  }
  const found = (message, whole) =>
    [...ids].flatMap((id) =>
      (facts.texts.get(id)?.forms ?? []).flatMap((form) => {
        const { source, fixed } = patternOf(form);
        // A part of a longer text of the screen has to say enough by itself.
        if (fixed === 0 || (!whole && fixed < 10)) return [];
        const match = new RegExp(whole ? `^${source}$` : source, 'su').exec(message);
        return match ? [{ id, fixed, inner: match.slice(1) }] : [];
      }),
    );
  const closest = (message) => {
    let matches = found(message, true);
    if (!matches.length) matches = found(message, false);
    const most = Math.max(0, ...matches.map((m) => m.fixed));
    return matches.filter((m) => m.fixed === most);
  };
  const matches = closest(plain(seen));
  // Then the reasons and questions that stand inside of the message.
  for (const match of matches) for (const inner of match.inner) matches.push(...closest(plain(inner)));
  return [...new Set(matches.map((m) => m.id))];
}

function code(map, facts, seen) {
  return textsFor(map, facts, seen).flatMap((id) => {
    const text = facts.texts.get(id);
    const used = map.blocks.flatMap((block) =>
      block.guards
        .filter((g) => g.texts.includes(id) || g.pages.includes(id))
        .map((g) => `  ${block.id} g${g.n}${block.label ? ` "${block.label}"` : ''}: ${g.must}`),
    );
    const codes = (map.sections.codes ?? []).filter((row) => row.cells[2] === id).map((row) => row.cells[0]);
    const name = text.code ?? codes[0];
    return [`${forms(facts, id)} (text ${id}${name ? `, ${name}` : ''})`, ...used];
  });
}

/** The lines of a map that have the text, each with its block or its section. */
function find(map, facts, wanted) {
  const lower = wanted.toLowerCase();
  const has = (value) => value.toLowerCase().includes(lower);
  const found = [];
  for (const [section, rows] of Object.entries(map.sections)) {
    for (const row of rows) if (has(row.text)) found.push(`${section}: ${row.text}`);
  }
  for (const block of map.blocks) {
    for (const { line, text } of block.lines) {
      const guard = block.guards.find((g) => g.line === line);
      const message = guard ? said(facts, [...guard.texts, ...guard.pages]) : '';
      if (has(text) || has(message)) found.push(`${block.id}: ${text}${message && !has(text) ? `  message: ${message}` : ''}`);
    }
  }
  return found;
}

main((words) => {
  const options = readArgs(words);
  const [command, ...rest] = options.rest;
  const wants = { features: 0, steps: 1, step: 2, code: 2, find: 2, 'find-all': 1 };
  if (wants[command] !== rest.length) throw new Error(USAGE);
  const maps = mapsOf(options.root);
  const facts = ['step', 'code', 'find', 'find-all'].includes(command) ? factsOf(sourceOf(options)) : null;
  const map = maps.find((each) => each.feature === rest[0]);
  let out = [];
  if (command === 'features') {
    out = maps.map((each) => {
      const of = (letter) => each.blocks.filter((b) => b.letter === letter).length;
      return `${each.feature}: ${count(of('T'), 'transition')}, ${count(of('A'), 'action')}`;
    });
  } else if (command === 'find-all') {
    out = maps.flatMap((each) => find(each, facts, rest[0]).map((line) => `${each.feature} ${line}`));
  } else if (map) {
    if (command === 'steps') out = map.blocks.map(headline);
    if (command === 'step') out = step(map, facts, rest[1]);
    if (command === 'code') out = code(map, facts, rest[1]);
    if (command === 'find') out = find(map, facts, rest[1]);
  }
  process.stdout.write(out.length ? `${out.join('\n')}\n` : 'not documented\n');
  return out.length ? 0 : 1;
});
