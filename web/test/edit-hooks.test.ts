// @vitest-environment happy-dom
// What the session, the places and the demo server do for pending changes, whatever
// `Changes` and `DemoPending` make of it: which calls come, and what the host gives.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ChangeHost } from '../src/changes.ts';
import { DemoServer } from '../src/demo/server.ts';
import type { Editors } from '../src/editing.ts';
import type { LineRef, TabFile, TabPlace } from '../src/files.ts';
import type { Limits, RecordId, Stage, ViewRecord } from '../src/protocol/index.ts';
import type { Topic } from '../src/session.ts';
import { Windows } from '../src/windows.ts';
import { until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

/** What each session gives to its `Changes`. */
const made = vi.hoisted(() => ({ hosts: [] as unknown[] }));
vi.mock('../src/changes.ts', async (original) => {
  const real = await original<typeof import('../src/changes.ts')>();
  class Watched extends real.Changes {
    constructor(host: ChangeHost) {
      super(host);
      made.hosts.push(host);
    }
  }
  return { ...real, Changes: Watched };
});

const shownViews: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  made.hosts.length = 0;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const lines = fileOf(Array.from({ length: 500 }, (_, n) => JSON.stringify({ n })));
const SAMPLES = [
  { ...lines, name: 'one.jsonl' },
  { ...lines, name: 'two.jsonl' },
];
const NO_FILE = 99;

/** A page with two files, the first on the screen, and the topics that are told from now on. */
async function show() {
  const shown = await showView({ samples: SAMPLES });
  shownViews.push(shown);
  await drawn(shown);
  const { session } = shown;
  const [one, two] = session.files as [TabFile, TabFile];
  const told: Topic[] = [];
  for (const topic of ['changes', 'files', 'disk', 'place', 'notice'] as const) {
    session.on(topic, () => told.push(topic));
  }
  return { ...shown, one, two, told, host: made.hosts[0] as ChangeHost };
}

const updated = (file: number) => ({
  ...{ ev: 'changes.updated', file, count: 1, rev: 3, touched: ['0'], undoable: true, redoable: false },
});
const saving = (file: number) => ({ ev: 'save.progress', file, written: 1, total: 2, done: false });

it('an event of changes reaches the changes', async () => {
  const { session, backend, one, two } = await show();
  const take = vi.spyOn(session.changes, 'take').mockImplementation(() => {});
  const progress = vi.spyOn(session.changes, 'progress').mockImplementation(() => {});
  expect(session.active).toBe(one);
  for (const { info } of [one, two]) {
    backend.push(updated(info.id));
    expect(take).toHaveBeenLastCalledWith(expect.objectContaining({ file: info.id, rev: 3 }));
    backend.push(saving(info.id));
    expect(progress).toHaveBeenLastCalledWith(expect.objectContaining({ file: info.id, written: 1 }));
  }
  expect([take.mock.calls.length, progress.mock.calls.length]).toEqual([2, 2]);
});

it('another program still writes', async () => {
  const { session, backend, one, two, told, host } = await show();
  const late = ({ info }: TabFile) => backend.push({ ev: 'save.late', file: info.id });
  /** Runs what ends it, and says whether it was told. */
  const isToldBy = async (end: () => unknown) => {
    told.length = 0;
    await end();
    await until(() => !one.isLate, 'the end of it');
    return told.includes('changes');
  };
  expect([one.isLate, two.isLate]).toEqual([false, false]);
  late(two);
  expect([one.isLate, two.isLate, told]).toEqual([false, true, ['changes']]);

  late(one);
  expect(await isToldBy(() => host.moveTo(one, []))).toBe(true); // a save
  late(one);
  expect(await isToldBy(() => session.reload(one))).toBe(true);
  await until(() => Boolean(session.place?.windows), 'the view');
  late(one);
  // Another tab has read the file again: this one hears of it when it asks for something.
  const other = connect(backend.server);
  await other.ask('file.reload', { file: one.info.id });
  expect(one.isLate).toBe(true);
  expect(await isToldBy(() => session.goTo('last'))).toBe(true);
  other.transport.close();
  // Nothing of this was about the other file.
  expect(two.isLate).toBe(true);
});

it('an unknown file is no fault', async () => {
  const { session, backend, one, two, told } = await show();
  const { pending } = one;
  for (const message of [updated(NO_FILE), saving(NO_FILE), { ev: 'save.late', file: NO_FILE }]) {
    expect(() => backend.push(message)).not.toThrow();
  }
  expect([one.isLate, two.isLate, one.pending, told]).toEqual([false, false, pending, []]);
  expect(session.notice).toBeNull();
});

it('what the changes can ask of the session', async () => {
  const { session, client, one, two, told, host, view } = await show();
  expect(host.client).toBe(client);
  expect([host.active, host.place]).toEqual([one, one.place]);
  expect([host.fileOf(two.info.id), host.fileOf(NO_FILE)]).toEqual([two, null]);
  host.changed(two);
  expect(told).toEqual(['changes']);
  host.tell('Wait until the save is done');
  expect(session.notice).toBe('Wait until the save is done');

  // A second place of the first file, which keeps its view.
  const inside = one.placeAt(['0'], 2);
  const { windows } = one.place;
  if (!windows) throw new Error('The file has no view.');
  inside.windows = new Windows(client, one.info.id, ['0'], windows.view, client.hello?.limits as Limits);
  const ofInside = vi.spyOn(inside.windows, 'refresh');

  session.activate(two);
  expect([host.active, host.place]).toEqual([two, two.place]);
  await until(() => Boolean(two.place.windows), 'the view');
  const update = vi.spyOn(view, 'update');
  const pin = { id: '0', key: '', path: [], kind: 'compact' } satisfies LineRef;
  const refreshed = [one, two].map(({ place }) => {
    if (!place.windows) throw new Error('A file has no view.');
    return vi.spyOn(place.windows, 'refresh');
  });
  const [ofOne, ofTwo] = refreshed;
  host.refresh(one, 5, ['0'], pin);
  // What is not on the screen has no line to keep in its place.
  expect(update).not.toHaveBeenCalled();
  expect(ofOne).toHaveBeenCalledExactlyOnceWith(5, ['0']);
  expect(ofInside).toHaveBeenCalledExactlyOnceWith(5, ['0']);
  expect(ofTwo).not.toHaveBeenCalled();
  host.refresh(two, 6, null, pin);
  expect(update).toHaveBeenCalledExactlyOnceWith(expect.any(Function), pin);
  expect(ofTwo).toHaveBeenCalledExactlyOnceWith(6, null);
  expect(ofOne).toHaveBeenCalledOnce();
  expect(ofInside).toHaveBeenCalledOnce();
});

/** Answers the windows of a file from a list that the test changes. */
function edited({ backend, one }: Awaited<ReturnType<typeof show>>) {
  const { root } = backend.server.file(one.info.id);
  const rows = Array.from(
    { length: root.count },
    (_, at): ViewRecord => ({
      ...root.record(at),
      number: at + 1,
    }),
  );
  const list = { rows, rev: 0 };
  backend.reply = (message) => {
    if (message.op !== 'view.window') return undefined;
    const { from, dir, count, inclusive } = message;
    const start = 'id' in from ? list.rows.findIndex(({ id }) => id === from.id) : 0;
    const at = start + (inclusive ? 0 : dir);
    const [first, last] = dir === 1 ? [at, at + count] : [Math.max(0, at + 1 - count), at + 1];
    const isEnd = dir === 1 ? last >= list.rows.length : first === 0;
    return { records: list.rows.slice(first, last), end: isEnd ? 'end' : null, checked: 0, rev: list.rev };
  };
  const insert = (after: RecordId, id: RecordId) => {
    const at = list.rows.findIndex((row) => row.id === after);
    const row = { ...(list.rows[at] as ViewRecord), id, number: null, state: 'inserted' as const };
    list.rows = list.rows.toSpliced(at + 1, 0, row);
    list.rev += 1;
  };
  return Object.assign(list, { insert });
}

it('new and deleted rows keep the place', async () => {
  const page = await show();
  const { session, host, one, line, y, numbers, texts } = page;
  session.goTo({ number: 51 });
  await until(() => numbers()[0] === '51', 'the record');
  await settle();
  const list = edited(page);
  const [top, second, , pin] = [0, 1, 2, 3].map(line) as [LineRef, LineRef, LineRef, LineRef];
  const before = texts();
  const height = y(pin);
  expect(height).toBe(3 * LINE);
  const isDone = () => one.place.windows?.isOutdated === false && one.place.windows.rev === list.rev;
  const refresh = async (touched: RecordId[], pinned?: LineRef) => {
    host.refresh(one, list.rev, touched, pinned);
    await until(isDone, 'the new records');
    await settle();
  };

  // Above the top line: nothing moves.
  list.insert(list.rows[40]?.id as RecordId, 'new+1');
  await refresh(['new+1']);
  expect(texts()).toEqual(before);
  // Between the top line and the pinned one: the pinned one stays.
  list.insert(second.id, 'new+2');
  await refresh(['new+2'], pin);
  expect(y(pin)).toBe(height);
  expect([numbers()[0], line(1).id, numbers()[2]]).toEqual(['52', 'new+2', '53']);
  // It goes away again.
  list.rows = list.rows.filter(({ id }) => id !== 'new+2');
  list.rev += 1;
  await refresh(['new+2'], pin);
  expect(y(pin)).toBe(height);
  expect(numbers()[0]).toBe('51');
  // Without a pinned line the top one stays. The last pin counts no more.
  list.insert(second.id, 'new+3');
  await refresh(['new+3']);
  expect(y(top)).toBe(0);
  expect(y(pin)).toBe(height + LINE);
});

it('a change ends what was counted of other stages', async () => {
  const { session, one, host } = await show();
  const { place } = one;
  place.stageCounts.set(1, 5);
  let told = 0;
  session.on('stages', () => {
    told += 1;
  });
  host.refresh(one, 1, []);
  expect(session.stages.countOf(place, 1)).toBe(5); // no record is another one
  host.refresh(one, 2, ['0']);
  expect(session.stages.countOf(place, 1)).toBeNull();
  expect(told).toBe(1);
});

it('a list without records can get some', async () => {
  const page = await show();
  const { host, one, texts } = page;
  const list = edited(page);
  const { rows } = list;
  // As in an empty file: what is deleted stays in the list until it is saved.
  Object.assign(one.place.windows?.view as object, { records: 0 });
  Object.assign(list, { rows: [], rev: 1 });
  host.refresh(one, 1, null);
  await until(() => one.place.windows?.isEmpty === true, 'the empty list');
  await settle();
  Object.assign(list, { rows: rows.slice(0, 1), rev: 2 });
  host.refresh(one, 2, ['0']);
  await until(() => texts().length === 1, 'the record');
});

it('a save leads each place on', async () => {
  const { session, backend, one, two, host } = await show();
  const inside = one.placeAt(['0'], 2);
  const moved = [one.place, inside, two.place].map((place) => vi.spyOn(place, 'moveTo'));
  const { windows } = one.place;
  const seen: unknown[] = [];
  moved[0]?.mockImplementation(() => void seen.push(one.place.windows));
  const anchors = [{ view: windows?.view.id ?? 0, container: [], anchor: '9', ids: {} }];
  const opened = backend.count('view.open');
  // Whoever hears of it finds the new view on its way already.
  const isOpening: boolean[] = [];
  session.on('files', () => isOpening.push(one.place.opening !== null));
  host.moveTo(one, anchors);
  // Before the view is gone: the anchors name it.
  expect(seen).toEqual([windows]);
  expect(windows).not.toBeNull();
  expect(moved.map(({ mock }) => mock.calls)).toEqual([[[anchors]], [[anchors]], []]);
  expect(one.place.windows).not.toBe(windows);
  // As one action.
  expect(isOpening).toEqual([true]);
  await until(() => one.place.windows !== null, 'the new view');
  expect(backend.count('view.open')).toBe(opened + 1);
  expect(session.place).toBe(one.place);
});

it('a place that was saved keeps its share', async () => {
  const { one } = await show();
  const place = one.place as TabPlace;
  const anchor = { id: '7', line: 1, px: 2 };
  place.stages = [{ id: 1, text: 'n > 1' }] satisfies Stage[];
  place.left.set(1, { anchor, fraction: 0.75 });
  Object.assign(place, { anchor, fraction: 0.25, current: { id: '7', key: '', path: [], kind: 'compact' } });
  place.moveTo([]);
  expect(place).toMatchObject({ anchor: null, fraction: 0.25, current: null });
  expect(place.left.get(1)).toEqual({ anchor: null, fraction: 0.75 });
});

it('the rev of the windows never goes down', async () => {
  const { one } = await show();
  const { windows } = one.place;
  expect(windows?.rev).toBe(0);
  windows?.refresh(5, ['0']);
  windows?.refresh(3, null);
  expect(windows?.rev).toBe(5);
});

it('the editors are there when the panels are', async () => {
  const { session } = await show();
  expect(session.editors).toBeNull();
  const editors = {} as Editors;
  session.attachEditors(editors);
  expect(session.editors).toBe(editors);
});

it('the demo forgets the changes of a file', () => {
  const server = new DemoServer({ samples: SAMPLES });
  const forget = vi.spyOn(server.pending, 'forget');
  server.readAgain(server.file(1));
  expect(forget).toHaveBeenCalledExactlyOnceWith(1);
  server.closeFile(2);
  expect(forget.mock.calls).toEqual([[1], [2]]);
});
