// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// The query language of the demo server, on the cases of the Queries reference and on the
// outputs of a JavaScript engine.
import { describe, expect, it } from 'vitest';
import { QueryError, readPattern, tokensOf } from '../src/demo/queries/lexer.ts';
import { isAll, parse } from '../src/demo/queries/parser.ts';
import { columnsOf } from '../src/demo/queries/table.ts';
import { cases, type QueryCase } from './queries/cases.ts';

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
