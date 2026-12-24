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
