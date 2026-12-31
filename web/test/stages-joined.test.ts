// @vitest-environment happy-dom
// A list whose place names a stage: the way to it becomes one filter. The page runs on the demo
// server, with the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { joinedText } from '../src/demo/stages.ts';
import type { FileTab, TabPlace } from '../src/files.ts';
import type { SessionPlace, SessionStage, StageFilter } from '../src/protocol/index.ts';
import type { Session } from '../src/session.ts';
import * as stageTexts from '../src/texts/stages.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, type TestBackend, until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { fileOf, giveSizes, type Shown, showView } from './view.ts';

const shownViews: Shown[] = [];
const tabs: TestTab[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  for (const { transport } of tabs.splice(0)) transport.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A thousand lines with `n` from 0. The record with the number 1 has `n` 0. */
const LINES: SampleFile = {
  ...fileOf(Array.from({ length: 1_000 }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1 }))),
  name: 'numbers.jsonl',
};
const OTHER: SampleFile = { ...fileOf(['{"n": 1}', '{"n": 2}']), name: 'other.jsonl' };
const FILE = '/numbers.jsonl';

/** `odd ones › the rest of n > 500`, and one below it. */
const STAGES: SessionStage[] = [
  { id: 1, name: 'odd ones', text: 'odd == true', anchor: { id: '9', line: 0, px: 3 }, fraction: 0.3 },
  { id: 3, parent: 1, text: 'n > 500', rest: true, fraction: 0.4 },
  { id: 4, parent: 3, text: 'n > 50', fraction: 0 },
];
const WAY: StageFilter[] = [{ text: 'odd == true' }, { text: 'n > 500', rest: true }];
const JOINED = joinedText(WAY);
const JOINED_WITH_BAR = joinedText([...WAY, { text: 'n > 100' }]);
/** Its rest is a filter that is too deep for the server. */
const DEEP = `${'('.repeat(199)}n > 500${')'.repeat(199)}`;
const TOO_LONG: SessionStage[] = [{ id: 1, text: DEEP, rest: true, fraction: 0 }];

const placeOf = (more: Partial<SessionPlace> = {}): SessionPlace => ({
  ...{ file: FILE, container: [], fraction: 0.4, stages: STAGES, stage: 3 },
  ...more,
});

/** A page on a session with this place on the screen, and what it has told from the start. */
async function show(
  place: SessionPlace | SessionPlace[],
  { active = FILE, prepare = () => {} }: { active?: string; prepare?: (backend: TestBackend) => void } = {},
) {
  const files = [FILE, '/other.jsonl'];
  const view = { active, places: [place].flat() };
  return page(
    await showView(
      { samples: [LINES, OTHER], sessions: [{ name: 'work', files, state: 'open', view }] },
      {},
      prepare,
    ),
  );
}

async function page(shown: Shown) {
  shownViews.push(shown);
  const { session, backend } = shown;
  await settle();
  return {
    ...shown,
    tab: session.files.find(({ info }) => info.path === FILE)?.place as TabPlace,
    specs: () => backend.requests('view.open').map(({ spec }) => spec),
    ways: () => backend.requests('stages.text').map(({ within }) => within),
    saved: (container = 0) =>
      backend.server.sessions.opened?.view.places.find(
        (place) => place.file === FILE && place.container.length === container,
      ),
    counted: () => until(() => session.place?.count?.done === true, 'the count'),
  };
}

/** The user does something, and leaves the page: what it shows is saved. */
async function save(run: () => unknown = () => {}): Promise<void> {
  window.dispatchEvent(new Event('keydown'));
  await run();
  const state = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
  document.dispatchEvent(new Event('visibilitychange'));
  state.mockRestore();
  await settle();
}

/** The same server with a page that is loaded again. */
const again = async (backend: TestBackend) =>
  page(await showView({}, {}, (own) => Object.assign(own, { server: backend.server })));

it('a way becomes one filter', async () => {
  const { session, tab, specs, ways, counted, backend, numbers } = await show(
    placeOf({ filter: 'n > 100', search: 'odd' }),
  );
  expect(ways()).toEqual([[...WAY, { text: 'n > 100' }]]);
  expect(specs()).toEqual([
    { mode: 'filter', text: JOINED_WITH_BAR, within: [{ text: 'odd', search: true }] },
  ]);
  await counted();
  // The odd ones from 101 to 499.
  expect(session.place?.count).toMatchObject({ matched: 200, checked: 1_000 });
  expect(tab).toMatchObject({
    ...{ joins: null, draft: JOINED_WITH_BAR, isDraft: false, search: 'odd' },
    ...{ filter: { text: JOINED_WITH_BAR, search: 'odd' }, fraction: expect.any(Number) },
  });
  expect(session.notice).toBe(viewBar.stagesJoined);
  expect(numbers().length).toBeGreaterThan(0);
  // The same records as those of the chain.
  const other = connect(backend.server);
  tabs.push(other);
  const spec = { mode: 'filter' as const, text: 'n > 100', within: WAY };
  const counts = other.next('view.count');
  await other.ask('view.open', { file: tab.file.info.id, container: [], spec });
  let count = await counts;
  while (!count.done) count = await other.next('view.count');
  expect(count.matched).toBe(200);
});

it('it stays at the record that stood at the top', async () => {
  const id = new DemoServer({ samples: [LINES] }).rootOf(FILE)?.record(101).id ?? '';
  const at = { id, line: 0, px: 0 };
  const { numbers } = await show(placeOf({ anchor: at }));
  expect(numbers()[0]).toBe('102');
});

it('a stage alone is a filter without parentheses', async () => {
  const { tab, ways } = await show(placeOf({ stage: 1 }));
  expect(ways()).toEqual([[{ text: 'odd == true' }]]);
  expect(tab.filter?.text).toBe('odd == true');
});

it('the note comes once', async () => {
  const { session, backend, saved } = await show(placeOf({ filter: 'n > 100' }));
  expect(session.notice).toBe(viewBar.stagesJoined);
  await save(() => session.setSearch('1', { isNow: true }));
  expect(backend.server.sessions.opened?.view.wanted?.search).toBe('1');
  expect(saved()).not.toHaveProperty('stage');
  expect(saved()?.filter).toBe(JOINED_WITH_BAR);
  const next = await again(backend);
  expect(next.tab.filter?.text).toBe(JOINED_WITH_BAR);
  expect(next.ways()).toEqual([]);
  expect(next.session.notice).toBeNull();
});

it('without the name of a stage nothing is asked for', async () => {
  const { stage: _, ...place } = placeOf({ filter: 'n > 100' });
  const { tab, ways, session } = await show(place);
  expect(ways()).toEqual([]);
  expect(tab.filter?.text).toBe('n > 100');
  expect(session.notice).toBeNull();
});

/** The file is on the screen, and a list inside of it was left in a stage. */
const inside = (more: Partial<SessionPlace>): SessionPlace[] => [
  { file: FILE, container: [], fraction: 0 },
  placeOf({ container: ['0'], ...more }),
];

it('a list that nobody has looked at keeps its stage, and tells the note when it is shown', async () => {
  const { session, ways, saved, backend } = await show(inside({ filter: 'n > 100' }));
  expect(ways()).toEqual([]);
  await save(() => session.setFilter('n == 1'));
  expect(backend.count('session.save')).toBe(1);
  expect(saved(1)).toEqual(placeOf({ container: ['0'], filter: 'n > 100' }));
  expect(session.notice).toBeNull();
  session.zoomTo(['0']);
  await settle();
  expect(session.place?.filter?.text).toBe(JOINED_WITH_BAR);
  expect(session.notice).toBe(viewBar.stagesJoined);
});

it('another file has the filter of the view, and not its stage', async () => {
  const { session, tab, ways, saved } = await show(placeOf({ filter: 'n > 100' }), {
    active: '/other.jsonl',
  });
  expect((await session.history()).map(({ text }) => text)).toEqual(['n > 100']);
  await save(() => session.setFilter('n == 1'));
  // Its tree stays: `Recent` has it.
  const { filter: _, stage: __, ...rest } = placeOf();
  expect(saved()).toEqual(rest);
  session.activate(tab.file);
  await settle();
  expect(tab.filter?.text).toBe('n == 1');
  expect([ways(), session.notice]).toEqual([[], null]);
});

it('the trees stay in the session', async () => {
  const { session, backend, saved } = await show(placeOf());
  await save(() => session.setFilter('n < 10'));
  expect(saved()).toMatchObject({ filter: 'n < 10' });
  expect(saved()?.stages).toEqual(STAGES);
  const next = await again(backend);
  await save(() => next.session.setFilter(''));
  expect(next.saved()).not.toHaveProperty('filter');
  expect(next.saved()?.stages).toEqual(STAGES);
});

it('a way that is too long opens without a filter', async () => {
  const { session, tab, specs, ways } = await show(
    placeOf({ stages: TOO_LONG, stage: 1, filter: 'n > 100' }),
  );
  expect(ways()).toHaveLength(1);
  expect(specs()).toEqual([null]);
  expect(session.notice).toBe(viewBar.stagesNotJoined);
  // What stood in the bar is still there, in the bar and in the popup, and is not applied.
  expect(tab).toMatchObject({ filter: null, joins: null, draft: 'n > 100', isDraft: true, refused: null });
  const draft = session.draftOf(tab);
  expect(draft.text).toBe('n > 100');
  await session.setFilter('n > 100');
  expect(tab.filter?.text).toBe('n > 100');
});

it('a filter in the bar that is wrong is a draft, and the stage is one filter', async () => {
  const { session, tab, specs, ways } = await show(placeOf({ filter: 'n >' }));
  expect(ways()).toEqual([[...WAY, { text: 'n >' }], WAY]);
  expect(specs()).toEqual([{ mode: 'filter', text: JOINED }]);
  expect(tab).toMatchObject({ filter: { text: JOINED }, draft: 'n >', isDraft: true, joins: null });
  expect(tab.refused?.start).toBe(3);
  expect(session.notice).toBe(viewBar.stagesJoined);
});

it('a server that refuses the view of a way is asked twice, and no more', async () => {
  const { session, tab, specs, backend } = await show(placeOf({ filter: 'n > 100' }), {
    prepare: (backend) => {
      backend.reply = ({ op }) => (op === 'view.open' ? failure('filter') : undefined);
    },
  });
  await until(() => tab.failed !== null, 'the fault');
  expect(specs()).toEqual([
    { mode: 'filter', text: JOINED_WITH_BAR },
    { mode: 'filter', text: JOINED },
  ]);
  expect(tab).toMatchObject({ joins: 3, draft: 'n > 100', windows: null });
  backend.reply = () => undefined;
  session.tryAgain();
  await until(() => tab.windows !== null, 'the view');
  expect(tab).toMatchObject({ joins: null, filter: { text: JOINED } });
});

it('a stage that is not in the tree is none', async () => {
  const { tab, ways, session } = await show(placeOf({ stage: 9, filter: 'n > 100' }));
  expect(ways()).toEqual([]);
  expect(tab.filter?.text).toBe('n > 100');
  expect(session.notice).toBeNull();
});

it('the stage is gone before the list is shown', async () => {
  const { session, tab, specs, backend } = await show(inside({ filter: 'n > 100' }));
  const other = connect(backend.server);
  tabs.push(other);
  await other.ask('stages.change', {
    ...{ file: tab.file.info.id, container: ['0'] },
    change: { kind: 'delete', stage: 1 },
  });
  await settle();
  session.zoomTo(['0']);
  await settle();
  // It was a filter in the stage. Without that it would show other records.
  expect(specs().at(-1)).toBeNull();
  expect(session.place).toMatchObject({ filter: null, draft: 'n > 100', joins: null });
  expect(session.notice).toBe(stageTexts.fileChanged);
});

it('a filter that is entered before the view is there is one in the stage', async () => {
  const { session, backend, tab, specs, ways } = await show(placeOf({ filter: 'n > 100' }), {
    prepare: (backend) => {
      backend.reply = ({ op }) => (op === 'stages.text' ? 'hold' : undefined);
    },
  });
  const draft = session.draftOf(tab);
  await draft.setText('n < 10');
  const entered = session.setFilter('n < 10');
  await settle();
  backend.release();
  expect(await entered).toBe(true);
  expect(ways().at(-1)).toEqual([...WAY, { text: 'n < 10' }]);
  const text = joinedText([...WAY, { text: 'n < 10' }]);
  expect(specs()).toEqual([{ mode: 'filter', text }]);
  expect(tab).toMatchObject({ filter: { text }, draft: text });
  expect(draft.text).toBe(text);
  expect((await session.history()).map(({ text }) => text)).toEqual(['n < 10']);
});

it('what is typed meanwhile stays', async () => {
  const { session, backend, tab } = await show(placeOf({ filter: 'n > 100' }), {
    prepare: (backend) => {
      backend.reply = ({ op }) => (op === 'stages.text' ? 'hold' : undefined);
    },
  });
  session.draftFilter('n < 10');
  const draft = session.draftOf(tab);
  await draft.setText('n < 20');
  backend.release();
  await until(() => tab.windows !== null, 'the view');
  expect(tab).toMatchObject({ filter: { text: JOINED_WITH_BAR }, draft: 'n < 10', isDraft: true });
  expect(draft.text).toBe('n < 20');
});

it('a fault or a lost connection forgets nothing', async () => {
  let fails = true;
  const { session, backend, tab, saved } = await show(placeOf({ filter: 'n > 100' }), {
    prepare: (backend) => {
      backend.reply = ({ op }) => (op === 'stages.text' && fails ? failure('internal') : undefined);
    },
  });
  await until(() => tab.failed !== null, 'the fault');
  expect(tab).toMatchObject({ joins: 3, filter: { text: 'n > 100' }, windows: null });
  await save(() => session.toggleLook('wrap'));
  expect(saved()).toEqual(placeOf({ filter: 'n > 100' }));
  backend.reply = ({ op }) => (op === 'stages.text' ? 'hold' : undefined);
  session.tryAgain();
  await settle();
  backend.lose();
  fails = false;
  backend.reply = () => undefined;
  await until(() => tab.windows !== null, 'the view after the connection is back');
  expect(tab).toMatchObject({ joins: null, filter: { text: JOINED_WITH_BAR } });
  expect(session.notice).toBe(viewBar.stagesJoined);
});

it('an export starts from the filter', async () => {
  const { session, tab, backend, counted } = await show(placeOf({ filter: 'n > 100' }));
  await counted();
  const query = '$.map(r => r.n)';
  const settings = { format: 'json', query } as const;
  const own = await session.previewExport(settings);
  const other = connect(backend.server);
  tabs.push(other);
  const { view } = await other.ask('view.open', {
    ...{ file: tab.file.info.id, container: [] },
    spec: { mode: 'filter', text: 'n > 100', within: WAY },
  });
  const chain = await other.ask('export.preview', { view: view.id, ...settings });
  expect(own).toMatchObject({ text: expect.stringContaining('101') });
  expect({ ...own, re: 0 }).toEqual({ ...chain, re: 0 });
});

it('a draft in the popup stays when the way is too long', async () => {
  const { session, backend, tab } = await show(placeOf({ stages: TOO_LONG, stage: 1, filter: 'n > 100' }), {
    prepare: (backend) => {
      backend.reply = ({ op }) => (op === 'stages.text' ? 'hold' : undefined);
    },
  });
  const draft = session.draftOf(tab);
  await draft.setText('n < 20');
  backend.release();
  await until(() => tab.windows !== null, 'the view');
  expect(tab).toMatchObject({ filter: null, draft: 'n > 100' });
  expect(draft.text).toBe('n < 20');
});

it('a refusal that nobody waits for any more changes nothing', async () => {
  const { session, backend, tab, specs } = await show(placeOf({ filter: 'n >' }), {
    prepare: (backend) => {
      backend.reply = ({ op }) => (op === 'stages.text' ? 'hold' : undefined);
    },
  });
  const entered = session.setFilter('n < 10');
  await settle();
  // The first way ends with the filter that is wrong, the second one with the new one.
  backend.release();
  expect(await entered).toBe(true);
  const text = joinedText([...WAY, { text: 'n < 10' }]);
  expect(specs()).toEqual([{ mode: 'filter', text }]);
  expect(tab).toMatchObject({ filter: { text }, draft: text, refused: null });
});

describe('as many stages as a list can have below each other', () => {
  /** `n > 0`, `n > 1`, and so on, each one in the one before. */
  const deep = (depth: number): SessionStage[] =>
    Array.from({ length: depth }, (_, at) => ({
      ...{ id: at + 1, text: `n > ${at}`, fraction: 0 },
      ...(at > 0 && { parent: at }),
    }));
  const wayOf = (depth: number) => deep(depth).map(({ text }) => ({ text }));

  for (const depth of [19, 20]) {
    for (const filter of ['', 'n < 100']) {
      it(`${depth} stages, ${filter ? 'with' : 'without'} a filter in the bar`, async () => {
        const place = placeOf({ stages: deep(depth), stage: depth, ...(filter && { filter }) });
        const { session, tab, counted } = await show(place);
        await counted();
        // Those from `depth` on: the record itself counts too.
        const matched = (filter ? 100 : 1_000) - depth;
        expect(session.place?.count).toMatchObject({ matched, checked: 1_000 });
        expect(tab).toMatchObject({ joins: null, isDraft: false, refused: null });
        expect(session.notice).toBe(viewBar.stagesJoined);
      });
    }

    it(`${depth} stages, with a wrong filter in the bar`, async () => {
      const { session, tab, counted } = await show(
        placeOf({ stages: deep(depth), stage: depth, filter: 'n <' }),
      );
      await counted();
      expect(session.place?.count).toMatchObject({ matched: 1_000 - depth });
      expect(tab).toMatchObject({ filter: { text: joinedText(wayOf(depth)) }, draft: 'n <', isDraft: true });
      expect(tab.refused?.start).toBe(3);
      expect(session.notice).toBe(viewBar.stagesJoined);
    });
  }

  it('20 stages that are too long for one filter', async () => {
    const stages = deep(20).with(19, { id: 20, parent: 19, text: DEEP, rest: true, fraction: 0 });
    const { session, tab, specs } = await show(placeOf({ stages, stage: 20, filter: 'n < 100' }));
    expect(specs()).toEqual([null]);
    expect(tab).toMatchObject({ filter: null, joins: null, draft: 'n < 100', refused: null });
    expect(session.notice).toBe(viewBar.stagesNotJoined);
  });

  it('a filter that is entered between the two questions is the one that counts', async () => {
    let asked = 0;
    const { session, backend, tab, specs, ways } = await show(
      placeOf({ stages: deep(20), stage: 20, filter: 'n < 100' }),
      {
        prepare: (backend) => {
          // The first is refused, the second one waits.
          backend.reply = ({ op }) => (op === 'stages.text' && ++asked === 2 ? 'hold' : undefined);
        },
      },
    );
    expect(ways()).toHaveLength(2);
    const entered = session.setFilter('n < 50');
    await settle();
    backend.release();
    expect(await entered).toBe(true);
    await settle();
    expect(specs()).toHaveLength(1);
    expect(tab.filter?.text).toContain('n < 50');
    expect(ways().filter((way) => way.some(({ text }) => text === 'n < 100'))).toHaveLength(1);
  });
});

describe('the way cannot be one filter', () => {
  for (const code of ['filter', 'regex', 'stage_refused'] as const) {
    for (const filter of ['', 'n > 100']) {
      it(`${code}, ${filter ? 'with' : 'without'} a filter in the bar`, async () => {
        const { session, tab, specs } = await show(placeOf({ ...(filter && { filter }) }), {
          prepare: (backend) => {
            backend.reply = ({ op }) => (op === 'stages.text' ? failure(code) : undefined);
          },
        });
        expect(specs()).toEqual([null]);
        expect(tab).toMatchObject({ failed: null, filter: null, joins: null, draft: filter });
        expect(session.notice).toBe(viewBar.stagesNotJoined);
        // It has no other place any more: the next page has no draft.
        await settle();
        expect((await session.history()).map(({ text }) => text)).toEqual(filter ? [filter] : []);
      });
    }
  }
});

describe('the user goes elsewhere while the way is asked for', () => {
  const held = {
    prepare: (backend: TestBackend) => {
      backend.reply = ({ op }: { op: string }) => (op === 'stages.text' ? 'hold' : undefined);
    },
  };
  const other = (session: Session) =>
    session.files.find(({ info }) => info.path === '/other.jsonl') as FileTab;

  it('to another file: that one stays as it is, and the way back changes no filter', async () => {
    const { session, backend, tab, saved } = await show(placeOf({ filter: 'n > 1' }), held);
    session.activate(other(session));
    await settle();
    backend.release();
    await settle();
    expect(session.place?.filter?.text).toBe('n > 1');
    expect(session.place?.count).toMatchObject({ matched: 1 });
    expect([session.notice, tab.joins, tab.windows]).toEqual([null, null, null]);
    await save(() => session.setSearch('n', { isNow: true }));
    // The stage is on no screen any more. The tree stays, and the popup offers it.
    expect(saved()).not.toHaveProperty('stage');
    expect(saved()?.stages).toEqual(STAGES);
    session.activate(tab.file);
    await settle();
    expect([tab.filter?.text, session.notice]).toEqual(['n > 1', null]);
  });

  it('to another file, with the view on its way', async () => {
    const { session, backend, tab } = await show(placeOf({ filter: 'n > 1' }), {
      prepare: (backend) => {
        backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      },
    });
    backend.reply = () => undefined;
    session.activate(other(session));
    await settle();
    backend.release();
    await settle();
    expect(session.place?.filter?.text).toBe('n > 1');
    expect([session.notice, tab.joins]).toEqual([null, null]);
  });

  it('to another file, and applies a filter there: that one counts for both', async () => {
    const { session, backend, tab, ways } = await show(placeOf({ filter: 'n > 1' }), held);
    session.activate(other(session));
    await settle();
    backend.release();
    await session.setFilter('n == 2');
    const asked = ways().length;
    session.activate(tab.file);
    await settle();
    expect(tab).toMatchObject({ joins: null, filter: { text: 'n == 2' } });
    expect(ways()).toHaveLength(asked);
    expect(session.notice).toBeNull();
  });

  it('into a list of the file: the note waits until the file is on the screen', async () => {
    const { session, backend, tab } = await show(placeOf({ filter: 'n > 100' }), held);
    session.zoomTo(['0']);
    await settle();
    backend.release();
    await settle();
    expect(tab.filter?.text).toBe(JOINED_WITH_BAR);
    expect(session.notice).not.toBe(viewBar.stagesJoined);
    session.up();
    await settle();
    expect(session.notice).toBe(viewBar.stagesJoined);
  });

  /** The first page has left the file before its stage was joined, and has saved that. */
  const leave = async (place: SessionPlace, filter = 'n > 1') => {
    const first = await show({ ...place, filter }, held);
    first.session.activate(other(first.session));
    await settle();
    first.backend.release();
    await settle();
    await save(() => first.session.setSearch('n', { isNow: true }));
    return first;
  };

  for (const filter of ['', 'n > 1']) {
    it(`and loads the page again, ${filter ? 'with' : 'without'} a filter: no click brings the stage back`, async () => {
      const { backend } = await leave(placeOf(), filter);
      const next = await again(backend);
      expect(next.session.place?.file.info.path).toBe('/other.jsonl');
      expect([next.tab.joins, next.session.notice]).toEqual([null, null]);
      next.session.activate(next.tab.file);
      await settle();
      expect(next.tab.filter).toMatchObject({ text: filter, search: 'n' });
      expect(next.session.notice).toBeNull();
    });
  }

  for (const back of ['n == 2', 'n > 1']) {
    it(`and applies a filter elsewhere: no page joins the stage later, not with ${back} either`, async () => {
      // Nothing but the stage spoke for the place.
      const { session, backend, saved } = await leave(placeOf({ fraction: 0 }));
      expect(saved()).toBeDefined();
      await session.setFilter('n == 2');
      await save(() => session.setFilter(back));
      expect(saved()).not.toHaveProperty('stage');
      expect(saved()?.stages).toEqual(STAGES);
      const next = await again(backend);
      next.session.activate(next.tab.file);
      await settle();
      expect(next.tab.filter?.text).toBe(back);
      expect(next.session.notice).toBeNull();
    });
  }

  it('a stage that waited for another filter than that of now is none', async () => {
    // The file was missing while the filter was changed: nobody could say that of its place.
    const view = {
      ...{ active: '/other.jsonl', chosen: ['/other.jsonl'], wanted: { filter: 'n == 2' } },
      places: [
        { file: '/other.jsonl', container: [], filter: 'n == 2', fraction: 0 },
        placeOf({ filter: 'n > 1' }),
      ],
    };
    const { session, tab } = await page(
      await showView({
        samples: [LINES, OTHER],
        sessions: [{ name: 'work', files: [FILE, '/other.jsonl'], state: 'open', view }],
      }),
    );
    session.activate(tab.file);
    await settle();
    expect([tab.filter?.text, session.notice]).toEqual(['n == 2', null]);
  });

  it('of an older bigjson only the file on the screen goes on in its stage', async () => {
    // Both have the same filter: each file had one of its own.
    const theirs = { file: '/other.jsonl', container: [], filter: 'n > 1', fraction: 0 };
    const { session, tab } = await show([placeOf({ filter: 'n > 1' }), theirs], { active: '/other.jsonl' });
    session.activate(tab.file);
    await settle();
    expect([tab.filter?.text, session.notice]).toEqual(['n > 1', null]);
  });

  for (const now of ['n > 1', 'n == 2']) {
    it(`a file that was missing comes back with ${now} in the bar`, async () => {
      const theirs = { file: '/other.jsonl', container: [], filter: 'n > 1', fraction: 0 };
      const view = {
        ...{ active: '/other.jsonl', chosen: ['/other.jsonl'], wanted: { filter: 'n > 1' } },
        places: [theirs, placeOf({ filter: 'n > 1' })],
      };
      const files = [FILE, '/other.jsonl'];
      const { session, backend } = await page(
        await showView({
          samples: [LINES, OTHER],
          sessions: [{ name: 'work', files, held: [FILE], state: 'open', view }],
        }),
      );
      expect(session.files).toHaveLength(1);
      // The session has not heard of it yet.
      await session.setFilter(now);
      const tab = connect(backend.server);
      tabs.push(tab);
      await tab.ask('file.open', { path: FILE });
      await until(() => session.files.length === 2, 'the file');
      await settle();
      const back = session.files.find(({ info }) => info.path === FILE) as FileTab;
      expect((back.place as TabPlace).joins).toBeNull();
      session.activate(back);
      await settle();
      expect([session.place?.filter?.text, session.notice]).toEqual([now, null]);
    });
  }

  it('while the stage waits nothing is counted: the filter of the bar is only a part', async () => {
    const { session, backend, tab } = await show(placeOf({ filter: 'n > 1' }), held);
    expect([session.place, tab.joins]).toEqual([tab, 3]);
    expect(backend.requests('tally.open')).toEqual([]);
    backend.release();
    await settle();
    const [asked] = backend.requests('tally.open');
    expect(asked?.spec).toMatchObject({ text: joinedText([...WAY, { text: 'n > 1' }]) });
  });

  it('to another file: the files are counted with the filter that they have', async () => {
    const { session, backend } = await show(placeOf({ filter: 'n > 1' }), held);
    session.activate(other(session));
    await settle();
    expect(session.place?.filter?.text).toBe('n > 1');
    expect(backend.requests('tally.open').map(({ spec }) => spec)).toMatchObject([{ text: 'n > 1' }]);
  });
});
