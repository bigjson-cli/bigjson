// The pending changes of the demo server. What it says is what the program says: the edits
// of a text are run on the cases of the core.
import { readFile } from 'node:fs/promises';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile, SampleRecord } from '../src/demo/data.ts';
import {
  type Act,
  act,
  acted,
  applied,
  faultOf,
  isSameButForSpace,
  pathOf,
  respaced,
  styleOf,
} from '../src/demo/edits.ts';
import {
  BULK_CHANGES,
  CHANGE_LIST,
  CHANGED_PATHS,
  LIMITS,
  PENDING_BYTES,
  PENDING_CHANGES,
  TESTED_BYTES,
  TOUCHED_IDS,
} from '../src/demo/limits.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { bytesApart } from '../src/format.ts';
import type {
  BulkAction,
  Change,
  ContainerPath,
  RecordId,
  ServerEvent,
  StageFilter,
  ValuePath,
  View,
  ViewCount,
  ViewRecord,
  ViewWindowAnswer,
} from '../src/protocol/index.ts';
import * as editing from '../src/texts/editing.ts';
import * as files from '../src/texts/files.ts';
import * as terminal from '../src/texts/terminal.ts';
import { until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { fileOf } from './view.ts';

// ------------------------------------------------------------- edits of a text

interface Case {
  name: string;
  record: string;
  do: 'set' | 'remove' | 'rename' | 'respace';
  path: string;
  text?: string;
  to?: string;
  lineStart?: string;
  style?: 'line' | 'wide' | { indent: string; base: string; lineEnd: string };
  after: string;
}

const CASES = new URL('../../crates/bigjson-core/tests/edits/cases.json', import.meta.url);

it('the cases of edits', async () => {
  const cases = JSON.parse(await readFile(CASES, 'utf8')) as Case[];
  expect(cases.length).toBeGreaterThanOrEqual(130);
  for (const { name, record, path, text = '', to = '', after, ...one } of cases) {
    if (one.do === 'respace') {
      const style = styleOf(record, one.lineStart ?? null);
      const found = isSameButForSpace(record, text) ? record : respaced(text, style);
      expect(found, name).toBe(after);
      if (!one.style) continue;
      const wanted = typeof one.style === 'string' ? { isWide: one.style === 'wide' } : one.style;
      expect(style, name).toEqual(wanted);
      continue;
    }
    const steps = pathOf(path);
    if (!steps) throw new Error(`${name}: ${path} is no path`);
    const what: Act =
      one.do === 'set' ? { do: 'set', text } : one.do === 'rename' ? { do: 'rename', to } : { do: 'remove' };
    const splices = act(record, steps, what);
    expect(applied(record, splices), name).toBe(after);
    expect(splices.length === 0, name).toBe(after === record);
  }
});

it('names are read as in the program', () => {
  // `JSON.parse` keeps the two apart; for the program both are U+FFFD.
  const record = String.raw`{"\ud800":1,"a":2,"\ud801":3,"\ud83d\ude00":4}`;
  const path = '."\ufffd"';
  expect(acted(record, { op: 'remove', path })).toBe(String.raw`{"a":2,"\ud83d\ude00":4}`);
  expect(acted(record, { op: 'set', path, text: '0' })).toBe(record.replace('3', '0'));
  expect(acted(record, { op: 'rename', path, to: 'b' })).toBe(
    String.raw`{"b":1,"a":2,"b":3,"\ud83d\ude00":4}`,
  );
  expect(acted(record, { op: 'rename', path: 'a', to: '\ufffd' })).toBe('{"\ufffd":2,"\\ud83d\\ude00":4}');
  expect(acted(record, { op: 'set', path: '."😀"', text: '0' })).toBe(record.replace('4', '0'));
  expect(acted(record, { op: 'remove', path: 'a b' })).toBe(record);
});

it.each([
  ['', 'empty line'],
  [' \t\r\n', 'empty line'],
  ['{"a":1,', 'the value is not complete'],
  ['"\\u00', 'the value is not complete'],
  ['-', 'the value is not complete'],
  ['1.', 'the value is not complete'],
  ['tru', 'the value is not complete'],
  ['trux', 'unexpected character'],
  ['truex', 'unexpected character'],
  ['01', 'unexpected character'],
  ['1.x', 'unexpected character'],
  ['{"a":1,}', 'unexpected character'],
  ['[1}', 'unexpected character'],
  ['{a:1}', 'unexpected character'],
  ['[1\u00a0]', 'unexpected character'],
  ['"\\x"', 'escape that JSON does not allow'],
  ['"a\tb"', 'control character in a string'],
  ['1 2', 'text after the end of the value'],
  ['{} x', 'text after the end of the value'],
  [' {"a\u007f":[1.5e+3,true,null,"\\u00e9"]} ', null],
])('a text that is no JSON says why: %j', (text, reason) => {
  expect(faultOf(text)).toBe(reason);
});

// --------------------------------------------------------------------- helpers

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
});

/** A document whose members are given, a list among them as texts. */
const documentOf = (members: Record<string, string | readonly string[]>): SampleFile => ({
  ...{ dir: '/', name: 'test.json', kind: 'json', sizeLabel: '' },
  content: Object.entries(members).map(([key, value]) => {
    if (typeof value === 'string') return { key, value };
    // Room for the largest one in each place: the demo gives every block the same size.
    const bytes = Math.max(1, ...value.map((text) => new TextEncoder().encode(text).length)) + 7;
    const make = (index: number) => ({ text: value[index] as string, valid: true as const });
    return { key, value: { count: value.length, recordBytes: bytes, make } };
  }),
});

function start(samples: SampleFile[], options: DemoOptions = {}) {
  const server = new DemoServer({ samples, ...options });
  const started = { server, tab: connect(server), other: connect(server) };
  tabs.push(started.tab, started.other);
  return started;
}

const openView = async (
  tab: TestTab,
  container: ContainerPath = [],
  text: string | null = null,
  within?: StageFilter[],
): Promise<View> => {
  const spec = text === null ? null : { mode: 'filter' as const, text, ...(within && { within }) };
  return (await tab.ask('view.open', { file: 1, container, spec })).view;
};

/** All records that a view lists, from windows of `count`. */
async function listed(tab: TestTab, view: View, dir: 1 | -1 = 1, count = 50): Promise<ViewRecord[]> {
  const all: ViewRecord[] = [];
  let from: { fraction: number } | { id: RecordId } = { fraction: dir > 0 ? 0 : 1 };
  for (let isFirst = true; ; isFirst = false) {
    const { records, end }: ViewWindowAnswer = await tab.ask('view.window', {
      view: view.id,
      from,
      dir,
      count,
      inclusive: isFirst,
    });
    expect(end).not.toBe('pending');
    if (dir > 0) all.push(...records);
    else all.unshift(...records);
    const last: ViewRecord | undefined = records.at(dir > 0 ? -1 : 0);
    if (end === 'end' || !last) return all;
    from = { id: last.id };
  }
}
const read = async (tab: TestTab, container: ContainerPath = [], file = 1): Promise<ViewRecord[]> => {
  const { view } = await tab.ask('view.open', { file, container, spec: null });
  const records = await listed(tab, view);
  await tab.ask('view.close', { view: view.id });
  return records;
};
const textsOf = (records: readonly ViewRecord[]) => records.map(({ text }) => text.trimEnd());

type Single = Exclude<Change, { kind: 'bulk' }>;
const add = (tab: TestTab, change: Change) => tab.ask('change.add', { file: 1, change });
const bulk = (tab: TestTab, view: View, action: BulkAction) =>
  add(tab, { kind: 'bulk', view: view.id, action });
const namesOf = (tab: TestTab) => tab.events.map(({ ev }) => ev);
const eventsOf = <E extends ServerEvent['ev']>(tab: TestTab, ev: E) =>
  tab.events.filter((event): event is Extract<ServerEvent, { ev: E }> => event.ev === ev);
const countOf = (tab: TestTab, { id }: View): ViewCount | undefined =>
  eventsOf(tab, 'view.count').findLast(({ view }) => view === id);
const counted = async (tab: TestTab, view: View): Promise<Omit<ViewCount, 'view' | 'elapsed'>> => {
  await until(() => countOf(tab, view)?.done === true, 'the end of the count');
  const { view: _, elapsed: __, ...count } = countOf(tab, view) as ViewCount & { ev?: string };
  return count;
};
const refusal = (code: string, message: unknown = expect.any(String)) =>
  expect.objectContaining({ code, message });
const forget = (...all: TestTab[]) => {
  for (const { events } of all) events.length = 0;
};

const LINES = [
  '{"n":0,"tag":"a","items":[{"p":1},{"p":2},{"p":3}]}',
  '{"n": 1, "tag": "b", "o": {"x": 1}}',
  '{"n":2,"tag":"a","items":[]}',
  '[1,2]',
  '{"n":4,"tag":"c"}',
];
const lines = (texts: readonly string[] = LINES) => fileOf(texts);
const brokenLine: SampleRecord = { text: '{"n":', valid: false, reason: 'the value is not complete' };
/** With a broken line at the end. */
function withBroken(): SampleFile {
  const file = lines([...LINES, brokenLine.text]);
  if (Array.isArray(file.content)) throw new Error('it has lines');
  const { make, count } = file.content;
  return { ...file, content: { ...file.content, make: (at) => (at === count - 1 ? brokenLine : make(at)) } };
}
const ORDERS = documentOf({ made: '"today"', meta: '{\n    "count": 3\n  }', orders: LINES.slice(0, 3) });

// --------------------------------------------------------------- single changes

describe('each request of changes', () => {
  it('goes round in a list', async () => {
    const { tab, other } = start([lines()]);
    const ids = (await read(tab)).map(({ id }) => id);
    forget(tab, other);
    const order: string[] = [];
    tab.transport.onMessage((message) => order.push('ev' in message ? message.ev : 'answer'));
    const at = { container: [], id: ids[1] as string };
    expect(await add(tab, { kind: 'set', ...at, path: ['o', 'x'], text: ' [1,\n 2] ' })).toMatchObject({
      seq: 1,
    });
    await settle();
    expect(order).toEqual(['answer', 'changes.updated', 'files.updated']);
    for (const { events } of [tab, other]) {
      expect(events).toEqual([
        {
          ev: 'changes.updated',
          file: 1,
          count: 1,
          rev: 1,
          touched: [ids[1]],
          undoable: true,
          redoable: false,
        },
        { ev: 'files.updated', files: [expect.objectContaining({ id: 1, pending: 1 })] },
      ]);
    }
    order.length = 0;
    await add(tab, { kind: 'rename', ...at, path: ['tag'], to: 'k"' });
    await settle();
    // The other files are as they were.
    expect(order).toEqual(['answer', 'changes.updated']);
    await add(tab, { kind: 'replace', container: [], id: ids[4] as string, text: '{ "z" : 1.0 }' });
    const inserted = await add(tab, {
      kind: 'insert',
      container: [],
      after: ids[0] as string,
      text: '[ 7 ]',
    });
    expect(inserted.id).toBe(`${ids[0]}+1`);
    const copied = await add(tab, { kind: 'duplicate', container: [], id: inserted.id as string });
    expect(copied.id).toBe(`${ids[0]}+2`);
    const first = await add(tab, { kind: 'insert', container: [], after: null, text: '{"a": 1}' });
    expect(first.id).toBe('start+3');
    await add(tab, { kind: 'delete', container: [], id: ids[3] as string });

    const records = await read(other);
    expect(records.map(({ id, number, state, text }) => [id, number, state, text.trimEnd()])).toEqual([
      ['start+3', null, 'inserted', '{"a":1}'],
      [ids[0], 1, undefined, LINES[0]],
      [`${ids[0]}+1`, null, 'inserted', '[7]'],
      [`${ids[0]}+2`, null, 'inserted', '[7]'],
      [ids[1], 2, 'edited', '{"n": 1, "k\\"": "b", "o": {"x": [1, 2]}}'.replaceAll(/([:,]) /g, '$1')],
      [ids[2], 3, undefined, LINES[2]],
      [ids[3], 4, 'deleted', LINES[3]],
      [ids[4], 5, 'edited', '{"z":1.0}'],
    ]);
    expect(records.map(({ at }) => at)).toEqual([0, 0, 0, 0, ...ids.slice(1).map(Number)]);
    expect(records[4]?.changed).toEqual([['k"'], ['o', 'x']]);
    expect(records[7]?.changed).toEqual([[]]);
    expect(records[2]).not.toHaveProperty('changed');
    const whole = await tab.ask('record.get', {
      file: 1,
      container: [],
      record: ids[1] as string,
      path: ['o'],
    });
    expect(whole).toMatchObject({ rev: 7, text: '{"x": [1, 2]}', bytes: 13, valid: true });

    const { changes, ...facts } = await tab.ask('change.list', { file: 1 });
    expect(facts).toEqual({ re: expect.any(Number), rev: 7, undoable: true, redoable: false });
    const one = { container: [], id: ids[1], number: 2 };
    expect(changes).toEqual([
      { seq: 1, kind: 'set', ...one, path: ['o', 'x'], before: '1', after: '[1, 2]' },
      { seq: 2, kind: 'rename', ...one, path: ['tag'], before: 'tag', after: 'k"' },
      { seq: 3, kind: 'replace', container: [], id: ids[4], number: 5, before: LINES[4], after: '{"z":1.0}' },
      { seq: 4, kind: 'insert', container: [], id: `${ids[0]}+1`, number: 1, after: '[7]' },
      { seq: 5, kind: 'duplicate', container: [], id: `${ids[0]}+2`, number: 1, after: '[7]' },
      { seq: 6, kind: 'insert', container: [], id: 'start+3', number: null, after: '{"a":1}' },
      { seq: 7, kind: 'delete', container: [], id: ids[3], number: 4 },
    ]);
  });

  it('goes round in an object and in a long list of a document', async () => {
    const { tab } = start([ORDERS]);
    const [made, meta, orders] = (await read(tab)).map(({ id }) => id) as [string, string, string];
    await add(tab, { kind: 'rename', container: [], id: made, path: [], to: 'at' });
    await add(tab, { kind: 'set', container: [], id: meta, path: ['count'], text: '{"a":[1]}' });
    await add(tab, { kind: 'delete', container: [], id: made });
    const container = [orders];
    const items = (await read(tab, container)).map(({ id }) => id);
    const { id } = await add(tab, { kind: 'insert', container, after: items[0] as string, text: '{"n":9}' });
    // The same item, once by its place in the list and once by its id.
    await add(tab, { kind: 'set', container: [], id: orders, path: [2, 'n'], text: '5' });
    await add(tab, { kind: 'set', container, id: items[1] as string, path: ['tag'], text: '6' });
    const list = await read(tab, container);
    expect(textsOf(list)).toEqual([LINES[0], '{"n":9}', '{"n":5,"tag":6,"o":{"x":1}}', LINES[2]]);
    expect(list.map(({ state }) => state)).toEqual([undefined, 'inserted', 'edited', undefined]);
    expect(list[1]?.id).toBe(id);
    const records = await read(tab);
    expect(records.map(({ key, state }) => [key, state])).toEqual([
      ['at', 'deleted'],
      ['meta', 'edited'],
      ['orders', 'edited'],
    ]);
    // The new item is a part of the list, with its comma.
    expect(records[2]?.changed).toEqual([[2, 'n'], [2, 'tag'], []]);
    const { text } = (await tab.ask('record.get', { file: 1, container: [], record: meta })) as {
      text: string;
    };
    // Four more blanks for each level, as in the text around it.
    expect(text).toBe('{\n    "count": {"a":[1]}\n  }');
    await add(tab, { kind: 'replace', container: [], id: meta, text: '{"a":[1]}' });
    expect(await tab.ask('record.get', { file: 1, container: [], record: meta })).toMatchObject({
      text: '{\n    "a": [\n      1\n    ]\n  }',
    });
    const whole = (await tab.ask('record.get', { file: 1, container: [], record: orders })) as {
      text: string;
    };
    expect(JSON.parse(whole.text)).toEqual(textsOf(list).map((one) => JSON.parse(one)));
    // An edit of the new item goes with it, also when it was made from the record around.
    await add(tab, { kind: 'set', container: [], id: orders, path: [1, 'n'], text: '10' });
    expect(textsOf(await read(tab, container))[1]).toBe('{"n":10}');
    await tab.ask('change.revert', { file: 1, seq: 4 });
    expect(textsOf(await read(tab, container))).toEqual([LINES[0], '{"n":5,"tag":6,"o":{"x":1}}', LINES[2]]);
    await tab.ask('change.undo', { file: 1 });
    const { changes } = await tab.ask('change.list', { file: 1 });
    expect(changes[4]).toMatchObject({ kind: 'set', container: [], id: orders, number: 3, path: [2, 'n'] });
  });

  it.each([
    ['{"l": [ 1 , 2 ]}', '{"l": [ 5 ]}'],
    ['{"l": [\n  1\n]}', '{"l": [\n  5\n]}'],
    ['{"l": [1,2]}', '{"l": [5]}'],
    ['{"l": [ ]}', '{"l": [ 5 ]}'],
  ])('a list that has lost all keeps the space beside its brackets: %j', async (text, expected) => {
    const { tab } = start([
      { ...lines(), name: 'a.json', kind: 'json', content: [{ key: 'k', value: text }] },
    ]);
    const record = await idIn(tab, [], 0);
    const container = [record, 'l'];
    for (const { id } of await read(tab, container)) await add(tab, { kind: 'delete', container, id });
    await add(tab, { kind: 'insert', container, after: null, text: '5' });
    expect(await tab.ask('record.get', { file: 1, container: [], record })).toMatchObject({ text: expected });
  });

  it('a name that a bulk change has brought is taken', async () => {
    const { tab } = start([lines(['{"n":1,"o":2}'])]);
    const container = [await idIn(tab, [], 0)];
    const id = await idIn(tab, container, 1);
    const view = await openAndCount(tab, [], 'n == 1');
    await bulk(tab, view, { op: 'set', path: 'a', text: '3' });
    for (const [at, path] of [
      [{ container, id }, []],
      [{ container: [], id: container[0] as string }, ['o']],
    ] as const) {
      await expect(
        add(tab, { kind: 'rename', ...at, container: [...at.container], path: [...path], to: 'a' }),
      ).rejects.toEqual(refusal('exists', expect.any(String)));
    }
  });

  it('a member that a bulk change has brought keeps its comma', async () => {
    const { tab } = start([lines(['{"n":1,"o":2, "p":3}'])]);
    const record = await idIn(tab, [], 0);
    const members = (await read(tab, [record])).map(({ id }) => id);
    const view = await openAndCount(tab, [], 'n == 1');
    for (const order of [
      [1, 2],
      [2, 1],
    ]) {
      await bulk(tab, view, { op: 'set', path: 'a', text: '4' });
      for (const at of order) {
        await add(tab, { kind: 'delete', container: [record], id: members[at] as string });
      }
      const got = await tab.ask('record.get', { file: 1, container: [], record });
      expect(got).toMatchObject({ text: '{"n":1, "a":4} ' });
      await tab.ask('change.discard', { file: 1 });
    }
  });

  it('a count hears of what has changed in a list while it was gone', async () => {
    const { tab, other } = start([documentOf({ rows: LINES })]);
    const rows = await idIn(tab, [], 0);
    const view = await openAndCount(other, [rows], 'n >= 0');
    const [first = ''] = (await read(tab, [rows])).map(({ id }) => id);
    await add(tab, { kind: 'delete', container: [rows], id: first });
    await add(tab, { kind: 'delete', container: [], id: rows });
    const steps = ['change.discard', 'change.undo', 'change.undo'] as const;
    for (const op of steps) await tab.ask(op, { file: 1 });
    await settle();
    await expectAsNew(other, view, [rows], 'n >= 0');
  });

  it('a name that comes back is a change all the same', async () => {
    const { tab } = start([
      { ...lines(), name: 'a.json', kind: 'json', content: [{ key: 'k', value: '{"a":1,"b":2}' }] },
    ]);
    const record = await idIn(tab, [], 0);
    for (const container of [[], [record]]) {
      const id = await idIn(tab, container, 0);
      const [name = ''] = (await read(tab, container)).map(({ key }) => key);
      for (const to of ['x', name]) await add(tab, { kind: 'rename', container, id, path: [], to });
      expect((await read(tab, container))[0]).toMatchObject({ key: name, state: 'edited' });
      await tab.ask('change.discard', { file: 1 });
    }
  });

  it('changes nothing for the spacing alone', async () => {
    const { tab } = start([lines()]);
    const [, id = ''] = (await read(tab)).map((record) => record.id);
    forget(tab);
    for (const change of [
      { kind: 'replace', text: '{"n":1,"tag":"b","o":{"x":1}}' },
      { kind: 'set', path: ['o'], text: '{ "x":1 }' },
      { kind: 'rename', path: ['o'], to: 'o' },
    ] as const) {
      expect(await add(tab, { container: [], id, ...change } as Single)).toMatchObject({ seq: 0 });
    }
    expect((await read(tab))[1]).not.toHaveProperty('state');
    expect(tab.events).toEqual([]);
    expect((await tab.ask('change.list', { file: 1 })).changes).toEqual([]);
    // The next number is the first one.
    expect(await add(tab, { kind: 'delete', container: [], id })).toMatchObject({ seq: 1 });
  });

  it('says why a change cannot be made', async () => {
    const { tab } = start([withBroken(), { ...ORDERS, name: 'b.json' }]);
    const ids = (await read(tab)).map(({ id }) => id);
    const [first = '', second = '', , list = '', fifth = '', broken = ''] = ids;
    const [made = '', meta = '', orders = ''] = (await read(tab, [], 2)).map(({ id }) => id);
    await add(tab, { kind: 'delete', container: [], id: second });
    forget(tab);
    const at = (id: string) => ({ container: [], id });
    const DELETED = refusal('change_refused', 'Restore the record before editing it');
    const BROKEN = refusal('change_refused', 'This record is not valid JSON. Edit it as a whole.');
    const OBJECT = refusal(
      'change_refused',
      'A new value in an object needs a key. Edit the record around it.',
    );
    const TAKEN = refusal('exists', 'This object has this key already');
    const cases: [number, Change, unknown][] = [
      [1, { kind: 'set', ...at(second), path: ['n'], text: '1' }, DELETED],
      [1, { kind: 'delete', ...at(second) }, DELETED],
      [1, { kind: 'duplicate', ...at(second) }, DELETED],
      [
        1,
        { kind: 'set', container: [second, 'o'], id: `${Number(second) + 20}`, path: [], text: '1' },
        DELETED,
      ],
      [1, { kind: 'set', ...at(broken), path: ['n'], text: '1' }, BROKEN],
      [1, { kind: 'rename', ...at(broken), path: ['n'], to: 'm' }, BROKEN],
      [1, { kind: 'duplicate', ...at(broken) }, BROKEN],
      [1, { kind: 'rename', ...at(first), path: ['n'], to: 'tag' }, TAKEN],
      [2, { kind: 'rename', ...at(made), path: [], to: 'meta' }, TAKEN],
      [2, { kind: 'insert', container: [], after: null, text: '1' }, OBJECT],
      [2, { kind: 'duplicate', ...at(meta) }, OBJECT],
      [1, { kind: 'insert', container: [first], after: null, text: '1' }, OBJECT],
      [
        1,
        { kind: 'replace', ...at(first), text: '{"a":}' },
        refusal('change_refused', 'Not valid JSON: unexpected character'),
      ],
      [1, { kind: 'insert', container: [], after: null, text: '[' }, refusal('change_refused')],
      [1, { kind: 'set', ...at(first), path: ['x', 'y'], text: '1' }, refusal('bad_id')],
      [1, { kind: 'set', ...at(first), path: [0], text: '1' }, refusal('bad_id')],
      [1, { kind: 'set', ...at(list), path: [2], text: '1' }, refusal('bad_id')],
      [1, { kind: 'rename', ...at(list), path: [0], to: 'a' }, refusal('bad_id')],
      [1, { kind: 'rename', ...at(list), path: [], to: 'a' }, refusal('bad_id')],
      [2, { kind: 'rename', ...at(orders), path: [0], to: 'a' }, refusal('bad_id')],
      [2, { kind: 'set', ...at(orders), path: [9], text: '1' }, refusal('bad_id')],
      [1, { kind: 'delete', ...at('77777') }, refusal('bad_id')],
      [1, { kind: 'delete', ...at(`${first}+9`) }, refusal('bad_id')],
      [1, { kind: 'insert', container: [], after: 'start+9', text: '1' }, refusal('bad_id')],
      [1, { kind: 'delete', container: [first, 'none'], id: '0' }, refusal('container_gone')],
      [1, { kind: 'delete', container: [fifth, 'n'], id: '0' }, refusal('container_gone')],
      [9, { kind: 'delete', ...at(first) }, refusal('not_open')],
    ];
    for (const [file, change, reason] of cases) {
      await expect(tab.ask('change.add', { file, change }), JSON.stringify(change)).rejects.toEqual(reason);
    }
    await expect(tab.ask('change.revert', { file: 1, seq: 2 })).rejects.toEqual(
      refusal('change_refused', 'This change is no longer pending'),
    );
    await settle();
    expect(eventsOf(tab, 'changes.updated')).toEqual([]);
    expect(await tab.ask('change.list', { file: 1 })).toMatchObject({ rev: 1, changes: [{ seq: 1 }] });
    // A broken record can be replaced as a whole, or deleted.
    await add(tab, { kind: 'replace', ...at(broken), text: '{"n": 5}' });
    expect((await read(tab)).at(-1)).toMatchObject({ valid: true, state: 'edited', text: '{"n":5}' });
  });

  it('cuts the list, and goes on before it', async () => {
    const { server, tab } = start([lines()]);
    const file = server.file(1);
    const long = JSON.stringify('é'.repeat(1_000));
    for (let n = 0; n <= CHANGE_LIST; n++) {
      server.pending.add(file, { kind: 'insert', container: [], after: null, text: long }, null);
    }
    const { changes, older } = await tab.ask('change.list', { file: 1 });
    expect([changes.length, older, changes[0]?.seq]).toEqual([CHANGE_LIST, 1, 2]);
    const [entry] = changes;
    if (entry?.kind !== 'insert') throw new Error('it is another change');
    expect(entry.after).toBe(`"${'é'.repeat(399)}…`);
    const rest = await tab.ask('change.list', { file: 1, before: 2 });
    expect(rest.changes.map(({ seq }) => seq)).toEqual([1]);
    expect(rest).not.toHaveProperty('older');
  });
});

it('an edit shows from both sides', async () => {
  const { tab, other } = start([lines()]);
  const [first = ''] = (await read(tab)).map(({ id }) => id);
  const container = [first, 'items'];
  const [one = '', two = '', three = ''] = (await read(tab, container)).map(({ id }) => id);
  await openView(other, container);
  // An item that goes leaves the one beside it as it was.
  await add(tab, { kind: 'delete', container, id: one });
  expect((await read(tab, container)).map(({ state }) => state)).toEqual(['deleted', undefined, undefined]);
  await tab.ask('change.undo', { file: 1 });
  await settle();
  forget(other);
  await add(tab, { kind: 'set', container: [], id: first, path: ['items', 1, 'p'], text: '20' });
  await settle();
  // The other tab looks at the list, where the item has an id of its own.
  expect(eventsOf(other, 'changes.updated')[0]?.touched?.toSorted()).toEqual([first, two].toSorted());
  await add(tab, { kind: 'delete', container, id: one });
  const { id: added = '' } = await add(tab, { kind: 'insert', container, after: two, text: '{"p": 25}' });
  await add(tab, { kind: 'set', container, id: added, path: ['p'], text: '26' });
  await add(tab, { kind: 'set', container: [], id: first, path: ['items', 2, 'p'], text: '30' });
  const [record] = await read(tab);
  expect(record?.text.trimEnd()).toBe('{"n":0,"tag":"a","items":[{"p":20},{"p":26},{"p":30}]}');
  // The places of now: two values, and the list from which one has gone and into which one has come.
  expect(record?.changed).toEqual([['items', 0, 'p'], ['items', 2, 'p'], ['items']]);
  const items = await read(tab, container);
  expect(items.map(({ id, state, text, changed, number }) => [id, state, text, changed, number])).toEqual([
    [one, 'deleted', '{"p":1}', undefined, 1],
    [two, 'edited', '{"p":20}', [['p']], 2],
    [added, 'inserted', '{"p":26}', undefined, null],
    [three, 'edited', '{"p":30}', [['p']], 3],
  ]);
  // A deleted item shows what it was, and a new one goes for good.
  await add(tab, { kind: 'delete', container, id: two });
  await add(tab, { kind: 'delete', container, id: added });
  expect((await read(tab, container)).map(({ id, text }) => [id, text])).toEqual([
    [one, '{"p":1}'],
    [two, '{"p":20}'],
    [three, '{"p":30}'],
  ]);
  await add(tab, { kind: 'delete', container, id: three });
  expect(textsOf(await read(tab))[0]).toBe('{"n":0,"tag":"a","items":[]}');
  await add(tab, { kind: 'insert', container, after: three, text: '1' });
  await add(tab, { kind: 'insert', container, after: null, text: '0' });
  await add(tab, { kind: 'insert', container, after: one, text: '2' });
  expect(textsOf(await read(tab))[0]).toBe('{"n":0,"tag":"a","items":[0,2,1]}');
});

it('a new item that stands alone goes for good', async () => {
  const { tab, other } = start([lines(['{"l":[]}', '{"l":[1]}'])]);
  const [empty = '', one = ''] = (await read(tab)).map(({ id }) => id);
  for (const [id, own] of [
    [empty, null],
    [one, 0],
  ] as const) {
    const container = [id, 'l'];
    if (own !== null) await add(tab, { kind: 'delete', container, id: await idIn(tab, container, own) });
    const { id: made = '' } = await add(tab, { kind: 'insert', container, after: null, text: '7' });
    await add(tab, { kind: 'delete', container, id: made });
    expect((await read(tab, container)).filter(({ state }) => state !== 'deleted')).toEqual([]);
    await expect(add(tab, { kind: 'delete', container, id: made })).rejects.toEqual(refusal('bad_id'));
    await openView(other, container);
  }
  await tab.ask('save', { file: 1 });
  expect(textsOf(await read(tab))).toEqual(['{"l":[]}', '{"l":[]}']);
});

it.each<[string, string, Pointed[], number, string]>([
  [
    'a deleted item before it',
    '{"l":[{"p":1},{"p":2},{"p":3}]}',
    [
      ['delete', 0],
      ['set', ['l', 0, 'p'], '99'],
    ],
    1,
    '{"l":[{"p":1},{"p":99},{"p":3}]}',
  ],
  [
    'another name',
    '{"a":1}',
    [
      ['rename', ['a'], 'b'],
      ['set', ['b'], '5'],
    ],
    1,
    '{"a":5}',
  ],
  [
    'a second name',
    '{"a":1}',
    [
      ['rename', ['a'], 'b'],
      ['rename', ['b'], 'c'],
    ],
    1,
    '{"c":1}',
  ],
  [
    'a value that came with it',
    '{"a":{"z":0}}',
    [
      ['set', ['a'], '{"b":1}'],
      ['set', ['a', 'b'], '5'],
    ],
    1,
    '{"a":{"z":0}}',
  ],
  [
    'the same value',
    '{"a":1}',
    [
      ['set', ['a'], '2'],
      ['set', ['a'], '3'],
    ],
    1,
    '{"a":3}',
  ],
  [
    'a value two deep in others',
    '{"a":1}',
    [
      ['set', ['a'], '{"b":1}'],
      ['set', ['a', 'b'], '{"c":1}'],
      ['set', ['a', 'b', 'c'], '7'],
    ],
    2,
    '{"a":{"b":1}}',
  ],
  [
    'a value beside one in the same text',
    '{"a":1}',
    [
      ['set', ['a'], '{"b":1,"c":1}'],
      ['set', ['a', 'b'], '[1,2]'],
      ['set', ['a', 'c'], '7'],
    ],
    2,
    '{"a":{"b":1,"c":7}}',
  ],
])('a change stays with its value when another is taken back: %s', async (_, record, steps, seq, after) => {
  const { tab } = start([lines([record])]);
  const id = await idIn(tab, [], 0);
  for (const step of steps) {
    if (step[0] === 'delete') {
      await add(tab, { kind: 'delete', container: [id, 'l'], id: await idIn(tab, [id, 'l'], step[1]) });
    } else if (step[0] === 'set') {
      await add(tab, { kind: 'set', container: [], id, path: step[1], text: step[2] });
    } else {
      await add(tab, { kind: 'rename', container: [], id, path: step[1], to: step[2] });
    }
  }
  const [before] = textsOf(await read(tab));
  await tab.ask('change.revert', { file: 1, seq });
  expect(textsOf(await read(tab))).toEqual([after]);
  await tab.ask('change.undo', { file: 1 });
  expect(textsOf(await read(tab))).toEqual([before]);
});

it('a change stays with the value that a bulk change has made', async () => {
  const { tab } = start([lines(['{"n":1,"l":[{"p":1},{"p":2},{}]}'])]);
  const id = await idIn(tab, [], 0);
  const container = [id, 'l'];
  await add(tab, { kind: 'delete', container, id: await idIn(tab, container, 0) });
  const view = await openView(tab, [], 'n == 1');
  await counted(tab, view);
  await bulk(tab, view, { op: 'set', path: 'l[].p', text: '{"x":0}' });
  await add(tab, { kind: 'set', container: [], id, path: ['l', 0, 'p', 'x'], text: '7' });
  await add(tab, { kind: 'set', container: [], id, path: ['l', 1, 'p'], text: '8' });
  await tab.ask('change.revert', { file: 1, seq: 1 });
  expect(textsOf(await read(tab))).toEqual(['{"n":1,"l":[{"p":{"x":0}},{"p":{"x":7}},{"p":8}]}']);
});

it('a change rests when another one takes its member away', async () => {
  const { tab } = start([lines(['{"a":1,"b":2}'])]);
  const id = await idIn(tab, [], 0);
  const rename = (from: string, to: string) =>
    add(tab, { kind: 'rename', container: [], id, path: [from], to });
  await rename('b', 'c');
  await rename('a', 'b');
  await add(tab, { kind: 'set', container: [], id, path: ['c'], text: '5' });
  await tab.ask('change.revert', { file: 1, seq: 1 });
  // Only one member can have the name, so the second rename rests, as in the program.
  expect(textsOf(await read(tab))).toEqual(['{"a":1,"b":5}']);
});

it('one of the members with one name is renamed', async () => {
  const { tab } = start([lines(['{"a":1,"a":2,"b":{"c":3,"c":4}}'])]);
  const id = await idIn(tab, [], 0);
  const rename = (path: ValuePath, to: string, nth?: number) =>
    add(tab, { kind: 'rename', container: [], id, path, to, ...(nth !== undefined && { nth }) });
  for (const nth of [0, 3]) await expect(rename(['a'], 'x', nth)).rejects.toEqual(refusal('bad_id'));
  await expect(rename(['a'], 'b', 1)).rejects.toEqual(refusal('exists'));
  await expect(rename(['a'], 'x', -1)).rejects.toEqual(refusal('bad_request'));
  await rename(['a'], 'x', 1);
  await rename(['b', 'c'], 'y', 2);
  expect(textsOf(await read(tab))).toEqual(['{"x":1,"a":2,"b":{"c":3,"y":4}}']);

  // A member that is a record is told by its id, and a number of another one does not fit it.
  const two = [
    { key: 'a', value: '1' },
    { key: 'a', value: '2' },
  ];
  const { tab: page } = start([{ ...documentOf({}), content: two }]);
  const second = await idIn(page, [], 1);
  const named = (to: string, nth?: number) =>
    add(page, {
      ...{ kind: 'rename', container: [], id: second, path: [], to },
      ...(nth !== undefined && { nth }),
    });
  await expect(named('b', 1)).rejects.toEqual(refusal('bad_id'));
  await named('b', 2);
  await named('c');
  expect((await read(page)).map(({ key }) => key)).toEqual(['a', 'c']);
});

it('a request tells what the page has seen', async () => {
  const { tab, other } = start([lines(['[1]', '[2]', '[3]'])]);
  const ids = (await read(tab)).map(({ id }) => id);
  const at = (index: number) => ids[index] as string;
  const revOf = async () => (await tab.ask('change.list', { file: 1 })).rev;
  const seen = await revOf();
  const change = (index: number): Change => ({ kind: 'delete', container: [], id: at(index) });
  const { seq } = await add(other, change(0));
  // A step since then does not matter.
  await tab.ask('change.add', { file: 1, change: change(1), rev: seen });
  await tab.ask('container.find', { file: 1, container: [], record: at(2), path: [], rev: seen });
  await tab.ask('change.revert', { file: 1, seq, rev: seen });
  for (const isSave of [true, false]) {
    if (!isSave) await add(tab, change(1));
    const rev = await revOf();
    const last = (await tab.ask('change.list', { file: 1 })).changes.at(-1)?.seq ?? 0;
    if (isSave) await other.ask('save', { file: 1 });
    else await other.ask('file.reload', { file: 1, drop: rev });
    const { container, record, path } = { container: [], record: at(0), path: [] };
    for (const refused of [
      tab.ask('change.add', { file: 1, change: change(0), rev }),
      tab.ask('change.revert', { file: 1, seq: last, rev }),
      tab.ask('container.find', { file: 1, container, record, path, rev }),
    ]) {
      await expect(refused).rejects.toEqual(refusal('not_open', 'This list is not open'));
    }
    expect((await tab.ask('change.list', { file: 1 })).changes).toEqual([]);
    const now = await revOf();
    await tab.ask('container.find', { file: 1, container, record, path, rev: now });
    // An old page does not say it.
    await tab.ask('container.find', { file: 1, container, record, path });
  }
});

interface History {
  kind: 'lines' | 'object';
  records: (string | [name: string, text: string])[];
  steps: {
    do: 'set' | 'rename' | 'delete' | 'bulk' | 'undo' | 'redo' | 'revert';
    /** The record, or the way to one in a list or an object inside of it. */
    at?: number[];
    path?: ValuePath | string;
    text?: string;
    to?: string;
    nth?: number;
    op?: 'set' | 'remove' | 'rename';
    seq?: number;
    now: (string | [name: string, text: string] | null)[];
    rests: number[];
  }[];
}
const HISTORIES = new URL('../../crates/bigjson-core/tests/edits/histories.json', import.meta.url);

/** What the core has written: see `tests/overlay_histories.rs`. */
it('the histories of the core', async () => {
  const histories = JSON.parse(await readFile(HISTORIES, 'utf8')) as History[];
  expect(histories.length).toBeGreaterThanOrEqual(160);
  for (const [index, { kind, records, steps }] of histories.entries()) {
    const isObject = kind === 'object';
    const content = records.map((one) => ({ key: String(one[0]), value: String(one[1]) }));
    const { tab, server } = start([
      isObject ? { ...documentOf({}), content } : lines(records as readonly string[]),
    ]);
    const ids = (await read(tab)).map(({ id }) => id);
    // The demo has no number twice, and the core counts anew: by the order in which they were made.
    const seqs: number[] = [];
    for (const [at, step] of steps.entries()) {
      const { do: kind, path, text = '', to = '' } = step;
      const where = `history ${index}, step ${at + 1}: ${JSON.stringify(step)}`;
      const list = { file: 1 } as const;
      if (kind === 'undo' || kind === 'redo') {
        await tab.ask(`change.${kind}`, list);
      } else if (kind === 'revert') {
        await tab.ask('change.revert', { ...list, seq: seqs[(step.seq ?? 0) - 1] ?? 0 });
      } else if (kind === 'bulk') {
        const view = await openView(tab, [], 'a or not a');
        await counted(tab, view);
        const action = { op: step.op, path, ...(step.op === 'set' ? { text } : { to }) } as BulkAction;
        seqs.push((await bulk(tab, view, action)).seq);
        await tab.ask('view.close', { view: view.id });
      } else {
        const [first = 0, member] = step.at ?? [];
        const container = member === undefined ? [] : [ids[first] as string];
        const id = member === undefined ? (ids[first] as string) : await idIn(tab, container, member);
        const of = { container, id };
        const way = path as ValuePath;
        const change: Change =
          kind === 'delete'
            ? { kind, ...of }
            : kind === 'set'
              ? { kind, ...of, path: way, text }
              : { kind, ...of, path: way, to, ...(step.nth !== undefined && { nth: step.nth }) };
        seqs.push((await add(tab, change)).seq);
      }
      const now = (await read(tab)).map(({ state, key, text }) =>
        state === 'deleted' ? null : isObject ? [key, text.trim()] : text.trim(),
      );
      expect(now, where).toEqual(step.now);
      const { changes } = server.pending.list(server.file(1));
      const resting = changes.flatMap(({ seq, rests }) => (rests ? [seqs.indexOf(seq) + 1] : []));
      expect(resting, where).toEqual(step.rests);
    }
  }
}, 60_000);

/** Each sets a value in the text of the one before. Each text is looked at once. */
it('many bulk changes inside of each other', async () => {
  const { tab } = start([lines(['{"n":{"x":0},"z":1}'])]);
  const id = await idIn(tab, [], 0);
  const set = (path: ValuePath, text: string) => add(tab, { kind: 'set', container: [], id, path, text });
  const { seq } = await set(['z'], '2');
  const view = await openView(tab, [], 'z == 2');
  await counted(tab, view);
  const levels = 60;
  const path = ['n'];
  const started = performance.now();
  for (let level = 0; level < levels; level++) {
    // With every way to a text each level takes much longer than the last one: that ends here.
    expect(performance.now() - started, `level ${level}`).toBeLessThan(10_000);
    await bulk(tab, view, { op: 'set', path: path.join('.'), text: '{"x":0}' });
    path.push('x');
  }
  await set(path, '5');
  await tab.ask('change.revert', { file: 1, seq });
  const [row] = await read(tab);
  expect(row?.text).toBe(`{"n":${'{"x":'.repeat(levels)}5${'}'.repeat(levels)},"z":1}`);
}, 60_000);

type Pointed = ['delete', number] | ['set', ValuePath, string] | ['rename', ValuePath, string];

it('a list inside a value that is replaced is gone', async () => {
  const { tab, other } = start([lines()]);
  const [first = '', second = ''] = (await read(tab)).map(({ id }) => id);
  const container = [first, 'items'];
  const view = await openView(other, container, 'p > 1');
  await counted(other, view);
  const window = () => listed(other, view);
  const GONE = refusal('container_gone', 'This list is no longer there');
  const undo = () => tab.ask('change.undo', { file: 1 });
  for (const change of [
    { kind: 'set', container: [], id: first, path: ['items'], text: '[{"p":1},{"p":2},{"p":4}]' },
    { kind: 'replace', container: [], id: first, text: '{"items":[]}' },
    { kind: 'delete', container: [], id: first },
  ] as Single[]) {
    expect(await window()).toHaveLength(2);
    await add(tab, change);
    await expect(window()).rejects.toEqual(GONE);
    await settle();
    const reason = change.kind === 'delete' ? refusal('change_refused') : GONE;
    await expect(insertIn(tab, container)).rejects.toEqual(reason);
    // Nothing is there to count.
    expect(countOf(other, view)).toMatchObject({ matched: 0, total: 0, done: true });
    await expect(openView(tab, container)).rejects.toEqual(GONE);
    await expect(tab.ask('profile.get', { file: 1, container })).rejects.toEqual(GONE);
    await undo();
  }
  // A new name does not take the list away. Its path has the name in the file.
  await add(tab, { kind: 'rename', container: [], id: first, path: ['items'], to: 'things' });
  expect(await window()).toHaveLength(2);
  await expect(openView(tab, [first, 'things'])).rejects.toEqual(refusal('container_gone'));
  // Nor does a change beside it.
  await add(tab, { kind: 'delete', container: [], id: second });
  expect(await window()).toHaveLength(2);
});

const insertIn = (tab: TestTab, container: ContainerPath) =>
  add(tab, { kind: 'insert', container, after: null, text: '1' });

it('find gives the path in the file', async () => {
  const { tab } = start([ORDERS]);
  const [, meta = '', orders = ''] = (await read(tab)).map(({ id }) => id);
  const [first = '', second = ''] = (await read(tab, [orders])).map(({ id }) => id);
  const find = async (record: string, path: ValuePath, container: ContainerPath = []) =>
    (await tab.ask('container.find', { file: 1, container, record, path })).container;
  expect(await find(orders, [])).toEqual([orders]);
  expect(await find(orders, [0, 'items', 2])).toEqual([orders, 0, 'items', 2]);
  await add(tab, { kind: 'insert', container: [orders], after: null, text: '{"items":[[]]}' });
  await add(tab, { kind: 'rename', container: [orders], id: first, path: ['items'], to: 'things' });
  await add(tab, {
    kind: 'delete',
    container: [orders, 0, 'items'],
    id: await idIn(tab, [orders, 0, 'items'], 0),
  });
  expect(await find(orders, [1, 'things', 1])).toEqual([orders, 0, 'items', 2]);
  expect(await find(first, ['things', 1], [orders])).toEqual([orders, 0, 'items', 2]);
  const last = await idIn(tab, [orders, 0, 'items'], 2);
  expect(await find(last, [], [orders, 0, 'items'])).toEqual([orders, 0, 'items', 2]);
  await add(tab, { kind: 'rename', container: [], id: meta, path: [], to: 'facts' });
  expect(await find(meta, [])).toEqual([meta]);
  await add(tab, { kind: 'set', container: [orders], id: second, path: ['o'], text: '{"x":{}}' });
  const GONE = refusal('container_gone', 'This list is no longer there');
  await expect(find(orders, [0, 'items'])).rejects.toEqual(GONE); // the new record
  await expect(find(second, ['o', 'x'], [orders])).rejects.toEqual(GONE);
  await expect(find(first, ['n'], [orders])).rejects.toEqual(GONE); // no list
  await expect(find('5', [])).rejects.toEqual(refusal('bad_id'));
});
const idIn = async (tab: TestTab, container: ContainerPath, at: number) =>
  (await read(tab, container))[at]?.id ?? '';

// ---------------------------------------------------------------------- counts

/** A view that has seen the changes says what one says that is opened now. */
async function expectAsNew(
  tab: TestTab,
  view: View,
  container: ContainerPath,
  text: string,
  within?: StageFilter[],
) {
  const fresh = await openView(tab, container, text, within);
  const count = await counted(tab, fresh);
  expect(await counted(tab, view)).toEqual(count);
  const [old, now] = [await listed(tab, view), await listed(tab, fresh)];
  const known = new Set(now.map(({ id }) => id));
  // What is kept, or was listed when it was deleted, is there besides.
  const isBeside = ({ id, kept, state }: ViewRecord) => kept || (state === 'deleted' && !known.has(id));
  expect(old.filter((record) => !isBeside(record))).toEqual(now);
  expect(await listed(tab, view, -1, 3)).toEqual(old);
  expect(now.filter(({ state }) => state !== 'deleted')).toHaveLength(count.matched);
  await tab.ask('view.close', { view: fresh.id });
  return { old, count };
}

const numbered = (count: number) => lines(Array.from({ length: count }, (_, n) => `{"n":${n}}`));

it('counts after a change', async () => {
  const { tab, other } = start([numbered(100)]);
  const view = await openView(tab, [], 'n < 50');
  const REST = [{ text: 'n < 50', rest: true }];
  const rest = await openView(other, [], 'n > 0', REST);
  const ids = (await read(tab)).map(({ id }) => id);
  const check = async () => {
    const one = await expectAsNew(tab, view, [], 'n < 50');
    const two = await expectAsNew(other, rest, [], 'n > 0', REST);
    return [one.count.matched, two.count.matched, one.count.total, one.old.filter(({ kept }) => kept).length];
  };
  expect(await check()).toEqual([50, 50, 100, 0]);
  const set = (at: number, text: string) =>
    add(tab, { kind: 'set', container: [], id: ids[at] as string, path: ['n'], text });
  await set(3, '1000');
  expect(await check()).toEqual([49, 51, 100, 1]);
  await set(70, '7');
  expect(await check()).toEqual([50, 50, 100, 1]);
  await add(tab, { kind: 'delete', container: [], id: ids[4] as string });
  expect(await check()).toEqual([49, 50, 99, 1]);
  const { id = '' } = await add(tab, {
    kind: 'insert',
    container: [],
    after: ids[5] as string,
    text: '{"n":60}',
  });
  // A new record that never matched is not kept.
  expect(await check()).toEqual([49, 51, 100, 1]);
  await add(tab, { kind: 'set', container: [], id, path: ['n'], text: '1' });
  expect(await check()).toEqual([50, 50, 100, 1]);
  await add(tab, { kind: 'delete', container: [], id: ids[3] as string });
  const { old } = await expectAsNew(tab, view, [], 'n < 50');
  // It did not match any more, and a deleted record is never kept.
  expect(old.map((record) => record.id)).not.toContain(ids[3]);
  await tab.ask('change.undo', { file: 1 });
  expect((await listed(tab, view))[3]).toMatchObject({ id: ids[3], kept: true });
  await set(3, '2');
  expect((await listed(tab, view))[3]).not.toHaveProperty('kept');
  await set(3, '99');
  await tab.ask('change.discard', { file: 1 });
  expect(await check()).toEqual([50, 50, 100, 0]);
  await tab.ask('change.undo', { file: 1 });
  // Record 4 was listed, and does not match again.
  expect(await check()).toEqual([50, 50, 100, 1]);
});

it('one edit never restarts a count', async () => {
  const step = new Stepper();
  const { tab } = start([numbered(300)], { filtering: { records: 100, step } });
  const view = await openView(tab, [], 'n >= 0');
  await until(() => countOf(tab, view) !== undefined, 'the first count');
  const [id = ''] = (
    await tab.ask('view.window', {
      ...{ view: view.id, from: { fraction: 0 }, dir: 1, count: 1, inclusive: true },
    })
  ).records.map((record) => record.id);
  step.next();
  await until(() => countOf(tab, view)?.checked === 100, 'the first step');
  await add(tab, { kind: 'set', container: [], id, path: ['n'], text: '-1' });
  expect(countOf(tab, view)).toMatchObject({ checked: 100, matched: 99, done: false });
  for (const checked of [200, 300]) {
    step.next();
    await until(() => countOf(tab, view)?.checked === checked, 'the next step');
  }
  expect(countOf(tab, view)).toMatchObject({ matched: 299, done: true });
  forget(tab);
  await add(tab, { kind: 'delete', container: [], id });
  await tab.ask('change.undo', { file: 1 });
  await settle();
  expect(eventsOf(tab, 'view.count')).toMatchObject([
    { done: true, checked: 299, total: 299, matched: 299 },
    { done: true, checked: 300, total: 300, matched: 299 },
  ]);
  // A new number comes behind the change that it belongs to.
  expect(namesOf(tab).slice(0, 2)).toEqual(['changes.updated', 'view.count']);
});

// ---------------------------------------------------------------- bulk changes

it('a bulk change needs the whole count', async () => {
  const step = new Stepper();
  const { tab } = start([numbered(200)], { filtering: { records: 100, step } });
  const view = await openView(tab, [], 'n < 150');
  const target = tab.lastId();
  const action: BulkAction = { op: 'delete' };
  const COUNTING = refusal('counting', 'Still counting');
  await expect(bulk(tab, view, action)).rejects.toEqual(COUNTING);
  step.next();
  await until(() => countOf(tab, view)?.checked === 100, 'the first step');
  await expect(bulk(tab, view, action)).rejects.toEqual(COUNTING);
  expect(await tab.ask('bulk.preview', { view: view.id, action })).toMatchObject({
    count: 100,
    complete: false,
  });
  await tab.ask('cancel', { target });
  await expect(bulk(tab, view, action)).rejects.toEqual(COUNTING);
  const again = await openView(tab, [], 'n < 150');
  await until(() => countOf(tab, again) !== undefined, 'the first count');
  for (const checked of [100, 200]) {
    step.next();
    await until(() => countOf(tab, again)?.checked === checked, 'a step');
  }
  await bulk(tab, again, action);
  expect(countOf(tab, again)).toMatchObject({ matched: 0, total: 50, done: true });
  await expect(bulk(tab, await openView(tab), action)).rejects.toEqual(refusal('bad_request'));
  // Nothing matches any more.
  expect(await bulk(tab, again, action)).toMatchObject({ seq: 0 });
});

it('a bulk change is made on the records that the count counts', async () => {
  const { tab, other } = start([withBroken()]);
  const ids = (await read(tab)).map(({ id }) => id);
  await add(tab, { kind: 'delete', container: [], id: ids[2] as string });
  const { id: added = '' } = await add(tab, {
    kind: 'insert',
    container: [],
    after: null,
    text: '{"n":9,"tag":"a"}',
  });
  const within = [{ text: 'tag == "b"', rest: true }];
  const view = await openView(tab, [], '$bytes > 0', within);
  const all = await openView(other, [], 'exists(tag)');
  await counted(tab, view);
  await counted(other, all);
  forget(tab, other);
  await bulk(tab, view, { op: 'set', path: 'tag', text: ' {"z": 1.0,\n"y":[ ]} ' });
  const texts = async () => textsOf(await read(tab));
  const NEW = '{"z":1.0,"y":[]}';
  expect(await texts()).toEqual([
    `{"n":9,"tag":${NEW}}`,
    `{"n":0,"tag":${NEW},"items":[{"p":1},{"p":2},{"p":3}]}`,
    ...['{"n":1,"tag":"b","o":{"x":1}}', LINES[2], LINES[3]],
    `{"n":4,"tag":${NEW}}`,
    brokenLine.text,
  ]);
  await settle();
  const touched = [added, ids[0], ids[3], ids[4], ids[5]];
  expect(eventsOf(tab, 'changes.updated')[0]?.touched?.toSorted()).toEqual(touched.toSorted());
  const { changes } = await tab.ask('change.list', { file: 1 });
  expect(changes.at(-1)).toEqual({
    ...{ seq: 3, kind: 'bulk', container: [], count: 5 },
    action: { op: 'set', path: 'tag', text: ' {"z": 1.0,\n"y":[ ]} ' },
    where: { mode: 'filter', text: '$bytes > 0', within },
  });
  // Later ones come on top of it, and it does not reach what is made later.
  await add(tab, { kind: 'set', container: [], id: ids[0] as string, path: ['tag', 'z'], text: '2' });
  await add(tab, { kind: 'duplicate', container: [], id: ids[4] as string });
  await bulk(tab, view, { op: 'rename', path: 'n', to: 'tag' });
  await bulk(tab, view, { op: 'remove', path: 'items[].p' });
  expect(await texts()).toEqual([
    ...['{"tag":9}', '{"tag":0,"items":[{},{},{}]}'],
    ...['{"n":1,"tag":"b","o":{"x":1}}', LINES[2], LINES[3], '{"tag":4}', '{"tag":4}', brokenLine.text],
  ]);
  await expectAsNew(other, all, [], 'exists(tag)');
  // Taken back, the ones after it stay.
  await tab.ask('change.revert', { file: 1, seq: 3 });
  expect((await texts()).slice(0, 2)).toEqual(['{"tag":9}', '{"tag":0,"items":[{},{},{}]}']);
  await bulk(tab, view, { op: 'delete' });
  const records = await read(tab);
  expect(records.map(({ state }) => state)).toEqual([
    ...['deleted', undefined, 'deleted', 'deleted', 'deleted', 'deleted'],
  ]);
  await expectAsNew(tab, view, [], '$bytes > 0', within);
});

it('many records follow in the pace of the count', async () => {
  const { tab, other } = start([numbered(12_000)]);
  const view = await openView(tab, [], 'n >= 0');
  const small = await openView(other, [], 'n < 7000');
  await counted(tab, view);
  await counted(other, small);
  forget(tab, other);
  const matched = async (wanted: number) => {
    await until(() => {
      const count = countOf(other, small);
      return count?.done === true && count.matched === wanted;
    }, `${wanted} matches`);
    expect(await counted(other, small)).toEqual(await counted(tab, await openView(tab, [], 'n < 7000')));
  };
  const kept = async () => {
    const { records } = await other.ask('view.window', {
      ...{ view: small.id, from: { number: 7_000 }, dir: 1, count: 3, inclusive: true },
    });
    return records.map((record) => [record.number, record.kept]);
  };
  await bulk(tab, view, { op: 'set', path: 'n', text: '6999' });
  await settle();
  expect(eventsOf(tab, 'changes.updated')[0]?.touched).toBeNull();
  await matched(12_000);
  // Those that were listed before stay so.
  await tab.ask('change.undo', { file: 1 });
  expect(await kept()).toEqual([
    [7_000, undefined],
    [7_001, true],
    [7_002, true],
  ]);
  await matched(7_000);
  await tab.ask('change.redo', { file: 1 });
  await matched(12_000);
  await tab.ask('change.discard', { file: 1 });
  await matched(7_000);
  expect(await kept()).toEqual([[7_000, undefined]]);
});

it('a bulk change in a zoomed list and in a list of a document', async () => {
  const { tab } = start([ORDERS]);
  const [, , orders = ''] = (await read(tab)).map(({ id }) => id);
  const container = [orders, 0, 'items'];
  const view = await openAndCount(tab, container, 'p > 1');
  await bulk(tab, view, { op: 'set', path: 'p', text: '0' });
  expect(textsOf(await read(tab, container))).toEqual(['{"p":1}', '{"p":0}', '{"p":0}']);
  const items = await openAndCount(tab, [orders], 'exists(n)');
  await bulk(tab, items, { op: 'set', path: 'items[-1].p', text: '[]' });
  await bulk(tab, items, { op: 'rename', path: 'n', to: 'tag' });
  const texts = async () => textsOf(await read(tab, [orders]));
  expect(await texts()).toEqual([
    '{"tag":0,"items":[{"p":1},{"p":0},{"p":[]}]}',
    ...['{"tag":1,"o":{"x":1}}', '{"tag":2,"items":[]}'],
  ]);
  await bulk(tab, await openAndCount(tab, container, 'p == 0'), { op: 'delete' });
  expect((await texts())[0]).toBe('{"tag":0,"items":[{"p":1},{"p":[]}]}');
  const top = await openAndCount(tab, [], '$key == "orders"');
  await bulk(tab, top, { op: 'remove', path: 'n' }); // a list has no members
  expect(await texts()).toHaveLength(3);
  await bulk(tab, top, { op: 'set', path: '.', text: '[]' });
  expect((await read(tab)).at(-1)).toMatchObject({ text: '[]', state: 'edited', changed: [[]] });
  await expect(openView(tab, container)).rejects.toEqual(refusal('container_gone'));
});
const openAndCount = async (tab: TestTab, container: ContainerPath, text: string) => {
  const view = await openView(tab, container, text);
  await counted(tab, view);
  return view;
};

it('a preview shows the first three', async () => {
  const { tab } = start([withBroken()]);
  const ids = (await read(tab)).map(({ id }) => id);
  await add(tab, { kind: 'delete', container: [], id: ids[0] as string });
  const { id = '' } = await add(tab, {
    kind: 'insert',
    container: [],
    after: ids[1] as string,
    text: '{"tag":[1]}',
  });
  const view = await openAndCount(tab, [], '$bytes > 0');
  const preview = async (action: BulkAction) => {
    const { samples, ...facts } = await tab.ask('bulk.preview', { view: view.id, action });
    const tooLarge = action.op === 'delete' ? undefined : 0;
    expect(facts).toMatchObject({ count: 6, complete: true });
    expect(facts.tooLarge).toBe(tooLarge);
    expect(samples.map(({ id, number }) => [id, number])).toEqual([
      [ids[1], 2],
      [id, null],
      [ids[2], 3],
    ]);
    return samples.map(({ before, after }) => [before, after]);
  };
  expect(await preview({ op: 'set', path: 'tag', text: '7' })).toEqual([
    ['"b"', '7'],
    ['[1]', '7'],
    ['"a"', '7'],
  ]);
  expect(await preview({ op: 'set', path: 'o.x', text: '7' })).toEqual([
    ['1', '7'],
    [null, null],
    [null, null],
  ]);
  expect(await preview({ op: 'remove', path: 'tag' })).toEqual([
    ['"b"', null],
    ['[1]', null],
    ['"a"', null],
  ]);
  expect((await preview({ op: 'rename', path: 'tag', to: 'k' }))[0]).toEqual(['"b"', null]);
  expect((await preview({ op: 'set', path: 'tag[]', text: '{}' }))[1]).toEqual(['[1]', '[{}]']);
  expect(await preview({ op: 'set', path: 'tag[-1]', text: 'null' })).toEqual([
    [null, null],
    ['1', 'null'],
    [null, null],
  ]);
  await add(tab, { kind: 'set', container: [], id: ids[1] as string, path: ['tag'], text: 'null' });
  expect((await preview({ op: 'set', path: 'tag[-1]', text: '7' }))[0]).toEqual([null, null]);
  await tab.ask('change.undo', { file: 1 });
  expect((await preview({ op: 'delete' }))[0]).toEqual([LINES[1], null]);
  expect((await preview({ op: 'set', path: 'tag', text: `"${'x'.repeat(500)}"` }))[0]?.[1]).toHaveLength(401);
  for (const [action, message] of [
    [{ op: 'remove', path: 'a b' }, 'Expected a field path such as user.email'],
    [{ op: 'remove', path: '' }, 'Expected a field path such as user.email'],
    [{ op: 'set', path: 'a', text: 'x' }, 'Not valid JSON: unexpected character'],
  ] as [BulkAction, string][]) {
    const REFUSED = refusal('change_refused', message);
    await expect(tab.ask('bulk.preview', { view: view.id, action })).rejects.toEqual(REFUSED);
    await expect(bulk(tab, view, action)).rejects.toEqual(REFUSED);
  }
  // A newer one ends the older one.
  const older = tab.ask('bulk.preview', { view: view.id, action: { op: 'delete' } });
  const newer = tab.ask('bulk.preview', { view: view.id, action: { op: 'delete' } });
  await expect(older).rejects.toEqual(refusal('cancelled'));
  expect((await newer).count).toBe(6);
});

// ----------------------------------------------------------------------- steps

describe('undo and redo walk the states', () => {
  async function steps() {
    const started = start([lines()]);
    const { tab } = started;
    const [first = '', second = '', third = ''] = (await read(tab)).map(({ id }) => id);
    const state = async () => {
      const { changes, undoable, redoable } = await tab.ask('change.list', { file: 1 });
      const records = (await read(tab)).map(({ id, text, state, changed }) => ({ id, text, state, changed }));
      return { records, seqs: changes.map(({ seq }) => seq), undoable, redoable };
    };
    const undo = () => tab.ask('change.undo', { file: 1 });
    const redo = () => tab.ask('change.redo', { file: 1 });
    const set = (id: RecordId, path: ValuePath, text: string) =>
      add(tab, { kind: 'set', container: [], id, path, text });
    return { ...started, ids: { first, second, third }, state, undo, redo, set };
  }

  it('there and back again', async () => {
    const { tab, ids, state, undo, redo, set } = await steps();
    const states = [await state()];
    const { id = '' } = await add(tab, { kind: 'insert', container: [], after: ids.first, text: '1' });
    states.push(await state());
    await set(ids.second, ['o', 'x'], '5');
    states.push(await state());
    await set(id, [], '2');
    states.push(await state());
    await tab.ask('change.revert', { file: 1, seq: 1 });
    states.push(await state());
    expect(states.at(-1)?.seqs).toEqual([2]);
    await tab.ask('change.discard', { file: 1 });
    states.push(await state());
    const flags = (at: number) => ({ undoable: at > 0, redoable: at < states.length - 1 });
    for (let at = states.length - 2; at >= 0; at--) {
      await undo();
      expect(await state()).toEqual({ ...states[at], ...flags(at) });
    }
    for (let at = 1; at < states.length; at++) {
      await redo();
      expect(await state()).toEqual({ ...states[at], ...flags(at) });
    }
  });

  it('a new step ends redo, and nothing to do is no fault', async () => {
    const { tab, ids, state, undo, redo, set } = await steps();
    for (const n of ['2', '3', '4']) await set(ids.third, ['n'], n);
    expect(await state()).toMatchObject({ seqs: [1, 2] }); // the first was no change
    await undo();
    await undo();
    await set(ids.third, ['n'], '5');
    expect(await state()).toMatchObject({ seqs: [3], undoable: true, redoable: false });
    await undo();
    // No number comes twice.
    expect(await set(ids.third, ['n'], '6')).toMatchObject({ seq: 4 });
    await undo();
    await settle();
    forget(tab);
    await undo();
    await tab.ask('change.discard', { file: 1 });
    await redo();
    await redo();
    await settle();
    expect(namesOf(tab)).toEqual(['changes.updated', 'files.updated']);
  });

  it('a change without its target rests', async () => {
    const { tab, ids, state, undo, set } = await steps();
    await set(ids.second, ['o'], '{"b":0}');
    await set(ids.second, ['o', 'b'], '1');
    const text = async () => (await state()).records[1]?.text.trimEnd();
    expect(await text()).toBe('{"n":1,"tag":"b","o":{"b":1}}');
    await tab.ask('change.revert', { file: 1, seq: 1 });
    // The object with the member is not there.
    expect(await text()).toBe('{"n":1,"tag":"b","o":{"x":1}}');
    expect((await state()).seqs).toEqual([2]);
    await undo();
    await set(ids.second, ['o', 'b'], '{"c":1}');
    await set(ids.second, ['o', 'b', 'c'], '2');
    await tab.ask('change.revert', { file: 1, seq: 3 });
    expect(await text()).toBe('{"n":1,"tag":"b","o":{"b":1}}');
    expect((await state()).seqs).toEqual([1, 2, 4]);
    await undo();
    expect(await text()).toBe('{"n":1,"tag":"b","o":{"b":{"c":2}}}');
  });

  it('new records keep their places when one of them is taken back', async () => {
    const { tab, ids, state, undo } = await steps();
    const insert = async (after: RecordId | null, text: string) =>
      (await add(tab, { kind: 'insert', container: [], after, text })).id as string;
    const one = await insert(ids.first, '1');
    const two = await insert(one, '2');
    await insert(two, '3');
    await insert(ids.first, '0');
    const news = async () =>
      (await state()).records.filter((record) => record.state === 'inserted').map(({ text }) => text);
    expect(await news()).toEqual(['0', '1', '2', '3']);
    await tab.ask('change.revert', { file: 1, seq: 2 });
    expect(await news()).toEqual(['0', '1', '3']);
    await undo();
    await tab.ask('change.revert', { file: 1, seq: 1 });
    expect(await news()).toEqual(['0', '2', '3']);
    // No number comes twice.
    expect(await insert(null, '9')).toBe('start+5');
  });
});

// ---------------------------------------------------------------------- limits

it('a request of a wrong form is not read', async () => {
  const { tab } = start([lines()]);
  const id = await idIn(tab, [], 0);
  const at = { container: [], id };
  const view = await openAndCount(tab, [], 'n >= 0');
  const set = { op: 'set', path: 'n', text: '1' };
  const actions = [
    null,
    { op: 'no' },
    { op: 'toString' },
    { ...set, path: 1 },
    { op: 'set', path: 'n' },
    { op: 'rename', path: 'n', to: 1 },
  ];
  const wrong = [
    ...[null, {}, { kind: 'no', ...at }, { kind: 'toString', ...at }],
    ...[
      { kind: 'set', ...at, text: '1' },
      { kind: 'set', ...at, path: ['n'] },
    ],
    ...[
      { kind: 'set', ...at, path: 'n', text: '1' },
      { kind: 'set', ...at, path: [-1], text: '1' },
    ],
    { kind: 'rename', ...at, path: ['n'], to: 1 },
    ...[
      { kind: 'replace', ...at },
      { kind: 'replace', container: [], text: '1' },
    ],
    ...[
      { kind: 'insert', container: [], text: '1' },
      { kind: 'delete', id },
      { kind: 'duplicate', container: [] },
    ],
    ...actions.map((action) => ({ kind: 'bulk', view: view.id, action })),
    { kind: 'bulk', view: 'x', action: set },
  ];
  for (const change of wrong) await expect(add(tab, change as never)).rejects.toEqual(refusal('bad_request'));
  for (const action of actions) {
    const asked = tab.ask('bulk.preview', { view: view.id, action: action as never });
    await expect(asked).rejects.toEqual(refusal('bad_request'));
  }
  for (const one of [
    { container: [], path: 'n' },
    { container: 'n', path: [] },
  ]) {
    const asked = tab.ask('container.find', { file: 1, record: id, ...one } as never);
    await expect(asked).rejects.toEqual(refusal('bad_request'));
  }
  expect((await tab.ask('change.list', { file: 1 })).changes).toEqual([]);
});

it('a bulk change is refused for a view that does not fit it', async () => {
  const two = { ...lines(), name: 'two.jsonl' };
  const { tab } = start([lines(['{"n":1,"l":[1,2]}']), two]);
  const action: BulkAction = { op: 'set', path: 'n', text: '1' };
  const other = await tab.ask('view.open', {
    file: 2,
    container: [],
    spec: { mode: 'filter', text: 'n >= 0' },
  });
  await counted(tab, other.view);
  await expect(bulk(tab, other.view, action)).rejects.toEqual(refusal('not_open'));
  // Its list has gone since.
  const id = await idIn(tab, [], 0);
  const inside = await openAndCount(tab, [id, 'l'], '. >= 0');
  await add(tab, { kind: 'set', container: [], id, path: ['l'], text: '[3]' });
  await counted(tab, inside);
  await expect(bulk(tab, inside, { op: 'delete' })).rejects.toEqual(refusal('container_gone'));
  const nothing = { count: 0, complete: true, samples: [] };
  expect(await tab.ask('bulk.preview', { view: inside.id, action })).toMatchObject(nothing);
});

it('an edit in the first of two members with one name is told by the name', async () => {
  const { tab } = start([lines(['{"o":{"a":1,"a":[2],"b":3}}'])]);
  const id = await idIn(tab, [], 0);
  const container = [id, 'o'];
  const changed = async () => (await read(tab))[0]?.changed;
  await add(tab, { kind: 'set', container, id: await idIn(tab, container, 0), path: [], text: '5' });
  expect(await changed()).toEqual([['o', 'a']]);
  await tab.ask('change.undo', { file: 1 });
  await add(tab, { kind: 'set', container, id: await idIn(tab, container, 1), path: [0], text: '5' });
  expect(await changed()).toEqual([['o', 'a', 0]]);
  await tab.ask('change.undo', { file: 1 });
  // A name that two have after it.
  await add(tab, { kind: 'set', container, id: await idIn(tab, container, 0), path: [], text: '{"x":1}' });
  await add(tab, { kind: 'set', container, id: await idIn(tab, container, 0), path: ['x'], text: '2' });
  expect(await changed()).toEqual([['o', 'a']]);
});

describe('limits are those of the program', () => {
  const quoted = (bytes: number) => `"${'x'.repeat(bytes - 2)}"`;

  it('a text, a name and a duplicate', async () => {
    const { tab } = start([lines()]);
    const ids = (await read(tab)).map(({ id }) => id);
    const at = { container: [], id: ids[0] as string };
    const TOO_LARGE = (bytes: number, limit: number) =>
      refusal('too_large', files.tooLarge(...bytesApart(bytes, limit)));
    const max = LIMITS.rawEdit;
    const kinds: ((text: string) => Single)[] = [
      (text) => ({ kind: 'set', ...at, path: ['n'], text }),
      (text) => ({ kind: 'replace', ...at, text }),
      (text) => ({ kind: 'insert', container: [], after: null, text }),
      (text) => ({ kind: 'rename', container: [], id: ids[1] as string, path: ['tag'], to: text }),
    ];
    for (const kind of kinds) {
      await expect(add(tab, kind(quoted(max + 1)))).rejects.toEqual(TOO_LARGE(max + 1, max));
      expect((await add(tab, kind(quoted(max)))).seq).toBeGreaterThan(0);
    }
    const view = await openAndCount(tab, [], 'tag == "a"');
    const action: BulkAction = { op: 'set', path: 'tag', text: quoted(max + 1) };
    await expect(bulk(tab, view, action)).rejects.toEqual(TOO_LARGE(max + 1, max));
    const long = 'x'.repeat(max + 1);
    for (const one of [
      { op: 'remove', path: long },
      { op: 'rename', path: 'tag', to: long },
    ] as const) {
      await expect(bulk(tab, view, one)).rejects.toEqual(TOO_LARGE(max + 1, max));
    }

    const large = LIMITS.duplicate;
    // The first line gets the one blank that is left over, and it belongs to the record.
    const other = start([lines([quoted(large - 1), quoted(large + 1), '1'])]).tab;
    const [fits, above] = await read(other);
    expect([fits?.bytes, above?.bytes]).toEqual([large, large + 1]);
    const copy = (id = '') => add(other, { kind: 'duplicate', container: [], id });
    expect(await copy(fits?.id)).toMatchObject({ seq: 1 });
    await expect(copy(above?.id)).rejects.toEqual(TOO_LARGE(large + 1, large));
  }, 30_000);

  it('a list that a bulk change sets anew', async () => {
    const large = (bytes: number) => ({
      count: 1,
      recordBytes: bytes,
      make: () => ({ text: '1', valid: true as const }),
    });
    const file = documentOf({ list: ['1'] });
    // Around its one item it has a few more bytes.
    const content = [
      { key: 'fits', value: large(TESTED_BYTES - 100) },
      { key: 'above', value: large(TESTED_BYTES) },
    ];
    const { tab } = start([{ ...file, content } as SampleFile]);
    const view = await openAndCount(tab, [], '$key == "fits" or $key == "above"');
    const preview = (action: BulkAction) => tab.ask('bulk.preview', { view: view.id, action });
    expect(await preview({ op: 'set', path: '.', text: '[]' })).toMatchObject({ count: 2, tooLarge: 1 });
    expect(await preview({ op: 'delete' })).not.toHaveProperty('tooLarge');
    expect(countOf(tab, view)).toMatchObject({ matched: 2, checked: 2, skipped: 0 });
    await bulk(tab, view, { op: 'set', path: '.', text: '[]' });
    expect((await read(tab)).map(({ state }) => state)).toEqual(['edited', undefined]);
  }, 30_000);

  it('the ids that a view keeps', async () => {
    const { tab } = start([lines()]);
    const view = await openView(tab);
    const hint = (count: number) =>
      tab.ask('view.hint', { view: view.id, anchor: null, keep: Array.from({ length: count }, () => '0') });
    await hint(LIMITS.keepIds);
    const tooMany = terminal.messageUnreadable(terminal.tooManyKeptIds);
    await expect(hint(LIMITS.keepIds + 1)).rejects.toEqual(refusal('bad_request', tooMany));
  });

  it('the ids and the ways that are told', async () => {
    const [most, above] = [TOUCHED_IDS, TOUCHED_IDS + 1];
    const items = (count: number) => `{"l":[${Array.from({ length: count }, () => '{"a":1}').join()}]}`;
    const texts = Array.from({ length: above }, () => '{"n":1}');
    const { tab } = start([lines([items(CHANGED_PATHS), items(CHANGED_PATHS + 1), ...texts])]);
    const touched = async (text: string) => {
      const view = await openAndCount(tab, [], text);
      forget(tab);
      await bulk(tab, view, { op: 'set', path: 'n', text: '2' });
      await settle();
      return eventsOf(tab, 'changes.updated')[0]?.touched?.length;
    };
    expect(await touched(`exists(n) and $line <= ${most + 2}`)).toBe(most);
    expect(await touched(`exists(n) and $line <= ${above + 2}`)).toBeUndefined();
    // The one beside a new record is not named.
    for (const [count, told] of [
      [most, most],
      [above, undefined],
    ] as const) {
      const one = start([lines(texts)]).tab;
      for (const { id } of (await read(one)).slice(0, count)) {
        await add(one, { kind: 'insert', container: [], after: id, text: '1' });
      }
      await settle();
      forget(one);
      await one.ask('change.discard', { file: 1 });
      await settle();
      expect(eventsOf(one, 'changes.updated')[0]?.touched?.length).toBe(told);
    }
    await bulk(tab, await openAndCount(tab, [], 'exists(l)'), { op: 'set', path: 'l[].a', text: '2' });
    const [fits, tooMany] = await read(tab);
    expect(fits?.changed).toHaveLength(CHANGED_PATHS);
    expect(tooMany?.changed).toEqual([[]]);

    // The same in the member that a long list is.
    const other = start([documentOf({ list: texts })]).tab;
    const list = [(await read(other))[0]?.id ?? ''];
    const ids = (await read(other, list)).map(({ id }) => id);
    const setFirst = async (count: number) => {
      const view = await openAndCount(other, list, `$line <= ${count}`);
      await bulk(other, view, { op: 'set', path: 'n', text: `${count}` });
      return (await read(other))[0]?.changed;
    };
    expect(ids).toHaveLength(above);
    expect(await setFirst(CHANGED_PATHS)).toHaveLength(CHANGED_PATHS);
    expect(await setFirst(CHANGED_PATHS + 1)).toEqual([[]]);
    // Two in each of a few items.
    const few = await openAndCount(other, list, `$line <= ${CHANGED_PATHS / 2 + 1}`);
    await other.ask('change.discard', { file: 1 });
    await bulk(other, few, { op: 'set', path: 'n', text: '5' });
    expect((await read(other))[0]?.changed).toHaveLength(CHANGED_PATHS / 2 + 1);
    await bulk(other, few, { op: 'set', path: 'm', text: '5' });
    expect((await read(other))[0]?.changed).toEqual([[]]);
  }, 30_000);

  it('the list', async () => {
    const RECORDS = 5_000;
    const { server, tab } = start([numbered(RECORDS)]);
    const file = server.file(1);
    const { container } = server.pending.rowsOf(file, []);
    for (let n = 0; n < PENDING_CHANGES; n++) {
      const { id } = container.record(n % RECORDS);
      server.pending.add(file, { kind: 'set', container: [], id, path: ['n'], text: `${n + 1}` }, null);
    }
    expect(server.pending.count(file)).toBe(PENDING_CHANGES);
    const { id } = container.record(7);
    await expect(add(tab, { kind: 'delete', container: [], id })).rejects.toEqual(
      refusal('change_refused', 'There is no room for more pending changes. Save, or undo some.'),
    );
    await tab.ask('change.undo', { file: 1 });
    await add(tab, { kind: 'delete', container: [], id });
    expect(server.pending.count(file)).toBe(PENDING_CHANGES);
    // All of them go and come in one step.
    await tab.ask('change.discard', { file: 1 });
    await tab.ask('change.undo', { file: 1 });
    expect(server.pending.count(file)).toBe(PENDING_CHANGES);
  }, 60_000);

  it('the bulk changes', async () => {
    const { server, tab } = start([lines()]);
    const view = await openAndCount(tab, [], 'n >= 0');
    const [file, seen] = [server.file(1), server.pending];
    const shown = [...server.tabs].flatMap((one) => [...one.views.values()]).find(({ id }) => id === view.id);
    for (let n = 0; n < BULK_CHANGES; n++) {
      const action: BulkAction = { op: 'set', path: 'n', text: `${n}` };
      seen.add(file, { kind: 'bulk', view: view.id, action }, shown ?? null);
    }
    await expect(bulk(tab, view, { op: 'set', path: 'n', text: '1' })).rejects.toEqual(
      refusal('change_refused', 'There are too many bulk changes. Save, or discard some.'),
    );
    expect(textsOf(await read(tab))[4]).toBe('{"n":999,"tag":"c"}');
    await tab.ask('change.undo', { file: 1 });
    await bulk(tab, view, { op: 'set', path: 'n', text: '1' });
  }, 30_000);

  it('the memory, over all files', async () => {
    expect(new DemoServer({ samples: [] }).pendingBytes).toBe(PENDING_BYTES);
    const two = { ...lines(), name: 'two.jsonl' };
    const { tab } = start([lines(), two], { pendingBytes: 10_000 });
    const insert = (file: number, bytes: number) =>
      tab.ask('change.add', {
        file,
        change: { kind: 'insert', container: [], after: null, text: quoted(bytes) },
      });
    const NO_ROOM = refusal('change_refused');
    await insert(1, 4_000);
    await insert(2, 4_000);
    await expect(insert(1, 2_000)).rejects.toEqual(NO_ROOM);
    // Undo keeps it, for redo.
    await tab.ask('change.undo', { file: 1 });
    await expect(insert(2, 2_000)).rejects.toEqual(NO_ROOM);
    // A new change ends redo, and closing a file gives all of it.
    await insert(1, 100);
    await insert(2, 2_000);
    await expect(insert(1, 4_000)).rejects.toEqual(NO_ROOM);
    await tab.ask('file.close', { file: 2, drop: 2 });
    await insert(1, 4_000);
  });
});

// --------------------------------------------------------------- before a loss

describe('drop is asked for', () => {
  const SESSION = { name: 'one', files: ['/test.jsonl'], state: 'open' as const };
  const LOST = refusal('busy', 'test.jsonl has 1 pending change, which would be lost');

  it.each(['file.close', 'file.reload', 'index.rebuild'] as const)('%s', async (op) => {
    const { server, tab, other } = start([lines()], { sessions: [SESSION] });
    const id = await idIn(tab, [], 0);
    await tab.ask('file.reload', { file: 1 }); // nothing would be lost
    const { rev } = server.file(1);
    await add(tab, { kind: 'delete', container: [], id });
    const view = await openView(other);
    forget(tab);
    await expect(tab.ask(op, { file: 1 })).rejects.toEqual(LOST);
    await expect(tab.ask(op, { file: 1, drop: rev })).rejects.toEqual(LOST);
    await expect(tab.ask(op, { file: 1, drop: rev + 2 })).rejects.toEqual(LOST);
    // Nothing has happened.
    expect((await listed(other, view))[0]?.state).toBe('deleted');
    expect(tab.events.filter(({ ev }) => ev !== 'error')).toEqual([]);
    await tab.ask(op, { file: 1, drop: rev + 1 });
    await expect(listed(other, view)).rejects.toEqual(refusal('not_open'));
    if (op === 'file.close') return;
    expect((await tab.ask('hello', {})).files[0]?.pending).toBe(0);
    expect((await read(tab))[0]).not.toHaveProperty('state');
    // The number of the state never goes down, and no number of a change comes twice.
    expect(server.file(1).rev).toBeGreaterThan(rev + 1);
    const { seq } = await add(tab, { kind: 'delete', container: [], id });
    expect(seq).toBeGreaterThan(rev + 1);
  });

  it('a session that is left', async () => {
    const samples = [lines(), { ...lines(), name: 'b.jsonl' }];
    const { tab, other } = start(samples, { sessions: [{ ...SESSION, files: ['/test.jsonl', '/b.jsonl'] }] });
    const leave = (from: TestTab, force = false) => from.ask('session.open', { session: null, force });
    const ONE = refusal('busy', 'test.jsonl has pending changes. Discard them and switch?');
    const BOTH = refusal(
      'busy',
      'test.jsonl and 1 other file have pending changes. Discard them and switch?',
    );
    const change = (file: number) =>
      tab.ask('change.add', { file, change: { kind: 'insert', container: [], after: null, text: '1' } });
    await change(1);
    // A yes without a question, and one of a tab that was not asked.
    await expect(leave(tab, true)).rejects.toEqual(ONE);
    await expect(leave(other, true)).rejects.toEqual(ONE);
    await change(2);
    await expect(leave(tab, true)).rejects.toEqual(BOTH);
    await change(1);
    await expect(leave(tab, true)).rejects.toEqual(BOTH);
    await expect(tab.ask('session.create', { name: 'x', files: 'none' })).rejects.toEqual(BOTH);
    expect((await tab.ask('hello', {})).files.map(({ pending }) => pending)).toEqual([2, 1]);
    // Nothing is closed for a session of the files that are open.
    await tab.ask('session.create', { name: 'x', files: 'current' });
    expect((await tab.ask('hello', {})).files.map(({ pending }) => pending)).toEqual([2, 1]);
    // The question was about the session before.
    await expect(leave(tab, true)).rejects.toEqual(BOTH);
    expect((await leave(tab, true)).session).toBeNull();
    expect((await tab.ask('hello', {})).files).toEqual([]);
  });

  it('every reason at once, in one question', async () => {
    const { tab } = start([lines()], { sessions: [SESSION], exporting: true });
    const leave = (force = false) => tab.ask('session.open', { session: null, force });
    await add(tab, { kind: 'insert', container: [], after: null, text: '1' });
    const BOTH = refusal(
      'busy',
      'test.jsonl has pending changes, and an export is running. Switch, and lose both?',
    );
    await expect(leave()).rejects.toEqual(BOTH);
    // A change since then is a new question.
    await add(tab, { kind: 'insert', container: [], after: null, text: '2' });
    await expect(leave(true)).rejects.toEqual(BOTH);
    expect((await tab.ask('hello', {})).files[0]?.pending).toBe(2);
    expect((await leave(true)).session).toBeNull();
  });

  it('a question from before a switch says yes to nothing after it', async () => {
    const { server, tab } = start([lines()], { sessions: [SESSION] });
    const make = (name: string, force = false) => tab.ask('session.create', { name, files: 'none', force });
    await add(tab, { kind: 'insert', container: [], after: null, text: '1' });
    await expect(make('a')).rejects.toEqual(refusal('busy', expect.stringContaining('pending changes')));
    await make('a', true);
    server.sessions.isExporting = true;
    await expect(make('b', true)).rejects.toEqual(
      refusal('busy', expect.stringContaining('export is running')),
    );
    await make('b', true);
  });

  it('a yes to stopping a save is a yes to losing its changes', async () => {
    const step = new Stepper();
    const { tab } = start([lines()], { sessions: [SESSION], saving: { steps: 2, step } });
    const leave = (force = false) => tab.ask('session.open', { session: null, force });
    await add(tab, { kind: 'insert', container: [], after: null, text: '1' });
    const saving = tab.ask('save', { file: 1 });
    const target = tab.lastId();
    const stopped = expect(saving).rejects.toEqual(refusal('cancelled'));
    await expect(leave()).rejects.toEqual(refusal('busy', expect.stringContaining('is being saved')));
    await tab.ask('cancel', { target });
    await stopped;
    expect((await leave(true)).session).toBeNull();
  });

  it('a yes about changes does not stop an export that has begun since', async () => {
    const { server, tab } = start([lines()], { sessions: [SESSION] });
    const leave = (force = false) => tab.ask('session.open', { session: null, force });
    await add(tab, { kind: 'insert', container: [], after: null, text: '1' });
    await expect(leave()).rejects.toEqual(refusal('busy', expect.stringContaining('pending changes')));
    server.sessions.isExporting = true;
    await expect(leave(true)).rejects.toEqual(
      refusal('busy', expect.stringContaining('an export is running')),
    );
    expect((await leave(true)).session).toBeNull();
  });
});

it('the demo forgets the changes of a file', async () => {
  const { server, tab } = start([lines(), { ...lines(), name: 'b.jsonl' }]);
  const forget = vi.spyOn(server.pending, 'forget');
  server.readAgain(server.file(1));
  expect(forget).toHaveBeenCalledExactlyOnceWith(1);
  server.closeFile(2);
  expect(forget.mock.calls).toEqual([[1], [2]]);
  await tab.ask('file.reload', { file: 1 });
  expect(forget.mock.calls).toEqual([[1], [2], [1]]);
});

// -------------------------------------------------------------- what leaves it

it('the export has the changes', async () => {
  const step = new Stepper();
  const { tab } = start([withBroken()], { filtering: { records: 1, step } });
  const ids = (
    await tab.ask('view.window', {
      ...{ view: (await openView(tab)).id, from: { fraction: 0 }, dir: 1, count: 9, inclusive: true },
    })
  ).records.map(({ id }) => id);
  await add(tab, { kind: 'delete', container: [], id: ids[0] as string });
  await add(tab, { kind: 'set', container: [], id: ids[1] as string, path: ['n'], text: '100' });
  await add(tab, { kind: 'insert', container: [], after: ids[1] as string, text: '{"n":5,"tag":"new"}' });
  await add(tab, { kind: 'replace', container: [], id: ids[5] as string, text: '{"n":6}' });
  const view = await openView(tab, [], 'n > 3');
  // One that is kept is not written: it matched when the view was opened.
  await add(tab, { kind: 'set', container: [], id: ids[4] as string, path: ['n'], text: '1' });
  const previewed = async (format: 'jsonl' | 'json' | 'csv', query?: string) => {
    let isDone = false;
    const answer = tab
      .ask('export.preview', { view: view.id, format, ...(query && { query }) })
      .finally(() => {
        isDone = true;
      });
    while (!isDone) {
      step.next();
      await new Promise((resolve) => setTimeout(resolve));
    }
    return (await answer).text;
  };
  const EDITED = '{"n": 100, "tag": "b", "o": {"x": 1}}';
  const NEW = '{"n": 5, "tag": "new"}';
  expect((await previewed('jsonl')).split('\n').map((line) => line.trimEnd())).toEqual([
    ...[EDITED, NEW, '{"n":6}', ''],
  ]);
  expect(JSON.parse(`${await previewed('json')}]`)).toEqual(
    [EDITED, NEW, '{"n":6}'].map((one) => JSON.parse(one)),
  );
  expect(await previewed('jsonl', '$.map(r => [$line, r.n])')).toBe('[2,100]\n[null,5]\n[6,6]\n');
  expect(await previewed('csv', '$.map(r => ({n: r.n}))')).toBe('n\r\n100\r\n5\r\n6\r\n');

  // Changes that come while it runs do not reach it.
  const all = await openView(tab);
  // It has begun once it waits for the first step.
  const waits = vi.spyOn(step, 'wait');
  const running = tab.ask('export', { view: all.id, format: 'jsonl' });
  await until(() => waits.mock.calls.length > 0, 'the start of the export');
  step.next();
  await tab.ask('change.discard', { file: 1 });
  let isDone = false;
  void running.finally(() => {
    isDone = true;
  });
  while (!isDone) {
    step.next();
    await new Promise((resolve) => setTimeout(resolve));
  }
  // The file has six records, one more was new and one was deleted.
  expect(await running).toMatchObject({ records: 6, skipped: 0 });
  expect(await tab.ask('changes.export', { file: 1 })).toMatchObject({ download: 'demo' });
});

it('the profile follows a bulk change', async () => {
  const { tab, other } = start([lines()]);
  const fields = async () => {
    const profile = await tab.ask('profile.get', { file: 1, container: [] });
    return profile.fields.map(({ path }) => path).filter((path) => /^\w+$/.test(path));
  };
  expect(await fields()).toEqual(['n', 'tag', 'items', 'o']);
  const view = await openAndCount(tab, [], 'exists(tag)');
  await settle();
  forget(tab, other);
  await add(tab, { kind: 'insert', container: [], after: null, text: '{"new":1}' });
  await settle();
  expect(eventsOf(other, 'profile.ready')).toEqual([]);
  await bulk(tab, view, { op: 'rename', path: 'tag', to: 'k' });
  await settle();
  expect(await fields()).toEqual(['new', 'n', 'k', 'items', 'o']);
  const { completions } = await tab.ask('analyze', { file: 1, container: [], text: '', cursor: 0 });
  expect(completions.map(({ label }) => label)).toContain('k');
  await tab.ask('change.undo', { file: 1 });
  await tab.ask('change.undo', { file: 1 });
  await settle();
  expect(await fields()).toEqual(['n', 'tag', 'items', 'o']);
  const READY = { ev: 'profile.ready', file: 1, container: [] };
  expect(eventsOf(other, 'profile.ready')).toEqual([READY, READY]);
});

// ----------------------------------------------------------------- against a model

/** Numbers that look random and are the same in every run. */
function dice(seed: number): (below: number) => number {
  let state = seed;
  return (below) => {
    state = (Math.imul(state, 1_103_515_245) + 12_345) >>> 0;
    return (state >>> 8) % below;
  };
}

type Json = null | boolean | number | string | Json[] | { [name: string]: Json };
/**
 * A value that can be told from all others. One that is set anew keeps its `id` and gets another
 * `made`: what is inside of it is new.
 */
interface Node {
  id: string;
  made: string;
  is: null | boolean | number | string | Node[] | Map<string, Node>;
  /** Of an item of the list `items`. */
  row?: RecordId;
}
interface Model {
  id: RecordId;
  value: Node;
  isDeleted: boolean;
}
function nodeOf(json: Json, made: string, id = made): Node {
  if (Array.isArray(json)) return { id, made, is: json.map((one, at) => nodeOf(one, made, `${id}/${at}`)) };
  if (json === null || typeof json !== 'object') return { id, made, is: json };
  const members = Object.entries(json).map(
    ([name, one]) => [name, nodeOf(one, made, `${id}/${name}`)] as const,
  );
  return { id, made, is: new Map(members) };
}
const plain = ({ is }: Node): Json => {
  if (Array.isArray(is)) return is.map(plain);
  return is instanceof Map ? Object.fromEntries([...is].map(([name, one]) => [name, plain(one)])) : is;
};
const FILE = 'file';

/** One change of the list, done to these values. */
type Edit = (records: Model[]) => void;

const childrenIn = ({ is }: Node): Node[] =>
  Array.isArray(is) ? is : is instanceof Map ? [...is.values()] : [];
function find(node: Node, goes: (node: Node) => boolean): Node | null {
  if (goes(node)) return node;
  for (const child of childrenIn(node)) {
    const found = find(child, goes);
    if (found) return found;
  }
  return null;
}
const nodeAt = (node: Node, path: ValuePath): Node | undefined =>
  path.reduce<Node | undefined>(
    (one, step) =>
      one?.is instanceof Map
        ? one.is.get(String(step))
        : Array.isArray(one?.is)
          ? one.is[Number(step)]
          : undefined,
    node,
  );

/** Sets a value anew. */
function setTo(node: Node, json: Json, made: string): void {
  Object.assign(node, { made, is: nodeOf(json, made).is });
}

/** Sets a member of an object, or adds it. */
function setIn({ is }: Node, name: string, json: Json, made: string): void {
  if (!(is instanceof Map)) return;
  const old = is.get(name);
  if (old) setTo(old, json, made);
  else is.set(name, nodeOf(json, made));
}

function renameIn(owner: Node, from: string, to: string): void {
  if (!(owner.is instanceof Map) || !owner.is.has(from) || from === to) return;
  const kept = [...owner.is].filter(([name]) => name !== to);
  owner.is = new Map(kept.map(([name, one]) => [name === from ? to : name, one]));
}

describe.each([
  ['lines', 1],
  ['lines', 2],
  ['a list in a document', 4],
] as const)('random changes give the records of a model: %s, %i', (kind, seed) => {
  const roll = dice(seed);
  const pick = <T>(all: readonly T[]): T => all[roll(all.length)] as T;

  it('after each step, from both sides, forward and backward', async () => {
    const texts = Array.from({ length: 70 }, (_, n) =>
      n % 9 === 8
        ? `[${n}, "x"]`
        : `{"n": ${n}, "tag": "${'abc'[n % 3]}", "items": [{"p": 1}, {"p": 2,"q": 0}, {"p": 3}], "o": {"x": ${n}}}`,
    );
    const { tab, other } = start([
      kind === 'lines' ? lines(texts) : documentOf({ made: '1', list: texts, last: '[]' }),
    ]);
    // What a save has written is what the changes made, and more changes go on top of it.
    for (const turns of [30, 20]) await round(tab, other, turns);
  }, 60_000);

  async function round(tab: TestTab, other: TestTab, turns: number): Promise<void> {
    const top: ContainerPath = kind === 'lines' ? [] : [(await read(tab))[1]?.id ?? ''];
    const first = await read(tab, top);
    const ids = first.map(({ id }) => id);
    const inside = (index: number): ContainerPath =>
      kind === 'lines' ? [ids[index] as string, 'items'] : [...top, index, 'items'];

    // The records in the file, with the names of the items.
    const base: Model[] = [];
    for (const [index, id] of ids.entries()) {
      const value = nodeOf(JSON.parse(first[index]?.text ?? '') as Json, FILE);
      const items = nodeAt(value, ['items'])?.is;
      if (Array.isArray(items)) {
        const rows = await read(tab, inside(index));
        for (const [at, item] of items.entries()) item.row = rows[at]?.id ?? '';
      }
      base.push({ id, value, isDeleted: false });
    }
    /** The list of changes, as the program keeps it. */
    let changes: { seq: number; edit: Edit; makes?: RecordId; about?: RecordId }[] = [];
    const undo: (typeof changes)[] = [];
    let redo: (typeof changes)[] = [];
    let model: Model[] = [];
    const play = () => {
      model = structuredClone(base);
      for (const { edit } of changes) edit(model);
    };
    const step = (next: typeof changes) => {
      undo.push(changes);
      redo = [];
      changes = next;
    };
    play();

    // Two that were opened before all changes, and follow them.
    const FILTER = 'n < 40';
    const matching = await openView(tab, top, FILTER);
    const REST = [{ text: 'tag == "a"', rest: true }];
    const rest = await openView(other, top, '', REST);
    const lists = base.flatMap(({ id, value }, index) =>
      Array.isArray(nodeAt(value, ['items'])?.is) ? [{ index, id }] : [],
    );
    const zoomed = lists.slice(0, 3);
    let origins = new Map<RecordId, RecordId | null>();

    const alive = () => model.filter(({ isDeleted }) => !isDeleted);
    /** The list of the file, wherever it is in the record. */
    const itemsIn = (records: Model[], id: RecordId): Node[] | null => {
      const record = records.find((one) => one.id === id && !one.isDeleted);
      const items = record && find(record.value, (one) => one.id === `${FILE}/items` && one.made === FILE);
      return items ? (items.is as Node[]) : null;
    };
    const send = async (
      change: Change,
      about: RecordId | null,
      make: (made: string, id: RecordId) => Edit,
    ) => {
      const { seq, id = '' } = await add(tab, change);
      if (seq === 0) return;
      const makes = change.kind === 'insert' || change.kind === 'duplicate' ? { makes: id } : {};
      step([
        ...changes,
        { seq, edit: make(String(seq), id), ...makes, ...(about?.includes('+') && { about }) },
      ]);
    };
    /** Behind the record `after`, or where that was. */
    const placeBehind = (ids: (RecordId | undefined)[], after: RecordId | null): number => {
      for (let one = after; one !== null; one = origins.get(one) ?? null) {
        const at = ids.indexOf(one);
        if (at >= 0) return at + 1;
      }
      return 0;
    };

    const VALUES = ['7', '"text"', '{"x": 1}', '[1, 2]', '{"p":9,"q":[{}]}', 'null'];
    const change = async () => {
      const record = pick(alive());
      const { id } = record;
      const of = (records: Model[]) => records.find((one) => one.id === id && !one.isDeleted);
      switch (roll(12)) {
        case 0:
        case 1:
        case 2:
        case 3: {
          const json = JSON.parse(pick(VALUES)) as Json;
          const all: ValuePath[] = [];
          const visit = (node: Node, path: ValuePath) => {
            if (path.length > 0) all.push(path);
            if (node.is instanceof Map) {
              for (const [name, one] of node.is) visit(one, [...path, name]);
            } else {
              for (const [at, one] of childrenIn(node).entries()) visit(one, [...path, at]);
            }
          };
          visit(record.value, []);
          if (all.length === 0) return;
          const path = pick(all);
          const last = path.at(-1);
          const target = nodeAt(record.value, path);
          const owner = nodeAt(record.value, path.slice(0, -1)) as Node;
          if (target && typeof last === 'string' && roll(4) === 0) {
            const to = pick(['m', 'tag', 'k k']);
            if (nodeAt(owner, [to])) return;
            const edit: Edit = (records) => {
              const value = of(records)?.value;
              const around = value && find(value, (one) => childrenIn(one).some((is) => is.id === target.id));
              if (!(around?.is instanceof Map)) return;
              const [name = ''] = [...around.is].find(([, one]) => one.id === target.id) ?? [];
              renameIn(around, name, to);
            };
            return send({ kind: 'rename', container: top, id, path, to }, id, () => edit);
          }
          const { made: before } = owner;
          return send({ kind: 'set', container: top, id, path, text: JSON.stringify(json) }, id, (made) => {
            return (records) => {
              const value = of(records)?.value;
              if (!value) return;
              if (target) {
                const found = find(value, (one) => one.id === target.id);
                if (found) setTo(found, json, made);
              } else {
                const found = find(value, (one) => one.id === owner.id && one.made === before);
                if (found) setIn(found, String(last), json, made);
              }
            };
          });
        }
        case 4: {
          const text = pick(VALUES);
          return send({ kind: 'replace', container: top, id, text }, id, (made) => (records) => {
            const one = of(records);
            if (one) setTo(one.value, JSON.parse(text) as Json, made);
          });
        }
        case 5:
        case 6: {
          const isCopy = roll(2) === 0;
          const after = isCopy || roll(4) > 0 ? id : null;
          const value = isCopy ? plain(record.value) : (JSON.parse(pick(VALUES)) as Json);
          const request: Change = isCopy
            ? { kind: 'duplicate', container: top, id }
            : { kind: 'insert', container: top, after, text: JSON.stringify(value) };
          return send(request, null, (made, own) => {
            origins = new Map([...origins, [own, after]]);
            return (records) => {
              const at = placeBehind(
                records.map((one) => one.id),
                after,
              );
              records.splice(at, 0, { id: own, value: nodeOf(value, made), isDeleted: false });
            };
          });
        }
        case 7: {
          const isNew = id.includes('+');
          return send({ kind: 'delete', container: top, id }, id, () => (records) => {
            const at = records.findIndex((one) => one.id === id);
            const one = records[at];
            if (one && isNew) records.splice(at, 1);
            else if (one) one.isDeleted = true;
          });
        }
        case 8:
        case 9: {
          const place = pick(zoomed);
          const items = itemsIn(model, place.id);
          if (!items) return;
          const container = inside(place.index);
          const row = items[roll(Math.max(1, items.length))]?.row;
          const text = pick(VALUES);
          const json = JSON.parse(text) as Json;
          if (row === undefined || roll(3) === 0) {
            const after = row ?? null;
            // What stands before an item in the file is known by its place there.
            return send({ kind: 'insert', container, after, text }, null, (made, own) => {
              origins = new Map([...origins, [own, after]]);
              return (records) => {
                const all = itemsIn(records, place.id);
                const at = placeBehind(all?.map((one) => one.row) ?? [], after);
                all?.splice(at, 0, { ...nodeOf(json, made), row: own });
              };
            });
          }
          if (roll(2) === 0) {
            return send({ kind: 'delete', container, id: row }, row, () => (records) => {
              const all = itemsIn(records, place.id) ?? [];
              const at = all.findIndex((one) => one.row === row);
              if (at < 0) return;
              // Later ones go behind what stood before it.
              if (!origins.has(row)) origins.set(row, all[at - 1]?.row ?? null);
              all.splice(at, 1);
            });
          }
          return send({ kind: 'set', container, id: row, path: [], text }, row, (made) => (records) => {
            const one = itemsIn(records, place.id)?.find((other) => other.row === row);
            if (one) setTo(one, json, made);
          });
        }
        default: {
          await counted(tab, matching);
          const isIn = ({ value, isDeleted }: Model) => {
            const n = nodeAt(value, ['n'])?.is;
            return !isDeleted && value.is instanceof Map && typeof n === 'number' && n < 40;
          };
          const set = new Set(model.filter(isIn).map((one) => one.id));
          if (set.size === 0) return;
          const action = pick<BulkAction>([
            { op: 'set', path: 'o.x', text: '{"s":[1]}' },
            { op: 'set', path: 'items[].p', text: '[0]' },
            { op: 'remove', path: 'tag' },
            { op: 'rename', path: 'n', to: 'o' },
            { op: 'rename', path: 'tag', to: 'm' },
          ]);
          return send({ kind: 'bulk', view: matching.id, action }, null, (seq) => (records) => {
            for (const { id, value, isDeleted } of records) {
              if (!set.has(id) || isDeleted || !(value.is instanceof Map)) continue;
              // Each value that it makes is known by the object in which it is.
              const put = (owner: Node | undefined, name: string, json: Json) =>
                owner && setIn(owner, name, json, `${seq} in ${owner.id}`);
              if (action.op === 'rename') renameIn(value, action.path, action.to);
              else if (action.op === 'remove') value.is.delete(action.path);
              else if (action.op === 'set' && action.path === 'o.x') put(value.is.get('o'), 'x', { s: [1] });
              else {
                const items = value.is.get('items')?.is;
                for (const item of Array.isArray(items) ? items : []) put(item, 'p', [0]);
              }
            }
          });
        }
      }
    };

    const check = async () => {
      const records = await read(tab, top);
      expect(records.map(({ id }) => id)).toEqual(model.map(({ id }) => id));
      expect(records.map(({ text }) => JSON.parse(text) as Json)).toEqual(
        model.map(({ value }) => plain(value)),
      );
      expect(records.map(({ state }) => state === 'deleted')).toEqual(
        model.map(({ isDeleted }) => isDeleted),
      );
      for (const { index, id } of zoomed) {
        const items = itemsIn(model, id);
        if (!items) {
          await expect(read(tab, inside(index))).rejects.toMatchObject({ code: 'container_gone' });
          continue;
        }
        const rows = (await read(tab, inside(index))).filter(({ state }) => state !== 'deleted');
        expect(rows.map((row) => [row.id, JSON.parse(row.text) as Json])).toEqual(
          items.map((item) => [item.row, plain(item)]),
        );
      }
      await expectAsNew(tab, matching, top, FILTER);
      await expectAsNew(other, rest, top, '', REST);
    };

    for (let turn = 0; turn < turns; turn++) {
      const way = roll(10);
      if (way === 0 && undo.length > 0) {
        await tab.ask('change.undo', { file: 1 });
        redo.push(changes);
        changes = undo.pop() as typeof changes;
      } else if (way === 1 && redo.length > 0) {
        await tab.ask('change.redo', { file: 1 });
        undo.push(changes);
        changes = redo.pop() as typeof changes;
      } else if (way === 2 && changes.length > 0) {
        const { seq, makes } = pick(changes);
        await tab.ask('change.revert', { file: 1, seq });
        step(changes.filter((one) => one.seq !== seq && (makes === undefined || one.about !== makes)));
      } else {
        await change();
      }
      play();
      await check();
    }
    expect(undo.length).toBeGreaterThan(5);
    const made = [changes, model] as const;
    await tab.ask('change.discard', { file: 1 });
    changes = [];
    play();
    await check();
    await tab.ask('change.undo', { file: 1 });
    [changes, model] = made;
    await check();
    await expectSaved(tab, other, top);
  }

  /** The file after a save has the records as they looked, at places that fit together. */
  async function expectSaved(tab: TestTab, other: TestTab, top: ContainerPath): Promise<void> {
    const before = (await read(tab, top)).filter(({ state }) => state !== 'deleted');
    const view = await openView(other, top);
    const keep = before.map(({ id }) => id);
    await other.ask('view.hint', { view: view.id, anchor: keep.at(-1) ?? null, keep });
    other.events.length = 0;
    await tab.ask('save', { file: 1 });
    await settle();
    const saved = other.events.flatMap((event) =>
      event.ev === 'save.progress' ? (event.anchors ?? []) : [],
    );
    const anchor = saved.find((one) => one.view === view.id);
    const after = await read(tab, anchor?.container ?? ['gone']);
    expect(textsOf(after)).toEqual(textsOf(before));
    expect(after.some(({ state }) => state)).toBe(false);
    expect(after.map(({ number }) => number)).toEqual(after.map((_, index) => index + 1));
    expect(after.map(({ id }) => id)).toEqual(keep.map((id) => anchor?.ids[id]));
    expect(anchor?.anchor).toBe(after.at(-1)?.id);
    for (const [index, { id, at, bytes }] of after.entries()) {
      expect(id).toBe(String(at));
      const next = after[index + 1]?.at ?? Number.POSITIVE_INFINITY;
      expect(next).toBeGreaterThan(at + (bytes ?? 0));
      if (kind === 'lines' && index + 1 < after.length) expect(next).toBe(at + (bytes ?? 0) + 1);
    }
  }
});

describe('one change is taken back', () => {
  const undo = (tab: TestTab, seq: number) => tab.ask('change.undo', { file: 1, seq });
  const refused = expect.objectContaining({
    code: 'change_refused',
    message: editing.noSuchChange,
  });

  it('by its number, when it is the last step', async () => {
    const { tab } = start([lines()]);
    const before = textsOf(await read(tab));
    const view = await openAndCount(tab, [], 'n >= 0');
    const { seq } = await add(tab, {
      kind: 'bulk',
      view: view.id,
      action: { op: 'set', path: 'n', text: '7' },
    });
    expect(textsOf(await read(tab))).not.toEqual(before);
    await undo(tab, seq);
    expect(textsOf(await read(tab))).toEqual(before);
    // It is undone already.
    await expect(undo(tab, seq)).rejects.toEqual(refused);
    // Done again it keeps its number.
    await tab.ask('change.redo', { file: 1 });
    await undo(tab, seq);
    expect(textsOf(await read(tab))).toEqual(before);
  });

  it('and nothing changes when it is not', async () => {
    const { tab, other } = start([lines()]);
    const [first = '', second = ''] = (await read(tab)).map((record) => record.id);
    const { seq } = await add(tab, { kind: 'delete', container: [], id: first });
    const later = await add(other, { kind: 'delete', container: [], id: second });
    const now = async () => {
      const { changes, rev } = await tab.ask('change.list', { file: 1 });
      return [await read(tab), changes, rev];
    };
    const same = async (number: number) => {
      const before = await now();
      forget(tab);
      await expect(undo(tab, number)).rejects.toEqual(refused);
      await settle();
      expect(tab.events.map(({ ev }) => ev)).toEqual(['error']);
      expect(await now()).toEqual(before);
    };
    await same(seq);
    await same(0);
    await same(later.seq + 1);
    // To revert a change is a step, too, and none that has made one.
    await tab.ask('change.revert', { file: 1, seq });
    await same(seq);
    await same(later.seq);
    await tab.ask('change.undo', { file: 1 });
    await undo(other, later.seq);
    await undo(tab, seq);
    expect((await tab.ask('change.list', { file: 1 })).changes).toEqual([]);
  });

  it('not one of an older state of the file', async () => {
    const { tab, server } = start([lines()]);
    const [id = ''] = (await read(tab)).map((record) => record.id);
    const { seq } = await add(tab, { kind: 'delete', container: [], id });
    server.readAgain(server.file(1));
    await expect(undo(tab, seq)).rejects.toEqual(refused);
  });
});
