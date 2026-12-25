// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// Queries in the requests of the demo server: the editor, exports, previews and the history.
import { afterEach, describe, expect, it } from 'vitest';
import { analyzeQuery, type Profile, queryFromFields } from '../src/demo/queries/analysis.ts';
import { QueryError } from '../src/demo/queries/lexer.ts';
import { isAll, parse } from '../src/demo/queries/parser.ts';
import { columnsOf } from '../src/demo/queries/table.ts';
import { DemoServer } from '../src/demo/server.ts';
import type { Completion, Field, ValueType, ViewKind } from '../src/protocol/index.ts';
import { connect, type TestTab } from './connect.ts';
import { cases } from './queries/cases.ts';

/** The longest text of a query. */
const MOST = 256 * 1024;

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
});

function open(server?: DemoServer): TestTab {
  const tab = connect(server);
  tabs.push(tab);
  return tab;
}

/** A field that every second record has. */
const field = (path: string, types: ValueType[], more: Partial<Field> = {}): Field => ({
  ...{ path, inArray: path.includes('[]'), presence: 0.5, top: [] },
  types: types.map((type) => ({ type, share: 1 / types.length })),
  ...more,
});
const profileOf = (...fields: Field[]): Profile => ({ fields, whole: true });

const PROFILE = profileOf(
  field('level', ['string'], {
    top: [
      { value: '"info"', share: 0.75 },
      { value: '"error"', share: 0.25 },
    ],
  }),
  field('user', ['object']),
  field('user.email', ['string']),
  field('user.name', ['null', 'string']),
  field('user_id', ['integer'], { numbers: { min: '1', median: '5', p95: '9', max: '10' } }),
  field('lastUser', ['string', 'integer']),
  field('."user-agent"', ['string']),
  field('items', ['array']),
  field('items[].sku', ['string']),
  field('items[].price', ['number']),
  field('items[].parts', ['array']),
  field('items[].parts[]', ['string']),
  field('ok', ['boolean']),
);

/** Analyses a text at its `|`. */
function analysed(marked: string, profile: Profile | null = PROFILE, kind: ViewKind = 'list') {
  const cursor = marked.indexOf('|');
  return analyzeQuery(marked.replace('|', ''), cursor, kind, false, profile);
}
const offers = (marked: string, profile?: Profile | null, kind?: ViewKind): Completion[] =>
  analysed(marked, profile, kind).completions;
const labels = (marked: string, profile?: Profile | null, kind?: ViewKind): string[] =>
  offers(marked, profile, kind).map(({ label }) => label);
/** The text before the cursor with an offer put in. */
const taken = (text: string, { from, to, insert }: Completion): string =>
  text.slice(0, from) + insert + text.slice(to);

const FUNCTION_LABELS = [
  ...['Number(x)', 'String(x)', 'Object.keys(o)', 'Object.values(o)', 'Object.entries(o)'],
  ...['Object.fromEntries(l)', 'JSON.parse(s)', 'JSON.stringify(x)', 'Array.isArray(x)', 'Math.floor(n)'],
  ...['Math.ceil(n)', 'Math.round(n)', 'Math.trunc(n)', 'Math.abs(n)', 'Math.min(n, …)', 'Math.max(n, …)'],
  'is(x, "kind")',
];
const LIST_LABELS = [
  ...['map(f)', 'filter(f)', 'flatMap(f)', 'some(f)', 'every(f)', 'find(f)', 'reduce(f, start)'],
  ...['includes(x)', 'at(i)', 'slice(from, to)', 'concat(x, …)', 'join(s)'],
];
const TEXT_LABELS = [
  ...['includes(x)', 'at(i)', 'slice(from, to)', 'startsWith(x)', 'endsWith(x)', 'toLowerCase()'],
  ...['toUpperCase()', 'trim()', 'split(s)', 'replaceAll(a, b)', 'padStart(n, s)'],
];
const ALL_LABELS = [...LIST_LABELS, ...TEXT_LABELS.slice(3)];
const RECORD_LABELS = ['level', 'user', 'user_id', 'lastUser', 'user-agent', 'items', 'ok'];

describe('the editor', () => {
  it('an analysis has colours, columns and offers', async () => {
    const tab = open();
    const analyze = (text: string, format?: 'csv') =>
      tab.ask('query.analyze', {
        ...{ file: 1, container: [], text, cursor: text.length, ...(format && { format }) },
      });
    const labelsOf = async (text: string) => (await analyze(text)).completions.map(({ label }) => label);

    const { tokens, ...answer } = await analyze('$.map(r => ({id: r.path, ...{b: 1}}))');
    expect(tokens.slice(0, 9).map(({ type }) => type)).toEqual([
      'meta',
      'dot',
      'func',
      'punct',
      'name',
      'op',
      'punct',
      'punct',
      'field',
    ]);
    expect(answer).toMatchObject({ error: null, columns: ['id', 'b'], whole: false, completions: [] });
    expect((await analyze('$.map(r => ({...r}))')).whole).toBe(true);
    expect(await analyze('$.map(r => x)')).toMatchObject({
      error: { start: 11, end: 12, message: 'Unknown name "x".' },
    });

    // The examples of the reference, 15.2, on the records of the sample.
    expect(await labelsOf('$.')).toEqual(['map(', 'filter(', 'flatMap(']);
    expect(await labelsOf('$.map(r => r.us')).toEqual(['user']);
    expect((await labelsOf('$.map(r => r.items.map(x => x.')).slice(0, 3)).toEqual(['sku', 'qty', 'price']);
    const ofUser = await labelsOf('$.map(r => ({a: r.user})).map(x => x.a.');
    expect(ofUser.toSorted()).toEqual(['email', 'id', 'plan']);
    expect((await labelsOf('$.filter(r => r.level == ')).slice(0, 2)).toEqual(['"info"', '"warn"']);
    expect((await labelsOf('$.map(r => is(r.ts, ')).slice(0, 2)).toEqual(['"string"', '"number"']);

    // Only a table needs columns.
    expect((await analyze('$.map(r => r)')).error).toBeNull();
    expect((await analyze('$.map(r => r)', 'csv')).error).toEqual({
      ...{ start: 2, end: 5, message: 'A table needs a query that ends in {…} with fixed names.' },
    });
    // The members of an object have their names, and no fields in common.
    const orders = { file: 2, container: [], text: '$.map(r => $k', cursor: 13 };
    expect((await tab.ask('query.analyze', orders)).completions.map(({ label }) => label)).toEqual(['$key']);
    const gone = tab.ask('query.analyze', { file: 1, container: ['5'], text: '', cursor: 0 });
    await expect(gone).rejects.toMatchObject({ code: 'container_gone' });
  });

  it('every place has its offers', () => {
    const [query, ...begins] = offers('|');
    expect(query).toMatchObject({ kind: 'query', label: 'Start from the fields', from: 0, to: 0 });
    expect(query?.insert).toBe(queryFromFields(PROFILE));
    expect(begins.map(({ insert, kind }) => [insert, kind])).toEqual([
      ['$.map(r => ', 'method'],
      ['$.filter(r => ', 'method'],
    ]);
    // Without fields there is no whole query, and the dialog can tell.
    for (const profile of [null, profileOf()]) {
      expect(offers('|', profile).filter(({ kind }) => kind === 'query')).toEqual([]);
      expect(offers('|', profile)).toHaveLength(2);
    }
    expect(labels('$|')).toEqual(['$.map(r => ', '$.filter(r => ']);

    // Steps.
    expect(offers('$.fi|')).toEqual([
      { label: 'filter(', insert: 'filter(', kind: 'method', detail: '', from: 2, to: 4 },
    ]);
    expect(labels('$.map(r => r).|')).toEqual(['map(', 'filter(', 'flatMap(']);
    for (const text of ['$ |', '$.map(r => r)|', '$.sort(|', 'r.|', '$..|']) expect(labels(text)).toEqual([]);

    // Behind a dot.
    expect(labels('$.map(r => r.|')).toEqual(RECORD_LABELS);
    expect(offers('$.map(r => r?.lev|')).toEqual([
      { label: 'level', insert: 'level', kind: 'field', detail: 'str · 50%', from: 14, to: 17 },
    ]);
    expect(labels('$.map(r => r.level.|')).toEqual(TEXT_LABELS);
    expect(labels('$.map(r => r.items.|')).toEqual(LIST_LABELS);
    expect(labels('$.map(r => r.user.|')).toEqual(['email', 'name']);
    expect(labels('$.map(r => r.user.name.tr|')).toEqual(['trim()']);
    expect(labels('$.map(r => r.ok.|')).toEqual([]);
    expect(offers('$.map(r => r.level.to|')).toMatchObject([
      { insert: 'toLowerCase()', kind: 'method' },
      { insert: 'toUpperCase()' },
    ]);
    // One that equals the typed part is left out, and later parts of a name count.
    expect(labels('$.map(r => r.user|')).toEqual(['user_id', 'user-agent', 'lastUser']);
    expect(labels('$.map(r => r.USER|')).toEqual(['user', 'user_id', 'user-agent', 'lastUser']);
    expect(labels('$.map(r => r.agent|')).toEqual(['user-agent']);
    expect(labels('$.map(r => r.ser|')).toEqual([]);

    // Between quotes.
    expect(offers('$.map(r => r["user|')).toMatchObject([
      { label: 'user', insert: '"user"]', from: 13, to: 18 },
      ...[{ label: 'user_id' }, { label: 'user-agent', insert: '"user-agent"]' }, { label: 'lastUser' }],
    ]);
    expect(labels("$.map(r => r['|")).toEqual(RECORD_LABELS);

    // Where a value can stand.
    const values = ['r', '$line', '$bytes', ...FUNCTION_LABELS];
    for (const before of ['', '[1, ', 'r.a + ', '!', 'r.a ? 1 : ', '({a: ', '[...', '(', '`a ${', 'r[']) {
      expect(labels(`$.map(r => ${before}|`), before).toEqual(values);
    }
    expect(labels('$.map(r => |', PROFILE, 'object')).toEqual([
      'r',
      '$line',
      '$bytes',
      '$key',
      ...FUNCTION_LABELS,
    ]);
    const inner = '$.map(r => r.items.reduce((sum, r, i) => sum + r.parts.map((x, n) => |';
    expect(
      offers(inner)
        .slice(0, 5)
        .map(({ label, detail, kind }) => [label, detail, kind]),
    ).toEqual([
      ...[
        ['x', 'item', 'field'],
        ['n', 'position', 'field'],
        ['sum', 'result so far', 'field'],
      ],
      ...[
        ['r', 'item', 'field'],
        ['i', 'position', 'field'],
      ],
    ]);
    expect(offers(inner)[5]).toMatchObject({ label: '$line', detail: 'record number', kind: 'record' });
    // A name ends with its function.
    expect(labels('$.map(r => r.items.map(x => x.sku) + |')).toEqual(values);
    expect(labels('$.map(r => r.items.reduce((a, x) => a, |')).toEqual(values);
    expect(offers('$.map(r => nu|')).toEqual([
      { label: 'Number(x)', insert: 'Number(', kind: 'function', detail: '', from: 11, to: 13 },
    ]);
    expect(labels('$.map(r => Object.|')).toEqual(FUNCTION_LABELS.slice(2, 6));
    expect(offers('$.map(r => Math.c|')).toMatchObject([{ label: 'Math.ceil(n)', insert: 'ceil(' }]);
    // Where none can.
    for (const text of ['r |', '({|', '({a|', 'r.a) |', 'r.s.trim(|', 'String(r, |', '/a/.|']) {
      expect(labels(`$.map(r => ${text}`), text).toEqual([]);
    }

    // Behind a comparison.
    expect(offers('$.filter(r => r.level == |').slice(0, 3)).toMatchObject([
      { label: '"info"', insert: '"info"', detail: '75%', kind: 'value', from: 25, to: 25 },
      ...[{ label: '"error"' }, { label: 'r' }],
    ]);
    for (const operator of ['!=', '===', '!==']) {
      expect(labels(`$.filter(r => r.ok && r.level ${operator} |`)[0]).toBe('"info"');
    }
    expect(offers('$.filter(r => r.level == "er|')).toMatchObject([{ insert: '"error"', from: 25, to: 28 }]);
    expect(labels('$.filter(r => r["level"] == \'|')).toEqual(['"info"', '"error"']);
    expect(
      offers('$.filter(r => r.user_id != |')
        .slice(0, 5)
        .map(({ detail }) => detail),
    ).toEqual(['minimum', 'median', 'p95', 'maximum', 'record']);
    for (const text of ['r.level < |', '1 + r.level == |', 'r.level == r.level + |', 'r.none == |']) {
      expect(labels(`$.filter(r => ${text}`), text).toEqual(values);
    }

    // The kinds, and a function.
    expect(labels('$.map(r => is(r.level, |')).toHaveLength(18);
    expect(offers('$.map(r => is(r.level, "da|')).toMatchObject([
      { label: '"date-time"', insert: '"date-time"', kind: 'type', from: 23, to: 26 },
      { label: '"date"' },
    ]);
    expect(labels('$.map(r => is(r.level, int|')).toEqual(['"integer"', '"int"']);
    expect(offers('$.map(|')).toEqual([
      { label: 'x => ', insert: 'x => ', kind: 'query', detail: '', from: 6, to: 6 },
    ]);
    expect(labels('$.map(x => x.items.some(|')).toEqual(['y => ']);
    expect(labels('$.map(x => x.a.map(y => y.a.map(z => z.a.map(|')).toEqual([]);
    for (const text of ['$.map(r => r.items.reduce(|', '$.map((|', '$.map((a, |', '$.map(r.|']) {
      expect(labels(text)).toEqual([]);
    }

    // Nothing inside of what holds no values.
    for (const text of ['/* |', '// r.|', '"r.|', "'|", '`r.|', '`${r}|', '12|', '1.|', '/r|', '"a"|']) {
      expect(labels(`$.map(r => ${text}`), text).toEqual([]);
    }
    expect(labels('$.map(r => // a\n |')).toEqual(values);
    expect(labels('$.map(r => /* a */ r./* b */|')).toEqual(RECORD_LABELS);
  });

  it('only the text before the cursor counts', () => {
    const { completions } = analysed('$.map(r => r.le|vel + "a")');
    expect(completions).toMatchObject([{ label: 'level', from: 13, to: 15 }]);
  });

  it('at most 100 offers', () => {
    const many = profileOf(...Array.from({ length: 10_000 }, (_, at) => field(`f${at}`, ['string'])));
    expect(labels('$.map(r => r.f|', many)).toHaveLength(100);
    expect(labels('$.map(r => r.f999|', many)).toHaveLength(10);
  });

  it('what is known of a value', () => {
    const ofItem = ['sku', 'price', 'parts'];
    const ofUser = ['email', 'name'];
    const found = (text: string) => labels(`$.map(r => ${text}|`);
    for (const method of ['map', 'filter', 'flatMap', 'some', 'every', 'find']) {
      expect(found(`r.items.${method}(x => x.`)).toEqual(ofItem);
    }
    expect(found('r.items.reduce((sum, x) => sum + x.')).toEqual(ofItem);
    expect(found('r.items.map((x, i) => x.parts.map(p => p.')).toEqual(TEXT_LABELS);
    for (const text of [
      'find(x => x.sku == "a")',
      'at(0)',
      'slice(1).at(-1)',
      'concat([1]).find(x => true)',
    ]) {
      expect(found(`r.items.${text}.`)).toEqual(ofItem);
    }
    expect(found('r.items.filter(x => x.price > 1).slice(0, 2).map(y => y.')).toEqual(ofItem);
    expect(found('r.items.filter(x => true).')).toEqual(LIST_LABELS);
    expect(found('(r.user)["email"].')).toEqual(TEXT_LABELS);
    expect(found('r?.["user"].')).toEqual(ofUser);
    // Objects that the query makes.
    expect(found('({a: r.user, "b c": 1}).a.')).toEqual(ofUser);
    expect(found('r.items.map(x => ({of: x, r})).map(y => y.')).toEqual(['of', 'r']);
    expect(found('r.items.map(x => ({of: x, r})).map(y => y.of.')).toEqual(ofItem);
    expect(found('({...r.user, a: r.items, b: r.items ?? []}).')).toEqual(['email', 'name', 'a', 'b']);
    expect(found('({b: r.items ?? []}).b.')).toEqual(ALL_LABELS);
    // Steps.
    expect(labels('$.filter(r => r.ok).map(x => x.|')).toEqual(RECORD_LABELS);
    expect(labels('$.map(r => ({a: r.user})).filter(x => x.a).map(x => x.a.|')).toEqual(ofUser);
    expect(labels('$.map(r => ({a: r.user})).map(x => x.|')).toEqual(['a']);
    // Of anything else nothing is known: all methods, and no member.
    for (const text of ['r.items[0]', 'r.none', '(r.a ? r.user : r.user)', '[r.user]', '"a"', 'Number(r)']) {
      expect(found(`${text}.`), text).toEqual(ALL_LABELS);
    }
    expect(found('r.level.at(0).')).toEqual(ALL_LABELS);
    expect(labels('$.map(r => r.|', null)).toEqual(ALL_LABELS);
    expect(labels('$.map(r => r.user).map(x => x.|')).toEqual(ALL_LABELS);
    expect(labels('$.flatMap(r => r.items).map(x => x.|')).toEqual(ALL_LABELS);
  });

  it('an offer can be taken', () => {
    const texts = [
      '$.map(r => ({a: r.user.email, b: r.items.map((x, i) => x.sku + r["user-agent"].slice(0, i))}))',
      '$.filter(r => r.level == "error" && is(r.level, "date") || !r.ok).map(r => `a ${r.user_id} b`)',
      '$.flatMap(r => r.items.filter(i => i.price > 1)).map(o => Object.keys(o).at(0) ?? Math.max(1, 2))',
      '$.map(r => [...r.items, r.level != "a", r.ok ? $line : r.user]) // end',
    ];
    let count = 0;
    for (const text of texts) {
      for (let cut = 0; cut <= text.length; cut++) {
        const before = text.slice(0, cut);
        for (const offer of offers(`${before}|`)) {
          const made = taken(before, offer);
          const error = analyzeQuery(made, 0, 'list', false, null).error;
          // What is still missing is told at the end; a whole name that comes to be one is not.
          const isNew = error !== null && error.end < made.trimEnd().length;
          expect(isNew ? [before, offer.insert, error] : null).toBeNull();
          count += 1;
        }
      }
    }
    expect(count).toBeGreaterThan(1_000);
    // A name that is no word takes the place of the dot.
    const [offer] = offers('$.map(r => r?.agent|') as [Completion];
    expect(taken('$.map(r => r?.agent', offer)).toBe('$.map(r => r["user-agent"]');
  });

  it('a query from the fields', () => {
    const texts = (count: number) => Array.from({ length: count }, (_, at) => field(`f${at}`, ['string']));
    const made = (...paths: string[]) =>
      queryFromFields(profileOf(...paths.map((path) => field(path, ['null']))));
    const columns = (query: string) => columnsOf(parse(query)).map(({ name }) => name);
    expect(made('id')).toBe('$.map(r => ({id: r.id}))');
    expect(made('id', 'user', 'user.id', '."user-agent"', 'items[].price')).toBe(
      '$.map(r => ({id: r.id, user: r.user, "user-agent": r["user-agent"]}))',
    );
    expect(made('a', '.and', '__proto__', 'é1')).toBe(
      '$.map(r => ({\n  a: r.a,\n  and: r.and,\n  __proto__: r.__proto__,\n  é1: r.é1\n}))',
    );
    // As a file can have them: they are read again as they were.
    for (const name of ['say "a"\n\\', 'a.b', '', '[]', '${x}`', "'", '😀', '\u2028\u0000', '1']) {
      expect(columns(made(`.${JSON.stringify(name)}`))).toEqual([name]);
    }
    expect(columns(queryFromFields(profileOf(...texts(1_000))))).toHaveLength(1_000);

    const refusal = (fields: Field[]) => {
      try {
        return queryFromFields(profileOf(...fields));
      } catch (error) {
        if (!(error instanceof QueryError)) throw error;
        expect(error).toMatchObject({ code: 'query', span: undefined });
        return error.message;
      }
    };
    const unknown =
      'The fields of these records are not known. Write a query that ends in {…} with fixed names.';
    expect(refusal([])).toBe(unknown);
    expect(refusal([field('[].id', ['string'])])).toBe(unknown);
    expect(refusal(texts(1_001))).toBe(
      'These records have more than 1,000 fields. Write a query with those that you want.',
    );
    const long = Array.from({ length: 1_000 }, (_, at) => field(`${'n'.repeat(200)}${at}`, ['string']));
    expect(refusal(long)).toBe(
      'The names of these fields are too long for one query. Write a query with those that you want.',
    );
  });

  it('whole records', () => {
    const isWhole = (body: string, before = '') =>
      analyzeQuery(`$${before}.map(r => (${body}))`, 0, 'list', false, null).whole;
    const whole = [
      ...['{...r}', '[...r]', 'r + 1', '1 + r', 'r == 1', '"a" in r', 'r[r.a]', 'r[-1]', 'r.map(x => x)'],
      ...['Object.keys(r)', 'is(r, "object")', '/a/.test(r)', 'r.l.includes(r)', '`${r}`', '[{a: r[r.b]}]'],
      ...['[1].reduce((a, x) => a, r)', 'r.l.map(x => [...r])', 'r.at(0)', 'r.reduce((a, b) => a)'],
      ...['!(r > 1)', '-(r * 1)', 'r.a ? 1 : `${r}`', 'r.l[r + 1]', 'r.a ?? (r == 2)'],
    ];
    const others = [
      ...['r', '{all: r}', '[r]', 'r.a', 'r ?? 1', '!r', '-r', 'r ? r : 1', 'r["a"]', 'r[`a`]', 'r[0]'],
      ...['{...r.a}', 'r.l.map(r => [...r])', '[r].map(x => ({...x}))', 'r.a + r.b', '$line + 1'],
    ];
    for (const body of whole) {
      expect(isWhole(body), body).toBe(true);
      expect(isWhole(body, '.filter(r => r.a == 1)'), body).toBe(true);
      expect(isWhole(body, '.map(r => r.a)'), body).toBe(false);
    }
    for (const body of others) expect(isWhole(body), body).toBe(false);
    expect(analyzeQuery('$.filter(r => r == 1).map(r => 1)', 0, 'list', false, null).whole).toBe(true);
  });

  it('the error is that of the reader', () => {
    const expected = (query: string, isTable: boolean) => {
      if (isAll(query)) return null;
      try {
        const steps = parse(query);
        if (isTable) columnsOf(steps);
        return null;
      } catch (error) {
        const { message, span = { start: 0, end: 0 } } = error as QueryError;
        return { ...span, message };
      }
    };
    const without = cases.filter(({ error }) => error && error.start === undefined);
    expect(without.length).toBeGreaterThan(0);
    for (const { query } of cases) {
      for (const isTable of [false, true]) {
        const { error, columns } = analyzeQuery(query, 0, 'list', isTable, null);
        expect(error).toEqual(expected(query, isTable));
        if (isTable && !isAll(query)) expect(columns === undefined).toBe(error !== null);
      }
    }
    for (const text of ['', '  ', '$', '// all\n $']) {
      expect(analyzeQuery(text, 0, 'list', true, PROFILE)).toMatchObject({ error: null, whole: false });
    }
  });

  it('a text that is being typed is analysed', () => {
    for (const [at, { query }] of cases.entries()) {
      if (query.length > 1_000) continue;
      const cut = (at * 7) % (query.length + 1);
      const { tokens, completions } = analyzeQuery(query.slice(0, cut), cut, 'list', false, PROFILE);
      let end = 0;
      for (const token of tokens) {
        expect(token.start).toBeGreaterThanOrEqual(end);
        expect(token.end).toBeGreaterThan(token.start);
        end = token.end;
      }
      for (const { from, to } of completions) expect(from <= to && to === cut).toBe(true);
    }
    expect(analyzeQuery(' '.repeat(MOST + 1), 0, 'list', false, PROFILE)).toEqual({
      ...{ tokens: [], completions: [], whole: false },
      error: { start: 0, end: 0, message: 'This query is too long' },
    });
  });

  it.each([
    ['(', []],
    ['{a:', []],
    ['.a', ['at(i)', 'replaceAll(a, b)']],
    ['+r.a', ['user-agent']],
    ['r.l.map(x=>', []],
  ])('a long text of `%s` is analysed', (link, offered) => {
    const start = '$.map(r => r';
    const text = start + link.repeat((MOST - start.length) / link.length);
    const { tokens, completions } = analyzeQuery(text, text.length, 'list', false, PROFILE);
    expect(tokens.length).toBeGreaterThan(50_000);
    expect(completions.map(({ label }) => label)).toEqual(offered);
  });

  it('names are offered up to the deepest place', () => {
    const inside = (levels: number) => labels(`$.map(r => ${'['.repeat(levels)}|`);
    expect(inside(199)[0]).toBe('r');
    expect(inside(250)).toEqual([]);
  });

  it('a newer analysis ends the older one', async () => {
    const tab = open(new DemoServer({ delay: () => 20 }));
    const fields = { file: 1, container: [], cursor: 0 };
    const older = expect(tab.ask('query.analyze', { ...fields, text: '$' })).rejects.toMatchObject({
      code: 'cancelled',
    });
    const [filter, newer] = await Promise.all([
      tab.ask('analyze', { ...fields, text: 'a == 1' }),
      tab.ask('query.analyze', { ...fields, text: '$.map' }),
    ]);
    await older;
    expect([filter.tokens.length, newer.tokens.length]).toEqual([3, 3]);
  });
});
