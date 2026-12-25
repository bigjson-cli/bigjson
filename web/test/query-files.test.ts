// The cases of the query language against a JavaScript engine. No implementation of the
// language runs here: this is about the file alone.
import { expect, it } from 'vitest';
import { cases, type QueryCase, readSpec } from './queries/cases.ts';
import { runInEngine } from './queries/engine.ts';

/** The numbers in the first column of the table of differences. */
function differences(): number[] {
  const reference = readSpec('2026-12-25-bigjson-queries-reference.md');
  const [, behind = ''] = reference.split('\n## 16. Where it differs from JavaScript\n');
  const [section = ''] = behind.split('\n## ');
  return [...section.matchAll(/^\| (\d+) \|/gm)].map((row) => Number(row[1]));
}

/** The rows of that table that a note names. */
function named({ note }: QueryCase): number[] {
  return [...note.matchAll(/\bdifference (\d+)\b/g)].map((match) => Number(match[1]));
}

/** What the engine gives, or `null` when it does not run there. */
function inEngine({ query, records }: QueryCase): string | null {
  try {
    return runInEngine(query, records);
  } catch {
    return null;
  }
}

const shown = ({ query, note }: QueryCase) => `${query.slice(0, 200)} — ${note}`;

it('every case for JavaScript gives its result there', () => {
  const those = cases.filter(({ js }) => js);
  expect(those.length).toBeGreaterThanOrEqual(180);
  const wrong = those
    .map((one) => ({ case: shown(one), expected: one.expect, found: inEngine(one) }))
    .filter(({ expected, found }) => found !== expected);
  expect(wrong).toEqual([]);
});

it('the other cases say why', () => {
  // A case with `failed` breaks a limit. An engine has none, and would work until the memory ends.
  const those = cases.filter(({ js, error, failed }) => !js && !error && !failed);
  const silent = those.filter((one) => inEngine(one) === one.expect && named(one).length === 0).map(shown);
  expect(silent).toEqual([]);
});

it('every difference has a case', () => {
  const rows = differences();
  expect(rows.length).toBeGreaterThan(20);
  expect(rows).toEqual(rows.map((_, at) => at + 1));
  const found = new Set(cases.filter(({ js }) => !js).flatMap(named));
  expect([...found].toSorted((a, b) => a - b)).toEqual(rows);
});

it('no case for JavaScript names a difference', () => {
  expect(cases.filter((one) => one.js && named(one).length > 0).map(shown)).toEqual([]);
});
