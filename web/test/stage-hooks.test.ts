// @vitest-environment happy-dom
// What the session and the demo server do for stages, whatever `Stages` and `DemoStages`
// make of it: the calls, their order, and what an opened stage leaves behind.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { Refusal } from '../src/demo/handler.ts';
import { DemoServer } from '../src/demo/server.ts';
import { conditionOf } from '../src/demo/stages.ts';
import type { TabPlace } from '../src/files.ts';
import type { SessionPlace, SessionStage, Stage } from '../src/protocol/index.ts';
import type { StageHost } from '../src/stages.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as filters from '../src/texts/filters.ts';
import { failure, until } from './backend.ts';
import { noteChains } from './chains.ts';
import { connect, settle } from './connect.ts';
import { drawn, fileOf, giveSizes, type Shown, showView } from './view.ts';

/** What each session gives to its `Stages`, and the calls that come back. */
const made = vi.hoisted(() => ({
  hosts: [] as unknown[],
  load: vi.fn(),
  take: vi.fn(),
  counted: vi.fn(),
}));
vi.mock('../src/stages.ts', async (original) => {
  const real = await original<typeof import('../src/stages.ts')>();
  class Watched extends real.Stages {
    constructor(host: StageHost) {
      super(host);
      made.hosts.push(host);
    }
    override async load(place: TabPlace): Promise<void> {
      made.load(place, place.areStagesKnown);
      place.areStagesKnown = true;
    }
    override take(place: TabPlace, stages: readonly Stage[]): void {
      made.take(place, stages);
    }
    override counted(place: TabPlace): void {
      const { stage, filter, count } = place;
      made.counted([stage, filter?.text, count?.matched, count?.done]);
    }
  }
  return { ...real, Stages: Watched };
});

const shownViews: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  made.hosts.length = 0;
  made.load.mockReset();
  made.take.mockReset();
  made.counted.mockReset();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const LINES = {
  ...fileOf(Array.from({ length: 1_000 }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1 }))),
  name: 'numbers.jsonl',
};
const STAGES: Stage[] = [
  { id: 1, text: 'odd == true' },
  { id: 2, parent: 1, text: 'n > 100' },
];

/** A page on the top of the container, which has two stages. */
async function show() {
  const shown = await showView({ samples: [LINES] });
  shownViews.push(shown);
  await drawn(shown);
  const { session, backend } = shown;
  const place = session.place as TabPlace;
  place.stages = STAGES;
  const top = async (number: string) => {
    await until(() => shown.numbers()[0] === number, `record ${number} on top`);
    await settle();
  };
  const goTo = async (number: number) => {
    session.goTo({ number });
    await top(String(number));
  };
  return { ...shown, place, top, goTo, host: made.hosts[0] as StageHost, chains: noteChains(backend) };
}

it('a stage opens at its own place', async () => {
  const { session, place, host, chains, top, goTo, backend } = await show();
  expect(host.place).toBe(place);
  await goTo(301);
  await session.setFilter('n >= 300');
  expect(await host.open(place, 1)).toBe(true);
  expect(chains.at(-1)).toEqual({ mode: 'filter', text: '', within: [{ text: 'odd == true' }] });
  expect(place).toMatchObject({ stage: 1, draft: '', isDraft: false, filter: { text: '' } });
  // It was never shown.
  await top('2');
  await goTo(502);

  // The same one again, because its chain is another one: the filter in the bar stays.
  await session.setFilter('n < 900');
  place.stages = [{ id: 1, text: 'odd != false' }, STAGES[1] as Stage];
  expect(await host.open(place, 1)).toBe(true);
  expect(chains.at(-1)).toEqual({
    ...{ mode: 'filter', text: 'n < 900' },
    within: [{ text: 'odd != false' }],
  });
  await top('502');
  expect(place).toMatchObject({ stage: 1, draft: 'n < 900', isDraft: false, filter: { text: 'n < 900' } });

  // One that cannot be opened: everything stays.
  const { windows } = place;
  const { reply } = backend;
  backend.reply = ({ op }) => (op === 'view.open' ? { ...failure('regex', 'No.'), link: 1 } : undefined);
  expect(await host.open(place, 2)).toBe(false);
  expect(place).toMatchObject({ windows, stage: 1, draft: 'n < 900', filter: { text: 'n < 900' } });
  expect(session.notice).toBe('No.');
  backend.reply = reply;

  expect(await host.open(place, null)).toBe(true);
  expect(chains.at(-1)).toBeNull();
  expect(place).toMatchObject({ stage: null, filter: null, count: null });
  await top('301');
  await host.open(place, 1);
  await top('502');
});

it('a stage whose record is gone opens at its share', async () => {
  const { place, host, goTo, numbers } = await show();
  await goTo(101);
  place.left.set(1, { anchor: { id: '99999999', line: 0, px: 0 }, fraction: 0.5 });
  expect(await host.open(place, 1)).toBe(true);
  await until(() => Number(numbers()[0]) > 450, 'the middle');
  expect(Number(numbers()[0])).toBeLessThan(550);
});

it('what is typed while a stage is being opened stays', async () => {
  const { session, place, host, backend } = await show();
  session.draftFilter('typed before');
  const { reply } = backend;
  backend.reply = (message) => (message.op === 'view.open' ? 'hold' : reply(message));
  const opened = host.open(place, null);
  session.draftFilter('n <');
  backend.release();
  expect(await opened).toBe(true);
  expect(place.draft).toBe('n <');

  noteChains(backend);
  const { reply: noted } = backend;
  backend.reply = (message) => {
    noted(message);
    return message.op === 'view.open' ? 'hold' : undefined;
  };
  const other = host.open(place, 1);
  session.draftFilter('n < 5');
  backend.release();
  expect(await other).toBe(true);
  expect(place).toMatchObject({ stage: 1, draft: 'n < 5', isDraft: true, filter: { text: '' } });
});

it('a filter that is entered while a stage is being opened is for that stage', async () => {
  const { session, place, host, backend, chains } = await show();
  await session.setFilter('n > 500');
  const { reply } = backend;
  const within = [{ text: 'odd == true' }];
  /** Goes to a stage, and does something before the answer has come. */
  const meanwhile = async (run: () => Promise<boolean>) => {
    backend.reply = (message) => {
      reply(message);
      return message.op === 'view.open' ? 'hold' : undefined;
    };
    const opened = host.open(place, 1);
    const done = run();
    backend.release();
    backend.reply = reply;
    expect(await opened).toBe(false);
    expect(await done).toBe(true);
    await settle();
  };

  await meanwhile(() => session.enterFilter(' n < 50 '));
  expect(chains.at(-1)).toEqual({ mode: 'filter', text: 'n < 50', within });
  expect(place).toMatchObject({ stage: 1, draft: 'n < 50', isDraft: false, filter: { text: 'n < 50' } });

  // `Enter` in an empty bar.
  await host.open(place, null);
  await meanwhile(() => session.enterFilter(''));
  expect(chains.at(-1)).toEqual({ mode: 'filter', text: '', within });
  expect(place).toMatchObject({ stage: 1, draft: '', filter: { text: '' } });

  // The filter of the stage that is left is not a part of what is added.
  await host.open(place, null);
  await session.setFilter('n > 500');
  await meanwhile(() => session.useCondition('n < 50', true));
  expect(place).toMatchObject({ stage: 1, draft: 'n < 50', filter: { text: 'n < 50' } });
  expect(session.notice).toBeNull();
});

it('a stage that is chosen while a filter is on its way takes its place', async () => {
  const { session, place, host, backend } = await show();
  const { reply } = backend;
  /** Opens a stage while a filter is being applied. */
  const instead = async (stage: number) => {
    backend.reply = (message) => {
      reply(message);
      return message.op === 'view.open' ? 'hold' : undefined;
    };
    const applied = session.setFilter('n < 50');
    const opened = host.open(place, stage);
    backend.release();
    backend.reply = reply;
    expect(await applied).toBe(false);
    expect(await opened).toBe(true);
    await settle();
  };
  await instead(1);
  expect(place).toMatchObject({ stage: 1, draft: '', filter: { text: '' } });
  expect(session.notice).toBeNull();
  // The same stage again: the text still stands in the bar, and was not applied.
  await instead(1);
  expect(place).toMatchObject({ stage: 1, draft: 'n < 50', isDraft: true, filter: { text: '' } });
  expect(session.notice).toBe(filterBar.notAppliedReopened);
});

it('each count is told', async () => {
  const { session, place, host, backend } = await show();
  // The demo server counts at once, so the count is there before the answer is read.
  await host.open(place, 1);
  expect(made.counted.mock.calls).toEqual([[[1, '', 500, true]]]);
  const seen: number[] = [];
  session.on('count', () => seen.push(made.counted.mock.calls.length));
  backend.push({ ...place.count, ev: 'view.count', matched: 501 });
  expect(made.counted.mock.lastCall).toEqual([[1, '', 501, true]]);
  await session.setFilter('n < 50');
  await settle();
  expect(made.counted.mock.lastCall).toEqual([[1, 'n < 50', 25, true]]);
  // Before the panels hear of it.
  expect(seen[0]).toBe(2);
});

it('show in context goes to the stage above', async () => {
  const { session, place, host, line, top, chains, goTo } = await show();
  await host.open(place, 2);
  await top('102');
  await goTo(502);
  await session.setFilter('n >= 501');
  await top('502');
  // The filter in the bar hides the neighbours first, then a stage at a time.
  for (const [stage, within] of [
    [2, 2],
    [1, 1],
    [null, 0],
  ] as const) {
    await session.showInContext(line(0));
    await settle();
    expect(place).toMatchObject({ stage, draft: '' });
    expect(place.anchor?.id).toBe(line(0).id);
    const spec = chains.at(-1);
    expect(spec && 'within' in spec ? spec.within?.length : 0).toBe(within);
    await top('502');
  }
  expect(place.filter).toBeNull();
});

it('the tree is asked for when the view is gone', async () => {
  const { session, place, backend, host } = await show();
  expect(made.load.mock.calls).toEqual([[place, false]]);
  await host.open(place, 1);
  await settle();
  expect(made.load).toHaveBeenCalledTimes(1);

  await session.reload(place.file);
  await until(() => place.windows !== null, 'the view');
  expect(made.load.mock.calls.slice(1)).toEqual([[place, false]]);

  // Another tab reads the file again. Here a request about the old view fails.
  for (const tab of backend.server.tabs) tab.views.clear();
  backend.push({ ev: 'files.updated', files: session.files.map(({ info }) => info) });
  await until(() => made.load.mock.calls.length === 3, 'the third question');
  expect(made.load.mock.calls[2]).toEqual([place, false]);

  await until(() => place.windows !== null, 'the view');
  backend.lose();
  await until(() => made.load.mock.calls.length === 4, 'the fourth question');
  expect(made.load.mock.calls[3]).toEqual([place, false]);
  await until(() => place.windows !== null, 'the view');
});

it('a tree of another tab reaches its place', async () => {
  const { place, backend, host } = await show();
  const { id } = place.file.info;
  backend.push({ ev: 'stages.updated', file: id, container: ['7'], stages: [] });
  backend.push({ ev: 'stages.updated', file: id + 1, container: [], stages: [] });
  expect(made.take).not.toHaveBeenCalled();
  backend.push({ ev: 'stages.updated', file: id, container: [], stages: STAGES });
  expect(made.take.mock.calls).toEqual([[place, STAGES]]);
  expect(host.placeOf(id, [])).toBe(place);
  expect(host.placeOf(id, ['7'])).toBeNull();
  expect(host.placeOf(id + 1, [])).toBeNull();
});

it('a change of the tree is told and noticed', async () => {
  const { session, place, host } = await show();
  const told: string[] = [];
  for (const topic of ['stages', 'filter', 'notice']) session.on(topic, () => told.push(topic));
  host.changed(place);
  expect(told).toEqual(['stages', 'filter']);
  host.changed({ ...place } as TabPlace);
  expect(told).toHaveLength(2);
  host.tell('A word');
  expect([session.notice, told.at(-1)]).toEqual(['A word', 'notice']);
  expect(session.active).toMatchObject({ isMoved: false });
  host.moved();
  expect(session.active).toMatchObject({ isMoved: true });
});

it('a lost connection does not speak of a filter where none stood', async () => {
  const { session, place, host, backend } = await show();
  await host.open(place, 1);
  await settle();
  place.isBroken = true; // so that the empty text opens the view again
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const removed = session.setFilter('');
  backend.lose();
  expect(await removed).toBe(false);
  expect(session.notice).toBeNull();
});

// -------------------------------------------------------------- the demo server

const [NUMBERS, OTHER] = ['/numbers.jsonl', '/other.jsonl'];
const SAMPLES = [LINES, { ...LINES, name: 'other.jsonl' }];

it('a refusal names its link', async () => {
  const server = new DemoServer({ samples: SAMPLES });
  const { ask } = connect(server);
  const fields = { file: 1, container: [], spec: { mode: 'filter' as const, text: 'n == 1' } };
  for (const link of [0, undefined]) {
    vi.spyOn(server.fields, 'forFilter').mockImplementation(() => {
      throw new Refusal('filter', 'No.', { start: 1, end: 2 }, link);
    });
    const error = await ask('view.open', fields).then(
      () => null,
      (refused: object) => refused,
    );
    expect(error).toEqual({
      ...{ ev: 'error', re: expect.any(Number), code: 'filter', message: 'No.' },
      ...{ span: { start: 1, end: 2 }, ...(link !== undefined && { link }) },
    });
  }
});

it('a text without stages is a condition as before', () => {
  expect(conditionOf(' ', [])).toBeNull();
  expect(conditionOf('n == 1', [])?.highlights).toEqual([]);
  expect(() => conditionOf('n ==', [])).toThrow(
    expect.objectContaining({ code: 'filter', span: { start: 4, end: 4 }, link: undefined }),
  );
  expect(() => conditionOf('x'.repeat(1024 * 1024 + 1), [])).toThrow(filters.tooLong);
});

it('a file that is closed has no trees', async () => {
  const server = new DemoServer({ samples: SAMPLES });
  const forget = vi.spyOn(server.stages, 'forget');
  await connect(server).ask('file.close', { file: 2 });
  expect(forget).toHaveBeenCalledExactlyOnceWith(2);
});

it('a save goes through the trees', async () => {
  const tree: SessionStage[] = [{ id: 1, text: 'n > 1', fraction: 0.5 }];
  const place = (file: string, step: string | null, more: Partial<SessionPlace> = {}): SessionPlace => ({
    ...{ file, container: step === null ? [] : [step], fraction: 0 },
    ...more,
  });
  const before = [
    place(NUMBERS, 'a', { stages: tree }),
    place(NUMBERS, 'b'),
    place(NUMBERS, 'c', { stages: tree }),
    place(NUMBERS, 'd', { stages: tree }),
    place(OTHER, 'e'),
  ];
  const server = new DemoServer({
    samples: SAMPLES,
    sessions: [
      { name: 'work', files: [NUMBERS, OTHER], state: 'open', view: { active: NUMBERS, places: before } },
    ],
  });
  const { stages } = server;
  const order: string[] = [];
  vi.spyOn(stages, 'fill').mockImplementation((view) => {
    order.push('fill');
    return { ...view, places: view.places.map((one) => ({ ...one, fraction: 0.25 })) };
  });
  // Nobody has this list any more.
  vi.spyOn(stages, 'putInto').mockImplementation((one) => {
    order.push('putInto');
    const { stages: _, ...rest } = one;
    return one.container[0] === 'd' ? rest : one;
  });
  const missing = [place(OTHER, 'f', { stages: tree }), place('/closed.jsonl', null, { stages: tree })];
  vi.spyOn(stages, 'addMissing').mockImplementation((places) => {
    order.push('addMissing');
    return [...places, ...missing];
  });
  const { ask } = connect(server);
  const places = [place(NUMBERS, null), place(NUMBERS, 'a'), place('/unknown.jsonl', null)];
  await ask('session.save', { view: { active: NUMBERS, places } });
  expect(order).toEqual(['fill', ...before.map(() => 'putInto'), 'addMissing']);
  const saved = server.sessions.opened?.view.places;
  expect(saved).toEqual([
    place(NUMBERS, null, { fraction: 0.25 }),
    place(NUMBERS, 'a', { fraction: 0.25 }),
    // A list with a tree that the tab does not name stays, and one without goes.
    place(NUMBERS, 'c', { stages: tree }),
    // As does a file that it does not name.
    place(OTHER, 'e'),
    place(OTHER, 'f', { stages: tree }),
  ]);
});
