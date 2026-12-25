// @vitest-environment happy-dom
// Filters in the session: the page on the demo server, with the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { startApp } from '../src/app.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import type { FileTab, Place } from '../src/files.ts';
import { applyFilter } from '../src/filterbar.ts';
import type { Stage } from '../src/protocol/index.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { noteChains, putOnStage } from './chains.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const shownViews: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of shownViews.splice(0)) client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** `count` lines: the numbers from 0 in `n`, and `odd`. */
const numbered = (count: number, name = 'numbers.jsonl'): SampleFile => ({
  ...fileOf(Array.from({ length: count }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1 }))),
  name,
});
/** A document with two lists. */
const LISTS: SampleFile = {
  ...{ dir: '/', name: 'lists.json', kind: 'json', sizeLabel: '' },
  content: [
    { key: 'a', value: '[1, 2, 3, 4]' },
    { key: 'b', value: '[5, 6]' },
  ],
};

async function show(
  samples: SampleFile[] = [numbered(1_000)],
  options: DemoOptions = {},
  prepare?: (backend: TestBackend) => void,
) {
  const shown = await showView({ samples, ...options }, {}, prepare);
  shownViews.push(shown);
  await drawn(shown);
  const { session, backend } = shown;
  const topics: string[] = [];
  for (const topic of ['filter', 'count', 'history', 'notice']) session.on(topic, () => topics.push(topic));
  backend.sent.length = 0;
  return {
    ...shown,
    topics,
    filters: () => backend.requests('view.open').map(({ spec }) => spec && 'text' in spec && spec.text),
    history: async () => (await session.history()).map(({ text }) => text),
    file: (index: number) => session.files[index] as FileTab,
    /** The count of the place on screen has ended. */
    counted: () => until(() => session.place?.count?.done === true, 'the end of the count'),
  };
}

const viewOf = (place: Place) => place.windows?.view.id;

it('a filter keeps the top record', async () => {
  const shown = await show();
  const { session, numbers, texts } = shown;
  session.goTo({ number: 101 });
  await until(() => numbers()[0] === '101', 'the jump');
  expect(await session.setFilter(' n >= 100 ')).toBe(true);
  await drawn(shown);
  expect(numbers()[0]).toBe('101');
  expect(session.place).toMatchObject({ filter: { text: 'n >= 100' }, isDraft: false, refused: null });

  expect(await session.setFilter('n > 120')).toBe(true);
  await until(() => numbers()[0] === '122', 'the next match');
  expect(await session.setFilter('n == 49')).toBe(true);
  await until(() => numbers()[0] === '50', 'the last match before');
  expect(texts()).toHaveLength(1);
});

it('a refused filter leaves the records', async () => {
  const shown = await show();
  const { session, numbers, notices, history } = { notices: vi.fn(), ...shown };
  await session.setFilter('odd == true');
  await until(() => numbers()[0] === '2', 'the matches');
  await settle();
  const windows = session.place?.windows;
  const before = await history();
  session.on('notice', notices);
  expect(await session.setFilter('  level ==')).toBe(false);
  expect(session.place?.windows).toBe(windows);
  expect(numbers()[0]).toBe('2');
  expect(session.place).toMatchObject({
    draft: '  level ==',
    filter: { text: 'odd == true' },
    isDraft: true,
    // In the text as it was typed.
    refused: { message: 'Expected a value after "=="', start: 10, end: 10 },
  });
  expect(await history()).toEqual(before);
  expect(notices).not.toHaveBeenCalled(); // the filter bar tells it
});

it('typing takes the refusal away', async () => {
  const { session, topics } = await show();
  await session.setFilter('level ==');
  topics.length = 0;
  session.draftFilter('level == ');
  expect(session.place).toMatchObject({ refused: null, isDraft: true, draft: 'level == ', filter: null });
  expect(topics).toEqual(['filter']);
  session.draftFilter('  ');
  expect(session.place?.isDraft).toBe(false);
});

it('an empty text removes the filter', async () => {
  const shown = await show();
  const { session, history, numbers, counted, filters } = shown;
  await session.setFilter('odd == true');
  await counted();
  await settle();
  expect(await session.setFilter('  ')).toBe(true);
  await until(() => numbers()[1] === '3', 'all records');
  expect(session.place).toMatchObject({ filter: null, count: null, isDraft: false });
  expect(await history()).toEqual(['odd == true']);
  expect(filters()).toEqual(['odd == true', null]);
});

it('the last of two filters wins', async () => {
  const { session, backend, numbers, history } = await show();
  const holding: string[] = [];
  backend.reply = (message) => {
    if (message.op !== 'view.open') return undefined;
    holding.push('open');
    return holding.length === 1 ? 'hold' : undefined;
  };
  const first = session.setFilter('n == 7');
  const second = session.setFilter('n == 9');
  expect(await second).toBe(true);
  const kept = session.place?.windows;
  backend.release();
  expect(await first).toBe(false);
  await until(() => numbers()[0] === '10', 'the second');
  await settle();
  expect(session.place).toMatchObject({ filter: { text: 'n == 9' }, windows: kept });
  // The view of before, and the one that came too late.
  expect(
    backend
      .requests('view.close')
      .map(({ view }) => view)
      .toSorted(),
  ).toEqual([1, 3]);
  expect(viewOf(session.place as Place)).toBe(2);
  expect(await history()).toEqual(['n == 9']);
});

it('each container has its own filter', async () => {
  const shown = await show([LISTS]);
  const { session, backend, counted, texts } = shown;
  const id = (index: number) => backend.server.file(1).root.record(index).id;
  await session.setFilter('len(.) > 2');
  await counted();
  session.draftFilter('len(.)');
  const root = session.place as Place;
  expect(root).toMatchObject({ count: { matched: 1, total: 2 } });

  session.zoomTo([id(1)]);
  expect(session.place).toMatchObject({ filter: null, draft: '', count: null, isDraft: false });
  await until(() => Boolean(session.place?.windows), 'the list');
  expect(await session.setFilter('. == 6')).toBe(true);
  await counted();
  await until(() => texts().join() === '6', 'the item');
  expect(session.place?.count).toMatchObject({ matched: 1, checked: 2 });

  session.up();
  expect(session.place).toBe(root);
  expect(root).toMatchObject({
    ...{ filter: { text: 'len(.) > 2' }, draft: 'len(.)', isDraft: true },
    count: { matched: 1, total: 2 },
  });
});

describe('a count', () => {
  const stepped = async (samples?: SampleFile[]) => {
    const step = new Stepper();
    return { step, ...(await show(samples, { filtering: { records: 100, step } })) };
  };

  it('a stopped count starts again', async () => {
    const { session, step, file, numbers } = await stepped([numbered(1_000), numbered(10, 'other.jsonl')]);
    await session.setFilter('odd == true');
    step.next();
    await until(() => session.place?.count?.checked === 100, 'the first step');
    session.stopCount();
    await until(() => session.place?.count?.cancelled === true, 'the stop');
    const before = viewOf(session.place as Place);

    session.activate(file(1));
    await until(() => Boolean(session.place?.windows), 'the other file');
    session.activate(file(0));
    expect(session.place?.filter?.text).toBe('odd == true');
    await until(() => viewOf(session.place as Place) !== before, 'a new view');
    expect(session.place?.count?.cancelled).toBeUndefined();
    while (!session.place?.count?.done) {
      step.next();
      await settle();
    }
    expect(session.place.count).toMatchObject({ matched: 500, checked: 1_000 });
    expect(numbers()[0]).toBe('2');
  });

  it('that was stopped starts again with "Try again"', async () => {
    const { session, step } = await stepped();
    await session.setFilter('odd == true');
    session.stopCount();
    await until(() => session.place?.count?.cancelled === true, 'the stop');
    session.tryAgain();
    await until(() => session.place?.count?.cancelled === undefined, 'a new count');
    step.next();
    await until(() => (session.place?.count?.checked ?? 0) >= 100, 'the first step');
  });

  it('that comes before its view is known is kept', async () => {
    // The demo sends the first count in the same turn as the answer.
    const { session, topics } = await stepped();
    await session.setFilter('odd == true');
    expect(session.place?.count).toMatchObject({ view: 2, checked: 0, done: false });
    expect(topics).toContain('count');
  });

  it('of an older view is dropped', async () => {
    const { session, backend } = await stepped();
    await session.setFilter('odd == true');
    const old = session.place?.count;
    await session.setFilter('odd == false');
    const { count } = session.place as Place;
    expect(count?.view).toBe(3);
    backend.push({ ev: 'view.count', ...old, matched: 77 });
    expect(session.place?.count).toBe(count);
  });
});

describe('a newer filter on its way is not thrown away', () => {
  /** `odd == true` is applied, and the answer to the next filter is held back. */
  const holding = async (samples?: SampleFile[]) => {
    const step = new Stepper();
    const shown = await show(samples, { filtering: { records: 100, step } });
    await shown.session.setFilter('odd == true');
    await settle();
    const hold = () => {
      shown.backend.reply = (message) => (message.op === 'view.open' ? 'hold' : undefined);
      return shown.session.setFilter('n > 5');
    };
    return { ...shown, hold };
  };

  it('when the user comes back to a stopped count', async () => {
    const { session, backend, file, filters, hold, numbers } = await holding([
      numbered(500),
      numbered(10, 'other.jsonl'),
    ]);
    session.stopCount();
    await until(() => session.place?.count?.cancelled === true, 'the stop');
    session.activate(file(1));
    await until(() => Boolean(session.place?.windows), 'the other file');
    session.activate(file(0));
    await until(() => session.place?.count?.cancelled === undefined, 'the new count');
    session.stopCount();
    await until(() => session.place?.count?.cancelled === true, 'the second stop');

    const newer = hold();
    session.activate(file(1));
    session.activate(file(0));
    await until(() => numbers()[0] === '2', 'the records of before');
    backend.release();
    expect(await newer).toBe(true);
    expect(session.place?.filter?.text).toBe('n > 5');
    await until(() => numbers()[0] === '7', 'the newer filter');
    expect(filters().at(-1)).toBe('n > 5');
  });

  it('when four other places are shown before the answer', async () => {
    const others = [1, 2, 3, 4, 5].map((n) => numbered(10, `${n}.jsonl`));
    const { session, backend, file, hold, topics } = await holding([numbered(500), ...others]);
    topics.length = 0;
    const newer = hold();
    backend.reply = () => undefined;
    for (const n of [1, 2, 3, 4, 5]) {
      session.activate(file(n));
      await until(() => Boolean(session.place?.windows), 'the other file');
    }
    // Of the others only as many stay open as ever.
    expect(session.files.map(({ place }) => place.windows !== null)).toEqual([
      true,
      false,
      false,
      true,
      true,
      true,
    ]);
    backend.release();
    expect(await newer).toBe(true);
    session.activate(file(0));
    expect(session.place?.filter?.text).toBe('n > 5');
    expect(topics).not.toContain('notice');
  });

  it('by "Try again" after a fault', async () => {
    const { session, backend, filters, hold } = await holding();
    backend.push({ ...failure('internal'), view: viewOf(session.place as Place) });
    expect(session.place?.isBroken).toBe(true);
    const newer = hold();
    session.tryAgain();
    backend.release();
    expect(await newer).toBe(true);
    expect(session.place).toMatchObject({ filter: { text: 'n > 5' }, isBroken: false });
    expect(filters()).toEqual(['odd == true', 'n > 5']);
  });
});

it('add joins with parentheses', async () => {
  const { session, history, filters } = await show();
  await session.setFilter('n == 1 or n == 2');
  session.draftFilter('something else');
  expect(await session.useCondition('odd', true)).toBe(true);
  expect(session.place).toMatchObject({
    ...{ filter: { text: '(n == 1 or n == 2) and odd' }, draft: '(n == 1 or n == 2) and odd' },
  });
  expect(await session.useCondition('odd', false)).toBe(true);
  expect(filters().at(-1)).toBe('odd');
  await session.setFilter('');
  await session.useCondition('n > 5', true);
  expect(filters().at(-1)).toBe('n > 5');
  await settle();
  expect((await history())[0]).toBe('n > 5');
});

describe('show in context', () => {
  it('show in context keeps the row where it is', async () => {
    const shown = await show();
    const { session, view, wheel, line, y, numbers, rows } = shown;
    await session.setFilter('odd == true');
    session.goTo({ number: 402 });
    await until(() => numbers()[0] === '402', 'the jump');
    wheel(20);
    await settle();
    const at = rows().findIndex((_, index) => y(line(index)) === 200);
    const target = line(at);
    const number = numbers()[at];
    const flash = vi.spyOn(view, 'flash');
    // What is on screen in between: the line never moves.
    const places: number[] = [];
    session.on('frame', () => places.push(y(target)));

    await session.showInContext(target);
    await drawn(shown);
    expect(session.place).toMatchObject({ filter: null, draft: '', count: null });
    expect(y(target)).toBe(200);
    expect(new Set(places)).toEqual(new Set([200]));
    const now = numbers().indexOf(number ?? '');
    expect(numbers()[now + 1]).toBe(String(Number(number) + 1));
    expect(flash).toHaveBeenCalledExactlyOnceWith(target.id);
  });

  it('at the start of the file the records above are fewer', async () => {
    const shown = await show();
    const { session, line, y } = shown;
    await session.setFilter('n > 2');
    await until(() => shown.numbers()[0] === '4', 'the filter');
    const target = line(5);
    expect(y(target)).toBe(5 * LINE);
    await session.showInContext(target);
    await drawn(shown);
    expect(y(target)).toBe(5 * LINE);
    expect(shown.numbers()[0]).toBe('4');
  });

  it('what is typed meanwhile stays', async () => {
    const shown = await show();
    const { session, backend, line } = shown;
    await session.setFilter('odd == true');
    await drawn(shown);
    session.draftFilter('odd == tru');
    backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    const shownInContext = session.showInContext(line(3));
    await until(() => backend.requests('view.open').at(-1)?.spec === null, 'the new view');
    await settle();
    session.draftFilter('n > 5');
    backend.release();
    await shownInContext;
    expect(session.place).toMatchObject({ filter: null, draft: 'n > 5', isDraft: true });
  });

  it('a record that is gone leads to its place', async () => {
    const shown = await show();
    const { session, backend, line, view } = shown;
    await session.setFilter('odd == true');
    await drawn(shown);
    const flash = vi.spyOn(view, 'flash');
    // The file is another one now: only the first record is known.
    const known = session.place?.windows?.record(line(0).id);
    backend.reply = (message) => {
      if (message.op !== 'view.window' || !message.inclusive) return undefined;
      return 'id' in message.from ? failure('bad_id') : { records: [known], end: null, checked: 0, rev: 0 };
    };
    await session.showInContext(line(3));
    await drawn(shown);
    expect(session.place?.filter).toBeNull();
    expect(flash).not.toHaveBeenCalled();
  });
});

it('a lost connection filters again', async () => {
  const { session, client, backend, history, numbers, filters } = await show();
  await session.setFilter('odd == true');
  await until(() => numbers()[0] === '2', 'the matches');
  await settle();
  const old = session.place?.windows;
  backend.sent.length = 0;
  backend.lose();
  await until(() => client.state === 'open' && Boolean(session.place?.windows), 'the new view');
  await until(() => session.place?.count?.done === true, 'the new count');
  expect(session.place?.windows).not.toBe(old);
  expect(session.place?.filter?.text).toBe('odd == true');
  expect(filters()).toEqual(['odd == true']);
  expect(backend.count('prefs.set')).toBe(0);
  expect(await history()).toEqual(['odd == true']);
  expect(numbers()[0]).toBe('2');
});

it('a zoomed container knows how far its index is', async () => {
  const { session, backend } = await show([LISTS], {}, (backend) => {
    // As if the list were still being read.
    const view = { id: 77, kind: 'list', records: null, start: 9, end: null };
    backend.reply = (message) =>
      message.op === 'view.open' && message.container.length > 0 ? { view } : undefined;
  });
  expect(session.place?.indexed).toBe(1);
  const container = [backend.server.file(1).root.record(0).id];
  session.zoomTo(container);
  await until(() => Boolean(session.place?.windows), 'the list');
  expect(session.place?.indexed).toBeNull();
  const told = vi.fn();
  session.on('index', told);
  const progress = { ev: 'index.progress', file: 1, container, records: 5, done: false };
  backend.push({ ...progress, bytes: 400 });
  expect(session.place?.indexed).toBeNull();
  backend.push({ ...progress, bytes: 400, size: 1_000 });
  expect(session.place?.indexed).toBe(0.4);
  expect(told).toHaveBeenCalledTimes(2);
  backend.push({ ...progress, bytes: 1_000, done: true });
  expect(session.place?.indexed).toBe(1);
});

describe('a fault', () => {
  it('a fault can be tried again', async () => {
    const { session, backend, topics, numbers, filters } = await show();
    await session.setFilter('odd == true');
    await until(() => numbers()[0] === '2', 'the matches');
    const view = viewOf(session.place as Place);
    topics.length = 0;
    backend.push({ ...failure('internal', 'Something went wrong while filtering'), view });
    expect(session.place?.isBroken).toBe(true);
    // The data view tells it, not a message that goes away.
    expect(topics).toEqual(['filter']);
    session.tryAgain();
    await until(() => viewOf(session.place as Place) !== view, 'a new view');
    expect(session.place).toMatchObject({ isBroken: false, filter: { text: 'odd == true' } });
    expect(filters()).toEqual(['odd == true', 'odd == true']);
    session.tryAgain(); // nothing is wrong any more
    expect(filters()).toHaveLength(2);
  });

  it('of a window is one too', async () => {
    const { session, backend, topics } = await show();
    await session.setFilter('odd == true');
    await settle();
    topics.length = 0;
    backend.reply = ({ op }) => (op === 'view.window' ? failure('internal') : undefined);
    session.place?.windows?.seek({ fraction: 0.5 }, 1, () => {});
    await until(() => session.place?.isBroken === true, 'the fault');
    expect(topics).not.toContain('notice');
  });

  it('of a view that is not open any more concerns nobody', async () => {
    const { session, backend, topics } = await show();
    await session.setFilter('odd == true');
    await settle();
    topics.length = 0;
    backend.push({ ...failure('internal'), view: 1 });
    expect(session.place?.isBroken).toBe(false);
    expect(topics).toEqual([]);
  });
});

it('a filter that no longer opens is dropped', async () => {
  const { session, backend, numbers, file, filters, notice } = { notice: vi.fn(), ...(await show()) };
  await session.setFilter('odd == true');
  await until(() => numbers()[0] === '2', 'the matches');
  session.on('notice', notice);
  backend.reply = (message) =>
    message.op === 'view.open' && message.spec
      ? { ev: 'error', re: message.id, code: 'filter', message: 'No.', span: { start: 0, end: 3 } }
      : undefined;
  await session.reload(file(0));
  await until(() => numbers()[1] === '3', 'all records');
  expect(filters()).toEqual(['odd == true', 'odd == true', null]);
  expect(session.place).toMatchObject({
    ...{ filter: null, draft: 'odd == true', isDraft: true, count: null },
    refused: { message: 'No.', start: 0, end: 3 },
  });
  expect(notice).not.toHaveBeenCalled();
});

it('a filter that is dropped leaves what was typed since', async () => {
  const { session, backend, file } = await show();
  await session.setFilter('odd == true');
  session.draftFilter('n > 5');
  backend.reply = (message) =>
    message.op === 'view.open' && message.spec ? failure('filter', 'This filter is too long') : undefined;
  await session.reload(file(0));
  await until(() => Boolean(session.place?.windows), 'all records');
  expect(session.place).toMatchObject({ filter: null, draft: 'n > 5', refused: null });
  expect(session.notice).toBe('This filter is too long');
});

it('a fault of a panel is not taken for one of the filter', async () => {
  const { session } = await show();
  session.on('filter', () => {
    if (session.place?.filter) throw new Error('a panel');
  });
  await expect(session.setFilter('odd == true')).rejects.toThrow('a panel');
  expect(session.place).toMatchObject({ filter: { text: 'odd == true' }, refused: null });
});

it('the same filter again opens nothing', async () => {
  const { session, filters, history } = await show();
  await session.setFilter('odd == true');
  await session.setFilter('n > 5');
  await session.setFilter('odd == true');
  expect(await session.setFilter(' odd == true')).toBe(true);
  expect(filters()).toHaveLength(3);
  await settle();
  expect(await history()).toEqual(['odd == true', 'n > 5']);
});

it('the applied filter again calls a newer one back', async () => {
  const { session, backend } = await show();
  await session.setFilter('odd == true');
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const newer = session.setFilter('n > 5');
  expect(await session.setFilter('odd == true')).toBe(true);
  backend.release();
  expect(await newer).toBe(false);
  expect(session.place?.filter?.text).toBe('odd == true');
});

it('a refusal of a text that was changed meanwhile is not shown', async () => {
  const { session } = await show();
  const applied = session.setFilter('n >');
  session.draftFilter('n > 5');
  expect(await applied).toBe(false);
  expect(session.place).toMatchObject({ refused: null, draft: 'n > 5', filter: null });
});

it('what is typed while a filter is applied stays', async () => {
  const { session } = await show();
  const applied = session.setFilter('n > 5');
  session.draftFilter('n > 55');
  expect(await applied).toBe(true);
  expect(session.place).toMatchObject({ draft: 'n > 55', filter: { text: 'n > 5' }, isDraft: true });
});

describe('a filter that got lost says so', () => {
  const LOST = 'The filter was not applied: the connection to bigjson was lost.';
  const AGAIN = 'The filter was not applied, because the records were opened again. Press Enter to apply it.';
  const held = async () => {
    const shown = await show();
    await shown.session.setFilter('odd == true');
    await settle();
    shown.topics.length = 0;
    const hold = () => {
      shown.backend.reply = (message) => (message.op === 'view.open' ? 'hold' : undefined);
      return shown.session.setFilter('n > 5');
    };
    return { ...shown, hold, notices: () => shown.topics.filter((topic) => topic === 'notice').length };
  };
  /** The text still stands in the input, and is no mistake of the user. */
  const LEFT = { filter: { text: 'odd == true' }, draft: 'n > 5', isDraft: true, refused: null };

  it('while the connection is away', async () => {
    const { session, client, backend, notices } = await held();
    backend.lose();
    expect(client.state).toBe('reconnecting');
    expect(await session.setFilter('n > 5')).toBe(false);
    expect([session.notice, notices()]).toEqual([LOST, 1]);
    expect(session.place).toMatchObject(LEFT);
  });

  it('when the connection breaks before the answer', async () => {
    const { session, backend, hold, notices } = await held();
    const lost = hold();
    backend.lose();
    expect(await lost).toBe(false);
    expect([session.notice, notices()]).toEqual([LOST, 1]);
    expect(session.place).toMatchObject(LEFT);
  });

  it('when the file is reloaded before the answer', async () => {
    const { session, backend, hold, notices, file } = await held();
    const lost = hold();
    const reloaded = session.reload(file(0));
    await reloaded;
    backend.release();
    expect(await lost).toBe(false);
    await until(() => Boolean(session.place?.windows), 'the view of before');
    expect([session.notice, notices()]).toEqual([AGAIN, 1]);
    expect(session.place).toMatchObject(LEFT);
  });

  it('and a filter that was to be removed is told as that', async () => {
    const { session, client, backend, file } = await held();
    const NOT_REMOVED = 'The filter was not removed';
    backend.reply = (message) => (message.op === 'view.open' ? 'hold' : undefined);
    const lost = session.setFilter(' ');
    await session.reload(file(0));
    backend.release();
    expect(await lost).toBe(false);
    expect(session.notice).toBe(
      `${NOT_REMOVED}, because the records were opened again. Press Enter to remove it.`,
    );
    expect(session.place).toMatchObject({ filter: { text: 'odd == true' }, isDraft: true, refused: null });
    await until(() => Boolean(session.place?.windows), 'the view');
    backend.lose();
    expect(client.state).toBe('reconnecting');
    expect(await session.setFilter('')).toBe(false);
    expect(session.notice).toBe(`${NOT_REMOVED}: the connection to bigjson was lost.`);
  });

  it('but not when there was none to remove', async () => {
    const { session, backend } = await show();
    backend.lose();
    await session.setFilter('');
    expect(session.notice).toBeNull();
  });

  it('but not when a newer one took its place', async () => {
    const { session, backend, hold, notices } = await held();
    const older = hold();
    backend.reply = () => undefined;
    expect(await session.setFilter('n > 7')).toBe(true);
    const again = hold();
    expect(await session.setFilter('n > 7')).toBe(true); // that of the view on screen
    const third = hold();
    backend.reply = () => undefined;
    await session.showInContext({ id: '0', key: '[]', path: [], kind: 'compact' });
    backend.release();
    expect([await older, await again, await third]).toEqual([false, false, false]);
    expect(notices()).toBe(0);
  });

  it('nor when it was refused, or its file was closed', async () => {
    const { session, backend, hold, notices, file } = await held();
    expect(await session.setFilter('n >')).toBe(false);
    const lost = hold();
    const closed = session.close(file(0));
    await closed;
    backend.release();
    expect(await lost).toBe(false);
    expect(notices()).toBe(0);
  });
});

it('a filter that cannot be opened for another reason is told', async () => {
  const { session, backend } = await show();
  const windows = session.place?.windows;
  backend.reply = ({ op }) => (op === 'view.open' ? failure('read_failed', 'The disk is gone.') : undefined);
  expect(await session.setFilter('n > 5')).toBe(false);
  expect(session.notice).toBe('The disk is gone.');
  expect(session.place).toMatchObject({ windows, filter: null, refused: null, failed: null });
});

it('a filter that is refused before anything was shown leaves all records', async () => {
  const { session, backend, file, filters } = await show([numbered(100), numbered(100, 'other.jsonl')]);
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  session.activate(file(1));
  const refused = session.setFilter('n >');
  backend.release();
  expect(await refused).toBe(false);
  await until(() => Boolean(session.place?.windows), 'the records');
  expect(session.place).toMatchObject({ filter: null, refused: { start: 3 }, draft: 'n >' });
  expect(filters()).toEqual([null, 'n >', null]);
});

it('the texts to mark come with the view', async () => {
  const { session } = await show();
  await session.setFilter('"5" or a icontains "x"');
  expect(session.place?.filter?.highlights).toEqual([
    { kind: 'text', text: '5', ignoreCase: false },
    { kind: 'text', text: 'x', ignoreCase: true },
  ]);
  await session.setFilter('n > 5');
  expect(session.place?.filter?.highlights).toEqual([]);
});

it('the analysis of an older text is null', async () => {
  const { session, backend } = await show();
  // A server that answers both.
  const answer = { tokens: [{}, {}, {}], error: null, completions: [] };
  backend.reply = ({ op }) => (op === 'analyze' ? answer : undefined);
  const older = session.analyze('n ==', 4);
  const newer = session.analyze('n == 5', 6);
  expect(await older).toBeNull();
  expect(await newer).toMatchObject({ error: null, tokens: [{}, {}, {}] });
  expect(backend.requests('analyze')[1]).toMatchObject({ file: 1, container: [], text: 'n == 5', cursor: 6 });
  backend.reply = ({ op }) => (op === 'analyze' ? failure('internal') : undefined);
  expect(await session.analyze('n', 1)).toBeNull();
  expect(session.notice).toBeNull();
});

it('a full history is told once, and is no fault of the filter', async () => {
  const { session, backend, topics } = await show();
  const FULL = 'The filter history is full. Remove a starred filter first.';
  const notices = () => topics.filter((topic) => topic === 'notice').length;
  const refuse = (code: 'filter' | 'internal', message: string) => {
    backend.reply = (sent) => (sent.op === 'prefs.set' ? failure(code, message) : undefined);
  };
  refuse('filter', FULL);
  expect(await session.setFilter('n > 5')).toBe(true);
  await until(() => notices() > 0, 'the notice');
  expect(session.notice).toBe(FULL);
  expect(session.place).toMatchObject({ filter: { text: 'n > 5' }, refused: null, isBroken: false });
  await session.setFilter('n > 6');
  await settle();
  expect(notices()).toBe(1);
  // There was room in between, so it is news again.
  backend.reply = () => undefined;
  await session.clearHistory();
  refuse('filter', FULL);
  await session.setFilter('n > 7');
  await until(() => notices() === 2, 'the notice');
  // That a setting cannot be stored was never told for a filter.
  backend.reply = () => undefined;
  await session.clearHistory();
  refuse('internal', 'The setting could not be stored');
  await session.setFilter('n > 8');
  await settle();
  expect(notices()).toBe(2);
});

it('the history is asked for each time', async () => {
  const { session, backend, topics } = await show();
  await session.setFilter('n > 5');
  await until(() => topics.includes('history'), 'the history');
  const other = testClient(new TestBackend(backend.server));
  await other.request('prefs.set', { key: 'historyUse', value: 'of another tab' });
  other.close();
  expect(await session.history()).toEqual([
    { text: 'of another tab', starred: false },
    { text: 'n > 5', starred: false },
  ]);
  topics.length = 0;
  await session.star('n > 5', true);
  expect(topics).toEqual(['history']);
  await session.clearHistory();
  expect(topics).toEqual(['history', 'history']);
  expect(await session.history()).toEqual([{ text: 'n > 5', starred: true }]);
  backend.reply = ({ op }) => (op === 'prefs.get' ? failure('internal') : undefined);
  expect(await session.history()).toEqual([{ text: 'n > 5', starred: true }]); // what is known
});

it('an export names the view', async () => {
  const { session, backend } = await show();
  await session.setFilter('n < 10');
  const { signal } = new AbortController();
  const to = { format: 'jsonl', path: '/tmp/out.jsonl' } as const;
  expect(await session.exportMatches(to, signal)).toMatchObject({ records: 10, path: to.path });
  expect(backend.requests('export')).toMatchObject([{ view: viewOf(session.place as Place), ...to }]);
  await expect(session.exportMatches(to, signal)).rejects.toMatchObject({ code: 'exists' });
  const stop = new AbortController();
  const stopped = expect(session.exportMatches({ format: 'json' }, stop.signal)).rejects.toMatchObject({
    code: 'cancelled',
  });
  stop.abort();
  await stopped;
  await session.close(session.active as FileTab);
  await expect(session.exportMatches(to, signal)).rejects.toMatchObject({ code: 'not_open' });
});

it('a stopped export says how it ended', async () => {
  const step = new Stepper();
  const { session, backend } = await show(undefined, { filtering: { records: 1_000, step } });
  await session.setFilter('n < 10');
  const path = '/tmp/out.jsonl';
  const start = () => {
    const stop = new AbortController();
    return { stop, answer: session.exportMatches({ format: 'jsonl', path }, stop.signal) };
  };
  // Stopped in the middle: there is no file, so the next one finds none.
  const first = start();
  const refused = expect(first.answer).rejects.toMatchObject({ code: 'cancelled' });
  await settle();
  first.stop.abort();
  await refused;
  step.next();
  await settle();

  // The last record was written already when the user stopped it.
  const second = start();
  await settle();
  backend.reply = ({ op }) => (op === 'cancel' ? 'hold' : undefined);
  second.stop.abort();
  step.next();
  expect(await second.answer).toMatchObject({ records: 10, path });
  backend.release();
});

it('the strip stays folded', async () => {
  const server = new DemoServer({ samples: [] });
  const { session, backend } = await showView({ samples: [numbered(10)] });
  expect([session.isStripFolded, session.readOnly]).toEqual([false, false]);
  const told = vi.fn();
  session.on('look', told);
  session.foldStrip(true);
  expect([session.isStripFolded, told.mock.calls.length]).toEqual([true, 1]);
  expect(backend.requests('prefs.set')).toMatchObject([{ key: 'stripFolded', value: true }]);
  session.client.close();

  const again = await showView({}, {}, (made) => {
    const prefs = {
      ...{ theme: null, wrap: false, colours: true, depth: 2 },
      stripFolded: true,
      history: [],
      queries: [],
    };
    const hello = { version: '', run: server.run, readOnly: true, roots: [], limits: {}, files: [] };
    made.reply = ({ op }) => (op === 'prefs.get' ? prefs : op === 'hello' ? hello : undefined);
  });
  shownViews.push(again);
  expect([again.session.isStripFolded, again.session.readOnly]).toEqual([true, true]);
});

it('without a filter nothing of it is asked for', async () => {
  const { session, backend } = await show();
  await settle();
  const ops = new Set(backend.sent.map(({ op }) => op));
  expect([...ops].filter((op) => !['view.window', 'view.hint', 'profile.get'].includes(op))).toEqual([]);
  session.stopCount();
  session.tryAgain();
  await settle();
  expect(backend.count('cancel') + backend.count('view.open')).toBe(0);
});

it('the page of the demo filters', async () => {
  // As the application puts it together, with the stubs of the filter bar and the export.
  const session = startApp(document.body, new TestBackend(new DemoServer({ samples: [numbered(500)] })));
  try {
    const numbers = () =>
      [...document.querySelectorAll('#viewport .flow .num')].map(({ textContent }) => textContent);
    await until(() => numbers()[1] === '2', 'the rows');
    expect(await session.setFilter('n > 100')).toBe(true);
    await until(() => numbers()[0] === '102', 'the matches');
    expect(document.getElementById('viewport')?.textContent).not.toContain('"n":100,');
  } finally {
    session.client.close();
  }
});

it('cancel stops the search too, and search on takes it up', async () => {
  // The count waits for the test, so it runs when `Cancel` is pressed.
  const filtering = { records: 100, step: new Stepper() };
  const backend = new TestBackend(new DemoServer({ samples: [numbered(500)], filtering }));
  const session = startApp(document.body, backend);
  try {
    const view = () => document.getElementById('viewport') as HTMLElement;
    const cancel = () => document.getElementById('st-cancel') as HTMLButtonElement;
    await until(() => view().querySelector('.flow .row') !== null, 'the rows');
    // The search of the new view says that it is under way, and finds nothing.
    backend.reply = ({ op }) =>
      op === 'view.window' ? { records: [], end: 'pending', checked: 100, rev: 0 } : undefined;
    expect(await session.setFilter('n == 499')).toBe(true);
    await until(() => view().textContent?.includes('100 records checked') === true, 'the search');
    cancel().click();
    await until(() => view().textContent?.includes('search stopped') === true, 'the line');
    expect(view().textContent).toContain('search stopped · 100 records checked');
    expect(view().textContent).not.toContain('searching…');
    expect(view().querySelector('.flow.waiting')).toBeNull();
    expect(cancel().hidden).toBe(true);
    expect(backend.count('cancel')).toBeGreaterThanOrEqual(2); // the count, and the window

    backend.reply = () => undefined;
    const searchOn = [...view().querySelectorAll('button')].find(
      ({ textContent }) => textContent === 'Search on',
    );
    searchOn?.click();
    await until(() => {
      filtering.step.next(); // the demo tests 100 records at a time
      return view().querySelector('.flow .num')?.textContent === '500';
    }, 'the match');
    const lines = view().querySelectorAll<HTMLElement>('.search-stopped, .nothing');
    expect([...lines].filter(({ hidden }) => !hidden)).toEqual([]);
  } finally {
    session.client.close();
  }
});

describe('when a view cannot be opened, nothing is applied any more', () => {
  /** What the filter bar would read, at the last time it was told to look. */
  const lastLook = async () => {
    const shown = await show();
    let applying: string | null | undefined;
    shown.session.on('filter', () => {
      applying = shown.session.place?.applying;
    });
    return { ...shown, applying: () => applying };
  };

  it('because the connection broke', async () => {
    const { session, backend, applying } = await lastLook();
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const lost = session.setFilter('n > 5');
    expect(applying()).toBe('n > 5');
    backend.lose();
    expect(await lost).toBe(false);
    expect(applying()).toBeNull();
  });

  it('because the file is not open', async () => {
    const { session, backend, applying } = await lastLook();
    backend.reply = ({ op }) =>
      op === 'view.open' ? { ev: 'error', code: 'not_open', message: 'This file is not open.' } : undefined;
    const lost = session.setFilter('n > 5');
    expect(applying()).toBe('n > 5');
    expect(await lost).toBe(false);
    expect(applying()).toBeNull();
  });
});

it('when all matches fit on the screen, the position is that of the top record', async () => {
  const shown = await show();
  const { session, numbers } = shown;
  expect(await session.setFilter('n >= 620 and n < 623')).toBe(true);
  await until(() => numbers()[0] === '621', 'the matches');
  await settle();
  expect(shown.thumb().isHidden).toBe(true);
  expect(session.view.top?.record.number).toBe(621);
  expect(session.view.top?.fraction).toBeGreaterThan(0.5);
  expect(session.view.top?.fraction).toBeLessThan(0.7);
});

describe('a stopped search', () => {
  const pending = { records: [], end: 'pending', checked: 100, rev: 0 };

  /** The line below the records; `null` while it does not show. */
  const line = () => document.querySelector<HTMLElement>('.search-stopped:not([hidden])');
  const searchOn = () => line()?.querySelector('button')?.click();

  /** A filtered view with rows on screen, whose next windows find nothing for long. */
  async function searching(filter: string) {
    const shown = await show();
    expect(await shown.session.setFilter(filter)).toBe(true);
    await drawn(shown);
    shown.backend.reply = ({ op }) => (op === 'view.window' ? pending : undefined);
    shown.backend.sent.length = 0;
    const asked = () => shown.backend.requests('view.window');
    const stop = async () => {
      await until(() => asked().length > 0, 'the search');
      await settle();
      const waiting = asked().map(({ id }) => id);
      shown.session.stopCount();
      await until(() => line() !== null, 'the line');
      // The window itself is stopped on the server, not only the count.
      const stopped = shown.backend.requests('cancel').map(({ target }) => target);
      expect(stopped).toContain(waiting.at(-1));
      shown.backend.reply = () => undefined;
      shown.backend.sent.length = 0;
    };
    return { ...shown, asked, stop };
  }

  it('beyond the records on screen is told below them, and search on asks again', async () => {
    const shown = await searching('n >= 0');
    shown.wheel(500 * LINE);
    await shown.stop();
    expect(shown.rows().length).toBeGreaterThan(0);
    expect(line()?.textContent).toBe('search stopped · 100 records checkedSearch on');
    // It has room of its own: the rows are in the view, and it is not.
    expect(shown.host.contains(line())).toBe(false);
    expect(shown.host.nextElementSibling).toBe(line());
    await settle();
    expect(shown.asked()).toEqual([]);
    searchOn();
    await until(() => shown.asked().length > 0, 'the request');
    expect(line()).toBeNull();
  });

  /** A filtered view in which nothing was found when the search was stopped. */
  async function nothingFound() {
    const shown = await show();
    shown.backend.reply = ({ op }) => (op === 'view.window' ? pending : undefined);
    expect(await shown.session.setFilter('n == 700')).toBe(true);
    const asked = () => shown.backend.requests('view.window');
    await until(() => asked().length > 0, 'the search');
    await settle();
    shown.session.stopCount();
    const button = () =>
      [...shown.host.querySelectorAll('button')].find(({ textContent }) => textContent === 'Search on');
    await until(() => button() !== undefined, 'the message');
    shown.backend.reply = () => undefined;
    shown.backend.sent.length = 0;
    return { ...shown, asked };
  }

  it.each<[string, (shown: Shown) => void]>([
    ['the wheel', (shown) => void shown.wheel(LINE)],
    ['PageDown', (shown) => void shown.key('PageDown')],
  ])('with nothing found is taken up by %s', async (_, act) => {
    const shown = await nothingFound();
    act(shown);
    await until(() => shown.asked().length > 0, 'the request');
    await until(() => shown.numbers()[0] === '701', 'the record');
  });

  it('is taken up by the arrow down on the last record that was found', async () => {
    const shown = await show();
    const { session, backend } = shown;
    const match = () => backend.server.file(1).root;
    const first = [0, 1, 2].map((n) => {
      const { id, at, bytes, text } = match().record(n);
      return { id, at, bytes, text, number: n + 1, valid: true };
    });
    backend.reply = ({ op }) => (op === 'view.window' ? { ...pending, records: first } : undefined);
    expect(await session.setFilter('n < 3 or n == 900')).toBe(true);
    await until(() => shown.numbers().length === 3, 'the first records');
    await settle();
    session.stopCount();
    await until(() => line() !== null, 'the line');
    backend.reply = () => undefined;
    backend.sent.length = 0;
    for (let press = 0; press < 4; press++) {
      shown.key('ArrowDown');
      await settle();
    }
    await until(() => shown.numbers().includes('901'), 'the next match');
  });

  it('gives the focus to the records when moving on takes the line away', async () => {
    const shown = await searching('n >= 0');
    shown.wheel(500 * LINE);
    await shown.stop();
    line()?.querySelector('button')?.focus();
    shown.wheel(LINE);
    await until(() => line() === null, 'no line');
    expect(document.activeElement).toBe(shown.host);
  });

  it('is told by its line alone, not by a note that it goes on', async () => {
    const shown = await searching('n >= 0');
    shown.wheel(500 * LINE);
    await until(() => shown.notes().some((note) => note.startsWith('searching…')), 'the note');
    await shown.stop();
    await settle();
    expect(shown.notes()).toEqual([]);
  });

  it('is taken up by moving on', async () => {
    const shown = await searching('n >= 0');
    shown.wheel(500 * LINE);
    await shown.stop();
    shown.wheel(LINE);
    await until(() => shown.asked().length > 0, 'the request');
    await until(() => line() === null, 'no line');
  });

  it('by a jump goes to where the jump was to', async () => {
    const shown = await searching('n < 600 or n == 999');
    shown.session.goTo('last');
    await shown.stop();
    expect(shown.numbers()[0]).toBe('1');
    searchOn();
    await until(() => shown.numbers().includes('1,000'), 'the last record');
    expect(shown.asked()[0]).toMatchObject({ from: { fraction: 1 }, dir: -1 });
  });

  it('with no record on screen starts from the same place in the same direction', async () => {
    const shown = await show();
    const { session, backend } = shown;
    backend.reply = ({ op }) => (op === 'view.window' ? pending : undefined);
    session.goTo({ fraction: 0.5 });
    await settle();
    backend.sent.length = 0;
    expect(await session.setFilter('n == 700')).toBe(true);
    const asked = () => backend.requests('view.window');
    await until(() => asked().length > 0, 'the search');
    const { from, dir } = asked()[0] as { from: object; dir: number };
    await settle();
    session.stopCount();
    const button = () =>
      [...shown.host.querySelectorAll('button')].find(({ textContent }) => textContent === 'Search on');
    await until(() => button() !== undefined, 'the message');
    backend.reply = () => undefined;
    backend.sent.length = 0;
    button()?.click();
    await until(() => asked().length > 0, 'the request');
    expect(asked()[0]).toMatchObject({ from, dir });
  });
});

it('Cancel is offered while a search runs after the count is done, and hands the focus on', async () => {
  const backend = new TestBackend(new DemoServer({ samples: [numbered(1_000)] }));
  const session = startApp(document.body, backend);
  try {
    const view = () => document.getElementById('viewport') as HTMLElement;
    const cancel = () => document.getElementById('st-cancel') as HTMLButtonElement;
    await until(() => view().querySelector('.flow .row') !== null, 'the rows');
    expect(await session.setFilter('n >= 0')).toBe(true);
    await until(() => session.place?.count?.done === true, 'the end of the count');
    await settle();
    expect(cancel().hidden).toBe(true);
    backend.reply = ({ op }) =>
      op === 'view.window' ? { records: [], end: 'pending', checked: 100, rev: 0 } : undefined;
    session.goTo('last');
    await until(() => !cancel().hidden, 'the button');
    cancel().focus();
    cancel().click();
    await until(() => document.activeElement?.textContent === 'Search on', 'the focus');
  } finally {
    session.client.close();
  }
});

it('a small document that fits is at its start', async () => {
  const shown = await show([LISTS]);
  await settle();
  expect(shown.session.view.top?.fraction).toBe(0);
});

it('Esc before the first view has arrived leaves the records', async () => {
  const shown = await showView({ samples: [numbered(100)] }, {}, (backend) => {
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  });
  shownViews.push(shown);
  const { session, backend } = shown;
  await until(() => backend.count('view.open') === 1, 'the first view');
  void session.setFilter('n > 5');
  session.callBackFilter();
  backend.release();
  await until(() => shown.rows().length > 0, 'the rows');
  expect(shown.numbers()[0]).toBe('1');
  expect(session.place?.filter).toBeNull();
});

describe('on a stage', () => {
  const STAGES: Stage[] = [
    { id: 1, text: 'odd == true' },
    { id: 2, parent: 1, text: 'n > 90', rest: true },
  ];
  /** On the second stage, the odd numbers up to 90, with an empty bar. */
  async function onStage() {
    const shown = await show([numbered(100)]);
    const chains = noteChains(shown.backend);
    const place = await putOnStage(shown.session, STAGES, 2);
    return { ...shown, chains, place };
  }

  it('a stage without a filter in the bar is a condition', async () => {
    const { session, chains, place, counted, numbers } = await onStage();
    const within = [{ text: 'odd == true' }, { text: 'n > 90', rest: true }];
    expect(chains).toEqual([{ mode: 'filter', text: '', within }]);
    expect(place).toMatchObject({
      ...{ stage: 2, draft: '', isDraft: false, filter: { text: '' } },
      count: { matched: 45, checked: 100 },
    });
    await until(() => numbers().join().startsWith('2,4,6'), 'the rows');
    const { signal } = new AbortController();
    expect(await session.exportMatches({ format: 'jsonl' }, signal)).toMatchObject({ records: 45 });

    expect(await session.setFilter(' n < 5 ')).toBe(true);
    await counted();
    expect(chains.at(-1)).toEqual({ mode: 'filter', text: 'n < 5', within });
    expect(place).toMatchObject({ stage: 2, filter: { text: 'n < 5' }, count: { matched: 2 } });
    // Without its filter it is the stage again, and not all records.
    expect(await session.setFilter('')).toBe(true);
    await counted();
    expect(place).toMatchObject({ stage: 2, filter: { text: '' }, count: { matched: 45 } });
    // There is nothing more to clear.
    expect(await session.setFilter('')).toBe(true);
    expect(chains).toHaveLength(3);
  });

  it('a wrong stage does not empty the bar', async () => {
    const { session, backend, place, numbers } = await onStage();
    const message = 'Expected a value after "=="';
    const wrong = { ...failure('filter', message), span: { start: 1, end: 2 }, link: 0 };
    backend.reply = ({ op }) => (op === 'view.open' ? wrong : undefined);
    const { windows } = place;
    await until(() => numbers()[0] === '2', 'the rows');
    await applyFilter(session, 'n < 5');
    expect(place).toMatchObject({ windows, draft: 'n < 5', refused: null, filter: { text: '' } });
    expect(session.notice).toBe(message);

    // Nor when there is no view to stay with: the text was right.
    backend.reply = () => undefined;
    noteChains(backend);
    await session.setFilter('n < 5');
    backend.reply = ({ op }) => (op === 'view.open' ? wrong : undefined);
    await session.reload(session.active as FileTab);
    await until(() => place.failed !== null, 'the failure');
    expect(place).toMatchObject({
      ...{ stage: 2, draft: 'n < 5', isDraft: false, refused: null, filter: { text: 'n < 5' } },
      failed: { code: 'filter', message, link: 0 },
    });
  });

  it('a filter that no longer opens leaves the stage', async () => {
    const { session, backend, place, chains, counted } = await onStage();
    await session.setFilter('n < 5');
    const { reply } = backend;
    backend.reply = (message) =>
      message.op === 'view.open' && message.spec?.mode === 'filter' && message.spec.text === 'n < 5'
        ? failure('filter', 'No.')
        : reply(message);
    await session.reload(session.active as FileTab);
    await counted();
    expect(place).toMatchObject({
      stage: 2,
      draft: 'n < 5',
      refused: { message: 'No.' },
      filter: { text: '' },
    });
    expect(chains.at(-1)).toMatchObject({ text: '', within: [{}, {}] });
  });

  it('only Enter changes a stage that is edited', async () => {
    const { session, place, chains, history } = await onStage();
    const applyEdit = vi.spyOn(session.stages, 'applyEdit').mockResolvedValue(true);
    const stopEditing = vi.spyOn(session.stages, 'stopEditing').mockImplementation(() => {});
    const { windows } = place;
    Object.assign(place, { editing: 2, draft: 'n > 90' });
    chains.length = 0;

    await applyFilter(session, 'n == 1 or n == 2');
    expect(place).toMatchObject({ editing: 2, draft: 'n == 1 or n == 2', refused: null });
    await applyFilter(session, 'odd', true);
    expect(place.draft).toBe('(n == 1 or n == 2) and odd');
    // "Filter by this" goes past the bar.
    expect(await session.useCondition('n > 3', false)).toBe(false);
    expect(place.draft).toBe('n > 3');
    expect(await session.useCondition('odd', true)).toBe(false);
    expect(place.draft).toBe('n > 3 and odd');
    expect(stopEditing).not.toHaveBeenCalled();

    expect(await session.setFilter('  ')).toBe(false);
    expect(stopEditing).toHaveBeenCalledTimes(1);
    session.callBackFilter();
    expect(stopEditing).toHaveBeenCalledTimes(2);
    expect(applyEdit).not.toHaveBeenCalled();
    expect(await history()).not.toContain('n > 7');

    await applyFilter(session, ' n > 7 ', 'enter');
    expect(applyEdit).toHaveBeenCalledExactlyOnceWith(place, 'n > 7');
    expect(place.draft).toBe(' n > 7 ');
    await settle();
    expect((await history())[0]).toBe('n > 7');
    // What was refused does not go into the history.
    applyEdit.mockResolvedValue(false);
    await applyFilter(session, 'n > 8', 'enter');
    await settle();
    expect((await history())[0]).toBe('n > 7');
    expect(chains).toEqual([]);
    expect(place).toMatchObject({ windows, filter: { text: '' }, stage: 2 });
  });

  it('a click still filters', async () => {
    const { session, place, chains } = await onStage();
    const applyEdit = vi.spyOn(session.stages, 'applyEdit');
    const applied = () => [place.filter?.text, place.isDraft];
    await applyFilter(session, 'n > 3');
    expect(applied()).toEqual(['n > 3', false]);
    await applyFilter(session, 'n < 50', true);
    expect(applied()).toEqual(['n > 3 and n < 50', false]);
    await applyFilter(session, 'n > 5', 'enter');
    expect(applied()).toEqual(['n > 5', false]);
    expect(await session.useCondition('n > 6', false)).toBe(true);
    expect(applied()).toEqual(['n > 6', false]);
    expect(chains.map((spec) => spec && 'text' in spec && spec.text)).toEqual([
      ...['', 'n > 3', 'n > 3 and n < 50', 'n > 5', 'n > 6'],
    ]);
    expect(applyEdit).not.toHaveBeenCalled();
  });
});
