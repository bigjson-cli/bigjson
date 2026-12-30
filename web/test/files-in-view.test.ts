// @vitest-environment happy-dom
// One search, one filter and one choice for all files in view: the page on the demo server, with
// the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { type Chosen, toggle, viewAll, viewOnly } from '../src/chosen.ts';
import type { SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import type { FileTab, TabFile } from '../src/files.ts';
import type { SessionView } from '../src/protocol/index.ts';
import { Session } from '../src/session.ts';
import { specOf } from '../src/wanted.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, type Shown, showView } from './view.ts';

const shownViews: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** `count` lines with the numbers from 0 in `n`. */
const lines = (name: string, count: number): SampleFile => ({
  ...fileOf(Array.from({ length: count }, (_, n) => JSON.stringify({ n, name, list: [n, n + 1] }))),
  name,
});
const SAMPLES = [lines('a.jsonl', 30), lines('b.jsonl', 20), lines('c.jsonl', 10)];

async function show(options: DemoOptions = {}, prepare?: (backend: TestBackend) => void) {
  const shown = await showView({ samples: SAMPLES, ...options }, {}, prepare);
  shownViews.push(shown);
  const { session, backend } = shown;
  await settle();
  backend.sent.length = 0;
  const file = (index: number) => session.files[index] as FileTab;
  return {
    ...shown,
    file,
    /** Shows a file and waits for its records. */
    go: async (index: number) => {
      session.activate(file(index));
      await settle();
    },
    /** What the views were asked for: the file, and what narrows it. */
    asked: () =>
      backend.requests('view.open').map(({ file: id, spec }) => {
        const { text = '', within = [] } = (spec ?? {}) as { text?: string; within?: { text: string }[] };
        return [id, text, ...within.map((one) => one.text)];
      }),
    history: async () => (await session.history()).map(({ text }) => text),
    counted: () => until(() => session.place?.count?.done === true, 'the end of the count'),
  };
}

describe('search and filter stay', () => {
  it('in another file, also in one that was shown before', async () => {
    const { session, go, asked, file, counted } = await show();
    await go(1);
    await go(0);
    await session.setFilter('n >= 5');
    await session.setSearch('jsonl', { isNow: true });
    await go(1);
    await counted();
    expect(session.place).toMatchObject({
      ...{ search: 'jsonl', draft: 'n >= 5', isDraft: false, refused: null },
      filter: { text: 'n >= 5', search: 'jsonl' },
      count: { matched: 15 },
    });
    await go(2);
    expect(asked().slice(1)).toEqual([
      [1, 'n >= 5'],
      [1, 'n >= 5', 'jsonl'],
      [2, 'n >= 5', 'jsonl'],
      [3, 'n >= 5', 'jsonl'],
    ]);
    // Back to a file whose view is still right: nothing is asked for.
    await go(1);
    expect(asked()).toHaveLength(5);
    expect(file(0).place.filter?.text).toBe('n >= 5');
  });

  it('and leave every file when they are removed', async () => {
    const { session, go, asked } = await show();
    await session.setFilter('n >= 5');
    await go(1);
    await session.setFilter('');
    await go(0);
    expect(session.place).toMatchObject({ filter: null, draft: '', isDraft: false });
    expect(asked().at(-1)).toEqual([1, '']);
  });

  it('the view of another file goes when its filter is old', async () => {
    const { session, go, file, backend } = await show();
    await go(1);
    const old = file(0).place.windows?.view.id;
    await session.setFilter('n >= 5');
    expect(file(0).place.windows).toBeNull();
    expect(backend.requests('view.close').map(({ view }) => view)).toContain(old);
  });

  it('a filter on its way goes along to the next file', async () => {
    const { session, go, backend, history, counted } = await show();
    await go(1);
    await go(0);
    backend.sent.length = 0;
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('n >= 5');
    const notice = vi.fn();
    session.on('notice', notice);
    session.activate(session.files[1] as FileTab);
    backend.release();
    expect(await applied).toBe(true);
    await counted();
    expect(session.place).toMatchObject({ filter: { text: 'n >= 5' }, count: { matched: 15 } });
    expect(await history()).toEqual(['n >= 5']);
    expect(notice).not.toHaveBeenCalled();
  });

  it('a refused one says so in the next file', async () => {
    const { session, go, backend, history } = await show();
    await go(1);
    await go(0);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('n >=');
    session.activate(session.files[1] as FileTab);
    backend.release();
    expect(await applied).toBe(false);
    await settle();
    expect(session.place).toMatchObject({ draft: 'n >=', filter: null, isDraft: true });
    expect(session.place?.refused?.message).toMatch(/Expected a value/);
    expect(session.place?.windows).not.toBeNull();
    await go(0);
    expect(session.place?.refused?.message).toMatch(/Expected a value/);
    expect(await history()).toEqual([]);
  });

  it('a search that waits for a key goes along, too', async () => {
    const { session, go, asked, file } = await show();
    await go(1);
    await go(0);
    const applied = session.setSearch('jsonl');
    session.activate(file(1));
    expect(await applied).toBe(true);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: { text: '', search: 'jsonl' } });
    await settle();
    // Nothing is left that waits.
    await new Promise((resolve) => setTimeout(resolve, 350));
    expect(asked().slice(1)).toEqual([[2, '', 'jsonl']]);
  });

  it('a newer filter in the next file is no loss of the one before', async () => {
    const { session, go, backend, history } = await show();
    await go(1);
    await go(0);
    const notice = vi.fn();
    session.on('notice', notice);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const first = session.setFilter('n >= 5');
    session.activate(session.files[1] as FileTab);
    const second = session.setFilter('n >= 7');
    backend.release();
    expect([await first, await second]).toEqual([false, true]);
    expect(session.place?.filter?.text).toBe('n >= 7');
    expect(await history()).toEqual(['n >= 7']);
    expect(notice).not.toHaveBeenCalled();
  });

  it('the draft of the popup is the same one, with its unfinished row', async () => {
    const { session, go } = await show();
    const draft = session.draftOf(session.place as never);
    await draft.setTree({
      ...{ not: false, join: 'and' },
      nodes: [{ not: false, field: 'n', op: '==', right: [], rightIs: 'value' }],
    } as never);
    expect(draft.state.is).toBe('unfinished');
    await go(1);
    expect(session.draftOf(session.place as never)).toBe(draft);
    expect(draft.state.is).toBe('unfinished');
    // It asks for the file on the screen now.
    await draft.setText('n == 3');
    expect(draft.state.is).toBe('right');
  });

  it('a file with an open editor keeps a view, so that a save can tell where its record is', async () => {
    const { session, go, file, asked } = await show();
    const { place } = file(0) as TabFile;
    place.editor = { id: '0', isNew: false, text: '{}' } as never;
    await go(1);
    await session.setFilter('n >= 5');
    await settle();
    expect(place.windows).not.toBeNull();
    expect(asked().at(-1)).toEqual([1, 'n >= 5']);
  });
});

describe('a list inside a file', () => {
  it('has its own search and filter, and the files are back with theirs', async () => {
    const { session, go, asked } = await show();
    await session.setFilter('n >= 5');
    const id = '0';
    session.zoomTo([id, 'list']);
    await settle();
    expect(session.place).toMatchObject({ search: '', filter: null, draft: '' });
    expect(await session.setFilter('. >= 6')).toBe(true);
    await session.setSearch('6', { isNow: true });
    session.zoomTo([]);
    await settle();
    expect(session.place).toMatchObject({ search: '', filter: { text: 'n >= 5' }, draft: 'n >= 5' });
    await go(1);
    expect(asked().at(-1)).toEqual([2, 'n >= 5']);
    await go(0);
    session.zoomTo([id, 'list']);
    expect(session.place).toMatchObject({ search: '6', filter: { text: '. >= 6', search: '6' } });
  });
});

describe('files that are closed', () => {
  it('leave search and filter to the next one', async () => {
    const { session, file } = await show();
    await session.setFilter('n >= 5');
    await session.close(file(0));
    await settle();
    expect(session.place).toMatchObject({ filter: { text: 'n >= 5' } });
    expect(session.active?.info.name).toBe('b.jsonl');
  });

  it('leave a filter that is on its way to the next one', async () => {
    const { session, file, backend, history } = await show();
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('n >= 5');
    const closed = session.close(file(0));
    await settle();
    backend.release();
    await closed;
    expect(await applied).toBe(true);
    expect(session.place).toMatchObject({ filter: { text: 'n >= 5' }, isDraft: false });
    expect(await history()).toEqual(['n >= 5']);
  });

  it('with the last one they end', async () => {
    const { session } = await show();
    await session.setFilter('n >= 5');
    session.draftFilter('n >= 5 and');
    await session.closeAll(session.files);
    await session.openFiles(['/c.jsonl']);
    await settle();
    expect(session.place).toMatchObject({ filter: null, draft: '', search: '', filterDraft: null });
  });
});

const ids = (session: Session) => session.chosen.files;

describe('the choice', () => {
  it('begins with one file, and shows the one that was clicked last of those in view', async () => {
    const { session, file } = await show();
    expect([ids(session), session.inView]).toEqual([[1], [file(0)]]);
    session.choose(toggle(session.chosen, 2, session.listed) as Chosen);
    expect([ids(session), session.active]).toEqual([[1, 2], file(1)]);
    session.choose(toggle(session.chosen, 3, session.listed) as Chosen);
    session.choose(toggle(session.chosen, 3, session.listed) as Chosen);
    // The last one is not in view any more: the one before stays, or the first.
    expect([ids(session), session.active]).toEqual([[1, 2], file(0)]);
    session.choose(viewAll(session.chosen, session.listed));
    expect([ids(session), session.active]).toEqual([[1, 2, 3], file(2)]);
  });

  it('tells of a new one once, and shows nothing anew when the file is the same', async () => {
    const { session, view } = await show();
    const files = vi.fn();
    session.on('files', files);
    const shows = vi.spyOn(view, 'show');
    session.choose(viewAll(session.chosen, session.listed));
    expect([files.mock.calls.length, shows.mock.calls.length]).toEqual([1, 0]);
  });

  it('a file that is opened is in view alone, and the click on it leads back', async () => {
    const { session } = await show({ samples: [...SAMPLES, lines('d.jsonl', 3)] }, (backend) => {
      backend.reply = () => undefined;
    });
    await session.close(session.files[3] as FileTab);
    session.choose(viewAll(session.chosen, session.listed));
    await session.openFiles(['/d.jsonl']);
    expect(session.chosen.files).toEqual([session.active?.info.id]);
    session.choose(viewOnly(session.chosen, session.active?.info.id ?? 0));
    expect(ids(session)).toEqual([1, 2, 3]);
  });

  it('a file that is closed leaves the others in view', async () => {
    const { session, file } = await show();
    session.choose(viewAll(session.chosen, session.listed));
    await session.close(file(0));
    expect(ids(session)).toEqual([2, 3]);
    expect(session.active?.info.id).toBe(2);
    await session.closeAll([file(0)]);
    expect([ids(session), session.active?.info.id]).toEqual([[3], 3]);
    await session.closeAll(session.files);
    expect([ids(session), session.active]).toEqual([[], null]);
  });

  it('with the one in view the next one comes', async () => {
    const { session, file, go } = await show();
    await go(1);
    await session.close(file(1));
    expect([ids(session), session.active?.info.id]).toEqual([[3], 3]);
  });

  it('several files closed at once: what stays in view stays', async () => {
    const { session, file } = await show();
    session.choose({ files: [1, 3], before: null, last: 1 });
    await session.closeAll([file(0), file(1)]);
    expect([ids(session), session.active?.info.id]).toEqual([[3], 3]);
  });

  it('a list inside a file leaves that file alone in view, and the files come back', async () => {
    const { session, file } = await show();
    session.choose(viewAll(session.chosen, session.listed));
    session.zoomTo(['0', 'list']);
    expect(ids(session)).toEqual([1]);
    session.zoomTo(['0']);
    expect(ids(session)).toEqual([1]);
    session.zoomTo([]);
    expect(ids(session)).toEqual([1, 2, 3]);
    // Another choice meanwhile is the newer one.
    session.zoomTo(['0', 'list']);
    session.choose(viewOnly(session.chosen, 2));
    session.choose(viewOnly(session.chosen, 1));
    expect(session.place?.path).toEqual(['0', 'list']);
    session.zoomTo([]);
    expect(ids(session)).toEqual([1]);
    // Of several files whole ones are in view.
    session.zoomTo(['0', 'list']);
    session.choose(toggle(session.chosen, 2, session.listed) as Chosen);
    expect(file(0).place.path).toEqual([]);
    session.choose(viewOnly(session.chosen, 1));
    expect(session.place?.path).toEqual([]);
  });
});

describe('a session', () => {
  const place = (name: string, more: object = {}) => ({
    ...{ file: `/${name}`, container: [], fraction: 0 },
    ...more,
  });
  const open = (view: SessionView, more: DemoOptions = {}) =>
    show({
      sessions: [
        { name: 'work', state: 'open', files: ['/a.jsonl', '/b.jsonl', '/c.jsonl'], view },
        { name: 'other', files: ['/a.jsonl'] },
      ],
      ...more,
    });
  /** What the page has sent last. */
  const saved = ({ backend }: { backend: TestBackend }) => backend.requests('session.save').at(-1)?.view;
  const hide = () => {
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    document.dispatchEvent(new Event('visibilitychange'));
  };

  it('has the choice, the search and the filter, and the filter once more for an older bigjson', async () => {
    const shown = await open({ active: '/a.jsonl', places: [] });
    const { session, go } = shown;
    await go(1);
    await go(0);
    session.choose({ files: [1, 3], before: null, last: 1 });
    await session.setFilter('n >= 5');
    await session.setSearch('jsonl', { isNow: true });
    await settle();
    hide();
    await settle();
    const view = saved(shown);
    expect(view).toMatchObject({
      ...{ active: '/a.jsonl', chosen: ['/a.jsonl', '/c.jsonl'] },
      wanted: { search: 'jsonl', filter: 'n >= 5' },
    });
    expect(view?.places.map(({ file, filter, search }) => [file, filter, search])).toEqual([
      ['/a.jsonl', 'n >= 5', undefined],
      ['/b.jsonl', undefined, undefined],
    ]);
    // It comes back as it was.
    const again = await open(view as SessionView);
    expect(ids(again.session)).toEqual([1, 3]);
    expect(again.session.active?.info.name).toBe('a.jsonl');
    expect(again.session.place).toMatchObject({
      ...{ search: 'jsonl', draft: 'n >= 5', isDraft: false },
      filter: { text: 'n >= 5', search: 'jsonl' },
    });
    expect(await again.history()).toEqual([]);
  });

  it('says so too when nothing narrows and one file is in view', async () => {
    const shown = await open({ active: '/a.jsonl', places: [] });
    await shown.go(1);
    hide();
    await settle();
    expect(saved(shown)).toMatchObject({ active: '/b.jsonl', chosen: ['/b.jsonl'], wanted: {} });
  });

  it('of before: the filter of the shown file is that of the view, the others are in the history', async () => {
    const { session, asked, history, backend, go } = await open({
      active: '/b.jsonl',
      places: [
        place('b.jsonl', { filter: 'n > 1', search: 'json' }),
        place('a.jsonl', { filter: 'n > 2' }),
        place('c.jsonl', { filter: 'n > 1' }),
      ],
    });
    expect(ids(session)).toEqual([2]);
    expect(session.place).toMatchObject({ search: 'json', filter: { text: 'n > 1', search: 'json' } });
    expect(await history()).toEqual(['n > 2']);
    await go(0);
    expect(session.place?.filter?.text).toBe('n > 1');
    expect(asked().at(-1)).toEqual([1, 'n > 1', 'json']);
    // Once more it is there already, and stays where it is.
    expect(backend.requests('prefs.set')).toEqual([]);
  });

  it('a filter that is in the history already is not put there again', async () => {
    const view = { active: '/a.jsonl', places: [place('a.jsonl'), place('b.jsonl', { filter: 'n > 2' })] };
    const { session, backend } = await open(view);
    await session.setFilter('n > 3');
    await settle();
    const own = backend.server;
    const uses = () => backend.requests('prefs.set').length;
    const before = uses();
    expect(own.sessions.opened?.name).toBe('work');
    session.client.close();
    const again = new TestBackend(own);
    const next = new Session(testClient(again));
    await next.start();
    await settle();
    expect(again.requests('prefs.set')).toEqual([]);
    expect(uses()).toBe(before);
    expect((await next.history()).map(({ text }) => text)).toEqual(['n > 3', 'n > 2']);
    next.client.close();
  });

  it('changed by an older bigjson counts as one of before', async () => {
    const { session } = await open({
      ...{ active: '/a.jsonl', chosen: ['/a.jsonl', '/b.jsonl'], wanted: { filter: 'n > 1' } },
      places: [place('a.jsonl', { filter: 'n > 4' })],
    });
    expect(ids(session)).toEqual([1]);
    expect(session.place?.filter?.text).toBe('n > 4');
  });

  it('another one brings its own, and ends those of this one', async () => {
    const shown = await open({ active: '/a.jsonl', places: [place('a.jsonl', { filter: 'n > 4' })] });
    const { session, client } = shown;
    session.choose(viewAll(session.chosen, session.listed));
    session.draftFilter('n > 4 and');
    const { sessions } = await client.request('session.list', {});
    await session.openSession(sessions.find(({ name }) => name === 'other')?.id ?? '');
    await settle();
    expect([session.files.length, ids(session)]).toEqual([1, [session.active?.info.id]]);
    expect(session.place).toMatchObject({ filter: null, draft: '', search: '' });
  });

  it('that is made from the open files changes neither', async () => {
    const { session, backend } = await show({ sessions: [] });
    session.choose({ files: [1, 3], before: null, last: 1 });
    await session.setFilter('n > 4');
    await session.createSession('mine', 'current');
    await settle();
    expect([ids(session), session.place?.filter?.text]).toEqual([[1, 3], 'n > 4']);
    expect(saved({ backend })).toMatchObject({
      ...{ chosen: ['/a.jsonl', '/c.jsonl'], wanted: { filter: 'n > 4' } },
    });
  });

  it('a new choice alone is saved', async () => {
    const shown = await open({ active: '/a.jsonl', places: [] });
    shown.session.choose({ files: [1, 3], before: null, last: 1 });
    hide();
    await settle();
    expect(saved(shown)?.chosen).toEqual(['/a.jsonl', '/c.jsonl']);
  });
});

/** `BIGJSON_VIEW_RUNS=300` makes more runs, `BIGJSON_VIEW_SEED=7` others. */
const RUNS = Number(process.env.BIGJSON_VIEW_RUNS ?? 20);
it('random steps, with answers at any time, end with one search and one filter in every file', async () => {
  let seed = Number(process.env.BIGJSON_VIEW_SEED ?? 5);
  const random = (below: number) => {
    seed = (seed * 48_271) % 2_147_483_647;
    return seed % below;
  };
  for (let run = 0; run < RUNS; run++) {
    const steps: string[] = [];
    const { session, client, notices } = {
      notices: [] as unknown[],
      ...(await show({ delay: () => random(4) })),
    };
    session.on('notice', () => notices.push(session.notice));
    /** What each view was asked for. */
    const specs = new Map<number, string>();
    const openView = client.openView.bind(client);
    vi.spyOn(client, 'openView').mockImplementation(async (fields) => {
      const opened = await openView(fields);
      specs.set(opened.view.id, JSON.stringify([fields.file, fields.container, fields.spec]));
      return opened;
    });
    const ends: Promise<unknown>[] = [];
    /** The newest filter that can be applied, by what it was for: the files, or the list on the screen. */
    let wanted = '';
    for (let step = 0; step < 25; step++) {
      const file = session.files[random(Math.max(1, session.files.length))];
      if (!file) break;
      const what = random(9);
      const isWhole = session.place?.path.length === 0;
      steps.push(`${what} ${file.info.id}`);
      if (what === 0 || what === 1) {
        const text = ['', 'n > 1', 'n > 2', 'n >'][random(4)] as string;
        ends.push(session.setFilter(text));
        if (isWhole) wanted = text === 'n >' ? '?' : text;
      }
      if (what === 2)
        ends.push(session.setSearch(['', 'json', '1'][random(3)] as string, { isNow: random(2) === 0 }));
      if (what === 3 || what === 4) session.choose(viewOnly(session.chosen, file.info.id));
      if (what === 5) {
        const next = toggle(session.chosen, file.info.id, session.listed);
        if (next) session.choose(next);
      }
      if (what === 6) session.zoomTo(session.place?.path.length ? [] : ['0', 'list']);
      if (what === 7 && session.files.length > 1 && random(3) === 0) ends.push(session.close(file));
      if (what === 8) await new Promise((resolve) => setTimeout(resolve, random(5)));
    }
    await Promise.all(ends);
    session.zoomTo([]);
    await until(() => session.files.every(({ place }) => !(place as TabFile['place']).opening), 'the views');
    await settle();
    if (session.files.length === 0) {
      client.close();
      continue; // two were closed at once
    }
    const told = `run ${run}: ${steps.join(', ')}`;
    const { place } = session;
    expect(place?.windows, told).not.toBeNull();
    expect(session.inView, told).toContain(session.active);
    const { text = '', search } = place?.filter ?? {};
    expect(search ?? '', told).toBe(place?.search);
    if (wanted !== '?') expect(text, told).toBe(wanted);
    const spec = specOf({ search: search ?? '', filter: text, check: null });
    for (const file of session.files) {
      const root = file.places.find(({ path }) => path.length === 0);
      const view = root?.windows?.view.id;
      if (view === undefined || !specs.has(view)) continue;
      expect(specs.get(view), told).toBe(JSON.stringify([file.info.id, [], spec]));
    }
    client.close();
  }
}, 60_000);
