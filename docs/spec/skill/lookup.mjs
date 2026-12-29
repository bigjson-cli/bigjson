// Small answers from the maps, for agents.
// node docs/spec/skill/lookup.mjs features
//   | steps <feature> | step <feature> <id or label>
//   | code <feature> "<message as seen>" | find <feature> "<text>" [--full] | find-all "<text>" [--full]
import { main, readArgs, sourceOf } from '../tools/lib/args.mjs';
import { mapsOf } from '../tools/lib/data.mjs';
import { factsOf } from '../tools/lib/facts.mjs';
import { stepsOf } from '../tools/lib/map.mjs';

const USAGE = 'usage: lookup.mjs features | steps <feature> | step <feature> <id or label> | code <feature> "<message>" | find <feature> "<text>" [--full] | find-all "<text>" [--full]';

/** So many letters of a hit are shown before what was looked for, and in all. */
const BEFORE = 50;
const AROUND = 130;

const count = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;

const headline = (block) => {
  const way = block.from.length ? ` ${block.from.join(',')}${block.to ? `>${block.to}` : ''}` : '';
  const who = block.props.actor?.value ?? '?';
  const when = block.props.when ? `: ${block.props.when.value}` : '';
  return `${block.id}${way}${block.label ? ` "${block.label}"` : ''} (${who}${when})`;
};

const forms = (facts, id) => (facts.texts.get(id)?.forms ?? []).map((form) => `"${form}"`).join(' / ');
const said = (facts, ids) => ids.map((id) => forms(facts, id)).join(' / ');
const keysOf = (guard) => [...guard.texts, ...guard.pages];
const notes = (map) => [...(map.sections.rules ?? []), ...(map.sections.effects ?? [])];

/** The rules and effects that name one of the steps, below a heading. */
function below(map, ids, heading) {
  const rows = notes(map).filter((row) => stepsOf(row).some((step) => ids.includes(step)));
  return rows.length ? ['', heading, ...rows.map((row) => row.text)] : [];
}

function step(map, facts, wanted) {
  const lower = wanted.toLowerCase();
  return map.blocks
    .filter((block) => block.id.toLowerCase() === lower || block.label?.toLowerCase() === lower)
    .flatMap((block) => [
      ...block.lines.flatMap(({ line, text }) => {
        const guard = block.guards.find((g) => g.line === line);
        if (!guard) return [text];
        const shown = guard.pages.length ? [`   the page shows: ${said(facts, guard.pages)}`] : [];
        return [text, `   message: ${said(facts, guard.texts) || 'nothing is shown'}`, ...shown];
      }),
      ...below(map, [block.id], 'Rules and effects for this step:'),
    ]);
}

const plain = (value) => value.replace(/\s+/g, ' ').trim().replace(/\.$/, '');

/** The sentences of a text, or the lines and sentences of what was pasted. */
const sentences = (value) => value.split(/\n+|(?<=[.?!])\s+/).map((part) => part.trim()).filter(Boolean);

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

/**
 * How well a message that was seen fits a text: 3 it is the text, 2 it is one of its
 * sentences, 1 the text stands inside of it, 0 not at all. With the length of the fixed words.
 */
function fit(message, form) {
  const seen = plain(message);
  const tried = (value, level, whole) => {
    const { source, fixed } = patternOf(value);
    // A part of a longer text of the screen has to say enough by itself.
    if (fixed === 0 || (!whole && fixed < 10)) return null;
    const match = new RegExp(whole ? `^${source}$` : source, 'su').exec(seen);
    return match ? { level, fixed, inner: match.slice(1) } : null;
  };
  const parts = sentences(form);
  return (
    tried(form, 3, true) ??
    (parts.length > 1 ? parts.map((part) => tried(part, 2, true)).find(Boolean) : null) ??
    tried(form, 1, false)
  );
}

/** Every text that a map stands for: behind its keys, and quoted by its rules and effects. */
function textsOf(map, facts) {
  const ids = new Set(map.blocks.flatMap((block) => block.guards.flatMap(keysOf)));
  for (const row of map.sections.codes ?? []) ids.add(row.cells[2]);
  for (const row of map.sections.events ?? []) {
    for (const [id, text] of facts.texts) if (text.forms.includes(row.cells[1].slice(1, -1))) ids.add(id);
  }
  return [
    ...[...ids].map((id) => ({ id, forms: facts.texts.get(id)?.forms ?? [] })),
    ...notes(map).flatMap((row) => [...row.text.matchAll(/"([^"]+)"/g)].map(([, form]) => ({ row, forms: [form] }))),
  ];
}

/** The texts that the message can be, the closest ones; `least` says how close they have to be. */
function closest(texts, message, least = 1) {
  const found = texts.flatMap((text) =>
    text.forms.map((form) => fit(message, form)).filter((f) => f && f.level >= least).map((f) => ({ ...f, text })),
  );
  const level = Math.max(0, ...found.map((f) => f.level));
  const fixed = Math.max(0, ...found.filter((f) => f.level === level).map((f) => f.fixed));
  const best = found.filter((f) => f.level === level && f.fixed === fixed);
  // Then the reasons and questions that stand inside of the message.
  for (const match of [...best]) for (const inner of match.inner) best.push(...closest(texts, inner));
  return best;
}

/** What is shown for one message: the text or the line that quotes it, and its guards. */
function shown(map, facts, matches) {
  const lines = [];
  const steps = [];
  for (const match of new Set(matches.map((m) => m.text))) {
    if (match.row) {
      lines.push(match.row.text);
      steps.push(...stepsOf(match.row));
      continue;
    }
    const text = facts.texts.get(match.id);
    const used = map.blocks.flatMap((block) =>
      block.guards
        .filter((g) => keysOf(g).includes(match.id))
        .map((g) => {
          steps.push(block.id);
          return `  ${block.id} g${g.n}${block.label ? ` "${block.label}"` : ''}: ${g.must}`;
        }),
    );
    const codes = (map.sections.codes ?? []).filter((row) => row.cells[2] === match.id).map((row) => row.cells[0]);
    const name = text.code ?? codes[0];
    lines.push(`${forms(facts, match.id)} (text ${match.id}${name ? `, ${name}` : ''})`, ...used);
  }
  return { lines, steps };
}

function code(map, facts, seen) {
  const texts = textsOf(map, facts);
  const parts = sentences(seen);
  // Several sentences that are one message are that message; else each stands for itself.
  let matches = closest(texts, seen, parts.length > 1 ? 3 : 1);
  let lines;
  let steps;
  if (matches.length || parts.length < 2) ({ lines, steps } = shown(map, facts, matches));
  else {
    const each = parts.map((part) => ({ part, ...shown(map, facts, closest(texts, part)) }));
    if (each.every((found) => !found.lines.length)) return [];
    lines = ['Not documented as a whole. By its sentences:'];
    for (const found of each) lines.push(found.lines.length ? `found: ${found.part}` : `not found: ${found.part}`, ...found.lines);
    steps = each.flatMap((found) => found.steps);
  }
  if (!lines.length) return [];
  const ids = map.blocks.map((block) => block.id).filter((id) => steps.includes(id));
  return [...lines, ...below(map, ids, `Rules and effects for ${ids.join(', ')}:`)];
}

/** The lines of a map that have the words, or a key whose text has them or is them. */
function hits(map, facts, wanted) {
  const lower = wanted.toLowerCase();
  const has = (value) => value.toLowerCase().includes(lower);
  // Several sentences that stand in no line as they are must be one text as a whole.
  const least = sentences(wanted).length > 1 ? 3 : 1;
  const stands = (id) => (facts.texts.get(id)?.forms ?? []).some((form) => has(form) || fit(wanted, form)?.level >= least);
  const found = [];
  const look = (name, text, keys) => {
    const behind = keys.filter(stands);
    if (!has(text) && !behind.length) return;
    // The sentence beside its key; a line of `codes` or `events` has it already.
    const beside = said(facts, behind.length ? behind : keys);
    const repeats = !beside || keys.every((id) => (facts.texts.get(id)?.forms ?? []).every((form) => text.includes(form)));
    found.push({ name, text: repeats ? text : `${text}  = ${beside}` });
  };
  for (const [section, rows] of Object.entries(map.sections)) {
    for (const row of rows) {
      const note = section === 'rules' || section === 'effects';
      look(note ? row.text.split(' ')[0] : section, row.text, section === 'codes' ? [row.cells[2]] : []);
    }
  }
  for (const block of map.blocks) {
    const name = block.label ? `${block.id} "${block.label}"` : `${block.id} (${block.from.join(',')}${block.to ? `>${block.to}` : ''})`;
    for (const { line, text } of block.lines) {
      const guard = block.guards.find((g) => g.line === line);
      look(name, text, guard ? keysOf(guard) : []);
    }
  }
  return found;
}

/** One hit on one line: the part around what was looked for, or the sentence behind the key. */
function cut({ name, text }, wanted) {
  const whole = text.startsWith(`${name} | `) ? text.slice(name.length + 3) : text;
  let at = whole.toLowerCase().indexOf(wanted.toLowerCase());
  if (at < 0) at = Math.max(0, whole.indexOf('  = '));
  const from = Math.max(0, Math.min(at - BEFORE, whole.length - AROUND));
  return `${name}: ${from > 0 ? '…' : ''}${whole.slice(from, from + AROUND)}${from + AROUND < whole.length ? '…' : ''}`;
}

function find(maps, facts, wanted, { full, named }) {
  const search = (words) =>
    maps.flatMap((map) =>
      hits(map, facts, words).map((hit) => `${named ? `${map.feature} ` : ''}${full ? `${hit.name}: ${hit.text}` : cut(hit, words)}`),
    );
  const whole = search(wanted);
  if (whole.length) return [...whole, count(whole.length, 'hit')];
  const parts = sentences(wanted);
  const each = parts.length < 2 ? [] : parts.map((part) => ({ part, lines: search(part) }));
  const total = each.reduce((sum, { lines }) => sum + lines.length, 0);
  if (!total) return [];
  return [
    'Not documented as a whole. By its sentences:',
    ...each.flatMap(({ part, lines }) => [lines.length ? `found: ${part}` : `not found: ${part}`, ...lines]),
    count(total, 'hit'),
  ];
}

main((words) => {
  // Options of the tool stand before the command, so that words with two dashes can be looked for.
  let at = 0;
  while (words[at] === '--root' || words[at] === '--ref') at += 2;
  const options = readArgs(words.slice(0, at));
  const full = words.slice(at).includes('--full');
  const [command, ...rest] = words.slice(at).filter((word) => word !== '--full');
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
    out = find(maps, facts, rest[0], { full, named: true });
  } else if (map) {
    if (command === 'steps') out = map.blocks.map(headline);
    if (command === 'step') out = step(map, facts, rest[1]);
    if (command === 'code') out = code(map, facts, rest[1]);
    if (command === 'find') out = find([map], facts, rest[1], { full, named: false });
  }
  process.stdout.write(out.length ? `${out.join('\n')}\n` : 'not documented\n');
  return out.length ? 0 : 1;
});
