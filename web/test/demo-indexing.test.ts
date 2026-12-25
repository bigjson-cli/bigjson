// The demo server while its files are being indexed.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DemoServer } from '../src/demo/server.ts';
import type { ContainerPath, IndexProgress, View, ViewRecords, ViewWindow } from '../src/protocol/index.ts';
import { connect, type TestTab } from './connect.ts';

let tab: TestTab;
beforeEach(() => {
  vi.useFakeTimers();
  tab = connect(new DemoServer({ indexing: { steps: 4, every: 10 } }));
});
afterEach(() => vi.useRealTimers());

const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);
/** Waits for an answer while the time stands almost still. */
async function now<T>(answer: Promise<T>): Promise<T> {
  await pass(1);
  return answer;
}

const progress = (file: number, container: ContainerPath = []): IndexProgress[] =>
  tab.events.filter(
    (event): event is Extract<typeof event, { ev: 'index.progress' }> =>
      event.ev === 'index.progress' &&
      event.file === file &&
      JSON.stringify(event.container) === JSON.stringify(container),
  );
const late = () =>
  tab.events.filter(
    (event): event is Extract<typeof event, { ev: 'view.records' }> => event.ev === 'view.records',
  );

const open = async (file: number, container: ContainerPath = []): Promise<View> =>
  (await now(tab.ask('view.open', { file, container, spec: null }))).view;
const ask = (view: View, fields: Partial<ViewWindow>) =>
  tab.ask('view.window', {
    view: view.id,
    from: { fraction: 0 },
    dir: 1,
    count: 5,
    inclusive: true,
    ...fields,
  });

it('indexing in steps', async () => {
  const { files } = await now(tab.ask('hello', {}));
  expect(files.map(({ records }) => records)).toEqual([null, null, null, null]);
  const view = await open(1);
  expect([view.records, view.end]).toEqual([null, null]);

  const middle = (await now(ask(view, { from: { fraction: 0.5 } }))).records[0];
  expect(middle?.number).toBeNull();
  expect(middle?.estimate).toBeGreaterThan(450_000);
  expect(middle?.estimate).toBeLessThan(550_000);

  await pass(9);
  const [first] = (await now(ask(view, {}))).records;
  expect(first).toMatchObject({ number: 1 });
  expect(first).not.toHaveProperty('estimate');

  await pass(60);
  const events = progress(1);
  expect(events.map(({ done }) => done)).toEqual([false, false, false, true]);
  expect(events.at(-1)).toMatchObject({ bytes: files[0]?.size, records: 1_000_000 });
  expect(events.map(({ bytes }) => bytes)).toEqual(
    events.map(({ bytes }) => bytes).toSorted((a, b) => a - b),
  );
  const after = await open(1);
  expect(after).toMatchObject({ records: 1_000_000, end: files[0]?.size });
  expect((await now(ask(after, { from: { fraction: 0.5 } }))).records[0]?.number).toBeGreaterThan(0);
  expect((await now(tab.ask('hello', {}))).files[0]?.records).toBe(1_000_000);
});

describe('a number that is not indexed is pending', () => {
  it('the records follow', async () => {
    const view = await open(1);
    const answer = await now(ask(view, { from: { number: 900_000 } }));
    expect(answer).toMatchObject({ records: [], end: 'pending', checked: 0 });
    expect(late()).toEqual([]);
    await pass(50);
    const events: ViewRecords[] = late();
    expect(events).toHaveLength(1);
    expect(events[0]).toMatchObject({ re: tab.lastId(), view: view.id, end: null, rev: 0 });
    expect(events[0]?.records.map(({ number }) => number)).toEqual([
      900_000, 900_001, 900_002, 900_003, 900_004,
    ]);
  });

  it('`cancel` ends it with `cancelled`', async () => {
    const view = await open(1);
    await now(ask(view, { from: { number: 900_000 } }));
    const target = tab.lastId();
    await now(tab.ask('cancel', { target }));
    await pass(60);
    expect(late()).toEqual([]);
    expect(tab.events.filter(({ ev }) => ev === 'error')).toEqual([
      expect.objectContaining({ re: target, code: 'cancelled' }),
    ]);
  });
});

it('a document shows its indexed part only', async () => {
  await pass(11); // the first step: the member `orders` has begun
  const root = await open(2);
  const top = await now(ask(root, {}));
  expect(top.end).toBe('pending');
  expect(top.records.map(({ key, bytes }) => [key, bytes])).toEqual([
    ['generated_at', 22],
    ['meta', expect.any(Number)],
    ['orders', null], // its end is not known yet
  ]);

  const orders = await open(2, [top.records[2]?.id ?? '']);
  expect([orders.records, orders.end]).toEqual([null, null]);
  const start = await now(ask(orders, {}));
  expect(start).toMatchObject({ records: [], end: 'pending' });
  const far = await now(ask(orders, { from: { fraction: 0.9 } }));
  expect(far).toMatchObject({ records: [], end: 'pending' });

  await pass(60);
  const events = progress(2, [top.records[2]?.id ?? '']);
  expect(events.map(({ done }) => done)).toEqual([false, false, false, true]);
  expect(events.at(-1)?.records).toBe(250_000);
  expect(late().map(({ view, records, end }) => [view, records.length, end])).toEqual(
    expect.arrayContaining([
      [root.id, 0, 'end'], // nothing follows `orders`
      [orders.id, 5, null],
    ]),
  );
  // The numbers of a list in a document are exact at once.
  const numbers = late().flatMap(({ records }) => records.map(({ number }) => number ?? 0));
  expect(numbers.slice(0, 5)).toEqual([1, 2, 3, 4, 5]);
  expect(numbers.some((number) => number > 224_000 && number < 226_000)).toBe(true);
});

it('a window at the edge of the indexed part goes on', async () => {
  await pass(11);
  const id = (await now(ask(await open(2), {}))).records[2]?.id ?? '';
  const orders = await open(2, [id]);
  await pass(11);
  const found = progress(2, [id]).at(-1)?.records ?? 0;
  expect(found).toBeGreaterThan(50_000);
  const answer = await now(ask(orders, { from: { number: found - 1 } }));
  expect(answer.end).toBe('pending');
  expect(answer.records.length).toBeGreaterThan(0);
  expect(answer.records.length).toBeLessThan(5);
  await pass(20);
  const rest = late().filter(({ view }) => view === orders.id);
  const all = [...answer.records, ...rest.flatMap(({ records }) => records)];
  expect(all.map(({ number }) => number)).toEqual([-1, 0, 1, 2, 3].map((step) => found + step));
  expect(rest.at(-1)?.end).toBeNull();
});

it('without the option nothing changes', async () => {
  tab = connect(new DemoServer());
  const { files } = await now(tab.ask('hello', {}));
  expect(files.map(({ records }) => records)).toEqual([1_000_000, 3, 48_210, 1_200_000_000]);
  expect(await open(1)).toMatchObject({ records: 1_000_000, end: files[0]?.size });
  await pass(1_000);
  expect(tab.events).toEqual([]);
});

it('an index tells its size', async () => {
  await pass(11);
  const id = (await now(ask(await open(2), {}))).records[2]?.id ?? '';
  const orders = await open(2, [id]);
  await pass(60);
  const bytes = progress(2, [id]).at(-1)?.bytes;
  // The end of `orders` is known when the file is read that far, one step before its own index.
  expect(progress(2, [id]).map(({ size }) => size)).toEqual([undefined, undefined, bytes, bytes]);
  expect(orders.end).toBeNull();
  expect(new Set(progress(2).map(({ size }) => size))).toEqual(new Set([progress(2).at(-1)?.bytes]));
});

it('the demo names the fields of a chain', () => {
  const server = new DemoServer();
  const file = server.file(1);
  const named = (...texts: string[]) => server.fields.forFilter(texts, file, [], file.root);
  // Those of the first stage come first, and each only once.
  expect(named('level == "error" and exists(user.id)', 'service == "pay" or level == "warn"')).toEqual({
    unindexed: ['level', 'user.id', 'service'],
    fromIndex: 0,
  });
  expect(named('a == 1 and b == 1', 'c == 1', 'd == 1 and e == 1').unindexed).toEqual(['a', 'b', 'c', 'd']);
  expect(named('level == "error"')).toEqual({ unindexed: ['level'], fromIndex: 0 });
  expect(named()).toEqual({ unindexed: [], fromIndex: 0 });
});

it('indexes answer a chain when they have all its fields', async () => {
  vi.useRealTimers();
  const [EVENTS] = new DemoServer().files.map(({ path }) => path);
  const sessions = [{ name: 'work', files: [EVENTS ?? ''], state: 'open' as const }];
  const server = new DemoServer({ sessions });
  const file = server.file(1);
  const share = (...texts: string[]) => server.fields.forFilter(texts, file, [], file.root).fromIndex;
  server.fields.create(file, [], ['level', 'service']);
  await server.fields.build(file, []);
  expect(share('level == "error"', 'service == "pay"')).toBe(1);
  expect(share('level == "error"', 'latency_ms > 5')).toBe(0);
  // A search in the whole record, in any of the stages.
  expect(share('"timeout"', 'level == "error"')).toBe(0);
  expect(share('level == "error"', '"timeout"')).toBe(0);
});
