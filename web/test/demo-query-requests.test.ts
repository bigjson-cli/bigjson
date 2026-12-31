// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// Queries in the requests of the demo server: the editor, exports, previews and the history.
import { afterEach, describe, expect, it } from 'vitest';
import { SAMPLE_FILES, type SampleFile, type SampleMember, type SampleRecord } from '../src/demo/data.ts';
import { compile } from '../src/demo/evaluate.ts';
import { analyzeQuery, type Profile, queryFromFields } from '../src/demo/queries/analysis.ts';
import { QueryError } from '../src/demo/queries/lexer.ts';
import { isAll, parse } from '../src/demo/queries/parser.ts';
import { type ExportSettings, write } from '../src/demo/queries/run.ts';
import { columnsOf } from '../src/demo/queries/table.ts';
import { complete, cut, EACH, type Inside, readCondition, type Step, tokenize } from '../src/demo/query.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { pathText } from '../src/paths.ts';
import type { Completion, ContainerPath, Field, ValueType, ViewKind } from '../src/protocol/index.ts';
import * as exportDialog from '../src/texts/export_dialog.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as filters from '../src/texts/filters.ts';
import * as queries from '../src/texts/queries.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { cases } from './queries/cases.ts';
import { fileOf } from './view.ts';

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
  ...['map(f)', 'filter(condition)', 'flatMap(f)', 'some(condition)', 'every(condition)', 'find(condition)'],
  'reduce(f, start)',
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
      error: { start: 11, end: 12, message: queries.unknownName('x') },
    });

    // The examples of the reference, 15.2, on the records of the sample.
    expect(await labelsOf('$.')).toEqual(['map(', 'filter(', 'flatMap(']);
    expect(await labelsOf('$.map(r => r.us')).toEqual(['user']);
    expect((await labelsOf('$.map(r => r.items.map(x => x.')).slice(0, 3)).toEqual(['sku', 'qty', 'price']);
    const ofUser = await labelsOf('$.map(r => ({a: r.user})).map(x => x.a.');
    expect(ofUser.toSorted()).toEqual(['email', 'id', 'plan']);
    expect((await labelsOf('$.map(r => r.level == ')).slice(0, 2)).toEqual(['"info"', '"warn"']);
    expect((await labelsOf('$.map(r => is(r.ts, ')).slice(0, 2)).toEqual(['"string"', '"number"']);

    // Only a table needs columns.
    expect((await analyze('$.map(r => r)')).error).toBeNull();
    expect((await analyze('$.map(r => r)', 'csv')).error).toEqual({
      ...{ start: 2, end: 5, message: queries.tableNeedsObject },
    });
    // The members of an object have their names, and the fields of those that are objects.
    const orders = { file: 2, container: [], text: '$.map(r => $k', cursor: 13 };
    expect((await tab.ask('query.analyze', orders)).completions.map(({ label }) => label)).toEqual(['$key']);
    const { completions } = await tab.ask('query.analyze', {
      ...orders,
      text: '$.map(r => r.so',
      cursor: 15,
    });
    expect(completions.map(({ label }) => label)).toEqual(['source']);
    const gone = tab.ask('query.analyze', { file: 1, container: ['5'], text: '', cursor: 0 });
    await expect(gone).rejects.toMatchObject({ code: 'container_gone' });
  });

  it('every place has its offers', () => {
    const [query, ...begins] = offers('|');
    expect(query).toMatchObject({ kind: 'query', label: queries.startFromFields, from: 0, to: 0 });
    expect(query?.insert).toBe(queryFromFields(PROFILE));
    expect(begins.map(({ insert, kind }) => [insert, kind])).toEqual([
      ['$.map(r => ', 'query'],
      ['$.filter(', 'query'],
    ]);
    // Without fields there is no whole query, and the dialog can tell.
    for (const profile of [null, profileOf()]) {
      expect(labels('|', profile)).not.toContain(queries.startFromFields);
      expect(offers('|', profile)).toHaveLength(2);
    }
    expect(labels('$|')).toEqual(['$.map(r => ', '$.filter(']);

    // Steps.
    expect(offers('$.fi|')).toEqual([
      { label: 'filter(', insert: 'filter(', kind: 'method', detail: '', from: 2, to: 4 },
    ]);
    expect(labels('$.map(r => r).|')).toEqual(['map(', 'filter(', 'flatMap(']);
    for (const text of ['$ |', '$.map(r => r)|', '$.sort(|', 'r.|', '$..|']) expect(labels(text)).toEqual([]);

    // Behind a dot.
    expect(labels('$.map(r => r.|')).toEqual(RECORD_LABELS);
    expect(offers('$.map(r => r?.lev|')).toEqual([
      {
        label: 'level',
        insert: 'level',
        kind: 'field',
        detail: `${filters.typeStr} · 50%`,
        from: 14,
        to: 17,
      },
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
      { label: 'user_id', insert: 'user_id"]', from: 14, to: 18 },
      ...[{ label: 'user-agent', insert: 'user-agent"]' }, { label: 'lastUser' }],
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
        ['x', queries.nameItem, 'field'],
        ['n', queries.namePosition, 'field'],
        ['sum', queries.nameResult, 'field'],
      ],
      ...[
        ['r', queries.nameItem, 'field'],
        ['i', queries.namePosition, 'field'],
      ],
    ]);
    expect(offers(inner)[5]).toMatchObject({
      label: '$line',
      detail: filterBar.recordNumber,
      kind: 'record',
    });
    // A name ends with its function.
    expect(labels('$.map(r => r.items.map(x => x.sku) + |')).toEqual(values);
    expect(labels('$.map(r => r.items.reduce((a, x) => a, |')).toEqual(values);
    expect(offers('$.map(r => nu|')).toEqual([
      { label: 'Number(x)', insert: 'Number(', kind: 'function', detail: '', from: 11, to: 13 },
    ]);
    expect(labels('$.map(r => Object.|')).toEqual(FUNCTION_LABELS.slice(2, 6));
    expect(offers('$.map(r => Math.c|')).toMatchObject([{ label: 'Math.ceil(n)', insert: 'ceil(' }]);
    // Where none can.
    for (const text of ['r |', '({|', '({a|', 'r.a) |', 'r.s.trim(|', 'String(r, |']) {
      expect(labels(`$.map(r => ${text}`), text).toEqual([]);
    }

    // Behind a comparison.
    expect(offers('$.map(r => r.level == |').slice(0, 3)).toMatchObject([
      { label: '"info"', insert: '"info"', detail: '75%', kind: 'value', from: 22, to: 22 },
      ...[{ label: '"error"' }, { label: 'r' }],
    ]);
    for (const operator of ['!=', '===', '!==']) {
      expect(labels(`$.map(r => r.ok && r.level ${operator} |`)[0]).toBe('"info"');
    }
    expect(offers('$.map(r => r.level == "er|')).toMatchObject([{ insert: 'error"', from: 23, to: 25 }]);
    expect(labels('$.map(r => r["level"] == \'|')).toEqual(['"info"', '"error"']);
    expect(
      offers('$.map(r => r.user_id != |')
        .slice(0, 5)
        .map(({ detail }) => detail),
    ).toEqual([filters.minimum, filters.median, filters.p95, filters.maximum, queries.nameRecord]);
    for (const text of ['r.level < |', '1 + r.level == |', 'r.level == r.level + |', 'r.none == |']) {
      expect(labels(`$.map(r => ${text}`), text).toEqual(values);
    }

    // The kinds, and a function.
    expect(labels('$.map(r => is(r.level, |')).toHaveLength(18);
    expect(offers('$.map(r => is(r.level, "da|')).toMatchObject([
      { label: '"date-time"', insert: 'date-time"', kind: 'type', from: 24, to: 26 },
      { label: '"date"' },
    ]);
    expect(labels('$.map(r => is(r.level, int|')).toEqual(['"integer"', '"int"']);
    expect(offers('$.map(|')).toEqual([
      { label: 'x => ', insert: 'x => ', kind: 'query', detail: '', from: 6, to: 6 },
    ]);
    expect(labels('$.map(x => x.items.flatMap(|')).toEqual(['y => ']);
    expect(labels('$.map(x => x.a.map(y => y.a.map(z => z.a.map(|')).toEqual([]);
    for (const text of ['$.map((|', '$.map((a, |', '$.map(r.|']) {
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
    // Inside of a character it is the text before that one.
    const half = analyzeQuery('$.map(r => r.𝒳)', 14, 'list', false, profileOf(field('a', ['null'])));
    expect(half.completions[0]).toMatchObject({ label: 'a', from: 13, to: 13 });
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
    for (const method of ['map', 'flatMap']) {
      expect(found(`r.items.${method}(x => x.`)).toEqual(ofItem);
    }
    expect(found('r.items.reduce((sum, x) => sum + x.')).toEqual(ofItem);
    expect(found('r.items.map((x, i) => x.parts.map(p => p.')).toEqual(TEXT_LABELS);
    for (const text of ['find(sku == "a")', 'at(0)', 'slice(1).at(-1)', 'concat([1]).find(true)']) {
      expect(found(`r.items.${text}.`)).toEqual(ofItem);
    }
    expect(found('r.items.filter(price > 1).slice(0, 2).map(y => y.')).toEqual(ofItem);
    expect(found('r.items.filter(true).')).toEqual(LIST_LABELS);
    expect(found('(r.user)["email"].')).toEqual(TEXT_LABELS);
    expect(found('r?.["user"].')).toEqual(ofUser);
    // Objects that the query makes.
    expect(found('({a: r.user, "b c": 1}).a.')).toEqual(ofUser);
    expect(found('r.items.map(x => ({of: x, r})).map(y => y.')).toEqual(['of', 'r']);
    expect(found('r.items.map(x => ({of: x, r})).map(y => y.of.')).toEqual(ofItem);
    expect(found('({...r.user, a: r.items, b: r.items ?? []}).')).toEqual(['email', 'name', 'a', 'b']);
    expect(found('({b: r.items ?? []}).b.')).toEqual(ALL_LABELS);
    // Steps.
    expect(labels('$.filter(ok).map(x => x.|')).toEqual(RECORD_LABELS);
    expect(labels('$.map(r => ({a: r.user})).filter(a).map(x => x.a.|')).toEqual(ofUser);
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
      '$.filter(level == "error").map(r => r.level == "error" && is(r.level, "date") || !r.ok ? 1 : `a ${r.user_id} b`)',
      '$.flatMap(r => r.items.filter(price > 1)).map(o => Object.keys(o).at(0) ?? Math.max(1, 2))',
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
    expect(taken('$.map(r => r?.agent', offer)).toBe('$.map(r => r?.["user-agent"]');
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
    const unknown = queries.fieldsUnknown;
    expect(refusal([])).toBe(unknown);
    expect(refusal([field('.[].id', ['string'])])).toBe(unknown);
    expect(refusal(texts(1_001))).toBe(queries.tooManyFields);
    const long = Array.from({ length: 1_000 }, (_, at) => field(`${'n'.repeat(200)}${at}`, ['string']));
    expect(refusal(long)).toBe(queries.fieldNamesTooLong);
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
      expect(isWhole(body, '.filter(a == 1)'), body).toBe(true);
      expect(isWhole(body, '.map(r => r.a)'), body).toBe(false);
    }
    for (const body of others) expect(isWhole(body), body).toBe(false);
    // The condition of a step is tested on the text of the record, and that of a method only looks at
    // all of it when the name stands alone.
    const isWholeText = (text: string) => analyzeQuery(text, 0, 'list', false, null).whole;
    for (const text of ['$.filter(. == 1)', '$.filter($record == 1 and "a" and $raw contains "b")']) {
      expect(isWholeText(`${text}.map(r => 1)`), text).toBe(false);
    }
    for (const [condition, expected] of [
      ['. == r', true],
      ['any(., . == r)', true],
      ['price > r.limit', false],
      ['r[0] == 1', false],
      ['.r == 1', false],
      ['. == $record or "a"', false],
    ] as const) {
      expect(isWhole(`r.l.filter(${condition})`), condition).toBe(expected);
      expect(isWhole(`r.l.map(x => x.m.some(${condition}))`), condition).toBe(expected);
      expect(isWhole(`r.l.filter(${condition})`, '.map(r => r.a)'), condition).toBe(false);
      // The inner name is that of an item.
      expect(isWhole(`r.l.map(r => r.m.some(${condition}))`), condition).toBe(false);
    }
    // Not when there is an error.
    expect(analyzeQuery('$.map(r => [...r])', 0, 'list', false, null).whole).toBe(true);
    expect(analyzeQuery('$.map(r => [...r])', 0, 'list', true, null).whole).toBe(false);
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
      error: { start: 0, end: 0, message: queries.tooLong },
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

  it.each([
    ['$.map(r => r.a', '+1', ')'],
    ['$.map(r => 1', '==1&&1', ')'],
    ['$.map(r => Math.max(1', ',1', '))'],
    ['$.map(r => r.a.concat(1', ',1', '))'],
    ['$.map(r => [1', ',1', '])'],
    ['$.map(r => `', '${1}', '`)'],
    ['$.map(r => ({a:1', ',a', '})).filter(a)'],
    ['$.map(a => ({a', ',a', '}))'],
  ])('many parts as in `%s%s` are analysed', (start, part, end) => {
    const text = start + part.repeat(Math.floor((MOST - start.length - end.length) / part.length)) + end;
    const { error, whole, tokens } = analyzeQuery(text, text.length, 'list', false, PROFILE);
    // Only the names that hold nowhere are wrong.
    expect(error?.message ?? '').toBe(start.includes('({a:1') ? queries.unknownName('a') : '');
    expect(whole).toBe(false);
    expect(tokens.length).toBeGreaterThan(100_000);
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

// ------------------------------------------------------------- as in the program

const TOP_LABELS = 'id ts level user user-agent latency_ms code items tags ok mixed'.split(' ');
const STARTS = [queries.startFromFields, '$.map(r => ', '$.filter('];
const STEPS = ['map(', 'filter(', 'flatMap('];
const LEVELS = ['"info"', '"error"', JSON.stringify('a"\'\\\n')];
const ITEM_LABELS = ['sku', 'qty', 'parts'];
const KIND_LABELS = (
  'string number integer boolean null array object email uuid date-time date ipv4 url json int numeric ' +
  'empty unique'
)
  .split(' ')
  .map((kind) => `"${kind}"`);
/** The names, and then what can stand behind them wherever a value can. */
const valuesWith = (names: string[]) => [...names, '$line', '$bytes', ...FUNCTION_LABELS];

/** The profile, and below it the tables, of `tests/queries_analysis.rs` in the core. */
const RECORDS: Profile = {
  whole: false,
  fields: [
    field('id', ['integer'], { presence: 1 }),
    field('ts', ['string'], { presence: 1 }),
    field('level', ['string'], {
      presence: 1,
      top: LEVELS.map((value, at) => ({ value, share: [0.914, 0.031, 0.01][at] ?? 0 })),
    }),
    field('user', ['object']),
    field('user.id', ['string']),
    field('user.name', ['string', 'null'], { presence: 0.4 }),
    field('."user-agent"', ['string']),
    field('latency_ms', ['integer', 'string', 'null'], {
      presence: 0.9996,
      numbers: { min: '-3', median: '40', p95: '800', max: '9e999' },
    }),
    field('code', ['integer'], {
      top: ['-5', 'null', '1e999', 'true', '"low"'].map((value) => ({ value, share: 0.1 })),
    }),
    field('items', ['array']),
    field('items[].sku', ['string']),
    field('items[].qty', ['integer']),
    field('items[].parts', ['array']),
    field('items[].parts[].size', ['number']),
    field('tags', ['array']),
    field('tags[]', ['string'], { top: [{ value: '"beta"', share: 1 }] }),
    field('ok', ['boolean']),
    field('mixed', ['array', 'string']),
  ],
};
const offersOf = (text: string, profile: Profile | null = RECORDS, kind: ViewKind = 'list') =>
  analyzeQuery(text, text.length, kind, false, profile).completions;
const labelsOf = (text: string) => offersOf(text).map(({ label }) => label);

const PLACES: [string, string[]][] = [
  ['', STARTS],
  [' \n// a\n', STARTS],
  ['$', STARTS.slice(1)],
  ['$.', STEPS],
  ['$ // a\n .', STEPS],
  ['$.map(r => r.id).', STEPS],
  ['$.map(r => r.id).filter((.)).fl', ['flatMap(']],
  ['$.map(r => r.', TOP_LABELS],
  ['$.map(r => r?.', TOP_LABELS],
  ['$.map(r => r.user.', ['id', 'name']],
  ['$.map(r => r.ts.', TEXT_LABELS],
  ['$.map(r => r.tags.', LIST_LABELS],
  ['$.map(r => r.mixed.', ALL_LABELS],
  ['$.map(r => r.id.', []],
  ['$.map(r => r.none.', ALL_LABELS],
  ['$.map(r => r["', TOP_LABELS],
  ["$.map(r => r.user?.['", ['id', 'name']],
  ['$.map(r => r.id["', []],
  ['$.map(r => ', valuesWith(['r'])],
  ['$.map(r => r.items.map((i, at) => ', valuesWith(['i', 'at', 'r'])],
  ['$.map(r => r.items.reduce((sum, i, at) => sum + ', valuesWith(['sum', 'i', 'at', 'r'])],
  ['$.map(r => r.items.map(r => ', valuesWith(['r'])],
  ['$.map(r => r.items.map(i => i.qty).at(', valuesWith(['r'])],
  ['$.map(r => r.items.reduce((a, i) => a, ', valuesWith(['r'])],
  ['$.map(r => ({a: r.id, b: ', valuesWith(['r'])],
  ['$.map(r => ({...', valuesWith(['r'])],
  ['$.map(r => [r.id, ', valuesWith(['r'])],
  ['$.map(r => [...', valuesWith(['r'])],
  ['$.map(r => `a ${', valuesWith(['r'])],
  ['$.map(r => [`${(r.a} b`, ', valuesWith(['r'])],
  ['$.map(r => r.ok ? ', valuesWith(['r'])],
  ['$.map(r => r.ok ? 1 : ', valuesWith(['r'])],
  ['$.map(r => (', valuesWith(['r'])],
  ['$.map(r => !', valuesWith(['r'])],
  ['$.map(r => "a" in ', valuesWith(['r'])],
  ['$.map(r => r.items[', valuesWith(['r'])],
  ['$.map(r => Math.max(r.id, ', valuesWith(['r'])],
  ['$.map(r => /a/.test(', valuesWith(['r'])],
  ['$.map(r => is(', valuesWith(['r'])],
  ['$.map(r => r.ts.slice(1, ', valuesWith(['r'])],
  ['$.map(r => r.level == ', [...LEVELS, ...valuesWith(['r'])]],
  ['$.map(r => r.ok && r["level"] !== ', [...LEVELS, ...valuesWith(['r'])]],
  ['$.map(r => r.tags.map(t => t != ', ['"beta"', ...valuesWith(['t', 'r'])]],
  ['$.map(r => r.code == ', ['-5', 'null', 'true', '"low"', ...valuesWith(['r'])]],
  ['$.map(r => r.latency_ms == ', ['-3', '40', '800', ...valuesWith(['r'])]],
  ['$.map(r => r.latency_ms == "', []],
  ['$.map(r => r.level == "', LEVELS],
  ['$.map(r => r.code == "', ['"low"']],
  ['$.map(r => 1 + r.code == ', valuesWith(['r'])],
  ['$.map(r => !r.code == ', valuesWith(['r'])],
  ['$.map(r => r.level > ', valuesWith(['r'])],
  ['$.map(r => r.user == ', valuesWith(['r'])],
  ['$.map(r => is(r.ts, ', KIND_LABELS],
  ['$.map(r => is([r.ts, 1], "', KIND_LABELS],
  ['$.map(', ['x => ']],
  ['$.map(r => r).flatMap(', ['x => ']],
  ['$.map(r => r.items.map(', ['x => ']],
  ['$.map(x => x.items.map(', ['y => ']],
  ['$.map(x => x.items.map(y => y.parts.map(', ['z => ']],
  ['$.map(x => x.items.map(y => y.parts.map(z => z.a.map(', []],
  ['$.map(y => y.items.reduce(', ['(x, z) => ']],
  ['$.map(r => Object.', FUNCTION_LABELS.slice(2, 6)],
  ['$.map(r => Math.m', ['Math.min(n, …)', 'Math.max(n, …)']],
  ['$.map(r => /a/i.', ['test(s)']],
];
const NOWHERE = [
  '// a',
  '$.map(r => r.a // r.',
  '$.map(r => /* r.',
  '$.map(r => "us',
  '$.map(r => ({"us',
  '$.map(r => 12',
  '$.map(r => 1a',
  '$.map(r => /us',
  '$.map(r => /us/i',
  '$.map(r => `us',
  '$.map(r => `${r.id} us',
  '$.map(r => `${r.id}',
  '$.map(r => `\\q us',
  '$.map(r => r.level == "info"',
  '$.map(r => r ',
  '$.map(r => r.items[0]',
  '$.map(r => (r.a) ',
  '$.map((',
  '$.map(r => r.items.map((',
  '$.map(r => r.items.map((i, ',
  '$.map(r => {',
  '$.map(r => ({',
  '$.map(r => ({a: 1, ',
  '$.map(r => r.items.map(i => i, ',
  '$.map(r => r.ts.trim(',
  '$.map(r => r.ts.at(1, ',
  '$.map(r => is(r.ts, "int", ',
  '$.map(r => (r, ',
  '$.map(r => r.a[0, ',
  '$.map(r => Math.floor(...',
  '$.map(r => r.a, ',
  '$ + ',
  'Math.max(',
  'r.',
  '[',
  '"',
  '$?.',
  '$.sort(',
  '$.map(r => is.',
  '$.map(r => Math?.',
  '$.map(r => $.',
  '$.map(r => r.a = ',
  '$.map(r => typeof ',
  '$.map(r => # ',
  '$.map(r => + .',
];
const KNOWN_VALUES: [string, string[]][] = [
  ['$.filter(ok).filter(ok).map(x => x.', TOP_LABELS],
  ['$.map(r => r).map(x => x.', ALL_LABELS],
  ['$.flatMap(r => r.items).map(x => x.', ALL_LABELS],
  ['$.map(r => ({a: r.user})).filter(a).map(x => x.', ['a']],
  ['$.map(r => ((({a: r.user})))).map(x => (x).a.', ['id', 'name']],
  ['$.map(r => ({u: r.id, r, \'u\': r.user, "b c": 1})).map(x => x.', ['u', 'r', 'b c']],
  ['$.map(r => ({u: r.id, r, \'u\': r.user, "b c": 1})).map(x => x.u.', ['id', 'name']],
  ['$.map(r => ({r})).map(x => x.r.user.', ['id', 'name']],
  ['$.map(r => ({...r.user, id: r.user, ...1})).map(x => x.', ['id', 'name']],
  ['$.map(r => ({...r.user, id: r.user})).map(x => x.id.', ['id', 'name']],
  ['$.map(r => ({a: {b: r.user}})).map(x => x.a.b.', ['id', 'name']],
  ['$.map(r => ({a: r.id + r.user})).map(x => x.a.', ALL_LABELS],
  ['$.map(r => ({a: r.ok ? r.user : r.user})).map(x => x.a.', ALL_LABELS],
  ['$.map(r => ({a: `${r.a}`, b: r.user})).map(x => x.b.', ['id', 'name']],
  ['$.map(r => r.items.map((x, i) => x.', ITEM_LABELS],
  ['$.map(r => r.items.map((x, i) => i.', ALL_LABELS],
  ['$.map(r => r.items.map(i => i.parts.map(p => p.', ['size']],
  ['$.map(r => r.items.reduce((sum, i) => i.', ITEM_LABELS],
  ['$.map(r => r.items.reduce((sum, i) => sum.', ALL_LABELS],
  ['$.map(r => r.items.find(ok).', ITEM_LABELS],
  ['$.map(r => r.items.at(-1).', ITEM_LABELS],
  ['$.map(r => r.items.slice(1, 2).concat(r.tags).at(0).', ITEM_LABELS],
  ['$.map(r => r.items.map(i => ({n: i.parts})).find(n).', ['n']],
  ['$.map(r => r.items.map(i => ({n: i.parts})).find(n).n.at(0).', ['size']],
  ['$.map(r => r.tags.at(0).', TEXT_LABELS],
  ['$.map(r => r.ts.slice(1).', TEXT_LABELS],
  ['$.map(r => r.items.filter(ok).', LIST_LABELS],
  ['$.map(r => r.items.map(r => r.', ITEM_LABELS],
  ['$.map(r => r.items.map(r => r.sku).at(r.', TOP_LABELS],
  ['$.map(r => r["user"].', ['id', 'name']],
  ['$.map(r => r[`user`].', ['id', 'name']],
  ['$.map(r => r?.["items"].at(0).', ITEM_LABELS],
  ['$.map(r => r[r.user].', ALL_LABELS],
  ['$.map(r => r.items[0].', ALL_LABELS],
  ['$.map(r => (r.user).', ['id', 'name']],
  ['$.map(r => (r.id, r.user).', ALL_LABELS],
  ['$.map(r => String(r.user).', ALL_LABELS],
  ['$.map(r => "a".', ALL_LABELS],
  ['$.map(r => 1 .', ALL_LABELS],
  ['$.map(r => `${r.user}`.', ALL_LABELS],
  ['$.map(r => [r.user].', ALL_LABELS],
  ['$.map(r => r /* a. */ . /* b */ user // c.\n .', ['id', 'name']],
  ['$.map(r => r.items.map(i => `${i.', ITEM_LABELS],
];
const PUT_IN: [string, string][] = [
  ['$', '$.map(r => '],
  ['$.ma', '$.map('],
  ['$.map(r => r.US', '$.map(r => r.user'],
  ['$.map(r => r["user', '$.map(r => r["user-agent"]'],
  ["$.map(r => r['us", "$.map(r => r['user']"],
  ['$.map(r => r.ts.tr', '$.map(r => r.ts.trim()'],
  ['$.map(r => r.ts.sl', '$.map(r => r.ts.slice('],
  ['$.map(r => Math.fl', '$.map(r => Math.floor('],
  ['$.map(r => math.fl', '$.map(r => math.flatMap('],
  ['$.map(r => ma', '$.map(r => Math.floor('],
  ['$.map(r => $b', '$.map(r => $bytes'],
  ['$.map(rec => 1 + re', '$.map(rec => 1 + rec'],
  ['$.map(r => r.level == er', '$.map(r => r.level == "error"'],
  ['$.map(r => r.level == "er', '$.map(r => r.level == "error"'],
  ["$.map(r => r.level == 'a", String.raw`$.map(r => r.level == 'a"\'\\\n'`],
  ['$.map(r => is(r.ts, "da', '$.map(r => is(r.ts, "date-time"'],
  ["$.map(r => is(r.ts, 'time", "$.map(r => is(r.ts, 'date-time'"],
  ['$.map(r => is(r.ts, da', '$.map(r => is(r.ts, "date-time"'],
  ['/* 😀 */ $.map(r => "😀" + r.us', '/* 😀 */ $.map(r => "😀" + r.user'],
];

describe('the offers of the program', () => {
  it.each(PLACES)('at `%s`', (text, expected) => {
    expect(labelsOf(text)).toEqual(expected);
  });

  it('nothing where nothing fits', () => {
    expect(NOWHERE.filter((text) => labelsOf(text).length > 0)).toEqual([]);
  });

  it.each(KNOWN_VALUES)('what is known at `%s`', (text, expected) => {
    expect(labelsOf(text)).toEqual(expected);
  });

  it.each(PUT_IN)('what is put in at `%s`', (text, expected) => {
    expect(taken(text, offersOf(text)[0] as Completion)).toBe(expected);
  });

  it('a name that is no word', () => {
    for (const [text, expected] of [
      ['$.map(r => r.us', '$.map(r => r["user-agent"]'],
      ['$.map(r => r . us', '$.map(r => r ["user-agent"]'],
      ['$.map(r => r?.us', '$.map(r => r?.["user-agent"]'],
    ] as const) {
      const offer = offersOf(text).find(({ label }) => label === 'user-agent') as Completion;
      expect(taken(text, offer)).toBe(expected);
      expect(() => parse(`${expected})`)).not.toThrow();
    }
  });

  it('an offer says what it is', () => {
    const described = (text: string) =>
      offersOf(text).map(({ label, kind, detail }) => [label, kind, detail]);
    expect(offersOf('').map(({ kind }) => kind)).toEqual(['query', 'query', 'query']);
    expect(described('$.map(r => r.lat')).toEqual([['latency_ms', 'field', `${filters.typeMix} · ≈>99.9%`]]);
    const made =
      '$.map(r => ({a: r.level, b: {}, c: [1].filter(.), d: 1, e: r.none, f: r.items.slice(1), ...r.user}))';
    expect(described(`${made}.map(x => x.`)).toEqual([
      ['a', 'field', `${filters.typeStr} · 100%`],
      ['b', 'field', filters.typeObj],
      ...['c', 'd', 'e'].map((name) => [name, 'field', '']),
      ['f', 'field', filters.typeArr],
      ['id', 'field', `${filters.typeStr} · ≈50%`],
      ['name', 'field', `${filters.typeStr} · ≈40%`],
    ]);
    expect(described('$.map(rr => rr.items.reduce((ra, rb, rc) => r').slice(0, 4)).toEqual([
      ['ra', 'field', queries.nameResult],
      ['rb', 'field', queries.nameItem],
      ['rc', 'field', queries.namePosition],
      ['rr', 'field', queries.nameRecord],
    ]);
    expect(described('$.map(r => r.level == inf')).toEqual([['"info"', 'value', '≈91.4%']]);
    expect(offersOf('$.map(r => $', null, 'object').map(({ label }) => label)).toEqual([
      '$line',
      '$bytes',
      '$key',
    ]);
  });

  it('the types of a field in three letters, for a query and for a filter', () => {
    const kinds: [ValueType[], string][] = [
      [['string'], filters.typeStr],
      [['number'], filters.typeNum],
      [['integer'], filters.typeInt],
      [['boolean'], filters.typeBool],
      [['array'], filters.typeArr],
      [['object'], filters.typeObj],
      [['null'], filters.typeNull],
      [['null', 'boolean'], filters.typeBool],
      [['string', 'integer'], filters.typeMix],
    ];
    const profile = profileOf(...kinds.map(([types], at) => field(`f${at}`, types)));
    const expected = kinds.map(([, badge]) => `${badge} · 50%`);
    const details = (offers: readonly Completion[]) => offers.map(({ detail }) => detail);
    expect(details(offersOf('$.map(r => r.f', profile))).toEqual(expected);
    expect(details(complete('f', 1, { ...profile, kind: 'list' }))).toEqual(expected);
  });

  it('the typed part filters', () => {
    const names = ['agent', 'user_agent', 'user-agent', 'userAgent', 'AGENTS', 'useragent'];
    const profile = profileOf(
      ...names.map((name) => field(name.includes('-') ? `."${name}"` : name, ['string'])),
    );
    const found = (typed: string) => offersOf(`$.map(r => r.${typed}`, profile).map(({ label }) => label);
    expect(found('ag')).toEqual(['agent', 'AGENTS', 'user_agent', 'user-agent', 'userAgent']);
    expect(found('agent')).toEqual(['AGENTS', 'user_agent', 'user-agent', 'userAgent']);
    expect(found('AGENT')[0]).toBe('agent');
    expect(found('serag')).toEqual([]);
  });

  // Points of a review, each with what the program offers there.
  it('no offer would be a mistake', () => {
    for (const text of [
      ...['r.["', 'r.[', 'r?.a.["', 'r["a", ', '(r.a, ', '$.', 'Math?.', 'is?.', '/a/?.', '# .', '"a\\q".'],
      ...['r.user.id == "', 'r.latency_ms == "'],
      // The program offers values here, but none can stand here.
      'r.a !',
    ]) {
      expect([text, labelsOf(`$.map(r => ${text}`)]).toEqual([text, []]);
    }
    for (const names of ['()', '({a})', '(a = 1)', '(a, b, c, d)', '5']) {
      expect([names, labelsOf(`$.map(${names} => `)]).toEqual([names, []]);
      expect([names, labelsOf(`$.map(${names} => r.`)]).toEqual([names, []]);
    }
  });

  it('behind a pattern stands its test, also when it is wrong', () => {
    for (const pattern of ['/a/', '/(/', '/a/g', '/(?=a)/', `/${'a'.repeat(9_000)}/`]) {
      expect(labelsOf(`$.map(r => ${pattern}.`)).toEqual(['test(s)']);
      expect(labelsOf(`$.map(r => ${pattern}.test(r.a) || ${pattern}.te`)).toEqual(['test(s)']);
    }
  });

  it('values and texts are filtered as all offers are', () => {
    expect(labelsOf('$.map(r => r.level == "rr')).toEqual([]);
    expect(labelsOf('$.map(r => r.level == nf')).toEqual([]);
    expect(labelsOf('$.map(r => is(r.ts, "date')).toEqual(['"date-time"']);
    expect(labelsOf('$.map(r => is(r.ts, "date-time')).toEqual([]);
    expect(labelsOf('$.map(r => r.level == "info')).toEqual([]);
    expect(labelsOf('$.map(r => r["user')).toEqual(['user-agent']);
    expect(labelsOf('$.map(r => r[`level`] == ').slice(0, 3)).toEqual(LEVELS);
    // The part behind the quote is replaced, and the quote stays.
    const [offer] = offersOf("$.map(r => r.level == 'inf");
    expect(offer).toMatchObject({ insert: "info'", from: 23, to: 26 });
  });

  it('nothing more is known than the reference says', () => {
    for (const text of [
      '$.map(r => ({a: 1})).map(x => x).map(x => x.',
      '$.map(r => r.items.map(i => ({a: 1})).map(x => x).at(0).',
      '$.map(r => r.level.concat("a").',
      '$.map(r => r["user-agent"].filter(.).',
    ]) {
      expect([text, labelsOf(text)]).toEqual([text, ALL_LABELS]);
    }
  });

  it('a message fits the page', () => {
    const messageOf = (text: string) => analyzeQuery(text, 0, 'list', false, null).error?.message ?? '';
    const long = messageOf(`$.map(r => ${'n'.repeat(200_000)})`);
    expect(Array.from(long)).toHaveLength(299);
    expect(long).toMatch(/^Unknown name "nnn[^…]*…n*"$/);
    expect(messageOf('$.map(r => \u0001)')).toBe(queries.unexpected('␁'));
    expect(messageOf('$.map(r => \x7f)')).toBe(queries.unexpected('␡'));
    expect(messageOf('$.map(r => \x85)')).toBe(queries.unexpected('\ufffd'));
  });
});

describe('the offers of a filter, as in the program', () => {
  const top = [{ value: '"x"', share: 1 }];
  const fields = [
    ...[field('level', ['string'], { top }), field('."user-agent"', ['string'], { top })],
    ...[field('.and', ['integer']), field('user', ['object']), field('user."x-y"', ['boolean'])],
    ...[field('user.id', ['integer']), field('items', ['array']), field('items[]."b c"', ['string'])],
    ...[field('items[].parts', ['array']), field('items[].parts[].size', ['integer'])],
  ];
  const found = (text: string) => complete(text, text.length, { fields, whole: true, kind: 'list' });
  const inserted = (text: string) => found(text).map((offer) => taken(text, offer));
  const ofKind = (text: string, kind: Completion['kind']) =>
    found(text)
      .filter((offer) => offer.kind === kind)
      .map((offer) => taken(text, offer).trimEnd());

  it.each<[string, string[]]>([
    // A name in quotes that is being typed is a part of its path.
    ['."us', ['."user-agent" ']],
    ['any(items, $record."u', ['any(items, $record."user-agent" ']],
    ['user."x', ['user."x-y" ']],
    ['any(items, ."b', ['any(items, ."b c" ']],
    ['items[*].pa', ['items[].parts ', 'items[].parts[].size ']],
    // Behind the values come the fields, the texts first.
    [
      '."user-agent" == ',
      [
        ...['"x"', 'level ', 'items[]."b c" ', '.and ', 'user ', 'user."x-y" ', 'user.id ', 'items '],
        ...['items[].parts ', 'items[].parts[].size '],
      ].map((offer) => `."user-agent" == ${offer}`),
    ],
    // Behind an open bracket nothing fits.
    ...['.[', 'items[', 'items[*', 'any(items[', '$record['].map((text): [string, string[]] => [text, []]),
    // The values of `items[*].parts` are lists, which have no fields.
    ['any(items[*].parts, si', []],
    ['any(items, any(parts, si', ['any(items, any(parts, size ']],
    ['any(items, any($record.items, any(parts, si', ['any(items, any($record.items, any(parts, size ']],
    ['any(items, $record', ['any(items, $record.']],
    // Behind the bracket of a call a space would be in the way.
    ['len($record.le', ['len($record.level']],
  ])('at `%s`', (text, expected) => {
    expect(inserted(text)).toEqual(expected);
  });

  it('the items of the item begin with a dot, and no position is offered', () => {
    const lists = [field('.[].id', ['integer']), field('.[]."a b"', ['integer'])];
    const labels = (text: string) =>
      complete(text, text.length, { fields: lists, whole: true, kind: 'list' })
        .filter(({ kind }) => kind === 'field')
        .map(({ label }) => label);
    expect(labels('')).toEqual(['.[].id', '.[]."a b"']);
    expect(labels('i')).toEqual(['.[].id']);
    for (const text of ['json(level)[', 'json(level).a[', 'level[', '$record[', '.[']) {
      expect(found(text), text).toEqual([]);
    }
  });

  it('the operators of a finished path', () => {
    const number = ['==', '!=', '>', '>=', '<', '<=', 'in', 'is', '== null'];
    for (const text of ['.and', 'user.id', 'items[0].parts[-1].size', 'any(items, any(parts, size']) {
      expect(ofKind(text, 'operator'), text).toEqual(number.map((op) => `${text} ${op}`));
      expect(ofKind(`${text} `, 'operator'), text).toEqual(number.map((op) => `${text} ${op}`));
    }
    expect(ofKind('user."x-y"', 'operator')).toEqual(
      ['==', '!=', 'is', '== null'].map((op) => `user."x-y" ${op}`),
    );
  });

  it('a character outside of the first plane is one', () => {
    expect(tokenize('a 😀 b').map(({ start, end, type }) => [start, end, type])).toEqual([
      ...[
        [0, 1, 'field'],
        [2, 4, 'error'],
        [5, 6, 'field'],
      ],
    ]);
    expect(() => compile('a 😀')).toThrow(filters.unexpected('😀'));
    expect(analyzeQuery('$.filter(a 😀)', 0, 'list', false, null).error).toEqual({
      start: 11,
      end: 13,
      message: queries.unexpected('😀'),
    });
  });
});

describe('the offers inside of a condition', () => {
  /** What the filter bar offers for a text, on the same fields. */
  const inBar = (text: string, kind: ViewKind = 'list') => complete(text, text.length, { ...RECORDS, kind });
  const moved = (offers: readonly Completion[], by: number) =>
    offers.slice(0, 100).map((offer) => ({ ...offer, from: offer.from + by, to: offer.to + by }));
  const CONDITIONS = [
    ...['', 'le', 'user.', 'level ', 'level =', 'level == ', 'level == "er', 'level in ', 'latency_ms > '],
    ...[
      'ts is ',
      'ts is not da',
      'any(items, ',
      'any(items, q',
      'any(items, qty ',
      'any(tags, . == ',
      'len(',
    ],
    ...['level == "error" an', 'level == "error" and ', 'not ', '$b', '$valid == ', 'level', 'items[0].sku'],
  ];

  it('those of the filter bar in a step that looks at the record', () => {
    for (const before of ['$.filter(', '$.filter(ok).filter(', '/* a */ $ . filter // b\n (']) {
      for (const condition of CONDITIONS) {
        for (const kind of ['list', 'object'] as const) {
          const found = offersOf(before + condition, RECORDS, kind);
          expect(found, before + condition).toEqual(moved(inBar(condition, kind), before.length));
        }
      }
    }
    // Only the text before the cursor counts.
    const cursor = '$.filter(le'.length;
    const { completions } = analyzeQuery('$.filter(level == 1).map(r => 1)', cursor, 'list', false, RECORDS);
    expect(completions).toEqual(offersOf('$.filter(le'));
  });

  /** The offers of a kind, as they are put in. */
  const putIn = (text: string, kind: Completion['kind'], count = 100) =>
    offersOf(text)
      .filter((offer) => offer.kind === kind)
      .slice(0, count)
      .map((offer) =>
        taken(text, offer)
          .slice(text.lastIndexOf('(') + 1)
          .trimEnd(),
      );

  it('the fields of what the condition looks at, and the names before them', () => {
    const ofItem = ['sku', 'qty', 'parts', 'parts[].size'];
    for (const method of ['filter', 'some', 'every', 'find']) {
      expect(putIn(`$.map(r => r.items.${method}(`, 'field')).toEqual(['r', ...ofItem]);
    }
    expect(putIn('$.map(r => r.items.map((i, at) => i.parts.some(', 'field')).toEqual([
      'i',
      'at',
      'r',
      'size',
    ]);
    // An inner name hides an outer one.
    expect(putIn('$.map(r => r.items.map(r => r.parts.some(', 'field')).toEqual(['r', 'size']);
    const details = offersOf('$.map(r => r.items.reduce((a, i, at) => i.parts.some(').slice(0, 4);
    expect(details.map(({ label, detail, kind }) => [label, detail, kind])).toEqual([
      ['a', queries.nameResult, 'field'],
      ['i', queries.nameItem, 'field'],
      ['at', queries.namePosition, 'field'],
      ['r', queries.nameRecord, 'field'],
    ]);
    // What a step has made.
    expect(putIn('$.map(r => ({a: r.user, "b c": 1})).filter(', 'field')).toEqual([
      'a',
      'a.id',
      'a.name',
      '."b c"',
    ]);
    expect(putIn('$.map(r => ({a: r.user})).filter(a.', 'field')).toEqual(['a.id', 'a.name']);
    // Of anything else nothing is known.
    for (const text of ['$.map(r => r.id).filter(', '$.flatMap(r => r.items).filter(']) {
      expect(putIn(text, 'field'), text).toEqual([]);
    }
    expect(putIn('$.map(r => r.none.filter(', 'field')).toEqual(['r']);
    expect(offersOf('$.filter(', null).filter(({ kind }) => kind === 'field')).toEqual([]);
  });

  it('what is known of a name and of the record of the file', () => {
    expect(putIn('$.map(r => r.items.filter(r.us', 'field')).toEqual(['r.user', 'r.user.id', 'r.user.name']);
    expect(putIn('$.map(r => r.items.filter(qty > r.lat', 'field')).toEqual(['qty > r.latency_ms']);
    // An inner name hides an outer one, and what is known of that.
    const ofItem = ['r.sku', 'r.qty', 'r.parts', 'r.parts[].size'];
    expect(putIn('$.map(r => r.items.map(r => r.parts.some(r.', 'field')).toEqual(ofItem);
    expect(putIn('$.map(r => r.items.filter($record.lat', 'field')).toEqual(['$record.latency_ms']);
    // Where the record is not `.`.
    const records = (text: string) =>
      offersOf(text)
        .filter(({ kind }) => kind === 'record')
        .map(({ insert }) => insert);
    expect(records('$.filter($re')).toEqual([]);
    expect(records('$.map(r => r.user).filter($re')).toEqual(['$record.']);
    expect(records('$.map(r => r.items.filter($re')).toEqual(['$record.']);
    // A method has a position.
    expect(records('$.map(r => r.items.filter($in')).toEqual(['$index ']);
    expect(records('$.map(r => r.items).filter($in')).toEqual([]);
  });

  it('values', () => {
    expect(putIn('$.map(r => r.tags.some(. == ', 'value')).toEqual(['. == "beta"']);
    expect(putIn('$.map(r => r.tags.map(t => r.items.some(t == ', 'value')).toEqual(['t == "beta"']);
    expect(putIn('$.map(r => r.items.some(r.level == ', 'value', 1)).toEqual(['r.level == "info"']);
    expect(putIn('$.map(r => r.items.some($record.level == ', 'value', 1)).toEqual([
      '$record.level == "info"',
    ]);
    expect(putIn('$.map(r => ({a: r.level})).filter(a == ', 'value', 1)).toEqual(['a == "info"']);
  });

  // As `every_offer_is_read_as_what_it_says` of the program: whatever is offered can be put in,
  // and a field and a name are what their details say.
  it('every offer is read as what it says', () => {
    const WORDS =
      'x price and OR not in is contains matches true null len any json string date record index é'.split(
        ' ',
      );
    const KEYS = [...WORDS, 'a b', '$record', 'q"\\'];
    const said = (root: string, steps: readonly Step[]) =>
      JSON.stringify([root, ...steps.map((step) => (step === EACH ? { each: true } : step))]);
    const pathOf = (steps: readonly Step[]) =>
      pathText(steps.map((step) => (step === EACH ? 0 : step))).replaceAll('[0]', '[]');
    /** Fields behind some beginnings. The detail of each is its path. */
    const known = (root: string, ...starts: Step[][]) =>
      starts.flatMap((start) =>
        KEYS.map((key) => {
          const steps = [...start, key];
          return { ...field(pathOf(steps), ['string', 'integer']), detail: said(root, steps) };
        }),
      );
    const value = known('item', [], ['x'], ['l', EACH]);
    const list = known('item', [EACH], [EACH, 'x']);
    const record = known('record', [], [EACH], ['l', EACH]);
    const names = WORDS.map((name, at) => {
      const detail = said(`name ${at}`, []) as Inside['names'][number]['detail'];
      return { name, detail, fields: known(`name ${at}`, []) };
    });
    const read = (text: string, place: Inside['place']) =>
      readCondition(`${text})`, cut(`${text})`, 0), { names: place === 'method' ? WORDS : [], place }).tree;
    const AROUND: [string, string][] = [
      ...([
        ['', ''],
        ['not ', ''],
        ['1 + ', ''],
        ['exists(', ')'],
        ['any(.l, ', ')'],
      ] as [string, string][]),
      ...([
        ['any(x, ', ')'],
        ['sum($record.l, ', ') > 1'],
        ['any(.l[*], any(.x, ', '))'],
      ] as [string, string][]),
      ...([
        ['json(.x).a == 1 and ', ''],
        ['any(.l, $index + ', ')'],
      ] as [string, string][]),
    ];
    const TYPED = [
      ...['', '.', 'x', '.x', 'p', '.pr', 'a', '.a', '$', '$record.', '$record.x', '$record."a', 'x.', 'x.p'],
      ...['price.i', 'x == 1 and .', '[', '.[', 'x[', 'json(.x)[', 'json(.x).a[', 'json(.x).', 'json(.x) '],
      ...['x ', '.x ', '$record.x ', '. ', 'x == $record.p', 'x == x.p', 'x is '],
    ];
    const RIGHT: Record<string, string> = { in: '[1]', is: 'string', matches: '/a/', '== null': '' };
    const endOf = ({ kind, label, insert }: Completion) => {
      if (kind === 'record') return insert.endsWith('.') ? 'a' : '';
      if (kind === 'function') return label.includes(', ') ? '.a, .a)' : '.a)';
      return kind === 'operator' ? (RIGHT[label] ?? '1') : '';
    };
    const faults: string[] = [];
    let seen = 0;
    for (const [place, fields] of [
      ...([
        ['step', value],
        ['method', value],
        ['method', list],
      ] as [Inside['place'], Field[]][]),
    ]) {
      const inside: Inside = {
        ...{ from: 0, place, isRecord: false, record },
        names: place === 'method' ? names : [],
      };
      for (const [before, after] of AROUND) {
        for (const typed of TYPED) {
          const text = before + typed;
          for (const offer of complete(text, text.length, { fields, whole: true, kind: 'object' }, inside)) {
            // Only a path stands in `exists`.
            if (before === 'exists(' && (offer.kind !== 'field' || typed.includes(' '))) continue;
            const whole = taken(text, offer) + endOf(offer) + after;
            seen += 1;
            try {
              read(whole, place);
            } catch (error) {
              faults.push(`${text}| offers ${offer.label}: ${whole}: ${(error as Error).message}`);
              continue;
            }
            if (offer.kind !== 'field') continue;
            // Behind the comma of a call, so that `$record` is another path.
            const tree = read(`any(.l, ${offer.insert})`, place);
            const asked = tree.type === 'truthy' ? tree.item : tree;
            const second = asked.type === 'call' ? asked.args[1] : undefined;
            const path = second?.type === 'truthy' ? second.item : second;
            if (path?.type !== 'path') throw new Error(`${text}| offers ${offer.label}, which is no path`);
            const { base = 'item', steps } = path;
            const root =
              typeof base === 'string' ? base : `name ${'name' in base && WORDS.indexOf(base.name)}`;
            const [saidRoot, ...saidSteps] = JSON.parse(offer.detail);
            // In a call the path in the detail has that of the items before it.
            const end = JSON.parse(said(root, steps)).slice(1);
            const isSame =
              JSON.stringify(saidSteps.slice(saidSteps.length - end.length)) === JSON.stringify(end);
            const isThere = root === 'item' ? !saidRoot.startsWith('name') : saidRoot === root;
            if (!isSame || !isThere) faults.push(`${text}| offers ${offer.label}: ${offer.detail}`);
          }
        }
      }
    }
    expect(faults.slice(0, 20)).toEqual([]);
    expect(seen).toBeGreaterThan(5000);
  });

  it('a name and a field of the same name, and a name that is a word of the language', () => {
    const profile = profileOf(...['l[].price', 'a'].map((path) => field(path, ['string'])));
    const fieldsAt = (text: string) =>
      offersOf(text, profile)
        .filter(({ kind }) => kind === 'field')
        .map(({ insert }) => insert);
    const inner = '$.map(price => price.l.filter(';
    expect(fieldsAt(`${inner}pr`)).toEqual(['price ', '.price ']);
    expect(fieldsAt(`${inner}.pr`)).toEqual(['.price ']);
    expect(fieldsAt(`${inner}price`)).toEqual([]);
    expect(fieldsAt('$.map(r => r.l.filter(pr')).toEqual(['price ']);
    // Without its dot `and` is no name there.
    expect(fieldsAt('$.map(and => and.l.filter(')).toEqual(['price ']);
  });

  it('the fields behind a name stand in the order of the profile', () => {
    const profile = profileOf(...['b', '.[].id', 'a'].map((path) => field(path, ['string'])));
    const found = (text: string) => offersOf(text, profile).map(({ label }) => label);
    expect(found('$.map(r => r.l.some(r.')).toEqual(['r.b', 'r[].id', 'r.a']);
    // Of a value inside of it the members come first, as in the program.
    const inner = profileOf(...['v[]', 'v.a'].map((path) => field(path, ['string'])));
    const text = '$.map(r => ({x: r.v})).filter(x';
    expect(offersOf(`${text}.`, inner).map(({ label }) => label)).toEqual(['x.a']);
    expect(offersOf(text, inner).map(({ label }) => label)).toEqual(['x.a', 'x[]']);
  });

  it('fields behind a name whose path begins with a dot or a bracket', () => {
    const top = [{ value: '"x"', share: 1 }];
    const profile = profileOf(
      ...['.[].id', '."user-agent"', '.and'].map((path) => field(path, ['string'], { top })),
    );
    const start = '$.map(r => r.l.some(';
    const found = (text: string, kind: Completion['kind']) =>
      offersOf(start + text, profile)
        .filter((offer) => offer.kind === kind)
        .map((offer) =>
          taken(start + text, offer)
            .slice(start.length)
            .trimEnd(),
        );
    for (const name of ['r', '$record']) {
      expect(found(`${name}.`, 'field')).toEqual([
        ...[`${name}[].id`, `${name}."user-agent"`, `${name}.and`],
      ]);
      // As in the filter bar, an open bracket is no typed part.
      expect(found(`${name}[`, 'field')).toEqual([]);
      for (const path of ['."user-agent"', '.and', '[].id']) {
        expect(found(`${name}${path} == `, 'value')).toEqual([`${name}${path} == "x"`]);
      }
    }
  });

  it('an offer can be taken in a condition', () => {
    const texts = [
      '$.filter(level == "error" and any(items, qty > $record.latency_ms)).map(r => r.id)',
      '$.map(r => r.items.filter(qty > r.latency_ms and sku in ["a"] or $index == 1).map(i => i.sku))',
    ];
    let count = 0;
    for (const text of texts) {
      for (let cut = 0; cut <= text.length; cut++) {
        const before = text.slice(0, cut);
        for (const offer of offersOf(before)) {
          const made = taken(before, offer);
          const error = analyzeQuery(made, 0, 'list', false, null).error;
          const isNew = error !== null && error.end < made.trimEnd().length;
          expect(isNew ? [before, offer.insert, error] : null).toBeNull();
          count += 1;
        }
      }
    }
    expect(count).toBeGreaterThan(300);
  });
});

const [EVENTS, ORDERS, USERS] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];

/** A server with one file of these lines. */
const serverOf = (lines: string[], options: DemoOptions = {}) =>
  new DemoServer({ samples: [fileOf(lines)], ...options });
const numbered = (count: number, line: (n: number) => string = (n) => `{"n":${n}}`): string[] =>
  Array.from({ length: count }, (_, n) => line(n));

/** Opens a view on the first file, with a filter or without. */
async function viewOf(tab: TestTab, text?: string, container: ContainerPath = []): Promise<number> {
  const spec = text === undefined ? null : { mode: 'filter' as const, text };
  return (await tab.ask('view.open', { file: 1, container, spec })).view.id;
}

const NO_COLUMNS = queries.tableNeedsObject;
const NO_FIELDS = queries.fieldsUnknown;

describe('exports and previews', () => {
  it('a preview can be stopped', async () => {
    const tab = open(serverOf(numbered(500), { filtering: { records: 100, step: new Stepper() } }));
    const view = await viewOf(tab, 'n == 499');
    const preview = { view, format: 'jsonl', query: '$.map(r => r.n)' } as const;
    // It waits for a step that never comes.
    const stopped = expect(tab.ask('export.preview', preview)).rejects.toMatchObject({ code: 'cancelled' });
    await tab.ask('cancel', { target: tab.lastId() });
    await stopped;
    const { looked } = await tab.ask('export.preview', { ...preview, view: await viewOf(tab) });
    expect(looked).toBe(20);
    await tab.ask('cancel', { target: tab.lastId() - 1 });
    expect(tab.events.filter(({ ev }) => ev === 'error')).toHaveLength(1);
  });

  it('a preview is the beginning of the export', async () => {
    const queries: [SampleFile, string][] = [
      [EVENTS, '$.map(r => ({ts: r.ts, user: {id: r.user.id}, "a, b": r.tags, no: r.none}))'],
      [ORDERS, '$.flatMap(r => r.lines.map(l => ({id: r.id, sku: l.sku, "=n": l.name})))'],
      [USERS, '$.filter(logins > 100).map(r => ({line: $line, r: r.name}))'],
    ];
    for (const [sample, query] of queries) {
      const server = new DemoServer({ samples: [sample] });
      const tab = open(server);
      let container = server.rootOf(sample.dir + sample.name);
      const path: ContainerPath = [];
      if (sample === ORDERS) {
        const list = container?.record(2);
        path.push(list?.id ?? '');
        container = list?.inside() ?? null;
      }
      if (!container) throw new Error('no container');
      const { record } = container;
      const first = Array.from({ length: 1_000 }, (_, at) => ({ text: record(at).text, number: at + 1 }));
      const view = await viewOf(tab, undefined, path);
      for (const format of ['jsonl', 'json', 'csv', 'tsv'] as const) {
        for (const more of [{ query }, { query, missing: { value: '"-"' }, guard: false }, {}]) {
          if (!('query' in more) && (format === 'csv' || format === 'tsv')) continue;
          const settings: ExportSettings = { format, ...more };
          const preview = await tab.ask('export.preview', { view, ...settings });
          const { text, outputs, looked, end } = preview;
          expect({ outputs, end }).toEqual({ outputs: 20, end: 'limit' });
          expect(looked).toBeLessThanOrEqual(1_000);
          expect(write(first, settings).text.startsWith(text)).toBe(true);
          // No more than its outputs, and they are whole.
          const some = write(first.slice(0, looked), settings);
          expect(some.records).toBeGreaterThanOrEqual(20);
          expect(some.skipped).toBe(preview.skipped);
          if (some.records === 20) expect(some.text).toBe(format === 'json' ? `${text}\n]\n` : text);
        }
      }
    }
  });

  it('a preview ends at its limits', async () => {
    const preview = async (lines: string[], settings: ExportSettings, filter?: string) => {
      const tab = open(serverOf(lines));
      return tab.ask('export.preview', { view: await viewOf(tab, filter), ...settings });
    };
    const none = '$.filter(false)';
    const nothing = { text: '', outputs: 0, skipped: 0, failed: 0 };
    expect(await preview(numbered(1_000), { format: 'jsonl', query: none })).toMatchObject({
      ...{ ...nothing, looked: 1_000, end: 'all' },
    });
    expect(await preview(numbered(1_001), { format: 'jsonl', query: none })).toMatchObject({
      ...{ ...nothing, looked: 1_000, end: 'limit' },
    });
    // The filter leaves out records that nobody looks at.
    expect(await preview(numbered(3_000), { format: 'json', query: none }, 'n >= 2000')).toMatchObject({
      ...{ text: '[]\n', looked: 1_000, end: 'all' },
    });
    // Whether nothing comes is known at the end only.
    expect(await preview(numbered(1_001), { format: 'json', query: none })).toMatchObject({ text: '[\n' });
    const table = { format: 'csv', query: `$.map(r => ({n: r.n})).filter(false)` } as const;
    expect(await preview(numbered(1), table)).toMatchObject({ text: 'n\r\n', outputs: 0, end: 'all' });

    const list = '$.flatMap(r => [r.n, r.n, r.n])';
    const three = await preview(numbered(9), { format: 'jsonl', query: list });
    expect(three).toMatchObject({ outputs: 20, looked: 7, end: 'limit' });
    expect(three.text).toMatch(/\n5\n6\n6\n$/);
    expect(await preview(numbered(2), { format: 'json', query: '$.map(r => r.n)' })).toMatchObject({
      ...{ text: '[\n0,\n1', outputs: 2, looked: 2, end: 'all' },
    });

    // 64 KiB in UTF-8, with whole characters and the sign that something is missing.
    const long = numbered(5, (n) => `"${n}${'é'.repeat(16_000)}"`);
    const cut = await preview(long, { format: 'jsonl', query: '$.map(r => r)' });
    expect(cut).toMatchObject({ outputs: 3, looked: 3, end: 'limit' });
    const bytes = Buffer.byteLength(cut.text);
    expect(bytes).toBeGreaterThan(64 * 1024 - 2);
    expect(bytes).toBeLessThanOrEqual(64 * 1024);
    expect(cut.text).toMatch(/é…$/);
    // Of many outputs of one record only those count that can be seen.
    const many = { format: 'jsonl', query: '$.flatMap(r => [r, r, r, r, r, r])' } as const;
    expect(await preview([long[0] ?? ''], many)).toMatchObject({ outputs: 3, looked: 1, end: 'limit' });
    // Exactly as much is not cut.
    const whole = await preview([`"${'a'.repeat(64 * 1024 - 3)}"`], {
      format: 'jsonl',
      query: '$.map(r => r)',
    });
    expect([whole.text.length, whole.text.at(-1), whole.outputs]).toEqual([64 * 1024, '\n', 1]);
  });

  it.each(['jsonl', 'json', 'csv', 'tsv'] as const)('a preview of %s counts each byte', async (format) => {
    // The first two records fill the text to its last byte, so nobody looks at the third.
    const around = { jsonl: 1 + 1, json: 2 + 2, csv: 3 + 2 + 2, tsv: 2 + 1 + 1 }[format];
    const isTable = format === 'csv' || format === 'tsv';
    const quotes = isTable ? 0 : 2 * '{"n":""}'.length;
    const [first, second] = [32_000, 64 * 1024 - 32_000 - around - quotes];
    const query = '$.map(r => ({n: r.n}))';
    const preview = async (length: number) => {
      const lines = [first, length, 5].map((count) => `{"n":"${'a'.repeat(count)}"}`);
      const tab = open(serverOf(lines));
      return tab.ask('export.preview', { view: await viewOf(tab), format, query });
    };
    const full = await preview(second);
    expect(Buffer.byteLength(full.text)).toBe(64 * 1024);
    expect(full).toMatchObject({ outputs: 2, looked: 2, end: 'limit' });
    // With one byte less there is still room.
    expect(await preview(second - 1)).toMatchObject({ looked: 3 });
  });

  it('a stopped export writes nothing', async () => {
    const step = new Stepper();
    const tab = open(serverOf(numbered(500), { filtering: { records: 100, step } }));
    const settings = { view: await viewOf(tab), format: 'jsonl', path: '/a.jsonl' } as const;
    const stopped = expect(tab.ask('export', settings)).rejects.toMatchObject({ code: 'cancelled' });
    await tab.ask('cancel', { target: tab.lastId() });
    await stopped;
    // It would be done after these steps.
    for (let n = 0; n < 10; n++) {
      step.next();
      await settle();
    }
    const again = tab.ask('export', settings);
    const go = setInterval(() => step.next());
    try {
      expect(await again).toMatchObject({ records: 500 });
    } finally {
      clearInterval(go);
    }
  });

  it('a preview does not wait for ever', async () => {
    const step = new Stepper();
    let endNow = () => {};
    const previewEnds = () =>
      new Promise<void>((resolve) => {
        endNow = resolve;
      });
    const filtering = { records: 100, step };
    const tab = open(serverOf(numbered(500), { filtering, previewEnds }));
    const view = await viewOf(tab, 'n == 3 or n == 450');
    const settings = { view, format: 'json', query: '$.map(r => r.n)' } as const;
    const held = tab.ask('export.preview', settings);
    await tab.ask('prefs.get', {}); // it has begun, and waits for a step
    endNow();
    expect(await held).toMatchObject({ text: '[\n3', outputs: 1, looked: 1, end: 'time' });

    const going = tab.ask('export.preview', settings);
    const go = setInterval(() => step.next());
    try {
      expect(await going).toMatchObject({ text: '[\n3,\n450', outputs: 2, looked: 2, end: 'all' });
    } finally {
      clearInterval(go);
    }

    // The same when not even the first records are known.
    const slow = open(serverOf(numbered(50_000), { indexing: { steps: 2, step }, previewEnds }));
    const early = slow.ask('export.preview', { view: await viewOf(slow), format: 'csv' });
    await slow.ask('prefs.get', {});
    endNow();
    expect(await early).toMatchObject({ text: '', outputs: 0, looked: 0, end: 'time' });
    const later = slow.ask('export.preview', { view: await viewOf(slow), format: 'csv' });
    await slow.ask('prefs.get', {});
    step.next();
    expect((await later).text).toMatch(/^n\r\n0\r\n1\r\n/);
  });

  it('a newer preview ends the older one', async () => {
    const filtering = { records: 100, step: new Stepper() };
    const server = serverOf(numbered(500), { filtering, previewEnds: () => new Promise(() => {}) });
    const [tab, other] = [open(server), open(server)];
    const rare = { view: await viewOf(tab, 'n == 499'), format: 'jsonl' } as const;
    const theirs = other.ask('export.preview', { ...rare, view: await viewOf(other, 'n == 499') });
    const theirId = other.lastId();
    const older = expect(tab.ask('export.preview', rare)).rejects.toMatchObject({ code: 'cancelled' });
    const newer = await tab.ask('export.preview', { view: await viewOf(tab), format: 'jsonl' });
    await older;
    expect(newer.outputs).toBe(20);
    // That of the other tab still runs, so it can be stopped.
    const stopped = expect(theirs).rejects.toMatchObject({ code: 'cancelled' });
    await other.ask('cancel', { target: theirId });
    await stopped;
  });

  it('an export counts its outputs', async () => {
    const make = (n: number): SampleRecord =>
      n === 3 || n === 7
        ? { text: `{"n":${n}`, valid: false, reason: 'the value is not complete' }
        : { text: `{"n":${n},"l":[1,2,3]}`, valid: true };
    const file = fileOf(numbered(10));
    if (Array.isArray(file.content)) throw new Error('no list');
    const samples = [{ ...file, content: { ...file.content, make, recordBytes: 60 } }];
    const tab = open(new DemoServer({ samples }));
    const all = await viewOf(tab);
    const some = await viewOf(tab, '$valid == false or n < 6');
    const query = '$.flatMap(r => r.l)';
    const run = (view: number, more: ExportSettings) => tab.ask('export', { view, ...more });
    expect(await run(all, { format: 'jsonl', query })).toEqual({
      ...{ re: tab.lastId(), records: 24, skipped: 2, failed: 0, download: 'demo' },
    });
    expect(await run(some, { format: 'jsonl', query })).toMatchObject({ records: 15, skipped: 2 });
    const filtered = `$.filter(n > 1).map(r => ({n: r.n}))`;
    expect(await run(some, { format: 'csv', query: filtered })).toMatchObject({ records: 3, skipped: 2 });
    // Without a query broken lines stay in JSONL, and nowhere else.
    for (const none of [undefined, '$', ' ', '// all']) {
      const more = none === undefined ? {} : { query: none };
      expect(await run(all, { format: 'jsonl', ...more })).toMatchObject({ records: 10, skipped: 0 });
      expect(await run(all, { format: 'json', ...more })).toMatchObject({ records: 8, skipped: 2 });
      expect(await run(all, { format: 'tsv', ...more })).toMatchObject({ records: 8, skipped: 2 });
    }
    // An output that is not there is none, or the value that is chosen.
    expect(await run(all, { format: 'jsonl', query: '$.map(r => r.x)' })).toMatchObject({ records: 0 });
    const missing = { value: 'null' };
    expect(await run(all, { format: 'jsonl', query: '$.map(r => r.x)', missing })).toMatchObject({
      records: 8,
    });
  });

  const manyAndLarge: SampleFile = {
    ...ORDERS,
    content: [
      ...Array.from({ length: 30 }, (_, at) => ({ key: `k${at}`, value: '{"a":1}' })),
      ...(ORDERS.content as SampleMember[]).filter(({ key }) => key === 'orders'),
    ],
  };

  // Four records use all of their steps, which takes seconds beside other jobs.
  it('records that fail are counted', async () => {
    const endless = '$.map(r => r.n == 1 || r.n == 2 ? r.l.map(a => r.l.map(b => r.l.map(c => 1))) : 1)';
    const lines = numbered(4, (n) => `{"n":${n},"l":[${Array(300).fill(0)}]}`);
    // Its two endless records can take longer than a preview has.
    const tab = open(serverOf(lines, { previewEnds: () => new Promise(() => {}) }));
    const view = await viewOf(tab);
    const settings = { view, format: 'jsonl', query: endless } as const;
    expect(await tab.ask('export', settings)).toMatchObject({ records: 2, failed: 2, firstFailed: 2 });
    expect(await tab.ask('export.preview', settings)).toMatchObject({ text: '1\n1\n', failed: 2, looked: 4 });

    // The long list has 312 MB, so nobody reads it.
    const orders = open(new DemoServer({ samples: [ORDERS] }));
    const root = await viewOf(orders);
    const keys = { view: root, format: 'jsonl', query: '$.map(r => $key)' } as const;
    expect(await orders.ask('export', keys)).toMatchObject({ records: 2, failed: 1, firstFailed: 3 });
    expect(await orders.ask('export.preview', keys)).toMatchObject({
      ...{ text: '"generated_at"\n"meta"\n', failed: 1, end: 'all' },
    });
    // As it is, it is written.
    expect(await orders.ask('export', { view: root, format: 'json' })).toMatchObject({
      records: 3,
      failed: 0,
    });
    // The filter cannot test it either.
    const currency = { ...keys, view: await viewOf(orders, 'currency == "USD"') };
    expect(await orders.ask('export', currency)).toMatchObject({ records: 1, failed: 1, firstFailed: 3 });
    expect(await orders.ask('export.preview', currency)).toMatchObject({ looked: 1, failed: 1, end: 'all' });
    // Also without a query, by which nothing can fail: the user has to know that it is missing.
    for (const op of ['export', 'export.preview'] as const) {
      const answer = await orders.ask(op, { view: currency.view, format: 'json' });
      expect(answer).toMatchObject({ failed: 1, skipped: 0 });
    }
    // One that is not looked for any more is not counted.
    const many = open(new DemoServer({ samples: [manyAndLarge] }));
    const some = { ...keys, view: await viewOf(many, 'a == 1') };
    expect(await many.ask('export.preview', some)).toMatchObject({ outputs: 20, failed: 0, end: 'limit' });
    expect(await many.ask('export', some)).toMatchObject({ records: 30, failed: 1, firstFailed: 31 });
  }, 60_000);

  it('a query that does not parse is refused', async () => {
    const tab = open(serverOf(numbered(3)));
    const view = await viewOf(tab);
    const refusals = [
      [
        { format: 'jsonl', query: '$.map(r =>\n x)' },
        'query',
        queries.unknownName('x'),
        { start: 12, end: 13 },
      ],
      [{ format: 'tsv', query: '$.map(r => r)' }, 'query', NO_COLUMNS, { start: 2, end: 5 }],
      [{ format: 'json', query: ' '.repeat(MOST + 1) }, 'query', queries.tooLong, undefined],
      [
        { format: 'json', query: '$.map(r => r)', missing: { value: 'nul' } },
        ...(['bad_request', exportDialog.notJson, undefined] as const),
      ],
      [
        { format: 'csv', missing: { value: '' } },
        ...(['bad_request', exportDialog.notJson, undefined] as const),
      ],
      [
        { format: 'jsonl', query: '$.x', missing: { value: 'nul' } },
        'query',
        expect.any(String),
        expect.anything(),
      ],
    ] as const;
    for (const [settings, code, message, span] of refusals) {
      for (const op of ['export', 'export.preview'] as const) {
        const error = await tab.ask(op, { view, ...settings }).catch((refused) => refused);
        expect(error).toEqual({ ev: 'error', re: tab.lastId(), code, message, ...(span && { span }) });
      }
    }
    // The analysis says the same, and nothing of whole records.
    const wrong = analyzeQuery('$.map(r => "toString" in r)', 0, 'list', true, null);
    expect(wrong).toMatchObject({ error: { message: NO_COLUMNS }, whole: false });
    // It goes before the target, of which the user would be asked.
    const onItself = { view, format: 'jsonl', query: '$.map', path: '/test.jsonl' } as const;
    await expect(tab.ask('export', onItself)).rejects.toMatchObject({ code: 'query' });
    const closed = tab.ask('export.preview', { view: 99, format: 'jsonl' });
    await expect(closed).rejects.toMatchObject({ code: 'not_open' });
  });

  it('a table without a query uses the fields', async () => {
    if (Array.isArray(EVENTS.content)) throw new Error('no list');
    const events = { ...EVENTS, content: { ...EVENTS.content, count: 2_000 } };
    const tab = open(new DemoServer({ samples: [events, ORDERS] }));
    const view = await viewOf(tab, '$line <= 30');
    const { text, outputs, end } = await tab.ask('export.preview', { view, format: 'csv' });
    const [head, first] = text.split('\r\n');
    expect(head?.split(',').toSorted()).toEqual([
      ...['bytes', 'error', 'items', 'latency_ms', 'level', 'method', 'msg', 'path', 'service', 'status'],
      ...['tags', 'trace_id', 'ts', 'user'],
    ]);
    expect(first).toMatch(/^2026-12-/);
    expect([outputs, end]).toEqual([20, 'limit']);
    expect(await tab.ask('export', { view, format: 'tsv', query: '$' })).toMatchObject({ records: 30 });

    const { view: root } = await tab.ask('view.open', { file: 2, container: [], spec: null });
    // Of the members of a document, those that are objects have fields.
    expect((await tab.ask('export.preview', { view: root.id, format: 'csv' })).text).toBe(
      'source,currency,count,schema_version\r\n,,,\r\nshop-db,USD,250000,3\r\n',
    );
    const plain = open(serverOf(numbered(3, (n) => `${n}`)));
    const numbers = await viewOf(plain);
    for (const op of ['export', 'export.preview'] as const) {
      await expect(plain.ask(op, { view: numbers, format: 'csv' })).rejects.toMatchObject({
        ...{ code: 'query', message: NO_FIELDS },
      });
    }
  });

  it('a table without a query waits for all records', async () => {
    const step = new Stepper();
    // Only the last records have a field.
    const lines = numbered(100, (n) => (n < 90 ? `${n}` : `{"late":${n}}`));
    const tab = open(serverOf(lines, { indexing: { steps: 2, step } }));
    const view = await viewOf(tab);
    const settings = { view, format: 'csv', query: '$' } as const;
    const exported = tab.ask('export', settings);
    await tab.ask('prefs.get', {});
    step.next();
    // A preview takes what is known now.
    await expect(tab.ask('export.preview', settings)).rejects.toMatchObject({ message: NO_FIELDS });
    step.next();
    expect(await exported).toMatchObject({ records: 100 });
    expect((await tab.ask('export.preview', settings)).text).toMatch(/^late\r\n/);
  });
});

it('queries have a history', async () => {
  const tab = open(new DemoServer({ samples: [] }));
  const shown = async (key: 'history' | 'queries' = 'queries') =>
    (await tab.ask('prefs.get', {}))[key].map(
      ({ text, starred }) => text.slice(0, 20) + (starred ? '*' : ''),
    );
  const use = (value: string) => tab.ask('prefs.set', { key: 'queryUse', value });
  const star = (text: string, starred: boolean) =>
    tab.ask('prefs.set', { key: 'queryStar', value: { text, starred } });

  // The same text as a filter and as a query: two lists, one star.
  await tab.ask('prefs.set', { key: 'historyUse', value: 'a' });
  // A text that asks for all records is no query, and no mistake.
  for (const text of ['a', 'b', ' ', '', '$', ' $ ', '// all', '/* x */ $']) await use(text);
  await expect(use(' '.repeat(MOST + 1))).rejects.toMatchObject({
    ...{ code: 'query', message: queries.tooLong },
  });
  await star('a', true);
  await star('x', true);
  expect(await shown()).toEqual(['b', 'a*']);
  expect(await shown('history')).toEqual(['a']);
  await use('a');
  expect(await shown()).toEqual(['a*', 'b']);

  for (let n = 0; n < 201; n++) await use(`${n}`);
  const long = await shown();
  expect([long.length, long[0], long.at(-2), long.at(-1)]).toEqual([201, '200', '1', 'a*']);
  await tab.ask('prefs.set', { key: 'queryClear', value: {} });
  expect(await shown()).toEqual(['a*']);
  expect(await shown('history')).toEqual(['a']);
  await star('a', false);

  // 2 MiB together, 256 KiB each.
  const text = (letter: string) => letter.repeat(MOST);
  await expect(use(`${text('é').slice(0, MOST / 2)}x`)).rejects.toMatchObject({
    ...{ code: 'query', message: queries.tooLong },
  });
  expect(await shown()).toEqual(['a']);
  const letters = async () => (await shown()).map((one) => one[0] + (one.endsWith('*') ? '*' : ''));
  for (const letter of 'bcdefghij') await use(text(letter));
  expect(await letters()).toEqual([...'jihgfedc']);
  for (const letter of 'cdefghij') await star(text(letter), true);
  await expect(use('k')).rejects.toMatchObject({
    ...{ code: 'query', message: queries.historyFull },
  });
  await use(text('c')); // one with a star needs no more room
  expect(await letters()).toEqual(Array.from('cjihgfed', (letter) => `${letter}*`));
  // The filters have their own room.
  await tab.ask('prefs.set', { key: 'historyUse', value: 'b' });
  expect(await shown('history')).toEqual(['b', 'a']);
});
