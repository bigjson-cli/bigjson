// The conditions of the demo server, on the cases of the Conditions reference that
// the approved preview passes too. The program runs all cases in Rust.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { compile, isUrl, type Tested } from '../src/demo/evaluate.ts';
import { QueryError } from '../src/demo/query.ts';
import { utf8Length } from '../src/demo/text.ts';
import * as filters from '../src/texts/filters.ts';

interface Case {
  condition: string;
  record: string;
  expect: boolean | 'error';
  note: string;
  preview: boolean;
}

const FILE = '../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json';
const all = JSON.parse(readFileSync(new URL(FILE, import.meta.url), 'utf8')) as Case[];
const cases = all.filter(({ preview }) => preview);
/** The first case that came with one filter syntax: all behind it are of it. */
const NEWEST_BEGIN = 'any(items, owner == $record.user)';

/** The text as record 1 of a list. */
function recordOf(raw: string): Tested {
  const facts = { line: 1, bytes: utf8Length(raw), raw };
  try {
    return { ...facts, state: 'valid', value: JSON.parse(raw) as unknown };
  } catch {
    return { ...facts, state: 'broken' };
  }
}

function resultOf({ condition, record }: Case): boolean | 'error' {
  try {
    return compile(condition).test(recordOf(record)) === true;
  } catch (error) {
    if (error instanceof QueryError) return 'error';
    throw error;
  }
}

it('there are 294 of them', () => {
  expect(cases).toHaveLength(294);
});

describe('the cases that the preview passes', () => {
  it.each(cases.map((one) => [`${one.condition} — ${one.note}`, one] as const))('%s', (_, one) => {
    expect(resultOf(one)).toBe(one.expect);
  });
});

/** The cases of one filter syntax, which the preview cannot run. */
const newer = all.slice(all.findIndex(({ condition }) => condition === NEWEST_BEGIN));
/** The demo keeps the parsed values, so it writes `1.0` as `1` (difference 17 in `query.ts`). */
const WRITTEN_ANEW = ['text(n) == "1.0"', 'text(l) == "[1.0,{\\"a\\":2}]"'];
/** As the other cases that rest on a product rule, with the differences 6 and on of `query.ts`. */
const OF_THE_PROGRAM = ['sum(n, .) == 9007199254740992'];

describe('the cases of one filter syntax', () => {
  const run = newer.filter(({ condition }) => ![...WRITTEN_ANEW, ...OF_THE_PROGRAM].includes(condition));

  it('are most of those behind the first of them', () => {
    expect(newer.length - run.length).toBe(WRITTEN_ANEW.length + OF_THE_PROGRAM.length);
    expect(run.length).toBeGreaterThan(150);
  });

  it.each(run.map((one) => [`${one.condition} — ${one.note}`, one] as const))('%s', (_, one) => {
    expect(resultOf(one)).toBe(one.expect);
  });
});

describe('two hundred levels', () => {
  it.each([
    ['(', 'a', ')', 1],
    ['len(', 'a', ')', 3],
    ['not ', 'a', '', 3],
    ['!', 'a', '', 1],
    ['any(a, ', 'b', ')', 3],
  ])('of %s', (open, inner, close, length) => {
    const nested = (levels: number) => open.repeat(levels) + inner + close.repeat(levels);
    const record: Tested = { state: 'valid', value: {}, line: 1, bytes: 2, raw: '{}' };
    for (const state of ['valid', 'broken', 'large'] as const) {
      expect(() => compile(nested(200)).test({ ...record, state })).not.toThrow();
    }
    const start = 200 * open.length;
    const refusal = {
      code: 'filter',
      message: filters.nestedTooDeeply,
      start,
      end: start + length,
    };
    for (const levels of [201, 3_000, 100_000]) {
      let error: unknown;
      try {
        compile(nested(levels));
      } catch (thrown) {
        error = thrown;
      }
      expect(error).toBeInstanceOf(QueryError);
      expect(error).toMatchObject(refusal);
    }
  });

  it('what stands side by side is not nested', () => {
    const many = (text: string, between: string) => Array(5_000).fill(text).join(between);
    for (const text of [many('not (a)', ' and '), many('len(a) == 1', ' or ')]) {
      expect(() => compile(text)).not.toThrow();
    }
  });
});

it('a record that is too large to test', () => {
  const large: Tested = { state: 'large', line: 3, bytes: 70_000_000, raw: '[1,' };
  const test = (text: string) => compile(text).test(large);
  expect(['$bytes > 5', '$line == 4', 'not ($line == 4)'].map(test)).toEqual([true, false, true]);
  const unknown = [
    'level == "a"',
    '$valid == false',
    '"x"',
    'not "x"',
    '$raw contains "1"',
    'len($raw) > $line',
  ];
  expect(unknown.map(test)).toEqual(unknown.map(() => null));
  expect(['"x" or $line == 3', '"x" and $line == 4'].map(test)).toEqual([true, false]);
});

it('the texts to mark', () => {
  const { highlights } = compile(
    'not "a" or m matches /b+/i or m contains "c" or m icontains "D" or /e/ or m startswith "f" or l == "g"',
  );
  expect(highlights).toEqual([
    { kind: 'text', text: 'a', ignoreCase: false },
    { kind: 'pattern', pattern: 'b+', flags: 'i' },
    { kind: 'text', text: 'c', ignoreCase: false },
    { kind: 'text', text: 'D', ignoreCase: true },
    { kind: 'pattern', pattern: 'e', flags: '' },
  ]);
  expect(compile('level == "a"').highlights).toEqual([]);
});

it('is "url" takes a moment on a long text', () => {
  const looksAt = (text: string) => {
    let looks = 0;
    const is = isUrl(text, () => looks++);
    return { is, looks };
  };
  const KB = 1024;
  // A text that fits, and one whose end shows that it does not: the bad one for a pattern.
  for (const [end, is] of [
    ['', true],
    [' ', false],
  ] as const) {
    const of = (length: number) => looksAt(`http://${'a'.repeat(length - 7 - end.length)}${end}`);
    const short = of(50 * KB);
    const long = of(200 * KB);
    expect([short.is, long.is]).toEqual([is, is]);
    expect(short.looks).toBeGreaterThanOrEqual(50 * KB); // each letter is counted
    expect(long.looks).toBeLessThanOrEqual(4 * short.looks);
  }
  // It is what `is` asks, and what the pattern of before said.
  expect(compile('a is url').test(recordOf('{"a":"a+b.c-1://x/y"}'))).toBe(true);
  const pattern = /^[a-z][a-z0-9+.-]*:\/\/[^\s/?#]+[^\s]*$/i;
  const letters = [
    '',
    'a',
    'Z',
    '1',
    '+',
    '.',
    '-',
    ':',
    '/',
    '?',
    '#',
    ' ',
    '\n',
    '\u00a0',
    'é',
    '\u017f',
    '://',
  ];
  let seed = 1;
  const letter = () => {
    seed = (seed * 48_271) % 2_147_483_647;
    return letters[seed % letters.length] as string;
  };
  for (let round = 0; round < 20_000; round++) {
    const start = round % 2 ? 'x://' : '';
    const text = start + Array.from({ length: round % 9 }, letter).join('');
    expect([text, isUrl(text)]).toEqual([text, pattern.test(text)]);
  }
});

it('a date and a pattern in a filter are no objects', () => {
  const answers = (condition: string) => compile(condition).test(recordOf('{"a":{}}'));
  for (const condition of [
    ...['2026-12-15 is object', '/x/ is object', '/x/ is empty', '/x/ == /y/', '/x/ == a', 'a == /x/'],
  ]) {
    expect([condition, answers(condition)]).toEqual([condition, false]);
  }
  expect(answers('type(2026-12-15) == "missing" and type(/x/) == "missing"')).toBe(true);
  expect(answers('a is object')).toBe(true);
  expect(answers('a is empty')).toBe(true);
});
