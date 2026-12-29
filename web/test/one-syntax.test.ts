// What a filter says in the filter bar, it says in a query (Conditions reference, 17.1): the
// cases of the reference and random conditions, in both places of the demo server. The program
// has the same tests in `crates/bigjson-core/tests/one_syntax.rs`.
//
// The rules of 17.1 are written here from the reference, and not taken from the code.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { compile } from '../src/demo/evaluate.ts';
import { analyzeQuery } from '../src/demo/queries/analysis.ts';
import { tokensOf, QueryError as WrongQuery } from '../src/demo/queries/lexer.ts';
import { parse } from '../src/demo/queries/parser.ts';
import { write } from '../src/demo/queries/run.ts';
import { complete, tokenize, QueryError as WrongCondition } from '../src/demo/query.ts';
import { utf8Length } from '../src/demo/text.ts';
import type { Field, ValueType } from '../src/protocol/index.ts';
import { Asker, CONDITION_PARTS, conditionOf } from './queries/conditions.ts';
import { Chance, generateRecords, RECORD } from './queries/generate.ts';

interface Case {
  condition: string;
  record: string;
  expect: boolean | 'error';
}
const FILE = '../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json';
const cases = JSON.parse(readFileSync(new URL(FILE, import.meta.url), 'utf8')) as Case[];

/** The time of vitest for tests that calculate: long, because other jobs can run beside them. */
const PATIENCE = 60_000;

type Wrong = { message: string; start: number | undefined; end: number | undefined };
type Said = boolean | Wrong;

const isValid = (record: string): boolean => {
  try {
    JSON.parse(record);
    return true;
  } catch {
    return false;
  }
};

/** What the filter bar says of record 1 of a list. */
function inBar(condition: string, raw: string): Said {
  const facts = { line: 1, bytes: utf8Length(raw), raw };
  try {
    const { test } = compile(condition);
    if (!isValid(raw)) return test({ ...facts, state: 'broken' }) === true;
    return test({ ...facts, state: 'valid', value: JSON.parse(raw) as unknown }) === true;
  } catch (error) {
    if (!(error instanceof WrongCondition)) throw error;
    return { message: error.message, start: error.start, end: error.end };
  }
}

/** The JSON without the white space outside of its texts. */
const compact = (json: string): string => json.replace(/("(?:[^"\\]|\\.)*")|\s+/g, '$1');

type Place = readonly [before: string, behind: string];
const FILTER: Place = ['$.filter(', ')'];
/** The places in which a condition can stand. */
const PLACES: Place[] = [
  FILTER,
  ['$.map(zz => zz).filter(', ')'],
  ['$.map(zz => [zz].filter(', '))'],
  ['$.map(zz => ({"é😀": [zz]?.some(', ')}))'],
  ['$.filter(true).flatMap(zz => [zz].every(', ').a)'],
  ['$.map(zz => [zz].find(', '))'],
];

/** The error of a query, or `null`. */
function errorOf(query: string): Wrong | null {
  try {
    parse(query);
    return null;
  } catch (error) {
    if (!(error instanceof WrongQuery)) throw error;
    return { message: error.message, start: error.span?.start, end: error.span?.end };
  }
}

/** What `$.filter(…)` says, or `null` for a record that no query can read. */
function inQuery(condition: string, raw: string): Said | null {
  const query = FILTER.join(condition);
  const error = errorOf(query);
  if (error) return error;
  const { text, records, skipped, failed } = write([{ text: raw, number: 1 }], { format: 'jsonl', query });
  if (skipped === 1 && records === 0) return null;
  expect({ query, text, failed }).toEqual({ query, text: records ? `${compact(raw)}\n` : '', failed: 0 });
  return records === 1;
}

/** The same place in a query. */
function moved(said: Said, { length }: string, [before, behind]: Place = FILTER): Said {
  if (typeof said === 'boolean') return said;
  const { message, start = 0, end = 0 } = said;
  const by = before.length;
  if (start === end) return { message, start: length + by, end: length + by + 1 };
  const isOpen = message.startsWith('Missing closing');
  return { message, start: start + by, end: isOpen ? length + by + behind.length : end + by };
}

/** Whether each `)` has its `(`, and whether each `(` has its `)`. */
function closes(condition: string): { isEach: boolean; isAll: boolean } {
  let open = 0;
  for (const { type, start, end } of tokenize(condition)) {
    const text = condition.slice(start, end);
    if (type !== 'punct') continue;
    if (text === '(') open += 1;
    if (text === ')') open -= 1;
    if (open < 0) return { isEach: false, isAll: false };
  }
  return { isEach: true, isAll: open === 0 };
}

const NAME = String.raw`[\p{L}_][\p{L}\p{N}_]*`;
const OLD_FORM = new RegExp(String.raw`^\s*(?:${NAME}|\(\s*${NAME}\s*(?:,\s*${NAME}\s*)*\))\s*=>`, 'u');

/** Why a case cannot stand in a query. A record that is broken is skipped there. */
function reasonOf({ condition, record, expect: wanted }: Case): string | null {
  if (OLD_FORM.test(condition)) return 'the old form';
  if (!closes(condition).isAll) return 'its ( ) do not close one another';
  // What cannot be read is refused in the same way on every record.
  return wanted === 'error' || isValid(record) ? null : 'a broken record';
}

/** The cases that no query can hold: one too many fails the test, as one too few does. */
const LEFT_OUT = {
  'the old form': ['r => r.a == 1'],
  'its ( ) do not close one another': ['(a == 1', 'a == 1)'],
  'a broken record': [
    ...['$valid == false', '"err"', '$raw matches /lev/ and $bytes == 13 and $line == 1'],
    ...['level == "error"', 'level != "error"', 'not (level == "error")', 'missing(level)'],
    ...['level or $valid == false', 'level or $valid', 'level and $valid == false', 'not (level and $valid)'],
    ...['not (level and $valid == false)', 'level or not level', '$line == level', 'not any(tags, "x")'],
    ...['not "timeout"', '$line % 2 == 1', 'not (a + 1 == 2)', 'not ($record.level == "error")'],
    ...['$record is object or $valid == false', 'not (sum(items, qty) == 1)'],
    ...['missing(json($raw).level)', 'missing(json(level).a)'],
  ],
};

/**
 * Patterns: the filter bar of the demo leaves them to the browser, and a query reads them as the
 * program does (differences 11 to 14 of `src/demo/query.ts`). So the query gives what the case
 * expects, and the bar does not.
 */
const PATTERNS = [
  ...['s matches /^.$/', 's matches /^\\d$/', 's matches /t i m e/x', 's matches /a/g', 's matches /a/u'],
  ...['s matches /a(?=b)/', 's matches /(?<!a)b/', 's matches /(a)\\1/'],
];

/** Both places of the demo give something else than the case, by these differences of that list. */
const DIFFERENCES: Record<number, string[]> = {
  6: [
    'id == 9007199254740992',
    'id > 9007199254740992',
    'id == 18446744073709551614',
    'sum(n, .) == 9007199254740992',
  ],
  7: ['v is integer'],
  15: ['a == /x/', '2026-12-15 is object'],
  17: ['text(n) == "1.0"', 'text(l) == "[1.0,{\\"a\\":2}]"'],
  22: ['ts < 2026-12-15', 'ts != 2026-03-02'],
  23: ['v is date', 'v is date-time', 'v is date-time'],
  24: ['v is ipv4'],
};

/** The case, or `error` for one: its message is that of the bar. */
const gives = (said: Said | null) => (typeof said === 'object' && said !== null ? 'error' : said);

describe('every case of the conditions', () => {
  const inside = cases.filter((one) => reasonOf(one) === null);

  it('stands in a query, but for a list with reasons', () => {
    const left = Object.keys(LEFT_OUT).map((reason) => [
      reason,
      cases.filter((one) => reasonOf(one) === reason).map(({ condition }) => condition),
    ]);
    expect(Object.fromEntries(left)).toEqual(LEFT_OUT);
    for (const { condition, record } of cases.filter((one) => reasonOf(one) === 'a broken record')) {
      expect([condition, inQuery(condition, record)]).toEqual([condition, null]);
    }
  });

  it('says the same there, with its error at the same place', () => {
    const wrong = inside
      .filter(({ condition }) => !PATTERNS.includes(condition))
      .map(({ condition, record }) => ({
        condition,
        bar: moved(inBar(condition, record), condition),
        query: inQuery(condition, record),
      }))
      .filter(({ bar, query }) => JSON.stringify(bar) !== JSON.stringify(query));
    expect(wrong).toEqual([]);
  });

  it('gives its result there, but for the differences of the demo', () => {
    const other = inside.filter(({ condition, record, expect: wanted }) => {
      return gives(inQuery(condition, record)) !== wanted;
    });
    const known = Object.values(DIFFERENCES).flat();
    expect(other.map(({ condition }) => condition).toSorted()).toEqual(known.toSorted());
    for (const pattern of PATTERNS) {
      const { record, expect: wanted } = cases.find(({ condition }) => condition === pattern) as Case;
      expect([pattern, gives(inBar(pattern, record))]).not.toEqual([pattern, wanted]);
    }
  });

  it('has its error at the same place everywhere, also with white space at its end', () => {
    let atEnd = 0;
    for (const { condition } of inside.filter(({ expect: wanted }) => wanted === 'error')) {
      for (const text of [condition, `${condition}  `]) {
        const bar = inBar(text, '1');
        if (typeof bar === 'boolean') continue;
        atEnd += bar.start === bar.end ? 1 : 0;
        for (const place of PLACES) {
          const query = place.join(text);
          // A method has both names: they are those of its item.
          if (query.includes('[zz]') && /\$(?:index|name)/.test(text)) continue;
          expect([query, errorOf(query)]).toEqual([query, moved(bar, text, place)]);
        }
      }
    }
    expect(atEnd).toBeGreaterThan(5);
  });

  it('has the same colours', () => {
    let count = 0;
    for (const { condition } of cases) {
      if (OLD_FORM.test(condition) || !closes(condition).isEach || PATTERNS.includes(condition)) continue;
      const end = condition.length + 9;
      const bar = tokenize(condition).map(({ start, end: last, type, problem }) => {
        // What is not closed takes the `)` of the query with it.
        const isOpen = problem?.startsWith('Missing closing');
        return { start: start + 9, end: isOpen ? end + 1 : last + 9, type };
      });
      const query = tokensOf(FILTER.join(condition)).filter(({ start }) => start >= 9 && start < end);
      expect([condition, query.map(({ start, end, type }) => ({ start, end, type }))]).toEqual([
        condition,
        bar,
      ]);
      count += 1;
    }
    expect(count).toBeGreaterThan(480);
  });

  it(
    'has the same offers at each place',
    () => {
      const field = (path: string, ...types: ValueType[]): Field => ({
        path,
        types: types.map((type) => ({ type, share: 1 / types.length })),
        presence: 0.5,
        inArray: path.includes('[]'),
        top: types[0] === 'string' ? [{ value: '"error"', share: 0.4 }] : [],
      });
      const fields = [
        ...[field('level', 'string'), field('latency_ms', 'number'), field('a', 'number', 'string')],
        ...[field('user', 'object'), field('user.email', 'string'), field('user."user-agent"', 'string')],
        ...[field('items', 'array'), field('items[].price', 'number'), field('items[].sku', 'string')],
        ...[field('prices', 'object'), field('prices.a.net', 'number'), field('prices.b.net', 'number')],
        ...[field('tags', 'array'), field('tags[]', 'string'), field('payload', 'string')],
      ];
      let count = 0;
      for (const { condition } of cases) {
        for (let cursor = 0; cursor <= condition.length; cursor++) {
          if (!closes(condition.slice(0, cursor)).isEach) break;
          for (const kind of ['list', 'object'] as const) {
            const bar = complete(condition, cursor, { fields, kind, whole: false });
            const all = analyzeQuery(FILTER.join(condition), cursor + 9, kind, false, {
              fields,
              whole: false,
            });
            const wanted = bar.map((offer) => ({ ...offer, from: offer.from + 9, to: offer.to + 9 }));
            expect([condition, cursor, all.completions]).toEqual([condition, cursor, wanted]);
            count += bar.length > 0 ? 1 : 0;
          }
        }
      }
      expect(count).toBeGreaterThan(5_000);
    },
    PATIENCE,
  );
});

/** `BIGJSON_RANDOM=20` makes twenty times as many. */
const ROUNDS = 1_000 * Number(process.env.BIGJSON_RANDOM ?? 1);

it(
  'some, every, find and filter say what any, all and count say',
  () => {
    const chance = new Chance(97);
    const texts = [
      ...generateRecords(5).slice(0, 14),
      'null',
      '5',
      '"otter"',
      '[]',
      '{"id":"7","tags":{"a":1}}',
    ];
    const line = JSON.stringify;
    const seen = new Set<string>();
    for (let round = 0; round < ROUNDS; round++) {
      const items = Array.from({ length: chance.whole(0, 4) }, () => chance.of(texts));
      const record = `{"l":[${items.join()}],"id":3,"name":"otter"}`;
      const wanted = CONDITION_PARTS[round % CONDITION_PARTS.length] as string;
      const asker = new Asker(chance, wanted, { place: 'method', names: [], record: RECORD });
      const text = conditionOf(asker.condition(RECORD, chance.whole(0, 3)));
      const says = (condition: string): boolean => {
        const said = inBar(condition, record);
        if (typeof said !== 'boolean') throw new Error(`${condition}: ${said.message}`);
        return said;
      };
      const first = items.findIndex((_, at) => says(`any(l, $index == ${at} and (${text}))`));
      const expected = [
        says(`any(l, ${text})`),
        says(`all(l, ${text})`),
        items.findIndex((_, at) => says(`count(l, ${text}) == ${at}`)),
        first,
      ];
      if (expected[2] === -1) expected[2] = items.length;
      // No path of a condition begins with the name `zz`.
      const query = `$.map(zz => zz.l).map(zz => [zz.some(${text}), zz.every(${text}), zz.filter(${text}).length, zz.find(${text})])`;
      const { text: output } = write([{ text: record, number: 1 }], { format: 'jsonl', query });
      const found = JSON.parse(output) as unknown[];
      const item = first < 0 ? null : (JSON.parse(items[first] as string) as unknown);
      expect([text, record, line(found)]).toEqual([text, record, line([...expected.slice(0, 3), item])]);
      seen.add(line(expected));
    }
    expect(seen.size).toBeGreaterThan(12);
  },
  PATIENCE * Number(process.env.BIGJSON_RANDOM ?? 1),
);
