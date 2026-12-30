// @vitest-environment happy-dom
// What the page does with pending changes. The test itself is the server for every request of
// changes and saves, so that answers and events come in the order that it wants. All else is
// answered by the demo server.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoServer, Stepper } from '../src/demo/server.ts';
import type { LineRef, TabFile, TabPlace } from '../src/files.ts';
import type {
  Change,
  ChangeEntry,
  ContainerPath,
  ErrorCode,
  FileId,
  RecordId,
  RequestMessage,
  ViewRecord,
} from '../src/protocol/index.ts';
import * as editing from '../src/texts/editing.ts';
import * as records from '../src/texts/records.ts';
import type { Op } from '../src/transport.ts';
import type { Windows } from '../src/windows.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, type Shown, showView } from './view.ts';

const shownViews: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const LINES = Array.from({ length: 300 }, (_, n) => JSON.stringify({ n, items: [{ a: n }, { a: 1 }] }));
const sample = (name: string): SampleFile => ({ ...fileOf(LINES), name });
const NAMES = ['one', 'two', 'three', 'four', 'five', 'six'].map((name) => `${name}.jsonl`);

/** These have no answer but that of the test. */
const isOurs = (op: Op) =>
  op.startsWith('change') ||
  op === 'save' ||
  op === 'save.as' ||
  op === 'bulk.preview' ||
  op === 'container.find';

/** A page with the first of these files on the screen. */
async function show(names = NAMES.slice(0, 2)) {
  const shown = await showView({ samples: names.map(sample) });
  shownViews.push(shown);
  await drawn(shown);
  const { session, backend } = shown;
  backend.sent.length = 0;
  const answers: { [op: string]: (message: RequestMessage) => object } = {};
  backend.reply = (message) => answers[message.op]?.(message) ?? (isOurs(message.op) ? 'hold' : undefined);
  const files = [...session.files] as TabFile[];
  const [one, two] = files as [TabFile, TabFile];
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  let told = 0;
  session.on('changes', () => {
    told += 1;
  });
  /** Answers the newest request of a kind, or an older one. */
  const answer = async (op: Op, content: object, back = 0) => {
    // The newest one is on its way.
    for (let turn = 0; turn < 3; turn++) await new Promise((resolve) => setTimeout(resolve));
    await until(() => backend.count(op) > back, op);
    backend.push({ re: backend.requests(op).at(-1 - back)?.id, ...content });
    await settle();
  };
  const refuse = (op: Op, code: ErrorCode, back = 0) => answer(op, failure(code), back);
  const updated = (rev: number, count: number, touched: RecordId[] | null = ['0'], file = one) =>
    backend.push({
      ...{ ev: 'changes.updated', file: file.info.id, count, rev, touched },
      ...{ undoable: count > 0, redoable: false },
    });
  const progress = (written: number, more: object = {}, file = one) =>
    backend.push({
      ...{ ev: 'save.progress', file: file.info.id, written, total: 100, done: false, ...more },
    });
  /** Another tab, or the server by itself, tells the list of files. */
  const tellFiles = (change: (id: FileId) => object) =>
    backend.push({
      ev: 'files.updated',
      files: files.map(({ info }) => ({ ...info, ...change(info.id) })),
    });
  const sent = () => backend.sent.map(({ op }) => op).filter(isOurs);
  return {
    ...{ ...shown, changes: session.changes, answers, files, one, two, notices, answer, refuse, updated },
    ...{ progress, tellFiles, sent, told: () => told },
  };
}

/** So many changes are pending in the files, as the server says it. Its own are not used here. */
const pend = (server: DemoServer, counts: { [file: FileId]: number }) =>
  vi.spyOn(server.pending, 'count').mockImplementation(({ info }) => counts[info.id] ?? 0);

const set = (id: RecordId, container: ContainerPath = []): Change => ({
  ...{ kind: 'set', container, id, path: ['n'], text: '7' },
});
const deleted = (seq: number, id: RecordId): ChangeEntry => ({
  ...{ seq, kind: 'delete', container: [], id, number: 1 },
});
const inserted = (seq: number): ChangeEntry => ({
  ...{ seq, kind: 'insert', container: [], id: `0+${seq}`, number: 1, after: '{}' },
});
const bulk = (seq: number, action: object = { op: 'delete' }) =>
  ({
    ...{ seq, kind: 'bulk', container: [], action, where: { mode: 'filter', text: 'n > 1' }, count: 3 },
  }) as ChangeEntry;
const listed = (rev: number, changes: ChangeEntry[], older?: number) => ({
  ...{ changes, rev, undoable: true, redoable: false },
  ...(older !== undefined && { older }),
});
const lineOf = (id: RecordId): LineRef => ({ id, key: '[]', path: [], kind: 'compact' });
/** Whether a promise has ended by now. */
const ended = (promise: Promise<unknown>) => {
  const state = { isEnded: false };
  const end = () => {
    state.isEnded = true;
  };
  promise.then(end, end);
  return state;
};

// ------------------------------------------------------------ the actions

it.each(['taken', 'refused'])('save waits for the change before it: %s', async (how) => {
  const { changes, one, answer, refuse, sent, notices } = await show();
  one.pending = { ...one.pending, count: 1 };
  const added = changes.add(set('0'));
  const saved = changes.save(one);
  saved.catch(() => {});
  await settle();
  expect(sent()).toEqual(['change.add']);
  if (how === 'taken') await answer('change.add', { seq: 4 });
  else await refuse('change.add', 'change_refused');
  expect(await added).toBe(how === 'taken' ? '' : null);
  expect(notices).toEqual(how === 'taken' ? [] : ['The server says change_refused.']);
  await settle();
  expect(sent()).toEqual(['change.add', 'save']);
});

it('the first change is saved although its event is not there yet', async () => {
  const { changes, one, answer, sent } = await show();
  const added = changes.add(set('0'));
  changes.save(one).catch(() => {});
  await answer('change.add', { seq: 1 });
  await added;
  expect(one.pending.count).toBe(0);
  expect(sent()).toEqual(['change.add', 'save']);
});

it('without a change nothing is saved', async () => {
  const { changes, one, updated, sent } = await show();
  await changes.save(one);
  updated(1, 1);
  updated(2, 0);
  await changes.save(one);
  expect(sent()).toEqual([]);
});

it('after the event of a change its number counts again', async () => {
  const { changes, one, answer, updated, sent } = await show();
  const added = changes.add(set('0'));
  await answer('change.add', { seq: 1 });
  await added;
  updated(1, 1);
  updated(2, 0); // another tab has taken it back
  await changes.save(one);
  expect(sent()).toEqual(['change.add']);
});

it('another tab begins a save while this one waits with its own', async () => {
  const { changes, one, answer, progress, sent } = await show();
  const added = changes.add(set('0'));
  const saved = changes.save(one);
  saved.catch(() => {});
  progress(10);
  await answer('change.add', { seq: 1 });
  await added;
  await expect(saved).rejects.toMatchObject({ code: 'saving' });
  expect(sent()).toEqual(['change.add']);
});

it('the answer to a save of a file that was closed', async () => {
  const { changes, session, one, two, backend, updated, answer } = await show();
  updated(1, 1);
  const saved = changes.save(one);
  await until(() => backend.count('save') > 0);
  backend.push({ ev: 'files.updated', files: [two.info] });
  expect(session.files).toEqual([two]);
  const moved = vi.spyOn(one, 'moveTo');
  await answer('save', { file: one.info, identity: {}, anchors: [] });
  await saved;
  expect(moved).not.toHaveBeenCalled();
});

it('a change reaches the server once', async () => {
  const { changes, one, backend, answer, updated } = await show();
  const added = changes.add(set('0'), lineOf('0'));
  await until(() => backend.count('change.add') > 0);
  expect(backend.requests('change.add')).toMatchObject([{ file: one.info.id, change: set('0') }]);
  await answer('change.add', { seq: 1, id: '0+1' });
  expect(await added).toBe('0+1');
  // Not guessed.
  expect(one.pending).toMatchObject({ count: 0, rev: 0 });
  updated(1, 1);
  expect(one.pending).toMatchObject({ count: 1, rev: 1, undoable: true, redoable: false, entries: null });
  await settle();
  expect(backend.count('change.add')).toBe(1);
});

it.each([
  ['the answer first', ['answer', 'other', 'own']],
  ['the event first', ['other', 'own', 'answer']],
  ['in between', ['other', 'answer', 'own']],
  ['the older event last', ['own', 'answer', 'other']],
])('an answer and an event cross: %s', async (_, order) => {
  const { changes, one, answer, updated } = await show();
  const added = changes.add(set('0'));
  for (const what of order) {
    if (what === 'answer') await answer('change.add', { seq: 6 });
    else if (what === 'other') updated(5, 4);
    else updated(6, 5);
  }
  expect(await added).toBe('');
  expect(one.pending).toMatchObject({ count: 5, rev: 6 });
});

it('an older event still says which records are others', async () => {
  const { changes, one, answer, updated } = await show();
  const { windows } = one.place;
  const refresh = vi.spyOn(windows as NonNullable<typeof windows>, 'refresh');
  const list = changes.list(one);
  // The list was faster than the event of its state.
  await answer('change.list', listed(3, [deleted(1, '0')]));
  await list;
  expect(one.pending).toMatchObject({ count: 1, rev: 3 });
  updated(3, 1, ['0']);
  expect(refresh).toHaveBeenCalledExactlyOnceWith(3, ['0']);
  expect(one.pending.entries).toHaveLength(1); // it is the list of just this state
});

const CODES: ErrorCode[] = [
  ...(['change_refused', 'exists', 'saving', 'counting', 'too_large', 'changed', 'bad_id'] as const),
  ...(['container_gone', 'not_open', 'internal'] as const),
];
it('a refusal is told and changes nothing', async () => {
  const { changes, one, backend, refuse, notices, sent } = await show();
  const before = one.pending;
  const calls: [Op, () => Promise<unknown>][] = [
    ['change.add', () => changes.add(set('0'))],
    ['change.undo', () => changes.undo()],
    ['change.redo', () => changes.redo()],
    ['change.discard', () => changes.discard()],
    ['change.revert', () => changes.revert(3)],
    ['changes.export', () => changes.exportChanges(one)],
  ];
  const told: Partial<Record<Op, null | false>> = {
    'change.add': null,
    'change.undo': false,
    'change.redo': false,
  };
  for (const [op, call] of calls) {
    for (const code of op === 'change.add' ? CODES : CODES.slice(0, 3)) {
      notices.length = 0;
      const done = call();
      await refuse(op, code);
      // The same code is told of a list that was read again. Here it is the file that is closed.
      const isAsked = code === 'not_open' && op !== 'changes.export';
      if (isAsked) await refuse('change.list', 'not_open');
      expect(await done).toBe(told[op]);
      expect(notices, `${op}, ${code}`).toEqual([`The server says ${code}.`]);
    }
  }
  expect(one.pending).toEqual(before);
  expect(sent().filter((op) => op !== 'change.list')).toHaveLength(CODES.length + 3 * (calls.length - 1));
  expect(backend.count('change.list')).toBe(1);
  // A fault of the page is nothing for the user.
  vi.spyOn(console, 'error').mockImplementation(() => {});
  notices.length = 0;
  const done = changes.undo();
  await refuse('change.undo', 'bad_request');
  await done;
  expect(notices).toEqual([]);
});

it('a change while saving is not sent', async () => {
  const { changes, one, two, session, progress, sent, notices } = await show();
  progress(10);
  expect(one.pending.saving).toBe(0.1);
  const calls = [
    () => changes.add(set('0')),
    () => changes.undo(),
    () => changes.redo(),
    () => changes.discard(),
    () => changes.revert(1),
    () => changes.restore('0'),
  ];
  const done = await Promise.all(calls.map((call) => call()));
  expect(done).toEqual([null, false, false, undefined, undefined, undefined]);
  expect(changes.mayEdit('0')).toBe(false);
  expect(notices).toEqual(new Array(calls.length + 1).fill(editing.waitForSave));
  await expect(changes.addBulk(one.place, { op: 'delete' })).rejects.toMatchObject({
    ...{ code: 'saving', message: editing.waitForSave },
  });
  await expect(changes.save(one)).rejects.toMatchObject({ code: 'saving' });
  await expect(changes.saveAs(one, '/x')).rejects.toMatchObject({ code: 'saving' });
  expect(sent()).toEqual([]);
  // The other file is not being saved.
  session.activate(two);
  void changes.undo();
  expect(sent()).toEqual(['change.undo']);
});

it('with `--read-only` nothing is asked for', async () => {
  const { changes, client, session, backend, one, sent, notices } = await show();
  Object.assign(client.hello as object, { readOnly: true });
  one.pending = { ...one.pending, count: 1 };
  expect(changes.mayEdit('0')).toBe(false);
  expect(await changes.add(set('0'))).toBeNull();
  await Promise.all([
    changes.undo(),
    changes.redo(),
    changes.discard(),
    changes.revert(1),
    changes.restore('0'),
    changes.addBulk(one.place, { op: 'delete' }),
  ]);
  await changes.save(one);
  expect([sent(), notices]).toEqual([[], []]);
  // There is no save for which anything would have to be kept.
  session.toggleFold(lineOf('0'));
  one.place.windows?.look('0', '0', 1);
  one.place.windows?.hintNow();
  expect(backend.requests('view.hint').every(({ keep }) => keep === undefined)).toBe(true);
  expect(one.place.kept()).toEqual(['0']);
});

it('with `--read-only`, a connection that comes back is not asked about changes', async () => {
  const { client, backend, one, sent } = await show();
  one.place.anchor = { id: '0', line: 0, px: 0 };
  const [connect] = [backend.connect];
  backend.connect = () => {
    const transport = connect.call(backend);
    const { onMessage } = transport;
    transport.onMessage = (listener) =>
      onMessage.call(transport, (message) =>
        listener('limits' in message ? { ...message, readOnly: true } : message),
      );
    return transport;
  };
  backend.lose();
  await until(() => client.state === 'reconnecting', 'the loss');
  await until(() => client.state === 'open', 'the connection');
  await settle();
  expect(sent()).not.toContain('change.list');
});

it('the line of a change keeps its place once', async () => {
  const { changes, view, answer, updated } = await show();
  const update = vi.spyOn(view, 'update');
  const pins = () => update.mock.calls.map(([, pin]) => pin).filter((pin) => pin !== undefined);
  const pin = lineOf('0');
  const added = changes.add(set('0'), pin);
  await answer('change.add', { seq: 1 });
  await added;
  updated(1, 1);
  expect(pins()).toEqual([pin]);
  await settle();
  update.mockClear();
  updated(2, 2); // of another tab
  await settle();
  expect(pins()).toEqual([]);
  // An event of another tab does not take the line of a change that is still on its way.
  update.mockClear();
  const second = changes.add(set('0'), pin);
  updated(3, 3);
  await settle();
  update.mockClear();
  await answer('change.add', { seq: 3 });
  await second;
  updated(4, 4);
  expect(pins()).toEqual([pin]);
  await settle();
  update.mockClear();
  // One that was refused holds nothing.
  const refused = changes.add(set('0'), pin);
  await answer('change.add', failure('change_refused'));
  await refused;
  updated(5, 5);
  await settle();
  expect(pins()).toEqual([]);
});

it('only spacing', async () => {
  const { changes, one, answer, sent, notices, told } = await show();
  one.pending = { ...one.pending, count: 2, rev: 2, entries: [deleted(1, '0'), deleted(2, '1')] };
  const { pending } = one;
  const added = changes.add(set('0'));
  await answer('change.add', { seq: 0 });
  expect(await added).toBe('');
  expect([one.pending, notices, sent(), told()]).toEqual([pending, [], ['change.add'], 0]);
});

describe('restore takes back its own delete', () => {
  it('a single delete', async () => {
    const { changes, answer, backend, notices } = await show();
    const done = changes.restore('0');
    await answer('change.list', listed(9, [deleted(2, '0'), deleted(5, '0'), deleted(7, '30'), bulk(8)]));
    await until(() => backend.count('change.revert') > 0);
    expect(backend.requests('change.revert')).toMatchObject([{ seq: 5 }]);
    await answer('change.revert', {});
    await done;
    expect(notices).toEqual([]);
  });
  it('one that is far down in the list', async () => {
    const { changes, answer, backend } = await show();
    const done = changes.restore('0');
    await answer('change.list', listed(9, [inserted(6), bulk(7, { op: 'remove', path: 'a' })], 2));
    await answer('change.list', listed(9, [deleted(2, '0'), inserted(3)]));
    expect(backend.requests('change.list')[1]).toMatchObject({ before: 6 });
    await answer('change.revert', {});
    await done;
    expect(backend.requests('change.revert')).toMatchObject([{ seq: 2 }]);
  });
  it('a bulk delete', async () => {
    const { changes, answer, sent, notices } = await show();
    const done = changes.restore('0');
    await answer('change.list', listed(9, [deleted(2, '10'), bulk(3), inserted(4)]));
    await done;
    expect(notices).toEqual([editing.deletedInBulk]);
    expect(notices[0]).toBe('A bulk change deletes this record. Revert it in Changes.');
    expect(sent()).toEqual(['change.list']);
  });
  it('somebody else was faster', async () => {
    const { changes, answer, notices } = await show();
    const done = changes.restore('0');
    await answer('change.list', listed(9, [bulk(3, { op: 'set', path: 'a', text: '1' })]));
    await done;
    expect(notices).toEqual([editing.noSuchChange]);
  });
});

it('an event for a file that is not on the screen', async () => {
  const { one, two, session, backend, updated, told } = await show();
  session.activate(two);
  await until(() => Boolean(two.place.windows), 'the other view');
  await settle();
  const before = backend.count('view.window');
  updated(3, 2, null, one);
  await settle();
  expect(one.pending).toMatchObject({ count: 2, rev: 3 });
  expect(two.pending).toMatchObject({ count: 0, rev: 0 });
  expect([backend.count('view.window'), told()]).toEqual([before, 1]);
  session.activate(one);
  await until(() => backend.count('view.window') > before, 'the records of now');
});

it('a change that comes while a view is opened', async () => {
  const { one, session, backend, updated } = await show();
  const first = one.place.windows;
  const reply = backend.reply;
  const windowsOf = () => backend.requests('view.window').filter(({ view }) => view !== first?.view.id);
  let rev = 0;
  backend.reply = (message) => {
    if (message.op !== 'view.window') return reply(message);
    const record = { id: '0', at: 0, number: 1, bytes: 2, valid: true, text: `${rev}` };
    return { records: [record], end: 'end', checked: 0, rev };
  };
  // The view is there, and its first records, but not all that is above the held line.
  await session.setFilter('n >= 0');
  const seen: unknown[] = [];
  const taken = vi.spyOn(one.place, 'takeView').mockImplementation(function (this: TabPlace, windows, stop) {
    seen.push(windows.record('0')?.text);
    rev = 4;
    updated(4, 1, ['0']); // now, and the new view does not hear of it
    taken.mockRestore();
    this.takeView(windows, stop);
  });
  await session.showInContext(lineOf('0'));
  expect(seen).toEqual(['0']);
  await until(() => one.place.windows?.record('0')?.text === '4', 'the record of now');
  expect(windowsOf().length).toBeGreaterThan(1);
});

describe('the first look at a file with changes', () => {
  it('another tab has made them', async () => {
    const { session, backend, one, two, tellFiles, answer, sent } = await show();
    tellFiles((id) => ({ pending: id === two.info.id ? 3 : 0 }));
    await settle();
    // Their number is known; the rest is asked for when somebody looks.
    expect(two.pending).toMatchObject({ count: 3, rev: 0 });
    expect(sent()).toEqual([]);
    session.activate(two);
    session.activate(one);
    session.activate(two);
    expect(backend.requests('change.list')).toMatchObject([{ file: two.info.id }]);
    await answer('change.list', listed(7, [deleted(1, '0'), deleted(2, '10')], 4));
    expect(two.pending).toMatchObject({ count: 6, rev: 7, undoable: true, older: 4 });
    expect(two.pending.entries).toHaveLength(2);
    session.activate(one);
    session.activate(two);
    expect(sent()).toEqual(['change.list']);
  });
  it('it fails', async () => {
    const { session, one, two, tellFiles, refuse, sent, notices } = await show();
    tellFiles((id) => ({ pending: id === two.info.id ? 3 : 0 }));
    session.activate(two);
    await refuse('change.list', 'internal');
    expect(notices).toEqual([]);
    session.activate(one);
    session.activate(two);
    expect(sent()).toEqual(['change.list', 'change.list']); // the next look asks again
  });
  it('an event is faster than the answer', async () => {
    const { session, two, tellFiles, updated, answer, sent } = await show();
    tellFiles((id) => ({ pending: id === two.info.id ? 1 : 0 }));
    session.activate(two);
    updated(8, 4, ['0'], two);
    await answer('change.list', listed(7, [deleted(1, '0')]));
    // The answer is of an older state.
    expect(two.pending).toMatchObject({ count: 4, rev: 8 });
    expect(sent()).toEqual(['change.list']);
  });
  it('another tab has read the file again', async () => {
    const { one, updated, tellFiles, answer, sent } = await show();
    updated(4, 2);
    tellFiles((id) => ({ pending: id === one.info.id ? 2 : 0 }));
    expect(sent()).toEqual([]);
    tellFiles(() => ({ pending: 0 }));
    await answer('change.list', { changes: [], rev: 5, undoable: false, redoable: false });
    expect(one.pending).toMatchObject({ count: 0, rev: 5, undoable: false });
  });
});

describe('the list', () => {
  it('older ones come before those that are there', async () => {
    const { changes, one, backend, answer } = await show();
    const first = changes.list(one);
    await answer('change.list', listed(9, [inserted(8), inserted(9)], 5));
    await first;
    const more = changes.list(one, true);
    await answer('change.list', listed(9, [inserted(6), inserted(7)], 3));
    await more;
    expect(one.pending.entries?.map(({ seq }) => seq)).toEqual([6, 7, 8, 9]);
    expect(one.pending).toMatchObject({ older: 3, count: 7 });
    expect(backend.requests('change.list')[1]).toMatchObject({ before: 8 });
  });
  it('it goes back as far as it did', async () => {
    const { changes, one, updated, answer, backend } = await show();
    let done = changes.list(one);
    await answer('change.list', listed(9, [inserted(8), inserted(9)], 5));
    await done;
    done = changes.list(one, true);
    await answer('change.list', listed(9, [inserted(6), inserted(7)], 3));
    await done;
    updated(10, 8);
    expect(one.pending).toMatchObject({ entries: null, older: 0 });
    done = changes.list(one);
    await answer('change.list', listed(10, [inserted(9), inserted(10)], 6));
    await answer('change.list', listed(10, [inserted(7), inserted(8)], 4));
    await done;
    expect(one.pending.entries?.map(({ seq }) => seq)).toEqual([7, 8, 9, 10]);
    expect(backend.count('change.list')).toBe(4);
  });
  it('a change comes in between', async () => {
    const { changes, one, updated, answer } = await show();
    const done = changes.list(one);
    updated(10, 3);
    await answer('change.list', listed(9, [inserted(8), inserted(9)]));
    expect(one.pending).toMatchObject({ count: 3, rev: 10, entries: null });
    await answer('change.list', listed(10, [inserted(8), inserted(9), inserted(10)]));
    await done;
    expect(one.pending.entries).toHaveLength(3);
    // The same between the newer ones and the older ones: it begins again.
    const more = changes.list(one, true);
    await answer('change.list', listed(11, [inserted(5)]));
    await answer('change.list', listed(11, [inserted(9), inserted(11)], 3));
    await answer('change.list', listed(11, [inserted(7), inserted(8)], 1));
    await more;
    expect(one.pending).toMatchObject({ rev: 11, count: 5 });
    expect(one.pending.entries?.map(({ seq }) => seq)).toEqual([7, 8, 9, 11]);
  });
  it('the file is saved, or closed, in between', async () => {
    const { changes, session, one, updated, answer, progress, backend } = await show();
    updated(3, 2);
    let done = changes.list(one);
    await until(() => backend.count('change.list') > 0);
    progress(100, { done: true, anchors: [] });
    // Nobody has told the state after the save. This one is from before it.
    await answer('change.list', listed(3, [inserted(1), inserted(2)]));
    expect(one.pending).toMatchObject({ count: 0, entries: null });
    await answer('change.list', listed(4, []));
    await done;
    expect(one.pending).toMatchObject({ count: 0, rev: 4, entries: [] });
    done = changes.list(one);
    await until(() => backend.count('change.list') > 2);
    await session.close(one);
    const { pending } = one;
    await answer('change.list', listed(5, [inserted(3)]));
    await done;
    expect(one.pending).toBe(pending);
  });
  it('an empty page ends it', async () => {
    const { changes, one, answers, backend } = await show();
    answers['change.list'] = () => listed(4, [], 3);
    await changes.list(one);
    expect(backend.count('change.list')).toBe(1);
  });
  it('a server that stays behind is not asked without end', async () => {
    const { changes, one, updated, answers, backend } = await show();
    updated(10, 3);
    answers['change.list'] = () => listed(1, [inserted(1)]);
    await changes.list(one);
    expect(backend.count('change.list')).toBe(1);
    expect(one.pending).toMatchObject({ rev: 10, entries: [{ seq: 1 }] });
  });
  it('the first look does not end it', async () => {
    const { session, changes, two, tellFiles, updated, answer } = await show();
    tellFiles((id) => ({ pending: id === two.info.id ? 1 : 0 }));
    session.activate(two);
    const done = changes.list(two); // the drawer is opened at once
    updated(8, 2, [], two);
    await answer('change.list', listed(7, [inserted(1)]), 1);
    await answer('change.list', listed(7, [inserted(1)]));
    await answer('change.list', listed(8, [inserted(1), inserted(2)]));
    await done;
    expect(two.pending.entries).toHaveLength(2);
  });
  it('two at once ask once, and a failure is told', async () => {
    const { changes, one, refuse, sent, notices } = await show();
    const both = Promise.all([changes.list(one), changes.list(one)]);
    await refuse('change.list', 'internal');
    await both;
    expect(sent()).toEqual(['change.list']);
    expect(notices).toEqual(['The server says internal.']);
  });
});

describe('an editor lives with its place', () => {
  it('open, scroll, another file, back', async () => {
    const { changes, session, one, two, view, told, files } = await show(NAMES);
    changes.openEditor('0', '{"a": 1}', false);
    expect(one.place.editor).toEqual({ id: '0', isNew: false, text: '{"a": 1}' });
    const { editor } = one.place;
    if (editor) editor.text = '{"a": 12}';
    view.goTo('last');
    await settle();
    // More lists than keep their views: this one does, or nobody could follow its record.
    for (const file of files) {
      session.activate(file);
      await until(() => Boolean(file.place.windows), 'the view');
    }
    expect(one.place.windows).not.toBeNull();
    expect(two.place.windows).toBeNull();
    session.activate(one);
    expect(one.place.editor).toBe(editor);
    expect(one.place.editor?.text).toBe('{"a": 12}');
    expect(told()).toBe(1);
  });
  it('only the newest', async () => {
    const { changes, session, one, two } = await show();
    changes.openEditor('0', 'a', false);
    changes.openEditor(null, 'b', true);
    expect(one.place.editor).toMatchObject({ id: null, isNew: true, text: 'b' });
    session.activate(two);
    changes.openEditor('0', 'c', false);
    expect(one.place.editor).toBeNull();
    changes.closeEditor();
    expect(two.place.editor).toBeNull();
  });
  it('gone with the file, and when that is read again', async () => {
    const { changes, session, one, notices } = await show();
    changes.openEditor('0', 'a', false);
    await session.reload(one);
    expect(one.place.editor).toBeNull();
    expect(notices).toEqual([editing.draftLost]);
    changes.openEditor('0', 'a', false);
    await session.close(one);
    expect(session.files).not.toContain(one);
    expect(session.place?.editor).toBeNull();
    changes.closeEditor(); // nothing is left to close
  });
});

it('what can be edited', async () => {
  const { changes, one, notices } = await show();
  const { windows } = one.place;
  expect(changes.mayEdit('0')).toBe(true);
  expect(changes.mayEdit('no such record')).toBe(false);
  expect(notices).toEqual([]);
  const record = windows?.record('0') as ViewRecord;
  vi.spyOn(windows as NonNullable<typeof windows>, 'record').mockReturnValue({ ...record, state: 'deleted' });
  expect(changes.mayEdit('0')).toBe(false);
  expect(notices).toEqual([editing.isDeleted]);
});

describe('find leads into a record with changes', () => {
  it('the path, and the sentence', async () => {
    const { changes, one, backend, answer, refuse, notices } = await show();
    const found = changes.find('0', ['items']);
    await answer('container.find', { container: ['0', 'list'] });
    expect(await found).toEqual(['0', 'list']);
    expect(backend.requests('container.find')).toMatchObject([
      { file: one.info.id, container: [], record: '0', path: ['items'] },
    ]);
    const gone = changes.find('0', ['new']);
    await refuse('container.find', 'container_gone');
    expect(await gone).toBeNull();
    const failed = changes.find('0', ['new']);
    await refuse('container.find', 'internal');
    expect(await failed).toBeNull();
    expect(notices).toEqual([
      'This list is not in the file yet. Save to open it.',
      'The server says internal.',
    ]);
  });
  it('a zoom into a record with changes', async () => {
    const { session, one, answer, sent } = await show();
    const { windows, place } = { windows: one.place.windows, place: one.place };
    const record = windows?.record('0') as ViewRecord;
    const line = { ...lineOf('0'), path: ['items'], kind: 'open' } as LineRef;
    session.zoomIn(line);
    expect(one.place.path).toEqual(['0', 'items']); // no change touches it
    session.zoomTo([]);
    expect([one.place, sent()]).toEqual([place, []]);
    const real = windows?.record.bind(windows);
    vi.spyOn(windows as NonNullable<typeof windows>, 'record').mockImplementation((id) =>
      id === '0' ? { ...record, state: 'edited' } : (real?.(id) ?? null),
    );
    // Its key is another one in the file.
    const renamed = { ...line, path: ['new name'] };
    session.zoomIn(renamed);
    expect(one.place).toBe(place);
    await answer('container.find', { container: ['0', 'items'] });
    expect(one.place.path).toEqual(['0', 'items']);
    expect(one.place.crumbs[1]?.label).toBe('Record 1');
    // The user has gone elsewhere meanwhile.
    session.zoomTo([]);
    session.zoomIn(renamed);
    session.zoomTo(['0']);
    await answer('container.find', { container: ['0', 'items'] });
    expect(one.place.path).toEqual(['0']);
  });
});

describe('the server is told in which state a record was seen', () => {
  const revs = ({ backend }: Pick<Page, 'backend'>, op: 'change.add' | 'container.find') =>
    backend.requests(op).map(({ rev }) => rev);

  it('that of the answer, and not the newest that the tab has heard of', async () => {
    const page = await show();
    const { changes, updated, answers, one } = page;
    answers['change.add'] = () => ({ seq: 1 });
    answers['container.find'] = () => ({ container: ['0'] });
    // The rows are not asked for again: nothing in them has changed.
    updated(9, 1, []);
    expect(one.place.windows?.rev).toBe(9);
    await changes.add(set('0'));
    // A line that somebody has kept since.
    await changes.add(set('0'), { ...lineOf('0'), rev: 3 });
    // It is that of its own record alone.
    await changes.add(set(idAt(page, 2)), { ...lineOf('0'), rev: 3 });
    // The start is no record.
    await changes.add({ kind: 'insert', container: [], after: null, text: '1' });
    expect(revs(page, 'change.add')).toEqual([0, 3, 0, undefined]);
    await changes.find('0', []);
    await changes.find('0', [], 3);
    expect(revs(page, 'container.find')).toEqual([0, 3]);
    expect(changes.seen(lineOf('0'))).toEqual({ ...lineOf('0'), rev: 0 });
    expect(changes.seen({ ...lineOf('0'), rev: 3 }).rev).toBe(3);
  });
  it('that of the record, and not of its entry in a newer list', async () => {
    const { changes, backend, answers } = await show();
    answers['change.list'] = () => listed(50, [deleted(40, '0')]);
    answers['change.revert'] = () => ({});
    await changes.restore('0');
    await changes.restore('0', 7);
    await changes.revert(40, 50);
    await changes.revert(40);
    expect(backend.requests('change.revert').map(({ rev }) => rev)).toEqual([0, 7, 50, undefined]);
  });
  it('an editor has the state of the new file after a save', async () => {
    const page = await showAt200();
    const { changes, one, viewId, progress, updated, answers } = page;
    answers['change.add'] = () => ({ seq: 1 });
    const replace = (id: RecordId): Change => ({ kind: 'replace', container: [], id, text: '{}' });
    const [from, to] = [idAt(page, 202), idAt(page, 205)];
    changes.openEditor(from, 'typed', false);
    updated(12, 2, []);
    await changes.add(replace(from));
    progress(100, { done: true, anchors: [anchorOf(viewId, [], idAt(page, 200), { [from]: to })] });
    // Before the first answer of the new view is here: a save makes one step.
    await changes.add(replace(to));
    expect(revs(page, 'change.add')).toEqual([0, 13]);
    // With nothing to save there may be no new state. The row tells it.
    await until(() => Boolean(one.place.windows?.record(to)), 'the row');
    progress(100, { done: true, anchors: [anchorOf(viewOf(one.place), [], to, { [to]: to })] });
    await until(() => Boolean(one.place.windows?.record(to)), 'the row once more');
    await changes.add(replace(to));
    expect(revs(page, 'change.add').at(-1)).toBe(0);
  });
  it('a zoom into what was seen before the file was read again', async () => {
    const page = await show();
    const { session, one, backend, answer, refuse, notices } = page;
    Object.assign(backend.server.file(one.info.id), { rev: 20 });
    await session.reload(one);
    await until(() => Boolean(one.place.windows?.record('0')), 'the rows');
    session.zoomIn({ ...lineOf('0'), path: ['items'], kind: 'open', rev: 4 });
    // The rows would lead to the list of another record.
    expect(one.place.path).toEqual([]);
    await refuse('container.find', 'not_open');
    await answer('change.list', listed(21, []));
    expect(revs(page, 'container.find')).toEqual([4]);
    expect([one.place.path, notices]).toEqual([[], [editing.nothingChanged]]);
    session.zoomIn({ ...lineOf('0'), path: ['items'], kind: 'open', rev: 21 });
    expect(one.place.path).toEqual(['0', 'items']);
  });
});

it('a rename names the member that was clicked', async () => {
  const { changes, answers, backend } = await show();
  answers['change.add'] = () => ({ seq: 1 });
  await changes.rename({ ...lineOf('0'), nth: 2, rev: 0 }, ['items', 0, 'a'], 'b');
  await changes.rename(lineOf('0'), ['n'], 'm');
  expect(backend.requests('change.add').map(({ change }) => change)).toEqual([
    { kind: 'rename', container: [], id: '0', path: ['items', 0, 'a'], to: 'b', nth: 2 },
    { kind: 'rename', container: [], id: '0', path: ['n'], to: 'm' },
  ]);
});

describe('bulk changes', () => {
  it('what the view on the screen counts', async () => {
    const { changes, one, backend, answer, refuse } = await show();
    const action = { op: 'delete' } as const;
    const added = changes.addBulk(one.place, action);
    const view = one.place.windows?.view.id;
    await answer('change.add', { seq: 1 });
    await added;
    expect(backend.requests('change.add')).toMatchObject([{ change: { kind: 'bulk', view, action } }]);
    const refused = changes.addBulk(one.place, action);
    refused.catch(() => {});
    await refuse('change.add', 'counting');
    await expect(refused).rejects.toMatchObject({ code: 'counting' });
    one.place.dropView();
    await expect(changes.addBulk(one.place, action)).rejects.toMatchObject({ code: 'not_open' });
    await expect(changes.preview(one.place, action)).rejects.toMatchObject({ code: 'not_open' });
  });
  it('a newer preview ends the older one', async () => {
    const { changes, one, answer, backend } = await show();
    const first = changes.preview(one.place, { op: 'remove', path: 'a' });
    const second = changes.preview(one.place, { op: 'remove', path: 'ab' });
    await expect(first).rejects.toMatchObject({ code: 'cancelled' });
    const samples = { count: 3, complete: true, samples: [] };
    await answer('bulk.preview', samples);
    expect(await second).toMatchObject(samples);
    expect(backend.count('cancel')).toBe(1);
  });
});

it('the changes are downloaded', async () => {
  const { changes, one, answer } = await show();
  const clicked: string[] = [];
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    clicked.push(this.getAttribute('href') ?? '');
  });
  const done = changes.exportChanges(one);
  await answer('changes.export', { download: 'a/b' });
  await done;
  expect(clicked).toEqual(['/download/a%2Fb']);
  expect(document.querySelector('a[download]')).toBeNull();
});

// ---------------------------------------------------------- what would be lost

describe('a close that would lose changes', () => {
  it('goes back to who asked for it', async () => {
    const { session, files, answers, backend, notices } = await show(NAMES.slice(0, 4));
    const [first, second, third] = files as [TabFile, TabFile, TabFile];
    answers['file.close'] = (message) => {
      const { file, drop } = message as Extract<RequestMessage, { op: 'file.close' }>;
      if (file === third.info.id) return failure('internal');
      return drop === 3 ? { ok: true } : failure('busy');
    };
    const busy = vi.fn();
    await session.closeAll([first, second, third], { busy });
    expect(busy).toHaveBeenCalledExactlyOnceWith([first, second]);
    expect(notices).toEqual(['The server says internal.']);
    expect(session.files).toHaveLength(4);
    busy.mockClear();
    const revs = new Map([
      [first.info.id, 3],
      [second.info.id, 2], // it has changed since the question
    ]);
    await session.closeAll([first, second], { revs, busy });
    expect(busy).toHaveBeenCalledExactlyOnceWith([second]);
    expect(session.files).not.toContain(first);
    expect(backend.requests('file.close').at(-1)).toMatchObject({ file: second.info.id, drop: 2 });
    expect(backend.requests('file.close')[0]).not.toHaveProperty('drop');
  });
  it('is told when nobody asks', async () => {
    const { session, one, answers, notices } = await show();
    answers['file.close'] = () => failure('busy');
    await session.close(one);
    expect(notices).toEqual(['The server says busy.']);
    expect(session.files).toContain(one);
  });
});

it('a reload that would lose changes', async () => {
  const { session, one, updated, answers, backend, notices } = await show();
  updated(3, 1);
  answers['file.reload'] = () => failure('busy');
  const busy = vi.fn();
  await session.reload(one, undefined, { busy });
  expect(busy).toHaveBeenCalledExactlyOnceWith([one]);
  expect(notices).toEqual([]);
  await session.reload(one);
  expect(notices).toEqual(['The server says busy.']);
  delete answers['file.reload'];
  expect(one.pending.count).toBe(1);
  await session.reload(one, undefined, { revs: new Map([[one.info.id, 3]]), busy });
  expect(backend.requests('file.reload').at(-1)).toMatchObject({ drop: 3 });
  expect(busy).toHaveBeenCalledOnce();
  expect(one.pending).toMatchObject({ count: 0, undoable: false, entries: null, rev: 3 });

  answers['index.rebuild'] = () => failure('busy');
  await expect(session.rebuildIndexes()).rejects.toMatchObject({ code: 'busy' });
  updated(5, 2);
  answers['index.rebuild'] = () => ({ ok: true });
  await session.rebuildIndexes(5);
  expect(backend.requests('index.rebuild').map((message) => message.drop)).toEqual([undefined, 5]);
  expect(one.pending.count).toBe(0);
});

describe('a change while this tab reads the file again', () => {
  it.each(['file.reload', 'index.rebuild'] as const)('%s', async (op) => {
    const { session, changes, one, backend, sent, answer, refuse, notices } = await show();
    const reply = backend.reply;
    backend.reply = (message) => (message.op === op ? 'hold' : reply?.(message));
    const again = () => (op === 'file.reload' ? session.reload(one) : session.rebuildIndexes());
    const first = again();
    // On the server the ids of the rows on the screen may lead to other records by now.
    const added = changes.add(set('0'));
    const undone = changes.undo();
    await settle();
    expect(sent()).toEqual([]);
    await answer(op, { file: one.info });
    await first;
    expect(await added).toBeNull();
    await undone;
    expect(sent()).toEqual([]);
    expect(notices).toEqual([editing.nothingChanged, editing.nothingChanged]);

    await until(() => Boolean(one.place.windows), 'the new view');
    await settle();
    const second = again();
    second.catch(() => {});
    void changes.add(set('0'));
    await settle();
    expect(sent()).toEqual([]);
    // Nothing was read again, so the records are those of before.
    await refuse(op, 'internal');
    expect(sent()).toEqual(['change.add']);
  });
});

it('a change that comes with the answer to a reload', async () => {
  const { session, one, updated, answers } = await show();
  updated(3, 1);
  answers['file.reload'] = () => {
    // Right behind the answer, before the page has read it.
    setTimeout(() => updated(5, 1));
    return { file: one.info };
  };
  await session.reload(one, undefined, { revs: new Map([[one.info.id, 3]]), busy: () => {} });
  await until(() => one.pending.rev === 5, 'the change');
  await settle();
  expect(one.pending.count).toBe(1);
});

// ------------------------------------------------------------ to one record

describe('a record is found by its id', () => {
  const idOf = ({ backend, one }: Awaited<ReturnType<typeof show>>, number: number) =>
    backend.server.file(one.info.id).root.record(number - 1).id;

  it('in this list', async () => {
    const page = await show();
    const { session, numbers, host } = page;
    expect(await session.goToRecord([], idOf(page, 200))).toBe(true);
    await until(() => numbers().includes('200'), 'the record');
    expect(session.place?.current).toMatchObject({ id: idOf(page, 200) });
    expect(host.querySelector('.row.current')?.className).toContain('flash');
  });
  it('in another one', async () => {
    const page = await show();
    const { session, one, backend } = page;
    const list = backend.server.file(one.info.id);
    const container = [idOf(page, 200), 'items'];
    // The first item stands behind `[`.
    const at = list.root.record(199).at + (LINES[199] as string).indexOf('[') + 1;
    expect(await session.goToRecord(container, `${at}`)).toBe(true);
    expect(session.place?.path).toEqual(container);
    expect(session.place?.current).toMatchObject({ id: `${at}` });
  });
  it('gone, or hidden by the filter', async () => {
    const page = await show();
    const { session } = page;
    expect(await session.goToRecord([], '7')).toBe(false);
    // Nothing is the current line that is not there.
    expect(session.place?.current).toBeNull();
    await session.setFilter('n > 100');
    expect(await session.goToRecord([], idOf(page, 5))).toBe(false);
    expect(await session.goToRecord(['0', 'nothing'], '7')).toBe(false);
  });
  it('the newest one counts', async () => {
    const page = await show();
    const { session, numbers } = page;
    const first = session.goToRecord([], idOf(page, 100));
    const second = session.goToRecord([], idOf(page, 200));
    expect(await Promise.all([first, second])).toEqual([false, true]);
    await until(() => numbers().includes('200'), 'the newer one');
    // Also when the older one has begun to look, and its record comes with the newer one.
    Object.assign(session.client.hello?.limits as object, { windowRecords: 20 });
    await session.reload(page.one);
    await until(() => Boolean(session.place?.windows?.record(idOf(page, 200))), 'the records');
    const older = session.goToRecord([], idOf(page, 105));
    for (let i = 0; i < 5; i++) await Promise.resolve();
    const newer = session.goToRecord([], idOf(page, 100));
    expect(await Promise.all([older, newer])).toEqual([false, true]);
  });
  it('the connection is lost', async () => {
    const page = await show();
    const { session, backend } = page;
    backend.reply = () => 'hold';
    const going = session.goToRecord([], idOf(page, 290));
    const elsewhere = session.goToRecord(['0', 'items'], '7');
    await settle();
    expect(ended(elsewhere).isEnded).toBe(false);
    backend.lose();
    expect(await Promise.all([going, elsewhere])).toEqual([false, false]);
  });
});

// ---------------------------------------------------------------------- save

type Page = Awaited<ReturnType<typeof show>>;
const idAt = ({ backend, one }: Pick<Page, 'backend' | 'one'>, number: number) =>
  backend.server.file(one.info.id).root.record(number - 1).id;
/** What the server says of a view: its container, the record at the top, and the ids to keep. */
const anchorOf = (
  view: number | undefined,
  container: ContainerPath | null,
  anchor: RecordId | null,
  ids = {},
) => ({ view, container, anchor, ids }) as const;
const viewOf = ({ windows }: TabPlace) => windows?.view.id;

/** The page at record 200, and with a change that can be saved. */
async function showAt200() {
  const page = await show();
  const { session, numbers, updated, one } = page;
  session.goTo({ number: 200 });
  await until(() => numbers()[0] === '200', 'the record');
  updated(3, 2, []);
  await settle();
  return { ...page, place: one.place, viewId: viewOf(one.place) };
}
const topIs = ({ numbers }: Pick<Page, 'numbers'>, number: number) =>
  until(() => numbers()[0] === String(number), `record ${number} on top, not ${numbers()[0]}`);

describe('after a save each place is where it was', () => {
  it('anchors with translated ids, and `keep`', async () => {
    const page = await showAt200();
    const { session, one, place, viewId, progress, backend } = page;
    session.toggleFold(lineOf(idAt(page, 201)));
    session.toggleFold({ ...lineOf(idAt(page, 201)), path: ['items'], key: '["items"]', kind: 'open' });
    session.toggleFold(lineOf(idAt(page, 210)), true);
    session.showInFull({ ...lineOf(idAt(page, 212)), path: ['n'] });
    session.toggleFold(lineOf(idAt(page, 220))); // nothing is said of this one
    await settle();
    place.anchor = { id: idAt(page, 201), line: 2, px: 5 };
    place.current = { ...lineOf(idAt(page, 210)), path: ['n'], key: '["n"]' };
    const opened = backend.count('view.open');
    const pairs = [201, 210, 212].map((number) => [idAt(page, number), idAt(page, number + 20)]);
    progress(100, {
      done: true,
      anchors: [anchorOf(viewId, [], idAt(page, 221), Object.fromEntries(pairs))],
    });
    // In the same turn: nobody sees a place with old ids.
    expect(place.anchor).toEqual({ id: idAt(page, 221), line: 2, px: 5 });
    expect(place.current).toMatchObject({ id: idAt(page, 230), key: '["n"]' });
    const { folds } = place;
    const isOpen = (number: number, path: string[] = []) => folds.isOpen(idAt(page, number), path);
    expect([isOpen(221), isOpen(221, ['items']), isOpen(230), isOpen(230, ['a', 'b', 'c'])]).toEqual([
      ...[true, false, true, true],
    ]);
    expect([isOpen(201), isOpen(210), isOpen(220), isOpen(240)]).toEqual([false, false, false, false]);
    expect([folds.isFull(idAt(page, 232), ['n']), folds.isFull(idAt(page, 212), ['n'])]).toEqual([
      true,
      false,
    ]);
    expect(one.pending).toMatchObject({ count: 0, saving: null, undoable: false });
    await topIs(page, 221).catch(() => {}); // the top line is the third one of an open record
    await settle();
    expect(place.anchor).toMatchObject({ id: idAt(page, 221), line: 2, px: 5 });
    expect(backend.count('view.open')).toBe(opened + 1);
    expect(viewOf(place)).not.toBe(viewId);
  });
  it('the anchor of the server, when the page has moved on since', async () => {
    const page = await showAt200();
    const { place, viewId, progress } = page;
    // Told: record 200. This one the server does not know.
    place.anchor = { id: idAt(page, 205), line: 1, px: 5 };
    progress(100, { done: true, anchors: [anchorOf(viewId, [], idAt(page, 190))] });
    expect(place.anchor).toEqual({ id: idAt(page, 190), line: 0, px: 0 });
    await topIs(page, 190);
  });
  it('the line stays when the server translates what was told', async () => {
    const page = await showAt200();
    const { place, viewId, progress } = page;
    await until(() => place.windows?.told === idAt(page, 200), 'the hint');
    place.anchor = { id: idAt(page, 200), line: 0, px: 7 };
    progress(100, { done: true, anchors: [anchorOf(viewId, [], idAt(page, 190))] });
    expect(place.anchor).toEqual({ id: idAt(page, 190), line: 0, px: 7 });
  });
  it('the line stays also when a question has told the server of it', async () => {
    const page = await showAt200();
    const { place, viewId, progress, tellFiles } = page;
    await until(() => place.windows?.told === idAt(page, 200), 'the hint');
    place.anchor = { id: idAt(page, 201), line: 0, px: 7 };
    tellFiles(() => ({ pending: 2 }));
    progress(100, { done: true, anchors: [anchorOf(viewId, [], idAt(page, 191))] });
    expect(place.anchor).toEqual({ id: idAt(page, 191), line: 0, px: 7 });
  });
  it('a place without an anchor keeps its share', async () => {
    const page = await showAt200();
    const { place, viewId, progress, session } = page;
    session.toggleFold(lineOf(idAt(page, 201)));
    const { fraction } = place;
    expect(fraction).toBeGreaterThan(0.5);
    place.left.set(1, { anchor: { id: '5', line: 1, px: 1 }, fraction: 0.25 });
    progress(100, { done: true, anchors: [anchorOf(viewId, [], null)] });
    expect(place).toMatchObject({ anchor: null, current: null, fraction });
    expect(place.left.get(1)).toEqual({ anchor: null, fraction: 0.25 });
    expect(place.folds.isOpen(idAt(page, 201), [])).toBe(false);
    await topIs(page, 200);
  });
  it('a list that has moved', async () => {
    const page = await showAt200();
    const { session, one, progress } = page;
    session.zoomTo([idAt(page, 200), 'items'], 'items');
    one.setLabel([idAt(page, 200)], 'Record 200', true);
    const { place } = one;
    await until(() => Boolean(place.windows), 'the list');
    place.draft = 'typed';
    const container = [idAt(page, 203), 'items'];
    progress(100, { done: true, anchors: [anchorOf(viewOf(place), container, null)] });
    expect(session.place).toBe(place);
    expect(place).toMatchObject({ path: container, draft: 'typed' });
    expect(one.knownPlace(container)).toBe(place);
    expect(one.knownPlace([idAt(page, 200), 'items'])).toBeNull();
    // Which number the record has now, nobody knows.
    expect(place.crumbs.map(({ label }) => label)).toEqual(['one.jsonl', 'Record', 'items']);
    await until(() => Boolean(place.windows), 'the list again');
    expect(page.backend.requests('view.open').at(-1)).toMatchObject({ container });
    // Where the record has not moved, its number stays.
    one.setLabel(container.slice(0, 1), 'Record 203', true);
    page.updated(5, 1, []);
    progress(100, { done: true, anchors: [anchorOf(viewOf(place), container, null)] });
    expect(place.crumbs[1]?.label).toBe('Record 203');
  });
  it.each([
    // The number of a record can be another one now. The name of a member is not.
    ['a record', false, {}, 'Record'],
    ['a changed record', true, {}, 'Record'],
    ['a member', false, { key: 'orders' }, 'orders'],
    ['a changed member', true, { key: 'orders' }, 'orders'],
  ])('the breadcrumb of %s that has moved', async (_, isChanged, more, label) => {
    const page = await showAt200();
    const { session, one, progress, answer } = page;
    const windows = one.place.windows as Windows;
    const [from, to] = [idAt(page, 200), idAt(page, 203)];
    const record = { ...(windows.record(from) as ViewRecord), ...more };
    vi.spyOn(windows, 'record').mockReturnValue(isChanged ? { ...record, state: 'edited' } : record);
    session.zoomIn({ ...lineOf(from), path: ['items'], kind: 'open' });
    if (isChanged) await answer('container.find', { container: [from, 'items'] });
    expect(one.place.path).toEqual([from, 'items']);
    expect(one.place.crumbs[1]?.label).toBe('key' in more ? 'orders' : 'Record 200');
    await until(() => Boolean(one.place.windows), 'the list');
    progress(100, { done: true, anchors: [anchorOf(viewOf(one.place), [to, 'items'], null)] });
    expect(one.place.crumbs[1]?.label).toBe(label);
  });
  it('a list that is gone', async () => {
    const page = await showAt200();
    const { session, one, progress, notices } = page;
    const root = one.place;
    session.zoomTo([idAt(page, 200), 'items']);
    const { place } = one;
    await until(() => Boolean(place.windows), 'the list');
    const views = [anchorOf(viewOf(root), [], idAt(page, 199)), anchorOf(viewOf(place), null, null)];
    progress(100, { done: true, anchors: views });
    expect(session.place).toBe(root);
    expect(one.places).toEqual([root]);
    await topIs(page, 199);
    await until(() => notices.length > 0, 'the message');
    expect(notices).toEqual([records.partGone]);
  });
  it.each(['index.progress', 'files.updated'])(
    'a list in a document waits until the file is indexed again: %s',
    async (news) => {
      const orders = `[${[1, 2, 3, 4].map((total) => `{"total": ${total}}`).join(', ')}]`;
      const sample: SampleFile = {
        ...{ dir: '/', name: 'doc.json', kind: 'json', sizeLabel: '' },
        content: [{ key: 'orders', value: orders }],
      };
      const page = await showView({ samples: [sample] });
      shownViews.push(page);
      await drawn(page);
      const { session, backend } = page;
      const [file] = session.files as [TabFile];
      const id = backend.server.file(file.info.id).root.record(0).id;
      session.zoomTo([id], 'orders');
      const { place } = file;
      await until(() => Boolean(place.windows), 'the list');
      await session.setFilter('total > 2');
      const notices: (string | null)[] = [];
      session.on('notice', () => notices.push(session.notice));
      // The new file is not indexed yet, so the server does not find the list.
      backend.reply = (message) =>
        message.op === 'view.open' && message.container.length > 0 ? failure('container_gone') : undefined;
      const event = { file: file.info.id, rev: 1, count: 1, touched: [], undoable: true, redoable: false };
      backend.push({ ev: 'changes.updated', ...event });
      const anchors = [anchorOf(viewOf(place), [id], null)];
      backend.push({
        ...{ ev: 'save.progress', file: file.info.id, written: 9, total: 9, done: true, anchors },
      });
      await settle();
      expect(session.place).toBe(place);
      expect(place.windows).toBeNull();
      backend.reply = () => undefined;
      const { info } = file;
      const isDone = { container: [], bytes: info.size, records: 1, done: true };
      if (news === 'files.updated') backend.push({ ev: news, files: [{ ...info, records: 1 }] });
      else backend.push({ ev: news, file: info.id, ...isDone });
      await until(() => Boolean(place.windows), 'the list again');
      expect(place.filter?.text).toBe('total > 2');
      expect(notices).not.toContain(records.partGone);
    },
  );
  it('a list in a document, saved by the demo server', async () => {
    const step = new Stepper();
    const orders = `[${[1, 2, 3, 4].map((total) => `{"total": ${total}}`).join(', ')}]`;
    const sample: SampleFile = {
      ...{ dir: '/', name: 'doc.json', kind: 'json', sizeLabel: '' },
      content: [
        { key: 'name', value: '"a"' },
        { key: 'orders', value: orders },
      ],
    };
    const page = await showView({ samples: [sample], savedIndexing: { steps: 2, step } });
    shownViews.push(page);
    await drawn(page);
    const { session, texts } = page;
    const [file] = session.files as [TabFile];
    const { root } = page.backend.server.file(file.info.id);
    session.zoomTo([root.record(1).id], 'orders');
    const { place } = file;
    await until(() => Boolean(place.windows), 'the list');
    const change = { container: [], id: root.record(0).id, path: [], text: '"a longer name"' };
    expect(await session.changes.add({ kind: 'set', ...change })).toBe('');
    await until(() => file.pending.count === 1, 'the change');
    await session.setFilter('total > 2');
    await until(() => texts().length === 2, 'the two that match');
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    await session.changes.save(file);
    await until(() => file.pending.count === 0, 'the save');
    await settle();
    // Its name is longer now, so the list begins elsewhere, and nobody has read so far.
    expect(session.place).toBe(place);
    expect(place.path).toEqual([page.backend.server.file(file.info.id).root.record(1).id]);
    expect(place.path).not.toEqual([root.record(1).id]);
    expect(place.windows).toBeNull();
    for (let steps = 0; steps < 2; steps++) {
      step.next();
      await settle();
    }
    await until(() => place.windows !== null && texts().length === 2, 'the list again');
    expect(place.filter?.text).toBe('total > 2');
    expect(notices).not.toContain(records.partGone);
  });
  it('a list without a view follows its record', async () => {
    const page = await showAt200();
    const { session, one, viewId, progress } = page;
    const [from, to] = [idAt(page, 200), idAt(page, 203)];
    const lists: ContainerPath[] = [[from], [from, 'items'], [from, 'items', 1], [idAt(page, 7), 'items']];
    for (const path of lists) {
      session.zoomTo(path);
      one.place.dropView();
    }
    session.zoomTo([from, 'items', 1]);
    const anchors = [anchorOf(viewId, [], to, { [from]: to })];
    one.place.dropView();
    progress(100, { done: true, anchors });
    // With a number in the way it can be another item by now. The next one around it is there.
    expect(one.places.map(({ path }) => path)).toEqual([[], [to], [to, 'items']]);
    expect(session.place?.path).toEqual([to, 'items']);
  });
});

it('the server learns what to keep', async () => {
  const page = await showAt200();
  const { session, one, two, changes, backend, place, viewId, progress } = page;
  const kept = () => backend.requests('view.hint').filter((hint) => hint.view === viewId && hint.keep);
  await until(() => place.windows?.told === idAt(page, 200), 'the first hint');
  expect(kept().map(({ keep }) => keep)).toEqual([[idAt(page, 200)]]); // the current line
  place.current = null;
  session.toggleFold(lineOf(idAt(page, 201)));
  await settle();
  session.toggleFold(lineOf(idAt(page, 203)));
  await until(() => kept().at(-1)?.keep?.length === 2, 'what is folded');
  // The newest first: with too many, the oldest are left out.
  expect(kept().at(-1)).toMatchObject({ anchor: idAt(page, 200), keep: [idAt(page, 203), idAt(page, 201)] });
  one.placeAt([idAt(page, 9), 'items'], 2);
  changes.openEditor(idAt(page, 202), '1', false);
  place.current = lineOf(idAt(page, 204));
  // A save begins in another tab: now, and not after the pause.
  const before = kept().length;
  progress(0);
  expect(kept()).toHaveLength(before + 1);
  const wanted = [202, 9, 204, 203, 201].map((number) => idAt(page, number));
  expect(kept().at(-1)?.keep).toEqual(wanted);
  progress(1);
  expect(kept()).toHaveLength(before + 1);
  // What the server knows is not told again.
  const hints = backend.count('view.hint');
  place.windows?.hintNow();
  expect(backend.count('view.hint')).toBe(hints);
  place.windows?.look(idAt(page, 201), idAt(page, 210), 1);
  place.windows?.hintNow();
  expect(backend.requests('view.hint').at(-1)).toMatchObject({ anchor: idAt(page, 201) });
  expect(backend.requests('view.hint').at(-1)).not.toHaveProperty('keep');
  // As many as the server takes.
  Object.assign(session.client.hello?.limits as object, { keepIds: 2 });
  changes.closeEditor();
  place.windows?.hintNow();
  expect(kept().at(-1)?.keep).toEqual(wanted.slice(1, 3));
  expect(two.place.windows).toBeNull();
});

describe('a save of this tab', () => {
  const done = (page: Pick<Page, 'backend' | 'one'> & { viewId: number | undefined }) => ({
    file: { ...page.one.info, pending: 0 },
    identity: {},
    anchors: [anchorOf(page.viewId, [], idAt(page, 190))],
  });
  it.each(['the answer', 'the event'])('%s first', async (first) => {
    const page = await showAt200();
    const { changes, one, backend, answer, progress } = page;
    const { anchors } = done(page);
    const opened = backend.count('view.open');
    const saved = changes.save(one);
    // Nothing may be changed from now on.
    await until(() => backend.count('save') > 0);
    expect(one.pending.saving).toBe(0);
    const event = () => progress(100, { done: true, anchors });
    if (first === 'the event') event();
    await answer('save', done(page));
    await saved;
    if (first === 'the answer') event();
    await topIs(page, 190);
    expect(one.pending).toMatchObject({ count: 0, saving: null });
    expect(backend.count('view.open')).toBe(opened + 1);
    // The next one is another one, also when an event of the first has never come.
    page.updated(6, 1, []);
    const again = changes.save(one);
    const later = { ...done(page), anchors: [anchorOf(viewOf(one.place), [], idAt(page, 185))] };
    await answer('save', later);
    await again;
    await topIs(page, 185);
    page.updated(8, 1, []);
    const next = [anchorOf(viewOf(one.place), [], idAt(page, 180))];
    progress(100, { done: true, anchors: next });
    await topIs(page, 180);
  });
  it('another change comes before the answer', async () => {
    const page = await showAt200();
    const { changes, one, updated, answer, progress } = page;
    const saved = changes.save(one);
    await until(() => page.backend.count('save') > 0);
    progress(100, { done: true, anchors: done(page).anchors });
    updated(9, 1, []);
    await answer('save', done(page));
    await saved;
    expect(one.pending).toMatchObject({ count: 1, rev: 9 });
  });
  it('there was nothing to save any more', async () => {
    const page = await showAt200();
    const { changes, one, updated, answer, viewId } = page;
    const saved = changes.save(one, true);
    await until(() => page.backend.count('save') > 0);
    updated(4, 0, []); // another tab was faster
    await answer('save', done(page));
    await saved;
    expect(page.backend.requests('save')).toMatchObject([{ force: true }]);
    expect(one.pending.saving).toBeNull();
    expect(viewOf(one.place)).toBe(viewId);
  });
  it('it fails', async () => {
    const page = await showAt200();
    const { changes, one, refuse, progress, notices, viewId } = page;
    let saved = changes.save(one);
    saved.catch(() => {});
    await settle();
    progress(50);
    expect(one.pending.saving).toBe(0.5);
    progress(50, { done: true, failed: true });
    await refuse('save', 'no_space');
    await expect(saved).rejects.toMatchObject({ code: 'no_space' });
    expect(one.pending).toMatchObject({ count: 2, saving: null });
    // The dialog tells it.
    expect([notices, viewOf(one.place)]).toEqual([[], viewId]);
    saved = changes.save(one);
    saved.catch(() => {});
    await refuse('save', 'busy');
    await expect(saved).rejects.toMatchObject({ code: 'busy' });
    expect(one.pending.saving).toBeNull();
    // Another tab was faster. Nothing tells how far it is, so nothing may block the page.
    saved = changes.save(one);
    saved.catch(() => {});
    await refuse('save', 'saving');
    await expect(saved).rejects.toMatchObject({ code: 'saving' });
    expect(one.pending.saving).toBeNull();
    // The same, and its save goes on.
    saved = changes.save(one);
    saved.catch(() => {});
    await settle();
    progress(30);
    await refuse('save', 'saving');
    await expect(saved).rejects.toMatchObject({ code: 'saving' });
    expect(one.pending.saving).toBe(0.3);
  });
  it('it is stopped', async () => {
    const page = await showAt200();
    const { changes, one, two, backend, refuse } = page;
    changes.stopSaving(one); // nothing to stop
    const saved = changes.save(one);
    saved.catch(() => {});
    await until(() => backend.count('save') > 0);
    changes.stopSaving(two);
    expect(backend.count('cancel')).toBe(0);
    changes.stopSaving(one);
    expect(backend.requests('cancel')).toMatchObject([{ target: backend.requests('save')[0]?.id }]);
    // Only the save itself says how it ended.
    expect(ended(saved).isEnded).toBe(false);
    expect(one.pending.saving).toBe(0);
    await refuse('save', 'cancelled');
    await expect(saved).rejects.toMatchObject({ code: 'cancelled' });
    expect(one.pending.saving).toBeNull();
  });
  it('under another name', async () => {
    const page = await showAt200();
    const { changes, one, backend, answer, progress, viewId } = page;
    const { file, anchors } = done(page);
    let saved = changes.saveAs(one, '/new.jsonl', true);
    await answer('save.as', { file });
    expect(backend.requests('save.as')).toMatchObject([{ path: '/new.jsonl', overwrite: true }]);
    // The answer does not say where the records are.
    expect(viewOf(one.place)).toBe(viewId);
    expect(one.pending.saving).toBe(0);
    progress(100, { done: true, anchors });
    await saved;
    await topIs(page, 190);
    // When no event comes, the page goes on all the same.
    page.updated(6, 1, []);
    saved = changes.saveAs(one, '/newer.jsonl');
    await until(() => backend.count('save.as') === 2);
    expect(backend.requests('save.as')[1]).not.toHaveProperty('overwrite');
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      backend.push({ re: backend.requests('save.as')[1]?.id, file });
      await vi.advanceTimersByTimeAsync(4_900);
      expect(one.pending.saving).toBe(0);
      await vi.advanceTimersByTimeAsync(200);
    } finally {
      vi.useRealTimers();
    }
    await saved;
    expect(one.pending).toMatchObject({ saving: null, count: 0 });
    // Nobody waits for it when the connection was lost: the places are as they were.
    const { place } = one;
    page.updated(8, 1, []);
    await until(() => Boolean(place.windows), 'the view');
    pend(backend.server, { [one.info.id]: 1 });
    saved = changes.saveAs(one, '/newest.jsonl');
    await until(() => backend.count('save.as') === 3);
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const move = vi.spyOn(one, 'moveTo');
    try {
      backend.push({ re: backend.requests('save.as')[2]?.id, file });
      await vi.advanceTimersByTimeAsync(10);
      backend.lose();
      await vi.advanceTimersByTimeAsync(5_100);
    } finally {
      vi.useRealTimers();
    }
    await saved;
    expect(move).not.toHaveBeenCalled();
  });
});

it('a save of another tab', async () => {
  const page = await showAt200();
  const { one, two, session, progress, updated, viewId, sent } = page;
  progress(20);
  progress(60, { done: true, failed: true });
  expect(one.pending).toMatchObject({ count: 2, saving: null, undoable: true });
  expect(viewOf(one.place)).toBe(viewId);
  progress(20);
  progress(100, { done: true, anchors: [anchorOf(viewId, [], idAt(page, 190))] });
  await topIs(page, 190);
  expect(one.pending).toMatchObject({ count: 0, saving: null, undoable: false, rev: 3 });
  expect(sent()).toEqual([]);
  // One that this tab has no view on.
  updated(9, 1, [], two);
  progress(100, { done: true, anchors: [] }, two);
  expect(two.pending).toMatchObject({ count: 0, rev: 9 });
  expect(session.active).toBe(one);
  progress(5, { total: 0 }, two);
  expect(two.pending.saving).toBe(0);
  progress(150, {}, two); // the total is an estimate
  expect(two.pending.saving).toBe(1);
});

it('not_open before the event', async () => {
  const page = await showAt200();
  const { one, session, backend, progress, answers, notices, viewId } = page;
  progress(20);
  const opened = backend.count('view.open');
  answers['view.window'] = () => failure('not_open');
  session.goTo('first');
  await settle();
  expect([notices, viewOf(one.place), backend.count('view.open')]).toEqual([[], viewId, opened]);
  delete answers['view.window'];
  progress(100, { done: true, anchors: [anchorOf(viewId, [], idAt(page, 190))] });
  await topIs(page, 190);
  expect(notices).toEqual([]);

  // The save fails, so something else has closed the view: another tab has read the file again.
  page.updated(6, 1, []);
  const first = one.place.windows;
  progress(20);
  answers['view.window'] = (message) =>
    'view' in message && message.view === first?.view.id ? failure('not_open') : (undefined as never);
  session.goTo('first');
  await settle();
  expect(one.place.windows).toBe(first);
  progress(100, { done: true, failed: true });
  await until(() => one.place.windows !== first && one.place.windows !== null, 'the view again');
  delete answers['view.window'];
  expect(notices).toEqual([]);

  // Nobody has told of a save, so the view is opened again at once. The event still counts.
  page.updated(7, 1, []);
  const second = viewOf(one.place);
  answers['view.window'] = (message) =>
    'view' in message && message.view === second ? failure('not_open') : (undefined as never);
  session.goTo('first');
  await until(() => viewOf(one.place) !== second && one.place.windows !== null, 'another view');
  progress(100, { done: true, anchors: [anchorOf(second, [], idAt(page, 180))] });
  await topIs(page, 180);
  expect(notices).toEqual([]);
});

describe('the record of the editor goes away', () => {
  const open = async (isNew: boolean) => {
    const page = await show();
    const { changes, answers, updated, backend } = page;
    answers['record.get'] = () => ({ rev: 4, text: '{}', bytes: 2, valid: true });
    const asked = () => backend.requests('record.get').filter(({ record }) => record === '0+1').length;
    changes.openEditor('0+1', 'typed', isNew);
    const before = asked();
    // Something else has changed: nothing is asked.
    updated(3, 2, ['30']);
    await settle();
    expect(asked()).toBe(before);
    updated(4, 2, ['0+1']);
    await until(() => asked() > before);
    await settle();
    expect(page.one.place.editor).toMatchObject({ text: 'typed' });
    return page;
  };
  it.each([
    ['it', false],
    ['the one before it', true],
  ])('%s was new, and is taken back', async (_, isNew) => {
    const { one, answers, updated, notices } = await open(isNew);
    answers['record.get'] = () => failure('bad_id');
    updated(5, 0, null);
    await until(() => one.place.editor === null, 'the end of the draft');
    expect(notices).toEqual([editing.draftGone]);
  });
  it('the one before a new one goes, and that finds another place', async () => {
    const page = await show();
    const { changes, one, answers, updated, notices } = page;
    const at = (number: number) => idAt(page, number);
    changes.openEditor(at(5), 'typed', true);
    answers['record.get'] = ({ record }: RequestMessage & { record?: RecordId }) =>
      record === at(3) ? { rev: 4, text: '{}', bytes: 2, valid: true } : failure('bad_id');
    updated(4, 2, [at(5)]);
    await until(() => one.place.editor?.id === at(3), 'the next one above');
    expect(one.place.editor).toEqual({ id: at(3), isNew: true, text: 'typed' });
    // None is left.
    await until(() => one.place.windows?.next('0', -1) === 'end', 'the start');
    answers['record.get'] = () => failure('bad_id');
    updated(5, 2, null);
    await until(() => one.place.editor?.id === null, 'the start of the list');
    expect(notices).toEqual([]);
  });
  it('it had gone when the editor was opened', async () => {
    const { one, changes, answers, updated, backend, notices } = await show();
    const asked = () => backend.requests('record.get').filter(({ record }) => record === '0');
    changes.openEditor('0', 'typed', false);
    expect(asked()).toEqual([]); // the row is that of now
    answers['record.get'] = () => failure('bad_id');
    updated(5, 0, ['0']);
    changes.closeEditor();
    await settle();
    expect(notices).toEqual([]);
    // The event was here, but the row stays until the new ones are there.
    answers['view.window'] = () => 'hold' as never;
    updated(6, 0, ['0']);
    expect(one.place.windows?.isOutdated).toBe(true);
    changes.openEditor('0', 'typed', false);
    await until(() => one.place.editor === null, 'the end of the draft');
    expect(notices).toEqual([editing.draftGone]);
    // The same for one that is not among the rows any more.
    delete answers['view.window'];
    changes.openEditor('0+9', 'typed', false);
    await until(() => one.place.editor === null, 'the end of the second draft');
  });
  it('another editor is opened while a place for a new record is looked for', async () => {
    const page = await show();
    const { changes, one, answers, updated, backend, notices } = page;
    const at = (number: number) => idAt(page, number);
    changes.openEditor(at(5), 'typed', true);
    answers['record.get'] = ({ record }: RequestMessage & { record?: RecordId }) =>
      record === at(5) ? failure('bad_id') : ('hold' as never);
    updated(4, 2, [at(5)]);
    const asked = () => backend.requests('record.get').find(({ record }) => record === at(4));
    await until(() => asked() !== undefined, 'the question for the one above');
    changes.openEditor(at(9), 'other', false);
    backend.push({ re: asked()?.id, rev: 4, text: '{}', bytes: 2, valid: true });
    await settle();
    expect(one.place.editor).toEqual({ id: at(9), isNew: false, text: 'other' });
    expect(notices).toEqual([]);
  });
  it('another editor is open by then, or it cannot be read', async () => {
    const { one, changes, answers, updated, backend, notices } = await open(false);
    answers['record.get'] = () => failure('internal');
    updated(5, 0, null);
    await settle();
    expect(one.place.editor).toMatchObject({ id: '0+1' });
    answers['record.get'] = () => 'hold' as never;
    const before = backend.count('record.get');
    updated(6, 0, null);
    await until(() => backend.count('record.get') > before);
    changes.openEditor('30', 'other', false);
    const older = backend.requests('record.get').findLast(({ record }) => record === '0+1');
    backend.push({ re: older?.id, ...failure('bad_id') });
    await settle();
    expect(one.place.editor).toMatchObject({ id: '30', text: 'other' });
    expect(notices).toEqual([]);
  });
});

describe('saved while an editor is open', () => {
  it.each([
    ['of a record', false],
    ['of a new record behind one', true],
  ])('%s', async (_, isNew) => {
    const page = await showAt200();
    const { changes, one, viewId, progress, notices } = page;
    const [from, to] = [idAt(page, 202), idAt(page, 205)];
    changes.openEditor(from, 'typed', isNew);
    progress(100, { done: true, anchors: [anchorOf(viewId, [], idAt(page, 200), { [from]: to })] });
    expect(one.place.editor).toEqual({ id: to, isNew, text: 'typed' });
    expect(notices).toEqual([]);
    await until(() => Boolean(one.place.windows), 'the view');
    page.updated(9, 1, []);
    progress(100, { done: true, anchors: [anchorOf(viewOf(one.place), [], idAt(page, 200))] });
    if (isNew) {
      // Nobody knows what stands above it: it goes to where the user is.
      expect(one.place.editor).toEqual({ id: idAt(page, 200), isNew, text: 'typed' });
      expect(notices).toEqual([]);
      return;
    }
    expect(one.place.editor).toBeNull();
    expect(notices).toEqual([editing.draftLost]);
    changes.closeEditor();
    expect(notices).toHaveLength(1);
  });
  it('the server knows of its record at once', async () => {
    const page = await showAt200();
    const { changes, backend, viewId } = page;
    const hints = () => backend.requests('view.hint').filter(({ view }) => view === viewId);
    changes.openEditor(idAt(page, 202), 'typed', false);
    // Another tab can save a small file before anything is told, and nobody scrolls here.
    expect(hints().at(-1)?.keep).toContain(idAt(page, 202));
  });
  it('and the list gets a new view', async () => {
    const { changes, session, one, backend } = await show();
    const { windows } = one.place;
    changes.openEditor('0', 'typed', false);
    const told: unknown[] = [];
    session.on('filter', () => {
      if (one.place.windows === windows || told.length > 0) return;
      // The user can leave the list at once, and then this view tells nothing any more.
      told.push(backend.requests('view.hint').at(-1));
    });
    await session.setFilter('n < 9');
    expect(told).toMatchObject([{ view: viewOf(one.place), keep: ['0'] }]);
    // Without an editor it can wait for the screen, also when there is something to keep.
    changes.closeEditor();
    session.toggleFold(lineOf('0'));
    await until(() => backend.requests('view.hint').at(-1)?.anchor === '0', 'the hint for it');
    const before = backend.count('view.hint');
    let atOnce = -1;
    session.on('filter', () => {
      atOnce = Math.max(atOnce, backend.count('view.hint'));
    });
    await session.setFilter('');
    expect(atOnce).toBe(before);
  });
  it('of a new record, and the records above it are deleted', async () => {
    const page = await showAt200();
    const { changes, one, viewId, progress, notices, backend } = page;
    const at = (number: number) => idAt(page, number);
    changes.openEditor(at(202), 'typed', true);
    // The server is asked at once for all that can come in the place of that one, the nearest first.
    const { keep = [] } = backend.requests('view.hint').findLast(({ view }) => view === viewId) ?? {};
    expect(keep.slice(0, 4)).toEqual([202, 201, 200, 199].map(at));
    const { editor } = one.place;
    if (editor) editor.text = 'typed more';
    const ids = { [at(203)]: '3', [at(198)]: '98', [at(199)]: '99' };
    progress(100, { done: true, anchors: [anchorOf(viewId, [], '3', ids)] });
    expect(one.place.editor).toEqual({ id: '99', isNew: true, text: 'typed more' });
    expect(notices).toEqual([]);
  });
  it('of a new record, and nothing is left above it', async () => {
    const page = await show();
    const { changes, one, progress, updated, notices } = page;
    updated(3, 2, []);
    await until(() => one.place.windows?.next('0', -1) === 'end', 'the start');
    const [second, third] = [idAt(page, 2), idAt(page, 3)];
    changes.openEditor(second, 'typed', true);
    const anchor = anchorOf(viewOf(one.place), [], '0', { [third]: '0' });
    progress(100, { done: true, anchors: [anchor] });
    // It is the first one then, and does not stand behind the one that was below it.
    expect(one.place.editor).toEqual({ id: null, isNew: true, text: 'typed' });
    expect(notices).toEqual([]);
  });
  it('of another new record, of which nobody knows what stands above it', async () => {
    const page = await showAt200();
    const { changes, one, viewId, progress } = page;
    const at = (number: number) => idAt(page, number);
    changes.openEditor(at(202), 'first', true);
    changes.closeEditor();
    // It is not among the rows.
    changes.openEditor('0+9', 'typed', true);
    // Those above the first one say nothing of this place.
    progress(100, { done: true, anchors: [anchorOf(viewId, [], '77', { [at(201)]: '99' })] });
    expect(one.place.editor).toMatchObject({ id: '77', text: 'typed' });
  });
  it('and a filter hides what stands above', async () => {
    const page = await show();
    const { changes, session, one, progress, updated } = page;
    updated(3, 2, []);
    await session.setFilter('n > 100');
    const first = idAt(page, 102);
    await until(() => one.place.windows?.next(first, -1) === 'end', 'the first match');
    changes.openEditor(first, 'typed', true);
    progress(100, { done: true, anchors: [anchorOf(viewOf(one.place), [], '55')] });
    // Not the start of the file, which is far away.
    expect(one.place.editor).toMatchObject({ id: '55' });
  });
  it('of a new record at the start', async () => {
    const page = await showAt200();
    const { changes, one, viewId, progress, notices } = page;
    changes.openEditor(null, 'typed', true);
    progress(100, { done: true, anchors: [anchorOf(viewId, [], null)] });
    expect(one.place.editor).toEqual({ id: null, isNew: true, text: 'typed' });
    expect(notices).toEqual([]);
  });
  it('in a list that is gone', async () => {
    const page = await showAt200();
    const { changes, session, one, progress, notices } = page;
    session.zoomTo([idAt(page, 200), 'items']);
    await until(() => Boolean(one.place.windows), 'the list');
    changes.openEditor(null, 'typed', true);
    progress(100, { done: true, anchors: [anchorOf(viewOf(one.place), null, null)] });
    expect(notices).toEqual([editing.draftLost]);
  });
});

describe('a file that another tab has read again', () => {
  it('the view on the screen is asked about last', async () => {
    const { session, one, two, backend, tellFiles } = await show();
    session.activate(two);
    await until(() => Boolean(two.place.windows), 'the other view');
    await settle();
    const saved = { id: 'work', name: 'work', view: { places: [] }, missing: [], changed: [one.info.path] };
    backend.push({ ev: 'session.updated', session: saved });
    backend.sent.length = 0;
    tellFiles(() => ({ pending: 0 }));
    // The server looks first near the place that it was told last.
    expect(backend.requests('view.hint').map(({ view }) => view)).toEqual([
      ...[viewOf(one.place), viewOf(two.place)],
    ]);
  });
  it('while it was hidden', async () => {
    const page = await show();
    const { changes, session, one, two, backend, notices } = page;
    changes.openEditor('0', 'typed', false);
    const { windows } = one.place;
    session.activate(two);
    await until(() => Boolean(two.place.windows), 'the other view');
    await settle();
    backend.server.readAgain(backend.server.file(one.info.id));
    // Nothing has told this tab of it. The rows are those of before, until the server is asked.
    session.activate(one);
    expect(one.place.windows).toBe(windows);
    const added = changes.add(set('0'));
    const saved = changes.save(one);
    await until(() => one.place.windows !== windows && one.place.windows !== null, 'a new view');
    expect(await added).toBeNull();
    await saved;
    expect(page.sent()).toEqual([]);
    expect(notices).toEqual([editing.draftLost, editing.nothingChanged]);
  });
  it('and one that nobody has touched', async () => {
    const page = await show();
    const { changes, session, one, two, backend, sent, answer } = page;
    session.activate(two);
    await until(() => Boolean(two.place.windows), 'the other view');
    session.activate(one);
    const added = changes.add(set('0'));
    const saved = changes.save(one);
    saved.catch(() => {});
    await until(() => sent().length > 0, 'the change');
    expect(sent()).toEqual(['change.add']); // the save waits for it
    await answer('change.add', { seq: 1 });
    expect(await added).toBe('');
    expect(backend.count('save')).toBe(1);
    void saved;
  });
  it('undo does not overtake a change that waits', async () => {
    const page = await show();
    const { changes, session, one, two, sent, answer } = page;
    session.activate(two);
    await until(() => Boolean(two.place.windows), 'the other view');
    session.activate(one);
    const added = changes.add(set('0'));
    const undone = changes.undo();
    expect(sent()).toEqual([]);
    await until(() => sent().length > 1, 'both');
    expect(sent()).toEqual(['change.add', 'change.undo']);
    await answer('change.add', { seq: 2 });
    await answer('change.undo', {});
    await Promise.all([added, undone]);
  });
  it.each([
    ['the first', [false, true]],
    ['the second', [true, false]],
  ])('of two questions %s says that it is another file', async (_, sure) => {
    const { changes, one, sent, notices } = await show();
    for (const isSure of sure) changes.trust(one, Promise.resolve(isSure));
    expect(await changes.add(set('0'))).toBeNull();
    expect(sent()).toEqual([]);
    expect(notices).toEqual([editing.nothingChanged]);
  });
  it('a change that waited until its file was closed', async () => {
    const { changes, backend, one, two, sent, notices } = await show();
    let isSame = (_: boolean) => {};
    changes.trust(one, new Promise((resolve) => (isSame = resolve)));
    const added = changes.add(set('0'));
    backend.push({ ev: 'files.updated', files: [two.info] });
    isSame(false);
    expect(await added).toBeNull();
    expect([sent(), notices]).toEqual([[], [editing.recordsNotOpen]]);
  });
  it('a question that comes while a change waits is waited for, too', async () => {
    const { changes, one, sent, notices } = await show();
    const answers: ((isSame: boolean) => void)[] = [];
    const ask = () => changes.trust(one, new Promise((resolve) => answers.push(resolve)));
    ask();
    const added = changes.add(set('0'));
    const undone = changes.undo();
    await settle();
    // The user has the file read again, before the answer to the first question.
    ask();
    answers[0]?.(true);
    await settle();
    expect(sent()).toEqual([]);
    answers[1]?.(false);
    expect(await added).toBeNull();
    await undone;
    expect(sent()).toEqual([]);
    expect(notices).toEqual([editing.nothingChanged, editing.nothingChanged]);
  });
  it('restore does not take an entry of the new file', async () => {
    const page = await show();
    const { changes, session, one, two, backend, sent, notices } = page;
    session.activate(two);
    await until(() => Boolean(two.place.windows), 'the other view');
    backend.server.readAgain(backend.server.file(one.info.id));
    session.activate(one);
    await changes.restore('0');
    expect(sent()).toEqual([]);
    expect(notices).toEqual([editing.nothingChanged]);
  });
});

describe('a lost connection', () => {
  /** The connection is lost and comes back. What the server says of the files then. */
  const comeBack = async (
    page: Pick<Page, 'backend' | 'client' | 'one'>,
    { pending, size }: { pending?: number; size?: number },
  ) => {
    const { backend, client, one } = page;
    const file = backend.server.file(one.info.id);
    if (size !== undefined) file.info = { ...file.info, size };
    if (pending !== undefined) pend(backend.server, { [one.info.id]: pending });
    backend.lose();
    await until(() => client.state === 'reconnecting', 'the loss');
    await until(() => client.state === 'open', 'the connection');
  };
  it('during a save, and the same run comes back', async () => {
    const page = await showAt200();
    const { changes, one, two, backend, place, answer, updated } = page;
    updated(8, 1, [], two);
    const saved = changes.save(one);
    saved.catch(() => {});
    await until(() => backend.count('save') > 0);
    place.anchor = { id: idAt(page, 200), line: 0, px: 0 };
    changes.openEditor(idAt(page, 201), 'typed', false);
    pend(backend.server, { [one.info.id]: 2, [two.info.id]: 3 });
    // It has grown, too: that moves no record.
    await comeBack(page, { size: one.info.size + 100 });
    await expect(saved).rejects.toMatchObject({ code: 'disconnected' });
    expect(one.pending.saving).toBeNull();
    await answer('change.list', listed(3, [deleted(1, '0'), deleted(2, '10')]));
    expect(backend.requests('change.list')).toMatchObject([{ file: one.info.id }]);
    // It is still in the state that this tab knows, so all is as it was.
    expect(one.pending).toMatchObject({ count: 2, rev: 3 });
    expect(two.pending).toMatchObject({ count: 3 });
    expect(place.anchor).toMatchObject({ id: idAt(page, 200) });
    expect(place.editor).toMatchObject({ id: idAt(page, 201), text: 'typed' });
    expect(page.notices).toEqual([]);
  }, 20_000);
  it('a save that nobody told of', async () => {
    // Nothing was pending, and the file is as large as before: only its state tells.
    const page = await show();
    const { changes, session, one, backend, answer, notices, numbers } = page;
    session.goTo({ number: 200 });
    await until(() => numbers()[0] === '200', 'the record');
    await settle();
    changes.openEditor(idAt(page, 201), 'typed', false);
    const { place } = one;
    await comeBack(page, {});
    // Enter comes before it is known where the record is.
    const added = changes.add(set(idAt(page, 201)));
    await settle();
    expect(backend.count('change.add')).toBe(0);
    const before = place.windows;
    await answer('change.list', { changes: [], rev: 2, undoable: false, redoable: false });
    expect(await added).toBeNull();
    expect(backend.count('change.add')).toBe(0);
    expect(place.editor).toBeNull();
    expect(notices).toEqual([editing.draftLost, editing.nothingChanged]);
    expect(place.windows).not.toBe(before);
    // From now on the ids are those of the new file.
    void changes.add(set('0'));
    expect(backend.count('change.add')).toBe(1);
  }, 20_000);
  it('the state after a save is known from the windows', async () => {
    const page = await show();
    const { changes, one, answer } = page;
    changes.openEditor('0', 'typed', false);
    // No event has told it.
    vi.spyOn(one.place.windows as Windows, 'rev', 'get').mockReturnValue(5);
    expect(one.pending.rev).toBe(0);
    await comeBack(page, {});
    await answer('change.list', { changes: [], rev: 5, undoable: false, redoable: false });
    expect(one.place.editor).toMatchObject({ text: 'typed' });
  }, 20_000);
  it('another tab has only changed something', async () => {
    const page = await showAt200();
    const { changes, one, answer, notices } = page;
    const list = changes.list(one);
    await answer('change.list', listed(3, [inserted(1), inserted(2)]));
    await list;
    changes.openEditor(idAt(page, 201), 'typed', false);
    await comeBack(page, { pending: 3 });
    // A number that was pending before the loss is pending still, so nothing was saved.
    // It has taken back many others, too: that they are more steps than changes says nothing then.
    await answer('change.list', listed(9, [inserted(1), inserted(2), inserted(8)]));
    expect(one.place.editor).toMatchObject({ text: 'typed' });
    expect(notices).toEqual([]);
  }, 20_000);
  it.each([
    // After a save each pending change has made a step of its own, and the save one more.
    ['as many steps as changes', 5, 2, 'typed'],
    ['one step more', 6, 2, undefined],
  ])(
    'the list was never loaded: %s',
    async (_, rev, count, text) => {
      const page = await showAt200();
      const { changes, one, answer, updated } = page;
      updated(3, 1, []);
      changes.openEditor(idAt(page, 201), 'typed', false);
      await comeBack(page, { pending: count });
      const entries = Array.from({ length: count }, (_, n) => inserted(n + 1));
      await answer('change.list', listed(rev, entries));
      expect(one.place.editor?.text).toBe(text);
    },
    20_000,
  );
  it.each([
    ['it has deleted the record', 4, null],
    ['nothing has changed', 3, 'typed'],
  ])(
    'the record of the editor is looked for: %s',
    async (_, rev, text) => {
      const page = await showAt200();
      const { changes, one, answer, answers, backend, notices } = page;
      changes.openEditor(idAt(page, 201), 'typed', false);
      answers['record.get'] = () => failure('bad_id');
      await comeBack(page, { pending: 2 });
      const before = backend.count('record.get');
      await answer('change.list', listed(rev, [inserted(1), deleted(2, idAt(page, 201))]));
      // It is asked for in the same turn as the answer is read, or not at all.
      expect(backend.count('record.get') - before).toBe(text === null ? 1 : 0);
      expect(one.place.editor?.text ?? null).toBe(text);
      expect(notices).toEqual(text === null ? [editing.draftGone] : []);
    },
    20_000,
  );
  it('it is lost once more before the answer', async () => {
    const page = await showAt200();
    const { changes, one, answer, backend } = page;
    changes.openEditor(idAt(page, 201), 'typed', false);
    await comeBack(page, { pending: 0 });
    await until(() => backend.count('change.list') === 1);
    // The new view knows the new state. The draft is of the old one.
    await until(() => Boolean(one.place.windows), 'the new view');
    vi.spyOn(one.place.windows as Windows, 'rev', 'get').mockReturnValue(9);
    await comeBack(page, {});
    await until(() => backend.count('change.list') === 2);
    await answer('change.list', listed(9, []));
    expect(one.place.editor).toBeNull();
  }, 20_000);
  it('the server does not say what is pending', async () => {
    const page = await show();
    const { changes, one, refuse, notices } = page;
    changes.openEditor('0', 'typed', false);
    await comeBack(page, {});
    await refuse('change.list', 'internal');
    expect(one.place.editor).toMatchObject({ text: 'typed' });
    await comeBack(page, { size: one.info.size + 1 });
    await refuse('change.list', 'internal');
    expect(one.place.editor).toBeNull();
    expect(notices).toEqual([editing.draftLost]);
  }, 20_000);
  it('and another run', async () => {
    const page = await showAt200();
    const { backend, client, notices } = page;
    Object.defineProperty(backend.server, 'run', { value: 'another one' });
    backend.lose();
    await until(() => client.state === 'stopped', 'the end');
    expect(notices).toEqual(['Pending changes are lost']);
  }, 20_000);
  it('and nothing was pending', async () => {
    const { client, notices } = await show();
    client.close();
    expect(notices).toEqual([]);
  });
});
