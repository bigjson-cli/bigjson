// The text of a filter from its tree, and the layout of a text. What a text means, the demo
// server says.
import { expect, it } from 'vitest';
import { formOf } from '../src/demo/form.ts';
import {
  boxesOf,
  type Code,
  type Level,
  laidOut,
  levelOf,
  onOneLine,
  type Row,
  rowsOf,
  wordsOf,
  writtenOf,
} from '../src/filtertext.ts';
import type { FilterNode } from '../src/protocol/index.ts';
import { cases, known, randomFilters, tokensOf } from './filters.ts';
import { shapeOf } from './queries/filters.ts';

const PATIENCE = 60_000;
const DESIGN = `level == "error"
and latency_ms > timeout_ms
and (
  service == "api"
  or path startswith "/v1/orders"
)`;

const random = randomFilters(10_000, 20_261_230);
const all = [...known(), ...random];
const treeOf = (text: string): FilterNode => {
  const tree = formOf(text);
  if (!tree) throw new Error(`It has no tree: ${text}`);
  return tree;
};
const written = (text: string) => writtenOf(levelOf(treeOf(text)));
const laid = (text: string) => laidOut(text, tokensOf(text));
const line = (text: string) => onOneLine(text, tokensOf(text));
const words = (text: string) =>
  JSON.stringify(tokensOf(text).map(({ start, end, type }) => [type, text.slice(start, end)]));
const row = (field: string, op = '==', right: Row['right'] = []): Row => ({
  ...{ not: false, field, op, right, rightIs: 'value' },
});
const level = (...nodes: Level['nodes']): Level => ({ not: false, join: 'and', nodes });
const one = { is: 'number', text: '1' } as const;

it('the filters are of every kind', () => {
  expect(known()).toHaveLength(435);
  const shapes = random.map(({ tree }) => shapeOf(tree));
  const parts = ['not {', 'not <', 'not and[', 'not or[', '[or[', '[and[', ' in}', ' exists}', ' field '];
  for (const part of [...parts, ' matches pattern ', ' is not kind ', 'number -', '{len(', '{$', '😀']) {
    expect(shapes.filter((shape) => shape.includes(part)).length, part).toBeGreaterThan(20);
  }
});

it('the text of a tree gives the tree', { timeout: PATIENCE }, () => {
  for (const { tree } of random) expect(shapeOf(treeOf(writtenOf(levelOf(tree))))).toBe(shapeOf(tree));
  for (const { condition, tree } of cases) {
    if (tree !== null) expect(shapeOf(treeOf(written(condition)))).toBe(tree);
  }
});

it('what the tree writes is laid out', { timeout: PATIENCE }, () => {
  // A row keeps its words as they were typed, also a line break in them.
  for (const { text } of all.slice(0, 5_000)) {
    const once = written(line(text));
    expect(laid(once)).toBe(once);
  }
});

it('the layout moves white space only', { timeout: PATIENCE }, () => {
  for (const { text } of all) {
    const once = laid(text);
    expect(words(once)).toBe(words(text));
    expect(laid(once)).toBe(once);
  }
});

it('the filter of the design', () => {
  const typed =
    'level=="error" and latency_ms > timeout_ms && ( service == "api" or path startswith "/v1/orders")';
  expect(laid(typed.replace('=="', ' == "').replace('&&', 'and'))).toBe(DESIGN);
  expect(written(typed)).toBe(DESIGN);
  expect(laid(DESIGN)).toBe(DESIGN);
  // Lists and the arguments of a function stay on their line.
  expect(laid('any( items, a == 1 and b == 2 ) or c in [ 1, 2 ]')).toBe(
    'any(items, a == 1 and b == 2)\nor c in [1, 2]',
  );
  expect(laid('not (a and (b or c)) or (d)')).toBe('not (\n  a\n  and (\n    b\n    or c\n  )\n)\nor (d)');
});

it('one line for the second line', { timeout: PATIENCE }, () => {
  expect(line(DESIGN)).toBe(
    'level == "error" and latency_ms > timeout_ms and (service == "api" or path startswith "/v1/orders")',
  );
  expect(line('a  ==\n "x  y"\tor  b == \'\t\'')).toBe('a == "x  y" or b == \'\t\'');
  expect(line('a matches /x\n  y/i   and b')).toBe('a matches /x\n  y/i and b');
  for (const { text } of all) expect(words(line(text))).toBe(words(text));
});

it('the words of a text do not know its white space', () => {
  const of = (text: string) => wordsOf(text, tokensOf(text));
  expect(of(laid('a == 1 and (b or c)'))).toBe(of('a == 1 and (b or c)'));
  expect(of('(a)and(b)')).toBe(of('( a )\n and (b)'));
  expect(of('a == "x y"')).not.toBe(of('a == "x  y"'));
  expect(of('a == 1')).not.toBe(of('a == 2'));
});

it('only finished rows are written', () => {
  const code: Code = { not: false, code: ' ' };
  expect(writtenOf(level())).toBe('');
  expect(writtenOf({ ...level(row('a'), code, level(row(' ', '==', [one]))), not: true })).toBe('');
  const top = level(row('a'), row('b', '==', [one]), level(code), row('c', 'exists'), row('', 'exists'));
  expect(writtenOf(top)).toBe('b == 1\nand exists(c)');
  expect(rowsOf(top)).toEqual([top.nodes[1], top.nodes[3]]);
  expect(writtenOf({ ...top, not: true })).toBe('not (\n  b == 1\n  and exists(c)\n)');
  // `[]` that the filter says, and a box in which nothing stands yet.
  expect(writtenOf(level({ ...row('a', 'in'), isEmptyList: true }))).toBe('a in []');
  expect(writtenOf(level(row('a', 'not in')))).toBe('');
  expect(writtenOf(level({ ...row('a'), isEmptyList: true }))).toBe('');
});

it('code that was typed stands in parentheses', () => {
  const code: Code = { not: false, code: ' a or b ', isTyped: true };
  expect(writtenOf(level(code, { ...code, not: true }, row('c', 'exists')))).toBe(
    '(a or b)\nand not (a or b)\nand exists(c)',
  );
});

it('each box knows its place in the text', () => {
  const text = 'a.b == 1 and not (c in ["x", 2] or not (missing(d) and any(e, f)))';
  const top = levelOf(treeOf(text));
  const whole = writtenOf(top);
  expect(boxesOf(top).map(({ part, start, end }) => [part, whole.slice(start, end)])).toEqual([
    ...[
      ['field', 'a.b'],
      ['right', '1'],
      ['field', 'c'],
      ['right', '["x", 2]'],
      ['field', 'd'],
    ],
    ['code', 'any(e, f)'],
  ]);
  expect(new Set(boxesOf(top).map(({ node }) => node))).toEqual(new Set(rowsOf(top)));
});
