// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// The query language of the demo server, on the cases of the Queries reference and on the
// outputs of a JavaScript engine.
import { readFileSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import { QueryError, tokensOf, wellFormed } from '../src/demo/queries/lexer.ts';
import { numberOf } from '../src/demo/queries/number.ts';
import { isAll, parse } from '../src/demo/queries/parser.ts';
import { readPattern } from '../src/demo/queries/pattern.ts';
import {
  type ExportSettings,
  openExport,
  type QueryRecord,
  stepsOf,
  write,
} from '../src/demo/queries/run.ts';
import { columnsOf } from '../src/demo/queries/table.ts';
import * as exportDialog from '../src/texts/export_dialog.ts';
import * as exporting from '../src/texts/exporting.ts';
import * as filters from '../src/texts/filters.ts';
import * as queries from '../src/texts/queries.ts';
import { cases, type QueryCase, readSpec } from './queries/cases.ts';

// As they are, and their calls are counted.
vi.mock('../src/demo/queries/number.ts', async (original) => {
  const all = await original<typeof import('../src/demo/queries/number.ts')>();
  return { ...all, numberOf: vi.fn(all.numberOf) };
});
vi.mock('../src/demo/queries/lexer.ts', async (original) => {
  const all = await original<typeof import('../src/demo/queries/lexer.ts')>();
  return { ...all, wellFormed: vi.fn(all.wellFormed) };
});

/** The time of vitest for tests that calculate: long, because other jobs can run beside them. */
const PATIENCE = 60_000;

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

  it('a table has at most 10,000 columns', () => {
    // Half of them lie in an object, and the step in front does not decide.
    const query = (count: number) => {
      const names = Array.from({ length: count }, (_, at) => `c${at}: 1`);
      const inner = `in: {${names.slice(0, 5_000).join()}}`;
      return `$.map(r => r).map(r => ({${inner}, ${names.slice(5_000).join()}})).filter(true)`;
    };
    expect(columnsOf(parse(query(10_000)))).toHaveLength(10_000);
    const error = { message: queries.tooManyColumns, start: 14, end: 17 };
    expect(errorOf(query(10_001), 'csv')).toEqual(error);
    expect(errorOf(query(10_001))).toBeNull();
    // A name that comes again is one column, and so is the same object in a list.
    expect(columnsOf(parse(`$.map(r => ({${'a: 1,'.repeat(10_001)}}))`))).toHaveLength(1);
    const list = `$.flatMap(r => [${'{a: {b: 1}},'.repeat(10_001)}])`;
    expect(columnsOf(parse(list)).map(({ name }) => name)).toEqual(['a.b']);
  });

  it('the names of the columns have at most 4 MiB', () => {
    // 64 columns below a long name of two bytes for each letter, and one that fills up.
    const long = 'é'.repeat(32_000);
    const query = (last: number, more = '') => {
      const names = Array.from({ length: 64 }, (_, at) => `${String.fromCodePoint(0x4e00 + at)}: 1`);
      return `$.map(r => r).map(r => ({${long}: {${names.join()}}, ${'x'.repeat(last)}: 1${more}}))`;
    };
    const left = 4 * 1024 * 1024 - 64 * (64_000 + 1 + 3);
    expect(columnsOf(parse(query(left)))).toHaveLength(65);
    const error = { message: queries.columnNamesTooLong, start: 14, end: 17 };
    expect(errorOf(query(left + 1), 'csv')).toEqual(error);
    expect(errorOf(query(left + 1))).toBeNull();
    expect(errorOf(query(left, ', y: 1'), 'csv')).toEqual(error);
    // At one column the length goes before a doubled name, and the number before both.
    const doubled = `, "${long}.一": 1`;
    expect(errorOf(query(left, doubled), 'csv')).toEqual(error);
    expect(errorOf(query(1, doubled), 'csv')?.message).toBe(queries.twoColumns(`${long}.一`));
    const many = Array.from({ length: 9_999 }, (_, at) => `c${at}: 1`).join();
    const wide = `$.map(r => ({${many}, a: {b: 1}, "a.b": 1}))`;
    expect(errorOf(wide, 'csv')?.message).toBe(queries.tooManyColumns);
  });

  it('a slash behind a character that starts no token begins a pattern', () => {
    expect(errorOf('$.map(r => `${# /`/}`)')).toEqual({
      message: queries.unexpected('#'),
      start: 14,
      end: 15,
    });
    // Behind anything else that cannot be read it divides.
    expect(errorOf('$.map(r => `${01 /`/}`)')?.message).toMatch(/^Missing closing/);
  });

  it('a name with a hyphen goes on through numbers', () => {
    for (const [value, name] of [
      ['r.a-b-1.5', 'a-b-1'],
      ['r.a-b-1e+5', 'a-b-1e'],
      ['r.a-b-2.5-c', 'a-b-2'],
      ['r.a-b-c - 1', 'a-b-c'],
      ['r.a-b--1', 'a-b'],
    ]) {
      const message = queries.unknownNameHyphen(name as string, 'r', 'b');
      expect(errorOf(`$.map(r => ${value})`)?.message).toBe(message);
    }
  });

  it('a hint counts characters', () => {
    expect(errorOf('$.map(r => r.l.reduce((ab𝒳, b) => ab))')?.message).toBe(
      queries.unknownNameMeant('ab𝒳', 'ab'),
    );
    // In lower case the name has three characters, but as it is written two.
    expect(errorOf('$.map(İr => r)')?.message).toBe(queries.unknownName('r'));
    // Long names are no more work than they are long.
    const long = 'a'.repeat(100_000);
    expect(errorOf(`$.map(${long}b => ${long})`)?.message).toBe(queries.unknownNameMeant(`${long}b`, long));
  });

  it('a pattern has at most 8 KiB', () => {
    const query = (body: string, flags = '') => `$.map(r => /${body}/${flags}.test(r))`;
    const message = queries.patternTooLarge;
    expect(errorOf(query('a'.repeat(8 * 1024)))).toBeNull();
    expect(errorOf(query('a'.repeat(8 * 1024 + 1)))).toEqual({ message, start: 11, end: 8 * 1024 + 14 });
    expect(errorOf(query('é'.repeat(4 * 1024)))).toBeNull();
    expect(errorOf(query('é'.repeat(4 * 1024 + 1)))?.message).toBe(message);
    // It goes before what is wrong in it, and behind the number of patterns.
    expect(errorOf(query('('.repeat(8 * 1024 + 1), 'gg'))?.message).toBe(message);
    const seventeen = `$.map(r => [${'/a/.test(r), '.repeat(16)}/${'a'.repeat(9_000)}/.test(r)])`;
    expect(errorOf(seventeen)?.message).toBe(queries.tooManyPatterns(16));
  });

  it('a long chain is flat', () => {
    for (const { query } of LONG_CHAINS) {
      const steps = parse(query);
      expect(columnsOf(steps).map(({ name }) => name)).toEqual(['v']);
    }
  });

  it('errors that the cases do not have', () => {
    const found = [
      // Two things that cannot be read: the one that starts first.
      ['$.map(r => "a\\qb', queries.missingQuote, 11, 16],
      ['$.map(r => `a${ #', queries.missingBackquote, 11, 17],
      ['$.map(r => "a\\q" + #)', queries.unknownEscape, 13, 15],
      ['$.map(r => `a${"b\n}`)', queries.textEndsWithLine, 15, 17],
      // Numbers.
      ['$.map(r => r.items.0.sku)', queries.notANumber('0.sku'), 19, 24],
      // Words of functions.
      [
        '$.map(r => Number.isInteger(r.a))',
        queries.unknownFunctionMeant('Number', 'Number.isInteger'),
        11,
        27,
      ],
      ['$.map(r => String)', queries.missing('('), 17, 18],
      ['$.map(r => r.l.map(Math.pow))', queries.expectedFunction, 19, 23],
      ['$.map(r => is(r.a, ("string")))', queries.isNeedsType, 19, 29],
      ['$.map(r => is(r.a, `string`))', queries.isNeedsType, 19, 27],
      // Names.
      [
        '$.map(r => r.x-forwarded-for)',
        queries.unknownNameHyphen('x-forwarded-for', 'r', 'forwarded'),
        15,
        24,
      ],
      ['$.map(r => r.l[0].a-b)', queries.unknownNameHyphen('a-b', 'r.l[0]', 'b'), 20, 21],
      ['$.map(r => r.l.map((item, i) => itm))', queries.unknownNameMeant('item', 'itm'), 32, 35],
      ['$.map((a, b) => a)', queries.takesOneName, 7, 11],
      // Functions elsewhere.
      ['$.map(r => [() => 1])', queries.functionOnlyInShaping, 13, 14],
      ['$.map(5 => 1)', queries.expectedFunction, 6, 7],
      // The end of the text.
      ['$.map(', queries.expectedFunction, 6, 6],
      ['$.map(r => [1,', queries.expectedValueAfter(','), 14, 14],
      ['$.map(r => {', queries.objectNeedsParentheses, 11, 12],
      // What fits nowhere.
      ['$.map(r => ({a = 1}))', queries.nothingIsSet, 15, 16],
      ['$.map(r => r.a typeof)', queries.useIsNotTypeof, 15, 21],
      ['$.map(r => ({a$b}))', queries.missing(':'), 16, 17],
      ['$.map(r => ({$}))', queries.dollarOnlyAtStart, 13, 14],
      ['$.map(r => ({$foo}))', queries.unknownField('$line, $key, $bytes', '$foo'), 13, 17],
      // `??` beside the others.
      ['$.map(r => r.a || r.b && r.c ?? 1)', queries.elseNeedsParentheses('&&'), 29, 31],
      ['$.map(r => r.a ?? r.b && 1)', queries.elseNeedsParentheses('&&'), 22, 24],
      ['$.map(r => r.a ? 1 ?? 2 : r.b || 1 ?? 3)', queries.elseNeedsParentheses('||'), 35, 37],
      // In a condition the sign belongs to a number, and `matches` takes a pattern and no more.
      ['$.filter(n in [- x])', filters.expectedValueInList, 15, 16],
      ['$.filter(a[-x])', filters.expectedPosition, 11, 12],
      ['$.filter(a[-1.5])', filters.expectedPosition, 11, 15],
      ['$.filter(a matches /x/ + "b")', filters.expectedAndOrBeforeQuoted('+'), 23, 24],
      ['$.filter(a matches)', filters.expectedValueAfter('matches'), 18, 19],
      // Its flags are looked at, also when a hyphen makes them a part of what it touches.
      ['$.filter(/x/ate-tim)', filters.flagNotSupported('a'), 9, 12],
      ['$.filter(/x/i-1)', filters.hyphenInName('i-1'), 12, 15],
      // A word of a condition ends before a `$`, so this is no old form.
      ['$.filter(r$index => r)', filters.expectedAndOrBeforeQuoted('$index'), 10, 16],
      // An operator word begins no value.
      ['$.map(r => r.a + in)', queries.expectedValueAfter('+'), 17, 19],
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

  it('the patterns of conditions are those of the query', () => {
    // They count among its 16, in the order of the text.
    const some = (count: number) => Array(count).fill('a matches /a/').join(' or ');
    const query = (count: number, last: number) =>
      `$.filter(${some(count)}).map(r => /b/.test(r.a) && r.l.some(${some(last)}))`;
    expect(errorOf(query(10, 5))).toBeNull();
    const text = query(10, 6);
    const at = text.lastIndexOf('/a/');
    expect(errorOf(text)).toEqual({ message: queries.tooManyPatterns(16), start: at, end: at + 3 });
    const many = `$.filter(${some(16)}).map(r => /b/.test(r))`;
    expect(errorOf(many)?.start).toBe(many.indexOf('/b/'));
    // Each has at most 8 KiB, and is read as the program reads it.
    const long = (length: number) => `$.filter(a matches /${'a'.repeat(length)}/)`;
    expect(errorOf(long(8 * 1024))).toBeNull();
    expect(errorOf(long(8 * 1024 + 1))).toEqual({
      message: queries.patternTooLarge,
      start: 19,
      end: 8 * 1024 + 22,
    });
    expect(errorOf('$.filter(/a/g)')).toEqual({ message: filters.flagNotSupported('g'), start: 9, end: 13 });
    expect(errorOf('$.filter(/(?=a)/ or #)')).toEqual({ message: filters.lookAround, start: 9, end: 16 });
    expect(errorOf('$.filter(a # b matches /(?=a)/)')?.start).toBe(11);
    // The filter bar of the demo has the patterns of the browser, where this is no digit.
    expect(made('$.filter(a matches /^\\d$/).map(r => 1)', '{"a":"٣"}')).toBe('1\n');
    expect(made('$.filter(a matches /^ \\d $/x).map(r => 1)', '{"a":"٣"}')).toBe('1\n');
  });

  it('a condition is one level of the query, and has 200 of its own', () => {
    const around = (levels: number, condition: string) =>
      `$.map(r => ${'('.repeat(levels)}r.l.some(${condition})${')'.repeat(levels)})`;
    const deep = (levels: number) => `${'('.repeat(levels)}a${')'.repeat(levels)}`;
    expect(errorOf(around(198, deep(200)))).toBeNull();
    // The bracket of the call goes too deep, and in it the one of the condition.
    expect(errorOf(around(199, 'a'))).toEqual({ message: queries.nestedTooDeeply, start: 218, end: 219 });
    expect(errorOf(around(0, deep(201)))).toEqual({ message: filters.nestedTooDeeply, start: 220, end: 221 });
  });

  it('of two errors the first one counts, in a condition or behind it', () => {
    const first = (query: string, message: string, start: number) =>
      expect(errorOf(query), query).toMatchObject({ message, start });
    first('$.map(r => r.l.some(a >) + x)', filters.expectedValueAfter('>'), 23);
    first('$.map(r => r.l.some(a > 1) + x)', queries.unknownName('x'), 29);
    first('$.map(r => x + r.l.some(a >))', queries.unknownName('x'), 11);
    first('$.map(r => r.l.filter(b in 1).some(a >)).sort(1)', filters.expectedList, 27);
    first('$.filter(a >).map(1)', filters.expectedValueAfter('>'), 12);
    first('$.map(r => r.s.at(r.l.some(a >), 1))', filters.expectedValueAfter('>'), 30);
  });

  it('where a condition stands', () => {
    // Words and brackets of the query are none of a condition.
    expect(errorOf('$.map(r => ({filter: r.filter, some: r["some"]}))')).toBeNull();
    expect(errorOf('$.filter /* a */ (a == ")" or "(" in ["("])')).toBeNull();
    expect(errorOf('$.map(r => filter(a))')).toEqual({
      ...{ message: queries.unknownFunction('filter'), start: 11, end: 17 },
    });
    // What cannot be read in one ends no text around it.
    expect(errorOf('$.map(r => `${r.l.some(a # b)}` + "x)')).toMatchObject({ start: 25, end: 26 });
    expect(errorOf('$.map(r => `${r.l.some(a # b}`)')).toEqual({
      ...{ message: queries.missingBackquote, start: 11, end: 31 },
    });
  });

  it('many names are read at once', () => {
    const names = Array.from({ length: 30_000 }, (_, at) => `n${at}`).join();
    expect(errorOf(`$.map((${names}) => 1)`)?.message).toBe(queries.takesOneName);
  });
});

// What the crate `regex` 1.13 gives, tried out with it.
describe('patterns', () => {
  const finds = (source: string, flags: string, text: string) => {
    const pattern = readPattern(source, flags);
    return typeof pattern === 'string' ? pattern : pattern.test(text);
  };

  it('what the program refuses is refused', () => {
    const invalid = [
      '[]',
      '[^]',
      '[\\b]',
      '\\cA',
      '\\ud83d\\ude00',
      'a{',
      'a{2,1}',
      '{2}',
      'a{,2}',
      '*',
      '(',
      ')',
      '[a',
    ];
    invalid.push(
      '[z-a]',
      '[\\d-z]',
      '\\Z',
      '\\é',
      '(?<a>x)(?<a>y)',
      '(?<1>x)',
      '(?<a>x)\\k<a>',
      '(?)',
      '(?ii:a)',
    );
    invalid.push(
      '(?i-:a)',
      '\\x{110000}',
      '\\p{Nothing}',
      '\\p{Cs}',
      '\\p{RGI_Emoji}',
      '\\b{middle}',
      '(?i)+',
    );
    expect(invalid.map((one) => [one, readPattern(one, '')])).toEqual(
      invalid.map((one) => [one, filters.patternNotValid]),
    );
    expect(readPattern('(? :a)', 'x')).toBe(filters.patternNotValid);
    expect(readPattern('a', 'ii')).toBe(filters.patternNotValid);
    // The first one that is not known, and it comes before one that stands twice.
    expect(readPattern('a', 'igqi')).toBe(filters.flagNotSupported('g'));
    expect(readPattern('A', 'imsx')).toBeInstanceOf(RegExp);
    for (const one of ['a(?=b)', 'a(?!b)', '(?<=a)b', '(?<!a)b', '(?=a)\\1']) {
      expect(readPattern(one, '')).toBe(filters.lookAround);
    }
    for (const one of ['(a)\\1', '\\0', '[\\8]', '\\1(?=a)']) {
      expect(readPattern(one, '')).toBe(filters.backReferences);
    }
    expect(readPattern('(?:a{1000}){1000}', '')).toBe(queries.patternTooLarge);
    expect(readPattern('('.repeat(300) + ')'.repeat(300), '')).toBe(filters.patternNotValid);
  });

  it('a search gives what it gives in the program', () => {
    const examples: [source: string, flags: string, text: string, isFound: boolean][] = [
      // Where the browser alone would give something else.
      ['^\\d$', '', '٣', true],
      ['\\D', '', '٣', false],
      ['^\\w$', '', 'é', true],
      ['\\W', '', 'é', false],
      ['\\bé', '', 'aé', false],
      ['\\bé', '', ' é', true],
      ['a\\Bé', '', 'aé', true],
      ['^\\s$', '', '\u0085', true],
      ['^\\s$', '', '\ufeff', false],
      ['\\S', '', '\ufeff', true],
      ['a.b', '', 'a\rb', true],
      ['a.b', '', 'a\u2028b', true],
      ['a.b', '', 'a\nb', false],
      ['a.b', 's', 'a\nb', true],
      ['^b', 'm', 'a\rb', false],
      ['^b', 'm', 'a\nb', true],
      ['a$', 'm', 'a\rb', false],
      ['a$', 'm', 'a\nb', true],
      ['\\Ab', 'm', 'a\nb', false],
      ['a\\z', 'm', 'a\nb', false],
      ['(?i)É', '', 'é', true],
      ['(?s)a.b', '', 'a\nb', true],
      ['(?i:ab)', '', 'AB', true],
      ['(?m)^b', '', 'a\nb', true],
      ['(?s:.)(?-s:.)$', 's', '\na', true],
      ['a\\ b', '', 'a b', true],
      [']}', '', ']}', true],
      ['[]a]', '', ']', true],
      ['\\x{e9}\\U0001F600', '', 'é😀', true],
      ['^\\pL$', '', 'é', true],
      ['^\\p{greek}$', '', 'α', true],
      ['^\\p{sc!=Greek}$', '', 'α', false],
      ['\\P{ASCII}', 'i', 'ſ', false],
      ['^.$', '', '😀', true],
      ['a\\-b\\:\\_', '', 'a-b:_', true],
      ['^ a [ b c ] # a, and b or c \n \\  d $', 'x', 'ac d', true],
      ['^(?P<year>\\d{4})(?<rest>-)', '', '2026-12', true],
      ['[(?=]', '', '=', true],
      ['^[\\w&&[^a-c]]$', '', 'b', false],
      ['^[a-e--b]$', '', 'c', true],
      ['^[a-c~~b-d]$', '', 'b', false],
      ['^[[:alpha:]_]+$', '', 'a_', true],
      ['^(?:a**)$', '', 'aa', true],
      ['\\B', '', 'a😀a', false],
      ['\\bword\\b{end}', '', 'a word.', true],
    ];
    expect(
      examples.map(([source, flags, text]) => [source, flags, text, finds(source, flags, text)]),
    ).toEqual(examples);
  });

  it('a pattern that the browser cannot hold is refused when it is read', () => {
    const large = queries.patternTooLarge;
    const nested = (levels: number) => `${'[a~~'.repeat(levels)}b${']'.repeat(levels)}`;
    for (const one of ['a'.repeat(120_000), nested(17), `[${'[a]'.repeat(2_000)}]`, nested(7).repeat(500)]) {
      expect(readPattern(one, '')).toBe(large);
    }
    const query = `$.map(r => /${'é'.repeat(40_000)}/.test(r))`;
    // One browser can hold it and another one not. Neither ends the export.
    const message = errorOf(query)?.message;
    if (message === undefined) expect(made(query, '"é"')).toBe('false\n');
    else expect(message).toBe(large);
    expect(finds(nested(3), '', 'b')).toBe(true);
    expect(finds(`^[${'[a][^b]'.repeat(100)}]$`, '', 'b')).toBe(false);
  });

  it('a search that the browser cannot compile fails for its record alone', () => {
    const { outputsOf } = openExport({ format: 'jsonl', query: '$.map(r => /zz/.test(r))' });
    const search = vi.spyOn(RegExp.prototype, 'test').mockImplementation(function (
      this: RegExp,
      text: string,
    ) {
      if (this.source === 'zz') throw new SyntaxError('Regular expression too large');
      return this.exec(text) !== null;
    });
    try {
      expect(outputsOf({ text: '"zz"', number: 1 })).toBe('failed');
    } finally {
      search.mockRestore();
    }
    expect(outputsOf({ text: '"zz"', number: 1 })).toEqual(['true']);
  });

  it('properties have their names in many ways', () => {
    for (const one of [
      'Greek',
      'isGreek',
      'is_greek',
      'IS Greek',
      'sc=greek',
      'is_sc=isGreek',
      'Script:Grek',
    ]) {
      expect([one, finds(`^\\p{${one}}$`, '', 'α')]).toEqual([one, true]);
    }
    for (const one of ['=Lu', ':Greek', '!=Lu', '', 'is', 'isc', 'is_c', 'sc=', 'isis']) {
      expect([one, readPattern(`\\p{${one}}`, '')]).toEqual([one, filters.patternNotValid]);
    }
  });

  it('what cannot be the same is refused', () => {
    // The program knows these four. They are written down at `readPattern`.
    for (const one of ['a(?i)b', '(?-u)a', '(?R)$', '\\p{Hyphen}']) {
      expect(readPattern(one, '')).toBe(filters.patternNotValid);
    }
    // Case that does not matter is no hindrance.
    expect(finds('1(?i)a', '', '1A')).toBe(true);
    expect(finds('\\w(?i)a', '', '1A')).toBe(true);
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

  it('a condition has the colours of the filter bar', () => {
    const query =
      '$.map(r => r.l.filter(a.b == "x" and len(c) is not int or d in [1, 2026-01-01, /a/] # // e';
    expect(coloursOf(`${query}).x)`).slice(10)).toEqual([
      ...['filter func', '( punct', 'a field', '. dot', 'b field', '== op', '"x" string', 'and keyword'],
      ...['len func', '( punct', 'c field', ') punct', 'is keyword', 'not keyword', 'int kind', 'or keyword'],
      ...['d field', 'in keyword', '[ punct', '1 number', ', punct', '2026-01-01 date', ', punct'],
      ...['/a/ regex', '] punct', '# error', '// regex', 'e field', ') punct', '. dot', 'x field', ') punct'],
    ]);
    for (let end = 0; end <= query.length; end++) {
      let last = 0;
      for (const token of tokensOf(query.slice(0, end))) {
        expect(token.start).toBeGreaterThanOrEqual(last);
        expect(token.end).toBeGreaterThan(token.start);
        last = token.end;
      }
      expect(last).toBeLessThanOrEqual(end);
    }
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

/** The members of the record of the test of the program that counts what each operation costs. */
function worstRecord(bytes: number): Record<string, string | number> {
  const x = 'x'.repeat(bytes - 2);
  const y = 'y'.repeat(bytes / 2 - 1);
  const digits = '7'.repeat(bytes);
  const blanks = ' '.repeat(bytes);
  const ones = Array(bytes / 2 - 1)
    .fill('1')
    .join();
  const members = (last: number) => {
    const named = Array.from({ length: bytes / 16 }, (_, at) => `"m${at}":1,`);
    return `{${named.join('')}"last":${last}}`;
  };
  const parts = {
    ...{
      n: bytes / 2,
      s: `"${x}"`,
      e: `"${x}\\u0061"`,
      f: `"${x}\\u0062"`,
      l: `[${ones},1]`,
      k: `[${ones},2]`,
    },
    distinct: `[${Array.from({ length: bytes / 16 }, (_, at) => at).join()}]`,
    ...{ o: members(1), p: members(2), b: `[${blanks} 1]`, c: `[${blanks}1]` },
    ...{ d: `1.${digits}1`, d2: `1.${digits}2`, deep: `[${'['.repeat(bytes / 2)}${']'.repeat(bytes / 2)}]` },
    ...{ w: `{"${y}a": 1, "${y}b": 2}`, we: `{"${y}\\u0061": 1}` },
  };
  return parts;
}

/**
 * The cases that rest on difference 17 of the demo's conditions (`src/demo/query.ts`), and what
 * the demo gives: in a condition the text of an item has its numbers as JavaScript writes them.
 */
const DIFFERENCE_17: ReadonlyMap<string, string> = new Map([
  [String.raw`$.map(r => r).filter("\"a\":1.0")`, ''],
  ['$.map(r => [r.a, r.a + 0]).filter(text(.[0]) == "1.0" and text(.[1]) == "1")', ''],
]);

describe('running', () => {
  it('two cases differ from the program by difference 17', () => {
    const those = cases.filter(({ query }) => DIFFERENCE_17.has(query));
    expect(those).toHaveLength(DIFFERENCE_17.size);
    for (const one of those) {
      expect(resultOf(one).text, one.query).toBe(DIFFERENCE_17.get(one.query));
      expect(one.expect).not.toBe(DIFFERENCE_17.get(one.query));
    }
  });

  it('every other case gives its result', () => {
    const those = cases.filter(({ error, query }) => !error && !DIFFERENCE_17.has(query));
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

  it.each(['### 4.3', '## 5.', '### 6.5', '## 7.', '### 8.2', '### 9.1'])(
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

  // These end by the limits of steps and of outputs, and not by a clock. Alone each takes a few
  // milliseconds, or a second when it uses all of its steps. Without its limit none would end.
  it(
    'a query that never ends is stopped',
    () => {
      const those = cases.filter(({ failed }) => failed);
      expect(those.length).toBeGreaterThan(5);
      expect(those.map(resultOf)).toEqual(those.map(expected));
    },
    PATIENCE,
  );

  it.each([
    '$.map(r => r.l.map(a => r.l.map(b => a + b)))',
    '$.map(r => r.l.reduce((a, x) => a.concat(a), [1]).length)',
    '$.map(r => r.l.reduce((a, x) => ({a, b: a}), 1)).map(x => x.a.a == x.b.b)',
    '$.map(r => r.l.reduce((a, x) => `${a}${a}`, "ab") == "")',
    '$.map(r => r.l.reduce((a, x) => a.replaceAll("", "abc"), "ab").length)',
    '$.map(r => r.l.reduce((a, x) => a.replaceAll("a", "aab"), "ab").length)',
    '$.map(r => r.l.reduce((a, x) => a.split("").join(a), "abc").length)',
    '$.flatMap(r => r.l.slice(0, 80)).map(x => " ".padStart(1000000))',
    '$.map(r => r.l.map(x => JSON.parse(" ".padStart(1000000) + "[1]")).length)',
  ])(
    'what grows without an end is stopped: %s',
    (query) => {
      const many = `{"l":[${Array(5_000).fill(1).join()}]}`;
      const found = write(recordsOf([many]), { format: 'jsonl', query });
      expect(found).toEqual({ text: '', records: 0, skipped: 0, failed: 1, firstFailed: 1 });
    },
    PATIENCE,
  );

  const listOf = (length: number, item: (at: number) => unknown) =>
    JSON.stringify(Array.from({ length }, (_, at) => item(at)));

  it('only what is looked at takes steps', () => {
    const ones = listOf(4_000, () => 1);
    for (const inner of ['r.find(. == 1)', 'r.some(. == 1)', 'r.every(. == 2)', 'r.includes(1)']) {
      expect(made(`$.map(r => r.map(x => ${inner}).length)`, ones)).toBe('4000\n');
    }
  });

  it('many different items are unique', () => {
    const query = '$.map(r => is(r, "unique"))';
    const objects = (last: number) =>
      listOf(20_000, (at) => ({ id: at === 19_999 ? last : at, b: [1, 'x'] }));
    expect(made(query, objects(-1))).toBe('true\n');
    expect(made(query, objects(7))).toBe('false\n');
    expect(made(query, '[{"a":1,"b":[2.0]},{"b":[2],"a":1.0}]')).toBe('false\n');
    expect(made(query, '[["a,b"],["a","b"],"[]",[],{},{"":0},[null],["null"]]')).toBe('true\n');
  });

  it('texts are ordered by their characters', () => {
    const same = 'aé'.repeat(5_000);
    const long = ['\uffff', '😀', '😁', '😁a'].map((end) => same + end);
    const texts = ['', 'a', 'ab', ...long, 'b', '\uffff', '😀'];
    const query =
      '$.map(r => r.map((a, i) => r.map((b, j) => (a < b) == (i < j) && (a <= b) == (i <= j)).every(.)))';
    expect(made(query, JSON.stringify(texts))).toBe(`${JSON.stringify(texts.map(() => true))}\n`);
  });

  // Each of these took many seconds when its work was done anew for each item.
  it.each([
    [
      'a number with many zeros',
      '$.map(r => [r + 0, Number(String(r))].length)',
      `1${'0'.repeat(200_000)}1`,
      '2',
    ],
    ['the same in the query', `$.map(r => 1.${'0'.repeat(200_000)}1 > r)`, '1', 'false'],
    [
      'the size of a record',
      '$.map(r => r.map(x => $bytes).length)',
      listOf(10_000, () => 'a'.repeat(100)),
      '10000',
    ],
    [
      'characters by their place',
      '$.map(r => r.split("").map((c, i) => r[i] == c).every(.))',
      `"${'a'.repeat(40_000)}😀"`,
      'true',
    ],
  ])(
    'work is not done again and again: %s',
    (_, query, record, gives) => {
      expect(made(query, record)).toBe(`${gives}\n`);
    },
    PATIENCE,
  );

  it('a number and a text of the record are read once', () => {
    const count = 1_000;
    const record = `{"n":${'7'.repeat(50)},"e":"a\\u0062","l":${listOf(count, () => 0)}}`;
    const { calls: numbers } = vi.mocked(numberOf).mock;
    numbers.length = 0;
    expect(made('$.map(r => r.l.map(x => r.n > 5).length)', record)).toBe(`${count}\n`);
    // Each round compares it, and all rounds have its value from the first one.
    expect(numbers.filter(([text]) => text.startsWith('77'))).toHaveLength(1);
    const { calls: texts } = vi.mocked(wellFormed).mock;
    texts.length = 0;
    expect(made('$.map(r => r.l.map(x => r.e == "c").length)', record)).toBe(`${count}\n`);
    expect(texts.filter(([text]) => text === 'ab')).toHaveLength(1);
  });

  it('a condition reads the values around it once for all items', () => {
    const items = Array.from({ length: 5_000 }, (_, at) => ({ price: at, text: 'x'.repeat(200) }));
    const record = JSON.stringify({ limit: 4_990, items });
    for (const condition of ['price > r.limit', 'price > $record.limit', 'price > r.limit and . != r']) {
      expect(made(`$.map(r => r.items.filter(${condition}).length)`, record), condition).toBe('9\n');
    }
    // The name of an inner function has another value each time.
    const query = '$.map(r => r.items.slice(0, 5).map(i => r.items.filter(price == i.price).length))';
    expect(made(query, record)).toBe('[1,1,1,1,1]\n');
  });

  it(
    'the work of a condition counts',
    () => {
      const record = `{"l":${listOf(5_000, (at) => at)}}`;
      const found = (query: string) => write(recordsOf([record, '{"l":[1]}']), { format: 'jsonl', query });
      for (const query of [
        '$.filter(any(l, any($record.l, . == -1))).map(r => 1)',
        '$.map(r => r.l.some(any(r.l, . == -1)))',
        '$.map(r => r.l.map(x => r.l.some(. == -1)))',
      ]) {
        expect(found(query), query).toMatchObject({ failed: 1, firstFailed: 1 });
      }
    },
    PATIENCE,
  );

  it('a search of a condition that the browser cannot compile fails for its record alone', () => {
    const { outputsOf } = openExport({ format: 'jsonl', query: '$.filter(/zz/)' });
    const search = vi.spyOn(RegExp.prototype, 'test').mockImplementation(function (
      this: RegExp,
      text: string,
    ) {
      if (this.source === 'zz') throw new SyntaxError('Regular expression too large');
      return this.exec(text) !== null;
    });
    try {
      expect(outputsOf({ text: '"zz"', number: 1 })).toBe('failed');
    } finally {
      search.mockRestore();
    }
    expect(outputsOf({ text: '"zz"', number: 1 })).toEqual(['"zz"']);
  });

  it('a search without room fails for its record alone', () => {
    const records = recordsOf([`"${'ab'.repeat(5_000_000)}"`, '"ab"']);
    const found = write(records, { format: 'jsonl', query: '$.map(r => /^(a|b)*$/.test(r))' });
    // The program finds the first one too: see `readPattern`.
    expect(found).toMatchObject({ text: 'true\n', failed: 1, firstFailed: 1 });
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

  it('words of the record and small texts cost what they do in the program', () => {
    const steps = (body: string) =>
      stepsOf(`$.map(r => ${body})`, '{"b":true,"n":null,"l":[true,false,null]}');
    // What the program counts. The contract test compares both at the limit.
    expect(['r.b', 'r.n', 'true', '[r.b, r.n]'].map((body) => steps(`JSON.stringify(${body})`))).toEqual([
      8, 8, 5, 14,
    ]);
    expect(steps('JSON.parse(JSON.stringify([]))') - steps('JSON.stringify([])')).toBe(3);
  });

  it(
    'every operation costs what it costs in the program',
    () => {
      // The table of the program, which its own test holds to the exact steps.
      const file = new URL('../../crates/bigjson-core/src/query/run/tests.rs', import.meta.url);
      const program = readFileSync(file, 'utf8');
      const partOf = (start: string) => program.split(`\nconst ${start}: `)[1]?.split('\n];\n')[0] ?? '';
      const text = String.raw`"((?:[^"\\]|\\.)*)"`;
      const plain = (rust = '') =>
        rust.replace(/\\(?:u\{(\w+)\}|(.))/g, (_, code: string, char: string) =>
          code ? String.fromCodePoint(Number.parseInt(code, 16)) : char,
        );
      const values = [
        ...partOf('WORST_VALUES').matchAll(RegExp(`\\(\\s*${text},\\s*${text},?\\s*\\)`, 'g')),
      ].map(([, name, value]) => ({ name: plain(name), value: plain(value) }));
      const operations = [
        ...partOf('OPERATIONS').matchAll(
          RegExp(`\\(\\s*${text},\\s*\\w+(?:\\(\\d\\))?,\\s*(\\d+),\\s*\\d+,?\\s*\\)`, 'g'),
        ),
      ].map(([, body, steps]) => ({ body: plain(body), steps: Number(steps) }));
      expect([values.length, operations.length]).toEqual([34, 269]);

      const parts = worstRecord(16 * 1024);
      const roundOf = (body: string) => {
        const used = values.filter(({ name }) => RegExp(`v\\.${name}(?![a-zA-Z0-9])`).test(body));
        const first = used.map(({ name, value }) => `${name}: ${value}, `).join('');
        // Only what the operation needs: reading the rest would take most of the time.
        const needed = Object.entries(parts).filter(([name]) => RegExp(`r\\.${name}\\b`).test(first));
        const record = `{${needed.map(([name, value]) => `"${name}": ${value}`).join(', ')}}`;
        const spent = (rounds: string) =>
          stepsOf(`$.map(r => ({${first}})).map(v => [${rounds}].map(x => [${body}].length).length)`, record);
        // The loop and its list take 8.
        return (spent('1, 1, 1') - spent('1')) / 2 - 8;
      };
      // The reference, 14.1, lets the demo count some in its own way. A search is left out: the
      // engine of the browser can take for ever for one that the program does at once.
      // So does the work of a condition, which counts by other units.
      const withoutCondition = operations.filter(({ body }) => !/\.(?:filter|some|every|find)\(/.test(body));
      const others = withoutCondition.filter(({ body }) =>
        /^JSON\.parse|^Number\(v\.(?!d\b)|^is\(.*"(?:email|uuid|date|date-time|ipv4|url|int|numeric|json)"\)$/.test(
          body,
        ),
      );
      const same = withoutCondition.filter((one) => !others.includes(one) && !one.body.includes('.test('));
      expect([same.length, others.length]).toEqual([236, 17]);
      const found = (those: typeof operations) => those.map((one) => ({ ...one, demo: roundOf(one.body) }));
      expect(found(same).filter(({ steps, demo }) => demo !== steps)).toEqual([]);
      expect(found(others).filter(({ steps, demo }) => demo < steps)).toEqual([]);
    },
    PATIENCE,
  );

  it('the name of a record is there', () => {
    const records = [{ text: '{ "a": 1 }', number: 7, key: 'é "x"' }];
    const query = '$.map(r => [$line, $key, $bytes])';
    expect(write(records, { format: 'jsonl', query }).text).toBe('[7,"é \\"x\\"",10]\n');
    // In every step and in a method.
    const all = '$line == 7 and $key endswith "x\\"" and $bytes == 10 and $raw == "{ \\"a\\": 1 }"';
    const asked = `$.filter(${all}).map(r => 5).filter(${all} and . == 5).flatMap(r => [r].filter(${all}))`;
    expect(write(records, { format: 'jsonl', query: asked }).text).toBe('5\n');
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
      queries.unknownName('x'),
      { start: 11, end: 12 },
    ]);
    expect(refusal({ format: 'csv', query: '$.map(r => r)' })?.[2]).toEqual({ start: 2, end: 5 });
    // What stands for a missing value is looked at behind the query.
    const missing = { value: 'x' };
    expect(refusal({ format: 'jsonl', query: '$.map(r => x)', missing })?.[1]).toBe(queries.unknownName('x'));
    expect(() => openExport({ format: 'jsonl', query: '$.map(r => r)', missing })).toThrow(
      expect.objectContaining({
        code: 'bad_request',
        message: exportDialog.notJson,
      }),
    );
    // As long as a query may be, and one byte more: two for each letter.
    const long = (more: string) => ({ value: `"${'é'.repeat(128 * 1024 - 1)}${more}"` });
    expect(() => openExport({ format: 'jsonl', query: '$.map(r => r)', missing: long('') })).not.toThrow();
    expect(() => openExport({ format: 'jsonl', query: '$.map(r => r)', missing: long('a') })).toThrow(
      expect.objectContaining({ code: 'bad_request', message: exporting.valueTooLong }),
    );
    // Also when there is no query, for which it says nothing.
    for (const format of ['jsonl', 'json', 'csv'] as const) {
      expect(() => openExport({ format, query: '$', missing })).toThrow(
        expect.objectContaining({ code: 'bad_request' }),
      );
    }
    // The fields come from the profile, which is not known here.
    expect(refusal({ format: 'csv' })).toEqual(['query', queries.fieldsUnknown, undefined]);
  });

  it('a record above 64 MiB fails', () => {
    const records = recordsOf([`"${'é'.repeat(32 * 1024 * 1024)}"`, '1']);
    const { text, failed, skipped } = write(records, { format: 'jsonl', query: '$.map(r => r == 1)' });
    expect({ text, failed, skipped }).toEqual({ text: 'true\n', failed: 1, skipped: 0 });
  });

  it('deep records are handed on and compared', () => {
    const deep = '['.repeat(100_000) + ']'.repeat(100_000);
    const query = '$.map(r => r.a == r.b ? r.a : 0)';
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
