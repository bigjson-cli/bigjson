// The demo server with a filter: views, windows, counts, the editor, the history
// and the export.
import { afterEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { compile } from '../src/demo/evaluate.ts';
import { CONDITION_PATTERN_MAX_BYTES } from '../src/demo/limits.ts';
import { TOO_LARGE } from '../src/demo/queries/pattern.ts';
import { isPlain, QueryError, tokenize } from '../src/demo/query.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { conditionOf } from '../src/demo/stages.ts';
import { isBlank, utf8Length } from '../src/demo/text.ts';
import type { MarkJob } from '../src/marks.ts';
import type {
  PrefsSet,
  ServerEvent,
  View,
  ViewCount,
  ViewRecords,
  ViewWindow,
  ViewWindowAnswer,
} from '../src/protocol/index.ts';
import * as filters from '../src/texts/filters.ts';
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
    message: filters.expectedValueAfter('=='),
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
  // `White_Space` of Unicode, as `char::is_whitespace` in Rust: so it is for the history.
  // JavaScript's `trim` takes U+FEFF too, and leaves U+0085: so it is for the filter.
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
    if (text.trim() === '') expect(await opened).toMatchObject({ records: 10 });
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
  // Its name is known all the same.
  const other = connect(new DemoServer());
  const { view: named } = await other.ask('view.open', {
    ...{ file: 2, container: [] },
    spec: { mode: 'filter', text: '$key != "meta" and $key matches /^(g|o)/' },
  });
  expect((await windowOf(other, named)).records.map(({ key }) => key)).toEqual(['generated_at', 'orders']);
  expect(await lastCount(other)).toMatchObject({ matched: 2, skipped: 0 });
});

it('the name of a member is missing in a list', async () => {
  const tab = connect(new DemoServer({ samples: [numbered(20)] }));
  await openView(tab, '$key == "a" or $key is string');
  expect((await lastCount(tab)).matched).toBe(0);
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
    message: filters.expectedValueAfter('=='),
  });
  // Only a member has a name.
  expect((await analyze('$k')).completions).toEqual([]);
  const top = connect(new DemoServer());
  const { completions } = await top.ask('analyze', { file: 2, container: [], text: '$k', cursor: 2 });
  expect(completions).toMatchObject([{ label: '$key', insert: '$key ', detail: filters.memberName }]);
  expect(await analyze('  ')).toMatchObject({ tokens: [], error: null });

  const labels = async (text: string) => (await analyze(text)).completions.map(({ label }) => label);
  expect((await analyze('le')).completions[0]).toEqual({
    ...{
      label: 'level',
      kind: 'field',
      detail: `${filters.typeStr} · 100%`,
      insert: 'level ',
      from: 0,
      to: 2,
    },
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
    ...{ code: 'filter', message: filters.tooLong },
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
  const full = { code: 'filter', message: filters.historyFull };
  await expect(use('i', 1)).rejects.toMatchObject(full);
  expect(await history()).toEqual(['h', 'g', 'b', 'd']);
  await use('d'); // one with a star needs no more room
  expect(await history()).toEqual(['d', 'h', 'g', 'b']);
});

it('neither history can be set as a whole', async () => {
  const tab = connect(new DemoServer({ samples: [] }));
  const all = async () => {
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

// ------------------------------------------- long regular expressions (decision 11)
// The inputs are those of the tests in `crates/bigjson-core/src/cond/pattern.rs`.

afterEach(() => vi.unstubAllGlobals());

const LONGEST = CONDITION_PATTERN_MAX_BYTES;
/** PLAIN_PATTERN_MAX_BYTES. */
const LONGEST_PLAIN = 256 * 1024;

/** Which of these expressions are given to the browser from here on. */
function watched(...sources: string[]): string[] {
  const seen: string[] = [];
  const counting = new Proxy(RegExp, {
    construct(target, args) {
      if (sources.includes(args[0])) seen.push(args[0]);
      return Reflect.construct(target, args);
    },
  });
  vi.stubGlobal('RegExp', counting);
  return seen;
}

/** The message, and whether the expression was read. */
function read(source: string, flags = ''): [string | null, boolean] {
  const seen = watched(source);
  const token = tokenize(`/${source}/${flags}`)[0];
  vi.unstubAllGlobals();
  return [token?.problem ?? null, seen.length > 0];
}

const refusedUnread = [TOO_LARGE, false];
const taken = [null, true];

/** Different words of 8 letters. */
function words(count: number): string[] {
  return Array.from({ length: count }, (_, word) => {
    let rest = word * 7_919;
    return Array.from({ length: 8 }, () => {
      const letter = String.fromCharCode(97 + (rest % 26));
      rest = Math.floor(rest / 26);
      return letter;
    }).join('');
  });
}

it('a long pattern is refused before it is read', () => {
  const short = String.raw`\W1`.repeat(Math.floor(LONGEST / 3));
  expect(short).toHaveLength(8_190);
  // The crate refuses this one itself, for the size of what it compiles. The browser has no
  // such limit, and takes it.
  expect(read(short)).toEqual(taken);
  expect(read(`${short}11`)).toEqual(taken);
  expect(read(`${short}111`)).toEqual(refusedUnread);
  // Bytes count, not characters.
  expect(read(`${short}é`)).toEqual(taken);
  const across = `${short}1é`;
  expect([utf8Length(across), [...across].length]).toEqual([8_193, 8_192]);
  expect(read(across)).toEqual(refusedUnread);
  // The length is told before anything about the flags.
  expect(read(across, 'g')).toEqual(refusedUnread);
  expect(read(across, 'ii')).toEqual(refusedUnread);
  expect(read(across, 'q')).toEqual(refusedUnread);
  // One that compiles, at the same border.
  expect(read('.'.repeat(LONGEST))).toEqual(taken);
  expect(read('.'.repeat(LONGEST + 1))).toEqual(refusedUnread);
  // A short one is not refused for its length. The program names the flag "g"; the demo
  // takes it, as before.
  expect(read(short, 'g')).toEqual(taken);
});

it('a long list of words is taken', () => {
  const list = words(20_000);
  expect(read(list.join('|'))).toEqual(taken);
  expect(read(list.join(String.raw`\.|`))).toEqual(taken);
  for (const other of [String.raw`\d`, '(']) {
    expect(read(`${list.join('|')}|${other}`), other).toEqual(refusedUnread);
  }
  // The longest one, and one byte more.
  const longest = words(Math.floor(LONGEST_PLAIN / 9) + 1)
    .join('|')
    .slice(0, LONGEST_PLAIN);
  expect(longest).toHaveLength(262_144);
  expect(read(longest)).toEqual(taken);
  expect(read(`${longest}a`)).toEqual(refusedUnread);
});

it('what is plain', () => {
  for (const one of String.raw`\[().*+?{^$`) {
    expect(isPlain(one), one).toBe(false);
    expect(isPlain(`ab${one}`), one).toBe(false);
    expect(isPlain(`ab\\${one}c`), one).toBe(true);
  }
  // Behind a `\`, of all of ASCII, punctuation alone is itself, but for `<` and `>`.
  const themselves = '!"#$%&\'()*+,-./:;=?@[\\]^_`{|}~';
  for (let code = 0; code < 128; code++) {
    const next = String.fromCharCode(code);
    expect([code, isPlain(`\\${next}`)]).toEqual([code, themselves.includes(next)]);
  }
  for (const plain of ['', '|', 'a|b', 'a b', 'é|漢', ']}', '#', '/', '<>', '\\/', '\\-\\|']) {
    expect(isPlain(plain), plain).toBe(true);
  }
  const others = ['\\n', '\\b', '\\d', '\\1', '\\x41', '\\pL', '\\<', '\\>', '\\é', '\\ ', 'a\\\\\\'];
  for (const other of others) expect(isPlain(other), other).toBe(false);

  // The same through the length that is allowed, whatever the flags are: a blank is plain
  // with `x`, too.
  const long = (piece: string) => piece.repeat(Math.floor(LONGEST / piece.length) + 1);
  expect(read(long(String.raw`\.b|`))).toEqual(taken);
  // The browser has no flag `x`, so the demo refuses it as not valid, after the length.
  const [problem, isRead] = read(long('a |b'), 'x');
  expect([problem === TOO_LARGE, isRead]).toEqual([false, true]);
  expect(read(long(String.raw`\<b|`))).toEqual(refusedUnread);
});

/** The refusal that `run` throws. */
function thrown(run: () => unknown): unknown {
  try {
    run();
  } catch (error) {
    return error;
  }
  return null;
}

it('the place of a long pattern', () => {
  const long = String.raw`\W1`.repeat(Math.floor(LONGEST / 3) + 1);
  // The place counts in UTF-16 units.
  const before = 'é matches /ok/ and b matches ';
  const span = { start: before.length, end: before.length + long.length + '//i'.length };
  const seen = watched('ok', long);
  const error = thrown(() => compile(`${before}/${long}/i and c`));
  expect(seen).toEqual(['ok']); // the first one only
  expect(error).toBeInstanceOf(QueryError);
  expect(error).toMatchObject({ message: TOO_LARGE, code: 'regex', ...span });

  // As one of several stages, where the spans count in its own text.
  const text = `/${long}/`;
  expect(thrown(() => conditionOf('', [{ text: 'a' }, { text, rest: true }]))).toMatchObject({
    message: TOO_LARGE,
    code: 'regex',
    link: 1,
    span: { start: 0, end: text.length },
  });

  // What is long and plain is marked in the records.
  const list = words(1_000).join('|');
  expect(list.length).toBeGreaterThan(LONGEST);
  expect(compile(`a matches /${list}/i`).highlights).toEqual([
    { kind: 'pattern', pattern: list, flags: 'i' },
  ]);
});

it('a long pattern is marked by the page', async () => {
  const list = words(1_000);
  const { highlights } = compile(`a matches /${list.join('|')}/i`);
  const sent: unknown[] = [];
  const worker = { postMessage: (message: unknown) => sent.push(message) } as {
    onmessage?: (event: { data: MarkJob }) => void;
    postMessage(message: unknown): void;
  };
  for (const [name, value] of Object.entries(worker)) vi.stubGlobal(name, value);
  vi.stubGlobal('onmessage', undefined);
  await import('../src/markworker.ts');
  const text = `x ${list[999]?.toUpperCase()} y`;
  const patterns = highlights.flatMap((one) => (one.kind === 'pattern' ? [one] : []));
  (globalThis as unknown as typeof worker).onmessage?.({ data: { id: 1, text, patterns } });
  expect(sent.at(-1)).toEqual({ id: 1, places: [[2, 10]] });
});

it('a slash in a pattern counts two bytes', () => {
  // 4,096 characters as they are searched, and 8,192 or 8,193 as they stand in the text.
  const slashes = String.raw`\/`.repeat(4_095);
  expect(read(`..${slashes}`)).toEqual(taken);
  expect(read(`...${slashes}`)).toEqual(refusedUnread);
});

it('a kept filter with a long pattern is refused and says why', async () => {
  const tab = connect(new DemoServer({ samples: [numbered(10)] }));
  const text = `n matches /${'.'.repeat(LONGEST + 1)}/`;
  // The history takes a text as it is: it may have been typed before there was a limit.
  const { session } = await tab.ask('session.create', { name: 'old', files: 'current' });
  await tab.ask('prefs.set', { key: 'historyUse', value: text });
  await tab.ask('session.open', { session: null });
  await tab.ask('session.open', { session: session?.id ?? '' });
  const { history } = await tab.ask('prefs.get', {});
  expect(history.map((entry) => entry.text)).toEqual([text]);
  const refusal = { code: 'regex', message: TOO_LARGE, span: { start: 10, end: text.length } };
  const { files } = await tab.ask('hello', {});
  const file = files[0]?.id ?? -1;
  for (const spec of [
    { mode: 'filter' as const, text },
    { mode: 'filter' as const, text: 'n > 1', within: [{ text }] },
  ]) {
    await expect(tab.ask('view.open', { file, container: [], spec })).rejects.toMatchObject(
      spec.within ? { ...refusal, link: 0 } : refusal,
    );
  }
});

it('a flag that neither server knows is named', () => {
  const start = 'n matches '.length;
  const wrong = (pattern: string) => {
    const error = thrown(() => compile(`n matches ${pattern}`)) as QueryError;
    expect(error).toMatchObject({ code: 'regex', start, end: start + pattern.length });
    return error.message;
  };
  // Before the browser reads the pattern, which is none here.
  expect(['/a/q', '/a/iG', '/(/q'].map(wrong)).toEqual(
    ['q', 'G', 'q'].map((flag) => filters.flagNotSupported(flag)),
  );
  // The program knows `x`, so its sentence would be wrong here.
  expect(['/a/x', '/a/ii', '/(/i'].map(wrong)).toEqual(Array(3).fill(filters.patternNotValid));
});
