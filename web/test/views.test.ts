// One test for each rule of design spec, section 12, about views and windows.
import { beforeEach, describe, expect, it } from 'vitest';
import { layOut } from '../src/demo/containers.ts';
import { SAMPLE_FILES, type SampleFile, type SampleRecord } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { utf8Length } from '../src/demo/text.ts';
import type { View, ViewRecord, ViewWindow, ViewWindowAnswer } from '../src/protocol/index.ts';
import { connect, type TestTab } from './connect.ts';

let tab: TestTab;
beforeEach(() => {
  tab = connect();
});

async function open(name: string, container: (string | number)[] = []): Promise<View> {
  const file = (await tab.ask('hello', {})).files.find((other) => other.name === name);
  return (await tab.ask('view.open', { file: file?.id ?? 0, container, spec: null })).view;
}

/** A window of 5 records from the start, unless `fields` says otherwise. */
const windowOf = (view: View, fields: Partial<ViewWindow> = {}): Promise<ViewWindowAnswer> =>
  tab.ask('view.window', {
    view: view.id,
    from: { fraction: 0 },
    dir: 1,
    count: 5,
    inclusive: true,
    ...fields,
  });

const numbers = (window: ViewWindowAnswer) => window.records.map((record) => record.number);

async function recordAt(view: View, number: number): Promise<ViewRecord> {
  const [record] = (await windowOf(view, { from: { number }, count: 1 })).records;
  if (!record) throw new Error(`no record ${number}`);
  return record;
}

describe('view.open', () => {
  it('answers with the kind, the number of records and the byte span', async () => {
    const { files } = await tab.ask('hello', {});
    expect(await open('users.jsonl')).toEqual({
      id: expect.any(Number),
      kind: 'list',
      records: 48_210,
      start: 0,
      end: files.find((file) => file.name === 'users.jsonl')?.size,
    });
    expect(await open('orders.json')).toMatchObject({ kind: 'object', records: 3, start: 0 });
  });

  it('gives each view its own number', async () => {
    expect((await open('users.jsonl')).id).not.toBe((await open('users.jsonl')).id);
  });

  it('refuses a file that is not open: `not_open`', async () => {
    const answer = tab.ask('view.open', { file: 99, container: [], spec: null });
    await expect(answer).rejects.toMatchObject({ code: 'not_open' });
  });

  it('a schema view is refused', async () => {
    const spec = { mode: 'schema', schema: '{}', show: 'matches' } as const;
    const answer = tab.ask('view.open', { file: 1, container: [], spec });
    await expect(answer).rejects.toMatchObject({
      code: 'internal',
      message: 'This version of bigjson cannot do this yet.',
    });
  });
});

describe('a container path', () => {
  it('leads into `orders` by the id of its record', async () => {
    const root = await open('orders.json');
    const member = await recordAt(root, 3);
    const orders = await open('orders.json', [member.id]);
    expect(orders).toMatchObject({ kind: 'list', records: 250_000 });
    expect(orders.start).toBeGreaterThan(member.at);
    expect(orders.end).toBe(orders.start + (member.bytes ?? 0));
    const window = await windowOf(orders);
    expect(numbers(window)).toEqual([1, 2, 3, 4, 5]);
    expect(JSON.parse(window.records[0]?.text ?? '').id).toBe(700_000);
  });

  it('goes on with positions and keys', async () => {
    const member = await recordAt(await open('orders.json'), 3);
    const order = await recordAt(await open('orders.json', [member.id]), 6);
    const lines = await open('orders.json', [member.id, 5, 'lines']);
    expect(lines.kind).toBe('list');
    const texts = (await windowOf(lines, { count: 200 })).records.map((record) => JSON.parse(record.text));
    expect(texts).toEqual(JSON.parse(order.text).lines);
  });

  it('starts with a record id in a JSONL file too', async () => {
    const record = await recordAt(await open('users.jsonl'), 1_000);
    const flags = await open('users.jsonl', [record.id, 'flags']);
    expect(flags).toMatchObject({ kind: 'object', records: 2 });
    expect(flags.start).toBeGreaterThan(record.at);
  });

  it('that leads to no container is refused: `container_gone`', async () => {
    const [date, , orders] = (await windowOf(await open('orders.json'))).records.map(({ id }) => id);
    const wrong = [['1'], [date], [orders, 250_000], [orders, 0, 'nothing'], [orders, 0, 'status']];
    for (const container of wrong) {
      const answer = open('orders.json', container as (string | number)[]);
      await expect(answer, JSON.stringify(container)).rejects.toMatchObject({ code: 'container_gone' });
    }
  });
});

describe('view.window: from', () => {
  it('{id} starts at that record', async () => {
    const view = await open('events-2026-12.jsonl');
    const { id } = await recordAt(view, 500_000);
    expect(numbers(await windowOf(view, { from: { id }, count: 3 }))).toEqual([500_000, 500_001, 500_002]);
  });

  it('{id} of no record is refused: `bad_id`', async () => {
    const view = await open('users.jsonl');
    const { at } = await recordAt(view, 10);
    for (const id of [String(at + 1), `0${at}`, `${at}+1`, 'start+1', '', String(view.end)]) {
      const answer = windowOf(view, { from: { id } });
      await expect(answer, id).rejects.toMatchObject({ code: 'bad_id' });
    }
  });

  it('{fraction} is a share of the bytes, and snaps to the next record start', async () => {
    const view = await open('clickstream-2026.jsonl');
    const [record] = (await windowOf(view, { from: { fraction: 0.6 }, count: 1 })).records;
    const [before] = (
      await windowOf(view, { from: { id: record?.id ?? '' }, dir: -1, inclusive: false })
    ).records.slice(-1);
    const offset = view.start + 0.6 * ((view.end ?? 0) - view.start);
    expect(record?.at).toBeGreaterThanOrEqual(offset);
    expect(before?.at).toBeLessThan(offset);
  });

  it('{fraction} worked out from `at` leads back to the record', async () => {
    const back = async (view: View, { id, at }: ViewRecord) => {
      const fraction = (at - view.start) / ((view.end ?? 0) - view.start);
      const window = await windowOf(view, { from: { fraction }, count: 1 });
      expect(window.records[0]?.id).toBe(id);
    };
    const member = await recordAt(await open('orders.json'), 3);
    const views = [await open('orders.json'), await open('orders.json', [member.id])];
    for (const name of ['events-2026-12.jsonl', 'users.jsonl', 'clickstream-2026.jsonl']) {
      views.push(await open(name));
    }
    for (const view of views) {
      for (const record of (await windowOf(view, { count: 200 })).records) await back(view, record);
    }
    const clicks = await open('clickstream-2026.jsonl');
    for (const number of [777_777_777, 1_199_999_801]) {
      const { records } = await windowOf(clicks, { from: { number }, count: 200 });
      expect(records).toHaveLength(200);
      for (const record of records) await back(clicks, record);
    }
  });

  it('{fraction} is rounded down to a whole byte', async () => {
    const view = await open('users.jsonl');
    const { id, at } = await recordAt(view, 1_000);
    const fraction = (at + 0.75) / (view.end ?? 0);
    expect((await windowOf(view, { from: { fraction }, count: 1 })).records[0]?.id).toBe(id);
  });

  it('{fraction} past the last record start takes the last record', async () => {
    const view = await open('users.jsonl');
    expect(numbers(await windowOf(view, { from: { fraction: 1 } }))).toEqual([48_210]);
  });

  it('{fraction} below 0 counts as 0, and above 1 as 1', async () => {
    const view = await open('users.jsonl');
    expect(numbers(await windowOf(view, { from: { fraction: -0.1 }, count: 1 }))).toEqual([1]);
    expect(numbers(await windowOf(view, { from: { fraction: 1.0000000002 } }))).toEqual([48_210]);
  });

  it('a number that JSON cannot carry arrives as `null`, and is refused', async () => {
    const window = windowOf(await open('users.jsonl'), { from: { fraction: Number.NaN } });
    await expect(window).rejects.toMatchObject({ code: 'bad_request' });
  });

  it('{number} starts at the record with that number', async () => {
    const view = await open('clickstream-2026.jsonl');
    const window = await windowOf(view, { from: { number: 1_204_331 }, count: 2 });
    expect(numbers(window)).toEqual([1_204_331, 1_204_332]);
  });

  it('{number} out of range takes the nearest record', async () => {
    const view = await open('users.jsonl');
    expect((await recordAt(view, 0)).number).toBe(1);
    expect((await recordAt(view, 1_000_000)).number).toBe(48_210);
  });
});

describe('view.window: dir, inclusive, count', () => {
  it('dir -1 goes towards the start, and the records stay in file order', async () => {
    const view = await open('users.jsonl');
    const { id } = await recordAt(view, 100);
    expect(numbers(await windowOf(view, { from: { id }, dir: -1, count: 3 }))).toEqual([98, 99, 100]);
  });

  it('inclusive false leaves out the record that `from` names', async () => {
    const view = await open('users.jsonl');
    const { id } = await recordAt(view, 100);
    const after = await windowOf(view, { from: { id }, inclusive: false, count: 2 });
    const before = await windowOf(view, { from: { id }, dir: -1, inclusive: false, count: 2 });
    expect([numbers(after), numbers(before)]).toEqual([
      [101, 102],
      [98, 99],
    ]);
  });

  it('count is capped at 200', async () => {
    expect((await windowOf(await open('users.jsonl'), { count: 5_000 })).records).toHaveLength(200);
  });

  it('a wrong `dir` or `count` is refused: `bad_request`', async () => {
    const view = await open('users.jsonl');
    for (const fields of [{ dir: 0 as 1 }, { count: 1.5 }, { count: -1 }]) {
      await expect(windowOf(view, fields)).rejects.toMatchObject({ code: 'bad_request' });
    }
  });
});

describe('view.window: end, checked, rev', () => {
  it('`end` is null while there are more records that way', async () => {
    const view = await open('users.jsonl');
    expect((await windowOf(view)).end).toBeNull();
    expect((await windowOf(view, { from: { fraction: 1 }, dir: -1 })).end).toBeNull();
  });

  it('`end` is "end" as soon as the last record that way is in the window', async () => {
    const view = await open('users.jsonl');
    const down = await windowOf(view, { from: { number: 48_206 } });
    const up = await windowOf(view, { from: { number: 5 }, dir: -1 });
    expect([numbers(down).at(-1), down.end]).toEqual([48_210, 'end']);
    expect([numbers(up)[0], up.end]).toEqual([1, 'end']);
  });

  it('`end` is "end" with no records behind the last one', async () => {
    const view = await open('users.jsonl');
    const window = await windowOf(view, { from: { fraction: 1 }, inclusive: false });
    expect(window).toMatchObject({ records: [], end: 'end' });
  });

  it('an empty container has no records and the end "end"', async () => {
    const view = await open('events-2026-12.jsonl');
    const { records } = await windowOf(view, { count: 200 });
    const untagged = records.find((record) => record.text.includes('"tags":[]'));
    const tags = await open('events-2026-12.jsonl', [untagged?.id ?? '', 'tags']);
    expect(tags).toMatchObject({ kind: 'list', records: 0 });
    expect(await windowOf(tags)).toMatchObject({ records: [], end: 'end' });
  });

  it('`checked` is 0 without a spec, and `rev` is 0 without changes', async () => {
    expect(await windowOf(await open('users.jsonl'))).toMatchObject({ checked: 0, rev: 0 });
  });
});

describe('a record in a window', () => {
  it('has `id`, `at`, `number`, `bytes`, `valid` and `text`, and nothing without meaning', async () => {
    const [record] = (await windowOf(await open('users.jsonl'))).records;
    expect(record).toEqual({
      id: '0',
      at: 0,
      number: 1,
      bytes: expect.any(Number),
      valid: true,
      text: expect.stringMatching(/^\{"id":1,.*\}$/),
    });
  });

  it('has the `key` of a member in an object container', async () => {
    const { records } = await windowOf(await open('orders.json'));
    expect(records.map(({ key, number }) => [key, number])).toEqual([
      ['generated_at', 1],
      ['meta', 2],
      ['orders', 3],
    ]);
    expect(records[0]).toMatchObject({ text: '"2026-12-20T02:15:00Z"', bytes: 22 });
  });

  it('a broken record has `valid` false, the `reason` of the server and its text', async () => {
    const events = SAMPLE_FILES[0] as SampleFile;
    const { root } = layOut(events);
    let index = 0;
    while (root.record(index).valid) index += 1;
    const record = await recordAt(await open(events.name), index + 1);
    expect(record).toMatchObject({ valid: false, reason: 'the value is not complete' });
    expect(record.text).toBe(root.record(index).text);
    expect(record.bytes).toBe(utf8Length(record.text));
  });

  it('a record above 1 MiB is not checked: `valid` is null, and its text is cut', async () => {
    const orders = await recordAt(await open('orders.json'), 3);
    expect(orders.valid).toBeNull();
    expect(orders.bytes).toBeGreaterThan(300_000_000);
    expect(orders.cut).toBe(true);
    expect(orders.text).toMatch(/^\[\{"id":700000,/);
  });
});

describe('the text of a record', () => {
  async function longOrder(whole: boolean): Promise<ViewRecord> {
    const member = await recordAt(await open('orders.json'), 3);
    const view = await open('orders.json', [member.id]);
    let from = 1;
    for (;;) {
      const { records } = await windowOf(view, { from: { number: from }, count: 200, whole });
      const long = records.find((record) => (record.bytes ?? 0) > 4096);
      if (long) return long;
      from += 200;
    }
  }

  it('is one line without white space outside strings', async () => {
    const [record] = (await windowOf(await open('users.jsonl'))).records;
    expect(record?.text).toBe(JSON.stringify(JSON.parse(record?.text ?? '')));
    expect(record?.bytes).toBeGreaterThan(utf8Length(record?.text ?? ''));
  });

  it('is at most 4 KiB long, with `cut`', async () => {
    const record = await longOrder(false);
    expect(record.cut).toBe(true);
    expect(utf8Length(record.text)).toBeLessThanOrEqual(4096);
    expect(utf8Length(record.text)).toBeGreaterThan(4092);
  });

  it('is the text as it stands in the file with `whole`', async () => {
    const order = await longOrder(true);
    expect(order).not.toHaveProperty('cut');
    expect(utf8Length(order.text)).toBe(order.bytes);

    const [user] = (await windowOf(await open('users.jsonl'), { whole: true })).records;
    expect(utf8Length(user?.text ?? '')).toBe(user?.bytes);
  });

  it('stays one line with `whole` for a record above 1 MiB', async () => {
    const { records } = await windowOf(await open('orders.json'), { whole: true });
    expect(records[2]).toMatchObject({ key: 'orders', cut: true });
    expect(utf8Length(records[2]?.text ?? '')).toBeLessThanOrEqual(4096);
  });

  it('of all records of a window is at most 4 MiB, and `end` says that there is more', async () => {
    const text = JSON.stringify('x'.repeat(1_000_000));
    const make = (): SampleRecord => ({ text, valid: true });
    const content = { count: 10, recordBytes: text.length + 1, make };
    const big: SampleFile = { dir: '/', name: 'big.jsonl', kind: 'jsonl', sizeLabel: '10 MB', content };
    tab = connect(new DemoServer({ samples: [big] }));
    const view = await open('big.jsonl');
    const down = await windowOf(view, { count: 10, whole: true });
    const up = await windowOf(view, { from: { fraction: 1 }, dir: -1, count: 10, whole: true });
    expect([numbers(down), down.end]).toEqual([[1, 2, 3, 4], null]);
    expect([numbers(up), up.end]).toEqual([[7, 8, 9, 10], null]);
  });
});

describe('view.close', () => {
  it('closes the view', async () => {
    const view = await open('users.jsonl');
    expect(await tab.ask('view.close', { view: view.id })).toEqual({ re: tab.lastId() });
    await expect(windowOf(view)).rejects.toMatchObject({ code: 'not_open' });
    await expect(tab.ask('view.close', { view: view.id })).rejects.toMatchObject({ code: 'not_open' });
  });

  it('a view of another tab is not open: `not_open`', async () => {
    const server = new DemoServer();
    tab = connect(server);
    const view = await open('users.jsonl');
    tab = connect(server);
    await expect(windowOf(view)).rejects.toMatchObject({ code: 'not_open' });
  });
});

describe('cancel', () => {
  it('ends a `view.window` that is still worked on with the error `cancelled`', async () => {
    tab = connect(new DemoServer({ delay: ({ op }) => (op === 'view.window' ? 1_000 : 0) }));
    const view = await open('users.jsonl');
    const window = windowOf(view);
    const target = tab.lastId();
    const stopped = expect(window).rejects.toMatchObject({ re: target, code: 'cancelled' });
    expect(await tab.ask('cancel', { target })).toEqual({ re: tab.lastId() });
    await stopped;
  });

  it('answers also when there is nothing to stop', async () => {
    const window = await windowOf(await open('users.jsonl'));
    expect(window.records).toHaveLength(5);
    expect(await tab.ask('cancel', { target: tab.lastId() })).toEqual({ re: tab.lastId() });
    expect(await tab.ask('cancel', { target: 12_345 })).toEqual({ re: tab.lastId() });
    expect(tab.events).toEqual([]);
  });
});
