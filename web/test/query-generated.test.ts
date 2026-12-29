// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// The generated outputs (Queries reference, "The cases"): queries, and what a JavaScript
// engine makes of them. Both implementations of the language are compared with them.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
  type Asked,
  CONDITION_PARTS,
  conditionOf,
  functionOf,
  type Operand,
  type Test,
} from './queries/conditions.ts';
import { outputsWithConditions, runWithConditions } from './queries/engine.ts';
import {
  byHand,
  differenceOf,
  fileOf,
  GENERATED,
  type GeneratedCase,
  generateCases,
  generateRecords,
  partsOf,
  SEED,
} from './queries/generate.ts';

const records = generateRecords(SEED);
const cases = generateCases(SEED, 400, records);

/** For the tests that make queries, in milliseconds. */
const LONG = 120_000;

/** The operators, methods and functions of L5 to L8, by the names of `partsOf`. */
const PARTS = [
  ...['+', '-', '*', '/', '%', '-x', 'text +', '==', '===', '!=', '!==', '<', '<=', '>', '>='],
  ...['text <', 'text <=', 'text >', 'text >=', 'in', '!', '&&', '||', '? :', '??', '?.', '["a"]'],
  ...['list[0]', 'text[0]', 'list.length', 'text.length', 'template', '[...x]', '{...x}', '{x}'],
  ...['x.map', 'x.filter', 'x.flatMap', 'x.some', 'x.every', 'x.find', 'reduce(f)', 'reduce(f, start)'],
  ...['(x, i) =>', '(a, x, i) =>', 'list.includes', 'list.at', 'list.slice', 'list.concat', 'list.join'],
  ...['text.includes', 'text.at', 'text.slice', 'text.startsWith', 'text.endsWith', 'text.toLowerCase'],
  ...['text.toUpperCase', 'text.trim', 'text.split', 'text.replaceAll', 'text.padStart', '/re/.test'],
  ...['Object.keys', 'Object.values', 'Object.entries', 'Object.fromEntries', 'JSON.parse'],
  ...['JSON.stringify', 'Array.isArray', 'Math.floor', 'Math.ceil', 'Math.round', 'Math.trunc'],
  ...['Math.abs', 'Math.min', 'Math.max', 'Number', 'String'],
];

/** What conditions have, but for `"text"` and the like, which stand in `CONDITION_PARTS` too. */
const OF_CONDITIONS = [
  ...[
    '==',
    '!=',
    '<',
    '<=',
    '>',
    '>=',
    'in',
    'not in',
    'is',
    'is not',
    'contains',
    'icontains',
    'startswith',
  ],
  ...['endswith', 'matches', 'and', 'or', 'not', 'exists', 'missing', 'len', 'type', 'lower', 'upper', 'any'],
  ...[
    'all',
    'count',
    'sum',
    'number',
    'text',
    'json',
    'json().a',
    '+',
    '-',
    '*',
    '/',
    '%',
    '-x',
    '[*]',
    '.[0]',
  ],
  ...['r.a', '.r', '$record', '$index', '$index of a method', '$name', 'items of an object', 'no number'],
].map((part) => `c ${part}`);

/** All names and values inside a value, itself too. */
function* inside(value: unknown): Generator<unknown> {
  yield value;
  if (typeof value === 'object' && value !== null) {
    for (const [name, member] of Object.entries(value)) {
      if (!Array.isArray(value)) yield name;
      yield* inside(member);
    }
  }
}

describe('the generator', () => {
  it('the generator uses every part of the language', () => {
    // What was worked out, and not what the text looks like: `.filter(` is also a step.
    const used = cases.map(({ js }) => partsOf(js, records));
    expect(OF_CONDITIONS.filter((part) => !CONDITION_PARTS.includes(part))).toEqual([]);
    const rare = [...PARTS, ...CONDITION_PARTS].map(
      (part) => [part, used.filter((parts) => parts.has(part)).length] as const,
    );
    expect(rare.filter(([, count]) => count < 5)).toEqual([]);
    // Outside of conditions `is`, `$line`, `$key` and `$bytes` are nothing that the check knows.
    expect(cases.filter(({ query, js }) => query !== js).length).toBeGreaterThanOrEqual(200);
    expect(cases).toHaveLength(400);
    expect(new Set(cases.map(({ query }) => query)).size).toBe(400);
  });

  it(
    'a seed gives the same queries',
    () => {
      const queries = (seed: number) => generateCases(seed, 80, records).map(({ query }) => query);
      expect(queries(7)).toEqual(queries(7));
      expect(queries(7)).not.toEqual(queries(8));
    },
    LONG,
  );

  it(
    'the queries have no difference in them',
    () => {
      for (const { query, js } of cases) {
        expect(query).not.toMatch(/__proto__|constructor|toString/);
        expect(query).not.toMatch(/[\ud800-\udfff]/);
        const numbers = query.match(/(?<![\w.])\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g) ?? [];
        expect(numbers.filter((number) => Number(number) > 2 ** 53)).toEqual([]);
        expect(differenceOf(js, records), query).toBeNull();
      }
    },
    LONG,
  );

  it('the records are of known types', () => {
    for (const seed of [SEED, 1, 2, 3]) {
      const texts = generateRecords(seed);
      expect(texts).toHaveLength(40);
      const values = texts.map((text) => JSON.parse(text) as Record<string, unknown>);
      const names = [...new Set(values.flatMap((value) => Object.keys(value)))];
      const sometimes = names.filter((name) => !values.every((value) => name in value));
      expect(sometimes.sort()).toEqual(['extra', 'note', 'rank']);
      for (const name of names) {
        const kinds = new Set(
          values
            .filter((value) => name in value)
            .map(({ [name]: value }) => {
              return Array.isArray(value) ? 'list' : value === null ? 'null' : typeof value;
            }),
        );
        expect(kinds.size, name).toBe(1);
      }
    }
  });

  it(
    'the queries written by hand fit the records of every seed',
    () => {
      expect(byHand).toHaveLength(40);
      for (const seed of [SEED, 1, 2, 3, 4, 5]) {
        const made = generateCases(seed, 40, generateRecords(seed));
        expect(made.map(({ query, js }) => ({ query, js }))).toEqual(byHand);
      }
    },
    LONG,
  );
});

describe('the two writers of a condition', () => {
  const path = (...steps: (string | number)[]): Operand => ({ is: 'path', from: 'item', steps });
  const value = (one: string | number | boolean | null): Extract<Operand, { is: 'literal' }> => ({
    ...{ is: 'literal', value: one },
  });
  const compare = (left: Operand, op: string, right: Operand): Test => ({ is: 'compare', op, left, right });
  const sum = (left: Operand, sign: '+' | '*' | '/', right: Operand): Operand => ({
    ...{ is: 'sign', sign, left, right },
  });
  const none = sum(path('a'), '/', value(0));
  const RECORD =
    '{"a":2,"n":null,"f":false,"s":"Ab 1","l":[1,"x",null],"o":{"x":3,"y":4},"j":"{\\"k\\":[7]}","r":5}';

  /** Each with the condition that comes of it, and what the Conditions reference says of `RECORD`. */
  const examples: [test: Test, text: string, holds: boolean][] = [
    // 4, 5.1, 5.2: what is not there, `null`, and values of two types.
    [compare(path('no'), '==', path('no')), 'no == no', false],
    [compare(path('no'), '!=', path('no')), 'no != no', true],
    [compare(path('n'), '==', value(null)), 'n == null', true],
    [compare(path('no'), '==', value(null)), 'no == null', false],
    [compare(path('n'), '>=', value(null)), 'n >= null', false],
    [compare(path('a'), '==', value('2')), 'a == "2"', false],
    [compare(path('a'), '<', value('3')), 'a < "3"', false],
    [compare(path('f'), '!=', value(0)), 'f != 0', true],
    // 10
    [{ is: 'alone', value: path('n') }, 'n', false],
    [{ is: 'alone', value: path('f') }, 'f', false],
    [{ is: 'alone', value: value(0) }, '0', true],
    [{ is: 'alone', value: sum(path('a'), '*', value(0)) }, 'a * 0', true],
    // 14.1: a calculation without a result.
    [compare(none, '!=', value(1)), 'a / 0 != 1', false],
    [{ is: 'not', test: compare(none, '==', value(1)) }, 'not a / 0 == 1', true],
    [{ is: 'not in', left: none, list: [value(1)] }, 'a / 0 not in [1]', false],
    [{ is: 'is not', left: none, kind: 'string' }, 'a / 0 is not string', false],
    [compare(sum(path('s'), '+', value('x')), '!=', value(1)), 's + "x" != 1', false],
    [
      compare({ is: 'function', name: 'type', value: none }, '==', value('missing')),
      'type(a / 0) == "missing"',
      false,
    ],
    // 5.4, 5.8, 7.2
    [{ is: 'in', left: path('no'), list: [value(null)] }, 'no in [null]', false],
    [{ is: 'not in', left: path('no'), list: [value(-1)] }, 'no not in [-1]', true],
    [{ is: 'is not', left: path('no'), kind: 'null' }, 'no is not null', true],
    [{ is: 'missing', path: path('n') }, 'missing(n)', false],
    [{ is: 'exists', path: path('l', 9) }, 'exists(l[9])', false],
    [compare({ is: 'function', name: 'len', value: path('a') }, '!=', value(1)), 'len(a) != 1', true],
    [{ is: 'all', items: path('no'), test: { is: 'alone', value: path() } }, 'all(no, .)', false],
    [{ is: 'any', items: path('l'), test: { is: 'search', text: 'x' } }, 'any(l, "x")', true],
    [{ is: 'any', items: path('o'), test: { is: 'search', text: 'x' } }, 'any(o, "x")', false],
    // 7.3
    [compare({ is: 'path', from: 'item', steps: ['l', '[*]'] }, '!=', value(1)), 'l[*] != 1', true],
    [
      { is: 'not in', left: { is: 'path', from: 'item', steps: ['l', '[*]'] }, list: [value(1)] },
      'l[*] not in [1]',
      false,
    ],
    // 14.9 to 14.14
    [
      {
        is: 'any',
        items: path('l'),
        test: compare({ is: 'path', from: 'record', steps: ['a'] }, '==', value(2)),
      },
      'any(l, $record.a == 2)',
      true,
    ],
    [
      {
        ...{ is: 'any', items: path('o') },
        test: {
          is: 'and',
          tests: [
            compare({ is: 'meta', name: 'name' }, '==', value('y')),
            compare({ is: 'meta', name: 'index' }, '==', value(1)),
          ],
        },
      },
      'any(o, $name == "y" and $index == 1)',
      true,
    ],
    [compare({ is: 'sum', items: path('o'), value: path() }, '==', value(7)), 'sum(o, .) == 7', true],
    [compare({ is: 'sum', items: path('l'), value: path() }, '!=', value(7)), 'sum(l, .) != 7', false],
    [compare({ is: 'sum', items: path('no'), value: path() }, '!=', value(7)), 'sum(no, .) != 7', true],
    [
      compare({ is: 'path', from: { json: path('j') }, steps: ['k', 0] }, '==', value(7)),
      'json(j).k[0] == 7',
      true,
    ],
    [{ is: 'missing', path: { is: 'path', from: { json: path('s') }, steps: [] } }, 'missing(json(s))', true],
    [
      compare({ is: 'function', name: 'number', value: value(' 5 ') }, '==', value(5)),
      'number(" 5 ") == 5',
      true,
    ],
    [compare({ is: 'function', name: 'number', value: path('n') }, '==', value(0)), 'number(n) == 0', false],
    [
      compare({ is: 'function', name: 'text', value: path('l') }, '==', value('[1,"x",null]')),
      String.raw`text(l) == "[1,\"x\",null]"`,
      true,
    ],
    // How strongly the parts hold together, and names.
    [
      {
        is: 'and',
        tests: [
          {
            is: 'or',
            tests: [
              { is: 'alone', value: path('f') },
              { is: 'alone', value: path('a') },
            ],
          },
          { is: 'alone', value: path('f') },
        ],
      },
      '(f or a) and f',
      false,
    ],
    [compare(sum(sum(path('a'), '+', value(1)), '*', value(2)), '==', value(6)), '(a + 1) * 2 == 6', true],
    [compare(path('and'), '==', path('x-y')), '.and == ."x-y"', false],
    [
      compare({ is: 'literal', value: `it's "a"`, quote: "'" }, '==', path('s')),
      String.raw`'it\'s "a"' == s`,
      false,
    ],
  ];

  it.each(examples)('%j', (test, text, holds) => {
    const asked: Asked = { test, place: 'record', names: [] };
    expect(conditionOf(asked)).toBe(text);
    expect(runWithConditions(`$.filter(${functionOf(asked)}).map(r => 1)`, [RECORD])).toBe(
      holds ? '1\n' : '',
    );
  });

  it('the names around a condition', () => {
    const named: Operand = { is: 'path', from: { name: 'r' }, steps: ['r'] };
    const test = compare(path('r'), '<', named);
    const asked: Asked = { test, place: 'method', names: ['r'] };
    expect(conditionOf(asked)).toBe('.r < r.r');
    const js = `$.map(r => [{r: 4}, {r: 5}].filter(${functionOf(asked)}).length)`;
    expect(runWithConditions(js, [RECORD])).toBe('1\n');
  });

  it('what a condition makes odd is refused', () => {
    const js = (test: Test) => `$.filter(${functionOf({ test, place: 'record', names: [] })})`;
    const isOdd = (test: Test, record: string) => differenceOf(js(test), [record]) !== null;
    const big = sum(path('a'), '+', value(1));
    expect(isOdd(compare(big, '==', value(1)), '{"a":9007199254740991}')).toBe(true);
    expect(isOdd(compare(big, '==', value(1)), '{"a":1}')).toBe(false);
    const lower: Operand = { is: 'function', name: 'lower', value: path('a') };
    expect(isOdd(compare(lower, '==', value('')), '{"a":"ΟΔΟΣ"}')).toBe(true);
    expect(isOdd({ is: 'matches', left: path('a'), pattern: '/^\\w$/' }, '{"a":"é"}')).toBe(true);
    const json: Operand = { is: 'function', name: 'json', value: path('a') };
    expect(isOdd({ is: 'is', left: json, kind: 'number' }, '{"a":"1.0"}')).toBe(true);
    expect(isOdd({ is: 'exists', path: { is: 'path', from: { json: none }, steps: [] } }, '{"a":1}')).toBe(
      true,
    );
  });
});

describe('the check', () => {
  // The rows of the table "Where it differs from JavaScript", in its order.
  const differences: [row: string, query: string, record: string][] = [
    ['a condition, and no function', '$.filter(r => r.a)', '{"a":1}'],
    ['a condition, and no function', '$.map(r => r.a.filter(x => x))', '{"a":[1]}'],
    ['a condition, and no function', '$.map(r => r.a.some(x => x))', '{"a":["x"]}'],
    ['a condition, and no function', '$.map(r => r.a.every(x => x))', '{"a":[1]}'],
    ['a condition, and no function', '$.map(r => r.a.find(x => x))', '{"a":[1]}'],
    ['== converts', '$.map(r => r.a == 1)', '{"a":"1"}'],
    ['== converts', '$.map(r => r.a == undefined)', '{"a":null}'],
    ['lists by content', '$.map(r => r.a == r.a)', '{"a":[1]}'],
    ['lists by content', '$.map(r => r.a != r.a)', '{"a":{}}'],
    ['lists by content', '$.map(r => r.a.includes(r.a[0]))', '{"a":[[1]]}'],
    ['includes of another kind', '$.map(r => r.a.includes("1"))', '{"a":[1]}'],
    ['< converts', '$.map(r => r.a < 2)', '{"a":"1"}'],
    ['< converts', '$.map(r => r.a >= null)', '{"a":1}'],
    ['a calculation without a result', '$.map(r => 1 + r.a)', '{"a":"a"}'],
    ['a calculation without a result', '$.map(r => 1 / r.a)', '{"a":0}'],
    ['a calculation without a result', '$.map(r => 1 % r.a)', '{"a":0}'],
    ['a calculation without a result', '$.map(r => -r.a)', '{"a":"1"}'],
    ['a calculation without a result', '$.map(r => r.a * 1e300 * 1e300)', '{"a":1}'],
    ['above 2^53', '$.map(r => r.a + 1)', '{"a":9007199254740991}'],
    ['above 2^53', '$.map(r => 9007199254740993)', '{}'],
    ['above 2^53', '$.map(r => r.a)', '{"a":9007199254740992}'],
    ['above 2^53', '$.map(r => Number(r.a))', '{"a":"9007199254740993"}'],
    ['a character', '$.map(r => r.a.length)', '{"a":"😀"}'],
    ['a character', '$.map(r => "😀".length)', '{}'],
    ['a character', '$.map(r => "\\u{1f600}".length)', '{}'],
    ['v["0"] on a list', '$.map(r => r.a["0"])', '{"a":[1]}'],
    ['v[0] on an object', '$.map(r => r.a[0])', '{"a":{"x":1}}'],
    ['in of a list', '$.map(r => "a" in r.a)', '{"a":[1]}'],
    ['in of a list', '$.map(r => 0 in r.a)', '{"a":[1]}'],
    ['in of a text', '$.map(r => "length" in r.a)', '{"a":"ab"}'],
    ['names that look like numbers', '$.map(r => ({b: 1, "2": 1}))', '{}'],
    ['names that look like numbers', '$.map(r => r.a)', '{"a":{"b":1,"1":2}}'],
    ['names that look like numbers', '$.map(r => Object.fromEntries([[r.a, 1]]))', '{"a":"7"}'],
    ['__proto__', '$.map(r => ({__proto__: r.a}))', '{"a":1}'],
    ['__proto__', '$.map(r => r.__proto__)', '{}'],
    ['what every object has', '$.map(r => r.constructor)', '{}'],
    ['what every object has', '$.map(r => "toString" in r)', '{}'],
    ['what every object has', '$.map(r => r[r.a])', '{"a":"valueOf"}'],
    ['a method on the wrong kind', '$.map(r => r.a.trim())', '{"a":1}'],
    ['a method on the wrong kind', '$.map(r => r.a.map(x => x))', '{"a":"ab"}'],
    ['a method on the wrong kind', '$.map(r => r.a.concat("c"))', '{"a":"ab"}'],
    ['a member of null', '$.map(r => r.a.b)', '{"a":null}'],
    ['a member of nothing', '$.map(r => r.a.b)', '{}'],
    ['an argument of the wrong kind', '$.map(r => Math.floor(r.a))', '{"a":"5"}'],
    ['an argument of the wrong kind', '$.map(r => Math.max(r.a, 1))', '{"a":null}'],
    ['an argument of the wrong kind', '$.map(r => r.a.includes(1))', '{"a":"a1"}'],
    ['an argument of the wrong kind', '$.map(r => r.a.join(0))', '{"a":[1]}'],
    ['an argument of the wrong kind', '$.map(r => r.a.split(1))', '{"a":"a1"}'],
    ['an argument of the wrong kind', '$.map(r => r.a.slice(r.b))', '{"a":"a1"}'],
    ['an argument of the wrong kind', '$.map(r => /1/.test(r.a))', '{"a":1}'],
    ['a position with a fraction', '$.map(r => r.a.at(1.5))', '{"a":[1,2]}'],
    ['a position with a fraction', '$.map(r => r.a.slice(0, 1.5))', '{"a":[1,2]}'],
    ['a position with a fraction', '$.map(r => r.a.padStart(5.5))', '{"a":"x"}'],
    ['a position with a fraction', '$.map(r => r.a[0.5])', '{"a":[1,2]}'],
    ['keys of a list or a text', '$.map(r => Object.keys(r.a))', '{"a":[1]}'],
    ['keys of a list or a text', '$.map(r => Object.values(r.a))', '{"a":"ab"}'],
    ['keys of a list or a text', '$.map(r => Object.entries(r.a))', '{"a":[1]}'],
    ['... of a text', '$.map(r => [...r.a])', '{"a":"ab"}'],
    ['... of a text', '$.map(r => ({...r.a}))', '{"a":"ab"}'],
    ['... of a list in an object', '$.map(r => ({...r.a}))', '{"a":[1]}'],
    ['... of no list', '$.map(r => [...r.a])', '{}'],
    ['Number', '$.map(r => Number(r.a))', '{"a":""}'],
    ['Number', '$.map(r => Number(r.a))', '{"a":null}'],
    ['Number', '$.map(r => Number(r.a))', '{"a":"0x10"}'],
    ['Number', '$.map(r => Number(r.a))', '{"a":"Infinity"}'],
    ['String of a list', '$.map(r => String(r.a))', '{"a":[1]}'],
    ['String of an object', '$.map(r => String(r.a))', '{"a":{}}'],
    ['join of lists', '$.map(r => r.a.join())', '{"a":[[1]]}'],
    ['a template of a list', '$.map(r => `${r.a}`)', '{"a":[1]}'],
    ['String(undefined)', '$.map(r => String(r.a))', '{}'],
    ['a template with a missing value', '$.map(r => `${r.a}`)', '{}'],
    ['JSON.parse of no JSON', '$.map(r => JSON.parse(r.a))', '{"a":"x"}'],
    ['digits stay', '$.map(r => JSON.parse(r.a))', '{"a":"1.0"}'],
    ['digits stay', '$.map(r => r)', '{"a":1.0}'],
    ['digits stay', '$.map(r => r)', '{"a":1E5}'],
    ['escapes stay', '$.map(r => r)', '{"a":"\\u0041"}'],
    ['escapes stay', '$.map(r => r)', '{"a":"\\/"}'],
    ['doubled names stay', '$.map(r => r)', '{"a":1,"a":2}'],
    ['half a surrogate pair', '$.map(r => r)', '{"a":"\\ud800"}'],
    ['half a surrogate pair', '$.map(r => "\\ud800")', '{}'],
    ['a character, in a template', '$.map(r => `\\u{1f600}`.length)', '{}'],
    ['half a surrogate pair, in a template', '$.map(r => `\\ud83d`)', '{}'],
    ['$ in replaceAll', '$.map(r => r.a.replaceAll("a", "$&"))', '{"a":"a"}'],
    ['reduce of an empty list', '$.map(r => r.a.reduce((a, x) => a))', '{"a":[]}'],
    ['escapes in texts', '$.map(r => "\\q")', '{}'],
    ['escapes in texts', '$.map(r => `\\q${r.a}`)', '{"a":1}'],
    ['regular expressions: \\w', '$.map(r => /^\\w$/.test(r.a))', '{"a":"é"}'],
    ['regular expressions: \\d', '$.map(r => /\\d/.test(r.a))', '{"a":"٣"}'],
    ['regular expressions: \\s', '$.map(r => /\\s/.test(r.a))', '{"a":"\ufeff"}'],
    ['regular expressions: .', '$.map(r => /^.$/.test(r.a))', '{"a":"\\r"}'],
    ['regular expressions: $ with m', '$.map(r => /a$/m.test(r.a))', '{"a":"a\\rb"}'],
    ['regular expressions: i', '$.map(r => /s/i.test(r.a))', '{"a":"ſ"}'],
    ['regular expressions: i, in the pattern', '$.map(r => /ſ/i.test(r.a))', '{"a":"s"}'],
    ['regular expressions: look-ahead', '$.map(r => /(?=a)/.test(r.a))', '{"a":"a"}'],
    ['regular expressions: \\1', '$.map(r => /(a)\\1/.test(r.a))', '{"a":"a"}'],
    ['regular expressions: a flag', '$.map(r => /a/g.test(r.a))', '{"a":"a"}'],
    ['regular expressions: [^]', '$.map(r => /[^]/.test(r.a))', '{"a":"a"}'],
    ['regular expressions: [a&&b]', '$.map(r => /[a&&b]/.test(r.a))', '{"a":"a"}'],
    // Not in the table: what depends on the version of Unicode, or is left open.
    ['a final sigma', '$.map(r => r.a.toLowerCase())', '{"a":"ΟΔΟΣ"}'],
    ['ß', '$.map(r => r.a.toUpperCase())', '{"a":"ß"}'],
    ['another script', '$.map(r => r.a.toUpperCase())', '{"a":"ა"}'],
    ['an entry of three', '$.map(r => Object.fromEntries([["a", 1, 2]]))', '{}'],
  ];

  it.each(differences)('the check finds each difference from JavaScript: %s, %s', (_, query, record) => {
    expect(differenceOf(query, [record])).toEqual(expect.any(String));
  });

  it.each([
    '$',
    '$.sort(r => r.a)',
    '$.map(r => r.a, 1)',
    '$.map((r, i) => i)',
    '$.map(Number)',
    '$.map(() => 1)',
    '$.map(({a}) => a)',
    '$.map(function (r) { return r })',
    '$.map(r => { return r })',
    '$.map(r => r.a = 1)',
    '$.map(r => (1, 2))',
    '$.map(r => ({[r.a]: 1}))',
    '$.map(r => ({a() { return 1 }}))',
    '$.map(r => ({1: 1}))',
    '$.map(r => [1, , 2])',
    '$.map(r => typeof r)',
    '$.map(r => +r.a)',
    '$.map(r => 1 ** 2)',
    '$.map(r => 1 | 2)',
    '$.map(r => 1 < 2 < 3)',
    '$.map(r => 1 == 1 == true)',
    '$.map(r => 0x10)',
    '$.map(r => .5)',
    '$.map(r => 5.)',
    '$.map(r => 1_000)',
    '$.map(r => 10n)',
    '$.map(r => /a/)',
    '$.map(r => /a/.exec("a"))',
    '$.map(r => r.a.map(Number))',
    '$.map(r => r.a.map(x => x, 1))',
    '$.map(r => r.a.map((x, i, l) => x))',
    '$.map(r => r.a.map((x, x2, x3) => x))',
    '$.map(r => r.a.reduce(x => x))',
    '$.map(r => r.a.at())',
    '$.map(r => r.a.at(0, 1))',
    '$.map(r => r.a.split())',
    '$.map(r => r.a.reverse())',
    '$.map(r => r.a.trim)',
    '$.map(r => r.a?.())',
    '$.map(r => (x => x)(1))',
    '$.map(r => Math.pow(1, 2))',
    '$.map(r => Math.max())',
    '$.map(r => Math.max(...r.a))',
    '$.map(r => Math.PI)',
    '$.map(r => JSON.stringify(r, null, 2))',
    '$.map(r => parseInt("1"))',
    '$.map(r => is(r.a, "string"))',
    '$.map(r => $line)',
    '$.map(r => $.length)',
    '$.map(r => none)',
    '$.map($r => 1)',
    '$.map(Math => 1)',
    '$.map(r => r.a.map(async => 1).map(await => 1))',
    '$.map(r => new Object())',
    '$.map(async r => 1)',
    '$.map(r => "a\\\nb")',
    '($.map(r => 1))',
    '($).map(r => 1)',
    '$.map((r => 1))',
    '$.map((r,) => 1)',
    '$.map((r /* , */, ) => 1)',
    '$.map(r => r.a.map((x, i,) => 1))',
    '$.map(r => (Math).abs(1))',
    '$.map(r => (Number)(1))',
    '$.map(r => (/a/).test("a"))',
    '$.map(r => (r.a.at)(0))',
    '$.map(r => r.\\u0061)',
    '$.map(\\u0072 => r)',
    '$.map(r => ({\\u0061: 1}))',
    '$.map(r => 1 <!-- 2\n)',
    '$.map(r => 1\n--> 2\n)',
    '$.map(r => /a{2,1}/.test("a"))',
    '$.map(r => r.a); 1',
  ])('the check refuses what the grammar does not have: %s', (query) => {
    const record = '{"a":[1,2]}';
    expect(differenceOf(query, [record])).toEqual(expect.any(String));
  });

  it('the check takes the forms that the grammar has', () => {
    for (const query of [
      '$.map((r) => (r.a))',
      '$.map(r => (1 < 2) == ((2 < 3)),)',
      '$.map((r /* , */) => r.a.map((x, i) => (x + i) * 2,))',
      '$.map(r => (r.b?.c)?.d ?? (r.a)[0])',
      '$.map(r => 1 < 2 == true)',
    ]) {
      expect(differenceOf(query, ['{"a":[1,2]}']), query).toBeNull();
    }
  });
});

describe('the file', () => {
  const file = readFileSync(GENERATED, 'utf8');

  it(
    'the generated outputs are those of the engine',
    () => {
      // Not `toBe`: the difference of two such texts takes a minute to print.
      expect(file === fileOf(records, cases), 'run `node test/queries/generate.ts` in web/').toBe(true);
      const read = JSON.parse(file) as unknown;
      expect(read).toEqual({ records, cases: cases.map(({ query, expect }) => ({ query, expect })) });
      // One record and one case on each line.
      expect(file.split('\n')).toHaveLength(40 + 400 + 5);
    },
    LONG,
  );

  it(
    'no generated output rests on a difference',
    () => {
      const read = JSON.parse(file) as { records: string[]; cases: { query: string; expect: string }[] };
      expect(file).not.toMatch(/[\ud800-\udfff]|\\ud[89a-f]/i);
      const wrong: unknown[] = [];
      const look = (text: string, query: string | null) => {
        // The same text again: so no number is written otherwise, and no name stands there twice.
        if (JSON.stringify(JSON.parse(text)) !== text) wrong.push([query, text]);
        for (const value of inside(JSON.parse(text))) {
          if (typeof value === 'number' && Math.abs(value) >= 2 ** 53) wrong.push([query, value]);
        }
      };
      for (const text of read.records) look(text, null);
      for (const [at, { query, expect: lines }] of read.cases.entries()) {
        expect(lines === '' || lines.endsWith('\n')).toBe(true);
        for (const line of lines.split('\n').slice(0, -1)) look(line, query);
        // `JSON.stringify` writes `null` for what is no number. So the values are looked at
        // before it, those that the query itself gives to it included.
        const seen: unknown[] = [];
        const stringify = (value: unknown) => {
          seen.push(value);
          return JSON.stringify(value);
        };
        const { js } = cases[at] as GeneratedCase;
        expect(cases[at]?.query).toBe(query);
        seen.push(outputsWithConditions(js, read.records, { JSON: { parse: JSON.parse, stringify } }));
        for (const value of inside(seen)) {
          if (typeof value === 'number' && !Number.isFinite(value)) wrong.push([query, value]);
        }
      }
      expect(wrong).toEqual([]);
    },
    LONG,
  );
});
