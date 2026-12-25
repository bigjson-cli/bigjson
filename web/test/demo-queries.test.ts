// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// The query language of the demo server, on the cases of the Queries reference and on the
// outputs of a JavaScript engine.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { QueryError, readPattern, tokensOf } from '../src/demo/queries/lexer.ts';
import { isAll, parse } from '../src/demo/queries/parser.ts';
import { type ExportSettings, openExport, type QueryRecord, write } from '../src/demo/queries/run.ts';
import { columnsOf } from '../src/demo/queries/table.ts';
import { cases, type QueryCase, readSpec } from './queries/cases.ts';

const isTable = ({ format }: Pick<QueryCase, 'format'>) => format === 'csv' || format === 'tsv';
const shown = (query: string) => query.slice(0, 200);

const chain = (first: string, link: string) => `$.map(r => ({v: ${first}${link.repeat(10_000)}}))`;
/** Chains of 10,000 links, and what they give for `{"n":1,"s":" x ","t":true}`. */
const LONG_CHAINS = [
  { query: chain('r.n', ' + r.n'), value: '10001' },
  { query: chain('r.t', ' && r.t'), value: 'true' },
  { query: chain('r.x', ' ?? r.x'), value: undefined },
  { query: chain('r', '.a'), value: undefined },
  { query: chain('r.s', '.trim()'), value: '"x"' },
];

/** The error of a query, in the form of the cases. `null` when it is read. */
function errorOf(query: string, format: QueryCase['format'] = 'jsonl'): QueryCase['error'] | null {
  try {
    const steps = parse(query);
    if (isTable({ format })) columnsOf(steps);
    return null;
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    return { message: error.message, ...error.span };
  }
}

describe('reading', () => {
  it('every error case has its message and its place', () => {
    const those = cases.filter(({ error }) => error);
    expect(those.length).toBeGreaterThan(150);
    const wrong = those
      .map(({ query, format, error }) => ({ query: shown(query), error, found: errorOf(query, format) }))
      .filter(({ error, found }) => JSON.stringify(found) !== JSON.stringify(error));
    expect(wrong).toEqual([]);
  });

  it('every other case is read', () => {
    const those = cases.filter(({ error }) => !error);
    expect(those.length).toBeGreaterThan(600);
    const wrong = those
      .filter(({ query }) => !isAll(query))
      .map(({ query, format }) => ({ query: shown(query), error: errorOf(query, format) }))
      .filter(({ error }) => error !== null);
    expect(wrong).toEqual([]);
    // A text without a query is none for the reader either.
    const all = those.filter(({ query }) => isAll(query)).map(({ query }) => query);
    expect(all).toContain('');
    expect(all).toContain('$');
    for (const query of all) expect(errorOf(query)).not.toBeNull();
  });

  it('the columns of the cases', () => {
    const those = cases.filter(({ columns }) => columns);
    expect(those.length).toBeGreaterThan(10);
    const found = those.map(({ query }) => columnsOf(parse(query)).map(({ name }) => name));
    expect(found).toEqual(those.map(({ columns }) => columns));
  });

  it('a long chain is flat', () => {
    for (const { query } of LONG_CHAINS) {
      const steps = parse(query);
      expect(columnsOf(steps).map(({ name }) => name)).toEqual(['v']);
    }
  });

  it('errors that the cases do not have', () => {
    const hyphen = (name: string) => ` for a name with a hyphen`.replace(/^/, ` Write ${name}`);
    const found = [
      // Two things that cannot be read: the one that starts first.
      ['$.map(r => "a\\qb', 'Missing closing quote', 11, 16],
      ['$.map(r => `a${ #', 'Missing closing "`"', 11, 17],
      ['$.map(r => "a\\q" + #)', 'This text has an escape that is not known', 13, 15],
      ['$.map(r => `a${"b\n}`)', 'A text in quotes ends with its line. Write \\n, or use backquotes', 15, 17],
      // Numbers.
      ['$.map(r => r.items.0.sku)', '"0.sku" is not a number. Write it as JSON does: 1, 0.5, 1e3', 19, 24],
      // Words of functions.
      [
        '$.map(r => Number.isInteger(r.a))',
        'Unknown function "Number.isInteger". Did you mean "Number"?',
        11,
        27,
      ],
      ['$.map(r => String)', 'Missing "("', 17, 18],
      ['$.map(r => r.l.map(Math.pow))', 'Expected a function such as r => r.id', 19, 23],
      ['$.map(r => is(r.a, ("string")))', '"is" needs a type in quotes, such as "string"', 20, 28],
      ['$.map(r => is(r.a, `string`))', '"is" needs a type in quotes, such as "string"', 19, 27],
      // Names.
      ['$.map(r => r.x-forwarded-for)', `Unknown name "forwarded".${hyphen('r["x-forwarded-for"]')}`, 15, 24],
      ['$.map(r => r.l[0].a-b)', `Unknown name "b".${hyphen('r.l[0]["a-b"]')}`, 20, 21],
      ['$.map(r => r.l.map((item, i) => itm))', 'Unknown name "itm". Did you mean "item"?', 32, 35],
      ['$.map((a, b) => a)', 'This function takes one name', 7, 11],
      // Functions elsewhere.
      [
        '$.map(r => [() => 1])',
        'A function can stand only in map, filter, flatMap, some, every, find and reduce',
        13,
        14,
      ],
      ['$.map(5 => 1)', 'Expected a function such as r => r.id', 6, 7],
      // The end of the text.
      ['$.map(', 'Expected a function such as r => r.id', 6, 6],
      ['$.map(r => [1,', 'Expected a value after ","', 14, 14],
      ['$.map(r => {', 'Put ( ) around the object: r => ({ … })', 11, 12],
      // What fits nowhere.
      ['$.map(r => ({a = 1}))', 'Nothing can be set in a query. Use == to compare', 15, 16],
      ['$.map(r => r.a typeof)', 'Use is(x, "string") in place of typeof', 15, 21],
      ['$.map(r => ({a$b}))', 'Missing ":"', 16, 17],
      [
        '$.map(r => ({$}))',
        '"$" stands only at the start. Inside a function use its name, such as r',
        13,
        14,
      ],
      ['$.map(r => ({$foo}))', 'Unknown field "$foo". Use $line, $key, $bytes', 13, 17],
      // `??` beside the others.
      ['$.map(r => r.a || r.b && r.c ?? 1)', 'Put ( ) around "??" or around "&&"', 29, 31],
      ['$.map(r => r.a ?? r.b && 1)', 'Put ( ) around "??" or around "&&"', 22, 24],
      ['$.map(r => r.a ? 1 ?? 2 : r.b || 1 ?? 3)', 'Put ( ) around "??" or around "||"', 35, 37],
      // An operator word begins no value.
      ['$.map(r => r.a + in)', 'Expected a value after "+"', 17, 19],
    ] as const;
    expect(found.map(([query]) => [query, errorOf(query)])).toEqual(
      found.map(([query, message, start, end]) => [query, { message, start, end }]),
    );
  });

  it('what looks like an error is none', () => {
    const queries = [
      '$.map(r => (r.a ?? r.b) || (r.c && r.d ?? 1 ? 1 : 2))'.replace('r.c && r.d ?? 1', '(r.c && r.d) ?? 1'),
      '$.map(r => r.in / 2 / r.typeof)',
      '$.map(r => "a" in {in: 1} ? /in/.test("in",) : 5 / 2 / 1)',
      '$.map(r => ({$line: $line, if: r.if, "a": r["b"], ...r.$c,}),)',
      '$.map(r => [...r.l, ...[1, 2,],])',
      '$.map(r => r.a - -r.b + !r.c)',
      '$ . map ( r => r . a ) // all',
      '$.map(r => `${`${r.a}`}${r.b}`)',
    ];
    expect(queries.map((query) => [query, errorOf(query)])).toEqual(queries.map((query) => [query, null]));
  });

  it('patterns are read as the program reads them', () => {
    const finds = (source: string, flags: string, text: string) => {
      const pattern = readPattern(source, flags);
      return typeof pattern === 'string' ? pattern : pattern.test(text);
    };
    expect(finds('^a\\-b\\:$', '', 'a-b:')).toBe(true);
    expect(finds('^ a b # an a and a b \n c \\  d $', 'x', 'abc d')).toBe(true);
    expect(finds('^(?P<year>\\d{4})', '', '2026-12')).toBe(true);
    expect(finds('^.$', '', '😀')).toBe(true);
    expect(finds('[(?=]', '', '=')).toBe(true);
    expect(finds('(?<!a)b', '', 'b')).toBe('Look-around such as (?=…) is not supported');
    expect(finds('a', 'ii', 'a')).toBe('This regular expression is not valid');
    expect(finds('a{', '', 'a')).toBe('This regular expression is not valid');
  });
});

describe('colours', () => {
  const coloursOf = (text: string) =>
    tokensOf(text).map(({ start, end, type }) => `${text.slice(start, end)} ${type}`);

  it('tokens have their colours', () => {
    expect(coloursOf('$.map(r => ({a: r?.b.trim(), "c": $line})) // x')).toEqual([
      '$ meta',
      '. dot',
      'map func',
      '( punct',
      'r name',
      '=> op',
      '( punct',
      '{ punct',
      'a field',
      ': punct',
      'r name',
      '?. dot',
      'b field',
      '. dot',
      'trim func',
      '( punct',
      ') punct',
      ', punct',
      '"c" string',
      ': punct',
      '$line meta',
      '} punct',
      ') punct',
      ') punct',
      '// x comment',
    ]);
    expect(coloursOf('is Math true null undefined in typeof return foo a$b 1.5 /a/i ; ?? # 01')).toEqual([
      'is func',
      'Math func',
      'true bool',
      'null null',
      'undefined null',
      'in keyword',
      'typeof keyword',
      'return keyword',
      'foo name',
      'a$b name',
      '1.5 number',
      '/ op',
      'a name',
      '/ op',
      'i name',
      '; punct',
      '?? op',
      '# error',
      '01 error',
    ]);
    expect(coloursOf('(/a/i, `a${b}c${ {d: 1} }`)')).toEqual([
      '( punct',
      '/a/i regex',
      ', punct',
      '`a string',
      '${ punct',
      'b name',
      '} punct',
      'c string',
      '${ punct',
      '{ punct',
      'd field',
      ': punct',
      '1 number',
      '} punct',
      '} punct',
      '` string',
      ') punct',
    ]);
    // Only behind the brace or a comma, and only when the brace is the innermost bracket.
    expect(coloursOf('{a: b ? c : [d, e: 1]}').filter((token) => /^[a-e] /.test(token))).toEqual([
      'a field',
      'b name',
      'c name',
      'd name',
      'e name',
    ]);
  });

  it('a text that is being typed has tokens', () => {
    const query = '$.map(r => ({a: `x${r.b + "c\\n"} y`, b: /[/]+/i.test(r.c) /* d */, "e": 1.5e3}))';
    for (let end = 0; end <= query.length; end++) {
      const tokens = tokensOf(query.slice(0, end));
      for (const [at, token] of tokens.entries()) {
        expect(token.end).toBeGreaterThan(token.start);
        expect(token.start).toBeGreaterThanOrEqual(tokens[at - 1]?.end ?? 0);
        expect(token.end).toBeLessThanOrEqual(end);
      }
    }
    expect(coloursOf('$ `a${r.b').at(-1)).toBe('`a${r.b error');
  });
});

/** The texts as records 1, 2, … of a list. */
const recordsOf = (texts: readonly string[]): QueryRecord[] =>
  texts.map((text, at) => ({ text, number: at + 1 }));

/** What a query makes of one record, as JSONL. */
const made = (query: string, record: string): string =>
  write(recordsOf([record]), { format: 'jsonl', query }).text;

function settingsOf({ query, format = 'jsonl', missing, guard, excel }: QueryCase): ExportSettings {
  return {
    format,
    query,
    ...(missing !== undefined && { missing }),
    ...(guard !== undefined && { guard }),
    ...(excel !== undefined && { excel }),
  };
}

function resultOf(one: QueryCase) {
  const { text, skipped, failed } = write(recordsOf(one.records), settingsOf(one));
  return { text, skipped, failed };
}
const expected = ({ expect: text, skipped = 0, failed = 0 }: QueryCase) => ({ text, skipped, failed });

/** The examples of a section of the reference: its record, an expression, and what it gives. */
function examplesOf(heading: string): { record: string; expression: string; gives: string }[] {
  const [, behind = ''] = readSpec('2026-12-25-bigjson-queries-reference.md').split(`\n${heading} `);
  const [text = ''] = behind.split(/\n##+ /);
  const record = /The record is `(.+)`[.,]/.exec(text)?.[1] ?? '';
  const code = (cell = '') => /^(`+) ?(.*?) ?\1$/.exec(cell)?.[2]?.replaceAll('\\|', '|') ?? '';
  const rows = text.split('\n').filter((line) => line.startsWith('| '));
  // A result stands behind its expression, in a column "Gives".
  let columns: number[] = [];
  return rows.flatMap((line) => {
    const cells = line.split(/(?<!\\)\|/).map((cell) => cell.trim());
    if (cells.includes('Gives')) {
      columns = cells.flatMap((cell, at) => (cell === 'Gives' ? [at] : []));
      return [];
    }
    return columns.map((at) => ({ record, expression: code(cells[at - 1]), gives: code(cells[at]) }));
  });
}

describe('running', () => {
  it('every case gives its result', () => {
    const those = cases.filter(({ error }) => !error);
    const wrong = those
      .map((one) => ({
        query: shown(one.query),
        note: one.note,
        found: resultOf(one),
        wanted: expected(one),
      }))
      .filter(({ found, wanted }) => JSON.stringify(found) !== JSON.stringify(wanted));
    expect(wrong).toEqual([]);
  });

  it('the generated outputs are given', () => {
    const file = new URL('../../crates/bigjson-core/tests/queries/generated.json', import.meta.url);
    const generated = JSON.parse(readFileSync(file, 'utf8')) as {
      records: string[];
      cases: { query: string; expect: string }[];
    };
    expect(generated.cases.length).toBe(400);
    const records = recordsOf(generated.records);
    const wrong = generated.cases
      .map((one) => ({ ...one, found: write(records, { format: 'jsonl', query: one.query }).text }))
      .filter((one) => one.found !== one.expect);
    expect(wrong).toEqual([]);
  });

  it.each(['### 4.3', '## 5.', '### 6.3', '## 7.', '### 8.2', '### 9.1'])(
    'the examples of the reference are given: %s',
    (heading) => {
      const examples = examplesOf(heading);
      expect(examples.length).toBeGreaterThan(10);
      const run = examples.map((one) => ({
        ...one,
        found: made(`$.map(r => ${one.expression})`, one.record),
      }));
      expect(run.filter(({ gives, found }) => found !== (gives && `${gives}\n`))).toEqual([]);
    },
  );

  it('whole numbers are exact', () => {
    const record =
      '{"max":18446744073709551615,"min":-9223372036854775808,"i":9223372036854775807,"over":18446744073709551616}';
    const examples = {
      'r.i + 1': '9223372036854775808',
      'r.max + 0': '18446744073709551615',
      'r.max + 1': '18446744073709552000',
      'r.max - r.max': '0',
      'r.max * r.max': '3.402823669209385e+38',
      'r.max / 5': '3689348814741910323',
      'r.max % 10': '5',
      'r.min - 1': '-9223372036854775808',
      'r.min % 10': '-8',
      '-r.min': '9223372036854775808',
      '-r.max': '-18446744073709552000',
      '-r.i - 1': '-9223372036854775808',
      'Math.abs(r.min)': '9223372036854775808',
      'Math.max(r.i, r.max)': '18446744073709551615',
      'r.over + 0': '18446744073709552000',
      'r.over': '18446744073709551616',
      'r.max == 18446744073709551614': 'false',
      'r.max == r.over': 'true',
      'is(r.over, "integer")': 'true',
      'Number("18446744073709551615.0")': '18446744073709551615',
      '1844674407370955161.5e1': '18446744073709551615',
      '36893488147419103232.5 == 36893488147419103232': 'true',
      'is(36893488147419103232.5, "integer")': 'false',
      '0.1e-2': '0.001',
      '5e-324': '5e-324',
      '1e-7': '1e-7',
      '123456789012345680000 + 0': '123456789012345680000',
    };
    const found = Object.keys(examples).map((one) => [one, made(`$.map(r => ${one})`, record).trimEnd()]);
    expect(Object.fromEntries(found)).toEqual(examples);
  });

  it('a long chain runs', () => {
    const record = '{"n":1,"s":" x ","t":true}';
    for (const { query, value } of LONG_CHAINS) {
      expect(made(query, record)).toBe(value === undefined ? '{}\n' : `{"v":${value}}\n`);
    }
  });

  it('a query that never ends is stopped', () => {
    const those = cases.filter(({ failed }) => failed);
    expect(those.length).toBeGreaterThan(5);
    for (const one of those) {
      const start = performance.now();
      expect(resultOf(one)).toEqual(expected(one));
      expect(performance.now() - start, shown(one.query)).toBeLessThan(1_000);
    }
  });

  it('what grows without an end is stopped', () => {
    const many = `{"l":[${Array(5_000).fill(1).join()}]}`;
    const queries = [
      '$.map(r => r.l.map(a => r.l.map(b => a + b)))',
      '$.map(r => r.l.reduce((a, x) => a.concat(a), [1]).length)',
      '$.map(r => r.l.reduce((a, x) => ({a, b: a}), 1)).map(x => x.a.a == x.b.b)',
      '$.map(r => r.l.reduce((a, x) => `${a}${a}`, "ab") == "")',
      '$.map(r => r.l.reduce((a, x) => a.replaceAll("", "abc"), "ab").length)',
      '$.map(r => r.l.reduce((a, x) => a.split("").join(a), "abc").length)',
      '$.flatMap(r => r.l.slice(0, 80)).map(x => " ".padStart(1000000))',
    ];
    const found = queries.map((query) => write(recordsOf([many]), { format: 'jsonl', query }));
    expect(found).toEqual(
      queries.map(() => ({ text: '', records: 0, skipped: 0, failed: 1, firstFailed: 1 })),
    );
  });

  it('an export names the first record that failed', () => {
    const query = '$.map(r => "x".padStart(r).length)';
    const records = recordsOf(['1', '{', '1e12', '2', '1e13']);
    expect(write(records, { format: 'jsonl', query })).toEqual({
      text: '1\n2\n',
      records: 2,
      skipped: 1,
      failed: 2,
      firstFailed: 3,
    });
  });

  it('the name of a record is there', () => {
    const records = [{ text: '{ "a": 1 }', number: 7, key: 'é "x"' }];
    const query = '$.map(r => [$line, $key, $bytes])';
    expect(write(records, { format: 'jsonl', query }).text).toBe('[7,"é \\"x\\"",10]\n');
  });

  it('a query that cannot be read is refused', () => {
    const refusal = (settings: ExportSettings) => {
      try {
        openExport(settings);
      } catch (error) {
        if (error instanceof QueryError) return [error.code, error.message, error.span];
      }
      return null;
    };
    expect(refusal({ format: 'jsonl', query: '$.map(r => x)' })).toEqual([
      'query',
      'Unknown name "x".',
      { start: 11, end: 12 },
    ]);
    expect(refusal({ format: 'csv', query: '$.map(r => r)' })?.[2]).toEqual({ start: 2, end: 5 });
    // The fields come from the profile, which is not known here.
    expect(refusal({ format: 'csv' })).toEqual([
      'query',
      'The fields of these records are not known. Write a query that ends in {…} with fixed names.',
      undefined,
    ]);
  });

  it('a record above 64 MiB fails', () => {
    const records = recordsOf([`"${'é'.repeat(32 * 1024 * 1024)}"`, '1']);
    const { text, failed, skipped } = write(records, { format: 'jsonl', query: '$.map(r => r == 1)' });
    expect({ text, failed, skipped }).toEqual({ text: 'true\n', failed: 1, skipped: 0 });
  });

  it('deep records are handed on and compared', () => {
    const deep = '['.repeat(100_000) + ']'.repeat(100_000);
    const query = '$.filter(r => r.a == r.b).map(r => r.a)';
    expect(made(query, `{"a": ${deep}, "b" : ${deep}}`)).toBe(`${deep}\n`);
  });

  it('kinds are those of the product', () => {
    const kinds = {
      '["2028-02-29", "2026-02-29", "1900-02-29", "2026-04-31"]': ['date', '[true,false,false,false]'],
      '["2026-02-28T10:00:60Z", "2026-02-30T10:00:00Z", "2026-02-28T10:00:00+99:99"]': [
        'date-time',
        '[true,false,false]',
      ],
      '["0.0.0.0", "255.1.2.3", "01.2.3.4", "256.1.1.1", "1.2.3", "1.2.3.4\\n"]': [
        'ipv4',
        '[true,true,false,false,false,false]',
      ],
      '[[1, 1.0], [1, "1"], [{"a":1,"b":2}, {"b":2,"a":1}], [9007199254740993, 9007199254740992]]': [
        'unique',
        '[false,true,false,true]',
      ],
    };
    for (const [record, [kind, gives]] of Object.entries(kinds)) {
      expect(made(`$.map(r => r.map(x => is(x, "${kind}")))`, record)).toBe(`${gives}\n`);
    }
  });
});
