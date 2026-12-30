// @vitest-environment happy-dom
// Files, places and actions of the page, on the demo server.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { startApp } from '../src/app.ts';
import { type Client, RequestError } from '../src/client.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import type { FileTab, LineKind, LineRef, Place, TabFile, TabPlace } from '../src/files.ts';
import { keyOf } from '../src/folds.ts';
import type {
  HistoryEntry,
  OpenFile,
  Prefs,
  ProfileGetAnswer,
  RecordId,
  RequestMessage,
  StageChange,
  ValuePath,
} from '../src/protocol/index.ts';
import { type ExportSettings, type GoTarget, Session } from '../src/session.ts';
import { told } from '../src/text.ts';
import * as recordTexts from '../src/texts/records.ts';
import * as stageTexts from '../src/texts/stages.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { endTimers } from './view.ts';

const [events, orders, users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];
const PART_GONE = recordTexts.partGone;

const clients: Client[] = [];
beforeEach(() => {
  delete document.documentElement.dataset.theme;
  document.body.replaceChildren();
});
afterEach(() => {
  for (const client of clients.splice(0)) client.close();
  vi.unstubAllGlobals();
});

/** A page whose data view only notes what it is told, and looks for the first record. */
async function start(options: DemoOptions = {}, prepare: (backend: TestBackend) => void = () => {}) {
  const backend = new TestBackend(new DemoServer(options));
  prepare(backend);
  const client = testClient(backend);
  clients.push(client);
  const session = new Session(client);
  const shown: { place: Place; isOpen: boolean }[] = [];
  const goTo = vi.fn((target: GoTarget) => {
    if (typeof target === 'object') session.place?.windows?.seek(target, 1, () => {});
  });
  session.attach({
    show: (place) => shown.push({ place, isOpen: place.windows !== null }),
    update: (change) => change(),
    goTo,
    focus: () => {},
    top: null,
    waiting: false,
    nothing: null,
    lineAt: () => null,
    elementOf: () => null,
    flash: () => {},
  });
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  await session.start();
  if (session.place) await isOpen(session);
  return { backend, client, session, shown, goTo, notices };
}

const isOpen = (session: Session) => until(() => Boolean(session.place?.windows), 'the view');
const names = (session: Session) => session.files.map(({ info }) => info.name);
const labels = (session: Session) => session.place?.crumbs.map(({ label }) => label);
const line = (id: RecordId, path: ValuePath = [], kind: LineKind = 'compact'): LineRef => ({
  id,
  key: keyOf(path),
  path,
  kind,
});

/** The record at a fraction of the place on screen. It is in the cache afterwards. */
async function recordAt(session: Session, fraction: number): Promise<RecordId> {
  let id: RecordId | undefined;
  session.place?.windows?.seek({ fraction }, 1, (record) => {
    id = record?.id;
  });
  await until(() => id !== undefined, 'a record');
  return id ?? '';
}

/** Zooms into the long list of `orders.json`, and gives its path. */
async function zoomIntoOrders(session: Session): Promise<string[]> {
  const id = await recordAt(session, 1);
  session.zoomIn(line(id));
  await isOpen(session);
  return [id];
}

it('the open files are there at the start', async () => {
  const { session, backend } = await start({ samples: [events, orders] });
  expect(names(session)).toEqual(['events-2026-12.jsonl', 'orders.json']);
  expect(session.active).toBe(session.files[0]);
  expect(session.active).toMatchObject({ indexed: 1, found: 1_000_000, disk: null });
  expect(session.place?.windows?.view.records).toBe(1_000_000);
  expect(backend.count('view.open')).toBe(1);
});

it('one action tells once', async () => {
  const { session } = await start();
  const told = vi.fn();
  const stop = session.on('files place', told);
  session.activate(session.files[1] as never);
  expect(told).toHaveBeenCalledOnce();
  await isOpen(session);
  expect(told).toHaveBeenCalledTimes(2);
  stop();
  session.activate(session.files[0] as never);
  expect(told).toHaveBeenCalledTimes(2);
});

it('each container keeps its place', async () => {
  const { session, shown } = await start({ samples: [orders] });
  const root = session.place as Place;
  root.anchor = { id: '2', line: 0, px: 5 };
  root.current = line('2');
  root.folds.setOpen('2', [], true);

  await zoomIntoOrders(session);
  const inside = session.place as Place;
  expect(inside).not.toBe(root);
  expect(inside.anchor).toBeNull();
  const id = await recordAt(session, 0.5);
  inside.anchor = { id, line: 3, px: -4 };
  inside.current = line(id, ['id'], 'value');
  inside.folds.openFully(id);

  session.up();
  expect(session.place).toBe(root);
  expect(shown.at(-1)).toEqual({ place: root, isOpen: true }); // no second opening
  expect(session.place).toMatchObject({ anchor: { id: '2', line: 0, px: 5 }, current: line('2') });
  expect(root.folds.isOpen('2', [])).toBe(true);

  session.zoomTo(inside.path);
  expect(session.place).toBe(inside);
  expect(inside).toMatchObject({ anchor: { id, line: 3, px: -4 }, current: line(id, ['id'], 'value') });
  expect(inside.folds.isOpen(id, ['a', 'b', 'c', 'd'])).toBe(true);
});

it('a place whose view was closed keeps its state', async () => {
  const { session, backend } = await start({ samples: [orders] });
  const root = session.place as Place;
  root.anchor = { id: '2', line: 0, px: 5 };
  const path = await zoomIntoOrders(session);
  for (const index of [1, 2, 3]) {
    session.zoomTo([...path, index]);
    await isOpen(session);
  }
  expect(backend.count('view.close')).toBe(1);
  expect(root.windows).toBeNull();
  session.zoomTo([]);
  await isOpen(session);
  expect(session.place).toBe(root);
  expect(root.anchor).toEqual({ id: '2', line: 0, px: 5 });
});

it('zoom goes through every level', async () => {
  const { session, notices } = await start({ samples: [orders] });
  await zoomIntoOrders(session);
  expect(labels(session)).toEqual(['orders.json', 'orders']);
  const id = await recordAt(session, 0);
  session.zoomIn(line(id, ['lines'], 'folded'));
  await isOpen(session);
  expect(labels(session)).toEqual(['orders.json', 'orders', recordTexts.numbered(1), 'lines']);
  expect(session.place?.path.slice(1)).toEqual([0, 'lines']);
  for (const expected of [
    ['orders.json', 'orders', recordTexts.numbered(1)],
    ['orders.json', 'orders'],
    ['orders.json'],
  ]) {
    session.up();
    await isOpen(session);
    expect(labels(session)).toEqual(expected);
  }
  session.up();
  expect(labels(session)).toEqual(['orders.json']);
  expect(notices).toEqual([]);

  const first = await recordAt(session, 0);
  session.zoomIn(line(first));
  expect(session.notice).toBe(recordTexts.onlyContainer);
  expect(session.place?.path).toEqual([]);
});

describe('a container that is gone', () => {
  it('when it is opened', async () => {
    const { session, notices } = await start({ samples: [orders] });
    const path = await zoomIntoOrders(session);
    session.zoomTo([...path, 0, 'nothing', 5]);
    await until(() => notices.length > 0);
    expect(session.place?.path).toEqual([...path, 0]);
    expect(session.place?.windows).not.toBeNull();
    expect(notices).toEqual([PART_GONE]);
  });

  it('when a window is asked for', async () => {
    const { session, backend, notices } = await start({ samples: [orders] });
    await zoomIntoOrders(session);
    backend.reply = ({ op }) => (op === 'view.window' ? failure('container_gone') : undefined);
    session.place?.windows?.seek({ fraction: 0.5 }, 1, () => {});
    await until(() => notices.length > 0);
    expect(session.place?.path).toEqual([]);
    expect(notices).toEqual([PART_GONE]);
  });
});

const NOT_READ_YET = recordTexts.notReadYet;
/** A small document whose list starts after 41% of it. */
const LATE: SampleFile = {
  ...{ dir: '/', name: 'late.json', kind: 'json', sizeLabel: '' },
  content: [
    { key: 'before', value: JSON.stringify('x'.repeat(4_000)) },
    { key: 'orders', value: JSON.stringify(Array.from({ length: 9 }, (_, total) => ({ total }))) },
    { key: 'after', value: JSON.stringify('x'.repeat(5_500)) },
  ],
};
/** Where the list of `LATE` stands. */
function lateList(): RecordId {
  const { root } = new DemoServer({ samples: [LATE], sessions: [] }).file(1);
  const records = Array.from({ length: root.count }, (_, at) => root.record(at));
  return records.find(({ key }) => key === 'orders')?.id as RecordId;
}

describe('a list that the index has not reached', () => {
  const path = LATE.dir + LATE.name;
  /** The stage and the filter below it. */
  const JOINED = '(total > 1) and (total > 2)';

  /**
   * A session that was on a stage of the list `orders`. Until `reached` says so, the server
   * does not know the list, as the program while it reads.
   */
  async function restart(
    steps = 4,
    knowsTexts = true,
    treeOf: () => 'hold' | object | undefined = () => undefined,
    isOnStage = true,
  ) {
    const list = lateList();
    const stages = [{ id: 1, text: 'total > 1', fraction: 0.5 }];
    const place = {
      file: path,
      container: [list],
      filter: 'total > 2',
      fraction: 0.5,
      stages,
      ...(isOnStage && { stage: 1 }),
    };
    const step = new Stepper();
    let isReached = false;
    const sessions = [
      { name: 'work', files: [path], state: 'open' as const, view: { active: path, places: [place] } },
    ];
    const asked: string[] = [];
    const backend = new TestBackend(new DemoServer({ samples: [LATE], sessions, indexing: { steps, step } }));
    backend.reply = (message) => {
      const isOfList = 'container' in message && message.container.length > 0;
      // As the program: whatever is asked about the list, but its stages.
      if (isOfList && ['index.list', 'profile.get'].includes(message.op) && !isReached) {
        return failure('container_gone');
      }
      if (message.op === 'stages.get' && isOfList) return treeOf();
      if (message.op !== 'view.open' || !isOfList) return undefined;
      asked.push(JSON.stringify([message.container, message.spec]));
      return isReached ? undefined : failure('container_gone');
    };
    const client = testClient(backend);
    clients.push(client);
    const session = new Session(client);
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    if (!knowsTexts) {
      await until(() => client.hello !== null, 'hello');
      for (const stage of client.hello?.session?.view.places[0]?.stages ?? []) stage.text = '';
    }
    await session.start();
    if (treeOf() !== 'hold') await until(() => notices.length > 0, 'the refusal');
    return {
      ...{ session, backend, notices, asked, list },
      step: async (reached = isReached) => {
        isReached = reached;
        step.next();
        await settle();
      },
    };
  }

  it('is opened as it was left when the index is there', async () => {
    const { session, notices, asked, step, list } = await restart();
    expect(notices).toEqual([NOT_READ_YET]);
    const isAsLeft = { path: [list], joins: 1, fraction: 0.5, filter: { text: 'total > 2' }, windows: null };
    expect(session.place).toMatchObject(isAsLeft);
    expect(session.place?.stages).toHaveLength(1);
    for (let at = 0; at < 3; at++) await step();
    expect(session.place).toMatchObject(isAsLeft);
    expect(notices.every((notice) => notice === NOT_READ_YET)).toBe(true);
    await step(true);
    await until(() => session.place?.windows != null, 'the view');
    expect(session.place).toMatchObject({ path: [list], joins: null, filter: { text: JOINED } });
    expect(notices.at(-1)).toBe(viewBar.stagesJoined);
    expect(new Set(asked).size).toBe(1);
  });

  it('has the search that is typed meanwhile', async () => {
    const { session, asked, step } = await restart();
    const search = session.setSearch('total');
    for (let at = 0; at < 4; at++) await step(true);
    expect(await search).toBe(true);
    expect(session.place).toMatchObject({ filter: { text: JOINED, search: 'total' } });
    expect(JSON.parse(asked.at(-1) as string)[1].within).toEqual([{ text: 'total', search: true }]);
  });

  for (const [filter, first] of [
    ['total > 5', 'filter'],
    ['total > 5', 'search'],
    ['', 'filter'],
    ['', 'search'],
  ] as const) {
    for (const isNow of [true, false]) {
      const how = `${first} first, ${isNow ? 'at once' : 'after the pause'}`;
      it(`has the filter that is entered meanwhile beside the search: "${filter}", ${how}`, async () => {
        const { session, asked, step } = await restart();
        const enter = async () => {
          await session.setFilter(filter);
          await settle();
        };
        if (first === 'filter') await enter();
        await session.setSearch('total', { isNow });
        if (first === 'search') await enter();
        for (let at = 0; at < 4; at++) await step(true);
        await isOpen(session);
        // Not `total > 2`, which stood below the stage.
        const text = filter ? `(total > 1) and (${filter})` : 'total > 1';
        expect(session.place).toMatchObject({ joins: null, filter: { text, search: 'total' } });
        expect(session.place?.draft).toBe(text);
        expect(JSON.parse(asked.at(-1) as string)[1].text).toBe(text);
      });
    }
  }

  for (const filter of ['total > 5', '']) {
    for (const search of ['', 'total']) {
      for (const isBefore of [true, false]) {
        const when = isBefore ? 'before' : 'after';
        it(`has what was entered when the user comes back ${when} the index: "${filter}", "${search}"`, async () => {
          const { session, asked, step, list } = await restart();
          await session.setFilter(filter);
          if (search) await session.setSearch(search, { isNow: true });
          session.zoomTo([]);
          await settle();
          if (isBefore) session.zoomTo([list]);
          for (let at = 0; at < 4; at++) await step(true);
          if (!isBefore) session.zoomTo([list]);
          await isOpen(session);
          // The stage of the session with this filter, and not with `total > 2`.
          const text = filter ? `(total > 1) and (${filter})` : 'total > 1';
          expect(session.place).toMatchObject({ joins: null, filter: { text }, search, draft: text });
          expect(session.place?.filter?.search ?? '').toBe(search);
          const within = search ? { within: [{ text: search, search: true }] } : {};
          expect(JSON.parse(asked.at(-1) as string)[1]).toEqual({ mode: 'filter', text, ...within });
        });
      }
    }
  }

  it('keeps its stage also when a message had no room for the filters', async () => {
    const { session, step, list } = await restart(4, false);
    expect(session.place).toMatchObject({ path: [list], joins: 1, stages: [{ text: 'total > 1' }] });
    for (let at = 0; at < 4; at++) await step(true);
    await isOpen(session);
    expect(session.place).toMatchObject({ joins: null, filter: { text: JOINED } });
  });

  it('goes to the top when its stage is gone since', async () => {
    const { session, backend, step, list, notices } = await restart(4, false, () => ({ stages: [] }));
    expect(backend.count('stages.get')).toBe(1);
    const isAtTop = { path: [list], joins: null, stages: [], filter: null, draft: 'total > 2' };
    for (let at = 0; at < 4; at++) await step(true);
    await isOpen(session);
    expect(session.place).toMatchObject(isAtTop);
    expect(notices.at(-1)).toBe(stageTexts.fileChanged);
  });

  it('goes to the top when its stage is deleted while it waits', async () => {
    const { session, backend, step, list, asked } = await restart();
    backend.push({ ev: 'stages.updated', file: session.active?.info.id, container: [list], stages: [] });
    for (let at = 0; at < 4; at++) await step(true);
    await isOpen(session);
    expect(session.place).toMatchObject({ stage: null, filter: null, draft: 'total > 2' });
    expect(JSON.parse(asked.at(-1) as string)).toEqual([[list], null]);
  });

  it('says nothing of stages that are gone when it showed none', async () => {
    const { session, step, notices } = await restart(4, false, () => ({ stages: [] }), false);
    for (let at = 0; at < 4; at++) await step(true);
    await isOpen(session);
    expect(session.place).toMatchObject({ filter: { text: 'total > 2' }, stages: [] });
    expect(notices.every((notice) => notice === NOT_READ_YET)).toBe(true);
  });

  it('takes the tree of an event that is faster than the answer', async () => {
    const { session, backend, list, notices } = await restart(4, false, () => 'hold');
    const stages = [
      { id: 1, text: 'total > 1' },
      { id: 2, text: 'total > 9' },
    ];
    backend.push({ ev: 'stages.updated', file: session.active?.info.id, container: [list], stages });
    backend.release();
    await until(() => backend.count('view.open') > 0 && Boolean(session.place?.windows), 'the view');
    expect(session.place).toMatchObject({ joins: null, filter: { text: JOINED }, stages });
    expect(backend.count('view.open')).toBe(1);
    expect(notices).toEqual([viewBar.stagesJoined]);
  });

  it('is gone when the whole file has none', async () => {
    const { session, notices, step } = await restart();
    for (let at = 0; at < 4; at++) await step();
    await until(() => session.place?.path.length === 0, 'the list around it');
    expect(notices.at(-1)).toBe(PART_GONE);
    expect(notices.filter((notice) => notice === PART_GONE)).toHaveLength(1);
  });

  it('calls nobody back who has gone elsewhere', async () => {
    const { session, step, list, asked } = await restart();
    session.up();
    await isOpen(session);
    for (let at = 0; at < 4; at++) await step(true);
    expect(session.place?.path).toEqual([]);
    expect(asked).toHaveLength(1);
    session.zoomTo([list]);
    await isOpen(session);
    expect(session.place).toMatchObject({ path: [list], joins: null, filter: { text: JOINED } });
  });
});

describe('a list whose stages a message had no room for', () => {
  const STAGE_GONE = stageTexts.shownGone;
  const FIRST = { id: 1, text: 'total > 1' };
  const SECOND = { id: 2, text: 'total > 4' };
  const isAtTop = { joins: null, filter: null, windows: expect.anything() };

  /** The page on the file itself. The list was left at its first stage, with a filter in the bar. */
  async function besideList() {
    const container = [lateList()];
    const anchor = { id: container[0] as RecordId, line: 0, px: 3 };
    const stages = [
      { ...FIRST, anchor, fraction: 0.5 },
      { ...SECOND, anchor, fraction: 0.25 },
    ];
    const file = LATE.dir + LATE.name;
    const places = [
      { file, container: [], fraction: 0 },
      { file, container, filter: 'total > 2', anchor, fraction: 0.5, stages, stage: 1 },
    ];
    const sessions = [
      { name: 'work', files: [file], state: 'open' as const, view: { active: file, places } },
    ];
    const backend = new TestBackend(new DemoServer({ samples: [LATE], sessions }));
    const client = testClient(backend);
    clients.push(client);
    const session = new Session(client);
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    await until(() => client.hello !== null, 'hello');
    for (const stage of client.hello?.session?.view.places[1]?.stages ?? []) stage.text = '';
    await session.start();
    await isOpen(session);
    const place = (session.active as TabFile).knownPlace(container) as TabPlace;
    expect(place).toMatchObject({ joins: 1, stages: [], outline: [{ text: '' }, { text: '' }] });
    const other = connect(backend.server);
    const change = async (change: StageChange) => {
      await other.ask('stages.change', { file: 1, container, change });
      await settle();
    };
    const treeOf = (stages: object[]) => ({ ev: 'stages.updated', file: 1, container, stages });
    return {
      ...{ session, backend, place, notices, change, container },
      push: (stages: object[]) => backend.push(treeOf(stages)),
      /** The answers to all questions for the tree, the oldest first. */
      answer: (stages: object[]) => {
        for (const { id: re } of backend.requests('stages.get')) backend.push({ re, stages });
      },
      go: async () => {
        session.zoomTo(container);
        await settle();
      },
      opened: () =>
        backend
          .requests('view.open')
          .filter(({ container }) => container.length > 0)
          .map(({ spec }) => spec),
    };
  }
  const inFirst = (text = FIRST.text, bar = 'total > 2') => ({
    mode: 'filter',
    text: `(${text}) and (${bar})`,
  });

  it('another tab deletes the one that was shown', async () => {
    const { session, place, notices, change, go, opened } = await besideList();
    await change({ kind: 'delete', stage: 1 });
    expect(place.left.has(1)).toBe(false);
    expect(notices).toEqual([]); // nobody looks at it
    await go();
    expect(opened()).toEqual([null]);
    // What stood in the bar still does, and is not applied: as in a list that was open.
    expect(place).toMatchObject({ ...isAtTop, stages: [SECOND], draft: 'total > 2', isDraft: true });
    expect(notices).toEqual([STAGE_GONE]);
    session.up();
    await go();
    expect(notices).toEqual([STAGE_GONE]);
    await session.setFilter('total > 6');
    expect(await session.stages.next()).toBe(true);
    expect(place.stages.at(-1)).toMatchObject({ text: 'total > 6' });
    expect(place.stage).toBe(place.stages.at(-1)?.id);
  });

  it('another tab edits the one that was shown', async () => {
    const { place, notices, change, go, opened } = await besideList();
    await change({ kind: 'edit', stage: 1, text: 'total > 3' });
    await go();
    expect(opened()).toEqual([inFirst('total > 3')]);
    const { text } = inFirst('total > 3');
    expect(place).toMatchObject({ joins: null, draft: text, filter: { text }, fraction: 0.5 });
    expect(notices).toEqual([viewBar.stagesJoined]);
  });

  it('another tab renames the one that was shown', async () => {
    const { place, notices, change, go, opened } = await besideList();
    await change({ kind: 'rename', stage: 1, name: 'more' });
    await go();
    expect(opened()).toEqual([inFirst()]);
    expect(place).toMatchObject({ stages: [{ name: 'more' }, SECOND], isDraft: false });
    expect(notices).toEqual([viewBar.stagesJoined]);
  });

  it('another tab deletes another one', async () => {
    const { place, notices, change, go, opened } = await besideList();
    await change({ kind: 'delete', stage: 2 });
    expect([...place.left.keys()]).toEqual([1]);
    await go();
    expect(opened()).toEqual([inFirst()]);
    expect(place).toMatchObject({ stages: [FIRST], filter: { text: inFirst().text } });
    expect(notices).toEqual([viewBar.stagesJoined]);
  });

  for (const [who, isEvent] of [
    ['an event', true],
    ['the answer', false],
  ] as const) {
    it(`what the user enters stays when ${who} says that the stage is gone`, async () => {
      const { session, backend, place, notices, push, answer, go, opened } = await besideList();
      backend.reply = ({ op }) => (op === 'stages.get' ? 'hold' : undefined);
      await go();
      const entered = session.setFilter('total > 5');
      await settle();
      if (isEvent) push([SECOND]);
      answer([SECOND]);
      expect(await entered).toBe(false);
      await isOpen(session);
      await settle();
      expect(opened()).toEqual([null]);
      expect(place).toMatchObject({ ...isAtTop, draft: 'total > 5', isDraft: true });
      expect(notices).toEqual([STAGE_GONE]);
      expect(await session.history()).not.toContainEqual({ text: 'total > 5', starred: false });
    });
  }

  it('a search stays when its stage is gone', async () => {
    const { session, backend, place, answer, go, opened } = await besideList();
    backend.reply = ({ op }) => (op === 'stages.get' ? 'hold' : undefined);
    await go();
    const search = session.setSearch('total', { isNow: true });
    await settle();
    answer([SECOND]);
    expect(await search).toBe(true);
    expect(opened()).toEqual([{ mode: 'filter', text: '', within: [{ text: 'total', search: true }] }]);
    expect(place).toMatchObject({ joins: null, filter: { text: '', search: 'total' } });
  });

  it('it is asked for the tree once, and tells of it', async () => {
    const { session, backend, place, push, go } = await besideList();
    backend.reply = ({ op }) => (op === 'stages.get' ? 'hold' : undefined);
    await go();
    const told = vi.fn();
    session.on('stages', told);
    push([FIRST]);
    expect(told).toHaveBeenCalled();
    backend.release();
    await isOpen(session);
    session.up();
    await go();
    expect(backend.requests('stages.get').filter(({ container }) => container.length > 0)).toHaveLength(1);
    expect(place.stages).toEqual([FIRST]);
  });

  it('a filter that is entered while the tree is on its way is the one that counts', async () => {
    const { session, backend, place, go, opened } = await besideList();
    backend.reply = ({ op }) => (op === 'stages.get' ? 'hold' : undefined);
    await go();
    const entered = session.setFilter('total > 5');
    await settle();
    backend.release();
    expect(await entered).toBe(true);
    const spec = inFirst(FIRST.text, 'total > 5');
    expect(opened()).toEqual([spec]);
    expect(place).toMatchObject({ joins: null, filter: { text: spec.text } });
  });

  it('only the newest question for the tree can fail', async () => {
    const { session, backend, place, go } = await besideList();
    backend.reply = ({ op }) => (op === 'stages.get' ? 'hold' : undefined);
    await go();
    const entered = session.setFilter('total > 5');
    await settle();
    const [older, newer] = backend.requests('stages.get').filter(({ container }) => container.length > 0);
    backend.push({ ...failure('internal'), re: older?.id });
    await settle();
    expect(place).toMatchObject({ failed: null, opening: { wanted: { filter: 'total > 5' } } });
    backend.push({ ...failure('internal'), re: newer?.id });
    expect(await entered).toBe(false);
    expect(place.failed).toMatchObject({ code: 'internal' });
  });
});

describe('how often a list is asked for that the index has not reached', () => {
  /** The page on the list of `LATE`, of which the server says that it is not there. */
  async function onLateList(samples = [LATE], steps = 12) {
    const step = new Stepper();
    let says: 'nothing' | 'gone' | 'hold' = 'nothing';
    const page = await start({ samples, indexing: { steps, step } }, (backend) => {
      backend.reply = (message) => {
        const isOfList = 'container' in message && message.container.length > 0;
        const isMeant = isOfList && ['view.open', 'index.list', 'profile.get'].includes(message.op);
        if (!isMeant || says === 'nothing') return undefined;
        return says === 'hold' ? 'hold' : failure('container_gone');
      };
    });
    const { session, backend } = page;
    const list = lateList();
    const opened = () => backend.requests('view.open').filter(({ container }) => container.length > 0).length;
    return {
      ...{ ...page, opened, path: [list] },
      say: (what: typeof says) => {
        says = what;
      },
      next: async (times = 1) => {
        for (let at = 0; at < times; at++) {
          step.next();
          await settle();
        }
      },
      zoom: async () => {
        session.zoomTo([list]);
        await settle();
      },
    };
  }

  it('three times at most: at first, when the index has come to it, and at the end', async () => {
    const { session, backend, say, next, zoom, opened, notices } = await onLateList();
    say('gone');
    await zoom();
    expect(opened()).toBe(1);
    await next(4);
    expect(opened()).toBe(1); // the index is still before the list
    await next(7);
    expect((session.place as TabPlace).waiting).not.toBeNull();
    expect(opened()).toBe(2);
    expect(backend.count('index.list')).toBeLessThan(5);
    expect(backend.count('profile.get')).toBeLessThan(6);
    expect(notices.every((notice) => notice === NOT_READ_YET)).toBe(true);
    await next();
    expect(opened()).toBe(3);
    expect(session.place?.path).toEqual([]);
    expect(notices.at(-1)).toBe(PART_GONE);
  });

  it('what belongs to it is there, too', async () => {
    const { session, say, next, zoom, path } = await onLateList();
    say('gone');
    await zoom();
    expect([session.place?.path, session.indexes, session.place?.profile]).toEqual([path, null, null]);
    say('nothing');
    await next(11);
    await isOpen(session);
    expect(session.indexes).not.toBeNull();
    expect(session.place?.profile).not.toBeNull();
  });

  it('nothing is asked for while another file is read', async () => {
    const { session, backend, say, zoom, opened } = await onLateList([LATE, events]);
    say('gone');
    await zoom();
    const other = session.files[1]?.info.id;
    const progress = { ev: 'index.progress', file: other, container: [], bytes: 1e12, records: 9 };
    backend.push({ ...progress, done: false });
    backend.push({ ...progress, done: true });
    await settle();
    expect(opened()).toBe(1);
  });

  it('nor when the user looks at another file', async () => {
    const { session, say, next, zoom, opened } = await onLateList([LATE, events], 4);
    say('gone');
    await zoom();
    session.activate(session.files[1] as never);
    await next(4);
    expect(opened()).toBe(1);
    say('nothing');
    session.activate(session.files[0] as never);
    await isOpen(session);
    expect(session.place?.path).toHaveLength(1);
  });

  it('a filter that is entered meanwhile is the one that counts', async () => {
    const { session, backend, say, next, zoom, opened } = await onLateList([LATE], 4);
    say('gone');
    await zoom();
    say('hold');
    const entered = session.setFilter('total > 1');
    await next(4);
    expect(opened()).toBe(2);
    backend.release();
    await entered;
    await isOpen(session);
    expect(session.place?.filter?.text).toBe('total > 1');
  });

  it('a file that is read again is asked anew', async () => {
    const { session, backend, say, next, zoom, opened } = await onLateList();
    say('gone');
    await zoom();
    await next(6);
    expect(opened()).toBe(2);
    await session.reload(session.active as never);
    await settle();
    const before = opened();
    const { info } = session.active as FileTab;
    backend.push({
      ev: 'index.progress',
      file: info.id,
      container: [],
      bytes: 1e12,
      records: 1,
      done: false,
    });
    await settle();
    expect(opened()).toBe(before + 1);
  });

  it('where records stand, a list that is gone is gone', async () => {
    const { session, say, next, zoom, notices } = await onLateList();
    await next();
    await zoom();
    await isOpen(session);
    say('gone');
    await session.setFilter('total > 1');
    await until(() => session.place?.path.length === 0, 'the list around it');
    expect(notices.at(-1)).toBe(PART_GONE);
  });

  it('a refusal that comes after the end of the index is asked again at once', async () => {
    const { session, backend, say, next, zoom, opened, notices } = await onLateList([LATE], 4);
    say('hold');
    await zoom();
    await next(4);
    say('nothing');
    const re = backend.requests('view.open').at(-1)?.id;
    backend.push({ ev: 'error', re, code: 'container_gone', message: 'It is not there' });
    await isOpen(session);
    expect(opened()).toBe(2);
    expect(session.place?.path).toHaveLength(1);
    expect(notices).toEqual([]);
  });

  it('a list that takes long to be found is announced', async () => {
    const { session, backend, say, zoom, notices } = await onLateList();
    say('hold');
    await zoom();
    expect(notices).toEqual([]);
    await vi.waitFor(() => expect(notices).toEqual([NOT_READ_YET]), 5_000);
    backend.release();
    await isOpen(session);
  });

  describe('nor is anything else', () => {
    afterEach(() => {
      vi.useRealTimers();
    });
    /** The clock is that of the test from here on. */
    const clock = () => {
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
      return (ms: number) => vi.advanceTimersByTimeAsync(ms);
    };

    it('a list that is found soon', async () => {
      const { session, zoom, notices } = await onLateList();
      await zoom();
      await isOpen(session);
      const pass = clock();
      session.reload(session.active as never);
      await pass(100);
      expect(session.place?.windows).not.toBeNull();
      await pass(2_000);
      expect(notices).toEqual([]);
    });

    it('a filter that takes long while records are there', async () => {
      const { session, zoom, say, notices } = await onLateList();
      await zoom();
      await isOpen(session);
      const pass = clock();
      say('hold');
      void session.setFilter('total > 1');
      await pass(2_000);
      expect(session.place?.applying).toBe('total > 1');
      expect(notices).toEqual([]);
    });

    it('a list that nobody looks at any more', async () => {
      const { session, path, say, notices } = await onLateList();
      say('hold');
      const pass = clock();
      session.zoomTo(path);
      await pass(500);
      session.up();
      await pass(2_000);
      expect(notices).toEqual([]);
    });

    it('the file itself', async () => {
      const { session, backend, notices } = await onLateList();
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      const pass = clock();
      void session.reload(session.active as never);
      await pass(2_000);
      expect(session.place).toMatchObject({ path: [], windows: null, opening: {} });
      expect(notices).toEqual([]);
    });

    it('a view that another one has replaced', async () => {
      const { session, path, say, notices } = await onLateList();
      say('hold');
      const pass = clock();
      session.zoomTo(path);
      await pass(600);
      void session.setFilter('total > 1');
      await pass(900);
      expect(notices).toEqual([]);
      await pass(200);
      expect(notices).toEqual([NOT_READ_YET]);
    });
  });
});

it('text that was typed back stays', async () => {
  const { session, backend } = await start();
  const filter = 'level == "error"';
  /** "Show in context", and before its view is there a letter is typed and taken away. */
  const showInContext = async (typed: string) => {
    const id = await recordAt(session, 0);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const asked = backend.count('view.open');
    const shown = session.showInContext(line(id));
    await until(() => backend.count('view.open') > asked, 'the view');
    session.draftFilter(`${typed}x`);
    session.draftFilter(typed);
    backend.release();
    await shown;
  };
  await session.setFilter(filter);
  await showInContext(filter);
  expect(session.place).toMatchObject({ filter: null, draft: filter });
  // With an empty bar it is the stage that is left, for the one above.
  await session.setFilter(filter);
  await session.stages.next();
  session.draftFilter('total');
  await showInContext('total');
  expect(session.place).toMatchObject({ stage: null, draft: 'total' });
});

it('a changed file is told once in each tab', async () => {
  const path = (file: SampleFile) => file.dir + file.name;
  const samples = [events, users, orders];
  const files = samples.map(path);
  const changed = [path(events), path(users)];
  const sessions = [{ name: 'used', files, state: 'open' as const, changed }];
  const { session, backend } = await start({ samples, sessions });
  const [first, second, third] = session.files as [FileTab, FileTab, FileTab];
  // What the page tells under the file on the screen.
  const isTold = () => session.saved?.changed?.includes(session.active?.info.path ?? '') ?? false;
  expect([session.active, isTold()]).toEqual([first, true]);
  for (const file of [third, second]) {
    session.activate(file);
    await isOpen(session);
  }
  const other = testClient(new TestBackend(backend.server));
  clients.push(other);
  await until(() => other.state === 'open', 'the other tab');
  await settle();
  backend.sent.length = 0;
  await other.request('file.reload', { file: first.info.id });
  await settle();
  // One question for the view that the note is about, one for the view on the screen, and
  // none for the third, about which there is nothing to tell.
  expect(backend.count('view.hint')).toBe(2);
  // Back at the file that was read again: there is nothing to tell a second time.
  session.activate(first);
  expect(isTold()).toBe(false);
  await isOpen(session);
});

describe('opening and closing files', () => {
  const pathOf = ({ dir, name }: SampleFile) => dir + name;

  it('opening an open file shows it', async () => {
    const { session } = await start();
    const [, second] = session.files;
    expect(await session.openFiles([pathOf(orders)])).toEqual([]);
    expect(session.active).toBe(second);
    expect(session.files).toHaveLength(4);
  });

  it('one bad path of three', async () => {
    const { session } = await start();
    for (const file of [...session.files]) await session.close(file);
    expect([session.files.length, session.active, session.place]).toEqual([0, null, null]);
    const errors = await session.openFiles([pathOf(events), '/nowhere.json', pathOf(users)]);
    expect(errors).toEqual([
      { path: '/nowhere.json', error: expect.objectContaining({ code: 'not_found' }) },
    ]);
    expect(names(session)).toEqual(['events-2026-12.jsonl', 'users.jsonl']);
    expect(session.active?.info.name).toBe('users.jsonl');
    await settle();
    expect(session.files).toHaveLength(2);
  });

  it('closing shows the next file', async () => {
    const { session } = await start({ samples: [events, orders, users] });
    const [first, second, third] = session.files as [never, never, never];
    session.activate(second);
    await session.close(second);
    expect(session.active).toBe(third);
    await session.close(third);
    expect(session.active).toBe(first);
    await settle();
    expect(names(session)).toEqual(['events-2026-12.jsonl']);
  });

  it('a file that another tab opened is there too', async () => {
    const { session, backend } = await start({ samples: [events, orders] });
    const other = testClient(new TestBackend(backend.server));
    clients.push(other);
    await other.request('file.close', { file: 1 });
    await until(() => session.files.length === 1);
    expect(session.active?.info.name).toBe('orders.json');
  });
});

describe('a reload keeps the fraction', () => {
  it('by another tab', async () => {
    const { session, backend, notices } = await start();
    const place = session.place as Place;
    place.anchor = { id: '100', line: 0, px: 0 };
    place.fraction = 0.25;
    const old = place.windows;
    const changed = { ev: 'file.changed', file: 1, what: 'changed', canSaveAs: true };
    backend.push(changed);
    expect(session.active?.disk).toMatchObject({ what: 'changed' });
    backend.reply = ({ op }) => (op === 'view.hint' ? failure('not_open') : undefined);
    backend.push({ ev: 'files.updated', files: backend.server.files });
    await until(() => place.windows !== null && place.windows !== old);
    expect(session.place).toBe(place);
    expect([place.fraction, session.active?.disk]).toEqual([0.25, null]);
    // The new view knows the fraction: an id that is unknown now leads there.
    backend.reply = (message) =>
      message.op === 'view.window' && 'id' in message.from ? failure('bad_id') : undefined;
    backend.sent.length = 0;
    place.windows?.seek({ id: '100' }, 1, () => {});
    await until(() => backend.count('view.window') === 2);
    expect(backend.requests('view.window')[1]?.from).toEqual({ fraction: 0.25 });
    expect(notices).toEqual([]);
  });

  it('by this tab, also as the other kind', async () => {
    const { session, backend } = await start({ samples: [orders] });
    await zoomIntoOrders(session);
    const place = session.place as Place;
    const file = session.active as NonNullable<typeof session.active>;
    const reloaded = (info: Partial<OpenFile>) => {
      backend.reply = ({ op }) => (op === 'file.reload' ? { file: { ...file.info, ...info } } : undefined);
    };
    reloaded({ size: 5 });
    await session.reload(file);
    expect(session.place).toBe(place);
    await isOpen(session);
    reloaded({ kind: 'jsonl' });
    await session.reload(file, 'jsonl');
    expect(backend.requests('file.reload')[1]).toMatchObject({ as: 'jsonl' });
    expect(session.place).not.toBe(place);
    expect([session.active, session.place?.path]).toEqual([file, []]);
    backend.reply = ({ op }) => (op === 'file.reload' ? failure('not_found', 'No file.') : undefined);
    await session.reload(file);
    expect(session.notice).toBe('No file.');
  });
});

it('a view that is opened too late is closed again', async () => {
  const { session, backend } = await start({ samples: [events, orders] });
  backend.sent.length = 0;
  backend.reply = ({ op }) => {
    if (op === 'view.open') return 'hold';
    return op === 'file.reload' ? { file: session.files[1]?.info } : undefined;
  };
  session.activate(session.files[1] as never);
  await session.reload(session.files[1] as never);
  expect(backend.count('view.open')).toBe(2);
  backend.release();
  await isOpen(session);
  await settle();
  // The first file has view 1. Of the two new ones, only the later is used.
  expect(backend.requests('view.close').map(({ view }) => view)).toEqual([2]);
  expect(session.place?.windows?.view.id).toBe(3);
});

it('an error event becomes a notice', async () => {
  const { backend, notices } = await start();
  backend.push(failure('internal', 'The settings cannot be read.'));
  expect(notices).toEqual(['The settings cannot be read.']);
});

it('a fault of the page is logged, and not told to the user', async () => {
  const log = vi.spyOn(console, 'error').mockImplementation(() => {});
  const { session, backend, notices } = await start();
  const file = session.files[0] as never;
  const id = await recordAt(session, 0);
  const refuse = (code: 'bad_request' | 'internal') => {
    backend.reply = ({ op }) =>
      ['file.close', 'file.reload', 'record.get'].includes(op) ? failure(code, `It is ${code}.`) : undefined;
  };
  const act = async () => {
    await session.close(file);
    await session.reload(file);
    await session.copyValue(id, [], 'json');
  };
  refuse('bad_request');
  await act();
  backend.push(failure('bad_request'));
  expect(notices).toEqual([]);
  expect(log).toHaveBeenCalledTimes(4);
  log.mockRestore();
  refuse('internal');
  await act();
  expect(notices).toEqual(Array(3).fill('It is internal.'));
  expect(session.files).toHaveLength(4);
});

it('a failed window becomes a notice', async () => {
  const { session, backend, notices } = await start();
  const id = await recordAt(session, 0.5);
  const windows = session.place?.windows;
  for (const code of ['read_failed', 'internal', 'bad_request'] as const) {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    backend.reply = ({ op }) => (op === 'view.window' ? failure(code, `It is ${code}.`) : undefined);
    windows?.seek({ fraction: 0.1 }, 1, () => {});
    await until(() => !windows?.seeking);
    log.mockRestore();
  }
  backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
  windows?.seek({ fraction: 0.1 }, 1, () => {});
  backend.lose();
  expect(notices).toEqual(['It is read_failed.', 'It is internal.']);
  expect(session.place?.windows?.record(id)).not.toBeNull();
});

it('a better profile is fetched again', async () => {
  const profile: ProfileGetAnswer = { fields: [], suggestions: [], sampled: 5, whole: false };
  const { session, backend } = await start({}, (made) => {
    made.reply = ({ op }) => (op === 'profile.get' ? profile : undefined);
  });
  await until(() => session.place?.profile !== null);
  expect(session.place?.profile).toMatchObject({ sampled: 5 });
  const count = backend.count('profile.get');
  backend.push({ ev: 'profile.ready', file: 1, container: [] });
  expect(backend.count('profile.get')).toBe(count + 1);
  backend.push({ ev: 'profile.ready', file: 2, container: [] });
  backend.push({ ev: 'profile.ready', file: 1, container: ['5'] });
  expect(backend.count('profile.get')).toBe(count + 1);
});

it('the focus is told to the server', async () => {
  const { session, backend } = await start();
  const focus = () => {
    document.dispatchEvent(new Event('visibilitychange'));
    window.dispatchEvent(new Event('focus'));
  };
  const view = session.place?.windows?.view.id;
  focus();
  expect(backend.requests('view.hint')).toMatchObject([{ view, focus: true }]);

  const none = await start({ samples: [] });
  focus();
  expect(none.backend.count('view.hint')).toBe(0);
});

it('a lost connection keeps the places', async () => {
  const { session, client, backend } = await start({ samples: [orders] });
  await zoomIntoOrders(session);
  const place = session.place as Place;
  const old = place.windows;
  place.anchor = { id: '77', line: 1, px: 2 };
  place.folds.setOpen('77', [], true);
  const connection = vi.fn();
  session.on('connection', connection);
  backend.sent.length = 0;
  backend.lose();
  expect(client.state).toBe('reconnecting');
  await until(() => client.state === 'open');
  await isOpen(session);
  expect(connection).toHaveBeenCalledTimes(2);
  expect(place.windows).not.toBe(old);
  expect(backend.requests('view.open')).toMatchObject([{ container: place.path }]);
  expect(session.place).toBe(place);
  expect(place.anchor).toEqual({ id: '77', line: 1, px: 2 });
  expect(place.folds.isOpen('77', [])).toBe(true);
  session.up();
  await isOpen(session);
  expect(backend.count('view.open')).toBe(2);
  expect(session.notice).toBeNull();
});

describe('settings are stored', () => {
  it('and told to the server', async () => {
    const { session, backend, notices } = await start(); // it has no handler for them
    const look = vi.fn();
    session.on('look', look);
    session.toggleLook('wrap');
    session.setTheme('light');
    session.foldAll(true, Number.POSITIVE_INFINITY);
    session.foldAll(false);
    expect(backend.requests('prefs.set')).toMatchObject([
      { key: 'wrap', value: true },
      { key: 'theme', value: 'light' },
      { key: 'depth', value: null },
    ]);
    expect(look).toHaveBeenCalledTimes(4);
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(session.place?.folds).toMatchObject({ expanded: false, depth: Number.POSITIVE_INFINITY });
    await settle();
    expect(notices).toEqual([]);
  });

  it('the view of the filter too', async () => {
    const { session, backend } = await start();
    const look = vi.fn();
    session.on('look', look);
    expect(session.filterView).toBe('tree');
    session.setFilterView('tree');
    session.setFilterView('code');
    expect(session.filterView).toBe('code');
    expect(look).toHaveBeenCalledTimes(1);
    expect(backend.requests('prefs.set')).toMatchObject([{ key: 'filterView', value: 'code' }]);
  });

  it('and read at the start', async () => {
    const prefs: Prefs = {
      theme: 'light',
      wrap: true,
      colours: false,
      depth: null,
      stripFolded: false,
      filterView: 'code',
      history: [],
      queries: [],
    };
    const { session } = await start({}, (backend) => {
      backend.reply = ({ op }) => (op === 'prefs.get' ? prefs : undefined);
    });
    expect([session.look, session.theme]).toEqual([{ wrap: true, colours: false }, 'light']);
    expect(session.place?.folds.depth).toBe(Number.POSITIVE_INFINITY);
    expect(session.filterView).toBe('code');
  });
});

it('a jump that waits for the index can be stopped', async () => {
  const { session, backend } = await start({ indexing: { steps: 2, every: 150 } });
  session.goTo({ number: 900_000 });
  expect(session.going).toEqual({ number: 900_000 });
  await settle();
  session.stopGoing();
  expect(session.going).toBeNull();
  expect(backend.sent.at(-1)?.op).toBe('cancel');
  session.goTo({ fraction: 0.5 });
  expect(session.going).toBeNull();

  session.goTo({ number: 900_000 });
  await until(() => session.active?.indexed === 1);
  await until(() => session.going === null);
  expect(session.place?.windows?.view.records).toBe(1_000_000);
});

describe('copying', () => {
  /** What the clipboard holds, and how it was written. */
  function clipboard(options: { takesPromise?: boolean; refuses?: boolean } = {}) {
    const { takesPromise = true, refuses = false } = options;
    const state = { text: null as string | null, calls: [] as string[] };
    vi.stubGlobal(
      'ClipboardItem',
      class {
        readonly data: Record<string, Promise<Blob>>;
        constructor(data: Record<string, Promise<Blob>>) {
          if (!takesPromise) throw new TypeError('not a Blob');
          this.data = data;
        }
      },
    );
    const refuse = () => {
      if (refuses) throw new DOMException('no', 'NotAllowedError');
    };
    vi.stubGlobal('navigator', {
      clipboard: {
        write: async ([item]: { data: Record<string, Promise<Blob>> }[]) => {
          state.calls.push('write');
          refuse();
          state.text = (await (await item?.data['text/plain'])?.text()) ?? null;
        },
        writeText: async (text: string) => {
          state.calls.push('writeText');
          refuse();
          state.text = text;
        },
      },
    });
    return state;
  }

  const RECORDS = ['{"s": "a\\"b",  "o": {"x":  1.50}, "n": 1}', '{"s": "cut'];
  const sample: SampleFile = {
    dir: '/',
    name: 'copy.jsonl',
    kind: 'jsonl',
    sizeLabel: '',
    content: {
      count: 2,
      recordBytes: (RECORDS.join('').length + 3) / 2,
      make: (index) =>
        index === 0
          ? { text: RECORDS[0] ?? '', valid: true }
          : { text: RECORDS[1] ?? '', valid: false, reason: 'the value is not complete' },
    },
  };
  async function copying() {
    const started = await start({ samples: [sample] });
    const root = started.backend.server.file(1).root;
    return { ...started, first: root.record(0).id, broken: root.record(1).id, inFile: root.record(0).text };
  }

  it('the copied text is that of the file', async () => {
    const { session, backend, first, inFile } = await copying();
    const state = clipboard();
    await session.copyValue(first, [], 'json');
    expect(state.text).toBe(inFile);
    expect(session.notice).toBe(statusBar.copied);
    await session.copyValue(first, ['s'], 'json');
    expect(state.text).toBe('"a\\"b"');
    expect(backend.requests('record.get')).toMatchObject([{ full: true }, { full: true, path: ['s'] }]);
  });

  it('a value is copied without its quotes', async () => {
    const { session, first, broken } = await copying();
    const state = clipboard();
    await session.copyValue(first, ['s'], 'value');
    expect(state.text).toBe('a"b');
    await session.copyValue(first, ['o'], 'value');
    expect(state.text).toBe('{"x":  1.50}');
    await session.copyValue(broken, [], 'value');
    expect(state.text).toBe(RECORDS[1]);
  });

  it('a fetched text is written inside the click', async () => {
    const { session, backend, first } = await copying();
    backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    const state = clipboard();
    const copied = session.copyValue(first, ['s'], 'value');
    expect(state).toEqual({ text: null, calls: ['write'] });
    backend.release();
    await copied;
    expect(state.text).toBe('a"b');

    backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    const older = clipboard({ takesPromise: false });
    const again = session.copyValue(first, ['s'], 'value');
    await settle();
    expect(older.calls).toEqual([]);
    backend.release();
    await again;
    expect(older).toEqual({ text: 'a"b', calls: ['writeText'] });
    expect(session.notice).toBe(statusBar.copied);
  });

  it('copying can fail', async () => {
    const { session, backend, first, notices } = await copying();
    const refused = 'This has 17 MiB. At most 16 MiB can be copied.';
    backend.reply = ({ op }) => (op === 'record.get' ? failure('too_large', refused) : undefined);
    clipboard();
    await session.copyValue(first, [], 'json');
    backend.reply = () => undefined;
    clipboard({ refuses: true });
    await session.copyValue(first, [], 'json');
    await session.copyText('x');
    vi.stubGlobal('navigator', {}); // a page that is not on localhost has no clipboard
    await session.copyText('x');
    const byBrowser = recordTexts.copyRefused;
    expect(notices).toEqual([refused, byBrowser, byBrowser, byBrowser]);
  });

  it('a copy tells why there is none', async () => {
    const { session, notices } = await copying();
    const state = clipboard();
    let give = (_text: string) => {};
    const copied = session.copyText(new Promise((resolve) => (give = resolve)));
    // Inside the click, although the text is still to come.
    expect(state).toEqual({ text: null, calls: ['write'] });
    give('a == 1');
    await copied;
    expect(state.text).toBe('a == 1');
    const tooLong = 'These stages are too long for one filter';
    const byBrowser = recordTexts.copyRefused;
    for (const takesPromise of [true, false]) {
      clipboard({ takesPromise });
      await session.copyText(Promise.reject(new RequestError('filter', told(tooLong))));
      clipboard({ takesPromise, refuses: true });
      await session.copyText(Promise.resolve('x'));
    }
    expect(notices).toEqual([statusBar.copied, tooLong, byBrowser, tooLong, byBrowser]);
  });
});

describe('exports with queries', () => {
  const QUERY = '$.map(r => r.a)';
  const WRITTEN = { records: 2, skipped: 0, failed: 0, download: 'x' };
  const never = new AbortController().signal;
  const without = ({ id: _, op: __, ...fields }: RequestMessage) => fields;

  /** Each request to do with queries is answered by hand. */
  async function page(answers: Record<string, object | 'hold'> = {}) {
    const all: Record<string, object | 'hold'> = { export: WRITTEN, 'prefs.set': {}, ...answers };
    const shown = await start({ samples: [LATE] }, (backend) => {
      backend.reply = ({ op }) => all[op];
    });
    const { backend, session } = shown;
    const view = session.place?.windows?.view.id;
    const used = () => backend.requests('prefs.set').map(({ id: _, op: __, ...change }) => change);
    return { ...shown, answers: all, view, used };
  }

  it('an export sends its settings', async () => {
    const { session, backend, view } = await page();
    const settings: ExportSettings[] = [
      { format: 'jsonl' },
      { format: 'json', query: QUERY },
      { format: 'jsonl', query: QUERY, missing: 'omit' },
      { format: 'csv', query: QUERY, missing: { value: '1.0' }, guard: false, excel: true },
    ];
    for (const one of settings) await session.exportMatches(one, never);
    await session.exportMatches({ format: 'tsv', path: '/tmp/a.tsv', overwrite: true }, never);
    await session.exportMatches({ format: 'csv', guard: true, excel: false }, never);
    expect(backend.requests('export').map(without)).toEqual([
      ...settings.map((one) => ({ view, ...one })),
      { view, format: 'tsv', path: '/tmp/a.tsv', overwrite: true },
      { view, format: 'csv' },
    ]);
  });

  it('a query that was used goes into the history', async () => {
    const { session, backend, answers, used, notices } = await page();
    const told = vi.fn();
    session.on('history', told);
    await session.exportMatches({ format: 'jsonl', query: QUERY }, never);
    await settle();
    expect(used()).toEqual([{ key: 'queryUse', value: QUERY }]);
    expect(told).toHaveBeenCalledOnce();

    answers.export = failure('query');
    const refused = session.exportMatches({ format: 'jsonl', query: '$.map(r => x)' }, never);
    await expect(refused).rejects.toMatchObject({ code: 'query' });
    answers.export = 'hold';
    const stop = new AbortController();
    const stopped = session.exportMatches({ format: 'jsonl', query: '$.map(r => r.b)' }, stop.signal);
    stop.abort();
    expect(backend.requests('cancel')).toHaveLength(1);
    const { id: re } = backend.requests('export').at(-1) as RequestMessage;
    backend.push({ ...failure('cancelled'), re });
    await expect(stopped).rejects.toMatchObject({ code: 'cancelled' });
    // What the reference calls no query.
    answers.export = WRITTEN;
    await session.exportMatches({ format: 'jsonl' }, never);
    for (const none of [
      '',
      ' \n\t',
      '$',
      ' $ ',
      '// all of them\n$ /* as they are */',
      '/* $.map(r => r) */',
    ]) {
      await session.exportMatches({ format: 'jsonl', query: none }, never);
      expect(session.place?.query, none).toBeNull();
    }
    await settle();
    expect(used()).toHaveLength(1);
    expect(notices).toEqual([]);
    await session.exportMatches({ format: 'jsonl', query: `// $\n${QUERY}` }, never);
    expect(session.place?.query).toBe(`// $\n${QUERY}`);
  });

  it('an export whose place is gone leaves no query', async () => {
    const { session, backend, used } = await page({ export: 'hold' });
    const place = session.place;
    const exported = session.exportMatches({ format: 'jsonl', query: QUERY }, never);
    await session.close(session.active as NonNullable<typeof session.active>);
    expect(session.place).toBeNull();
    backend.push({ re: backend.requests('export')[0]?.id, ...WRITTEN });
    expect(await exported).toMatchObject(WRITTEN);
    await settle();
    expect(place?.query).toBeNull();
    expect(used()).toEqual([]);
  });

  it('a newer preview stops the older one', async () => {
    const { session, backend, answers, view } = await page({ 'export.preview': 'hold' });
    const older = session.previewExport({ format: 'jsonl', query: '$.map(r => r)' });
    const newer = session.previewExport({
      ...{ format: 'csv', query: QUERY, missing: { value: 'null' }, guard: true, excel: true },
    });
    expect(await older).toBeNull();
    const [first, second] = backend.requests('export.preview');
    expect(backend.requests('cancel').map(({ target }) => target)).toEqual([first?.id]);
    // The mark for Excel is no part of a preview.
    expect(without(second as RequestMessage)).toEqual({
      ...{ view, format: 'csv', query: QUERY, missing: { value: 'null' } },
    });
    const answer = { text: 'a\r\n', outputs: 0, looked: 0, skipped: 0, failed: 0, end: 'all' };
    backend.push({ re: first?.id, ...answer, text: 'old' });
    backend.push({ re: second?.id, ...answer });
    expect(await newer).toMatchObject(answer);

    // One that has its answer is not stopped.
    answers['export.preview'] = failure('query');
    await expect(session.previewExport({ format: 'jsonl', query: '$.x' })).rejects.toBeInstanceOf(
      RequestError,
    );
    expect(backend.count('cancel')).toBe(1);
    const failed = session.previewExport({ format: 'jsonl', guard: false });
    await expect(failed).rejects.toMatchObject({ code: 'query' });
    expect(without(backend.requests('export.preview').at(-1) as RequestMessage)).toEqual({
      ...{ view, format: 'jsonl', guard: false },
    });
    await session.close(session.active as NonNullable<typeof session.active>);
    await expect(session.previewExport({ format: 'jsonl' })).rejects.toMatchObject({ code: 'not_open' });
  });

  it('the analysis of a query is not that of the filter', async () => {
    const empty = { tokens: [], error: null, completions: [] };
    const { session, backend, answers } = await page({ analyze: 'hold', 'query.analyze': 'hold' });
    const filter = session.analyze('n', 1);
    const older = session.analyzeQuery('$', 1, 'jsonl');
    const newer = session.analyzeQuery('$.', 2, 'csv');
    backend.push({ re: backend.requests('analyze')[0]?.id, ...empty });
    expect(await filter).toMatchObject(empty);
    const [first, second] = backend.requests('query.analyze');
    const place = { file: session.active?.info.id, container: [] };
    expect(without(second as RequestMessage)).toEqual({ ...place, text: '$.', cursor: 2, format: 'csv' });
    for (const { id: re } of [first, second] as RequestMessage[]) {
      backend.push({ re, ...empty, whole: false, columns: [String(re)] });
    }
    expect(await older).toBeNull();
    expect(await newer).toMatchObject({ columns: [String(second?.id)] });
    answers['query.analyze'] = failure('internal');
    expect(await session.analyzeQuery('$', 1, 'jsonl')).toBeNull();
    expect(session.notice).toBeNull();
  });

  it('the queries are asked for each time', async () => {
    const { session, answers, used, notices } = await page();
    const queries: HistoryEntry[] = [{ text: QUERY, starred: true }];
    const prefs = { theme: null, wrap: false, colours: true, depth: 2, stripFolded: false };
    answers['prefs.get'] = { ...prefs, history: [{ text: 'n > 1', starred: false }], queries };
    expect(await session.queries()).toEqual(queries);
    answers['prefs.get'] = failure('internal');
    expect(await session.queries()).toEqual(queries); // what is known
    expect(await session.history()).toEqual([{ text: 'n > 1', starred: false }]);

    const told = vi.fn();
    session.on('history', told);
    await session.starQuery(QUERY, false);
    await session.clearQueries();
    expect(used()).toEqual([
      { key: 'queryStar', value: { text: QUERY, starred: false } },
      { key: 'queryClear', value: {} },
    ]);
    expect(told).toHaveBeenCalledTimes(2);
    answers['prefs.set'] = failure('query', 'The query history is full.');
    await session.starQuery(QUERY, true);
    expect(notices).toEqual(['The query history is full.']);
  });

  it('a full history of queries is told once', async () => {
    const FULL = 'The query history is full. Remove a starred query first.';
    const { session, answers, notices } = await page({ 'prefs.set': failure('query', FULL) });
    for (const query of [QUERY, '$.map(r => r.b)']) {
      expect(await session.exportMatches({ format: 'jsonl', query }, never)).toMatchObject(WRITTEN);
      await settle();
    }
    expect(notices).toEqual([FULL]);
    // That of the filters is another one.
    answers['prefs.set'] = failure('filter', 'The filter history is full.');
    await session.setFilter('level == "error"');
    await settle();
    expect(notices).toEqual([FULL, 'The filter history is full.']);
    answers['prefs.set'] = {};
    await session.clearQueries();
    answers['prefs.set'] = failure('query', FULL);
    await session.exportMatches({ format: 'jsonl', query: QUERY }, never);
    await settle();
    expect(notices).toHaveLength(3);
    // Any other failure is no news for the user.
    answers['prefs.set'] = {};
    await session.clearQueries();
    answers['prefs.set'] = failure('internal');
    await session.exportMatches({ format: 'jsonl', query: QUERY }, never);
    await settle();
    expect(notices).toHaveLength(3);
  });
});

it('the page starts on the demo server', async () => {
  endTimers();
  // happy-dom does not lay out the page, and without a height there is no room for rows.
  const height = vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(440);
  const session = startApp(document.body, new TestBackend(new DemoServer()));
  clients.push(session.client);
  const rows = document.getElementById('viewport')?.getElementsByClassName('row');
  await until(() => (rows?.length ?? 0) > 10, 'the rows');
  expect(rows?.[0]?.querySelector('.code')?.textContent).toMatch(/^\{"/);
  height.mockRestore();
});
