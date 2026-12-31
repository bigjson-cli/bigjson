// The demo server over many files: their counts, their fields, and one export of them.
import { afterEach, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import type {
  Change,
  ExportAnswer,
  FileCount,
  FileId,
  ServerEvent,
  TallyCounts,
} from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { fileOf } from './view.ts';

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
});
function open(server: DemoServer): TestTab {
  const tab = connect(server);
  tabs.push(tab);
  return tab;
}

const named = (name: string, file: SampleFile): SampleFile => ({ ...file, name });
/** `count` lines with the numbers from `from` in `n`. */
const numbers = (name: string, count: number, from = 0, more: object = {}): SampleFile =>
  named(name, fileOf(Array.from({ length: count }, (_, at) => JSON.stringify({ n: from + at, ...more }))));
const objectOf = (members: Record<string, unknown>): SampleFile => ({
  ...{ dir: '/', name: 'object.json', kind: 'json', sizeLabel: '' },
  content: Object.entries(members).map(([key, value]) => ({ key, value: JSON.stringify(value) })),
});
const anObject = objectOf({ n: 1 });

const talliesOf = ({ events }: TestTab): TallyCounts[] =>
  events.filter(
    (event): event is Extract<ServerEvent, { ev: 'tally.counts' }> => event.ev === 'tally.counts',
  );
/** What is told of each file, the newest last. */
const toldOf = (tab: TestTab, file: FileId): FileCount[] =>
  talliesOf(tab).flatMap(({ counts }) => counts.filter((count) => count.file === file));
const lastOf = (tab: TestTab, file: FileId): FileCount | undefined => toldOf(tab, file).at(-1);
/** The number of the tally that was opened last. */
let newest = 0;
const doneOf = (tab: TestTab) =>
  until(() => {
    const last = talliesOf(tab).at(-1);
    return last?.tally === newest && last.done;
  }, 'the end of the tally');

const tally = async (tab: TestTab, files: FileId[], text: string): Promise<number> => {
  const wanted = files.map((file) => ({ file }));
  newest = (await tab.ask('tally.open', { files: wanted, spec: { mode: 'filter', text } })).tally;
  return newest;
};
const viewOf = async (tab: TestTab, file: FileId, text: string | null): Promise<number> => {
  const spec = text === null ? null : ({ mode: 'filter', text } as const);
  return (await tab.ask('view.open', { file, container: [], spec })).view.id;
};
const recordIds = (server: DemoServer, file: FileId): string[] => {
  const rows = server.pending.rowsOf(server.file(file), []);
  const own = Array.from({ length: rows.container.count }, (_, at) => rows.at(at).id);
  return [...own, ...[...rows.news()].map(({ id }) => id)];
};
/** Forgets what was told so far. */
const forget = (tab: TestTab) => tab.events.splice(0);
const FAILED = { rev: 0, matched: 0, bytes: 0, checked: 0, done: true, failed: true };

function stepped(options: DemoOptions, records = 100): { server: DemoServer; step: Stepper } {
  const step = new Stepper();
  return { server: new DemoServer({ ...options, filtering: { records, step } }), step };
}

// ------------------------------------------------------------------------- counts

it('a tally counts each file once', async () => {
  const samples = [
    numbers('a.jsonl', 250),
    anObject,
    named('empty.jsonl', fileOf([])),
    numbers('b.jsonl', 50, 100),
    numbers('c.jsonl', 120, 400),
  ];
  const { server, step } = stepped({ samples });
  const tab = open(server);
  // The sixth is not open.
  const id = await tally(tab, [1, 2, 3, 4, 5, 6], 'n >= 90 and n < 410');
  expect(id).toBe(tab.lastId());
  await settle();
  // Nothing is counted before the first step but what has nothing to count.
  expect(talliesOf(tab)).toHaveLength(1);
  expect(lastOf(tab, 6)).toEqual({ file: 6, ...FAILED });
  expect(lastOf(tab, 2)).toEqual({ file: 2, rev: 0, matched: 0, bytes: 0, checked: 0, done: false });
  expect(lastOf(tab, 3)).toEqual({ file: 3, rev: 0, matched: 0, bytes: 0, checked: 0, done: true });
  expect(lastOf(tab, 1)).toMatchObject({ checked: 0, done: false });
  for (const [first, last, done] of [
    [100, 100, false],
    [200, 120, false],
    [250, 120, true],
  ] as const) {
    step.next();
    await settle();
    expect([lastOf(tab, 1)?.checked, lastOf(tab, 5)?.checked]).toEqual([first, last]);
    expect(talliesOf(tab).at(-1)?.done).toBe(done);
  }
  expect([1, 4, 5].map((file) => lastOf(tab, file)?.matched)).toEqual([160, 50, 10]);
  // The key of the object is its record.
  expect(lastOf(tab, 2)).toEqual({ file: 2, rev: 0, matched: 0, bytes: 0, checked: 1, done: true });
  // Each file is told as done once, and nothing comes behind the end.
  for (const file of [1, 2, 3, 4, 5, 6]) {
    expect(
      toldOf(tab, file).filter(({ done }) => done),
      `${file}`,
    ).toHaveLength(1);
  }
  expect(talliesOf(tab).filter(({ done }) => done)).toHaveLength(1);
  expect(talliesOf(tab).every(({ tally }) => tally === id)).toBe(true);
  // As a view counts it.
  await viewOf(tab, 1, 'n >= 90 and n < 410');
  const go = setInterval(() => step.next());
  await until(() => tab.events.some((event) => event.ev === 'view.count' && event.done), 'the view');
  clearInterval(go);
  expect(tab.events.at(-1)).toMatchObject({ matched: 160, checked: 250 });
});

it('the matches have a size', async () => {
  const texts = Array.from({ length: 200 }, (_, n) => JSON.stringify({ n, t: 'é'.repeat(n % 7) }));
  const server = new DemoServer({ samples: [named('a.jsonl', fileOf(texts))] });
  const tab = open(server);
  const { container } = server.pending.rowsOf(server.file(1), []);
  const startOf = (at: number) => container.record(at).at;
  await tally(tab, [1], 'n in [3, 63, 64]');
  await doneOf(tab);
  const wanted = [3, 63, 64].reduce((sum, at) => sum + startOf(at + 1) - startOf(at), 0);
  expect(lastOf(tab, 1)).toMatchObject({ matched: 3, bytes: wanted });
  // The last one has no line end that belongs to it.
  await tally(tab, [1], 'n == 199');
  await doneOf(tab);
  expect(lastOf(tab, 1)?.bytes).toBe(container.record(199).bytes);
  // All of them are the file, without the end of the last line.
  await tally(tab, [1], 'n >= 0');
  await doneOf(tab);
  const last = container.record(199);
  expect(lastOf(tab, 1)?.bytes).toBe(last.at + last.bytes);
});

it('an object is counted by its keys, as its view counts it', async () => {
  const members = { total: 3, first: { n: 1 }, second: { n: 2, t: 'total' }, third: { n: 3 } };
  const server = new DemoServer({ samples: [objectOf(members), numbers('b.jsonl', 10)] });
  const tab = open(server);
  const counted = async (text: string, search?: string) => {
    const within = search === undefined ? [] : [{ text: search, search: true }];
    const spec = { mode: 'filter', text, within } as const;
    newest = (await tab.ask('tally.open', { files: [{ file: 1 }, { file: 2 }], spec })).tally;
    await doneOf(tab);
    const { view } = await tab.ask('view.open', { file: 1, container: [], spec });
    const isOfView = (event: ServerEvent) =>
      event.ev === 'view.count' && event.view === view.id && event.done;
    await until(() => tab.events.some(isOfView), 'the view');
    const { matched, checked, bytes, done } = lastOf(tab, 1) as FileCount;
    expect(tab.events.findLast(isOfView)).toMatchObject({ matched, checked });
    expect({ done, hasBytes: bytes > 0 }).toEqual({ done: true, hasBytes: matched > 0 });
    return [matched, checked, lastOf(tab, 2)?.matched];
  };
  expect(await counted('n >= 2')).toEqual([2, 4, 8]);
  // The last key takes its name, too: `"third": {"n":3}`.
  expect(await counted('n == 3')).toEqual([1, 4, 1]);
  expect(lastOf(tab, 1)?.bytes).toBe(16);
  expect(await counted('$key == "first"')).toEqual([1, 4, 0]);
  // One by its name only, and one by its value.
  expect(await counted('', 'total')).toEqual([2, 4, 0]);
  const [id = ''] = recordIds(server, 1);
  const rename: Change = { kind: 'rename', container: [], id, path: [], to: 'sum' };
  await tab.ask('change.add', { file: 1, change: rename });
  expect(await counted('', 'total')).toEqual([1, 4, 0]);
  await tab.ask('save', { file: 1 });
  expect(await counted('', 'sum')).toEqual([1, 4, 0]);
});

it('8 files are counted at once, in their order', async () => {
  const samples = Array.from({ length: 20 }, (_, at) => numbers(`${at}.jsonl`, 150));
  const { server, step } = stepped({ samples });
  const tab = open(server);
  const ids = Array.from({ length: 20 }, (_, at) => 20 - at);
  await tally(tab, ids, 'n >= 0');
  const seen = () => new Set(talliesOf(tab).flatMap(({ counts }) => counts.map(({ file }) => file)));
  for (const known of [8, 16, 20]) {
    await settle();
    expect([...seen()]).toEqual(ids.slice(0, known));
    step.next();
    await settle();
    step.next();
  }
  await doneOf(tab);
  expect(ids.map((id) => lastOf(tab, id)?.matched)).toEqual(ids.map(() => 150));
});

it('many small files are told in few messages', async () => {
  const samples = Array.from({ length: 500 }, (_, at) => numbers(`${at}.jsonl`, 3, at));
  const tab = open(new DemoServer({ samples }));
  const begun = performance.now();
  const ids = samples.map((_, at) => at + 1);
  await tally(tab, ids, 'n >= 250');
  await doneOf(tab);
  const tenths = Math.ceil((performance.now() - begun) / 100);
  expect(talliesOf(tab).length).toBeLessThanOrEqual(tenths + 1);
  expect(ids.reduce((sum, id) => sum + (lastOf(tab, id)?.matched ?? 0), 0)).toBe(1 + 2 + 3 * 250);
  await expect(tally(tab, [...ids, 501], 'n >= 0')).rejects.toMatchObject({ code: 'bad_request' });
});

it('a new tally ends the old one', async () => {
  const { server, step } = stepped({ samples: [numbers('a.jsonl', 1_000), numbers('b.jsonl', 1_000)] });
  const tab = open(server);
  const other = open(server);
  const first = await tally(tab, [1, 2], 'n >= 0');
  const ofOther = await tally(other, [1], 'n >= 0');
  step.next();
  await settle();
  expect(talliesOf(tab).at(-1)?.tally).toBe(first);
  // One that is refused ends nothing.
  await expect(tally(tab, [1], 'n ==')).rejects.toMatchObject({ code: 'filter', span: { start: 4, end: 4 } });
  await expect(tally(tab, [1], '  ')).rejects.toMatchObject({ code: 'bad_request' });
  step.next();
  await settle();
  expect(lastOf(tab, 1)?.checked).toBe(200);
  // What would be told in a moment is not told any more.
  step.next();
  forget(tab);
  const second = await tally(tab, [2], 'n < 10');
  forget(tab);
  for (let i = 0; i < 12; i++) {
    step.next();
    await settle();
  }
  expect(new Set(talliesOf(tab).map(({ tally }) => tally))).toEqual(new Set([second]));
  expect(talliesOf(tab).at(-1)?.done).toBe(true);
  // That of another tab goes on.
  expect(talliesOf(other).at(-1)).toMatchObject({ tally: ofOther, done: true });

  const third = await tally(tab, [1], 'n >= 0');
  await settle();
  // An older one is named: nothing happens.
  await tab.ask('tally.close', { tally: second });
  forget(tab);
  step.next();
  await settle();
  expect(talliesOf(tab)).toHaveLength(1);
  await tab.ask('tally.close', { tally: third });
  forget(tab);
  step.next();
  await settle();
  expect(talliesOf(tab)).toEqual([]);
});

it('two tallies at once: only the newer one is told', async () => {
  const { server, step } = stepped({ samples: [numbers('a.jsonl', 300)] });
  const tab = open(server);
  const [, second] = await Promise.all([tally(tab, [1], 'n < 5'), tally(tab, [1], 'n < 9')]);
  for (let i = 0; i < 4; i++) {
    step.next();
    await settle();
  }
  expect(talliesOf(tab).every(({ tally }) => tally === second)).toBe(true);
  expect(lastOf(tab, 1)).toMatchObject({ matched: 9, done: true });
});

it('an older tally that is worked on later does not end the newer one', async () => {
  const delay = ({ op, spec }: { op: string; spec?: unknown }) =>
    op === 'tally.open' && JSON.stringify(spec).includes('n < 9') ? 20 : 0;
  const tab = open(new DemoServer({ samples: [numbers('a.jsonl', 10)], delay }));
  const older = tally(tab, [1], 'n < 9');
  const newer = await tally(tab, [1], 'n < 3');
  await older;
  newest = newer;
  await doneOf(tab);
  await settle();
  expect(talliesOf(tab).every(({ tally: id }) => id === newer)).toBe(true);
  expect(lastOf(tab, 1)).toMatchObject({ matched: 3, done: true });
});

it('a tally leaves with its tab', async () => {
  const { server, step } = stepped({ samples: [numbers('a.jsonl', 1_000)] });
  const tab = open(server);
  const other = open(server);
  await tally(tab, [1], 'n >= 0');
  expect(server.pending.followers.size).toBe(1);
  tab.transport.close();
  forget(tab);
  const change: Change = { kind: 'delete', container: [], id: '0' };
  await other.ask('change.add', { file: 1, change });
  step.next();
  await settle();
  expect(tab.events).toEqual([]);
  expect(server.pending.followers.size).toBe(0);
});

it('a tally follows a file', async () => {
  const samples = [numbers('a.jsonl', 200), numbers('b.jsonl', 200), numbers('c.jsonl', 200)];
  const server = new DemoServer({ samples });
  const tab = open(server);
  const { container } = server.pending.rowsOf(server.file(2), []);
  const idAt = (at: number) => container.record(at).id;
  const sizeAt = (at: number) => container.record(at + 1).at - container.record(at).at;
  await tally(tab, [1, 2, 3], 'n < 10');
  await doneOf(tab);
  const all = lastOf(tab, 2)?.bytes ?? 0;
  /** After a step: one new count of the second file, and nothing of the others. */
  const after = async (work: Promise<unknown>): Promise<FileCount> => {
    await work;
    await until(() => talliesOf(tab).at(-1)?.done === true, 'the new count');
    await settle();
    const told = talliesOf(tab);
    expect(new Set(told.flatMap(({ counts }) => counts.map(({ file }) => file)))).toEqual(new Set([2]));
    expect(told.filter(({ done }) => done)).toHaveLength(1);
    forget(tab);
    return told.at(-1)?.counts.at(-1) as FileCount;
  };
  forget(tab);

  const gone: Change = { kind: 'delete', container: [], id: idAt(3) };
  const one = await after(tab.ask('change.add', { file: 2, change: gone }));
  expect(one).toEqual({ file: 2, rev: 1, matched: 9, bytes: all - sizeAt(3), checked: 199, done: true });
  // A changed record has its size in the file, and a new one has none.
  const set: Change = { kind: 'set', container: [], id: idAt(50), path: ['n'], text: '4' };
  const two = await after(tab.ask('change.add', { file: 2, change: set }));
  expect(two).toMatchObject({ rev: 2, matched: 10, bytes: all - sizeAt(3) + sizeAt(50) });
  const insert: Change = { kind: 'insert', container: [], after: null, text: '{"n":1}' };
  const three = await after(tab.ask('change.add', { file: 2, change: insert }));
  expect(three).toMatchObject({ rev: 3, matched: 11, bytes: two.bytes, checked: 200 });
  expect(await after(tab.ask('change.undo', { file: 2 }))).toMatchObject({ matched: 10, bytes: two.bytes });
  await after(tab.ask('change.redo', { file: 2 }));

  // After a save all have the size that they have in the new file.
  const saved = await after(tab.ask('save', { file: 2 }));
  expect(saved).toMatchObject({ matched: 11, checked: 200, rev: server.file(2).rev });
  expect(saved.bytes).toBeGreaterThan(two.bytes);
  const read = await after(tab.ask('file.reload', { file: 2 }));
  expect(read).toMatchObject({ matched: 11, bytes: saved.bytes, rev: server.file(2).rev });

  await tab.ask('file.close', { file: 2 });
  await settle();
  expect(talliesOf(tab)).toEqual([]);
  // The others are followed as before.
  await tab.ask('change.add', { file: 3, change: { kind: 'delete', container: [], id: '0' } });
  await until(() => lastOf(tab, 3)?.matched === 9, 'the count of the third');
});

/** Numbers that look random and are the same in every run. */
function dice(seed: number): (below: number) => number {
  let state = seed;
  return (below) => {
    state = (Math.imul(state, 1_103_515_245) + 12_345) >>> 0;
    return (state >>> 8) % below;
  };
}

it('what a tally has followed is what a new one counts', async () => {
  const server = new DemoServer({ samples: [numbers('a.jsonl', 90), numbers('b.jsonl', 90)] });
  const [tab, fresh] = [open(server), open(server)];
  const text = 'n < 60 and n not in [5, 6, 7]';
  await tally(tab, [1, 2], text);
  await doneOf(tab);
  const roll = dice(7);
  for (let round = 0; round < 30; round++) {
    const file = 1 + roll(2);
    const ids = [...recordIds(server, file)];
    const id = ids[roll(ids.length)] as string;
    const n = `${roll(120)}`;
    const work = [
      () => tab.ask('change.add', { file, change: { kind: 'delete', container: [], id } }),
      () => tab.ask('change.add', { file, change: { kind: 'set', container: [], id, path: ['n'], text: n } }),
      () =>
        tab.ask('change.add', {
          file,
          change: { kind: 'insert', container: [], after: id, text: `{"n":${n}}` },
        }),
      () => tab.ask('change.undo', { file }),
      () => tab.ask('change.redo', { file }),
      () => tab.ask(round % 4 === 0 ? 'save' : 'change.undo', { file }),
    ][roll(6)] as () => Promise<unknown>;
    // What was deleted cannot be changed.
    await work().catch(({ code }) => expect(code).toBe('change_refused'));
    await tally(fresh, [1, 2], text);
    await doneOf(fresh);
    const facts = (of: TestTab) => [1, 2].map((one) => ({ ...lastOf(of, one) }));
    await until(() => JSON.stringify(facts(tab)) === JSON.stringify(facts(fresh)), `round ${round}`);
  }
});

it('a bulk change over many records is counted in its time', async () => {
  const step = new Stepper();
  const samples = [numbers('a.jsonl', 6_000), numbers('b.jsonl', 10)];
  const server = new DemoServer({ samples, filtering: { records: 2_000, step } });
  const tab = open(server);
  const steps = async (count: number) => {
    for (let i = 0; i < count; i++) {
      step.next();
      await settle();
    }
  };
  await tally(tab, [1, 2], 'n >= 0');
  const view = await viewOf(tab, 1, 'n >= 0');
  await steps(4);
  expect(talliesOf(tab).at(-1)?.done).toBe(true);
  const all = lastOf(tab, 1);
  forget(tab);
  const action = { op: 'set', path: 'n', text: '-1' } as const;
  await tab.ask('change.add', { file: 1, change: { kind: 'bulk', view, action } });
  await settle();
  expect(talliesOf(tab).at(-1)).toMatchObject({ done: false, counts: [{ file: 1, rev: 1, matched: 6_000 }] });
  await steps(5);
  expect(lastOf(tab, 1)).toMatchObject({ matched: 0, bytes: 0, checked: 6_000, done: true });
  await tab.ask('change.undo', { file: 1 });
  await steps(5);
  expect(talliesOf(tab).at(-1)?.done).toBe(true);
  expect(lastOf(tab, 1)).toEqual({ ...all, rev: 2 });
});

it('a change in a list of a record counts for its record', async () => {
  const server = new DemoServer({ samples: [fileOf(['{"a":[3]}', '{"a":[1,2]}'])] });
  const tab = open(server);
  await tally(tab, [1], 'a[*] == 2');
  await doneOf(tab);
  forget(tab);
  const [record = 0] = [server.pending.rowsOf(server.file(1), []).container.record(1).at];
  const change: Change = { kind: 'delete', container: [`${record}`, 'a'], id: `${record + 8}` };
  const touched: (number[] | null)[] = [];
  server.pending.followers.add((_, keys) => {
    touched.push(keys && [...keys.positions()]);
    return undefined;
  });
  await tab.ask('change.add', { file: 1, change });
  await until(() => talliesOf(tab).length > 0, 'the new count');
  expect(talliesOf(tab)).toEqual([
    expect.objectContaining({ counts: [expect.objectContaining({ matched: 0, rev: 1 })], done: true }),
  ]);
  // The file is told of its record, and not of the item.
  expect(touched).toEqual([[1]]);
});

it('a file is saved or closed while it is counted', async () => {
  const samples = Array.from({ length: 10 }, (_, at) => numbers(`${at}.jsonl`, 300));
  const { server, step } = stepped({ samples });
  const tab = open(server);
  await tally(
    tab,
    Array.from({ length: 10 }, (_, at) => at + 1),
    'n >= 0',
  );
  step.next();
  await settle();
  await tab.ask('change.add', { file: 1, change: { kind: 'delete', container: [], id: '0' } });
  await tab.ask('save', { file: 1 });
  await tab.ask('file.close', { file: 2 });
  forget(tab);
  for (let i = 0; i < 9; i++) {
    step.next();
    await settle();
  }
  expect(lastOf(tab, 1)).toMatchObject({ matched: 299, done: true });
  expect(toldOf(tab, 1).at(-1)?.rev).toBe(server.file(1).rev);
  expect(toldOf(tab, 2)).toEqual([]);
  expect(lastOf(tab, 10)).toMatchObject({ matched: 300, done: true });
  expect(talliesOf(tab).at(-1)?.done).toBe(true);
  // One that is not open cannot be counted.
  await tally(tab, [2], 'n >= 0');
  await doneOf(tab);
  expect(talliesOf(tab).at(-1)?.counts).toEqual([{ file: 2, ...FAILED }]);
});

it('a file that is closed keeps no place and is told no more', async () => {
  const step = new Stepper();
  const samples = Array.from({ length: 9 }, (_, at) => numbers(`${at}.jsonl`, 128));
  const server = new DemoServer({
    ...{ samples, indexing: { steps: 2, step }, filtering: { records: 1_000, step } },
  });
  const tab = open(server);
  const ids = Array.from({ length: 9 }, (_, at) => at + 1);
  await tally(tab, ids, 'n >= 0');
  await settle();
  // The index of a closed file never goes on, and 8 of them would keep the ninth waiting.
  await Promise.all(ids.slice(0, 8).map((file) => tab.ask('file.close', { file })));
  step.next();
  await settle();
  step.next();
  await doneOf(tab);
  expect(lastOf(tab, 9)).toMatchObject({ matched: 128 });
});

it('what was found in a file is not told once it is closed', async () => {
  const { server, step } = stepped({ samples: [numbers('a.jsonl', 300), numbers('b.jsonl', 300)] });
  const tab = open(server);
  await tally(tab, [1, 2], 'n >= 0');
  await settle();
  forget(tab);
  const closed = tab.ask('file.close', { file: 1 });
  step.next();
  await closed;
  await settle();
  expect(toldOf(tab, 1)).toEqual([]);
  expect(lastOf(tab, 2)).toMatchObject({ checked: 100 });
});

it('the last file is closed while it is counted', async () => {
  const { server, step } = stepped({ samples: [numbers('a.jsonl', 50), numbers('b.jsonl', 300)] });
  const tab = open(server);
  await tally(tab, [1, 2], 'n >= 0');
  step.next();
  await settle();
  expect(talliesOf(tab).at(-1)?.done).toBe(false);
  forget(tab);
  await tab.ask('file.close', { file: 2 });
  await settle();
  expect(talliesOf(tab)).toEqual([expect.objectContaining({ counts: [], done: true })]);
});

it('a tally waits for the index of a file', async () => {
  const step = new Stepper();
  const samples = [numbers('a.jsonl', 640)];
  const tab = open(
    new DemoServer({ samples, indexing: { steps: 2, step }, filtering: { records: 1_000, step } }),
  );
  await tally(tab, [1], 'n >= 0');
  await settle();
  expect(lastOf(tab, 1)).toMatchObject({ checked: 0, done: false });
  step.next();
  await settle();
  expect(lastOf(tab, 1)).toMatchObject({ checked: 320, done: false });
  expect(talliesOf(tab).at(-1)?.done).toBe(false);
  await settle();
  step.next();
  await doneOf(tab);
  expect(lastOf(tab, 1)).toMatchObject({ matched: 640, checked: 640, done: true });
});

it('a tally counts what a search finds', async () => {
  const samples = [
    named('a.jsonl', fileOf(['{"n":1,"t":"Timed OUT"}', '{"n":2,"t":"fine"}', '{"n":3,"t":"a timed out"}'])),
    named('b.jsonl', fileOf(['{"n":9,"t":"\\u0074imed out"}', '{"n":2,"t":"timed out"}'])),
    objectOf({ 'timed out': { n: 7 }, other: { n: 1 } }),
  ];
  const tab = open(new DemoServer({ samples }));
  const files = [{ file: 1 }, { file: 2 }, { file: 3 }];
  const within = [{ text: 'timed out', search: true }];
  const matched = async (text: string) => {
    newest = (await tab.ask('tally.open', { files, spec: { mode: 'filter', text, within } })).tally;
    await doneOf(tab);
    return [1, 2, 3].map((file) => lastOf(tab, file)?.matched);
  };
  // Alone it is a filter, too.
  expect(await matched('')).toEqual([2, 2, 1]);
  expect(await matched('n < 3')).toEqual([1, 1, 0]);
});

it('a file is read again while it is indexed', async () => {
  const step = new Stepper();
  const samples = [numbers('a.jsonl', 640), numbers('b.jsonl', 10)];
  const server = new DemoServer({
    ...{ samples, indexing: { steps: 2, step }, filtering: { records: 1_000, step } },
  });
  const tab = open(server);
  await tally(tab, [1, 2], 'n >= 0');
  step.next();
  await settle();
  expect(lastOf(tab, 1)).toMatchObject({ checked: 320, done: false });
  server.readAgain(server.file(1));
  for (let i = 0; i < 4; i++) {
    await settle();
    step.next();
  }
  await doneOf(tab);
  expect(lastOf(tab, 1)).toMatchObject({ matched: 640, rev: server.file(1).rev, done: true });
});

it('others have their turn while many files are counted', async () => {
  const samples = Array.from({ length: 60 }, (_, at) => numbers(`${at}.jsonl`, 100));
  const tab = open(new DemoServer({ samples }));
  const ids = samples.map((_, at) => at + 1);
  await tally(tab, ids, 'n >= 0');
  let turns = 0;
  while (talliesOf(tab).at(-1)?.done !== true) {
    await new Promise((resolve) => setTimeout(resolve));
    turns += 1;
  }
  // 8 files are done in one turn, and the first message comes before the last file.
  expect(turns).toBeGreaterThanOrEqual(60 / 8 - 1);
  expect(talliesOf(tab)[0]?.done).toBe(false);
});

it('a tally of nothing', async () => {
  const tab = open(new DemoServer({ samples: [numbers('a.jsonl', 5)] }));
  await tally(tab, [], 'n > 0');
  await doneOf(tab);
  expect(talliesOf(tab)).toEqual([expect.objectContaining({ counts: [], done: true })]);
  const schema = { mode: 'schema', schema: '{}', show: 'matches' } as const;
  await expect(tab.ask('tally.open', { files: [{ file: 1 }], spec: schema })).rejects.toMatchObject({
    code: 'internal',
  });
});

// ------------------------------------------------------------------------- fields

it('a profile of several files', async () => {
  const samples = [
    named('a.jsonl', fileOf(['{"level":"info","user":{"id":1}}', '{"level":"error","user":{"id":2}}'])),
    named('b.jsonl', fileOf(['{"code":7,"user":{"name":"x"}}', '{"level":"info"}'])),
    named('c.jsonl', fileOf(['{"size":1}', '{"size":2}', '{"size":3}', '{"size":4}'])),
    objectOf({ one: 1, two: { size: 5 }, three: [] }),
  ];
  const tab = open(new DemoServer({ samples }));
  const profile = (file: FileId, more?: FileId[]) =>
    tab.ask('profile.get', { file, container: [], ...(more && { more }) });
  const shares = ({ fields }: Awaited<ReturnType<typeof profile>>) =>
    Object.fromEntries(fields.map(({ path, presence }) => [path, presence]));

  const two = await profile(1, [2]);
  expect(two).toMatchObject({ sampled: 4, whole: true });
  expect(two.members).toBeUndefined();
  expect(shares(two)).toEqual({ level: 0.75, user: 0.75, 'user.id': 0.5, 'user.name': 0.25, code: 0.25 });
  // Those of the first file, and behind them what only a later one has.
  expect(two.fields.map(({ path }) => path)).toEqual(['level', 'user', 'user.id', 'user.name', 'code']);
  expect(two.fields[0]?.top).toEqual([
    { value: '"info"', share: 0.5 },
    { value: '"error"', share: 0.25 },
  ]);
  expect(two.suggestions).toContainEqual({
    ...{ group: 'missing', text: 'missing(level)', field: 'level', share: 0.25 },
  });
  const three = await profile(1, [2, 3]);
  expect(three.sampled).toBe(8);
  expect(shares(three)).toMatchObject({ level: 0.375, size: 0.5 });
  // One file is one file, also when it is named twice.
  expect({ ...(await profile(1, [1])), re: 0 }).toEqual({ ...(await profile(1)), re: 0 });
  // The values of the keys of an object are its records.
  const beside = await profile(1, [4]);
  expect(beside).toMatchObject({ sampled: 5, whole: true });
  expect(beside.members).toBeUndefined();
  expect(shares(beside)).toEqual({ level: 0.4, user: 0.4, 'user.id': 0.4, size: 0.2 });
  const before = await profile(4, [1]);
  expect(before.members).toBeUndefined();
  expect(before.fields.map(({ path }) => path)).toEqual(['size', 'level', 'user', 'user.id']);
  // One that is not open is left out, as long as there is another one.
  expect({ ...(await profile(1, [9])), re: 0 }).toEqual({ ...(await profile(1)), re: 0 });
  expect({ ...(await profile(9, [1])), re: 0 }).toEqual({ ...(await profile(1)), re: 0 });
  await expect(profile(8, [9])).rejects.toMatchObject({ code: 'not_open' });
  const ids = (count: number) => Array.from({ length: count - 1 }, (_, at) => 100 + at);
  expect((await profile(1, ids(500))).sampled).toBe(2);
  await expect(profile(1, ids(501))).rejects.toMatchObject({ code: 'bad_request' });
  const inside = tab.ask('profile.get', { file: 1, container: ['0', 'user'], more: [2] });
  await expect(inside).rejects.toMatchObject({ code: 'bad_request' });
});

it('the fields of several files are offered', async () => {
  const samples = [
    numbers('a.jsonl', 20),
    named('b.jsonl', fileOf(['{"color":"red"}', '{"color":"blue"}', '{"color":"red"}'])),
    objectOf({ one: { width: 1 } }),
  ];
  const tab = open(new DemoServer({ samples }));
  const offers = async (text: string, more?: FileId[], container: string[] = []) => {
    const fields = { file: 1, container, text, cursor: text.length, ...(more && { more }) };
    return (await tab.ask('analyze', fields)).completions.map(({ label }) => label);
  };
  expect(await offers('')).not.toContain('color');
  // No key makes the common profile.
  expect(await offers('', [2])).toEqual(await offers(''));
  await tab.ask('profile.get', { file: 1, container: [], more: [2] });
  expect(await offers('', [2])).toEqual(expect.arrayContaining(['n', 'color']));
  expect(await offers('color == ')).not.toContain('"red"');
  expect(await offers('color == ', [2])).toEqual(expect.arrayContaining(['"red"', '"blue"']));
  expect(await offers('', [1])).toEqual(await offers(''));
  // Not from what was known before a change.
  const change: Change = { kind: 'replace', container: [], id: '0', text: '{"shape":"round"}' };
  await tab.ask('change.add', { file: 2, change });
  expect(await offers('', [2])).toContain('shape');
  // Beside an object a record can have a name, whichever file is the first.
  expect(await offers('', [2])).not.toContain('$key');
  await tab.ask('profile.get', { file: 1, container: [], more: [3] });
  expect(await offers('', [3])).toEqual(expect.arrayContaining(['n', 'width', '$key']));
  await expect(offers('', [3], ['0'])).rejects.toMatchObject({ code: 'bad_request' });
  expect(await offers('', [9])).toEqual(await offers(''));
});

it('the fields that are offered are those of now', async () => {
  const lines = (name: string, ...texts: string[]) => named(name, fileOf(texts));
  const step = new Stepper();
  const samples = [
    numbers('a.jsonl', 20),
    lines('b.jsonl', '{"color":1}', '{"color":2}'),
    lines('c.jsonl', '{"width":1}', '{"width":2}'),
  ];
  const tab = open(new DemoServer({ samples }));
  const offersOf = async (of: TestTab, file: FileId) => {
    const files = { file: 1, container: [], more: [file] };
    await of.ask('profile.get', files);
    const fields = { ...files, text: '', cursor: 0 };
    return (await of.ask('analyze', fields)).completions.map(({ label }) => label);
  };
  // Another file with as many records, in the same state.
  expect(await offersOf(tab, 2)).toContain('color');
  const ofThird = await offersOf(tab, 3);
  expect(ofThird).toContain('width');
  expect(ofThird).not.toContain('color');
  // The same files after a change, and nothing between.
  const change: Change = { kind: 'replace', container: [], id: '0', text: '{"shape":"round"}' };
  await tab.ask('change.add', { file: 3, change });
  expect(await offersOf(tab, 3)).toContain('shape');
  // The same files, and more records of them are known.
  const late = Array.from({ length: 640 }, (_, n) => JSON.stringify(n < 500 ? { n } : { late: n }));
  const files = [numbers('a.jsonl', 20), lines('d.jsonl', ...late)];
  const other = open(new DemoServer({ samples: files, indexing: { steps: 2, step } }));
  step.next();
  await settle();
  expect(await offersOf(other, 2)).not.toContain('late');
  step.next();
  await settle();
  expect(await offersOf(other, 2)).toContain('late');
});

it('a profile does not wait for a file that is closed', async () => {
  const start = (first: SampleFile) => {
    const step = new Stepper();
    const samples = [first, numbers('b.jsonl', 640)];
    const server = new DemoServer({ samples, indexing: { steps: 2, step } });
    return { server, step, tab: open(server) };
  };
  /** Closes the second file and opens it again: only its index is not done then. */
  const openLate = async ({ step, tab }: ReturnType<typeof start>): Promise<FileId> => {
    for (let i = 0; i < 2; i++) {
      step.next();
      await settle();
    }
    await tab.ask('file.close', { file: 2 });
    return (await tab.ask('file.open', { path: '/b.jsonl' })).file.id;
  };
  const isReady = (tab: TestTab) => tab.events.some(({ ev }) => ev === 'profile.ready');

  // The first one has nothing, so the answer waits for the second.
  const empty = start(named('a.jsonl', fileOf([])));
  const late = await openLate(empty);
  const asked = empty.tab.ask('profile.get', { file: 1, container: [], more: [late] });
  await settle();
  expect(empty.server.pending.followers.size).toBe(1);
  await empty.tab.ask('file.close', { file: late });
  expect(await asked).toMatchObject({ sampled: 0, whole: true });
  expect(empty.server.pending.followers.size).toBe(0);

  // The answer is there, and the better one is waited for.
  const some = start(numbers('a.jsonl', 5));
  const other = await openLate(some);
  await some.tab.ask('profile.get', { file: 1, container: [], more: [other] });
  await settle();
  expect(isReady(some.tab)).toBe(false);
  await some.tab.ask('file.close', { file: other });
  await until(() => isReady(some.tab), 'the better profile');
  expect(some.server.pending.followers.size).toBe(0);
});

it('the profile of one file ends when it is closed, and goes on when it is read again', async () => {
  const start = () => {
    const step = new Stepper();
    const server = new DemoServer({ samples: [numbers('a.jsonl', 640)], indexing: { steps: 2, step } });
    return { server, step, tab: open(server) };
  };
  const closed = start();
  const refused = expect(closed.tab.ask('profile.get', { file: 1, container: [] })).rejects.toMatchObject({
    code: 'not_open',
  });
  await settle();
  await closed.tab.ask('file.close', { file: 1 });
  await refused;

  // After the answer nothing more is told of it.
  const later = start();
  later.step.next();
  await settle();
  await later.tab.ask('profile.get', { file: 1, container: [] });
  await settle();
  await later.tab.ask('file.close', { file: 1 });
  await settle();
  expect(later.tab.events.filter(({ ev }) => ev === 'profile.ready' || ev === 'error')).toEqual([]);
  expect(later.server.pending.followers.size).toBe(0);

  const again = start();
  const asked = again.tab.ask('profile.get', { file: 1, container: [] });
  await settle();
  again.server.readAgain(again.server.file(1));
  await settle();
  again.step.next();
  expect((await asked).sampled).toBe(320);
  await settle();
  again.step.next();
  await until(() => again.tab.events.some(({ ev }) => ev === 'profile.ready'), 'the better profile');
});

it('files that fit into a sample are read whole', async () => {
  // By its bytes alone the second one would have a part of its records.
  const wide = numbers('wide.jsonl', 100, 0, { a: 'x'.repeat(2_000) });
  const tab = open(new DemoServer({ samples: [wide, numbers('many.jsonl', 1_900)] }));
  const { sampled, whole, fields } = await tab.ask('profile.get', { file: 1, container: [], more: [2] });
  expect({ sampled, whole }).toEqual({ sampled: 2_000, whole: true });
  expect(fields.find(({ path }) => path === 'a')?.presence).toBe(0.05);
});

it('each file has its share of a sample', async () => {
  const samples = [
    numbers('large.jsonl', 10_000, 0, { large: 1 }),
    numbers('small.jsonl', 100, 0, { small: 1 }),
    numbers('tiny.jsonl', 5, 0, { tiny: 1 }),
  ];
  const tab = open(new DemoServer({ samples }));
  const alone = await tab.ask('profile.get', { file: 1, container: [] });
  expect(alone).toMatchObject({ sampled: 2_000, whole: false });
  const { sampled, whole, fields } = await tab.ask('profile.get', { file: 1, container: [], more: [2, 3] });
  expect(whole).toBe(false);
  const seen = (path: string) =>
    Math.round((fields.find((field) => field.path === path)?.presence ?? 0) * sampled);
  expect(seen('small')).toBe(20);
  expect(seen('tiny')).toBe(5);
  expect(seen('large')).toBeGreaterThan(1_900);
  expect(sampled).toBeLessThanOrEqual(2_000 + 2 * 20);
});

it('a better profile of several files follows when the last one is indexed', async () => {
  const step = new Stepper();
  const samples = [numbers('a.jsonl', 640), numbers('b.jsonl', 640)];
  const server = new DemoServer({ samples, indexing: { steps: 2, step } });
  const tab = open(server);
  const first = tab.ask('profile.get', { file: 1, container: [], more: [2] });
  await settle();
  step.next();
  expect((await first).whole).toBe(false);
  await settle();
  expect(tab.events.some(({ ev }) => ev === 'profile.ready')).toBe(false);
  step.next();
  await until(() => tab.events.some(({ ev }) => ev === 'profile.ready'), 'the better profile');
  expect(tab.events.filter(({ ev }) => ev === 'profile.ready')).toEqual([
    { ev: 'profile.ready', file: 1, container: [] },
  ]);
  const second = await tab.ask('profile.get', { file: 1, container: [], more: [2] });
  expect(second).toMatchObject({ sampled: 1_280, whole: true });
});

it('a file that is closed meanwhile is left out of a profile', async () => {
  const step = new Stepper();
  const samples = [numbers('a.jsonl', 640), numbers('b.jsonl', 640, 0, { b: 1 })];
  const tab = open(new DemoServer({ samples, indexing: { steps: 2, step } }));
  const asked = tab.ask('profile.get', { file: 1, container: [], more: [2] });
  await settle();
  await tab.ask('file.close', { file: 2 });
  step.next();
  const { sampled, fields } = await asked;
  expect(sampled).toBe(320);
  expect(fields.map(({ path }) => path)).toEqual(['n']);
  // Nor is it waited for.
  await settle();
  step.next();
  await until(() => tab.events.some(({ ev }) => ev === 'profile.ready'), 'the better profile');
});

// ------------------------------------------------------------------------- exports

it('an export of several views', async () => {
  const broken = fileOf(['{"n":1', '{"n":2']);
  if (Array.isArray(broken.content)) throw new Error('no list');
  const { make } = broken.content;
  broken.content.make = (at) => ({ text: make(at).text, valid: false, reason: 'the value is not complete' });
  const samples = [numbers('a.jsonl', 30), numbers('b.jsonl', 30, 20, { m: 1 }), named('c.jsonl', broken)];
  const server = new DemoServer({ samples });
  const tab = open(server);
  const first = await viewOf(tab, 1, 'n >= 25');
  const second = await viewOf(tab, 2, 'n >= 25');
  const third = await viewOf(tab, 3, null);
  const write = (more: number[], fields: object = {}): Promise<ExportAnswer> =>
    tab.ask('export', { view: first, more, format: 'jsonl', ...fields });
  expect(await write([])).toMatchObject({ records: 5, skipped: 0 });
  expect(await write([second])).toMatchObject({ records: 30, skipped: 0, failed: 0 });
  expect(await write([second, third])).toMatchObject({ records: 32 });
  expect(await write([second, third], { format: 'json', path: '/all.json' })).toMatchObject({
    ...{ records: 30, skipped: 2, path: '/all.json' },
  });
  // One after the other: the first that fails is that of the first view in which one does.
  const failing = { query: '$.map(r => "x".padStart(r.n > 26 ? 1e12 : 1).length)' };
  expect(await write([second], failing)).toMatchObject({ failed: 26, firstFailed: 28 });
  expect(await tab.ask('export', { view: second, more: [first], format: 'jsonl', ...failing })).toMatchObject(
    {
      firstFailed: 8,
    },
  );

  await expect(write([first])).rejects.toMatchObject({ code: 'bad_request' });
  const many = Array.from({ length: 500 }, (_, at) => 1_000 + at);
  await expect(write(many)).rejects.toMatchObject({ code: 'bad_request' });
  await expect(write([second, second])).rejects.toMatchObject({ code: 'bad_request' });
  const ofOther = await viewOf(open(server), 1, null);
  await expect(write([ofOther + 100])).rejects.toMatchObject({ code: 'not_open' });
  await expect(write([ofOther])).rejects.toMatchObject({ code: 'not_open' });
  const onItself = write([second], { path: '/b.jsonl', overwrite: true });
  await expect(onItself).rejects.toMatchObject({ code: 'write_failed' });
});

it('a table has the columns of all files', async () => {
  const step = new Stepper();
  const samples = [named('a.jsonl', fileOf(['1', '2'])), numbers('b.jsonl', 640)];
  const tab = open(new DemoServer({ samples, indexing: { steps: 2, step } }));
  const steps = async () => {
    for (let i = 0; i < 2; i++) {
      await settle();
      step.next();
    }
  };
  await steps();
  const first = await viewOf(tab, 1, null);
  // Its records have no fields, so there are no columns.
  await expect(tab.ask('export', { view: first, format: 'csv' })).rejects.toMatchObject({ code: 'query' });
  // The other one is indexed from the start, and is waited for.
  await tab.ask('file.close', { file: 2 });
  const { file } = await tab.ask('file.open', { path: '/b.jsonl' });
  const second = await viewOf(tab, file.id, null);
  const both = tab.ask('export', { view: first, more: [second], format: 'csv' });
  await steps();
  expect(await both).toMatchObject({ records: 642, skipped: 0, failed: 0 });
});

it('an export of several views can be stopped between them', async () => {
  const { server, step } = stepped({ samples: [numbers('a.jsonl', 50), numbers('b.jsonl', 5_000)] });
  const tab = open(server);
  const [first, second] = [await viewOf(tab, 1, null), await viewOf(tab, 2, null)];
  const running = tab.ask('export', { view: first, more: [second], format: 'jsonl', path: '/all.jsonl' });
  const stopped = expect(running).rejects.toMatchObject({ code: 'cancelled' });
  const target = tab.lastId();
  step.next();
  await settle();
  step.next();
  await settle();
  await tab.ask('cancel', { target });
  await stopped;
  const { entries } = await tab.ask('fs.list', { path: '/', all: true });
  expect(entries.map(({ name }) => name)).not.toContain('all.jsonl');
});
