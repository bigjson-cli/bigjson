// The window cache on the demo server.
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import type { Client } from '../src/client.ts';
import type { SampleFile, SampleRecord } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import type {
  ContainerPath,
  Limits,
  RecordId,
  RequestMessage,
  ViewRecord,
  WindowEnd,
  WindowFrom,
} from '../src/protocol/index.ts';
import { Windows } from '../src/windows.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';

const clients: Client[] = [];
afterEach(() => {
  for (const client of clients.splice(0)) client.close();
});

interface Opened {
  backend: TestBackend;
  windows: Windows;
  failed: ReturnType<typeof vi.fn>;
  /** Searches, and waits for the record. */
  find(from: WindowFrom): Promise<ViewRecord>;
  /** The record beside another one, as soon as it is there. */
  next(id: RecordId, dir: 1 | -1): Promise<ViewRecord | 'end'>;
  /** The records in the cache from one on, downwards. Asks for nothing. */
  cached(id: RecordId): ViewRecord[];
}

/**
 * File 1 is `events-2026-12.jsonl`, file 2 `orders.json`.
 * @param change  gives the cache another client than the real one
 */
async function open(
  options: DemoOptions = {},
  file = 1,
  container: ContainerPath = [],
  change: (client: Client) => Client = (client) => client,
): Promise<Opened> {
  const backend = new TestBackend(new DemoServer(options));
  const real = testClient(backend);
  clients.push(real);
  const client = change(real);
  const { view } = await client.request('view.open', { file, container, spec: null });
  const limits = client.hello?.limits;
  const size = client.hello?.files.find(({ id }) => id === file)?.size ?? 0;
  if (!limits) throw new Error('no limits');
  const windows = new Windows(client, file, container, view, limits, { fraction: 0, size });
  const failed = vi.fn();
  windows.onFailure(failed);
  return {
    backend,
    windows,
    failed,
    find: async (from) => {
      let found: ViewRecord | null | undefined;
      windows.seek(from, 1, (record) => {
        found = record;
      });
      await until(() => found !== undefined, 'a record');
      return found as ViewRecord;
    },
    next: async (id, dir) => {
      await until(() => windows.next(id, dir) !== 'pending', 'a neighbour');
      return windows.next(id, dir) as ViewRecord | 'end';
    },
    cached: (id) => {
      const { root } = backend.server.file(file);
      const records: ViewRecord[] = [];
      for (let index = root.indexFrom(Number(id)); index < root.count; index++) {
        const record = windows.record(root.record(index).id);
        if (!record) break;
        records.push(record);
      }
      return records;
    },
  };
}

const SLOW = { indexing: { steps: 4, every: 1_000_000 } }; // the first step never comes
const nothing = () => {};

/** A file of the records of a test. */
const sampleOf = (records: SampleRecord[]): SampleFile => ({
  dir: '/',
  name: 'odd.jsonl',
  kind: 'jsonl',
  sizeLabel: '',
  content: {
    count: records.length,
    // Next to no blanks between them.
    recordBytes: records.reduce((sum, { text }) => sum + text.length + 1, 1) / records.length,
    make: (index) => records[index] as SampleRecord,
  },
});

describe('neighbours in file order', () => {
  it.each([
    ['indexed', {}],
    ['while it is indexed', SLOW],
  ])('%s', async (_, options) => {
    const { backend, windows, find, next } = await open(options);
    const { root } = backend.server.file(1);
    const first = await find({ fraction: 0 });
    const ids = [first.id];
    for (let i = 1; i < 1_000; i++) ids.push(((await next(ids.at(-1) ?? '', 1)) as ViewRecord).id);
    expect(ids).toEqual(Array.from({ length: 1_000 }, (_, index) => root.record(index).id));
    const back = [ids.at(-1) ?? ''];
    for (let i = 1; i < 1_000; i++) back.push(((await next(back.at(-1) ?? '', -1)) as ViewRecord).id);
    expect(back).toEqual(ids.toReversed());
    expect(windows.next(first.id, -1)).toBe('pending'); // not known before it was asked for
    expect(await next(first.id, -1)).toBe('end');
    const last = await find({ fraction: 1 });
    expect(last.id).toBe(root.record(root.count - 1).id);
    expect(await next(last.id, 1)).toBe('end');
  });
});

it('it fetches ahead', async () => {
  const { backend, windows, find, cached } = await open();
  const all = cached((await find({ fraction: 0.5 })).id);
  expect(all).toHaveLength(200);
  await settle();
  backend.sent.length = 0;
  const id = (index: number) => all[index]?.id ?? '';
  windows.look(id(50), id(69), 1); // 130 below: more than two screens
  expect(backend.count('view.window')).toBe(0);
  windows.look(id(150), id(169), 1); // 30 below
  windows.look(id(151), id(170), 1);
  expect(backend.requests('view.window')).toMatchObject([
    { from: { id: id(199) }, dir: 1, inclusive: false },
  ]);
  await until(() => typeof windows.next(id(199), 1) === 'object');
  expect(backend.count('view.window')).toBe(1);
  windows.look(id(10), id(29), -1);
  expect(backend.requests('view.window')[1]).toMatchObject({ from: { id: id(0) }, dir: -1 });
});

it('a jump leaves the ends behind', async () => {
  const { find, next, cached } = await open();
  const first = await find({ fraction: 0 });
  expect(await next(first.id, -1)).toBe('end');
  const middle = await find({ fraction: 0.5 });
  expect(await next(middle.id, -1)).toMatchObject({ number: (middle.number ?? 0) - 1 });
  const last = await find({ fraction: 1 });
  expect(await next(last.id, 1)).toBe('end');
  const bottom = cached((await find({ fraction: 0.2 })).id).at(-1) as ViewRecord;
  expect(await next(bottom.id, 1)).toMatchObject({ number: (bottom.number ?? 0) + 1 });
});

it('records of a fetch that was replaced are dropped', async () => {
  // The real client is silent after a stop. The cache must not rely on that alone:
  // records from elsewhere would stand in the middle of the file.
  const deaf = (client: Client): Client => ({
    get state() {
      return client.state;
    },
    get hello() {
      return client.hello;
    },
    request: (op, fields, signal) => client.request(op, fields, signal),
    openView: (fields) => client.openView(fields),
    window: (fields, on) => {
      client.window(fields, on);
      return nothing;
    },
    upload: (file, signal) => client.upload(file, signal),
    on: (ev, listener) => client.on(ev, listener),
    onState: (listener) => client.onState(listener),
    close: () => client.close(),
  });
  const { backend, windows, find, next, cached } = await open({}, 1, [], deaf);
  const old = cached((await find({ fraction: 0.5 })).id).at(-1) as ViewRecord;
  const { root } = backend.server.file(1);
  const late = root.record(old.number ?? 0).id; // the one after it
  backend.reply = (message) => (message.op === 'view.window' && 'id' in message.from ? 'hold' : undefined);
  expect(windows.next(old.id, 1)).toBe('pending');
  const here = cached((await find({ fraction: 0.1 })).id).at(-1) as ViewRecord;
  backend.release();
  await settle();
  expect(windows.record(late)).toBeNull();
  expect(await next(here.id, 1)).toMatchObject({ number: (here.number ?? 0) + 1 });
});

it('it forgets far records', async () => {
  const { windows, find, next } = await open();
  const ids = [(await find({ fraction: 0 })).id];
  let most = 0;
  for (let i = 1; i < 10_000; i++) {
    ids.push(((await next(ids.at(-1) ?? '', 1)) as ViewRecord).id);
    if (i < 30 || i % 100 !== 0) continue;
    windows.look(ids.at(-30) ?? '', ids.at(-1) ?? '', 1);
    most = Math.max(most, ids.filter((id) => windows.record(id)).length);
    expect(ids.slice(-30).every((id) => windows.record(id))).toBe(true);
  }
  expect(most).toBeLessThanOrEqual(3_000);
  expect(most).toBeGreaterThan(2_000);
  expect(windows.record(ids[0] ?? '')).toBeNull();
});

it('the newest search wins', async () => {
  const { backend, windows } = await open();
  backend.sent.length = 0;
  const found = [0.1, 0.2, 0.3, 0.4, 0.5].map((fraction) => {
    const listener = vi.fn();
    windows.seek({ fraction }, 1, listener);
    return listener;
  });
  expect(windows.seeking).toBe(true);
  await until(() => !windows.seeking);
  expect(backend.requests('view.window').map(({ from }) => from)).toEqual([
    { fraction: 0.1 },
    { fraction: 0.5 },
  ]);
  expect(backend.count('cancel')).toBe(0);
  expect(found.map(({ mock }) => mock.calls.length)).toEqual([0, 0, 0, 0, 1]);
});

it('a search for a number is cancelled', async () => {
  const { backend, windows, find } = await open(SLOW);
  backend.sent.length = 0;
  const found = vi.fn();
  windows.seek({ number: 900_000 }, 1, found);
  await settle();
  expect(windows.seeking).toBe(true);
  await find({ fraction: 0.5 });
  expect(backend.sent.map(({ op }) => op)).toEqual(['view.window', 'cancel', 'view.window']);
  expect(found).not.toHaveBeenCalled();
});

it('a search that waits for the index gives way', async () => {
  const { backend, windows } = await open(SLOW, 2);
  backend.sent.length = 0;
  windows.seek({ fraction: 0.5 }, 1, nothing);
  await settle();
  windows.seek({ fraction: 0.6 }, 1, nothing);
  expect(backend.sent.map(({ op }) => op)).toEqual(['view.window', 'cancel', 'view.window']);
  windows.stopSeek();
  expect(windows.seeking).toBe(false);
  expect(backend.sent.at(-1)?.op).toBe('cancel');
});

it('an unknown record is asked for by fraction', async () => {
  const { backend, windows, failed, find, cached } = await open();
  const all = cached((await find({ fraction: 0.5 })).id);
  await settle();
  windows.look(all[20]?.id ?? '', all[40]?.id ?? '', 1);
  backend.sent.length = 0;
  backend.reply = (message) =>
    message.op === 'view.window' && 'id' in message.from ? failure('bad_id') : undefined;
  expect(windows.next(all.at(-1)?.id ?? '', 1)).toBe('pending');
  await until(() => backend.count('view.window') === 2 && !windows.seeking);
  const from = backend.requests('view.window')[1]?.from;
  expect(from && 'fraction' in from && from.fraction).toBeCloseTo(0.5, 3);
  expect(windows.record(all[20]?.id ?? '')).not.toBeNull();
  expect(windows.record(all[0]?.id ?? '')).toBeNull(); // what was there is out of date

  const found = vi.fn(); // a search of the user finds what is there now
  windows.seek({ id: '5' }, 1, found);
  await until(() => found.mock.calls.length > 0);
  expect(found.mock.calls[0]?.[0]).not.toBeNull();
  expect(failed).not.toHaveBeenCalled();
});

it('numbers are corrected after the index', async () => {
  const { backend, windows, find, cached } = await open({ indexing: { steps: 2, every: 150 } });
  const all = cached((await find({ fraction: 0.9 })).id);
  expect(all[0]).toMatchObject({ number: null, estimate: expect.any(Number) });
  windows.look(all[5]?.id ?? '', all[24]?.id ?? '', 1);
  await until(() => windows.view.records !== null, 'the end of the index');
  expect(windows.record(all[4]?.id ?? '')).toBeNull();
  expect(windows.record(all[25]?.id ?? '')).toBeNull();
  await until(() => windows.record(all[24]?.id ?? '')?.number !== null, 'the numbers');
  const { root } = backend.server.file(1);
  const onScreen = all.slice(5, 25);
  expect(onScreen.map(({ id }) => root.record((windows.record(id)?.number ?? 0) - 1).id)).toEqual(
    onScreen.map(({ id }) => id),
  );
  expect(windows.view).toMatchObject({ records: 1_000_000, end: backend.server.file(1).info.size });
});

it('a member has its size after the index', async () => {
  const { windows, backend, find } = await open({ indexing: { steps: 2, every: 150 } }, 2);
  const { root } = backend.server.file(2);
  const orders = root.record(2);
  await find({ fraction: 0 });
  expect(windows.record(orders.id)).toMatchObject({ number: 3, bytes: null });
  await until(() => windows.record(orders.id)?.bytes !== null, 'the size');
  expect(windows.record(orders.id)?.bytes).toBe(orders.bytes);
  expect(windows.view.records).toBe(3);
});

it('a file that grew while it was indexed goes on', async () => {
  const { backend, windows, find, next } = await open(SLOW);
  const last = await find({ fraction: 1 });
  expect(await next(last.id, 1)).toBe('end');
  expect(windows.view).toMatchObject({ records: null, end: null });
  const { size } = backend.server.file(1).info;
  const text = '{"a": 1}';
  const added: ViewRecord = { id: `${size}`, at: size, number: 1_000_001, bytes: 8, valid: true, text };
  const numbered = { ...last, number: 1_000_000 };
  backend.reply = ({ op }) =>
    op === 'view.window' ? { records: [numbered, added], end: 'end', checked: 0, rev: 0 } : undefined;
  const [bytes, records] = [size + 9, 1_000_001];
  backend.push({ ev: 'index.progress', file: 1, container: [], bytes, records, done: true });
  expect(await next(last.id, 1)).toEqual(added);
  expect(await next(added.id, 1)).toBe('end');
});

describe('an estimate that comes after the index is asked for again', () => {
  /** The real records, as the server sent them before it was done. */
  const early = ({ root }: ReturnType<DemoServer['file']>, from: number): ViewRecord[] =>
    [0, 1, 2].map((step) => {
      const { id, at, bytes, valid, text } = root.record(from + step);
      return { id, at, bytes, valid, text, number: null, estimate: 7 };
    });

  it.each(['a search', 'a fetch'])('of %s', async (kind) => {
    const { backend, windows, find } = await open();
    const start = kind === 'a search' ? null : await find({ number: 1_000 });
    const from = start ? 1_199 : 1_000; // `find` has loaded 200 records
    const records = early(backend.server.file(1), from);
    let isFirst = true;
    backend.reply = ({ op }) => {
      if (op !== 'view.window' || !isFirst) return undefined;
      isFirst = false;
      return { records, end: null, checked: 0, rev: 0 };
    };
    if (start) windows.next(backend.server.file(1).root.record(from - 1).id, 1);
    else windows.seek({ fraction: 0.001 }, 1, nothing);
    await until(() => windows.record(records[2]?.id ?? '')?.number != null, 'the numbers');
    expect(records.map(({ id }) => windows.record(id)?.number)).toEqual([1, 2, 3].map((n) => from + n));
  });
});

describe('a search that finds nothing looks the other way', () => {
  const NONE = { records: [], end: 'end', checked: 0, rev: 0 };

  it('and finds the record there', async () => {
    const { backend, windows, failed } = await open();
    backend.sent.length = 0;
    backend.reply = (message) => (message.op === 'view.window' && message.dir === 1 ? NONE : undefined);
    const found = vi.fn();
    windows.seek({ number: 500 }, 1, found);
    await until(() => found.mock.calls.length > 0);
    expect(found.mock.calls).toEqual([[expect.objectContaining({ number: 500 })]]);
    expect(backend.requests('view.window').map(({ dir }) => dir)).toEqual([1, -1]);
    expect(failed).not.toHaveBeenCalled();
  });

  it('but only once', async () => {
    const { backend, windows } = await open();
    backend.sent.length = 0;
    backend.reply = ({ op }) => (op === 'view.window' ? NONE : undefined);
    const found = vi.fn();
    windows.seek({ number: 500 }, 1, found);
    await until(() => found.mock.calls.length > 0);
    await settle();
    expect(found.mock.calls).toEqual([[null]]);
    expect([windows.seeking, backend.count('view.window')]).toEqual([false, 2]);
  });
});

it('more records after the file grew', async () => {
  const { backend, windows, find, next } = await open();
  const last = await find({ fraction: 1 });
  expect(await next(last.id, 1)).toBe('end');
  const { size } = backend.server.file(1).info;
  const added: ViewRecord = {
    id: `${size}`,
    at: size,
    number: 1_000_001,
    bytes: 8,
    valid: true,
    text: '{"a": 1}',
  };
  backend.reply = ({ op }) =>
    op === 'view.window' ? { records: [last, added], end: 'end', checked: 0, rev: 0 } : undefined;
  backend.push({
    ev: 'index.progress',
    file: 1,
    container: [],
    bytes: size + 9,
    records: 1_000_001,
    done: true,
  });
  expect(await next(last.id, 1)).toEqual(added);
  expect(await next(added.id, 1)).toBe('end');
  expect(windows.view).toMatchObject({ records: 1_000_001, end: size + 9 });
});

describe('opened records', () => {
  const long = `"${'x'.repeat(10_000)}"`;
  const large = `"${'y'.repeat(1_100_000)}"`;
  const RECORDS: SampleRecord[] = [
    { text: '{"a":1}', valid: true },
    { text: `{"a":${long}}`, valid: true },
    { text: large.slice(0, -1), valid: false, reason: 'the value is not complete' },
    { text: large, valid: true },
    { text: long.slice(0, -1), valid: false, reason: 'control character in a string' },
    { text: `{"list":[${'1,'.repeat(200_000)}1],"long":${large}}`, valid: true },
  ];
  async function openSample() {
    const opened = await open({ samples: [sampleOf(RECORDS)] });
    const records = opened.cached((await opened.find({ fraction: 0 })).id);
    expect(records).toHaveLength(RECORDS.length);
    await settle();
    opened.backend.sent.length = 0;
    return { ...opened, id: (index: number) => records[index]?.id ?? '' };
  }

  it('a cut record is opened once', async () => {
    const { backend, windows, id } = await openSample();
    expect(windows.opened(id(0))).toMatchObject({ state: 'text', cut: false });
    expect(backend.count('record.get')).toBe(0);
    expect(windows.opened(id(1))).toEqual({ state: 'pending' });
    windows.opened(id(1));
    await until(() => windows.opened(id(1)).state !== 'pending');
    const opened = windows.opened(id(1));
    expect(opened.state === 'text' && opened.text.trimEnd()).toBe(RECORDS[1]?.text);
    expect(backend.count('record.get')).toBe(1);
  });

  it('an opened record learns whether it is valid', async () => {
    const { backend, windows, id } = await openSample();
    const changed = vi.fn();
    windows.onChange(changed);
    expect([2, 3, 4].map((index) => windows.record(id(index))?.valid)).toEqual([null, null, false]);
    for (const [index, valid, reason] of [
      [2, false, 'the value is not complete'],
      [3, true, undefined],
    ] as const) {
      changed.mockClear();
      windows.opened(id(index));
      await until(() => windows.opened(id(index)).state !== 'pending');
      expect(changed).toHaveBeenCalled();
      expect(windows.record(id(index))).toMatchObject({ valid });
      expect(windows.record(id(index))?.reason).toBe(reason);
    }
    backend.reply = ({ op }) =>
      op === 'record.get' ? { rev: 0, bytes: 1, text: '"', valid: false, reason: 'another' } : undefined;
    windows.opened(id(4));
    await until(() => windows.opened(id(4)).state !== 'pending');
    expect(windows.record(id(4))).toMatchObject({ valid: false, reason: 'control character in a string' });
  });

  it('an outline opens its stub', async () => {
    const { windows, id } = await openSample();
    windows.opened(id(5));
    await until(() => windows.opened(id(5)).state !== 'pending');
    const opened = windows.opened(id(5));
    if (opened.state !== 'outline') throw new Error(opened.state);
    const [stub] = opened.outline.parts.filter((part) => typeof part !== 'string');
    expect(stub?.path).toEqual(['list']);
    windows.opened(id(5), ['list']);
    await until(() => windows.opened(id(5), ['list']).state !== 'pending');
    expect(windows.opened(id(5), ['list'])).toMatchObject({
      state: 'text',
      text: `[${'1,'.repeat(200_000)}1]`,
    });
  });

  it('a stopped or failed opening can be asked for again', async () => {
    const { backend, windows, id } = await openSample();
    backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    windows.opened(id(1));
    windows.stopOpening(id(1));
    expect(backend.sent.map(({ op }) => op)).toEqual(['record.get', 'cancel']);
    backend.reply = ({ op }) => (op === 'record.get' ? failure('read_failed') : undefined);
    windows.opened(id(1));
    await until(() => windows.opened(id(1)).state === 'failed');
    expect(backend.count('record.get')).toBe(2);
    windows.stopOpening(id(1));
    backend.reply = () => undefined;
    windows.opened(id(1));
    await until(() => windows.opened(id(1)).state === 'text');
  });
});

it('the texts of forgotten records are freed', async () => {
  const { backend, windows, find } = await open();
  const { id } = await find({ fraction: 0.5 });
  windows.opened(id, ['level']);
  await until(() => windows.opened(id, ['level']).state === 'text');
  backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
  windows.opened(id, ['service']);
  expect([backend.count('record.get'), backend.count('cancel')]).toEqual([2, 0]);
  await find({ fraction: 0.1 });
  expect(windows.record(id)).toBeNull();
  expect(backend.count('cancel')).toBe(1); // of the one that was still being read
  await find({ fraction: 0.5 });
  expect(windows.record(id)).not.toBeNull();
  expect(windows.opened(id, ['level'])).toEqual({ state: 'pending' });
  expect(backend.count('record.get')).toBe(3);
});

it('an error row at the end', async () => {
  const { find, cached } = await open({}, 2);
  const syntaxError = { offset: 10, reason: 'unexpected character', context: '}' };
  const records = cached((await find({ fraction: 0 })).id).slice(0, 2);
  const second = await open({}, 2);
  second.backend.reply = (message) => {
    if (message.op !== 'view.window') return undefined;
    return 'fraction' in message.from
      ? { records: records.slice(0, 1), end: null, checked: 0, rev: 0 }
      : { records: records.slice(1), end: 'end', checked: 0, rev: 0, syntaxError };
  };
  const first = await second.find({ fraction: 0 });
  expect(second.windows.syntaxError).toBeNull();
  const last = (await second.next(first.id, 1)) as ViewRecord;
  expect(second.windows.syntaxError).toEqual(syntaxError);
  expect(await second.next(last.id, 1)).toBe('end');
});

describe('a failed window is reported', () => {
  const failing =
    (code: 'read_failed' | 'bad_id' | 'cancelled') =>
    ({ op }: { op: string }) =>
      op === 'view.window' ? failure(code) : undefined;

  it('of a neighbour', async () => {
    const { backend, windows, failed, find, cached } = await open();
    const all = cached((await find({ fraction: 0.5 })).id);
    await settle();
    const id = (index: number) => all.at(index)?.id ?? '';
    windows.look(id(-20), id(-1), -1);
    await settle();
    backend.sent.length = 0;
    backend.reply = failing('read_failed');
    windows.next(id(-1), 1);
    await until(() => failed.mock.calls.length > 0);
    for (let i = 0; i < 10; i++) {
      expect(windows.next(id(-1), 1)).toBe('pending');
      windows.look(id(-20), id(-1), 1); // a frame with the same rows
    }
    await settle();
    expect(failed.mock.calls).toEqual([[expect.objectContaining({ code: 'read_failed' })]]);
    expect(backend.count('view.window')).toBe(1);
    windows.look(id(-21), id(-1), 1);
    expect(backend.count('view.window')).toBe(2);
  });

  it('of a search', async () => {
    const { backend, windows, failed, find, cached } = await open();
    const all = cached((await find({ fraction: 0.5 })).id);
    await settle();
    backend.sent.length = 0;
    backend.reply = failing('read_failed');
    const found = vi.fn();
    windows.seek({ fraction: 0.2 }, 1, found);
    await until(() => failed.mock.calls.length > 0);
    expect(failed).toHaveBeenCalledOnce();
    expect(found).not.toHaveBeenCalled();
    expect(windows.seeking).toBe(false);
    for (let i = 0; i < 10; i++) windows.next(all.at(-1)?.id ?? '', 1);
    expect(backend.count('view.window')).toBe(1);
    windows.look(all.at(-20)?.id ?? '', all.at(-1)?.id ?? '', 1);
    expect(backend.count('view.window')).toBe(2);
  });

  it.each(['bad_id', 'cancelled'] as const)('but not `%s`', async (code) => {
    const { backend, windows, failed, find, cached } = await open();
    const all = cached((await find({ fraction: 0.5 })).id);
    await settle();
    backend.sent.length = 0;
    backend.reply = failing(code);
    windows.next(all.at(-1)?.id ?? '', 1);
    await settle();
    windows.seek({ id: '7' }, 1, nothing);
    await settle();
    expect(failed).not.toHaveBeenCalled();
    expect(windows.seeking).toBe(false);
    expect(backend.count('view.window')).toBeLessThan(6);
  });
});

it('a search that waits is sent after a failure', async () => {
  const { backend, windows, failed } = await open();
  const [first, second] = [vi.fn(), vi.fn()];
  backend.reply = (message) =>
    message.op === 'view.window' && 'fraction' in message.from && message.from.fraction === 0.2
      ? failure('read_failed')
      : undefined;
  windows.seek({ fraction: 0.2 }, 1, first);
  windows.seek({ fraction: 0.9 }, 1, second);
  await until(() => second.mock.calls.length > 0);
  expect(failed).toHaveBeenCalledOnce();
  expect(first).not.toHaveBeenCalled();
  expect(backend.count('view.window')).toBe(2);
});

it('the server learns what is on screen', async () => {
  const { backend, windows, find, cached } = await open();
  const all = cached((await find({ fraction: 0.5 })).id);
  for (const top of [1, 2, 3]) windows.look(all[top]?.id ?? '', all[top + 20]?.id ?? '', 1);
  expect(backend.count('view.hint')).toBe(0);
  await until(() => backend.count('view.hint') > 0);
  await settle();
  expect(backend.requests('view.hint')).toMatchObject([{ anchor: all[3]?.id }]);
});

it('the server learns the top again when it was told another one', async () => {
  const { backend, windows, find, cached } = await open();
  const all = cached((await find({ fraction: 0.5 })).id);
  const look = () => windows.look(all[3]?.id ?? '', all[23]?.id ?? '', 1);
  vi.useFakeTimers();
  onTestFinished(() => void vi.useRealTimers());
  look();
  vi.advanceTimersByTime(150);
  // A frame that comes before the pause is over does not begin it anew.
  look();
  vi.advanceTimersByTime(50);
  expect(backend.count('view.hint')).toBe(1);
  look();
  vi.advanceTimersByTime(1_000);
  expect(backend.count('view.hint')).toBe(1);
  // A jump by id has told the record to which it led, and the screen stands where it was.
  windows.told = all[9]?.id ?? '';
  look();
  vi.advanceTimersByTime(200);
  expect(backend.count('view.hint')).toBe(2);
  expect(backend.requests('view.hint').at(-1)).toMatchObject({ anchor: all[3]?.id });
  expect(windows.told).toBe(all[3]?.id);
});

it('a lost connection ends the view', async () => {
  const { backend, windows, failed, find, cached } = await open();
  const all = cached((await find({ fraction: 0.5 })).id);
  await settle();
  const count = backend.count('hello');
  backend.lose();
  await until(() => backend.count('hello') > count);
  await settle(); // connected again: a request would reach the server, with a view it does not know
  backend.sent.length = 0;
  expect(windows.next(all.at(-1)?.id ?? '', 1)).toBe('pending');
  windows.look(all.at(-20)?.id ?? '', all.at(-1)?.id ?? '', 1);
  expect(windows.next('5', 1)).toBe('pending'); // not in the cache
  expect(windows.seeking).toBe(false);
  windows.seek({ fraction: 0.1 }, 1, nothing);
  windows.opened(all[0]?.id ?? '', ['level']);
  await new Promise((resolve) => setTimeout(resolve, 250)); // longer than the pause before a hint
  windows.close();
  expect(backend.sent).toEqual([]);
  expect(failed).not.toHaveBeenCalled();
  expect(windows.record(all[0]?.id ?? '')).not.toBeNull(); // the rows stay
});

it('a closed view asks for nothing more', async () => {
  const { backend, windows, find } = await open();
  const { id } = await find({ fraction: 0.5 });
  windows.seek({ number: 5 }, 1, nothing);
  windows.look(id, id, 1);
  windows.close();
  const count = backend.sent.length;
  expect(backend.sent.at(-1)?.op).toBe('view.close');
  windows.next(id, -1);
  windows.seek({ fraction: 0 }, 1, nothing);
  windows.close();
  await new Promise((resolve) => setTimeout(resolve, 250));
  expect(backend.sent).toHaveLength(count);
});

describe('under a filter', () => {
  /** 1,000 lines `{"n":0}` to `{"n":999}`, and a view of those for which `filter` is true. */
  async function openFiltered(filter: string, options: DemoOptions = {}) {
    const lines = Array.from({ length: 1_000 }, (_, n) => ({
      text: `{"n":${n}}`.padEnd(12),
      valid: true as const,
    }));
    const opened = await open({ samples: [sampleOf(lines)], ...options });
    const { backend, windows: plain } = opened;
    const [client] = clients.slice(-1) as [Client];
    const limits = client.hello?.limits;
    if (!limits) throw new Error('no limits');
    const filtered = async (text: string) => {
      const spec = { mode: 'filter', text } as const;
      const { view } = await client.request('view.open', { file: 1, container: [], spec });
      const last = { fraction: 0, size: backend.server.file(1).info.size };
      return new Windows(client, 1, [], view, limits, last, true);
    };
    const windows = await filtered(filter);
    const failed = vi.fn();
    windows.onFailure(failed);
    await settle();
    backend.sent.length = 0;
    const idOf = (n: number) => backend.server.file(1).root.record(n).id;
    const seek = async (from: WindowFrom, dir: 1 | -1 = 1): Promise<ViewRecord | null> => {
      let found: ViewRecord | null | undefined;
      windows.seek(from, dir, (record) => {
        found = record;
      });
      await until(() => found !== undefined, 'the end of the search');
      return found ?? null;
    };
    const next = async (n: number, dir: 1 | -1) => {
      await until(() => windows.next(idOf(n), dir) !== 'pending', 'a neighbour');
      return windows.next(idOf(n), dir);
    };
    return { backend, plain, windows, filtered, failed, idOf, seek, next };
  }

  const answered = (records: ViewRecord[], end: WindowEnd | null, checked: number) => ({
    ...{ records, end, checked, rev: 0 },
  });
  const isWindow = ({ op }: RequestMessage) => op === 'view.window';

  it('a filtered view goes on after a null end', async () => {
    // 250 matches: more than one window holds.
    const { backend, idOf, seek, next } = await openFiltered('n < 250');
    expect((await seek({ fraction: 0 }))?.id).toBe(idOf(0));
    expect(backend.count('view.window')).toBe(1);
    expect(await next(199, 1)).toMatchObject({ id: idOf(200) });
    expect(backend.requests('view.window')[1]).toMatchObject({ from: { id: idOf(199) }, inclusive: false });
    expect(await next(249, 1)).toBe('end');
  });

  it('an empty pending answer keeps the search', async () => {
    const { backend, windows, idOf } = await openFiltered('n == 900');
    const { root } = backend.server.file(1);
    const { at, bytes, text } = root.record(900);
    const match: ViewRecord = { id: idOf(900), at, bytes, text, number: 901, valid: true };
    backend.reply = (message) => (isWindow(message) ? answered([], 'pending', 100) : undefined);
    const found = vi.fn();
    const seen: number[] = [];
    windows.onChange(() => seen.push(windows.checked));
    windows.seek({ fraction: 0 }, 1, found);
    await until(() => windows.checked === 100, 'the first answer');
    const { id: re } = backend.requests('view.window')[0] as { id: number };
    const push = (records: ViewRecord[], end: WindowEnd, checked: number) =>
      backend.push({ ev: 'view.records', view: windows.view.id, re, ...answered(records, end, checked) });
    for (const checked of [200, 300, 400]) push([], 'pending', checked);
    expect(windows.seeking).toBe(true);
    expect(seen).toEqual([100, 200, 300, 400]);
    expect(found).not.toHaveBeenCalled();
    push([match], 'end', 1_000);
    expect(found.mock.calls).toEqual([[match]]);
    expect([windows.seeking, windows.next(match.id, 1)]).toEqual([false, 'end']);
    expect(backend.count('view.window')).toBe(1);
  });

  it('a search tries the other way', async () => {
    const { backend, windows, idOf, seek } = await openFiltered('n == 100 or n == 300');
    expect(await seek({ id: idOf(500) })).toMatchObject({ id: idOf(300) });
    expect(backend.requests('view.window').map(({ dir }) => dir)).toEqual([1, -1]);
    // The way down has been searched already.
    expect(windows.next(idOf(300), 1)).toBe('end');
    expect(windows.next(idOf(300), -1)).toMatchObject({ id: idOf(100) });
    expect(backend.count('view.window')).toBe(2);
  });

  it('nothing either way is said once', async () => {
    const { backend, windows, idOf, failed } = await openFiltered('n > 5000');
    const found = vi.fn();
    // As the data view does: it looks again with every change, because the container has records.
    let changes = 0;
    windows.onChange(() => {
      changes += 1;
      if (changes < 20 && !windows.seeking) windows.seek({ fraction: 0 }, 1, found);
    });
    windows.seek({ id: idOf(500) }, 1, found);
    await until(() => found.mock.calls.length > 0, 'the end of the search');
    await settle();
    expect(new Set(found.mock.calls.map(([record]) => record))).toEqual(new Set([null]));
    expect(backend.requests('view.window').map(({ dir }) => dir)).toEqual([1, -1]);
    expect(windows.seeking).toBe(false);
    expect(failed).not.toHaveBeenCalled();
  });

  it('a new view leaves the old one alone', async () => {
    const { backend, windows, filtered, idOf, seek } = await openFiltered('n < 250');
    await seek({ fraction: 0 });
    backend.reply = (message) => (isWindow(message) ? 'hold' : undefined);
    expect(windows.next(idOf(199), 1)).toBe('pending'); // on its way
    const changed = vi.fn();
    windows.onChange(changed);

    const newer = await filtered('n >= 100');
    const found = vi.fn();
    newer.onChange(changed);
    windows.close();
    backend.release();
    await settle();
    expect(changed).not.toHaveBeenCalled();
    expect([windows.record(idOf(200)), newer.record(idOf(200))]).toEqual([null, null]);
    newer.seek({ id: idOf(0) }, 1, found);
    await until(() => found.mock.calls.length > 0, 'the newer view');
    expect(found.mock.calls[0]?.[0]).toMatchObject({ id: idOf(100) });
    expect(windows.record(idOf(299))).toBeNull();
  });

  it('a stopped search waits until it is wanted again', async () => {
    const { backend, windows } = await openFiltered('n == 900');
    backend.reply = (message) => (isWindow(message) ? answered([], 'pending', 100) : undefined);
    const found = vi.fn();
    windows.seek({ fraction: 0 }, 1, found);
    await until(() => windows.checked === 100, 'the first answer');
    expect([windows.searching, windows.stopped]).toEqual([true, null]);
    windows.stopSearching();
    await settle();
    expect([windows.searching, windows.seeking, windows.stopped]).toEqual([false, false, 100]);
    expect(backend.count('cancel')).toBe(1);
    expect(found).not.toHaveBeenCalled();
    windows.searchOn();
    expect(windows.stopped).toBeNull();
    windows.seek({ fraction: 0 }, 1, found);
    expect(backend.count('view.window')).toBe(2);
  });

  it('stopped beyond what was found, nothing more is asked for by itself', async () => {
    const { backend, windows, idOf, seek } = await openFiltered('n == 3 or n == 900');
    const { root } = backend.server.file(1);
    const { at, bytes, text } = root.record(3);
    const match: ViewRecord = { id: idOf(3), at, bytes, text, number: 4, valid: true };
    backend.reply = (message) => (isWindow(message) ? answered([match], 'pending', 100) : undefined);
    await seek({ fraction: 0 });
    windows.look(match.id, match.id, 1);
    windows.stopSearching();
    await settle();
    backend.sent.length = 0;
    // As the data view does with every frame.
    windows.look(match.id, match.id, 1);
    expect(windows.next(match.id, 1)).toBe('pending');
    expect(backend.count('view.window')).toBe(0);
    windows.searchOn();
    expect(windows.next(match.id, 1)).toBe('pending');
    expect(backend.count('view.window')).toBe(1);
  });

  it.each<[string, (windows: Windows) => void]>([
    ['moves on', (windows) => windows.moved()],
    ['searches for another record', (windows) => windows.seek({ fraction: 1 }, -1, () => {})],
  ])('a search is no longer stopped when the user %s', async (_, act) => {
    const { backend, windows } = await openFiltered('n == 900');
    backend.reply = (message) => (isWindow(message) ? answered([], 'pending', 100) : undefined);
    windows.seek({ fraction: 0 }, 1, () => {});
    await until(() => windows.checked === 100, 'the first answer');
    windows.stopSearching();
    act(windows);
    expect(windows.stopped).toBeNull();
  });

  it('a stopped search does not read the grown end of the file', async () => {
    const { backend, windows, idOf, seek } = await openFiltered('n > 998');
    const { at, bytes, text } = backend.server.file(1).root.record(999);
    const match: ViewRecord = { id: idOf(999), at, bytes, text, number: 1_000, valid: true };
    // The last record is found, and the search upwards goes on.
    backend.reply = (message) => (isWindow(message) ? answered([match], 'pending', 100) : undefined);
    await seek({ fraction: 1 }, -1);
    windows.stopSearching();
    expect(windows.stopped).toBe(100);
    backend.sent.length = 0;
    const { size } = backend.server.file(1).info;
    backend.push({
      ...{ ev: 'index.progress', file: 1, container: [] },
      ...{ bytes: size + 11, records: 1_001, done: true },
    });
    await settle();
    expect(backend.count('view.window')).toBe(0);
    windows.searchOn();
    expect(backend.count('view.window')).toBe(1);
  });

  it('without a search that runs, nothing is stopped', async () => {
    const { windows, seek } = await openFiltered('n < 250');
    await seek({ fraction: 0 });
    windows.stopSearching();
    expect([windows.stopped, windows.searching]).toEqual([null, false]);
  });

  describe('a file that grew is searched again', () => {
    const grow = (backend: TestBackend) => {
      const { size } = backend.server.file(1).info;
      const text = '{"n":2000}';
      const added: ViewRecord = { id: `${size}`, at: size, number: 1_001, bytes: 10, valid: true, text };
      const facts = { bytes: size + 11, records: 1_001, done: true };
      return { added, tell: () => backend.push({ ev: 'index.progress', file: 1, container: [], ...facts }) };
    };

    it('when nothing had matched', async () => {
      const { backend, seek } = await openFiltered('n > 1500');
      expect(await seek({ fraction: 0 })).toBeNull();
      const { added, tell } = grow(backend);
      backend.reply = (message) => (isWindow(message) ? answered([added], 'end', 1_001) : undefined);
      tell();
      expect(await seek({ fraction: 0 })).toEqual(added);
    });

    /** The last match is on screen when the file grows. Says what the server answers then. */
    async function growAfterLast(filter = 'n == 3 or n > 998') {
      const opened = await openFiltered(filter);
      const { backend, windows, idOf, seek, next } = opened;
      const last = (await seek({ fraction: 1 }, -1)) as ViewRecord;
      expect(last.id).toBe(idOf(999));
      expect(await next(999, 1)).toBe('end');
      const { added, tell } = grow(backend);
      backend.reply = (message) => (isWindow(message) ? answered([], 'pending', 0) : undefined);
      backend.sent.length = 0;
      const push = (records: ViewRecord[], end: WindowEnd | null) => {
        const { id: re } = backend.requests('view.window').at(-1) as { id: number };
        backend.push({ ev: 'view.records', view: windows.view.id, re, ...answered(records, end, 1) });
      };
      return { ...opened, last, added, tell, push };
    }
    const longer = (record: ViewRecord): ViewRecord => ({ ...record, text: '{"n":999,"more":1}', bytes: 18 });

    it('beyond the last match', async () => {
      const { backend, windows, last, added, tell, push } = await growAfterLast();
      tell();
      expect(backend.requests('view.window')).toMatchObject([
        { from: { id: last.id }, dir: 1, inclusive: true },
      ]);
      await settle();
      expect(windows.next(last.id, 1)).toBe('pending');
      expect(windows.record(last.id)).toEqual(last); // until the server has read it
      push([last, added], 'end');
      expect(windows.next(last.id, 1)).toEqual(added);
      expect(windows.next(added.id, 1)).toBe('end');
      expect(backend.count('view.window')).toBe(1);
    });

    it('and its last line may have become longer', async () => {
      const { backend, windows, last, added, tell, push } = await growAfterLast();
      windows.opened(last.id, ['n']);
      await until(() => windows.opened(last.id, ['n']).state === 'text', 'the old text');
      const changed = vi.fn();
      windows.onChange(changed);
      tell();
      await settle();
      push([longer(last)], 'pending');
      expect(windows.record(last.id)?.text).toBe('{"n":999,"more":1}');
      expect(changed).toHaveBeenCalled();
      expect(windows.opened(last.id, ['n']).state).toBe('pending'); // read again
      push([added], 'end');
      expect(windows.next(last.id, 1)).toEqual(added);
      expect(backend.count('view.window')).toBe(1);
    });

    it('and what was wrong with its last line is forgotten', async () => {
      const { backend, windows, last, tell, push } = await growAfterLast();
      // Too large to be checked just to draw it. Opening it has told that it is broken.
      const unchecked = { ...last, valid: null };
      tell();
      await settle();
      push([unchecked], 'end');
      const half = { rev: 0, bytes: 9, text: '{"n":999,', valid: false, reason: 'the value is not complete' };
      backend.reply = ({ op }) => (op === 'record.get' ? half : undefined);
      windows.opened(last.id, ['n']);
      await until(() => windows.record(last.id)?.valid === false, 'the check');
      expect(windows.record(last.id)?.reason).toBe(half.reason);

      backend.reply = (message) => (isWindow(message) ? answered([unchecked], 'end', 1) : undefined);
      const { size } = backend.server.file(1).info;
      const facts = { bytes: size + 20, records: 1_002, done: true };
      backend.push({ ev: 'index.progress', file: 1, container: [], ...facts });
      await until(() => windows.record(last.id)?.valid === null, 'the longer line');
      expect(windows.record(last.id)).not.toHaveProperty('reason');
    });

    it('and its last line may not match any more', async () => {
      const { windows, idOf, last, added, tell, push, next } = await growAfterLast();
      expect(await next(999, -1)).toMatchObject({ id: idOf(3) });
      tell();
      await settle();
      push([], 'pending');
      expect(windows.record(last.id)).toEqual(last); // nothing is known yet
      push([added], 'end');
      expect(windows.record(last.id)).toBeNull();
      expect(windows.next(idOf(3), 1)).toEqual(added);
      expect(windows.next(added.id, -1)).toMatchObject({ id: idOf(3) });
      expect(windows.next(added.id, 1)).toBe('end');
    });

    it('and the only match may be gone', async () => {
      const { backend, windows, last, tell, push, seek } = await growAfterLast('n == 999');
      const changed = vi.fn();
      windows.onChange(changed);
      tell();
      await settle();
      changed.mockClear();
      push([], 'end');
      expect(windows.record(last.id)).toBeNull();
      expect(changed).toHaveBeenCalled(); // the data view looks again
      backend.reply = (message) => (isWindow(message) ? answered([], 'end', 1_001) : undefined);
      expect(await seek({ fraction: 1 })).toBeNull();
    });

    it('and it may grow again before the answer', async () => {
      const { backend, windows, last, tell, push } = await growAfterLast();
      tell();
      await settle();
      const { size } = backend.server.file(1).info;
      const facts = { bytes: size + 20, records: 1_002, done: true };
      backend.push({ ev: 'index.progress', file: 1, container: [], ...facts });
      // The answer that is on its way still counts, so that a file that grows all the time is read.
      expect(backend.count('view.window')).toBe(1);
      push([last], 'end');
      expect(backend.requests('view.window').at(-1)).toMatchObject({
        from: { id: last.id },
        inclusive: true,
      });
      expect([backend.count('view.window'), windows.next(last.id, 1)]).toEqual([2, 'pending']);
      await settle();
      push([longer(last)], 'end');
      expect(windows.record(last.id)?.text).toBe('{"n":999,"more":1}');
    });
  });
});

describe('records of another change state', () => {
  /** A list of a hundred records of 10 bytes, and its change state. */
  class Edited {
    rev = 0;
    rows: ViewRecord[] = Array.from({ length: 100 }, (_, index) => ({
      ...{
        id: `${index * 10}`,
        at: index * 10,
        number: index + 1,
        bytes: 9,
        valid: true,
        text: `{"n": ${index}}`,
      },
    }));

    /** One step: another text for a record, or none any more. */
    step(id: RecordId, text: string | null): void {
      this.rev += 1;
      this.rows = this.rows.flatMap((row) => {
        if (row.id !== id) return [row];
        return text === null ? [] : [{ ...row, text, state: row.state ?? 'edited' }];
      });
    }
    insert(after: RecordId | null, id: RecordId): void {
      this.rev += 1;
      const at = this.rows.findIndex((row) => row.id === after);
      const row = { id, at: this.rows[at]?.at ?? 0, number: null, bytes: 2, valid: true, text: '{}' };
      this.rows = this.rows.toSpliced(at + 1, 0, { ...row, state: 'inserted' });
    }
    answer({ from, dir, count, inclusive }: Extract<RequestMessage, { op: 'view.window' }>): object {
      const { rows, rev } = this;
      let at = 'fraction' in from ? rows.findIndex((row) => row.at >= Math.floor(from.fraction * 1_000)) : -1;
      if ('id' in from) {
        at = rows.findIndex(({ id }) => id === from.id);
        if (at < 0) return failure('bad_id');
      } else if (at < 0) {
        at = rows.length - 1;
      }
      if (!inclusive) at += dir;
      const [start, stop] = dir === 1 ? [at, at + count] : [Math.max(0, at + 1 - count), at + 1];
      const isEnd = dir === 1 ? stop >= rows.length : at + 1 - count <= 0;
      return {
        records: structuredClone(rows.slice(start, stop)),
        end: isEnd ? 'end' : null,
        checked: 0,
        rev,
      };
    }
  }

  /** A view of that list, with the records 0 to 19 on the screen. `count` is that of a window. */
  async function show({ count = 200, isFiltered = false, top = 0, rev = 0 } = {}) {
    const list = new Edited();
    list.rev = rev;
    const backend = new TestBackend(new DemoServer());
    backend.reply = (message) => (message.op === 'view.window' ? list.answer(message) : undefined);
    const client = testClient(backend);
    clients.push(client);
    const { view: known } = await client.request('view.open', { file: 1, container: [], spec: null });
    const view = { ...known, records: 100, start: 0, end: 1_000 };
    const limits = { ...client.hello?.limits, windowRecords: count } as Limits;
    const windows = new Windows(client, 1, [], view, limits, undefined, isFiltered);
    const failed = vi.fn();
    windows.onFailure(failed);
    /** As the data view does it after each change. */
    const screen = { top: `${top}`, bottom: `${top + 190}`, isShown: true };
    const look = () => screen.isShown && windows.look(screen.top, screen.bottom, 1);
    windows.onChange(() => queueMicrotask(look));
    windows.seek({ id: screen.top }, 1, nothing);
    await until(() => !windows.seeking, 'the first records');
    await until(() => windows.next(screen.top, -1) !== 'pending', 'what is above');
    await settle();
    const atStart = backend.count('view.window');
    backend.sent.length = 0;
    const asked = () => backend.requests('view.window');
    const text = (id: RecordId) => windows.record(id)?.text;
    /** The last record in the cache. */
    const last = () => list.rows.findLast(({ id }) => windows.record(id))?.id ?? '';
    return { list, backend, windows, failed, screen, look, asked, text, last, atStart };
  }

  it('a touched record is asked for again', async () => {
    const { list, windows, asked, text } = await show();
    const other = windows.record('10');
    list.step('0', 'new');
    windows.refresh(1, ['0']);
    expect(text('0')).toBe('{"n": 0}');
    await until(() => text('0') === 'new', 'the new text');
    await settle();
    expect(asked()).toMatchObject([{ from: { id: '0' }, dir: 1, inclusive: true }]);
    // What has not changed is the same object, so its row is not drawn again.
    expect(windows.record('10')).toBe(other);
    expect(windows.next('990', 1)).toBe('end');
    // The same state once more is no news.
    windows.refresh(1, ['0']);
    await settle();
    expect(asked()).toHaveLength(1);
  });

  it('what lies above a touched record stays', async () => {
    const { list, windows, asked, text, screen, look } = await show();
    Object.assign(screen, { top: '300', bottom: '490' });
    look();
    list.step('400', 'new');
    windows.refresh(1, ['400']);
    await until(() => text('400') === 'new', 'the new text');
    expect(asked()).toMatchObject([{ from: { id: '300' } }]);
    expect(text('0')).toBe('{"n": 0}');
    // One above the screen is read, too, when it is near.
    list.step('200', 'newer');
    windows.refresh(2, ['200']);
    await until(() => text('200') === 'newer', 'the newer text');
    expect(asked()[1]).toMatchObject({ from: { id: '200' } });
    expect(text('0')).toBe('{"n": 0}');
  });

  it('a touched record far above the screen does not move the place', async () => {
    const { list, windows, asked, text, screen, look } = await show({ count: 40 });
    Object.assign(screen, { top: '300', bottom: '490' });
    await until(() => windows.next('390', 1) !== 'pending');
    look();
    await settle();
    expect(text('490')).toBeDefined();
    const before = asked().length;
    list.step('0', 'new');
    windows.refresh(1, ['0']);
    await until(() => windows.record('0') === null, 'the new part');
    expect(asked()[before]).toMatchObject({ from: { id: '300' } });
    expect(text('300')).toBeDefined();
    await until(() => windows.next('300', -1) !== 'pending', 'the part above');
    expect(text('0')).toBe('new');
  });

  it('any record', async () => {
    const { list, windows, asked, text, screen, look } = await show();
    screen.isShown = false;
    list.step('10', 'new');
    windows.refresh(1, null);
    await settle();
    // Nobody looks at it.
    expect(asked()).toEqual([]);
    expect(text('10')).toBe('{"n": 1}');
    screen.isShown = true;
    look();
    await until(() => text('10') === 'new', 'the new text');
    await settle();
    // The part on the screen, and whether there is something above it now.
    expect(asked().map(({ from, dir }) => [from, dir])).toEqual([
      [{ id: '0' }, 1],
      [{ id: '0' }, -1],
    ]);
  });

  it('a view that nobody looks at does not gather what has changed', async () => {
    const { windows, screen } = await show();
    screen.isShown = false;
    const every = vi.spyOn(Set.prototype, 'add');
    const costOf = (rev: number) => {
      every.mockClear();
      windows.refresh(rev, ['0', `far${rev}`]);
      return every.mock.calls.length;
    };
    const first = costOf(1);
    for (let rev = 2; rev < 500; rev++) windows.refresh(rev, ['0', `far${rev}`]);
    expect(costOf(500)).toBeLessThanOrEqual(first);
    const sizes = every.mock.contexts.map((set) => (set as Set<unknown>).size);
    expect(Math.max(0, ...sizes)).toBeLessThanOrEqual(100); // as many as there are records
    every.mockRestore();
    // The same for records that are here.
    windows.refresh(501, null);
    expect(windows.isOutdated).toBe(true);
  });

  it('a new record is found where nobody knew of it', async () => {
    const { list, windows, text } = await show();
    list.insert('30', '30+1');
    windows.refresh(1, ['30+1']);
    await until(() => text('30+1') === '{}', 'the new record');
    expect([windows.next('30', 1), windows.next('30+1', 1)]).toMatchObject([{ id: '30+1' }, { id: '40' }]);
    list.insert(null, 'start+2');
    windows.refresh(2, ['start+2']);
    // The end above that was known is told until another one is.
    expect(windows.next('0', -1)).toBe('end');
    await until(() => text('start+2') === '{}', 'the one above the first');
    expect(windows.next('0', -1)).toMatchObject({ id: 'start+2' });
  });

  describe('what is above a record', () => {
    it('at most so many, the nearest first', async () => {
      const { windows } = await show();
      expect(windows.above('30', 100)).toEqual({ ids: ['20', '10', '0'], isAll: true });
      expect(windows.above('30', 3)).toEqual({ ids: ['20', '10', '0'], isAll: true });
      expect(windows.above('30', 2)).toEqual({ ids: ['20', '10'], isAll: false });
      expect(windows.above('0+1', 100)).toBeNull();
      // Nobody has looked yet what else is above.
      const { windows: far, backend } = await show({ count: 20, top: 500 });
      backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
      const first = far.above('690', 100)?.ids.at(-1) ?? '';
      expect(Number(first)).toBeGreaterThan(0);
      expect(far.above('690', 100)?.isAll).toBe(false);
    });
    it('nothing is certain while the records of a new state are read', async () => {
      const { list, backend, windows, text } = await show();
      // The index has not come here yet.
      list.rows = list.rows.map((row) => ({ ...row, number: null }));
      windows.refresh(1, null);
      list.rev = 1;
      await until(() => windows.record('0')?.number === null, 'rows without numbers');
      await until(() => windows.above('0', 100)?.isAll === true, 'the start');
      backend.reply = (message) => {
        if (message.op !== 'view.window') return undefined;
        return message.dir === -1 ? 'hold' : list.answer(message);
      };
      list.insert(null, 'start+2');
      windows.refresh(2, ['start+2']);
      await until(() => windows.isOutdated === false, 'the rows of now');
      expect(text('start+2')).toBeUndefined();
      expect(windows.above('0', 100)).toEqual({ ids: [], isAll: false });
      backend.release();
      await until(() => windows.record('0') !== null && !windows.isOutdated, 'the rest');
    });
  });

  it('an answer of an older state is dropped', async () => {
    const { list, windows, asked, text, last } = await show({ count: 20 });
    list.rev = 4;
    const end = last();
    expect(windows.next(end, 1)).toBe('pending'); // answered with 4, on its way
    list.step('0', 'new');
    windows.refresh(5, ['0']);
    await until(() => text('0') === 'new', 'the new text');
    await settle();
    expect(last()).toBe(end); // the older records behind it are not here
    expect(asked().filter(({ from }) => 'id' in from && from.id === '0')).toHaveLength(1);
    expect(windows.rev).toBe(5);
    // A search is asked again as it was, and once.
    const before = asked().length;
    const found = vi.fn();
    windows.seek({ id: '500' }, 1, found);
    list.step('500', 'five');
    windows.refresh(6, null);
    await until(() => found.mock.calls.length > 0, 'the record');
    expect(found.mock.calls).toMatchObject([[{ id: '500', text: 'five' }]]);
    const searches = asked().slice(before);
    expect(searches.filter(({ from }) => 'id' in from && from.id === '500').length).toBe(2);
  });

  it('an answer of a newer state', async () => {
    const { list, windows, asked, text, look, last } = await show({ count: 30 });
    list.step('0', 'new');
    const end = last();
    expect(windows.next(end, 1)).toBe('pending');
    await until(() => windows.next(end, 1) !== 'pending', 'the next records');
    expect(windows.rev).toBe(1);
    await until(() => text('0') === 'new', 'the part on the screen');
    look();
    await settle();
    const before = asked().length;
    windows.refresh(1, ['0']);
    look();
    await settle();
    expect(asked()).toHaveLength(before);
  });

  it('a view of a file with changes asks no more than another one', async () => {
    const [before, after] = [await show({ count: 30 }), await show({ count: 30, rev: 3 })];
    expect(after.windows.rev).toBe(3);
    expect(after.atStart).toBe(before.atStart);
  });

  it('a pending window of an older state', async () => {
    const { list, backend, windows, asked, last } = await show({ count: 20, isFiltered: true });
    const real = backend.reply;
    const end = last();
    const next = list.rows[list.rows.findIndex(({ id }) => id === end) + 1] as ViewRecord;
    let re = 0;
    backend.reply = (message) => {
      if (message.op !== 'view.window') return undefined;
      re = message.id;
      return { records: [], end: 'pending', checked: 0, rev: 0 };
    };
    windows.next(end, 1);
    await until(() => windows.searching, 'the search');
    backend.reply = real;
    windows.refresh(3, []); // nothing here is touched
    list.rev = 3;
    const late = { ...next, text: 'late' };
    const before = asked().length;
    backend.push({ ev: 'view.records', view: 1, re, records: [late], end: null, checked: 1, rev: 2 });
    expect(windows.record(next.id)).toBeNull();
    await until(() => windows.record(next.id) !== null, 'the records');
    expect(windows.record(next.id)).toEqual(next);
    expect(asked()).toHaveLength(before + 1);
  });

  it('what is open stays open', async () => {
    const { list, backend, windows, asked } = await show();
    list.rows = list.rows.map((row) => ({ ...row, cut: true }));
    list.rev = 1;
    windows.refresh(1, null);
    await until(() => windows.record('0')?.cut === true, 'cut records');
    const texts = new Map([
      ['0', 'zero'],
      ['10', 'one'],
    ]);
    const answer = backend.reply;
    const failing = new Set<string>();
    backend.reply = (message) => {
      if (message.op !== 'record.get') return answer(message);
      if (failing.has(message.record)) return failure('disconnected' as never);
      return { rev: list.rev, text: texts.get(message.record), bytes: 4, valid: null };
    };
    const open = (id: RecordId) => windows.opened(id) as { text?: string };
    for (const id of ['0', '10']) open(id);
    await until(() => open('0').text === 'zero' && open('10').text === 'one', 'the texts');
    const kept = windows.opened('10');
    const before = backend.count('record.get');
    texts.set('0', 'ZERO');
    list.step('0', 'x');
    windows.refresh(2, ['0']);
    // The old text stays until the new one is there.
    expect(open('0').text).toBe('zero');
    await until(() => open('0').text === 'ZERO', 'the new text');
    await settle();
    expect(windows.opened('10')).toBe(kept);
    expect(backend.count('record.get')).toBe(before + 1);
    expect(asked().length).toBeGreaterThan(1);
    // An older text that was on its way is not taken.
    texts.set('0', 'old');
    windows.refresh(3, ['0']);
    open('0');
    windows.refresh(4, ['0']);
    await settle(); // it comes while nobody looks
    list.rev = 4;
    texts.set('0', 'newest');
    await until(() => open('0').text !== 'ZERO', 'the newest text');
    expect(open('0').text).toBe('newest');
  });

  it('a text that was faster than its event is asked for once', async () => {
    const { list, backend, windows } = await show();
    list.rows = list.rows.map((row) => ({ ...row, cut: true }));
    list.rev = 1;
    windows.refresh(1, null);
    await until(() => windows.record('0')?.cut === true, 'cut records');
    const answer = backend.reply;
    backend.reply = (message) =>
      message.op === 'record.get' ? { rev: 2, text: 'of now', bytes: 6, valid: null } : answer(message);
    windows.opened('0');
    await until(() => windows.opened('0').state === 'text', 'the text');
    windows.refresh(2, ['0']);
    windows.opened('0');
    await settle();
    expect(backend.count('record.get')).toBe(1);
  });

  it('nothing is certain of the way that was tried before a change', async () => {
    const { list, backend, windows } = await show({ isFiltered: true });
    const { rows } = list;
    list.rows = [];
    list.rev = 1;
    windows.refresh(1, null);
    await until(() => windows.record('0') === null, 'no records');
    await settle();
    list.rev = 2;
    windows.refresh(2, null);
    const answer = backend.reply;
    const found = vi.fn();
    backend.reply = (message) => {
      // Below there was nothing. The change comes while it looks above, and that answer knows it.
      if (message.op === 'view.window' && message.dir === -1) {
        list.rev = 3;
        windows.refresh(3, ['500']);
      }
      return answer(message);
    };
    windows.seek({ fraction: 0.5 }, 1, found);
    await until(() => found.mock.calls.length > 0, 'the end of the search');
    expect(found).toHaveBeenLastCalledWith(null);
    backend.reply = answer;
    list.rows = rows;
    windows.seek({ fraction: 0.5 }, 1, found);
    await until(() => found.mock.calls.length > 1, 'the record');
    expect(found.mock.lastCall).toMatchObject([{ id: '500' }]);
  });

  it('an answer that a second jump drops has brought nothing', async () => {
    const { list, windows, text } = await show();
    list.step('0', 'new');
    const found = vi.fn();
    // Both come before the event. The first answer knows the change, but nobody waits for it.
    windows.seek({ fraction: 0 }, 1, nothing);
    windows.seek({ id: '500' }, 1, found);
    await until(() => found.mock.calls.length > 0, 'the second place');
    windows.refresh(1, ['0']);
    await settle();
    expect(text('500')).toBeDefined();
    // It is asked for when somebody looks there. The old one would stay.
    expect(text('0')).toBeUndefined();
  });

  it('a server that stays behind', async () => {
    const { list, windows, asked, text, look } = await show();
    list.rows = list.rows.map((row) => ({ ...row, text: 'behind' }));
    windows.refresh(9, null); // the answers say 0
    await until(() => text('0') === 'behind', 'an answer');
    for (let i = 0; i < 5; i++) {
      look();
      await settle();
    }
    expect(asked().length).toBeLessThanOrEqual(2);
  });

  it('a new record that is gone', async () => {
    const { list, windows, asked, text, screen, look, failed } = await show();
    list.insert(null, 'start+1');
    windows.refresh(1, ['start+1']);
    await until(() => text('start+1') !== undefined, 'the new record');
    screen.top = 'start+1';
    look();
    await settle();
    list.step('start+1', null);
    list.step('10', null);
    windows.refresh(3, null);
    await until(() => text('start+1') === undefined, 'the end of it');
    expect(text('0')).toBeDefined();
    expect(text('10')).toBeUndefined();
    expect(failed).not.toHaveBeenCalled();
    // One that stands behind a record of the file is read from there.
    screen.top = '0';
    list.insert('300', '300+2');
    windows.refresh(4, ['300+2']);
    await until(() => text('300+2') !== undefined, 'the second one');
    screen.top = '300+2';
    look();
    await settle();
    list.step('300+2', null);
    windows.refresh(5, ['300+2']);
    await until(() => text('300+2') === undefined, 'the end of the second one');
    expect(asked().at(-1)).toMatchObject({ from: { id: '300' } });
    expect(text('0')).toBeDefined();
  });

  it('nothing matched, and now something does', async () => {
    const { list, windows } = await show({ isFiltered: true });
    const { rows } = list;
    list.rows = [];
    windows.refresh(1, null);
    await until(() => windows.record('0') === null, 'no records');
    const found = vi.fn();
    windows.seek({ fraction: 0 }, 1, found);
    await until(() => found.mock.calls.length > 0, 'the end of the search');
    windows.seek({ fraction: 0 }, 1, found); // known by now
    expect(found.mock.calls).toEqual([[null], [null]]);
    expect(windows.isEmpty).toBe(true);
    list.rows = rows;
    list.rev = 2;
    windows.refresh(2, ['0']);
    windows.seek({ fraction: 0 }, 1, found);
    await until(() => found.mock.calls.length > 2, 'the record');
    expect(found.mock.lastCall).toMatchObject([{ id: '0' }]);
    expect(windows.isEmpty).toBe(false);
  });

  it('a stopped search stays stopped', async () => {
    const { list, backend, windows, asked, text, look, last, screen } = await show({
      count: 70,
      isFiltered: true,
    });
    const end = last();
    Object.assign(screen, { top: '100', bottom: '290' });
    const here = list.rows.findIndex(({ id }) => id === end) + 1;
    const real = backend.reply;
    const waiting = { records: [], end: 'pending', checked: 7, rev: 0 };
    backend.reply = (message) => (message.op === 'view.window' ? waiting : undefined);
    windows.next(end, 1);
    await until(() => windows.searching, 'the search');
    windows.stopSearching();
    backend.reply = real;
    list.step('100', 'new');
    windows.refresh(1, ['100']);
    await until(() => text('100') === 'new', 'the new text');
    await settle();
    expect(windows.stopped).toBe(7);
    expect(asked().at(-1)).toMatchObject({ from: { id: '100' }, count: here - 10 });
    // When nothing is found at once, the rows stay as they are, and nobody asks again.
    backend.reply = (message) => (message.op === 'view.window' ? { ...waiting, rev: 2 } : undefined);
    windows.refresh(2, ['100']);
    await settle();
    const before = asked().length;
    look();
    await settle();
    expect(asked()).toHaveLength(before);
    expect([windows.searching, text('100')]).toEqual([false, 'new']);
    // Moving on takes it up.
    backend.reply = real;
    list.step('100', 'newest');
    windows.moved();
    look();
    await until(() => text('100') === 'newest', 'the newest text');
  });

  it('a file that grows meanwhile', async () => {
    const { list, backend, windows, text } = await show();
    list.step('0', 'new');
    windows.refresh(1, ['0']);
    const added = { id: '1000', at: 1_000, number: 101, bytes: 9, valid: true, text: 'added' };
    list.rows = [...list.rows, added];
    await Promise.resolve(); // the part on the screen is asked for
    backend.push({ ev: 'index.progress', file: 1, container: [], bytes: 1_010, records: 101, done: true });
    await until(() => text('0') === 'new', 'the new text');
    await until(() => windows.next('990', 1) !== 'pending', 'the new record');
    expect(text('1000')).toBe('added');
    expect(windows.isOutdated).toBe(false);
  });

  it('an index that ends meanwhile', async () => {
    const { list, backend, windows, asked, text } = await show();
    list.rows = list.rows.map((row) => ({ ...row, number: null, estimate: 7 }));
    list.rev = 1;
    windows.refresh(1, null);
    await until(() => windows.record('0')?.number === null, 'estimates');
    await settle();
    list.rows = new Edited().rows;
    list.step('0', 'new');
    windows.refresh(2, ['0']);
    const before = asked().length;
    backend.push({ ev: 'index.progress', file: 1, container: [], bytes: 1_010, records: 101, done: true });
    await until(() => text('0') === 'new' && windows.record('100')?.number === 11, 'all of it');
    await settle();
    // One window brings the change and the numbers.
    expect(
      asked()
        .slice(before)
        .filter(({ dir }) => dir === 1),
    ).toHaveLength(1);
  });
});

describe('why records beside are missing', () => {
  const failing = async (code: 'internal' | 'not_open', dir: 1 | -1) => {
    const opened = await open();
    const { backend, windows, find } = opened;
    const { id } = await find({ fraction: 0.5 });
    const outermost = dir === 1 ? opened.cached(id).at(-1)?.id : id;
    backend.reply = ({ op }) => (op === 'view.window' ? failure(code, 'The disk is broken.') : undefined);
    expect(windows.failure(dir)).toBeNull();
    expect(windows.next(outermost as string, dir)).toBe('pending');
    await settle();
    return { ...opened, outermost: outermost as string };
  };

  it('it is told of the side that failed, until it is asked for again', async () => {
    for (const dir of [1, -1] as const) {
      const { backend, windows, outermost, next } = await failing('internal', dir);
      expect(windows.failure(dir)?.message).toBe('The disk is broken.');
      expect(windows.failure(dir === 1 ? -1 : 1)).toBeNull();
      const asked = backend.count('view.window');
      expect(windows.next(outermost, dir)).toBe('pending');
      expect(backend.count('view.window')).toBe(asked);
      windows.retry();
      expect(windows.failure(dir)).toBeNull();
      backend.reply = () => undefined;
      expect(await next(outermost, dir)).toHaveProperty('id');
      expect(windows.failure(dir)).toBeNull();
    }
  });

  it('a view that has gone is no fault of the disk', async () => {
    const { windows } = await failing('not_open', 1);
    expect(windows.failure(1)).toBeNull();

    const { backend, windows: cut, find, cached } = await open();
    const { id } = await find({ fraction: 0.5 });
    backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    expect(cut.next(cached(id).at(-1)?.id as string, 1)).toBe('pending');
    backend.lose();
    await settle();
    expect(cut.failure(1)).toBeNull();
  });

  it('a search that failed tells it of both sides', async () => {
    const { backend, windows, find, failed } = await open();
    await find({ fraction: 0.5 });
    backend.reply = ({ op }) => (op === 'view.window' ? failure('internal') : undefined);
    windows.seek({ fraction: 0.9 }, 1, () => {});
    await until(() => failed.mock.calls.length > 0, 'the failure');
    expect(windows.failure(1)?.code).toBe('internal');
    expect(windows.failure(-1)?.code).toBe('internal');
  });
});

describe('the list as a whole', () => {
  const numbers = (count: number) =>
    sampleOf(Array.from({ length: count }, (_, n) => ({ text: `{"n":${10_000 + n}}`, valid: true })));
  const count = (backend: TestBackend) => backend.count('view.window');

  it('asks for the few records that are missing, on both sides', async () => {
    const { windows, find } = await open({ samples: [numbers(350)] });
    await find({ number: 100 });
    expect(windows.all).toBeNull();
    await until(() => windows.all !== null, 'all of them');
    expect(windows.all?.map(({ number }) => number)).toEqual(Array.from({ length: 350 }, (_, n) => n + 1));
  });

  it('asks for nothing in a long list, at neither end', async () => {
    const { windows, find, backend } = await open({ samples: [numbers(5_000)] });
    for (const from of [{ fraction: 0 }, { fraction: 0.5 }, { fraction: 1 }]) {
      const { id } = await find(from);
      const before = count(backend);
      for (let i = 0; i < 3; i++) expect(windows.all).toBeNull();
      await settle();
      expect(count(backend)).toBe(before);
      expect(windows.record(id)).not.toBeNull();
    }
  });

  it('is there as soon as both ends were seen, also when it is longer', async () => {
    const { windows, find, next } = await open({ samples: [numbers(900)] });
    let { id } = await find({ fraction: 0 });
    for (let at = await next(id, 1); at !== 'end'; at = await next(id, 1)) id = at.id;
    await until(() => windows.all !== null, 'all of them');
    expect(windows.all).toHaveLength(900);
  });

  it('tells what is opened, and asks for nothing', async () => {
    const long = `{"a":"${'x'.repeat(10_000)}"}`;
    const { windows, find, backend } = await open({ samples: [sampleOf([{ text: long, valid: true }])] });
    const { id } = await find({ fraction: 0 });
    expect(windows.openedNow(id)).toBeNull();
    expect(backend.count('record.get')).toBe(0);
    windows.opened(id);
    await until(() => windows.openedNow(id)?.state === 'text', 'the text');
  });
});
