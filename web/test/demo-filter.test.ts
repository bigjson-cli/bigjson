// The demo server with a filter: views, windows, counts, the editor, the history
// and the export.
import { expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { compile } from '../src/demo/evaluate.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { isBlank } from '../src/demo/text.ts';
import type {
  PrefsSet,
  ServerEvent,
  View,
  ViewCount,
  ViewRecords,
  ViewWindow,
  ViewWindowAnswer,
} from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { fileOf } from './view.ts';

const GROUPS = ['values', 'missing', 'types', 'formats', 'numbers', 'empties', 'broken', 'large'];

/** `count` lines with the numbers from 0 in `n`. */
const numbered = (count: number, more: (n: number) => object = () => ({})): SampleFile =>
  fileOf(Array.from({ length: count }, (_, n) => JSON.stringify({ n, ...more(n) })));

const openView = async (tab: TestTab, text: string, container: (string | number)[] = []): Promise<View> =>
  (await tab.ask('view.open', { file: 1, container, spec: { mode: 'filter', text } })).view;

const windowOf = (tab: TestTab, view: View, fields: Partial<ViewWindow> = {}): Promise<ViewWindowAnswer> =>
  tab.ask('view.window', {
    ...{ view: view.id, from: { fraction: 0 }, dir: 1, count: 50, inclusive: true },
    ...fields,
  });

const eventsOf = <E extends ServerEvent['ev']>(tab: TestTab, ev: E) =>
  tab.events.filter((event): event is Extract<ServerEvent, { ev: E }> => event.ev === ev);
const counts = (tab: TestTab): ViewCount[] => eventsOf(tab, 'view.count');
const late = (tab: TestTab): ViewRecords[] => eventsOf(tab, 'view.records');
const lastCount = async (tab: TestTab): Promise<ViewCount> => {
  await until(() => counts(tab).at(-1)?.done === true, 'the end of the count');
  return counts(tab).at(-1) as ViewCount;
};
const numbersIn = ({ records }: Pick<ViewWindowAnswer, 'records'>): number[] =>
  records.map(({ text }) => (JSON.parse(text) as { n: number }).n);

/** A server whose passes go on when the test says so, 100 records at a time. */
function stepped(options: DemoOptions): { tab: TestTab; step: Stepper } {
  const step = new Stepper();
  return { tab: connect(new DemoServer({ ...options, filtering: { records: 100, step } })), step };
}

it('a filtered window holds only matches', async () => {
  const tab = connect();
  const view = await openView(tab, 'level == "error"');
  expect(view).toMatchObject({ kind: 'list', records: 1_000_000 });
  for (const [fraction, dir] of [
    [0, 1],
    [1, -1],
  ] as const) {
    const answer = await windowOf(tab, view, { from: { fraction }, dir });
    expect(answer.records).toHaveLength(50);
    expect(answer.end).toBeNull();
    expect(answer.checked).toBeGreaterThan(50);
    const levels = answer.records.map(({ text }) => (JSON.parse(text) as { level: string }).level);
    expect(new Set(levels)).toEqual(new Set(['error']));
    const places = answer.records.map(({ at }) => at);
    expect(places).toEqual(places.toSorted((a, b) => a - b));
  }
  tab.transport.close();
});

it('a refused text has its span', async () => {
  const tab = connect(new DemoServer({ samples: [numbered(10)] }));
  const older = await openView(tab, 'n > 5');
  await expect(openView(tab, 'level ==')).rejects.toMatchObject({
    code: 'filter',
    message: 'Expected a value after "=="',
    span: { start: 8, end: 8 },
  });
  await expect(openView(tab, 'a matches /(/ or b')).rejects.toMatchObject({
    code: 'regex',
    span: { start: 10, end: 13 },
  });
  expect(numbersIn(await windowOf(tab, older))).toEqual([6, 7, 8, 9]);
});

it('a sparse search reports how far it is', async () => {
  const { tab, step } = stepped({ samples: [numbered(500)] });
  const view = await openView(tab, 'n == 499');
  const answer = await windowOf(tab, view);
  expect(answer).toMatchObject({ records: [], end: 'pending', checked: 100 });
  for (let checked = 200; checked < 500; checked += 100) {
    step.next();
    await until(() => late(tab).at(-1)?.checked === checked, 'the progress');
  }
  step.next();
  await until(() => late(tab).at(-1)?.end === 'end', 'the record');
  expect(late(tab).map(({ checked, end, records }) => [checked, end, records.length])).toEqual([
    [200, 'pending', 0],
    [300, 'pending', 0],
    [400, 'pending', 0],
    [500, 'end', 1],
  ]);
  expect(numbersIn(late(tab).at(-1) as ViewRecords)).toEqual([499]);
});

it('a count can be stopped', async () => {
  const { tab, step } = stepped({ samples: [numbered(500)] });
  const view = await openView(tab, 'n >= 0');
  const target = tab.lastId();
  step.next();
  await until(() => counts(tab).at(-1)?.checked === 100, 'the first step');
  await tab.ask('cancel', { target });
  const stopped = counts(tab).at(-1) as ViewCount;
  expect(stopped).toMatchObject({
    view: view.id,
    cancelled: true,
    done: false,
    matched: 100,
    share: expect.any(Number),
  });
  step.next();
  const { records } = await windowOf(tab, view, { from: { fraction: 1 }, dir: -1, count: 3 });
  expect(records).toHaveLength(3);
  await tab.ask('cancel', { target }); // stopped already
  expect(counts(tab).at(-1)).toBe(stopped);
});

it('the first count follows the answer', async () => {
  const tab = connect();
  const messages: string[] = [];
  tab.transport.onMessage((message) => messages.push('ev' in message ? message.ev : `answer ${message.re}`));
  await openView(tab, 'level == "error"');
  await until(() => messages.length > 1, 'the count');
  expect(messages.slice(0, 2)).toEqual([`answer ${tab.lastId()}`, 'view.count']);
  tab.transport.close();
});

it('suggestions are those of the rules', async () => {
  const tab = connect();
  const { suggestions } = await tab.ask('profile.get', { file: 1, container: [] });
  expect(suggestions.length).toBeGreaterThan(14);
  for (const { text } of suggestions) expect(() => compile(text), text).not.toThrow();
  const places = suggestions.map(({ group }) => GROUPS.indexOf(group));
  expect(places).toEqual(places.toSorted((a, b) => a - b));
  expect(new Set(suggestions.map(({ group }) => group)).size).toBeGreaterThan(5);
  expect(suggestions.every(({ share }) => share > 0 && share <= 1)).toBe(true);
  expect(suggestions.some(({ text }) => text.includes('[]'))).toBe(false);
  expect(suggestions.filter(({ field }) => field === 'level').map(({ text }) => text)).toContain(
    'level == "error"',
  );
});

it('the share of a suggestion is what its condition finds', async () => {
  const file = numbered(200, (n) => ({
    ...(n % 4 && { even: n % 2 === 0 }),
    level: n % 50 ? 'info' : 'error',
    mail: n % 20 ? `u${n}@example.com` : 'none',
    mixed: n % 10 ? n : 'x',
    nothing: n % 5 ? '' : null,
    list: n % 3 ? [n] : [],
  }));
  const tab = connect(new DemoServer({ samples: [file] }));
  const { suggestions } = await tab.ask('profile.get', { file: 1, container: [] });
  expect(suggestions.map(({ text }) => text)).toEqual(
    expect.arrayContaining([
      'level == "error"',
      'missing(even)',
      'mixed is string',
      'not (mail is email)',
      'n > 190',
      'n == 0',
      'nothing == null',
      'nothing == ""',
      'len(list) == 0',
    ]),
  );
  for (const { text, share } of suggestions) {
    await openView(tab, text);
    const { matched } = await lastCount(tab);
    expect([text, share]).toEqual([text, matched / 200]);
  }
});

it('a window that ends in the middle goes on', async () => {
  const tab = connect(new DemoServer({ samples: [numbered(100)] }));
  const view = await openView(tab, 'n < 7');
  const first = await windowOf(tab, view, { count: 5 });
  expect([numbersIn(first), first.end]).toEqual([[0, 1, 2, 3, 4], null]);
  const from = (window: ViewWindowAnswer) => ({ id: window.records.at(-1)?.id ?? '' });
  const second = await windowOf(tab, view, { from: from(first), inclusive: false, count: 2 });
  expect([numbersIn(second), second.end]).toEqual([[5, 6], null]);
  const third = await windowOf(tab, view, { from: from(second), inclusive: false });
  expect(third).toMatchObject({ records: [], end: 'end', checked: 93 });
  expect(await windowOf(tab, view, { count: 0 })).toMatchObject({ records: [], end: null });
});

it('a search can start at a record that does not match', async () => {
  const tab = connect(new DemoServer({ samples: [numbered(100)] }));
  const all = (await tab.ask('view.open', { file: 1, container: [], spec: null })).view;
  const id = (await windowOf(tab, all, { from: { number: 56 }, count: 1 })).records[0]?.id ?? '';
  const view = await openView(tab, 'n in [10, 50, 60, 90]');
  const find = async (from: ViewWindow['from'], dir: 1 | -1, inclusive = true) =>
    numbersIn(await windowOf(tab, view, { from, dir, inclusive, count: 1 }));
  expect(await find({ id }, 1)).toEqual([60]);
  expect(await find({ id }, -1)).toEqual([50]);
  expect(await find({ number: 61 }, 1)).toEqual([60]);
  expect(await find({ number: 61 }, 1, false)).toEqual([90]);
  expect(await find({ number: 61 }, -1, false)).toEqual([50]);
  expect(await find({ fraction: 0 }, 1)).toEqual([10]);
  expect(await find({ fraction: 1 }, -1)).toEqual([90]);
  await expect(find({ id: '1' }, 1)).rejects.toMatchObject({ code: 'bad_id' });
});

it('an empty filter is none', async () => {
  const tab = connect(new DemoServer({ samples: [numbered(10)] }));
  const view = await openView(tab, ' \n');
  expect(await windowOf(tab, view)).toMatchObject({ end: 'end', checked: 0 });
  await settle();
  expect(tab.events).toEqual([]);
});

it('what is blank is what the program calls blank', async () => {
  // `White_Space` of Unicode, as `char::is_whitespace` in Rust. JavaScript's `trim` takes
  // U+FEFF too, and leaves U+0085.
  const RUST = [0x85, 0xa0, 0x1680, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000, 0x20, 9, 10, 11, 12, 13];
  for (let code = 0x2000; code <= 0x200a; code++) RUST.push(code);
  const all = Array.from({ length: 0x110000 }, (_, code) => code);
  const isBlankHere = (code: number) => isBlank(String.fromCodePoint(code));
  expect(all.filter(isBlankHere)).toEqual(RUST.toSorted((a, b) => a - b));

  const tab = connect(new DemoServer({ samples: [numbered(10)] }));
  const either = [...RUST, ...all.filter((code) => String.fromCodePoint(code).trim() === '')];
  for (const code of new Set(either)) {
    const text = String.fromCodePoint(code).repeat(2);
    await tab.ask('prefs.set', { key: 'historyClear', value: {} });
    await tab.ask('prefs.set', { key: 'historyUse', value: text });
    const { history } = await tab.ask('prefs.get', {});
    expect([code, history.length]).toEqual([code, RUST.includes(code) ? 0 : 1]);
    const opened = openView(tab, text);
    if (RUST.includes(code)) expect(await opened).toMatchObject({ records: 10 });
    else await expect(opened).rejects.toMatchObject({ code: 'filter' });
  }
});

it('the last count has the whole', async () => {
  const lines = Array.from({ length: 5_000 }, (_, n) => `{"n":${n}}`);
  const file = fileOf(lines);
  if (Array.isArray(file.content)) throw new Error('no list');
  const { make } = file.content;
  file.content.make = (n) =>
    n % 1_000 === 0 ? { text: `{"n":${n}`, valid: false, reason: 'the value is not complete' } : make(n);
  const tab = connect(new DemoServer({ samples: [file] }));
  await openView(tab, '$valid == false or n < 10');
  const count = await lastCount(tab);
  // 0 is broken, so 1 to 9 match by their number.
  expect(count).toMatchObject({ matched: 14, checked: 5_000, total: 5_000, share: 1, broken: 5, skipped: 0 });
  expect(count).not.toHaveProperty('cancelled');
  expect(count.ticks).toHaveLength(1_024);
  expect(count.ticks.reduce((sum, hits) => sum + hits)).toBe(14);
});

it('a filter works on the members of an object', async () => {
  const tab = connect(new DemoServer());
  const { view } = await tab.ask('view.open', {
    ...{ file: 2, container: [] },
    spec: { mode: 'filter', text: '. is object or . is string' },
  });
  const { records } = await windowOf(tab, view);
  expect(records.map(({ key }) => key)).toEqual(['generated_at', 'meta']);
  // The long list is above 64 MiB.
  expect(await lastCount(tab)).toMatchObject({ matched: 2, skipped: 1, total: 3 });
});

it('a filter in a document waits for its index', async () => {
  vi.useFakeTimers();
  try {
    const tab = connect(new DemoServer({ indexing: { steps: 4, every: 10 } }));
    const answer = tab.ask('view.open', {
      ...{ file: 2, container: [] },
      spec: { mode: 'filter', text: '$line == 3' },
    });
    await vi.advanceTimersByTimeAsync(2);
    const { view } = await answer;
    const window = windowOf(tab, view);
    await vi.advanceTimersByTimeAsync(2);
    expect(await window).toMatchObject({ end: 'pending' });
    expect(counts(tab).at(-1)).toMatchObject({ done: false, total: null });
    await vi.advanceTimersByTimeAsync(200);
    expect(late(tab).at(-1)?.end).toBe('end');
    expect(counts(tab).at(-1)).toMatchObject({ done: true, matched: 1, total: 3 });
  } finally {
    vi.useRealTimers();
  }
});

it('a closed view is not counted any more', async () => {
  const { tab, step } = stepped({ samples: [numbered(500)] });
  const view = await openView(tab, 'n >= 0');
  step.next();
  await until(() => counts(tab).at(-1)?.checked === 100, 'the first step');
  await tab.ask('view.close', { view: view.id });
  const { length } = counts(tab);
  step.next();
  await settle();
  expect(counts(tab)).toHaveLength(length);
});

it('the editor is answered', async () => {
  const tab = connect(
    new DemoServer({ samples: [numbered(200, (n) => ({ level: n % 9 ? 'info' : 'error' }))] }),
  );
  const analyze = (text: string, cursor = text.length) =>
    tab.ask('analyze', { file: 1, container: [], text, cursor });
  const whole = await analyze('level == "error" and $line > 5');
  expect(whole.error).toBeNull();
  expect(whole.tokens.map(({ type }) => type)).toEqual([
    'field',
    'op',
    'string',
    'keyword',
    'meta',
    'op',
    'number',
  ]);
  expect(whole.tokens[2]).toEqual({ start: 9, end: 16, type: 'string' });
  expect((await analyze('level ==')).error).toEqual({
    ...{ start: 8, end: 8 },
    message: 'Expected a value after "=="',
  });
  expect(await analyze('  ')).toMatchObject({ tokens: [], error: null });

  const labels = async (text: string) => (await analyze(text)).completions.map(({ label }) => label);
  expect((await analyze('le')).completions[0]).toEqual({
    ...{ label: 'level', kind: 'field', detail: 'str · 100%', insert: 'level ', from: 0, to: 2 },
  });
  expect(await labels('le')).toEqual(['level', 'len(value)']);
  expect(await labels('level ')).toEqual([
    '==',
    '!=',
    'contains',
    'startswith',
    'endswith',
    'matches',
    'in',
    'is',
    '== null',
  ]);
  expect((await analyze('level')).completions[0]).toMatchObject({ insert: ' == ', from: 5, to: 5 });
  expect((await analyze('level == ')).completions).toMatchObject([
    { label: '"info"', detail: '88.5%', kind: 'value' },
    { label: '"error"', detail: '11.5%' },
  ]);
  expect((await analyze('level in ')).completions[0]?.insert).toBe('["info"]');
  expect((await analyze('n > ')).completions.map(({ detail }) => detail)).toEqual([
    'minimum',
    'median',
    'p95',
    'maximum',
  ]);
  expect(await labels('level is em')).toEqual(['email', 'empty']);
  expect(await labels('n > 5 a')).toEqual(['and']);
  expect(await labels('$l')).toEqual(['$line']);
});

it('a newer text ends the older one', async () => {
  const slow = new DemoServer({ delay: ({ op }) => (op === 'analyze' ? 20 : 0) });
  const tab = connect(slow);
  const analyze = (text: string) => tab.ask('analyze', { file: 1, container: [], text, cursor: 0 });
  const older = expect(analyze('a')).rejects.toMatchObject({ code: 'cancelled' });
  expect((await analyze('b == 1')).tokens).toHaveLength(3);
  await older;
});

it('the history changes in steps', async () => {
  const tab = connect(new DemoServer({ samples: [] }));
  const history = async () =>
    (await tab.ask('prefs.get', {})).history.map(({ text, starred }) => `${text}${starred ? '*' : ''}`);
  const use = (value: string) => tab.ask('prefs.set', { key: 'historyUse', value });
  const star = (text: string, starred: boolean) =>
    tab.ask('prefs.set', { key: 'historyStar', value: { text, starred } });
  for (const text of ['a', 'b', 'a']) await use(text);
  expect(await history()).toEqual(['a', 'b']);
  await star('b', true);
  await star('x', true);
  expect(await history()).toEqual(['a', 'b*']);
  await use('b');
  expect(await history()).toEqual(['b*', 'a']);
  await expect(use('x'.repeat(1024 * 1024 + 1))).rejects.toMatchObject({
    ...{ code: 'filter', message: 'This filter is too long' },
  });
  for (let n = 0; n < 201; n++) await use(`${n}`);
  const long = await history();
  expect([long.length, long[0], long.at(-2), long.at(-1)]).toEqual([201, '200', '1', 'b*']);
  await tab.ask('prefs.set', { key: 'historyClear', value: {} });
  expect(await history()).toEqual(['b*']);
  await star('b', false);
  expect(await history()).toEqual(['b']);
});

it('the history has room for 4 MiB of text', async () => {
  const tab = connect(new DemoServer({ samples: [] }));
  const history = async () => (await tab.ask('prefs.get', {})).history.map(({ text }) => text[0]);
  const MIB = 1024 * 1024;
  const use = (letter: string, length = MIB) =>
    tab.ask('prefs.set', { key: 'historyUse', value: letter.repeat(length) });
  const star = (letter: string, starred: boolean) =>
    tab.ask('prefs.set', { key: 'historyStar', value: { text: letter.repeat(MIB), starred } });
  await use(' ', 3);
  expect(await history()).toEqual([]);
  for (const letter of 'abcde') await use(letter);
  expect(await history()).toEqual(['e', 'd', 'c', 'b']); // the oldest went
  await use('f', 1);
  expect(await history()).toEqual(['f', 'e', 'd', 'c']);
  await use('b');
  expect(await history()).toEqual(['b', 'f', 'e', 'd']);
  await star('d', true);
  await use('g');
  expect(await history()).toEqual(['g', 'b', 'f', 'd']); // the one with a star stays
  for (const letter of 'gb') await star(letter, true);
  await use('h');
  await star('h', true);
  const full = { code: 'filter', message: 'The filter history is full. Remove a starred filter first.' };
  await expect(use('i', 1)).rejects.toMatchObject(full);
  expect(await history()).toEqual(['h', 'g', 'b', 'd']);
  await use('d'); // one with a star needs no more room
  expect(await history()).toEqual(['d', 'h', 'g', 'b']);
});

it('an export with a query or as a table is refused for now', async () => {
  const tab = connect(new DemoServer({ samples: [numbered(3)] }));
  const { id: view } = await openView(tab, 'n < 20');
  const refused = { code: 'internal', message: 'This version of bigjson cannot do this yet.' };
  for (const field of [
    ...[{ format: 'csv' }, { format: 'tsv' }, { query: '$.map(' }, { query: '$' }],
    ...[{ missing: 'omit' }, { missing: { value: 'null' } }, { guard: true }, { excel: true }],
  ] as const) {
    await expect(tab.ask('export', { view, format: 'jsonl', ...field })).rejects.toMatchObject(refused);
  }
});

it('a history of queries is refused for now', async () => {
  const server = new DemoServer({ samples: [] });
  const tab = connect(server);
  const refused = { code: 'internal', message: 'This version of bigjson cannot do this yet.' };
  const all = async () => {
    for (const change of [
      { key: 'queryUse', value: '$.map(r => r)' },
      { key: 'queryStar', value: { text: '$', starred: true } },
      { key: 'queryClear', value: {} },
    ] as const) {
      await expect(tab.ask('prefs.set', change)).rejects.toMatchObject(refused);
    }
    // Neither history can be set as a whole.
    for (const key of ['history', 'queries']) {
      const change = { key, value: [{ text: '$', starred: false }] } as unknown as PrefsSet;
      await expect(tab.ask('prefs.set', change)).rejects.toMatchObject({ code: 'bad_request' });
    }
    expect(await tab.ask('prefs.get', {})).toMatchObject({ history: [], queries: [] });
  };
  await all();
  await tab.ask('session.create', { name: 'a', files: 'current' });
  await all();
});

it('an export tells what it wrote', async () => {
  const file = numbered(500);
  if (Array.isArray(file.content)) throw new Error('no list');
  const { make } = file.content;
  file.content.make = (n) =>
    n === 7 ? { text: '{"n":7', valid: false, reason: 'the value is not complete' } : make(n);
  const { tab, step } = stepped({ samples: [file] });
  const view = await openView(tab, '$valid == false or n < 20');
  const go = setInterval(() => step.next());
  try {
    const { id } = view;
    const path = '/tmp/matches.jsonl';
    expect(await tab.ask('export', { view: id, format: 'jsonl' })).toMatchObject({
      ...{ records: 20, skipped: 0, failed: 0, download: 'demo' },
    });
    expect(await tab.ask('export', { view: id, format: 'json', path })).toMatchObject({
      ...{ records: 19, skipped: 1, failed: 0, path },
    });
    await expect(tab.ask('export', { view: id, format: 'json', path })).rejects.toMatchObject({
      code: 'exists',
    });
    const again = tab.ask('export', { view: id, format: 'json', path, overwrite: true });
    expect(await again).toMatchObject({ records: 19, path });
    const onItself = tab.ask('export', { view: id, format: 'json', path: '/test.jsonl', overwrite: true });
    await expect(onItself).rejects.toMatchObject({ code: 'write_failed' });
  } finally {
    clearInterval(go);
  }
  const stopped = expect(tab.ask('export', { view: view.id, format: 'jsonl' })).rejects.toMatchObject({
    code: 'cancelled',
  });
  await tab.ask('cancel', { target: tab.lastId() });
  await stopped;
});
