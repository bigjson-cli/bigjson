// @vitest-environment happy-dom
// One search, one filter and one choice for all files in view: the page on the demo server, with
// the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { type Chosen, type Listed, toggle, viewAll, viewOnly, viewRange } from '../src/chosen.ts';
import type { SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import type { FileTab, TabFile } from '../src/files.ts';
import type { OpenFile, SessionView } from '../src/protocol/index.ts';
import { SEARCH_MAX } from '../src/scope.ts';
import { fieldIn } from '../src/searchfield.ts';
import { Session } from '../src/session.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { specOf } from '../src/wanted.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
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

  it('a key in the search of another file does not end the new view of it', async () => {
    const { session, go, file, backend } = await show();
    const { place } = file(0) as TabFile;
    place.editor = { id: '0', isNew: false, text: '{}' } as never;
    await go(1);
    const old = place.windows?.view.id;
    backend.reply = (sent) => (sent.op === 'view.open' && sent.file === 1 ? 'hold' : undefined);
    await session.setFilter('n >= 5');
    const typed = session.setSearch('x');
    backend.release();
    await settle();
    await session.setSearch('', { isNow: true });
    expect(await typed).toBe(false);
    expect(place.opening).toBeNull();
    expect(place.windows?.view.id).not.toBe(old);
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

  it('a file that is opened is in view alone, and a click on its name leaves it so', async () => {
    const { session } = await show({ samples: [...SAMPLES, lines('d.jsonl', 3)] }, (backend) => {
      backend.reply = () => undefined;
    });
    await session.close(session.files[3] as FileTab);
    session.choose(viewAll(session.chosen, session.listed));
    await session.openFiles(['/d.jsonl']);
    const alone = [session.active?.info.id];
    expect(ids(session)).toEqual(alone);
    session.choose(viewOnly(session.chosen, session.active?.info.id ?? 0));
    expect(ids(session)).toEqual(alone);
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
    // Nothing was chosen, so there is nothing to go back to, and a click on the name changes nothing.
    const inside = session.chosen;
    expect(inside.before).toBeNull();
    session.choose(viewOnly(session.chosen, 1));
    expect([session.chosen, session.place?.path]).toEqual([inside, ['0']]);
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

const ONE: SampleFile = {
  ...{ dir: '/', name: 'one.json', kind: 'json', sizeLabel: '' },
  content: [
    { key: 'x1', value: '[{"n": 6}, {"n": 7}]' },
    { key: 'x2', value: '5' },
    { key: 'y', value: '6' },
  ],
};

/** The first member of it, which is a list. */
const X1 = '4';

/** An object with 300 keys, and a list of 40 records with the same words in them. */
const planOf = (n: number) => ['gold', 'free', 'free'][n % 3];
const USERS: SampleFile = {
  ...{ dir: '/', name: 'users.json', kind: 'json', sizeLabel: '' },
  content: Array.from({ length: 300 }, (_, n) => ({ key: `k${n}`, value: `{"plan":"${planOf(n)}"}` })),
};
const PLANS: SampleFile = {
  ...fileOf(Array.from({ length: 40 }, (_, n) => JSON.stringify({ n, plan: planOf(n) }))),
  name: 'plans.jsonl',
};

describe('an object and a list have one search and one filter', () => {
  const open = async (samples = [USERS, PLANS]) => {
    const shown = await show({ samples });
    const { session, go, counted } = shown;
    return {
      ...shown,
      /** Shows a file: what stands in the field, how many match, and the first rows. */
      look: async (index: number) => {
        await go(index);
        await counted();
        const { search, searchIn, filter, draft, count } = session.place ?? {};
        expect([filter?.search ?? '', filter?.text]).toEqual([search, draft]);
        return { search, searchIn, draft, matched: count?.matched, rows: shown.numbers().slice(0, 2) };
      },
    };
  };

  it('a search stays by a click on the other file, there and back', async () => {
    const { session, look } = await open();
    await session.setSearch('gold', { isNow: true });
    const none = { search: 'gold', searchIn: null, draft: '' };
    const object = { ...none, matched: 100, rows: ['1', '4'] };
    const list = { ...none, matched: 14, rows: ['1', '4'] };
    expect(await look(1)).toEqual(list);
    expect(await look(0)).toEqual(object);
    // The other way round, and it goes from both.
    await look(1);
    await session.setSearch('free', { isNow: true });
    expect(await look(0)).toMatchObject({ search: 'free', matched: 200, rows: ['2', '3'] });
    await session.setSearch('', { isNow: true });
    await look(1).catch(() => {});
    expect(session.place).toMatchObject({ search: '', filter: null });
  });

  it('and so does a filter, also one that finds nothing in the other', async () => {
    const { session, look } = await open();
    await session.setFilter('plan == "gold"');
    expect(await look(1)).toMatchObject({ draft: 'plan == "gold"', matched: 14 });
    await session.setFilter('n >= 38');
    expect(await look(0)).toMatchObject({ draft: 'n >= 38', matched: 0, rows: [] });
    await session.setFilter('$key startswith "k29"');
    expect(await look(0)).toMatchObject({ matched: 11, rows: ['30', '291'] });
    expect(await look(1)).toMatchObject({ draft: '$key startswith "k29"', matched: 0 });
  });

  it.each([
    ['a box', (now: Chosen, listed: readonly Listed[]) => toggle(now, 2, listed)],
    ['`All files`', viewAll],
    ['a range', (now: Chosen, listed: readonly Listed[]) => viewRange(now, 3, listed)],
  ])('by %s from the object too, which stays in view, and by a click back', async (_, choose) => {
    const { session, look } = await open([USERS, PLANS, SAMPLES[0] as SampleFile]);
    await session.setSearch('gold', { isNow: true });
    session.choose(choose(session.chosen, session.listed) as Chosen);
    await settle();
    expect(ids(session).slice(0, 2)).toEqual([1, 2]);
    expect(session.place).toMatchObject({ search: 'gold', filter: { search: 'gold' } });
    await until(() => session.tallies.of(2)?.is === 'known', 'the count');
    expect(session.tallies.of(2)).toMatchObject({ matched: 14 });
    expect(await look(0)).toMatchObject({ search: 'gold', matched: 100 });
  });

  it('two objects', async () => {
    const other: SampleFile = { ...USERS, name: 'others.json', content: (USERS.content as []).slice(0, 30) };
    const { session, look } = await open([USERS, other]);
    await session.setSearch('gold', { isNow: true });
    await session.setFilter('$key != "k0"');
    expect(await look(1)).toMatchObject({ search: 'gold', draft: '$key != "k0"', matched: 9 });
    expect(await look(0)).toMatchObject({ search: 'gold', draft: '$key != "k0"', matched: 99 });
  });

  /** Where the last view was asked to look. */
  const askedIn = (backend: TestBackend) => {
    const { spec } = backend.requests('view.open').at(-1) ?? {};
    return (spec as { within?: { in?: unknown }[] } | null)?.within?.[0]?.in;
  };
  const marked = ({ host }: Shown) => [...host.querySelectorAll('.flow mark')].map((it) => it.textContent);

  it('the key of an object is the field with its name in a list, and comes back as it was', async () => {
    const keyed: SampleFile = {
      ...USERS,
      name: 'keyed.json',
      content: [
        { key: 'a b', value: '"red"' },
        { key: 'c', value: '"red"' },
      ],
    };
    const list = { ...fileOf(['{"c":"red"}', '{"a b":"red"}', '{"x":{"a b":"red"}}']), name: 'list.jsonl' };
    const shown = await open([keyed, list]);
    const { session, look, backend } = shown;
    const searchIn = { key: 'a b' };
    await session.setSearch('red', { isNow: true, searchIn });
    expect(askedIn(backend)).toEqual(searchIn);
    expect(await look(1)).toMatchObject({ searchIn, matched: 1, rows: ['2'] });
    expect(askedIn(backend)).toEqual({ path: '."a b"' });
    expect(marked(shown)).toEqual(['red']);
    expect(session.tallies.of(2)).toMatchObject({ matched: 1 });
    expect(await look(0)).toMatchObject({ searchIn, matched: 1, rows: ['1'] });
    expect(marked(shown)).toEqual(['red']);
  });

  it('a key that was chosen in an object inside of a list is a key there', async () => {
    const inside = { ...fileOf(['{"o":{"a":"red","b":{"a":"red"}}}']), name: 'inside.jsonl' };
    const shown = await open([inside]);
    const { session, backend, counted } = shown;
    session.zoomTo(['0', 'o']);
    await settle();
    await session.setSearch('red', { isNow: true, searchIn: { key: 'a' } });
    await counted();
    await settle();
    expect(askedIn(backend)).toEqual({ key: 'a' });
    expect(session.place?.count?.matched).toBe(1);
    expect(marked(shown)).toEqual(['red']);
  });

  it('a path is the same in both', async () => {
    const shown = await open();
    const { session, look, backend } = shown;
    const searchIn = { path: 'plan' };
    await look(1).catch(() => {});
    await session.setSearch('gold', { isNow: true, searchIn });
    expect(await look(0)).toMatchObject({ searchIn, matched: 100 });
    expect(askedIn(backend)).toEqual(searchIn);
    expect(marked(shown).length).toBeGreaterThan(0);
    expect(await look(1)).toMatchObject({ searchIn, matched: 14 });
  });

  it('the matches of all files are counted while the object is on the screen, and are offered', async () => {
    const { session, host, counted } = await open([USERS, PLANS, SAMPLES[0] as SampleFile]);
    await session.setFilter('n >= 28');
    await counted();
    await until(() => session.tallies.all?.is === 'known', 'the counts');
    expect(session.tallies.of(1)).toMatchObject({ is: 'known', matched: 0 });
    expect(session.tallies.all).toMatchObject({ matched: 14 });
    const button = () =>
      [...host.querySelectorAll('button')].find((it) => it.textContent === viewBar.lookInAll(14));
    await until(() => button() !== undefined, 'the other files');
    expect(host.textContent).toContain(viewBar.noMatchIn('users.json'));
    button()?.click();
    await settle();
    expect(ids(session)).toEqual([1, 2, 3]);
    expect(session.place?.filter?.text).toBe('n >= 28');
  });
});

describe('what the program refuses in one file only', () => {
  const open = async (...refused: number[]) => {
    const shown = await show();
    const refuse = (more: object = {}) => {
      shown.backend.reply = (sent) => {
        const isNarrow = sent.op === 'view.open' && refused.includes(sent.file as number) && sent.spec;
        return isNarrow ? { ...failure('filter', 'No room for it'), ...more } : undefined;
      };
    };
    return { ...shown, refuse };
  };

  it('a filter stays for the others, and that one says why', async () => {
    const { session, go, refuse, history, counted } = await open(2);
    await session.setFilter('n >= 5');
    refuse();
    await go(1);
    expect(session.place).toMatchObject({
      ...{ draft: 'n >= 5', isDraft: false, refused: null, windows: null },
      ...{ filter: { text: 'n >= 5' }, failed: { message: 'No room for it' } },
    });
    await go(2);
    await counted();
    expect(session.place).toMatchObject({ filter: { text: 'n >= 5' }, count: { matched: 5 }, failed: null });
    await go(0);
    expect(session.place?.filter?.text).toBe('n >= 5');
    expect(await history()).toEqual(['n >= 5']);
    // Something else can be asked there.
    await go(1);
    expect(await session.setFilter('')).toBe(true);
    expect(session.place).toMatchObject({ filter: null, failed: null });
    expect(session.place?.windows).not.toBeNull();
  });

  it('a search stays for the others, too', async () => {
    const { session, go, refuse, counted } = await open(2);
    await session.setSearch('jsonl', { isNow: true });
    refuse({ link: 0 });
    await go(1);
    expect(session.place).toMatchObject({
      ...{ search: 'jsonl', filter: { search: 'jsonl' }, windows: null },
      failed: { message: 'No room for it' },
    });
    await go(2);
    await counted();
    expect(session.place).toMatchObject({ search: 'jsonl', count: { matched: 10 } });
  });

  it('a search that was typed in that one is asked for in the next', async () => {
    const { session, go, refuse, counted, file } = await open(2);
    await go(1);
    refuse({ link: 0 });
    expect(await session.setSearch('jsonl', { isNow: true })).toBe(false);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: null, failed: null });
    await go(2);
    await counted();
    expect(session.place).toMatchObject({ filter: { search: 'jsonl' }, count: { matched: 10 } });
    // Back there it is applied for all, and that one has to say so.
    await go(1);
    expect(session.place).toMatchObject({
      filter: { search: 'jsonl' },
      failed: { message: 'No room for it' },
    });
    expect(file(2).place.filter?.search).toBe('jsonl');
  });

  it('one beside the others in the list has no old rows', async () => {
    const { session, refuse, backend, file } = await open(2);
    session.choose({ files: [1, 2], before: null, last: 1 });
    session.openPart(file(1).place);
    await settle();
    refuse();
    const before = backend.count('view.open');
    await session.setFilter('n >= 5');
    await settle();
    expect(file(0).place.filter?.text).toBe('n >= 5');
    expect(file(1).place).toMatchObject({ windows: null, failed: { message: 'No room for it' } });
    expect(backend.count('view.open') - before).toBeLessThan(5);
  });

  it('nor does an editor there ask again and again', async () => {
    const { session, refuse, backend, file } = await open(2);
    session.choose({ files: [1, 2], before: null, last: 1 });
    session.openPart(file(1).place);
    await settle();
    Object.assign(file(1).place, { editor: { id: '0', isNew: false, text: '{}' } });
    refuse();
    const before = backend.count('view.open');
    await session.setFilter('n >= 5');
    await settle();
    expect(file(0).place.filter?.text).toBe('n >= 5');
    // Only a view is told where the record of the editor is after a save.
    expect(file(1).place.windows).not.toBeNull();
    expect(backend.count('view.open') - before).toBeLessThan(5);
    // Without it the old rows go as soon as somebody looks there.
    Object.assign(file(1).place, { editor: null });
    session.choose(viewOnly(session.chosen, 2));
    await settle();
    expect(session.place).toMatchObject({ windows: null, failed: { message: 'No room for it' } });
  });
});

describe('a file that is one object', () => {
  const open = async () => {
    const shown = await show({ samples: [...SAMPLES, ONE] });
    const members = () => shown.numbers().length;
    return { ...shown, members };
  };

  it('has the search and filter of the lists, and a list inside of it has its own', async () => {
    const { session, go, asked, members } = await open();
    await session.setSearch('jsonl', { isNow: true });
    await go(3);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: { search: 'jsonl' }, draft: '' });
    expect([asked().at(-1), members()]).toEqual([[4, '', 'jsonl'], 0]);
    await go(1);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: { search: 'jsonl' } });
    await session.setFilter('n >= 5');
    await go(3);
    expect(session.place?.filter).toMatchObject({ text: 'n >= 5', search: 'jsonl' });
    session.zoomTo([X1]);
    await settle();
    expect(session.place).toMatchObject({ path: [X1], search: '', filter: null });
    await session.setFilter('n == 6');
    session.zoomTo([]);
    await settle();
    expect(session.place?.filter).toMatchObject({ text: 'n >= 5', search: 'jsonl' });
    await go(0);
    expect(asked().at(-1)).toEqual([1, 'n >= 5', 'jsonl']);
  });

  it('gives its filter to the lists, and `Show all records` there is about all', async () => {
    const { session, go, members } = await open();
    await go(3);
    expect(await session.setFilter('$key startswith "x"')).toBe(true);
    await settle();
    expect(members()).toBe(2);
    await until(() => session.tallies.of(1)?.is === 'known', 'the count');
    expect(session.tallies.of(1)).toMatchObject({ matched: 0 });
    await go(1);
    expect(session.place).toMatchObject({
      ...{ filter: { text: '$key startswith "x"' }, draft: '$key startswith "x"' },
    });
    await session.setFilter('');
    await go(3);
    expect([session.place?.filter, members()]).toEqual([null, 3]);
  });

  it('a filter or a search that is on its way goes along to it', async () => {
    const { session, go, backend, history } = await open();
    await go(3);
    await go(0);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('n >= 5');
    session.activate(session.files[3] as FileTab);
    backend.release();
    expect(await applied).toBe(true);
    expect(session.place?.filter?.text).toBe('n >= 5');
    expect(await history()).toEqual(['n >= 5']);
    await go(1);
    expect(session.place?.filter?.text).toBe('n >= 5');
    const searched = session.setSearch('jsonl');
    session.activate(session.files[3] as FileTab);
    expect(session.place?.search).toBe('jsonl');
    expect(await searched).toBe(true);
    expect(session.place?.filter?.search).toBe('jsonl');
    await go(2);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: { text: 'n >= 5', search: 'jsonl' } });
  });

  it('a search whose file was closed meanwhile is there in the object and in the next list', async () => {
    const { session, go, file } = await open();
    await go(1);
    await go(0);
    const searched = session.setSearch('jsonl');
    session.activate(file(3));
    await session.close(file(0));
    expect(await searched).toBe(true);
    expect(session.place?.filter?.search).toBe('jsonl');
    await go(0);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: { search: 'jsonl' } });
  });

  it('and also when the view of that one was still on its way', async () => {
    const { session, go, file, backend } = await open();
    backend.reply = (sent) => (sent.op === 'view.open' && sent.file === 2 ? 'hold' : undefined);
    session.activate(file(1));
    session.activate(file(0));
    const searched = session.setSearch('jsonl');
    session.activate(file(3));
    await session.close(file(0));
    expect(await searched).toBe(true);
    session.activate(file(0));
    backend.release();
    await go(0);
    expect(session.place).toMatchObject({ search: 'jsonl', filter: { search: 'jsonl' } });
  });

  it('its filter that is on its way goes along to a list, also when it is closed', async () => {
    const { session, go, backend, file } = await open();
    await go(1);
    for (const isClosed of [false, true]) {
      await go(3);
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      const text = isClosed ? '$key == "x2"' : '$key == "y"';
      void session.setFilter(text);
      if (isClosed) await session.close(file(3));
      session.activate(file(1));
      backend.release();
      await settle();
      expect([session.place?.filter?.text, file(1).place.windows === null]).toEqual([text, false]);
    }
  });

  it('an object that is closed or opened later changes nothing of it', async () => {
    const { session, go, file } = await open();
    await go(3);
    await session.setFilter('$key != "x2"');
    await session.setSearch('6', { isNow: true });
    const both = { search: '6', filter: { text: '$key != "x2"', search: '6' } };
    await session.close(file(3));
    await settle();
    expect(session.place).toMatchObject(both);
    await session.openFiles(['/one.json']);
    await settle();
    expect(session.place?.file.info.name).toBe('one.json');
    expect(session.place).toMatchObject(both);
  });

  it('a list that becomes one, and is a list again, keeps what narrows it', async () => {
    const { session, go, asked, backend, file } = await open();
    const become = (holds: 'object' | 'list') =>
      backend.push({
        ev: 'files.updated',
        files: session.files.map(({ info }) => (info.id === 1 ? { ...info, holds } : info)),
      });
    await session.setFilter('n >= 5');
    for (const holds of ['object', 'list'] as const) {
      // What was a member is a record now, and the other way round: it is another view.
      const [old, before] = [file(0).place.windows?.view.id, asked().length];
      become(holds);
      await settle();
      expect(asked().slice(before)).toEqual([[1, 'n >= 5']]);
      expect(file(0).place.windows?.view.id).toBeGreaterThan(old as number);
      expect(session.place?.filter?.text).toBe('n >= 5');
    }
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    void session.setFilter('n >= 7');
    await settle();
    become('object');
    backend.release();
    await settle();
    expect(session.place?.filter?.text).toBe('n >= 7');
    await go(1);
    expect(session.place?.filter?.text).toBe('n >= 7');
  });
});

describe('a place in a session', () => {
  const place = (name: string, more: object = {}) => ({
    ...{ file: `/${name}`, container: [], fraction: 0 },
    ...more,
  });
  const hide = async () => {
    window.dispatchEvent(new Event('keydown'));
    const state = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    document.dispatchEvent(new Event('visibilitychange'));
    state.mockRestore();
    await settle();
  };
  const open = (view: SessionView, names = ['a.jsonl', 'b.jsonl', 'one.json'], samples = [...SAMPLES, ONE]) =>
    show({
      samples,
      sessions: [
        { name: 'work', state: 'open', files: names.map((name) => `/${name}`), view },
        { name: 'other', files: ['/c.jsonl'] },
      ],
    });
  /** One more tab of the same program. */
  const second = async ({ server }: TestBackend, backend = new TestBackend(server)) => {
    const session = new Session(testClient(backend));
    others.push(session);
    await session.start();
    await settle();
    return session;
  };
  const others: Session[] = [];
  afterEach(() => {
    for (const { client } of others.splice(0)) client.close();
  });

  it('with an object on the screen: search and filter are there again, for all files', async () => {
    const { session, go, backend } = await open({ active: '/a.jsonl', places: [] });
    await go(2);
    await session.setFilter('$key == "y"');
    await session.setSearch('6', { isNow: true, searchIn: { key: 'y' } });
    await hide();
    const view = backend.server.sessions.opened?.view;
    expect(view).toMatchObject({
      ...{ active: '/one.json', chosen: ['/one.json'] },
      wanted: { search: '6', searchIn: { key: 'y' }, filter: '$key == "y"' },
    });
    const both = {
      ...{ search: '6', searchIn: { key: 'y' } },
      filter: { text: '$key == "y"', search: '6', searchIn: { key: 'y' } },
    };
    // The page is loaded again, and the program is started again.
    expect((await second(backend)).place).toMatchObject(both);
    const again = await open(view as SessionView);
    expect(again.session.active?.info.name).toBe('one.json');
    expect(again.session.place).toMatchObject(both);
    expect(await again.history()).toEqual([]);
    await again.go(0);
    expect(again.session.place).toMatchObject(both);
  });

  it('an object that had its own on the screen gives them to all, when the lists had none', async () => {
    const own = place('one.json', { search: 'zzz', filter: '$key == "y"' });
    const both = { search: 'zzz', filter: { text: '$key == "y"', search: 'zzz' } };
    for (const more of [{}, { chosen: ['/one.json'], wanted: {} }]) {
      // Beside an empty `wanted` the program keeps no filter in its place.
      const { filter: _, ...found } = own as typeof own & { filter: string };
      const isEmpty = 'wanted' in more;
      const { session, go } = await open({ active: '/one.json', places: [isEmpty ? found : own], ...more });
      const wanted = isEmpty ? { search: 'zzz', filter: { text: '', search: 'zzz' } } : both;
      expect(session.place).toMatchObject(wanted);
      await go(0);
      expect(session.place).toMatchObject(wanted);
    }
  });

  it('else `wanted` counts, and the filter that an object had goes into the history', async () => {
    const own = place('one.json', { search: 'zzz', filter: '$key == "y"' });
    for (const wanted of [{}, { search: '6' }]) {
      const { session, go, history, backend } = await open({
        ...{ active: '/a.jsonl', chosen: ['/a.jsonl'], wanted, places: [place('a.jsonl'), own] },
      });
      expect(await history()).toEqual(['$key == "y"']);
      const { search = '' } = wanted as { search?: string };
      const filter = search ? { text: '', search } : null;
      expect(session.place).toMatchObject({ search, filter });
      await go(2);
      expect(session.place).toMatchObject({ search, draft: '', filter });
      // What it had is not there any more, or it would come back with the next start.
      await hide();
      const kept = backend.server.sessions.opened?.view.places.find(({ file }) => file === '/one.json');
      expect([kept?.search, kept?.filter]).toEqual([undefined, undefined]);
    }
  });

  it('of an older bigjson: the filter of the object on the screen counts for all', async () => {
    const { session, go, history } = await open({
      active: '/one.json',
      places: [place('one.json', { filter: '$key == "y"' }), place('a.jsonl', { filter: 'n > 2' })],
    });
    expect(session.place?.filter?.text).toBe('$key == "y"');
    expect(await history()).toEqual(['n > 2']);
    await go(0);
    expect(session.place?.filter?.text).toBe('$key == "y"');
  });

  const STAGES = [{ id: 1, text: 'n > 1', fraction: 0 }];
  const OLD = [
    place('gone.jsonl', { filter: 'n > 2', stages: STAGES, stage: 1 }),
    place('b.jsonl', { filter: 'n > 7', stages: STAGES, stage: 1 }),
  ];

  it('the file on the screen is missing: the shown one has its own filter and stage', async () => {
    const shown = await open({ active: '/gone.jsonl', places: OLD }, ['gone.jsonl', 'b.jsonl', 'a.jsonl']);
    const check = async (session: Session) => {
      expect(session.active?.info.name).toBe('b.jsonl');
      const text = session.place?.filter?.text ?? '';
      expect([text.includes('n > 1'), text.includes('n > 7'), text.includes('n > 2')]).toEqual([
        ...[true, true, false],
      ]);
    };
    await check(shown.session);
    expect(await shown.history()).toEqual(['n > 2']);
    await check(await second(shown.backend));
  });

  it('it is missing, and the files in view have one filter: that one stays', async () => {
    const wanted = { filter: 'n > 2' };
    const view = { active: '/gone.jsonl', chosen: ['/gone.jsonl', '/b.jsonl'], wanted };
    const places = [place('gone.jsonl', wanted), place('b.jsonl', { stages: STAGES, stage: 1 })];
    const shown = await open({ ...view, places }, ['gone.jsonl', 'b.jsonl']);
    expect(shown.session.active?.info.name).toBe('b.jsonl');
    expect(shown.session.place?.filter?.text).toBe('n > 2');
    expect((await second(shown.backend)).place?.filter?.text).toBe('n > 2');
  });

  describe('a session whose files are opened later', () => {
    const later = async (view: SessionView, held = ['a.jsonl', 'b.jsonl']) => {
      const names = ['a.jsonl', 'b.jsonl', 'c.jsonl'].map((name) => `/${name}`);
      const shown = await show({
        samples: [...SAMPLES, lines('d.jsonl', 30)],
        sessions: [{ name: 'work', state: 'open', files: names, held: held.map((name) => `/${name}`), view }],
      });
      const mend = async (...files: string[]) => {
        await shown.session.mendFiles(
          files.map((name) => `/${name}`),
          'open',
        );
        await settle();
      };
      // Files that are opened later stand behind the others.
      const inView = (session = shown.session) => session.inView.map(({ info }) => info.name).toSorted();
      return { ...shown, mend, inView };
    };
    const ALL = ['a.jsonl', 'b.jsonl', 'c.jsonl'];
    const wanted = { search: 'jsonl', filter: 'n >= 5' };
    const NOW = {
      ...{ active: '/b.jsonl', chosen: ['/a.jsonl', '/b.jsonl'], wanted },
      places: [place('b.jsonl', { filter: 'n >= 5' })],
    };

    it('has them in view, with their search and filter, also in another page', async () => {
      const { session, backend, mend, inView } = await later(NOW, ALL);
      const other = await second(backend);
      expect(session.files).toEqual([]);
      await mend(...ALL);
      for (const one of [session, other]) {
        expect(inView(one)).toEqual(['a.jsonl', 'b.jsonl']);
        expect(one.place).toMatchObject({ search: 'jsonl', filter: { text: 'n >= 5', search: 'jsonl' } });
      }
    });

    it('of an older bigjson: the file on the screen has its filter', async () => {
      const places = [place('a.jsonl', { filter: 'n > 2' }), place('b.jsonl', { filter: 'n > 7' })];
      const { session, mend, history } = await later({ active: '/b.jsonl', places }, ALL);
      await mend(...ALL);
      expect(session.active?.info.name).toBe('b.jsonl');
      expect(session.place?.filter?.text).toBe('n > 7');
      expect(await history()).toContain('n > 2');
    });

    it('one after the other: each comes into view', async () => {
      const { session, mend, inView } = await later({ ...NOW, chosen: ALL.map((name) => `/${name}`) }, ALL);
      await mend('b.jsonl');
      expect([inView(), session.place?.filter?.text]).toEqual([['b.jsonl'], 'n >= 5']);
      await mend('c.jsonl');
      expect(inView()).toEqual(['b.jsonl', 'c.jsonl']);
      await mend('a.jsonl');
      expect([inView(), session.place?.filter?.text]).toEqual([ALL, 'n >= 5']);
    });

    it('stays out of view when somebody has chosen another one meanwhile, or it was not in view', async () => {
      const chosen = ['/a.jsonl', '/c.jsonl'];
      const view = { ...NOW, active: '/c.jsonl', chosen, places: [place('c.jsonl', { filter: 'n >= 5' })] };
      for (const isOther of [true, false]) {
        const { session, mend, inView } = await later(view);
        expect(inView()).toEqual(['c.jsonl']);
        await mend('b.jsonl');
        expect(inView()).toEqual(['c.jsonl']);
        const b = session.files.find(({ info }) => info.name === 'b.jsonl') as FileTab;
        if (isOther) session.activate(b);
        await mend('a.jsonl');
        expect(inView()).toEqual(isOther ? ['b.jsonl'] : ['a.jsonl', 'c.jsonl']);
      }
    });

    it('stays out of view beside a file that is there alone, and beside a list inside of one', async () => {
      const { session, mend, inView } = await later(NOW, ['a.jsonl', 'b.jsonl']);
      // None of those that were in view is open.
      expect(inView()).toEqual(['c.jsonl']);
      await mend('a.jsonl');
      expect(inView()).toEqual(['c.jsonl']);
      const other = await later(NOW, ['a.jsonl']);
      other.session.zoomTo(['0', 'list']);
      await other.mend('a.jsonl');
      expect([other.inView(), other.session.place?.path]).toEqual([['b.jsonl'], ['0', 'list']]);
      expect(session.files).toHaveLength(2);
    });

    it('stays out of view when somebody has chosen one of the others alone', async () => {
      const { session, mend, inView } = await later({ ...NOW, chosen: ALL.map((name) => `/${name}`) }, [
        'a.jsonl',
      ]);
      expect(inView()).toEqual(['b.jsonl', 'c.jsonl']);
      session.choose(viewOnly(session.chosen, session.files[0]?.info.id ?? 0));
      const alone = inView();
      await mend('a.jsonl');
      expect([alone.length, inView()]).toEqual([1, alone]);
    });

    it('stays out of view also when somebody has come back to the same files', async () => {
      const { session, mend, inView } = await later({ ...NOW, chosen: ALL.map((name) => `/${name}`) }, [
        'a.jsonl',
      ]);
      const [first] = session.files as [FileTab];
      session.choose(viewOnly(session.chosen, first.info.id));
      session.choose(viewAll(session.chosen, session.listed));
      expect(inView()).toEqual(['b.jsonl', 'c.jsonl']);
      await mend('a.jsonl');
      expect(inView()).toEqual(['b.jsonl', 'c.jsonl']);
    });

    it('comes into view beside a file that was clicked again, and the page hears of it', async () => {
      const { session, mend, inView } = await later(NOW, ['a.jsonl']);
      session.activate(session.files[0] as FileTab);
      // The same files, and only the last click is another one.
      session.choose({ ...session.chosen, last: null });
      expect(inView()).toEqual(['b.jsonl']);
      const seen: string[][] = [];
      session.on('files', () => seen.push(inView()));
      await mend('a.jsonl');
      expect(seen.at(-1)).toEqual(['a.jsonl', 'b.jsonl']);
    });

    it('that is taken out of the session brings no filter to the next file', async () => {
      const { session, inView } = await later({ ...NOW, chosen: ['/b.jsonl'] }, ['a.jsonl']);
      expect(session.place?.filter?.text).toBe('n >= 5');
      await session.closeAll(session.files);
      await settle();
      await session.mendFiles(['/a.jsonl'], 'remove');
      await settle();
      await session.openFiles(['/c.jsonl']);
      await settle();
      expect([inView(), session.place?.filter]).toEqual([['c.jsonl'], null]);
    });

    it('that is found at another place comes into view, too', async () => {
      for (const held of [['a.jsonl'], ['a.jsonl', 'b.jsonl', 'c.jsonl']]) {
        const { session, inView } = await later(NOW, held);
        const isAll = held.length === 3;
        await session.mendFiles(['/a.jsonl'], 'move', '/d.jsonl');
        await settle();
        expect(session.files.map(({ info }) => info.name)).toContain('d.jsonl');
        if (isAll) await session.mendFiles(['/b.jsonl'], 'open');
        await settle();
        expect([inView(), session.place?.filter?.text]).toEqual([['b.jsonl', 'd.jsonl'], 'n >= 5']);
      }
    });

    it.each([
      ['another one', 'n >= 7'],
      ['none', ''],
    ])('brings no old filter back after all files were closed: there was %s', async (_, text) => {
      const { session, backend, mend } = await later(NOW, ALL);
      const other = await second(backend);
      await mend('a.jsonl');
      expect(session.place?.filter?.text).toBe('n >= 5');
      await session.setFilter(text);
      await session.setSearch('', { isNow: true });
      await session.closeAll(session.files);
      await settle();
      await mend('b.jsonl');
      for (const one of [session, other]) {
        expect(one.files.map(({ info }) => info.name)).toEqual(['b.jsonl']);
        expect([one.place?.filter, one.place?.search]).toEqual([null, '']);
      }
    });

    it('has them in view also when another session was open before', async () => {
      const files = ['/a.jsonl', '/b.jsonl'];
      const { session } = await show({
        sessions: [
          { name: 'mine', state: 'open', files: ['/c.jsonl'] },
          { name: 'theirs', files, held: files, view: NOW },
        ],
      });
      expect(session.files).toHaveLength(1);
      const { sessions } = await session.sessions();
      await session.openSession(sessions.find(({ name }) => name === 'theirs')?.id ?? '');
      await settle();
      expect(session.files).toEqual([]);
      await session.mendFiles(files, 'open');
      await settle();
      expect([session.inView.length, session.place?.filter?.text]).toEqual([2, 'n >= 5']);
    });

    it('belongs to no session that is made of open files', async () => {
      const { session, backend, inView } = await later(NOW, ['a.jsonl']);
      expect(inView()).toEqual(['b.jsonl']);
      const info = session.files[0]?.info as OpenFile;
      const files = [
        ...session.files.map((one) => one.info),
        { ...info, id: 9, path: '/a.jsonl', name: 'a.jsonl' },
      ];
      backend.push({ ev: 'files.updated', files });
      const made = { id: 'made-1', name: 'made', view: { active: null, places: [] }, missing: [] };
      backend.push({ ev: 'session.updated', session: made });
      await settle();
      expect([session.saved?.name, inView()]).toEqual(['made', ['b.jsonl']]);
    });

    it('an object comes beside the others, too', async () => {
      const names = ['/a.jsonl', '/one.json', '/b.jsonl'];
      const { session } = await show({
        samples: [...SAMPLES, ONE],
        sessions: [
          {
            ...{ name: 'work', state: 'open', files: names, held: names.slice(1) },
            view: {
              ...NOW,
              active: '/a.jsonl',
              chosen: names,
              places: [place('a.jsonl', { filter: 'n >= 5' })],
            },
          },
        ],
      });
      await session.mendFiles(['/one.json'], 'open');
      await settle();
      const inView = () => session.inView.map(({ info }) => info.name);
      expect(inView()).toEqual(['a.jsonl', 'one.json']);
    });
  });

  it('all are missing: their filters are in the history', async () => {
    const shown = await open({ active: '/gone.jsonl', places: OLD }, ['gone.jsonl', 'gone2.jsonl']);
    expect(shown.session.files).toEqual([]);
    expect(await shown.history()).toContain('n > 2');
  });

  it('files that come later stand beside an object that is on the screen, with its filter', async () => {
    const names = ['/one.json', '/a.jsonl', '/b.jsonl'];
    const { session } = await show({
      samples: [...SAMPLES, ONE],
      sessions: [
        {
          ...{ name: 'work', state: 'open', files: names, held: names.slice(1) },
          view: {
            ...{ active: '/one.json', chosen: names, wanted: { filter: 'n >= 5' } },
            places: [place('one.json', { filter: 'n >= 5' })],
          },
        },
      ],
    });
    await session.mendFiles(names.slice(1), 'open');
    await settle();
    expect(session.inView.map(({ info }) => info.name)).toEqual(['one.json', 'a.jsonl', 'b.jsonl']);
    // Nothing in the object matches, so the first row is one of the next file.
    expect(session.place).toMatchObject({ file: { info: { name: 'a.jsonl' } }, filter: { text: 'n >= 5' } });
  });

  it('the stage of an object is as that of a list: the one on the screen goes on in it', async () => {
    const stages = [{ id: 1, text: '$key startswith "x"', fraction: 0 }];
    const places = [place('one.json', { stages, stage: 1 })];
    const other = await open({ active: '/a.jsonl', places });
    await other.go(2);
    expect(other.session.place?.filter).toBeNull();
    const { session, go } = await open({ active: '/one.json', places });
    expect(session.place?.filter?.text).toBe('$key startswith "x"');
    await go(0);
    expect(session.place?.filter?.text).toBe('$key startswith "x"');
  });

  it.each([
    ['an object', 'one.json', 2, '$key startswith "x"', ''],
    ['an object, with a filter below it', 'one.json', 2, '$key startswith "x"', 'n >= 5'],
    ['a list', 'b.jsonl', 1, 'n > 1', ''],
    ['a list, with a filter below it', 'b.jsonl', 1, 'n > 1', 'n >= 5'],
  ])(
    'a click never brings the stage of a file that was not on the screen: %s',
    async (_, name, at, text, filter) => {
      const own = filter ? { filter } : {};
      const places = [
        place('a.jsonl', own),
        place(name, { stages: [{ id: 1, text, fraction: 0 }], stage: 1, ...own }),
      ];
      const { session, go, history } = await open({
        ...{ active: '/a.jsonl', chosen: ['/a.jsonl'], wanted: own, places },
      });
      // Nobody waits for the stage, so the matches are counted.
      await session.setSearch('jsonl', { isNow: true });
      await until(() => session.tallies.all?.is === 'known', 'the counts');
      for (const index of [at, 0]) {
        await go(index);
        expect(session.place).toMatchObject({ draft: filter, filter: { text: filter, search: 'jsonl' } });
      }
      expect(await history()).toEqual([]);
      // The stage is still offered, among those of before.
      const container: string[] = [];
      const known = await session.client.request('stages.get', { file: at + 1, container });
      expect(known.stages).toMatchObject([{ text }]);
    },
  );

  it('nor that of the file on the screen, when another one is clicked before it is there', async () => {
    const stages = [{ id: 1, text: 'n > 1', fraction: 0 }];
    const view = {
      active: '/a.jsonl',
      chosen: ['/a.jsonl'],
      wanted: {},
      places: [] as SessionView['places'],
    };
    // A list inside of the file is shown, so its own stage waits.
    view.places = [place('a.jsonl', { container: ['0', 'list'] }), place('a.jsonl', { stages, stage: 1 })];
    const { session, go, file } = await open(view);
    expect((file(0) as TabFile).knownPlace([])?.joins).toBe(1);
    await go(1);
    await session.setSearch('jsonl', { isNow: true });
    await until(() => session.tallies.all?.is === 'known', 'the counts');
    session.choose(viewAll(session.chosen, session.listed));
    await go(0);
    expect(session.place).toMatchObject({ path: [], draft: '', filter: { text: '', search: 'jsonl' } });
  });

  it('a list inside of the object on the screen keeps its filter', async () => {
    const wanted = { filter: 'n >= 5' };
    const places = [place('one.json', { container: [X1], filter: 'n == 6' }), place('one.json', wanted)];
    const { session } = await open({ active: '/one.json', chosen: ['/one.json'], wanted, places });
    expect(session.place).toMatchObject({ path: [X1], filter: { text: 'n == 6' } });
    session.zoomTo([]);
    expect(session.place?.filter?.text).toBe('n >= 5');
  });

  it('it is there: it has its filter and its stage, and the other one follows', async () => {
    const places = [{ ...OLD[1], file: '/a.jsonl', filter: 'n > 3' } as never, OLD[1] as never];
    const { session, go, history } = await open({ active: '/a.jsonl', places });
    expect(session.place?.filter?.text).toMatch(/n > 1.*n > 3/);
    expect(await history()).toEqual(['n > 7']);
    await go(1);
    expect(session.place?.filter?.text).toMatch(/n > 1.*n > 3/);
  });

  it('nor does it let go of a view when another file has a stage', async () => {
    const wanted = { filter: 'n >= 5' };
    const at = (name: string, more: object = {}) => place(name, { ...wanted, ...more });
    const later = [...SAMPLES, ...['d', 'e', 'f'].map((name) => lines(`${name}.jsonl`, 30))];
    const first = await show({
      samples: later,
      sessions: [
        ...[{ name: 'work', state: 'open' as const, files: ['/a.jsonl'] }].map((one) => ({
          ...one,
          view: { active: '/a.jsonl', chosen: ['/a.jsonl'], wanted, places: [at('a.jsonl')] },
        })),
        {
          name: 'next',
          files: ['/d.jsonl', '/e.jsonl', '/f.jsonl'],
          view: {
            ...{ active: '/f.jsonl', chosen: ['/f.jsonl'], wanted },
            places: [at('f.jsonl'), at('e.jsonl', { stages: STAGES, stage: 1 })],
          },
        },
      ],
    });
    const backend = new TestBackend(first.backend.server);
    const other = await second(first.backend, backend);
    // It has shown the first of the files when it hears of their session.
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'session.updated';
    const { sessions } = await first.session.sessions();
    const next = sessions.find(({ name }) => name === 'next');
    await first.session.openSession(next?.id ?? '');
    await settle();
    expect(other.files[0]?.place.windows).not.toBeNull();
    backend.letIn();
    await settle();
    expect(other.active?.info.name).toBe('f.jsonl');
    expect(other.files.map(({ place }) => (place as TabFile['place']).joins)).toEqual([null, null, null]);
    expect(other.files[0]?.place.windows).not.toBeNull();
  });

  it('a second tab does not open what it shows already', async () => {
    const first = await open({ active: '/a.jsonl', places: [] }, ['a.jsonl', 'b.jsonl']);
    const backend = new TestBackend(first.backend.server);
    await second(first.backend, backend);
    const id = first.session.saved?.id ?? '';
    await first.session.openSession(null);
    await settle();
    backend.sent.length = 0;
    await first.session.openSession(id);
    await settle();
    expect(backend.count('view.open')).toBe(1);
  });

  it('a second tab has the search of a session, and not only in its field', async () => {
    const view = { active: '/a.jsonl', chosen: ['/a.jsonl'], wanted: { search: 'zzz' }, places: [] };
    const first = await open(view, ['a.jsonl', 'b.jsonl']);
    const other = await second(first.backend);
    const id = first.session.saved?.id ?? '';
    await first.session.openSession(null);
    await settle();
    await first.session.openSession(id);
    await settle();
    for (const session of [first.session, other]) {
      expect(session.place).toMatchObject({ search: 'zzz', filter: { search: 'zzz' } });
      await until(() => session.place?.count?.done === true, 'the count');
      expect(session.place?.count?.matched).toBe(0);
    }
  });

  it('a second tab has the search of a session in which another file waits for its stage', async () => {
    const stages = [{ id: 1, text: 'n > 1', fraction: 0 }];
    const places = [place('b.jsonl', { stages, stage: 1 })];
    const view = { active: '/a.jsonl', chosen: ['/a.jsonl'], wanted: { search: 'zzz' }, places };
    const first = await open(view, ['a.jsonl', 'b.jsonl']);
    const other = await second(first.backend);
    const id = first.session.saved?.id ?? '';
    await first.session.openSession(null);
    await settle();
    await first.session.openSession(id);
    await settle();
    for (const session of [first.session, other]) {
      await until(() => session.place?.count?.done === true, 'the count');
      expect(session.place?.count?.matched).toBe(0);
    }
  });
});

describe('what happens in between', () => {
  const told = (session: Session, change: (info: OpenFile) => OpenFile[]) => ({
    ...{ ev: 'files.updated', files: session.files.flatMap(({ info }) => change(info)) },
  });

  it('a file in view that becomes one object stays with the others', async () => {
    const { session, backend } = await show();
    session.choose({ files: [1, 2], before: null, last: 1 });
    await settle();
    backend.push(told(session, (info) => [info.id === 1 ? { ...info, holds: 'object' } : info]));
    await settle();
    expect([ids(session), session.active?.info.id]).toEqual([[1, 2], 1]);
  });

  it.each([
    ['the one on the screen', 1],
    ['one beside it', 2],
  ] as const)('a file that this tab reads again as an object stays with the others: %s', async (_, id) => {
    const { session, backend, file, counted } = await show();
    session.choose({ files: [1, 2, 3], before: null, last: 1 });
    await session.setFilter('n >= 5');
    await session.setSearch('jsonl', { isNow: true });
    await settle();
    const heard: string[] = [];
    session.on('files', () => heard.push(ids(session).join()));
    const reopen = async (holds: 'object' | 'list') => {
      const shown = session.active?.info.id;
      const kind = holds === 'list' ? 'jsonl' : 'json';
      const info = { ...file(id - 1).info, holds, kind } as const;
      backend.reply = ({ op }) => (op === 'file.reload' ? { file: info } : undefined);
      await session.reload(file(id - 1), kind);
      backend.reply = () => undefined;
      // Before the list of the files comes, which has nothing new to say then.
      expect([ids(session), session.active?.info.id, heard.at(-1)]).toEqual([[1, 2, 3], shown, '1,2,3']);
      backend.push(told(session, (known) => [known.id === id ? info : known]));
      await settle();
      expect([ids(session), session.active?.info.id]).toEqual([[1, 2, 3], shown]);
      // It has a view again, with what narrows the files.
      const { place } = file(id - 1);
      expect([place.windows === null, place.filter]).toMatchObject([
        false,
        { text: 'n >= 5', search: 'jsonl' },
      ]);
    };
    await reopen('object');
    // A click on its name shows it alone, and the box of `All files` brings the others.
    session.choose(viewOnly(session.chosen, id));
    await counted();
    expect(ids(session)).toEqual([id]);
    session.choose(viewAll(session.chosen, session.listed));
    await settle();
    await reopen('list');
  });

  describe.each([
    ['this tab', true],
    ['another tab', false],
  ])('a document that %s reads again', (_, isHere) => {
    /** Three files in view, the first one a JSON document with a list. `become`: it is read again. */
    const shown = async () => {
      const all = await show();
      const { session, backend, file } = all;
      const send = (change: Partial<OpenFile>) =>
        backend.push(told(session, (info) => [info.id === 1 ? { ...info, ...change } : info]));
      send({ kind: 'json' });
      await settle();
      const become = async (holds: 'object' | 'list') => {
        const { info } = file(0);
        const change = { holds, moved: (info.moved ?? 0) + 1 };
        if (isHere) {
          backend.reply = ({ op }) => (op === 'file.reload' ? { file: { ...info, ...change } } : undefined);
          await session.reload(file(0));
          backend.reply = () => undefined;
        }
        send(change);
        await settle();
        if (session.active !== file(0)) await all.go(0);
        await until(() => Boolean(session.place?.windows) && !session.place?.applying, 'the view');
      };
      return { ...all, become };
    };

    it.each([
      ['the search', '', 'jsonl'],
      ['the filter', 'n >= 5', ''],
    ])('as one object, it has %s of the lists', async (_, filter, search) => {
      const { session, asked, become } = await shown();
      session.choose({ files: [1, 2, 3], before: null, last: 1 });
      await session.setFilter(filter);
      await session.setSearch(search, { isNow: true });
      await settle();
      const before = asked().length;
      await become('object');
      const both = { search, filter: { text: filter, ...(search && { search }) } };
      expect(session.place).toMatchObject(both);
      const ofIt = asked()
        .slice(before)
        .filter(([id]) => id === 1);
      expect(ofIt).toEqual([[1, filter, ...(search ? [search] : [])]]);
      // The lists have it as before.
      session.choose(viewOnly(session.chosen, 2));
      await settle();
      expect(session.place?.filter).toMatchObject({ text: filter, ...(search && { search }) });
    });

    it('as a list, it has the search that the object had', async () => {
      const { session, go, asked, become } = await shown();
      await become('object');
      await session.setSearch('own', { isNow: true });
      await go(1);
      expect(session.place?.filter?.search).toBe('own');
      await session.setSearch('jsonl', { isNow: true });
      await go(0);
      expect(session.place?.filter?.search).toBe('jsonl');
      const before = asked().length;
      await become('list');
      expect(session.place).toMatchObject({ search: 'jsonl', filter: { search: 'jsonl' } });
      const ofIt = asked()
        .slice(before)
        .filter(([id]) => id === 1);
      expect(ofIt).toEqual([[1, '', 'jsonl']]);
    });
  });

  it('a document that is a list stays among the others', async () => {
    const { session, backend, file } = await show();
    session.choose({ files: [1, 2, 3], before: null, last: 1 });
    await settle();
    const info = { ...file(1).info, kind: 'json' } as const;
    backend.reply = ({ op }) => (op === 'file.reload' ? { file: info } : undefined);
    await session.reload(file(1), 'json');
    backend.push(told(session, (known) => [known.id === 2 ? info : known]));
    await settle();
    expect([ids(session), session.active?.info.id]).toEqual([[1, 2, 3], 1]);
  });

  it('another tab reads one again as an object: here all stay, with what narrows them', async () => {
    const { session, backend, counted } = await show();
    session.choose({ files: [1, 2, 3], before: null, last: 1 });
    await session.setFilter('n >= 5');
    const as = (holds: 'object' | 'list') =>
      told(session, (info) => [
        info.id === 1 ? { ...info, holds, kind: holds === 'list' ? 'jsonl' : 'json' } : info,
      ]);
    backend.push(as('object'));
    await counted();
    expect([ids(session), session.active?.info.id]).toEqual([[1, 2, 3], 1]);
    expect(session.place?.filter?.text).toBe('n >= 5');
    backend.push(as('list'));
    await settle();
    expect(ids(session)).toEqual([1, 2, 3]);
  });

  it('another tab reads one again that is another file now: the fields of all are asked for again', async () => {
    const { session, backend } = await show();
    session.choose({ files: [1, 2], before: null, last: 1 });
    const common = () => backend.requests('profile.get').filter(({ more }) => more?.length).length;
    await until(() => common() > 0, 'the fields');
    await settle();
    const before = common();
    backend.push(told(session, (info) => [info.id === 2 ? { ...info, moved: 1 } : info]));
    await until(() => common() > before, 'the fields of now');
  });

  it('a file that is closed while a list is on the screen does not come back into view', async () => {
    const { session, file } = await show();
    session.choose({ files: [1, 2, 3], before: null, last: 1 });
    session.zoomTo(['0', 'list']);
    await settle();
    await session.close(file(1));
    session.zoomTo([]);
    expect(ids(session)).toEqual([1, 3]);
  });

  it('the refusal of a closed file before the news leaves its filter to the next one', async () => {
    const { session, backend } = await show();
    backend.reply = ({ op }) => (op === 'view.open' ? { ...failure('not_open') } : undefined);
    void session.setFilter('n > 5');
    await settle();
    backend.reply = () => undefined;
    backend.push(told(session, (info) => (info.id === 1 ? [] : [info])));
    await settle();
    expect(session.place?.filter?.text).toBe('n > 5');
  });

  it('and a newer wish ends what was left of it', async () => {
    const { session, backend } = await show();
    backend.reply = ({ op }) => (op === 'view.open' ? { ...failure('not_open') } : undefined);
    void session.setFilter('n > 5');
    await settle();
    void session.setFilter('');
    await settle();
    backend.reply = () => undefined;
    backend.push(told(session, (info) => (info.id === 1 ? [] : [info])));
    await settle();
    expect(session.place?.filter).toBeNull();
  });

  it.each([
    ['with a view', true],
    ['without a view', false],
  ])('a file in the list, %s, that another page has read again has no old news', async (_, hasView) => {
    const { session, backend, file } = await show();
    session.choose({ files: [1, 2], before: null, last: 1 });
    await settle();
    backend.push({ ev: 'file.changed', file: 2, what: 'changed', canSaveAs: false });
    // The file can be told for another reason: the news stays.
    backend.push(told(session, (info) => [info.id === 2 ? { ...info, pending: 1 } : info]));
    await settle();
    expect(file(1).disk).not.toBeNull();
    const views: unknown[] = [];
    session.on('index', () => views.push(file(1).place.windows));
    if (hasView) backend.server.closeViews(backend.server.file(2));
    else {
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      session.closePart(file(1).place);
    }
    const isCut = (info: OpenFile) => [info.id === 2 && !hasView ? { ...info, size: 9 } : info];
    backend.push(told(session, isCut));
    await settle();
    expect(file(1).disk).toBeNull();
    // The sums have not its records of before.
    if (hasView) expect(views).toContain(null);
  });

  it('a file that has grown under another filter is counted again', async () => {
    const { session, backend } = await show();
    const counted = () => until(() => session.tallies.all?.is === 'known', 'the counts');
    await session.setFilter('n > 1');
    await counted();
    await session.setFilter('n > 2');
    await counted();
    backend.push(told(session, (info) => [info.id === 3 ? { ...info, size: info.size + 9 } : info]));
    await settle();
    const before = backend.count('tally.open');
    await session.setFilter('n > 1');
    expect(backend.requests('tally.open').slice(before)).toMatchObject([{ files: [{ file: 3 }] }]);
  });

  it('a file that is read again is counted again', async () => {
    const { session, file } = await show();
    const says = () => session.tallies.of(2);
    const counted = () => until(() => says()?.is === 'known', 'the count');
    await session.setFilter('n >= 5');
    await counted();
    for (const kind of [undefined, 'jsonl'] as const) {
      const told: unknown[] = [];
      const stop = session.on('counts', () => told.push(says()?.is));
      await session.reload(file(1), kind);
      await until(() => told.includes('known'), `the count as ${kind}`);
      stop();
    }
    expect(says()).toMatchObject({ matched: 15 });
  });

  it('a page that is loaded again has the counts, and so has a second one', async () => {
    const first = await show({
      sessions: [{ name: 'work', state: 'open', files: ['/a.jsonl', '/b.jsonl'] }],
    });
    window.dispatchEvent(new Event('keydown'));
    await first.session.setFilter('n >= 5');
    const state = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    document.dispatchEvent(new Event('visibilitychange'));
    state.mockRestore();
    await settle();
    for (const closesFirst of [false, true]) {
      if (closesFirst) first.client.close();
      const session = new Session(testClient(new TestBackend(first.backend.server)));
      await session.start();
      await until(() => session.tallies.all?.is === 'known', 'the counts');
      expect(session.tallies.all).toMatchObject({ matched: 40 });
      session.client.close();
    }
  });

  describe('a filter on its way, with several files in view', () => {
    const open = async () => {
      const shown = await show({ samples: [...SAMPLES, ONE] });
      const { session, backend, file } = shown;
      session.choose({ files: [1, 2], before: null, last: 1 });
      await settle();
      session.closePart(file(1).place);
      await settle();
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      return shown;
    };

    it('is not that of a view which only the list has asked for', async () => {
      const { session, backend, file } = await open();
      session.standAt(file(1));
      void session.setSearch('jsonl', { isNow: true });
      void session.setFilter('n >= 5');
      const before = backend.count('view.open');
      session.closePart(file(0).place);
      session.openPart(file(0).place);
      const [asked] = backend.requests('view.open').slice(before);
      expect(asked).toMatchObject({ file: 1, spec: null });
      backend.release();
      await settle();
      for (const { place } of [file(0), file(1)]) {
        expect(place.filter).toMatchObject({ text: 'n >= 5', search: 'jsonl' });
      }
    });

    it('a key in the search goes on when the list asks for another file', async () => {
      const { session, backend, file } = await open();
      backend.release();
      const applied = session.setSearch('jsonl');
      session.closePart(file(1).place);
      session.openPart(file(1).place);
      expect(await applied).toBe(true);
      expect(session.place?.filter?.search).toBe('jsonl');
    });

    it('gives way to none, also from a file without a view', async () => {
      const { session, backend, file } = await open();
      const first = session.setFilter('n >= 5');
      session.closePart(file(1).place);
      session.standAt(file(1));
      expect(file(1).place.windows).toBeNull();
      const second = session.setFilter('');
      backend.release();
      expect([await first, await second]).toEqual([false, true]);
      await settle();
      expect(session.place?.filter).toBeNull();
    });

    it('gives way to the search that is there, and to `Show in context`, in the next file', async () => {
      const { session, backend, file } = await open();
      backend.release();
      await session.setFilter('n >= 5');
      session.openPart(file(1).place);
      await settle();
      const hold = () => {
        backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      };
      hold();
      void session.setSearch('jsonl', { isNow: true });
      session.standAt(file(1));
      expect(file(1).place.windows).not.toBeNull();
      void session.setSearch('', { isNow: true });
      backend.release();
      await settle();
      expect(session.place?.filter?.search).toBeUndefined();
      session.standAt(file(0));
      hold();
      void session.setFilter('n >= 7');
      void session.showInContext({ id: '6', key: '', path: [], kind: 'compact', file: 2 } as never);
      backend.release();
      await settle();
      expect(session.place?.filter).toBeNull();
    });

    it('`Show in context` that is on its way ends the field too when another file is shown', async () => {
      const { session, backend, file } = await open();
      backend.release();
      const searchIn = { path: 'n' };
      await session.setSearch('1', { isNow: true, searchIn });
      expect(session.place?.filter).toMatchObject({ search: '1', searchIn });
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      void session.showInContext({ id: '0', key: '[]', path: [], kind: 'compact' });
      // It is not over yet.
      expect(session.place).toMatchObject({ search: '1', searchIn });
      session.choose(viewOnly(session.chosen, file(1).info.id));
      expect(session.place?.file).toBe(file(1));
      expect(session.place).toMatchObject({ search: '', searchIn: null });
      backend.release();
      await settle();
      expect(session.place).toMatchObject({ search: '', searchIn: null, filter: null });
    });

    it('is there after a key that is taken back, also when the list asks for another file', async () => {
      const { session, backend, file } = await open();
      const applied = session.setFilter('n >= 5');
      void session.setSearch('x');
      void session.setSearch('');
      backend.release();
      await settle();
      session.closePart(file(1).place);
      session.openPart(file(1).place);
      expect(await applied).toBe(true);
      expect(session.place).toMatchObject({ filter: { text: 'n >= 5' }, opening: null });
    });

    it('and a key that is taken back leave no view on its way in the next file', async () => {
      const { session, backend, file } = await open();
      session.openPart(file(1).place);
      backend.release();
      await settle();
      session.standAt(file(1));
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      session.closePart(file(0).place);
      session.openPart(file(0).place);
      void session.setSearch('x');
      const back = session.setSearch('');
      session.standAt(file(0));
      expect(session.place).toMatchObject({ windows: null });
      backend.release();
      await back;
      await settle();
      expect(session.place).toMatchObject({ search: '', filter: null, opening: null });
      expect(session.place?.windows).not.toBeNull();
    });

    it.each([
      ['on the screen already', true],
      ['that comes, for which the list has asked first', false],
    ])('goes along from a file that is closed to the one %s', async (_, isThere) => {
      const { session, backend, file } = await open();
      session.standAt(file(1));
      void session.setFilter('n >= 5');
      if (isThere) session.standAt(file(0));
      else session.activate(file(3));
      await session.close(file(1));
      if (!isThere) session.choose({ files: [1, 3], before: null, last: 3 });
      backend.release();
      await settle();
      expect(session.place?.filter?.text).toBe('n >= 5');
    });

    it('that is refused behind a file that is closed is asked for once in each file that was shown', async () => {
      const { session, backend, file, asked } = await open();
      void session.setFilter('n >');
      session.activate(file(3));
      await session.close(file(0));
      backend.release();
      session.activate(file(0));
      await settle();
      expect(session.place?.refused).not.toBeNull();
      session.activate(file(1));
      await settle();
      expect(asked().filter(([, text]) => text === 'n >')).toEqual([
        [1, 'n >'],
        [4, 'n >'],
        [2, 'n >'],
      ]);
    });

    it('and a key are there also when one object is on the screen meanwhile', async () => {
      const { session, backend, file } = await open();
      const notice = vi.fn();
      session.on('notice', notice);
      const applied = session.setFilter('n >= 5');
      const searched = session.setSearch('jsonl');
      backend.release();
      await settle();
      session.activate(file(3));
      expect([await applied, await searched]).toEqual([true, true]);
      expect(notice).not.toHaveBeenCalled();
      for (const { place } of [file(3), file(0)]) {
        expect(place.filter).toMatchObject({ text: 'n >= 5', search: 'jsonl' });
      }
    });

    it('goes along with a search in the next file, and a search gives way to none', async () => {
      const { session, backend, file } = await open();
      const first = session.setFilter('n >= 5');
      session.standAt(file(1));
      const second = session.setSearch('jsonl', { isNow: true });
      backend.release();
      expect([await first, await second]).toEqual([true, true]);
      expect(session.place?.filter).toMatchObject({ text: 'n >= 5', search: 'jsonl' });
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      void session.setSearch('n', { isNow: true });
      session.standAt(file(0));
      void session.setSearch('jsonl', { isNow: true });
      backend.release();
      await settle();
      expect(session.place?.filter).toMatchObject({ text: 'n >= 5', search: 'jsonl' });
    });

    it.each([
      ['refused', 0],
      ['called back', 1],
      ['refused in the next file', 2],
    ])('that is %s leaves no rows of an older one', async (_, how) => {
      const { session, backend, file, asked } = await open();
      backend.release();
      await settle();
      session.openPart(file(1).place);
      await settle();
      backend.reply = (sent) => (sent.op === 'view.open' && sent.file === 2 ? 'hold' : undefined);
      const { place } = file(1) as TabFile;
      // With an editor the old rows stay until the new ones are there.
      place.editor = { id: '0', isNew: false, text: '{}' } as never;
      await session.setFilter('n >= 5');
      session.standAt(file(1));
      const old = place.windows?.view.id;
      expect(old).toBeDefined();
      void session.setFilter(how === 0 ? 'n >' : 'n >= 9');
      if (how === 1) session.callBackFilter();
      if (how === 2) {
        session.standAt(file(0));
        void session.setFilter('n >');
      }
      backend.release();
      await settle();
      expect(place.filter?.text).toBe('n >= 5');
      if (place.windows) expect(asked().findLast(([id]) => id === 2)).toEqual([2, 'n >= 5']);
      expect(place.windows?.view.id).not.toBe(old);
    });

    it('stays when a file of before answers while a list inside is on the screen', async () => {
      const { session, backend, file } = await open();
      session.activate(file(2));
      session.activate(file(1));
      void session.setFilter('n > 1');
      session.zoomTo(['0', 'list']);
      backend.release();
      await settle();
      session.zoomTo([]);
      await settle();
      expect(session.place?.filter?.text).toBe('n > 1');
      session.activate(file(2));
      await settle();
      expect(session.place?.filter?.text).toBe('n > 1');
    });

    it('that is refused in a file that comes leaves no old rows beside an editor', async () => {
      const { session, backend, file } = await open();
      const { place } = file(0) as TabFile;
      backend.release();
      await settle();
      place.editor = { id: '0', isNew: false, text: '{}' } as never;
      const old = place.windows?.view.id;
      session.standAt(file(1));
      backend.reply = (sent) => (sent.op === 'view.open' && sent.file === 1 ? 'hold' : undefined);
      await session.setFilter('n >= 5');
      expect([place.windows?.view.id, place.opening !== null]).toEqual([old, true]);
      void session.setFilter('n >');
      session.choose({ files: [1, 3], before: null, last: 3 });
      backend.release();
      await settle();
      expect(session.place?.refused).not.toBeNull();
      expect(place.windows?.view.id).not.toBe(old);
    });

    it('in a list inside of a file is no news for the files', async () => {
      const { session, backend, file } = await open();
      void session.setFilter('n >= 5');
      session.zoomTo(['0', 'list']);
      void session.setFilter('. >= 6');
      session.activate(file(1));
      backend.release();
      await settle();
      expect(session.place?.filter?.text).toBe('n >= 5');
    });

    it.each([
      ['another one', 'n >= 7'],
      ['none', ''],
      ['the same one', 'n >= 5'],
    ])('gives way to %s from the next file in the list', async (_, text) => {
      const { session, backend, file, history } = await open();
      backend.release();
      session.openPart(file(1).place);
      await settle();
      const notice = vi.fn();
      session.on('notice', notice);
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      const first = session.setFilter('n >= 5');
      session.standAt(file(1));
      const second = session.setFilter(text);
      backend.release();
      expect([await first, await second]).toEqual([text === 'n >= 5', true]);
      await settle();
      expect(session.place?.filter?.text ?? '').toBe(text);
      expect(await history()).toEqual(text ? [text] : []);
      expect(notice).not.toHaveBeenCalled();
    });
  });

  it('a search that cannot be asked for makes no view on its way old', async () => {
    const { session, backend } = await show();
    await session.setSearch('x'.repeat(SEARCH_MAX + 1), { isNow: true });
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const applied = session.setFilter('n >= 5');
    const before = backend.count('view.open');
    session.zoomTo(['0', 'list']);
    session.zoomTo([]);
    // That of the list inside, and no other.
    expect(backend.count('view.open')).toBe(before + 1);
    backend.release();
    expect(await applied).toBe(true);
  });

  it('`Show in context` right after a key ends that search, too', async () => {
    const { session } = await show();
    await session.setFilter('n >= 5');
    const typed = session.setSearch('jsonl');
    await session.showInContext({ id: '6', key: '', path: [], kind: 'compact' } as never);
    await typed;
    await new Promise((resolve) => setTimeout(resolve, 350));
    expect(session.place).toMatchObject({ search: '', filter: null });
  });

  it('`Show in context` goes on behind a look into a list', async () => {
    const { session, backend } = await show();
    await session.setSearch('n', { isNow: true });
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    void session.showInContext({ id: '6', key: '', path: [], kind: 'compact' } as never);
    session.zoomTo(['0', 'list']);
    session.zoomTo([]);
    backend.release();
    await settle();
    expect(session.place).toMatchObject({ search: '', filter: null });
  });

  it('`Show in context` ends the search and the filter in the next file, too', async () => {
    const { session, file, backend } = await show();
    await session.setFilter('n > 5');
    await session.setSearch('n', { isNow: true });
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    void session.showInContext({ id: '6', key: '', path: [], kind: 'compact' } as never);
    session.activate(file(1));
    backend.release();
    await settle();
    expect(session.place).toMatchObject({ search: '', draft: '', filter: null });
  });
});

/** `BIGJSON_VIEW_RUNS=300` makes more runs, `BIGJSON_VIEW_SEED=7` others. */
const RUNS = Number(process.env.BIGJSON_VIEW_RUNS ?? 20);
/** Lets the time go on until it is over. No real clock has a say in the order of what happens. */
async function onFakeTime(run: () => Promise<void>): Promise<void> {
  vi.useFakeTimers();
  let isOver = false;
  const end = run().finally(() => {
    isOver = true;
  });
  end.catch(() => {});
  while (!isOver) await vi.advanceTimersByTimeAsync(1);
  await end;
}

const randomSteps = async () => {
  let seed = Number(process.env.BIGJSON_VIEW_SEED ?? 5);
  const random = (below: number) => {
    seed = (seed * 48_271) % 2_147_483_647;
    return seed % below;
  };
  for (let run = 0; run < RUNS; run++) {
    const steps: string[] = [];
    const { session, client, notices } = {
      notices: [] as unknown[],
      ...(await show({ samples: [...SAMPLES, ONE], delay: () => random(4) })),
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
      const { place: at } = session;
      const isWhole = at?.path.length === 0;
      steps.push(`${what} ${file.info.id}`);
      if (what === 0 || what === 1) {
        const text = ['', 'n > 1', 'n > 2', 'n >'][random(4)] as string;
        ends.push(session.setFilter(text));
        if (isWhole) wanted = text === 'n >' ? '?' : text;
      }
      if (what === 2) {
        const search = ['', 'json', '1'][random(3)] as string;
        const searchIn = [undefined, null, { path: 'n' }, { path: 'name' }, { key: 'n' }][random(5)];
        ends.push(
          session.setSearch(search, { isNow: random(2) === 0, ...(searchIn !== undefined && { searchIn }) }),
        );
      }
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
    if (search) expect(place?.filter?.searchIn ?? null, told).toEqual(place?.searchIn);
    if (wanted !== '?') expect(text, told).toBe(wanted);
    for (const file of session.files) {
      const root = file.places.find(({ path }) => path.length === 0);
      const view = root?.windows?.view.id;
      if (view === undefined || !specs.has(view)) continue;
      const { search = '', searchIn: chosen, text = '' } = session.place?.filter ?? {};
      const searchIn = chosen ? fieldIn(file.info.holds, chosen) : null;
      const spec = specOf({ search, searchIn, filter: text, check: null });
      expect(specs.get(view), told).toBe(JSON.stringify([file.info.id, [], spec]));
    }
    client.close();
  }
};
it('random steps, with answers at any time, end with one search and one filter in every file', async () => {
  await onFakeTime(randomSteps);
}, 60_000);
