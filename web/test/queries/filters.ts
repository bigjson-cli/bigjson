// The shape of the tree of a filter as the cases have it (Conditions reference, section 17.2),
// and random filters over all of the language: those of `tests/form.rs` in the core.
import type { FilterNode } from '../../src/protocol/index.ts';

export function shapeOf(node: FilterNode): string {
  const not = node.not ? 'not ' : '';
  if (node.kind === 'level') return `${not}${node.join}[${node.nodes.map(shapeOf).join(', ')}]`;
  if (node.kind === 'code') return `${not}<${node.text}>`;
  const right = node.right.map(({ is, text }) => ` ${is} ${text}`).join(',');
  return `${not}{${node.field} ${node.op}${right}}`;
}

/** Numbers from 0 to 1, always the same ones for a seed: mulberry32. */
export function randomFrom(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32;
  };
}

/** Stands for a blank that may be missing, and for one that must be there. */
const [MAYBE, BLANK] = ['\u{1}', '\u{2}'];

const FIRST_STEPS = [
  ...['a', 'a', 'b', 'tags', 'msg', 'é', '𝒳', '_x1', '.a', '.and', '.not', '.true', '.len'],
  ...['."a b"', ".'a b'", '."😀"', '$record', '.'],
];
const STEPS = [
  ...['.a', '.b', '.and', '.or', '.in', '.is', '.null', '.any', '."a b"', '."\\u0061"', '."x and y"'],
  ...['.𝒳', '[0]', '[*]', '[]', '[-1]', `[${MAYBE}-${MAYBE}2${MAYBE}]`, `[${MAYBE}*${MAYBE}]`],
];
const LITERALS = [
  ...['1', '0', '2.50', '1e2', '-1', `-${MAYBE}2`, '"x"', "'a'", '""', '"a and b"', '"("', '"😀 or"'],
  ...['"\\"]"', "'\\''", '"\\u00e9\\ud83d\\ude00"', 'true', 'FALSE', 'null', 'Null'],
  ...['2026-12-15', '2026-12-15T10:00:00Z'],
];
const PATTERNS = ['/x/', '/A|b/i', '/[/)]/', '/\\/ and (😀)/', '//'];
const DOLLAR_NAMES = ['$line', '$bytes', '$valid', '$raw', '$key', '$LINE'];
const OF_ONE = ['len', 'type', 'lower', 'UPPER', 'number', 'text', 'json'];
const KINDS = ['string', 'number', 'date-time', 'Empty', 'null', 'json'];
const JOINS = [
  ...[`${BLANK}and${BLANK}`, `${BLANK}OR${BLANK}`, `${BLANK}or${BLANK}`],
  ...[`${MAYBE}&&${MAYBE}`, `${MAYBE}||${MAYBE}`],
];
const BLANKS = ['', ' ', '', ' ', '  ', '\t', '\n', '\r\n', '\u{a0}', '\u{3000}', '\u{feff}', '\u{2028}'];

/** A filter as somebody could type it. Some of them do not compile. */
export function randomFilter(random: () => number): string {
  const count = (most: number) => Math.floor(random() * most);
  const of = <T>(all: readonly T[]): T => all[count(all.length)] as T;
  const many = <T>(most: number, make: () => T): T[] => Array.from({ length: count(most) }, make);
  /** One of these, each as often as its number says. */
  const pick = (...all: [number, () => string][]): string => {
    let left = random() * all.reduce((sum, [weight]) => sum + weight, 0);
    for (const [weight, make] of all) {
      left -= weight;
      if (left < 0) return make();
    }
    return '';
  };

  const path = () => {
    let text = of(FIRST_STEPS);
    for (const step of many(3, () => of(STEPS))) {
      // Behind `.` alone only a bracket can follow.
      if (text !== '.' || step.startsWith('[')) text += step;
    }
    return text;
  };
  const operand = (depth: number): string => {
    const simple: [number, () => string][] = [
      [6, path],
      [4, () => of(LITERALS)],
      [2, () => of(DOLLAR_NAMES)],
      [1, () => of(PATTERNS)],
    ];
    if (depth <= 0 || random() < 0.6) return pick(...simple);
    const inner = () => operand(depth - 1);
    return pick(
      [4, () => `${of(OF_ONE)}${MAYBE}(${MAYBE}${path()}${MAYBE})`],
      [1, () => `${of(OF_ONE)}(${MAYBE}${inner()}${MAYBE})`],
      [1, () => `json(${path()}).c[0]`],
      [1, () => `sum(${path()},${MAYBE}${inner()})`],
      [2, () => `count(${path()}${MAYBE},${MAYBE}${test(depth - 1)})`],
      [2, () => `${inner()}${BLANK}${of(['+', '-', '*', '/', '%'])}${BLANK}${inner()}`],
      [1, () => `(${MAYBE}${inner()}${MAYBE})`],
      [1, () => `-${MAYBE}${path()}`],
      [1, () => `(${test(depth - 1)})`],
    );
  };
  const test = (depth: number): string => {
    const value = () => operand(depth);
    const not = () => (random() < 0.5 ? `not${BLANK}` : '');
    const list = () => many(4, () => of(LITERALS)).join(`${MAYBE},${MAYBE}`);
    const words = ['contains', 'ICONTAINS', 'startswith', 'endswith'];
    return pick(
      [6, () => `${value()}${MAYBE}${of(['==', '=', '!=', '>', '>=', '<', '<='])}${MAYBE}${value()}`],
      [3, () => `${value()}${BLANK}${of(words)}${BLANK}${value()}`],
      [3, () => `${value()}${BLANK}${not()}in${MAYBE}[${MAYBE}${list()}${MAYBE}]`],
      [2, () => `${value()}${BLANK}is${BLANK}${not()}${of(KINDS)}`],
      [2, () => `${value()}${BLANK}matches${MAYBE}${of(PATTERNS)}`],
      [2, () => `${of(['exists', 'missing', 'Exists'])}${MAYBE}(${MAYBE}${path()}${MAYBE})`],
      [1, () => `${of(['any', 'all'])}(${path()},${MAYBE}${test(depth - 1)})`],
      [2, value],
    );
  };
  const part = (depth: number): string => {
    if (depth <= 0 || random() < 0.35) return test(2);
    const inner = () => part(depth - 1);
    const joined = () => {
      let text = inner();
      for (let left = 1 + count(3); left > 0; left--) text += of(JOINS) + inner();
      return text;
    };
    return pick(
      [4, joined],
      [3, () => `(${joined()})`],
      [2, () => `(${MAYBE}${inner()}${MAYBE})`],
      [1, () => `((${inner()})${MAYBE})`],
      [2, () => `not${BLANK}${inner()}`],
      [2, () => `!${MAYBE}${inner()}`],
      [2, () => `not${MAYBE}(${inner()})`],
      [1, () => `!not${BLANK}(${inner()})`],
      [1, () => test(1)],
    );
  };
  const around = () => of(['', '', ' ', '\n', '\u{feff}']);
  const text = [...part(4)].map((character) => {
    if (character === MAYBE) return of(BLANKS);
    return character === BLANK ? of(BLANKS) || ' ' : character;
  });
  return around() + text.join('') + around();
}

/** A search as somebody could type it who sees these records: mostly a part of one of them. */
export function randomSearch(random: () => number, records: readonly string[]): string {
  const count = (most: number) => Math.floor(random() * most);
  const record = records[count(records.length)] ?? '';
  const from = count(record.length);
  // Whole characters: half of one is none in a message.
  const part = record.slice(from, from + 1 + count(12)).replace(/\p{Surrogate}/gu, '');
  const way = random();
  if (way < 0.2) return part.toUpperCase();
  if (way < 0.4) return part.toLowerCase();
  if (way < 0.5) return part.replace('e', 'é');
  if (way < 0.6) return ` ${part}`;
  // What stands in quotes is read, and typed as it is read.
  return way < 0.8 ? part.replace(/\\n/g, '\n').replace(/\\(?=")/g, '') : part;
}
