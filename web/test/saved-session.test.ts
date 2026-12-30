// @vitest-environment happy-dom
// The named session in the page: what it brings back, what is saved, and its actions.
// The page runs on the demo server, with the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, type DemoSession, Stepper } from '../src/demo/server.ts';
import type { FileTab, TabPlace } from '../src/files.ts';
import type { ContainerPath, SessionStage, SessionView, ViewSpec } from '../src/protocol/index.ts';
import { placesFor, viewOf } from '../src/savestate.ts';
import { Session } from '../src/session.ts';
import * as records from '../src/texts/records.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { noteChains } from './chains.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, type Shown, showView } from './view.ts';

/** Set by the two rounds below. */
let inTurns = false;
const shownViews: Shown[] = [];
const others: Session[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of [...shownViews.splice(0), ...others.splice(0)]) client.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const object = (n: number) => JSON.stringify({ n, odd: n % 2 === 1 });
/** `/numbers.jsonl`: a thousand lines with `n` from 0. */
const LINES: SampleFile = {
  ...fileOf(Array.from({ length: 1_000 }, (_, n) => object(n))),
  name: 'numbers.jsonl',
};
/** `/lists.json`: the lists `a` with 500 objects and `b`. */
const LISTS: SampleFile = {
  ...{ dir: '/', name: 'lists.json', kind: 'json', sizeLabel: '' },
  content: [
    { key: 'a', value: `[${Array.from({ length: 500 }, (_, n) => object(n)).join(', ')}]` },
    { key: 'b', value: '[5, 6]' },
  ],
};
const THIRD: SampleFile = { ...fileOf(['{"n": 1}', '{"n": 2}']), name: 'third.jsonl' };
const SAMPLES = [LINES, LISTS, THIRD];
const [NUMBERS, DOCUMENT, OTHER] = ['/numbers.jsonl', '/lists.json', '/third.jsonl'];

/** The path of the list `a`, and the id of a record in a container. */
const probe = new DemoServer({ samples: SAMPLES });
const listA: ContainerPath = [probe.rootOf(DOCUMENT)?.record(0).id ?? ''];
const idIn = (path: string, index: number, isList = false): string => {
  const root = probe.rootOf(path);
  return (isList ? root?.record(0).inside() : root)?.record(index).id ?? '';
};

/** The document is zoomed into `a`, with a filter, somewhere in the middle; the lines are at record 401. */
const VIEW: SessionView = {
  active: DOCUMENT,
  places: [
    { file: NUMBERS, container: [], anchor: { id: idIn(NUMBERS, 400), line: 0, px: 0 }, fraction: 0.4 },
    {
      ...{ file: DOCUMENT, container: listA, filter: 'n >= 100', fraction: 0.5 },
      anchor: { id: idIn(DOCUMENT, 250, true), line: 0, px: 4 },
    },
    { file: DOCUMENT, container: [], fraction: 0 },
  ],
};
const WORK: DemoSession = { name: 'work', files: [NUMBERS, DOCUMENT], view: VIEW };
const EMPTY: DemoSession = { name: 'empty', files: [OTHER] };

/** A page with a data view. `work` is open from the start, unless other sessions are given. */
async function show(options: DemoOptions = {}, prepare?: (backend: TestBackend) => void) {
  const sessions = [{ ...WORK, state: 'open' as const }, EMPTY];
  const shown = await showView({ samples: SAMPLES, sessions, ...options }, {}, (backend) => {
    backend.inTurns = inTurns;
    prepare?.(backend);
  });
  shownViews.push(shown);
  if (shown.session.place) await until(() => shown.rows().length > 0, 'the rows');
  await settle();
  const { session, backend } = shown;
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  return {
    ...shown,
    notices,
    idOf: async (name: string) =>
      (await session.client.request('session.list', {})).sessions.find((one) => one.name === name)?.id ?? '',
    file: (path: string) => session.files.find(({ info }) => info.path === path) as FileTab,
    opened: () => backend.requests('view.open').map(({ container, spec }) => [container, spec]),
  };
}

/** One more tab of the same server, without a data view. */
async function second({ backend }: { backend: TestBackend }) {
  const own = new TestBackend(backend.server);
  own.inTurns = inTurns;
  const session = new Session(testClient(own));
  others.push(session);
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  await session.start();
  await settle();
  own.sent.length = 0;
  return { session, backend: own, notices };
}

const active = (session: Session) => session.active?.info.path;
const paths = (session: Session) => session.files.map(({ info }) => info.path);

describe.each([
  ['the events in the turn of their answer', false],
  ['each message in a turn of its own', true],
])('%s', (_, isInTurns) => {
  beforeEach(() => {
    inTurns = isInTurns;
  });

  // ---------------------------------------------------------------- restoring

  it('a session comes back', async () => {
    const { session, backend, numbers, anchor, notices } = await show();
    expect(session.saved).toMatchObject({ name: 'work', missing: [] });
    expect(active(session)).toBe(DOCUMENT);
    expect(session.place).toMatchObject({
      path: listA,
      draft: 'n >= 100',
      isDraft: false,
      filter: { text: 'n >= 100', unindexed: [] },
    });
    expect(numbers()[0]).toBe('251');
    expect(anchor()).toEqual({ id: idIn(DOCUMENT, 250, true), line: 0, px: 4 });
    expect(backend.requests('view.open')).toHaveLength(1);
    expect(backend.requests('view.window')[0]).toMatchObject({ from: { id: idIn(DOCUMENT, 250, true) } });
    await until(() => session.place?.count?.done === true, 'the count');
    expect(session.place?.count?.matched).toBe(400);
    expect(notices).toEqual([]);
  });

  it('a place comes back with its stages', async () => {
    const at = (index: number) => ({ id: idIn(NUMBERS, index), line: 0, px: 0 });
    const stages: SessionStage[] = [
      { id: 1, name: 'odd ones', text: 'odd == true', anchor: at(301), fraction: 0.3 },
      { id: 3, parent: 1, text: 'n > 500', rest: true, anchor: at(401), fraction: 0.4 },
      { id: 4, parent: 3, text: 'n > 50', fraction: 0 },
    ];
    const place = { file: NUMBERS, container: [], anchor: at(401), fraction: 0.4, stages, stage: 3 };
    let specs: (ViewSpec | null)[] = [];
    const { session, numbers } = await show(
      { sessions: [{ ...WORK, view: { active: NUMBERS, places: [place] }, state: 'open' }] },
      (backend) => {
        specs = noteChains(backend);
      },
    );
    const within = [{ text: 'odd == true' }, { text: 'n > 500', rest: true }];
    expect(specs[0]).toEqual({ mode: 'filter', text: '', within });
    expect(numbers()[0]).toBe('402');
    expect(session.place).toMatchObject({
      ...{ stage: 3, draft: '', isDraft: false, filter: { text: '' }, count: { matched: 250 } },
      stages: [{ id: 1, name: 'odd ones', text: 'odd == true' }, { id: 3 }, { id: 4 }],
    });
    const { left } = session.place as TabPlace;
    expect([1, 3, 4].map((id) => left.get(id))).toEqual([
      { anchor: at(301), fraction: 0.3 },
      { anchor: at(401), fraction: 0.4 },
      { anchor: null, fraction: 0 },
    ]);
  });

  it('other files come back when they are activated', async () => {
    const shown = await show();
    const { session, backend, file, numbers } = shown;
    const lines = file(NUMBERS);
    expect(backend.requests('view.open').map((request) => request.file)).toEqual([file(DOCUMENT).info.id]);
    backend.sent.length = 0;
    session.activate(lines);
    await until(() => numbers()[0] === '401', 'the place');
    expect(backend.requests('view.window')[0]).toMatchObject({ from: { id: idIn(NUMBERS, 400) } });
    // The document itself was looked at too.
    expect(file(DOCUMENT).places.map(({ path }) => path)).toEqual([[], listA]);
  });

  it('a restored list has its name in the breadcrumb', async () => {
    const { session, backend } = await show();
    await until(() => session.place?.crumbs.at(-1)?.label === 'a', 'the name');
    expect(session.place?.crumbs.map(({ label }) => label)).toEqual(['lists.json', 'a']);
    expect(backend.requests('profile.get').map(({ container }) => container)).toEqual([listA, []]);
  });

  it('a record that is gone leads to its share', async () => {
    const { backend, numbers } = await show({}, (backend) => {
      backend.reply = (message) =>
        message.op === 'view.window' && 'id' in message.from && backend.count('view.window') === 1
          ? failure('bad_id')
          : undefined;
    });
    expect(backend.requests('view.window')[1]?.from).toEqual({ fraction: 0.5 });
    expect(Number(numbers()[0])).toBeGreaterThan(240);
    expect(Number(numbers()[0])).toBeLessThan(260);
  });

  it('a container that is gone leads to the file', async () => {
    const container = [...listA, 3, 'nothing'];
    const view = { active: DOCUMENT, places: [{ file: DOCUMENT, container, fraction: 0.5 }] };
    const { session } = await show({ sessions: [{ ...WORK, view, state: 'open' }] });
    await until(() => Boolean(session.place?.windows), 'the view');
    expect(session.place?.path).toEqual([...listA, 3]);
    expect(session.notice).toBe(records.partGone);
  });

  it('a filter that does not compile becomes a draft', async () => {
    const places = [{ file: NUMBERS, container: [], filter: 'n ==', fraction: 0 }];
    const { session, numbers, opened } = await show({
      sessions: [{ ...WORK, view: { active: NUMBERS, places }, state: 'open' }],
    });
    await until(() => numbers()[0] === '1', 'all records');
    expect(session.place).toMatchObject({
      ...{ filter: null, draft: 'n ==', isDraft: true },
      refused: { message: 'Expected a value after "=="', start: 4, end: 4 },
    });
    expect(opened()).toEqual([
      [[], { mode: 'filter', text: 'n ==' }],
      [[], null],
    ]);
  });

  it('another tab that did not ask is told', async () => {
    const shown = await show({ sessions: [WORK, EMPTY] });
    const tab = await second(shown);
    const told = vi.fn();
    tab.session.on('session', told);
    await shown.session.openSession(await shown.idOf('work'));
    await until(() => tab.session.place?.filter?.text === 'n >= 100', 'the place');
    expect(told).toHaveBeenCalledOnce();
    expect(tab.notices).toEqual([statusBar.sessionElsewhere('work')]);
    expect(shown.notices).toEqual([]);
    expect(tab.session.saved?.name).toBe('work');
    expect([active(tab.session), tab.session.place?.path]).toEqual([DOCUMENT, listA]);

    // A new name is no other session.
    await shown.session.client.request('session.rename', { session: await shown.idOf('work'), name: 'job' });
    await until(() => tab.session.saved?.name === 'job', 'the name');
    expect(tab.notices).toHaveLength(1);

    await shown.session.openSession(null);
    await until(() => tab.session.saved === null, 'the end');
    expect([paths(tab.session), tab.session.place]).toEqual([[], null]);
    expect(tab.notices).toHaveLength(1);
  });

  it('a lost connection keeps the place', async () => {
    const { session, backend, numbers, notices } = await show();
    session.goTo({ number: 400 });
    await until(() => numbers()[0] === '400', 'the jump');
    await session.setFilter('n >= 200');
    backend.sent.length = 0;
    backend.lose();
    await until(() => session.client.state === 'open' && backend.count('view.open') > 0, 'the connection');
    await settle();
    expect(session.place).toMatchObject({ path: listA, filter: { text: 'n >= 200' } });
    expect(numbers()[0]).toBe('400');
    expect(backend.count('view.open')).toBe(1);
    expect(session.saved?.name).toBe('work');
    expect(notices).toEqual([]);
  });

  it('a session that was opened while the connection was lost is there afterwards', async () => {
    const shown = await show();
    const { session, backend, notices } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('empty');
    backend.lose();
    await tab.session.openSession(id);
    await until(() => session.saved?.name === 'empty', 'the other session');
    await until(() => Boolean(session.place?.windows), 'the view');
    expect(active(session)).toBe(OTHER);
    expect(notices).toEqual([statusBar.sessionElsewhere('empty')]);
  });

  it('nothing is opened twice', async () => {
    const shown = await show({ sessions: [WORK, EMPTY] });
    const { session, backend, numbers } = shown;
    const id = await shown.idOf('work');
    backend.sent.length = 0;
    await session.openSession(id);
    expect(session.saved?.name).toBe('work'); // the state is whole
    expect(active(session)).toBe(DOCUMENT);
    await until(() => numbers()[0] === '251', 'the place');
    await settle();
    const isHere = (id: number) => session.files.some(({ info }) => info.id === id);
    const opened = backend.requests('view.open').filter(({ file }) => isHere(file));
    expect(opened.map(({ container, spec }) => [container, spec])).toEqual([
      [listA, { mode: 'filter', text: 'n >= 100' }],
    ]);
  });

  it('a session that is made from open files moves nothing', async () => {
    const shown = await show({ sessions: [WORK] });
    const tab = await second(shown);
    const { session, backend } = shown;
    await session.setFilter('n >= 10');
    await settle();
    backend.sent.length = 0;
    const place = session.place;
    const elsewhere = tab.session.place;
    await session.createSession('mine', 'current');
    await until(() => tab.session.saved?.name === 'mine', 'the other tab');
    await settle();
    expect(session.saved).toMatchObject({ name: 'mine' });
    expect([session.place, tab.session.place]).toEqual([place, elsewhere]);
    expect(session.place?.filter?.text).toBe('n >= 10');
    expect(backend.count('view.open') + tab.backend.count('view.open')).toBe(0);
    expect(tab.notices).toEqual([statusBar.sessionElsewhere('mine')]);

    await session.createSession('blank', 'none');
    expect([paths(session), session.saved?.name]).toEqual([[], 'blank']);
  });

  it('a new name moves nothing', async () => {
    const shown = await show();
    const { session, numbers, idOf } = shown;
    const tab = await second(shown);
    const place = session.place;
    // The other tab has shown something else last, and the event tells of that.
    const places = [{ file: DOCUMENT, container: [], filter: 'b exists', fraction: 0 }];
    await tab.session.client.request('session.save', { view: { active: NUMBERS, places } });
    const id = await idOf('work');
    await tab.session.renameSession(id, 'job');
    await until(() => session.saved?.name === 'job', 'the name');
    await settle();
    expect(session.saved?.view.active).toBe(NUMBERS);
    expect(session.place).toBe(place);
    expect(session.place).toMatchObject({ path: listA, filter: { text: 'n >= 100' } });
    expect(numbers()[0]).toBe('251');
  });

  it('the active file may be missing', async () => {
    const { session } = await show({
      sessions: [
        {
          ...WORK,
          files: ['/gone.jsonl', NUMBERS, DOCUMENT],
          view: { ...VIEW, active: '/gone.jsonl' },
          state: 'open',
        },
      ],
    });
    expect(session.saved?.missing.map(({ path }) => path)).toEqual(['/gone.jsonl']);
    expect(active(session)).toBe(NUMBERS);
    expect(session.place?.anchor?.id).toBe(idIn(NUMBERS, 400));
  });

  it('a file that was mended comes back to its place', async () => {
    const sessions: DemoSession[] = [{ ...WORK, held: [DOCUMENT], state: 'open' }];
    const { session, backend, file, place } = await show({ sessions });
    expect(active(session)).toBe(NUMBERS);
    const before = place();
    backend.sent.length = 0;
    await session.mendFiles([DOCUMENT], 'open');
    expect(backend.requests('session.mend')).toEqual([
      expect.objectContaining({ files: [DOCUMENT], how: 'open' }),
    ]);
    expect(session.saved?.missing).toEqual([]);
    expect(session.place).toBe(before);
    expect(file(DOCUMENT).place).toMatchObject({ path: listA, filter: { text: 'n >= 100' } });
    expect(backend.count('view.open')).toBe(0);
  });

  it('a refused switch leaves everything', async () => {
    const shown = await show({ sessions: [WORK, { ...EMPTY, state: 'elsewhere' }], exporting: true });
    const { session } = shown;
    const [before, place] = [paths(session), session.place];
    await expect(session.openSession(await shown.idOf('empty'))).rejects.toMatchObject({
      code: 'session_busy',
    });
    await expect(session.openSession(await shown.idOf('work'))).rejects.toMatchObject({ code: 'busy' });
    expect([paths(session), session.place, session.saved]).toEqual([before, place, null]);
    // Nothing is held back any more: when the file is closed, the next one is shown.
    await session.close(session.active as FileTab);
    expect(active(session)).toBe(DOCUMENT);
    await session.openSession(await shown.idOf('work'), true);
    expect(session.saved?.name).toBe('work');
  });

  it('a file that is opened again starts anew', async () => {
    const { session, file, numbers } = await show();
    await session.close(file(NUMBERS));
    await session.openFiles([NUMBERS]);
    await until(() => numbers()[0] === '1', 'the start');
    await session.client.request('session.rename', { session: session.saved?.id ?? '', name: 'job' });
    await settle();
    expect(session.place).toMatchObject({ filter: null, path: [] });
    expect(numbers()[0]).toBe('1');
  });

  // ------------------------------------------------------------------- saving

  /** What was sent to the session, with the time of each. The clock is that of the test. */
  async function clock(backend: TestBackend) {
    const realTurn = setTimeout;
    vi.useFakeTimers();
    // A frame may wait for a timer from before. A turn of the wheel would join it, and this
    // clock would never draw it.
    for (let turn = 0; turn < 5; turn++) await new Promise((resolve) => realTurn(resolve));
    await vi.advanceTimersByTimeAsync(1);
    const sent: { at: number; view: SessionView }[] = [];
    const start = Date.now();
    const before = backend.reply;
    backend.reply = (message) => {
      if (message.op === 'session.save') sent.push({ at: Date.now() - start, view: message.view });
      return before(message);
    };
    return { sent, now: () => Date.now() - start, pass: (ms: number) => vi.advanceTimersByTimeAsync(ms) };
  }

  const hide = (state: 'hidden' | 'visible') => {
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue(state);
    document.dispatchEvent(new Event('visibilitychange'));
  };

  async function scroll(shown: Shown, pass: (ms: number) => Promise<unknown>): Promise<void> {
    // For 20 seconds.
    for (let step = 0; step < 200; step++) {
      shown.wheel(25);
      await pass(100);
    }
  }

  it('scrolling sends little', async () => {
    const shown = await show();
    const { sent, pass, now } = await clock(shown.backend);
    await scroll(shown, pass);
    const end = now();
    expect(sent.length).toBeGreaterThanOrEqual(3); // a crash loses 5 seconds at most
    await pass(20_000);
    expect(sent.length).toBeLessThanOrEqual(5);
    expect(sent.at(-1)?.at).toBeGreaterThanOrEqual(end);
    for (const [index, { at }] of sent.entries()) {
      expect(at - (sent[index - 1]?.at ?? Number.NEGATIVE_INFINITY)).toBeGreaterThanOrEqual(5_000);
    }
    expect(sent.at(-1)?.view.active).toBe(DOCUMENT);
    expect(sent.at(-1)?.view.places.find(({ container }) => container.length > 0)).toMatchObject({
      ...{ container: listA, filter: 'n >= 100', anchor: shown.anchor() },
    });
    // The other file was not looked at since. Its place is still told.
    expect(sent.at(-1)?.view.places).toContainEqual(VIEW.places[0]);
  });

  it('the place is told again after a save, also when no id has changed', async () => {
    const shown = await show();
    const { sent, pass } = await clock(shown.backend);
    shown.wheel(25);
    await pass(20_000);
    expect(sent).toHaveLength(1);
    const { active } = shown.session;
    const anchors = (active?.places ?? []).flatMap(({ path: container, windows, anchor }) => {
      if (!windows || !anchor) return [];
      return [{ view: windows.view.id, container, anchor: anchor.id, ids: { [anchor.id]: anchor.id } }];
    });
    expect(anchors).not.toEqual([]);
    shown.backend.push({
      ...{ ev: 'save.progress', file: active?.info.id, written: 1, total: 1, done: true, anchors },
    });
    await pass(20_000);
    expect(sent).toHaveLength(2);
    const anchorOf = (at: number) => sent[at]?.view.places.map(({ anchor }) => anchor);
    expect(anchorOf(1)).toEqual(anchorOf(0));
  });

  it('a single change is sent after two seconds', async () => {
    const shown = await show();
    const { sent, pass } = await clock(shown.backend);
    shown.wheel(100);
    await pass(1_900);
    expect(sent).toEqual([]);
    await pass(300);
    expect(sent).toHaveLength(1);
    await pass(500);
    shown.wheel(100); // so soon after a message, the next one waits
    await pass(4_000);
    expect(sent).toHaveLength(1);
    await pass(20_000);
    expect(sent).toHaveLength(2);
    expect((sent[1]?.at ?? 0) - (sent[0]?.at ?? 0)).toBeGreaterThanOrEqual(5_000);
  });

  it('new stages are sent at once', async () => {
    const shown = await show();
    const { session } = shown;
    await until(() => session.place?.count?.done === true, 'the count');
    const { sent, pass } = await clock(shown.backend);
    const texts = () =>
      sent
        .at(-1)
        ?.view.places.find(({ stages }) => stages)
        ?.stages?.map(({ text }) => text);
    const next = session.stages.next();
    await pass(20);
    await next;
    expect(sent).toHaveLength(1);
    expect(texts()).toEqual(['n >= 100']);
    // So soon after it the next one waits, but not as long as a place.
    const rest = session.stages.showRest(1);
    await pass(500);
    await rest;
    expect(sent).toHaveLength(1);
    await pass(600);
    expect(sent).toHaveLength(2);
    expect(texts()).toHaveLength(2);
    // And then a place is a place again.
    shown.wheel(20);
    await pass(4_500);
    expect(sent.length).toBeLessThanOrEqual(2);
  });

  it('to go to a list with other stages is no new stage', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const { sent, pass } = await clock(backend);
    const made = session.stages.next();
    await pass(1_500);
    await made;
    expect(sent.at(-1)?.view.places.flatMap(({ stages = [] }) => stages)).toHaveLength(1);
    const before = sent.length;
    session.up();
    await pass(3_000);
    expect(session.place?.path).toEqual([]);
    expect(sent).toHaveLength(before);
    await pass(5_000);
    expect(sent).toHaveLength(before + 1);
  });

  it('without a session nothing is sent', async () => {
    const shown = await show({ sessions: [WORK] });
    const { sent, pass } = await clock(shown.backend);
    await scroll(shown, pass);
    hide('hidden');
    await pass(20_000);
    expect(shown.anchor().id).not.toBe(idIn(NUMBERS, 0));
    expect(sent).toEqual([]);
  });

  it('a hidden page sends at once', async () => {
    const shown = await show();
    const { sent, pass } = await clock(shown.backend);
    hide('hidden'); // nothing has changed
    await pass(0);
    expect(sent).toEqual([]);
    hide('visible');
    shown.wheel(100);
    await pass(50);
    hide('hidden');
    await pass(0);
    expect(sent).toHaveLength(1);
    await pass(20_000);
    expect(sent).toHaveLength(1);
  });

  it('a restored place is not sent back', async () => {
    const shown = await show({ sessions: [WORK, EMPTY] });
    const id = await shown.idOf('work');
    const { sent, pass } = await clock(shown.backend);
    shown.wheel(100);
    await pass(20);
    const opened = shown.session.openSession(id);
    await pass(20_000);
    await opened;
    expect(shown.session.place?.filter?.text).toBe('n >= 100');
    expect(sent).toEqual([]);
  });

  it('a new session gets the view at once', async () => {
    const shown = await show({ sessions: [WORK] });
    const { session, backend, file, numbers } = shown;
    const tab = await second(shown);
    await session.setFilter('n >= 10');
    await until(() => numbers()[0] === '11', 'the filter');
    session.activate(file(DOCUMENT));
    await until(() => Boolean(session.place?.anchor), 'the document');
    session.zoomTo(listA);
    await until(() => Boolean(session.place?.windows), 'the list');
    session.goTo({ number: 300 });
    await until(() => numbers()[0] === '300', 'the jump');
    await settle();
    backend.sent.length = 0;
    await session.createSession('mine', 'current');
    await settle();
    expect(backend.requests('session.save').map(({ view }) => view)).toEqual([
      {
        active: DOCUMENT,
        places: [
          {
            ...{ file: NUMBERS, container: [], filter: 'n >= 10', fraction: expect.any(Number) },
            anchor: { id: idIn(NUMBERS, 10), line: 0, px: 0 },
          },
          {
            ...{ file: DOCUMENT, container: listA, fraction: expect.any(Number) },
            anchor: { id: idIn(DOCUMENT, 299, true), line: 0, px: 0 },
          },
          { file: DOCUMENT, container: [], anchor: expect.anything(), fraction: expect.any(Number) },
        ],
      },
    ]);
    expect(backend.server.sessions.opened?.view.active).toBe(DOCUMENT);
    expect(tab.backend.count('session.save')).toBe(0);
  });

  it('the files that have changed are known', async () => {
    const work: DemoSession = { ...WORK, changed: [DOCUMENT], state: 'open' };
    const { session, backend } = await show({ sessions: [work, EMPTY] });
    expect(session.saved?.changed).toEqual([DOCUMENT]);
    const told = vi.fn();
    session.on('session', told);
    backend.push({ ev: 'session.updated', session: { ...session.saved, changed: [NUMBERS] } });
    await until(() => told.mock.calls.length > 0, 'the event');
    expect(session.saved?.changed).toEqual([NUMBERS]);
    await session.createSession('mine', 'current');
    expect(session.saved?.changed).toBeUndefined();
  });

  it('a place keeps its search', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const [work, empty] = [await shown.idOf('work'), await shown.idOf('empty')];
    expect(await session.setSearch('odd', { isNow: true })).toBe(true);
    await session.openSession(empty);
    const saved = backend
      .requests('session.save')
      .at(-1)
      ?.view.places.find(({ search }) => search);
    expect(saved).toMatchObject({ file: DOCUMENT, filter: 'n >= 100', search: 'odd' });
    backend.sent.length = 0;
    await session.openSession(work);
    await until(() => Boolean(session.place?.windows), 'the view');
    expect(session.place).toMatchObject({ search: 'odd', filter: { text: 'n >= 100', search: 'odd' } });
    expect(shown.opened()).toEqual([
      [listA, { mode: 'filter', text: 'n >= 100', within: [{ text: 'odd', search: true }] }],
    ]);
  });

  it('a place keeps its query', async () => {
    const shown = await show({}, (backend) => {
      backend.reply = ({ op }) =>
        op === 'export' ? { records: 1, skipped: 0, failed: 0, download: 'x' } : undefined;
    });
    const { session, backend, file } = shown;
    const { signal } = new AbortController();
    const { sent, pass } = await clock(backend);
    // What was only typed stays in the tab.
    session.draftQuery('$.map(r => r.n');
    await pass(20_000);
    expect(session.place).toMatchObject({ queryDraft: '$.map(r => r.n', query: null });
    expect(sent.flatMap(({ view }) => view.places).filter((place) => 'query' in place)).toEqual([]);
    sent.length = 0;

    const query = '$.map(r => r.n)';
    session.draftQuery(query);
    const exported = session.exportMatches({ format: 'jsonl', query }, signal);
    await pass(100);
    await exported;
    await pass(20_000);
    expect(sent).toHaveLength(1);
    const inList = (places: SessionView['places']) => places.filter(({ query }) => query !== undefined);
    expect(inList(sent[0]?.view.places ?? [])).toMatchObject([{ file: DOCUMENT, container: listA, query }]);

    session.zoomTo([]);
    await pass(100);
    expect(session.place).toMatchObject({ path: [], queryDraft: '', query: null });
    session.draftQuery('$.map(r => r)');
    session.zoomTo(listA);
    await pass(100);
    expect(session.place).toMatchObject({ queryDraft: query, query });
    const view = viewOf(session.files, file(DOCUMENT));
    expect(inList(placesFor(view, DOCUMENT))).toMatchObject([{ container: listA, query }]);

    // The next export went without one, and the session forgets it.
    await pass(20_000);
    sent.length = 0;
    const again = session.exportMatches({ format: 'jsonl' }, signal);
    await pass(100);
    await again;
    expect(session.place).toMatchObject({ queryDraft: query, query: null });
    await pass(20_000);
    expect(sent).toHaveLength(1);
    expect(inList(sent[0]?.view.places ?? [])).toEqual([]);
  });

  it('queries follow the session', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const id = await shown.idOf('empty');
    let prefs: object = failure('internal');
    backend.reply = ({ op }) => (op === 'prefs.get' ? prefs : undefined);
    const answer = (text: string) => ({ history: [], queries: [{ text, starred: false }] });
    prefs = answer('$.map(r => r.work)');
    expect(await session.queries()).toMatchObject([{ text: '$.map(r => r.work)' }]);
    prefs = failure('internal');
    const told = vi.fn();
    session.on('history', told);
    await session.openSession(id);
    expect(told).toHaveBeenCalled();
    expect(await session.queries()).toEqual([]); // not those of the session before
    prefs = answer('$.map(r => r.empty)');
    expect(await session.queries()).toMatchObject([{ text: '$.map(r => r.empty)' }]);
  });

  it('a query does not go into the history of another session', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const id = await shown.idOf('empty');
    backend.reply = ({ op }) => (op === 'export' ? 'hold' : undefined);
    const { signal } = new AbortController();
    const exported = session.exportMatches({ format: 'jsonl', query: '$.map(r => r.n)' }, signal);
    await session.openSession(id, true);
    expect(session.saved?.name).toBe('empty');
    const answer = { records: 1, skipped: 0, failed: 0, download: 'x' };
    backend.push({ re: backend.requests('export')[0]?.id, ...answer });
    expect(await exported).toMatchObject(answer);
    await settle();
    expect(backend.requests('prefs.set')).toEqual([]);
  });

  it('a view says of which session it is', async () => {
    const shown = await show({ sessions: [{ ...EMPTY, files: [NUMBERS], state: 'open' }, WORK] });
    const { session, backend } = shown;
    const tab = await second(shown);
    const [before, work] = [await shown.idOf('empty'), await shown.idOf('work')];
    // This tab does not hear of the switch by the other one, and shows its last view.
    backend.keepsBack = (message) => 'ev' in message;
    await tab.session.openSession(work);
    shown.wheel(100);
    await settle();
    hide('hidden');
    await until(() => backend.count('session.save') === 1, 'the view');
    await settle();
    expect(backend.requests('session.save')[0]?.session).toBe(before);
    expect(backend.server.sessions.opened?.view).toEqual(VIEW);
    backend.letIn();
    hide('visible');
    await until(() => session.saved?.id === work, 'the other session');
    await session.createSession('mine', 'current');
    expect(backend.requests('session.save').at(-1)?.session).toBe(session.saved?.id);
  });

  it('an old tab does not write', async () => {
    const shown = await show();
    const { session, backend } = shown;
    shown.wheel(100);
    await settle();
    const tab = await second(shown);
    const id = await shown.idOf('empty');
    const { sent, pass } = await clock(backend);
    hide('hidden');
    await pass(10);
    sent.length = 0; // that was the old session
    const opened = tab.session.openSession(id);
    await pass(20_000);
    await opened;
    hide('visible');
    await pass(20_000);
    hide('hidden');
    await pass(20_000);
    expect(session.saved?.name).toBe('empty');
    expect(sent).toEqual([]);
    hide('visible');
    void session.setFilter('n == 2');
    await pass(20_000);
    expect(sent.map(({ view }) => view.active)).toEqual([OTHER]);
  });

  it('what is on the screen is sent before a switch', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const id = await shown.idOf('empty');
    await session.setFilter('n >= 300');
    await settle();
    backend.sent.length = 0;
    await session.openSession(id);
    const ops = backend.sent.map(({ op }) => op).filter((op) => op.startsWith('session.'));
    expect(ops).toEqual(['session.save', 'session.open']);
    await session.openSession(await shown.idOf('work'));
    expect(session.place?.filter?.text).toBe('n >= 300');
  });

  it('what could not be sent is sent later', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const { sent, pass } = await clock(backend);
    shown.wheel(100);
    await pass(50);
    backend.lose();
    expect(session.client.state).toBe('reconnecting');
    await pass(20_000);
    expect(session.client.state).toBe('open');
    expect(sent).toHaveLength(1);

    // One that was on its way when the connection broke may not have arrived.
    const { reply } = backend;
    backend.reply = (message) => {
      reply(message);
      return message.op === 'session.save' && sent.length === 2 ? 'hold' : undefined;
    };
    shown.wheel(100);
    await pass(2_100);
    expect(sent).toHaveLength(2);
    backend.lose();
    await pass(20_000);
    expect(sent).toHaveLength(3);
    expect(sent[2]?.view).toEqual(sent[1]?.view);
  });

  it('a file that another tab closes is no doing of this one', async () => {
    const shown = await show();
    const { session, backend, file } = shown;
    const tab = await second(shown);
    const { sent, pass } = await clock(backend);
    shown.wheel(100);
    await pass(20_000);
    expect(sent).toHaveLength(1);
    const closed = tab.session.close(tab.session.files[1] as FileTab);
    await pass(20_000);
    await closed;
    expect(active(session)).toBe(NUMBERS); // the next one is shown
    expect(sent).toHaveLength(1);

    // The same, done here: that is told.
    const opened = session.openFiles([OTHER]);
    await pass(20_000);
    await opened;
    const count = sent.length;
    void session.close(file(OTHER));
    await pass(20_000);
    expect(sent).toHaveLength(count + 1);
    expect(sent.at(-1)?.view.active).toBe(NUMBERS);
  });

  it('a file that grows in a tab that nobody uses is nothing new', async () => {
    const shown = await show({ sessions: [{ ...WORK, view: { ...VIEW, active: NUMBERS }, state: 'open' }] });
    const { session, backend } = shown;
    const { sent, pass } = await clock(backend);
    shown.wheel(100);
    await pass(20_000);
    expect(sent).toHaveLength(1);
    const place = session.place;
    const before = place?.fraction;
    const size = (session.active?.info.size ?? 0) * 2;
    backend.push({
      ...{ ev: 'index.progress', file: session.active?.info.id, container: [] },
      ...{ bytes: size, records: 1_000, done: true, size },
    });
    await pass(20_000);
    expect(place?.fraction).not.toBe(before);
    expect(sent).toHaveLength(1);
  });

  // ------------------------------------------------------------------ actions

  /** All that a request has besides its number and its name. */
  const fieldsOf = (message: object) => {
    const { id: _, op: __, ...fields } = message as { id: number; op: string };
    return fields;
  };

  it('every action is one request', async () => {
    const { session, backend, file } = await show();
    const lists = file(DOCUMENT).info.id;
    const at = { file: lists, container: listA };
    const actions: [string, () => Promise<unknown>, object, object?, unknown?][] = [
      [
        'session.list',
        () => session.sessions(),
        {},
        { folder: '/s', sessions: [] },
        expect.objectContaining({ folder: '/s' }),
      ],
      ['session.rename', () => session.renameSession('a-1', 'b'), { session: 'a-1', name: 'b' }],
      [
        'session.duplicate',
        () => session.duplicateSession('a-1', 'b'),
        { session: 'a-1', name: 'b' },
        { id: 'b-2' },
        'b-2',
      ],
      ['session.delete', () => session.deleteSession('a-1'), { session: 'a-1' }],
      ['index.create', () => session.createIndex(['n', 'odd']), { ...at, fields: ['n', 'odd'] }],
      ['index.stop', () => session.stopIndexes(), at],
      ['index.delete', () => session.deleteIndex(['n']), { ...at, fields: ['n'] }],
      [
        'storage.get',
        () => session.storage(),
        {},
        { folder: '/s' },
        expect.objectContaining({ folder: '/s' }),
      ],
      ['storage.clear', () => session.clearStorage('unused'), { what: 'unused' }, { freed: 7 }, 7],
      ['index.rebuild', () => session.rebuildIndexes(), { file: lists }],
    ];
    for (const [op, run, fields, answer = {}, result] of actions) {
      const own = () => backend.sent.filter((message) => message.op === op);
      backend.sent.length = 0;
      backend.reply = (message) => (message.op === op ? answer : undefined);
      expect(await run(), op).toEqual(result);
      expect(own().map(fieldsOf), op).toEqual([fields]);
      backend.reply = (message) => (message.op === op ? failure('write_failed', 'No.') : undefined);
      await expect(run(), op).rejects.toMatchObject({ code: 'write_failed', message: 'No.' });
    }
    backend.reply = () => undefined;
    backend.sent.length = 0;
    await expect(session.mendFiles(['/x'], 'move', '/y')).rejects.toMatchObject({ code: 'not_found' });
    await expect(session.createSession('a/b', 'none', true)).rejects.toMatchObject({ code: 'bad_name' });
    await expect(session.openSession('gone-1', true)).rejects.toMatchObject({ code: 'not_found' });
    const ops = ['session.mend', 'session.create', 'session.open'];
    expect(backend.sent.filter(({ op }) => ops.includes(op)).map(fieldsOf)).toEqual([
      { files: ['/x'], how: 'move', path: '/y' },
      { name: 'a/b', files: 'none', force: true },
      { session: 'gone-1', force: true },
    ]);
    // The one that is open: there is nothing to do.
    await session.openSession(session.saved?.id ?? '');
    expect(backend.count('session.open')).toBe(1);
  });

  it('without a file there is no container to index', async () => {
    const { session } = await show({ sessions: [{ name: 'blank', files: [], state: 'open' }] });
    expect(session.indexes).toBeNull();
    for (const action of [
      () => session.createIndex(['n']),
      () => session.stopIndexes(),
      () => session.deleteIndex(['n']),
      () => session.rebuildIndexes(),
    ]) {
      await expect(action()).rejects.toMatchObject({ code: 'not_open' });
    }
  });

  it('the indexes are those of the container on the screen', async () => {
    const { session, backend, file } = await show({ indexableFrom: 100 });
    const told = vi.fn();
    session.on('indexes', told);
    await until(() => session.indexes !== null, 'the indexes');
    const at = { file: file(DOCUMENT).info.id, container: listA };
    expect(backend.requests('index.list').map(fieldsOf)).toEqual([at]);
    expect(session.indexes).toMatchObject({ ...at, fields: [], records: { state: 'ready' } });

    await session.createIndex(['n']);
    await until(() => session.indexes?.fields[0]?.state === 'ready', 'the index');
    expect(told).toHaveBeenCalled();
    await until(() => (session.files[1]?.info.indexes ?? 0) > 0, 'the size');

    // Another container is not on the screen.
    told.mockClear();
    const other = { ...session.indexes, container: [], fields: [] };
    backend.push({ ...other, ev: 'index.updated' });
    expect(told).not.toHaveBeenCalled();
    expect(session.indexes?.fields).toHaveLength(1);

    backend.reply = ({ op }) => (op === 'index.list' ? 'hold' : undefined);
    session.activate(file(NUMBERS));
    expect(session.indexes).toBeNull();
    expect(told).toHaveBeenCalled();
    backend.release();
    await until(() => session.indexes?.file === file(NUMBERS).info.id, 'the indexes of the other file');
    expect(session.indexes?.fields).toEqual([]);
    await session.deleteIndex(['n']); // nothing is there
  });

  it('the row of a file that is not on the screen hears of its indexes', async () => {
    const { session, backend, file } = await show({ indexableFrom: 100 });
    await until(() => session.indexes !== null, 'the indexes');
    session.activate(file(NUMBERS));
    await until(() => session.indexes?.file === file(NUMBERS).info.id, 'the indexes of the other file');
    const [indexes, index] = [vi.fn(), vi.fn()];
    session.on('indexes', indexes);
    session.on('index', index);
    const at = { file: file(DOCUMENT).info.id, container: listA };
    const field = { path: 'n', state: 'building', share: 0.4, bytes: 0, builtAt: null };
    backend.push({ ...session.indexes, ...at, fields: [field], ev: 'index.updated' });
    expect(index).toHaveBeenCalledTimes(1);
    expect(indexes).not.toHaveBeenCalled();
    expect(file(DOCUMENT).place.indexes?.fields).toEqual([field]);
  });

  it('a place whose view was dropped knows no indexes any more', async () => {
    const samples = Array.from({ length: 6 }, (_, n) => ({ ...THIRD, name: `f${n}.jsonl` }));
    const files = samples.map(({ dir, name }) => dir + name);
    const { session, backend, file } = await show({
      ...{ samples, indexableFrom: 1 },
      sessions: [{ name: 'many', files, state: 'open' }],
    });
    const [first, ...rest] = files.map(file);
    await until(() => session.indexes !== null, 'the indexes');
    // One whose answer comes only after its view was dropped.
    backend.reply = ({ op }) => (op === 'index.list' ? 'hold' : undefined);
    for (const next of rest) {
      session.activate(next);
      await until(() => Boolean(session.place?.windows), 'the view');
    }
    const [second] = rest;
    expect([first?.place.windows, second?.place.windows]).toEqual([null, null]);
    expect(first?.place.indexes).toBeNull();
    backend.release();
    await until(() => session.indexes !== null, 'the indexes of the last one');
    await settle();
    expect(second?.place.indexes).toBeNull();
  });

  it('the indexes are asked for again when the session is another one', async () => {
    const shown = await show({ sessions: [WORK], indexableFrom: 100 });
    const { session } = shown;
    const tab = await second(shown);
    expect(session.indexes?.refused).toBe('session');
    await until(() => tab.session.indexes !== null, 'the indexes of the other tab');
    await session.createSession('mine', 'current');
    for (const one of [session, tab.session]) {
      await until(() => one.indexes !== null && one.indexes.refused === undefined, 'the new answer');
    }
  });

  it('the records are ready at last', async () => {
    const step = new Stepper();
    const sessions = [{ ...WORK, view: { active: NUMBERS, places: [] }, state: 'open' as const }];
    const { session } = await show({ sessions, indexing: { steps: 1, step } });
    expect(session.indexes?.records.state).toBe('building');
    step.next();
    await until(() => session.indexes?.records.state === 'ready', 'the end');
  });

  it('rebuilding keeps the place', async () => {
    const { session, backend, numbers, anchor, notices } = await show({ indexableFrom: 100 });
    await session.createIndex(['n']);
    await until(() => session.indexes?.fields[0]?.state === 'ready', 'the index');
    const before = anchor();
    const { windows } = session.place ?? {};
    backend.sent.length = 0;
    await session.rebuildIndexes();
    await until(() => Boolean(session.place?.windows), 'the new view');
    await settle();
    expect(session.place?.windows).not.toBe(windows);
    expect(session.place).toMatchObject({ path: listA, filter: { text: 'n >= 100' }, anchor: before });
    expect(numbers()[0]).toBe('251');
    expect(backend.count('view.open')).toBe(1);
    expect(session.indexes?.fields.map(({ path }) => path)).toEqual(['n']);
    expect(notices).toEqual([]);
  });

  it('the applied filter names what could be indexed', async () => {
    const { session } = await show({ indexableFrom: 100 });
    expect(session.place?.filter?.unindexed).toEqual(['n']);
    await session.createIndex(['n']);
    await until(() => session.indexes?.fields[0]?.state === 'ready', 'the index');
    await session.setFilter('n > 5');
    expect(session.place?.filter?.unindexed).toEqual([]);
    await until(() => session.place?.count?.done === true, 'the count');
    expect(session.place?.count?.fromIndex).toBe(1);
  });

  it('the first file of an empty session is told', async () => {
    const { session, backend } = await show({ sessions: [{ name: 'blank', files: [], state: 'open' }] });
    const { sent, pass } = await clock(backend);
    const opened = session.openFiles([NUMBERS]);
    await pass(20_000);
    await opened;
    expect(sent.at(-1)?.view.active).toBe(NUMBERS);
  });

  // ------------------------------------------- what may come between two messages

  const LATER: DemoSession = { name: 'later', files: [NUMBERS, OTHER], view: { active: OTHER, places: [] } };
  const TWO: DemoSession = { ...WORK, name: 'two' };

  /** Settles the promise, or fails when it takes longer than any answer does. */
  async function ends(promise: Promise<unknown>, what: string): Promise<void> {
    let isDone = false;
    void promise.then(() => {
      isDone = true;
    });
    await until(() => isDone, what);
  }

  /** Nothing is held back in this tab any more, and it is told what others do. */
  async function goesOn(shown: Awaited<ReturnType<typeof show>>, tab: Awaited<ReturnType<typeof second>>) {
    const { session, notices } = shown;
    notices.length = 0;
    await tab.session.openSession(await shown.idOf('later'));
    await until(() => session.saved?.name === 'later', 'the switch of the other tab');
    expect(notices).toEqual([statusBar.sessionElsewhere('later')]);
    await until(() => active(session) === OTHER, 'the file of the other session');
    await session.close(session.active as FileTab);
    expect(active(session)).toBe(NUMBERS);
  }

  it('two tabs may open the same session, while the first one still saves', async () => {
    const shown = await show({ sessions: [{ ...EMPTY, files: [NUMBERS], state: 'open' }, TWO, LATER] });
    const { session, backend } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('two');
    await session.setFilter('n >= 10');
    backend.reply = ({ op }) => (op === 'session.save' ? 'hold' : undefined);
    const opened = session.openSession(id);
    await until(() => backend.count('session.save') > 0, 'the save');
    await tab.session.openSession(id);
    await until(() => session.saved?.name === 'two', 'the event');
    backend.release();
    await ends(opened, 'the end of the opening');
    expect(session.place?.filter?.text).toBe('n >= 100');
    await goesOn(shown, tab);
  });

  it('two tabs may open the same session, and the later one gets no event', async () => {
    const shown = await show({ sessions: [WORK, TWO, LATER] });
    const { session, backend } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('two');
    backend.reply = ({ op }) => (op === 'session.open' ? 'hold' : undefined);
    const opened = session.openSession(id);
    await tab.session.openSession(id);
    await until(() => session.saved?.name === 'two', 'the event');
    backend.release();
    await ends(opened, 'the end of the opening');
    await goesOn(shown, tab);
  });

  it('the switch of another tab is not taken for the own one', async () => {
    const shown = await show({ sessions: [{ ...EMPTY, state: 'open' }, TWO, { ...WORK, name: 'three' }] });
    const { session, backend, notices } = shown;
    const tab = await second(shown);
    const [two, three] = [await shown.idOf('two'), await shown.idOf('three')];
    backend.sent.length = 0;
    backend.reply = ({ op }) => (op === 'session.open' ? 'hold' : undefined);
    const opened = session.openSession(three);
    await tab.session.openSession(two);
    await until(() => session.saved?.name === 'two', 'the event of the other one');
    await settle();
    const ids = session.files.map(({ info }) => info.id);
    backend.release();
    await ends(opened, 'the end of the opening');
    expect(session.saved?.name).toBe('three');
    await until(() => session.place?.filter?.text === 'n >= 100', 'the place');
    await settle();
    expect(notices).toEqual([]);
    const here = session.files.map(({ info }) => info.id);
    expect(here.some((id) => ids.includes(id))).toBe(false);
    const views = backend.requests('view.open').filter(({ file }) => here.includes(file));
    expect(views.map(({ spec }) => spec)).toEqual([{ mode: 'filter', text: 'n >= 100' }]);
  });

  it('nothing is saved while the own switch runs', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const id = await shown.idOf('empty');
    const { sent, pass } = await clock(backend);
    const { reply } = backend;
    backend.reply = (message) => {
      reply(message);
      return message.op === 'session.open' ? 'hold' : undefined;
    };
    const opened = session.openSession(id);
    await pass(10);
    shown.wheel(100);
    await pass(10_000);
    hide('hidden');
    await pass(10);
    expect(sent).toEqual([]);
    backend.release();
    await pass(10_000);
    await opened;
    expect(session.saved?.name).toBe('empty');
    expect(sent).toEqual([]);
  });

  it('what was scrolled during a refused switch is saved after it', async () => {
    const shown = await show({ sessions: [{ ...WORK, state: 'open' }, EMPTY], exporting: true });
    const { session, backend } = shown;
    const id = await shown.idOf('empty');
    const { sent, pass } = await clock(backend);
    const { reply } = backend;
    backend.reply = (message) => {
      reply(message);
      return message.op === 'session.open' ? 'hold' : undefined;
    };
    const opened = session.openSession(id).catch(({ code }) => code);
    await pass(10);
    shown.wheel(100);
    await pass(6_000);
    expect(sent).toEqual([]);
    backend.release();
    await pass(6_000);
    expect(await opened).toBe('busy');
    expect(backend.count('session.save')).toBe(1);
  });

  it.each(['mendFiles', 'createSession'] as const)('a file that is opened during %s stays', async (name) => {
    // The session remembers a place of that file too, from before it was closed.
    const old = { file: OTHER, container: [], filter: 'n == 2', fraction: 0 };
    const view = { ...VIEW, places: [...VIEW.places, old] };
    const shown = await show({ sessions: [{ ...WORK, held: [DOCUMENT], view, state: 'open' }] });
    const { session, backend } = shown;
    const op = name === 'mendFiles' ? 'session.mend' : 'session.create';
    backend.reply = (message) => (message.op === op ? 'hold' : undefined);
    const running =
      name === 'mendFiles' ? session.mendFiles([DOCUMENT], 'open') : session.createSession('mine', 'current');
    await session.openFiles([OTHER]);
    expect(active(session)).toBe(OTHER);
    const { place } = session;
    backend.release();
    await ends(running, 'the end');
    await settle();
    expect(active(session)).toBe(OTHER);
    expect(session.place).toBe(place);
    expect(session.place?.filter).toBeNull();
  });

  it.each(['key', 'wheel'])('a %s during the own switch loses no place', async (gesture) => {
    const shown = await show({ sessions: [{ ...EMPTY, state: 'open' }, WORK] });
    const { session, backend, numbers } = shown;
    const id = await shown.idOf('work');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    const opened = session.openSession(id);
    await until(() => paths(session).includes(DOCUMENT), 'the files');
    if (gesture === 'key') shown.key('x');
    else shown.wheel(100);
    await settle();
    expect(session.place).toBeNull();
    backend.letIn();
    await ends(opened, 'the end');
    await until(() => numbers()[0] === '251', 'the place');
    expect(shown.file(NUMBERS).place.anchor?.id).toBe(idIn(NUMBERS, 400));
  });

  it.each(['key', 'wheel'])('a %s before the event loses no place in another tab', async (gesture) => {
    const shown = await show({ sessions: [{ ...EMPTY, state: 'open' }, WORK] });
    const { session, backend, numbers } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('work');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    await tab.session.openSession(id);
    await until(() => numbers()[0] === '1' && active(session) === NUMBERS, 'the first file');
    await settle();
    if (gesture === 'key') shown.key('x');
    else shown.wheel(300);
    await settle();
    if (gesture === 'wheel') expect(numbers()[0]).not.toBe('1');
    backend.letIn();
    await until(() => session.place?.filter?.text === 'n >= 100' && numbers()[0] === '251', 'the place');
    expect(shown.file(NUMBERS).place.anchor?.id).toBe(idIn(NUMBERS, 400));
    // What was lost on the way is not saved either.
    hide('hidden');
    await settle();
    expect(backend.count('session.save')).toBe(0);
  });

  it('a list of files between the two events takes no place away', async () => {
    const shown = await show({ sessions: [{ ...EMPTY, state: 'open' }, WORK] });
    const { session, backend } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('work');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    await tab.session.openSession(id);
    await until(() => active(session) === NUMBERS, 'the files');
    backend.push({ ev: 'files.updated', files: backend.server.files }); // a file has grown
    backend.letIn();
    await until(() => session.place?.filter?.text === 'n >= 100', 'the place');
    expect(active(session)).toBe(DOCUMENT);
  });

  it('a file that another tab has opened stays where it was scrolled to', async () => {
    const shown = await show({ sessions: [{ name: 'blank', files: [], state: 'open' }] });
    const { session, numbers } = shown;
    const tab = await second(shown);
    await tab.session.openFiles([NUMBERS]);
    await until(() => numbers()[0] === '1', 'the file');
    await settle();
    shown.wheel(440);
    await until(() => numbers()[0] === '21', 'the place');
    // The other tab tells another place, and then a session is made from this.
    const places = [{ file: NUMBERS, container: [], filter: 'n >= 100', fraction: 0 }];
    await tab.session.client.request('session.save', { view: { active: NUMBERS, places } });
    await tab.session.client.request('session.create', { name: 'mine', files: 'current' });
    await until(() => session.saved?.name === 'mine', 'the event');
    expect(session.saved?.view.places).toEqual(places);
    await settle();
    expect(session.place?.filter).toBeNull();
    expect(numbers()[0]).toBe('21');
  });

  it('a lost connection ends the waiting', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const id = await shown.idOf('empty');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    const opened = session.openSession(id);
    await until(() => active(session) === undefined, 'the new files');
    await settle();
    backend.lose();
    await ends(opened, 'the end');
    backend.keepsBack = () => false;
    await until(() => session.saved?.name === 'empty', 'the connection');
    expect(active(session)).toBe(OTHER);
    expect(shown.notices).toEqual([]); // it was asked for here
  });

  it('a file that is opened while a session is opened starts anew', async () => {
    const old = { file: OTHER, container: [], filter: 'n == 2', fraction: 0 };
    const view = { ...VIEW, places: [...VIEW.places, old] };
    const shown = await show({
      sessions: [
        { ...EMPTY, files: [], state: 'open' },
        { ...WORK, view },
      ],
    });
    const { session, backend, file } = shown;
    const id = await shown.idOf('work');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    const opened = session.openSession(id);
    await until(() => paths(session).includes(DOCUMENT), 'the files');
    await session.openFiles([OTHER]);
    backend.letIn();
    await ends(opened, 'the end');
    await settle();
    expect(active(session)).toBe(OTHER);
    expect(session.place?.filter).toBeNull();
    expect(file(DOCUMENT).place.filter?.text).toBe('n >= 100'); // the others are where they were
  });

  /** An empty session is open here. Another tab opens files in it, and tells a place of the first one. */
  async function openedElsewhere(files = [NUMBERS, OTHER]) {
    const shown = await show({ sessions: [{ name: 'blank', files: [], state: 'open' }, LATER] });
    const tab = await second(shown);
    await tab.session.openFiles(files);
    await until(() => shown.numbers()[0] === '1', 'the file');
    await settle();
    const tell = async () => {
      const places = [{ file: NUMBERS, container: [], filter: 'n >= 5', fraction: 0 }];
      await tab.session.client.request('session.save', { view: { active: OTHER, places } });
    };
    return { ...shown, tab, tell };
  }

  it('a session from files that another tab has opened keeps the filter of this one', async () => {
    const { session, backend, numbers, tell } = await openedElsewhere();
    await session.setFilter('n >= 77');
    await until(() => numbers()[0] === '78', 'the filter');
    await tell();
    session.draftFilter('typed');
    const { place } = session;
    backend.sent.length = 0;
    await session.createSession('mine', 'current');
    await settle();
    expect(session.place).toBe(place);
    expect(session.place).toMatchObject({ filter: { text: 'n >= 77' }, draft: 'typed' });
    expect(backend.count('view.open')).toBe(0);
    // What was not sent yet goes to the session of before, and then all of it to the new one.
    const saved = backend.requests('session.save').map(({ view }) => view);
    expect(saved.map(({ active }) => active)).toEqual([NUMBERS, NUMBERS]);
    expect(saved.map(({ places }) => places[0]?.filter)).toEqual(['n >= 77', 'n >= 77']);
  });

  it('a session from files that another tab has opened keeps what was only looked at', async () => {
    const { session, backend, tell } = await openedElsewhere();
    await tell();
    const { place } = session;
    backend.sent.length = 0;
    await session.createSession('mine', 'current');
    await settle();
    expect(session.place).toBe(place);
    expect(session.place?.filter).toBeNull();
    expect(backend.count('view.open')).toBe(0);
  });

  it('a file of another tab stays where it is when others were here before', async () => {
    const shown = await show({ sessions: [WORK] });
    const { session, file } = shown;
    const tab = await second(shown);
    await session.close(file(OTHER));
    await tab.session.openFiles([OTHER]);
    await until(() => paths(session).includes(OTHER), 'the file');
    const { place } = session;
    // It is made without a session in between, so the view of the event is told by hand.
    const places = [NUMBERS, OTHER].map((path) => ({
      ...{ file: path, container: [], filter: 'n == 2', fraction: 0 },
    }));
    const view = { active: OTHER, places };
    shown.backend.push({ ev: 'session.updated', session: { id: 'made-1', name: 'made', view, missing: [] } });
    expect(session.saved?.name).toBe('made');
    expect(session.place).toBe(place);
    expect(file(OTHER).place.filter).toBeNull();
  });

  it('a new name moves no file that another tab has opened', async () => {
    const { session, tab, tell } = await openedElsewhere();
    await tell();
    const { place } = session;
    await tab.session.renameSession(session.saved?.id ?? '', 'job');
    await until(() => session.saved?.name === 'job', 'the name');
    await settle();
    expect(session.saved?.view.places).toHaveLength(1);
    expect(session.place).toBe(place);
    expect(session.place?.filter).toBeNull();
  });

  it('a file that is chosen before the event stays on the screen', async () => {
    const all: DemoSession = { ...WORK, name: 'all', files: [NUMBERS, DOCUMENT, OTHER] };
    const shown = await show({ sessions: [{ ...EMPTY, state: 'open' }, all] });
    const { session, backend, file } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('all');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    await tab.session.openSession(id);
    await until(() => active(session) === NUMBERS && session.files.length === 3, 'the files');
    session.activate(file(OTHER));
    backend.letIn();
    await until(() => session.saved?.name === 'all', 'the event');
    await settle();
    expect(active(session)).toBe(OTHER);
    expect(file(DOCUMENT).place.filter?.text).toBe('n >= 100');
  });

  it('a file of another tab stays where it was scrolled to when the connection comes back', async () => {
    const { session, backend, numbers, wheel, tell } = await openedElsewhere([NUMBERS]);
    wheel(440);
    await until(() => numbers()[0] === '21', 'the place');
    await tell();
    backend.lose();
    await until(() => session.client.state === 'open', 'the connection');
    await settle();
    expect(session.saved?.view.places).toHaveLength(1);
    expect(session.place?.filter).toBeNull();
    expect(numbers()[0]).toBe('21');
  });

  it('the first drawing after a key is no move', async () => {
    const shown = await show({ sessions: [{ ...EMPTY, state: 'open' }, WORK] });
    const { session, backend, numbers } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('work');
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    await tab.session.openSession(id);
    await until(() => active(session) === NUMBERS, 'the files');
    shown.key('x');
    backend.release();
    await until(() => numbers()[0] === '1' && session.place?.anchor !== null, 'the rows');
    await settle();
    backend.push({ ev: 'files.updated', files: backend.server.files });
    backend.letIn();
    await until(() => session.saved?.name === 'work', 'the event');
    await settle();
    expect(shown.file(NUMBERS).place.anchor?.id).toBe(idIn(NUMBERS, 400));
  });

  it('what the old session does not know stays here when the event comes late', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const id = await shown.idOf('empty');
    const { sent, pass } = await clock(backend);
    backend.keepsBack = (message) => 'ev' in message && message.ev !== 'error';
    const opened = session.openSession(id);
    await pass(1_000);
    shown.wheel(100);
    await pass(20_000); // the waiting has ended
    await opened;
    hide('hidden');
    await pass(10);
    hide('visible');
    expect(sent).toEqual([]);
    backend.letIn();
    await pass(1_000);
    expect(session.saved?.name).toBe('empty');
    void session.setFilter('n == 2'); // from here on it is saved again
    await pass(20_000);
    expect(sent.map(({ view }) => view.active)).toEqual([OTHER]);
  });

  it('it is saved again when the connection came back and the switch did not happen', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const { sent, pass } = await clock(backend);
    const { reply } = backend;
    // The answer says one thing, and `hello` another.
    const answer = { session: { id: 'never-1', name: 'never', view: VIEW, missing: [] } };
    backend.reply = (message) => (message.op === 'session.open' ? answer : reply(message));
    const opened = session.openSession('never-1');
    await pass(100);
    backend.lose();
    await pass(5_000);
    await opened;
    expect(session.saved?.name).toBe('work');
    shown.wheel(100);
    await pass(20_000);
    expect(sent).toHaveLength(1);
  });

  it('a lost connection ends the waiting for mended files too', async () => {
    const { session, backend } = await show({
      sessions: [{ ...WORK, held: [DOCUMENT], state: 'open' }],
    });
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    const mended = session.mendFiles([DOCUMENT], 'open');
    await until(() => paths(session).includes(DOCUMENT), 'the files');
    await settle();
    backend.lose();
    await ends(mended, 'the end');
    await until(() => session.client.state === 'open', 'the connection');
    await settle();
    expect(session.saved?.missing).toEqual([]);
    const document = session.files.find(({ info }) => info.path === DOCUMENT);
    expect(document?.place.filter?.text).toBe('n >= 100');
  });

  it.each(['openSession', 'createSession', 'mendFiles'] as const)(
    '%s does not wait for ever',
    async (name) => {
      const shown = await show({ sessions: [{ ...WORK, held: [DOCUMENT], state: 'open' }, EMPTY] });
      const { session, backend } = shown;
      const id = await shown.idOf('empty');
      const { pass } = await clock(backend);
      backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
      let isDone = false;
      const running = {
        openSession: () => session.openSession(id),
        createSession: () => session.createSession('new', 'none'),
        mendFiles: () => session.mendFiles([DOCUMENT], 'open'),
      }[name]();
      void running.then(() => {
        isDone = true;
      });
      await pass(1_000);
      expect(isDone).toBe(false);
      await pass(10_000);
      expect(isDone).toBe(true);
    },
  );

  it('after a lost connection the files wait for their places', async () => {
    const shown = await show({ sessions: [{ ...EMPTY, state: 'open' }, WORK] });
    const { session, backend } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('work');
    backend.lose();
    await tab.session.openSession(id);
    backend.sent.length = 0;
    await until(() => session.place?.windows !== null && session.saved?.name === 'work', 'the session');
    await settle();
    expect(backend.requests('view.open').map(({ spec }) => spec)).toEqual([
      { mode: 'filter', text: 'n >= 100' },
    ]);
  });

  it('a session that was opened again while the connection was lost comes back', async () => {
    const shown = await show();
    const { session, backend, numbers } = shown;
    const tab = await second(shown);
    const [work, empty] = [await shown.idOf('work'), await shown.idOf('empty')];
    backend.lose();
    await tab.session.openSession(empty);
    await tab.session.openSession(work);
    await until(() => session.client.state === 'open', 'the connection');
    await until(() => numbers()[0] === '251', 'the place');
    expect(session.place?.filter?.text).toBe('n >= 100');
  });

  it('the indexes of the old session are not shown in the new one', async () => {
    const shown = await show({ sessions: [{ ...WORK, state: 'open' }], indexableFrom: 100 });
    const { session, backend } = shown;
    await until(() => session.indexes !== null, 'the indexes');
    backend.reply = ({ op }) => (op === 'index.list' ? 'hold' : undefined);
    await session.createSession('mine', 'current');
    expect(session.indexes).toBeNull();
    backend.release();
    await until(() => session.indexes !== null, 'the new ones');
  });

  it('what the old session does not know is not told to the new one', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('empty');
    const { sent, pass } = await clock(backend);
    shown.wheel(100);
    await pass(50);
    const opened = tab.session.openSession(id);
    await pass(20);
    await opened;
    expect(session.saved?.name).toBe('empty');
    await pass(20_000);
    expect(sent).toEqual([]);
  });

  it('a save that was lost is not repeated for another session', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const tab = await second(shown);
    const id = await shown.idOf('empty');
    backend.reply = ({ op }) => (op === 'session.save' ? 'hold' : undefined);
    await session.setFilter('n >= 200');
    hide('hidden');
    hide('visible');
    await until(() => backend.count('session.save') === 1, 'the save');
    await tab.session.openSession(id);
    await until(() => session.saved?.name === 'empty', 'the other session');
    backend.lose();
    await until(() => session.client.state === 'open', 'the connection');
    await settle();
    hide('hidden');
    await settle();
    expect(backend.count('session.save')).toBe(1);
  });

  it('the first view of a new session is sent again after a lost connection', async () => {
    const shown = await show({ sessions: [WORK] });
    const { session, backend, notices } = shown;
    await session.setFilter('n >= 10');
    const { sent, pass } = await clock(backend);
    const { reply } = backend;
    backend.reply = (message) => {
      reply(message);
      return message.op === 'session.save' && sent.length === 1 ? 'hold' : undefined;
    };
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    const made = session.createSession('mine', 'current');
    for (let turn = 0; sent.length === 0 && turn < 100; turn++) await pass(1);
    expect(sent).toHaveLength(1);
    backend.lose();
    backend.keepsBack = () => false;
    await pass(20_000);
    await made;
    expect(sent).toHaveLength(2);
    expect(sent[1]?.view.places[0]?.filter).toBe('n >= 10');
    expect(backend.server.sessions.opened?.view.places[0]?.filter).toBe('n >= 10');
    expect(notices).toEqual([]);
  });
});
