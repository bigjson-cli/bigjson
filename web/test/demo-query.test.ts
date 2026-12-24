// The conditions of the demo server, on the cases of the Conditions reference that
// the approved preview passes too. The program runs all cases in Rust.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { compile, type Tested } from '../src/demo/evaluate.ts';
import { QueryError } from '../src/demo/query.ts';
import { utf8Length } from '../src/demo/text.ts';

interface Case {
  condition: string;
  record: string;
  expect: boolean | 'error';
  note: string;
  preview: boolean;
}

const FILE = '../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json';
const cases = (JSON.parse(readFileSync(new URL(FILE, import.meta.url), 'utf8')) as Case[]).filter(
  ({ preview }) => preview,
);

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

it('there are 257 of them', () => {
  expect(cases).toHaveLength(257);
});

describe('the cases that the preview passes', () => {
  it.each(cases.map((one) => [`${one.condition} — ${one.note}`, one] as const))('%s', (_, one) => {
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
      message: 'This condition is nested too deeply',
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
    'not "a" or m matches /b+/gi or m contains "c" or m icontains "D" or /e/ or m startswith "f" or l == "g"',
  );
  expect(highlights).toEqual([
    { kind: 'text', text: 'a', ignoreCase: false },
    { kind: 'pattern', pattern: 'b+', flags: 'gi' },
    { kind: 'text', text: 'c', ignoreCase: false },
    { kind: 'text', text: 'D', ignoreCase: true },
    { kind: 'pattern', pattern: 'e', flags: '' },
  ]);
  expect(compile('level == "a"').highlights).toEqual([]);
});
