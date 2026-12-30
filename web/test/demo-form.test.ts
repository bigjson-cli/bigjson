// The tree of a filter in the demo server: the cases of the Conditions reference, and the single
// points of `tests/form.rs` in the core. `contract/filters.test.ts` asks the program itself.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { formOf } from '../src/demo/form.ts';
import { FORM_NODES } from '../src/demo/limits.ts';
import { parse, tokenize } from '../src/demo/query.ts';
import type { FilterNode } from '../src/protocol/index.ts';
import { randomFilter, randomFrom, shapeOf } from './queries/filters.ts';

const FILE = '../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json';
const cases = JSON.parse(readFileSync(new URL(FILE, import.meta.url), 'utf8')) as {
  condition: string;
  expect: boolean | 'error';
  tree: string | null;
}[];

const shape = (text: string): string | null => {
  const form = formOf(text);
  return form && shapeOf(form);
};
const nodesOf = (text: string): FilterNode[] => {
  const form = formOf(text);
  if (form?.kind !== 'level') throw new Error(`${text}: the top is a level`);
  return form.nodes;
};
const plainOf = (node: FilterNode): string[] => {
  if (node.kind === 'level') return node.nodes.flatMap(plainOf);
  return node.kind === 'row' ? node.right.flatMap(({ plain }) => plain ?? []) : [];
};
const isFilter = (text: string): boolean => {
  try {
    parse(text);
    return true;
  } catch {
    return false;
  }
};

describe('the demo gives the trees of the program', () => {
  it('for each case of the reference', () => {
    const found = cases.map(({ condition }) => [condition, shape(condition)]);
    expect(found).toEqual(cases.map(({ condition, tree }) => [condition, tree]));
    expect(found.filter(([, tree]) => tree !== null)).toHaveLength(435);
    expect(cases.filter((one) => one.tree === null).every((one) => one.expect === 'error')).toBe(true);
  });

  it.each([
    ['(a + 1) * 2 > 3', 'and[<(a + 1) * 2 > 3>]'],
    ['1 == a', 'and[<1 == a>]'],
    ['a[-1] == -2', 'and[{a[-1] == number -2}]'],
    ['a[*] == 1', 'and[{a[*] == number 1}]'],
    ['count(tags, . == "a") >= 2', 'and[<count(tags, . == "a") >= 2>]'],
    ['len(tags) == 0', 'and[{len(tags) == number 0}]'],
    ['json(b).c == 1', 'and[<json(b).c == 1>]'],
    ['$line > 2', 'and[{$line > number 2}]'],
    ['b not in [null]', 'and[{b not in null null}]'],
    ['a in []', 'and[{a in}]'],
    ['a in [1, -2, "x, y"]', 'and[{a in number 1, number -2, text "x, y"}]'],
    ['exists(a.b)', 'and[{a.b exists}]'],
    ['missing ( $record.a )', 'and[{$record.a missing}]'],
    ['exists(json(a).b)', 'and[<exists(json(a).b)>]'],
    ['exists(a) == true', 'and[<exists(a) == true>]'],
    ['a == exists(b)', 'and[<a == exists(b)>]'],
    ['a IS NOT String', 'and[{a is not kind String}]'],
    ['a matches /x and y/i', 'and[{a matches pattern /x and y/i}]'],
    ['a = b.c', 'and[{a == field b.c}]'],
    ['a > lower(b)', 'and[{a > field lower(b)}]'],
    ['a > len(lower(b))', 'and[<a > len(lower(b))>]'],
    ['a - 1 > 2', 'and[<a - 1 > 2>]'],
    ['a[0] * 2 > 2', 'and[<a[0] * 2 > 2>]'],
    ['a[0] - 2 > 2', 'and[<a[0] - 2 > 2>]'],
    ['$line - 1 > 2', 'and[<$line - 1 > 2>]'],
    ['a == 1 + 2', 'and[<a == 1 + 2>]'],
    ['a == -b', 'and[<a == -b>]'],
    ['a == -1 + 2', 'and[<a == -1 + 2>]'],
    ['a == 1 + "x"', 'and[<a == 1 + "x">]'],
    ['a == 1 + /x/', 'and[<a == 1 + /x/>]'],
    ['a == - "x"', 'and[<a == - "x">]'],
    ['len(a) + 1 == len(b) - 1', 'and[<len(a) + 1 == len(b) - 1>]'],
    ['a == count(b, c)', 'and[<a == count(b, c)>]'],
    ['a == - 1', 'and[{a == number - 1}]'],
    ['a == (1)', 'and[<a == (1)>]'],
    ['(a) == 1', 'and[<(a) == 1>]'],
    ['(a) == (b)', 'and[<(a) == (b)>]'],
    ['"a and b"', 'and[<"a and b">]'],
    ['any(a, b or c)', 'and[<any(a, b or c)>]'],
    ['. == .and', 'and[{. == field .and}]'],
    ['."a == b" != \'c\'', 'and[{."a == b" != text \'c\'}]'],
    // Levels are joined when their parentheses change nothing.
    ['a or b and c', 'or[<a>, and[<b>, <c>]]'],
    ['(a or b) and c', 'and[or[<a>, <b>], <c>]'],
    ['a and (b and (c and d))', 'and[<a>, <b>, <c>, <d>]'],
    ['a or not (b or c)', 'or[<a>, not or[<b>, <c>]]'],
    ['a or not not (b or c)', 'or[<a>, <b>, <c>]'],
    ['not (a and b)', 'not and[<a>, <b>]'],
    ['not (not (a || b))', 'or[<a>, <b>]'],
    ['((a))&&!((b))', 'and[<a>, not <b>]'],
  ])('%s', (text, expected) => {
    expect(shape(text)).toBe(expected);
  });

  it.each([
    [' not (tags[*] == "a") ', 'not {tags[*] == text "a"}', 'not (tags[*] == "a")'],
    ['not not a', '<a>', 'a'],
    ['!(a)', 'not <a>', 'a'],
    ['(not ((a)))', 'not <a>', 'a'],
    ['not (not a > 1)', '{a > number 1}', 'not (not a > 1)'],
  ])('the `not` of %s, and its place', (text, expected, place) => {
    const [node, ...others] = nodesOf(text);
    if (!node) throw new Error('no node');
    expect(others).toEqual([]);
    expect(shapeOf(node)).toBe(expected);
    expect(text.slice(node.start, node.end)).toBe(place);
    // Absent means no.
    expect('not' in node).toBe(expected.startsWith('not '));
  });

  it('places count in UTF-16', () => {
    const text = '𝒳 == "😀😀" and é."😀"[0] in ["𝒳", 7]';
    const tokens = tokenize(text);
    const nodes = nodesOf(text);
    expect(nodes.map(({ start, end }) => [start, end])).toEqual([
      [tokens[0]?.start, tokens[2]?.end],
      [tokens[4]?.start, tokens[15]?.end],
    ]);
    expect(nodes[0]).toMatchObject({ field: '𝒳', right: [{ is: 'text', text: '"😀😀"', plain: '😀😀' }] });
    expect(nodes[1]).toMatchObject({ field: 'é."😀"[0]', start: 17, end: text.length });
  });

  it('a text comes without its quotes', () => {
    const text = String.raw`a in ["x\"y", 'it\'s', "\u00e9\ud83d\ude00", 1, null] or b == "" or c == d`;
    expect(nodesOf(text).flatMap(plainOf)).toEqual(['x"y', "it's", 'é😀', '']);
    // Half of a pair, before a whole one and alone.
    const halves = String.raw`a in ["\ud83d\ud83d\ude00", "x\ude00"]`;
    expect(nodesOf(halves).flatMap(plainOf)).toEqual(['\ufffd😀', 'x\ufffd']);
  });

  it('five hundred nodes at most, levels among them', () => {
    const joined = (part: string, count: number) => Array(count).fill(part).join(' or ');
    expect(FORM_NODES).toBe(500);
    expect(nodesOf(joined('a == 1', 499))).toHaveLength(499);
    expect(shape(joined('a == 1', 500))).toBeNull();
    expect(shape(joined('(a and b)', 166))).not.toBeNull();
    expect(shape(joined('(a and b)', 167))).toBeNull();
    expect(shape(joined('a', 10_000))).toBeNull();
  });

  it('no tree of a text with an error, and one of deep parentheses', () => {
    for (const text of ['', '  \n', 'a ==', '(a', 'a) or (b', 'a == "', 'a or', 'a . b']) {
      expect([text, shape(text)]).toEqual([text, null]);
    }
    const pairs = (count: number) => `${'('.repeat(count)}a == 1${')'.repeat(count)}`;
    expect(shape(pairs(200))).toBe('and[{a == number 1}]');
    expect(shape(pairs(201))).toBeNull();
    const turned = `${'not (b or '.repeat(100)}a${')'.repeat(100)}`;
    expect(shape(turned)).not.toBeNull();
  });
});

/** Random filters are worth nothing when they are all alike: as in `tests/form.rs`. */
it('the random filters have everything', () => {
  const random = randomFrom(1);
  const texts = Array.from({ length: 4_000 }, () => randomFilter(random)).filter(isFilter);
  expect(texts.length).toBeGreaterThan(2_000);
  const shapes = texts.map((text) => shape(text) ?? '');
  const having = (all: readonly string[], part: string) => all.filter((one) => one.includes(part)).length;
  for (const part of [
    ...['not {', 'not <', 'not and[', 'not or[', '[or[', '[and[', '<', ' exists}', ' missing}', ' in}'],
    ...[' not in ', ' is not kind ', ' matches pattern ', 'text ', 'number -', 'bool ', 'null ', 'date '],
    ...[' field ', '{len(', '{.and', '😀', '𝒳', '{$', '{a[', ' icontains '],
  ]) {
    expect([part, having(shapes, part) >= 5]).toEqual([part, true]);
  }
  for (const part of ['&&', '||', '!', '((', '\u{3000}', '- ', 'not not', '= ']) {
    expect([part, having(texts, part) >= 5]).toEqual([part, true]);
  }
});
