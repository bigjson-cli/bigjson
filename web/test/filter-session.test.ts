// @vitest-environment happy-dom
// Filters in the session: the page on the demo server, with the real data view.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { startApp } from '../src/app.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import type { FileTab, Place, TabPlace } from '../src/files.ts';
import { viewOf as stateOf } from '../src/savestate.ts';
import type { SearchIn } from '../src/searchfield.ts';
import * as common from '../src/texts/common.ts';
import * as filesTexts from '../src/texts/files.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as records from '../src/texts/records.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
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

it('a refusal of the search is none of the filter beside it', async () => {
  const { session, backend } = await show();
  await session.setFilter('n < 5');
  backend.reply = ({ op }) => (op === 'view.open' ? { ...failure('filter'), link: 0 } : undefined);
  expect(await session.setSearch('x', { isNow: true })).toBe(false);
  expect(session.place).toMatchObject({ refused: null, filter: { text: 'n < 5' }, draft: 'n < 5' });
  expect(session.notice).toBe(viewBar.searchTooLong);
});

describe('the same filter again, after the file has changed on the disk', () => {
  const TEXT = 'n < 5';
  async function applied() {
    const shown = await show();
    const { session, backend, counted } = shown;
    await session.setFilter(TEXT);
    await counted();
    const again = async () => {
      const before = shown.filters().length;
      expect(await session.setFilter(TEXT)).toBe(true);
      await counted();
      return shown.filters().slice(before);
    };
    const { id } = shown.file(0).info;
    const tell = (what: string) => backend.push({ ev: 'file.changed', file: id, what, canSaveAs: true });
    expect(await again()).toEqual([]);
    return { ...shown, again, tell };
  }

  for (const what of ['changed', 'gone']) {
    it(`asks the server anew, once for each time: ${what}`, async () => {
      const { again, tell } = await applied();
      tell(what);
      expect(await again()).toEqual([TEXT]);
      expect(await again()).toEqual([]);
      tell(what);
      expect(await again()).toEqual([TEXT]);
    });
  }

  it('also when it changes while the view is on its way', async () => {
    const { session, backend, again, tell, counted } = await applied();
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const other = session.setFilter('n < 9');
    tell('changed');
    backend.release();
    expect(await other).toBe(true);
    await counted();
    await session.setFilter('n < 9');
    expect(
      backend.requests('view.open').filter(({ spec }) => spec && 'text' in spec && spec.text === 'n < 9'),
    ).toHaveLength(2);
    expect(await again()).toEqual([TEXT]);
  });

  it('not when it has only grown', async () => {
    const { again, tell } = await applied();
    tell('grown');
    expect(await again()).toEqual([]);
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
    // It went along to them, and only as many stay open as ever.
    expect(session.files.map(({ place }) => place.windows !== null)).toEqual([
      false,
      false,
      true,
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
    backend.push({ ...failure('internal', filesTexts.fault), view });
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
  const LOST = filterBar.notAppliedLost;
  const AGAIN = filterBar.notAppliedReopened;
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
    backend.reply = (message) => (message.op === 'view.open' ? 'hold' : undefined);
    const lost = session.setFilter(' ');
    await session.reload(file(0));
    backend.release();
    expect(await lost).toBe(false);
    expect(session.notice).toBe(filterBar.notRemovedReopened);
    expect(session.place).toMatchObject({ filter: { text: 'odd == true' }, isDraft: true, refused: null });
    await until(() => Boolean(session.place?.windows), 'the view');
    backend.lose();
    expect(client.state).toBe('reconnecting');
    expect(await session.setFilter('')).toBe(false);
    expect(session.notice).toBe(filterBar.notRemovedLost);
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
  refuse('internal', 'The setting cannot be saved');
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
  const to = { format: 'jsonl', path: '/out.jsonl' } as const;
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
  const path = '/out.jsonl';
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
    await until(() => view().textContent?.includes(records.searchingChecked(100)) === true, 'the search');
    cancel().click();
    await until(() => view().textContent?.includes(records.searchStopped) === true, 'the line');
    expect(view().textContent).toContain(records.searchStoppedChecked(100));
    expect(view().textContent).not.toContain(records.searching);
    expect(view().querySelector('.flow.waiting')).toBeNull();
    expect(cancel().hidden).toBe(true);
    expect(backend.count('cancel')).toBeGreaterThanOrEqual(2); // the count, and the window

    backend.reply = () => undefined;
    const searchOn = [...view().querySelectorAll('button')].find(
      ({ textContent }) => textContent === common.goAhead,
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
    expect(line()?.textContent).toBe(`${records.searchStoppedChecked(100)}${common.goAhead}`);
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
      [...shown.host.querySelectorAll('button')].find(({ textContent }) => textContent === common.goAhead);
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
    await until(() => shown.notes().some((note) => note.startsWith(records.searching)), 'the note');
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
      [...shown.host.querySelectorAll('button')].find(({ textContent }) => textContent === common.goAhead);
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
    await until(() => document.activeElement?.textContent === common.goAhead, 'the focus');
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

describe('a search', () => {
  /** What each `view.open` asks for: the search, or `null`, and the filter. */
  const opened = ({ backend }: Shown) =>
    backend.requests('view.open').map(({ spec }) => {
      if (spec?.mode !== 'filter') return [null, ''];
      return [spec.within?.find(({ search }) => search)?.text ?? null, spec.text];
    });
  /** `n` and a word: `red`, `green` or `blue`. */
  const COLOURS: SampleFile = {
    ...fileOf(
      Array.from({ length: 300 }, (_, n) => JSON.stringify({ n, is: ['red', 'green', 'blue'][n % 3] })),
    ),
    name: 'colours.jsonl',
  };
  const open = (options: DemoOptions = {}, more: SampleFile[] = []) => show([COLOURS, ...more], options);
  const isNow = true;

  it('the search waits for a pause', async () => {
    const shown = await open();
    const { session } = shown;
    vi.useFakeTimers();
    try {
      const keys: Promise<boolean>[] = [];
      for (const text of ['r', 're', 'red']) {
        await vi.advanceTimersByTimeAsync(100);
        keys.push(session.setSearch(text));
      }
      expect(session.place).toMatchObject({ search: 'red', filter: null });
      await vi.advanceTimersByTimeAsync(299);
      expect(opened(shown)).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(opened(shown)).toEqual([['red', '']]);
      await vi.advanceTimersByTimeAsync(1_000);
      expect(await Promise.all(keys)).toEqual([false, false, true]);
      expect(opened(shown)).toEqual([['red', '']]);

      void session.setSearch('blue', { isNow });
      expect(opened(shown).at(-1)).toEqual(['blue', '']);
      // Nothing of the pause is left.
      await vi.advanceTimersByTimeAsync(1_000);
      expect(opened(shown)).toHaveLength(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it('it keeps the top record, and shows what it finds', async () => {
    const shown = await open();
    const { session, numbers, counted, history } = shown;
    session.goTo({ number: 101 });
    await until(() => numbers()[0] === '101', 'the jump');
    expect(await session.setSearch('GREEN', { isNow })).toBe(true);
    await until(() => numbers()[0] === '101', 'the next record'); // `n` is 100
    await counted();
    expect(session.place).toMatchObject({
      ...{ search: 'GREEN', filter: { text: '', search: 'GREEN' }, isDraft: false },
      count: { matched: 100, total: 300 },
    });
    await until(() => numbers()[1] === '104', 'the match after it');
    // It is no filter.
    expect(await history()).toEqual([]);
    expect(await session.setSearch('', { isNow })).toBe(true);
    expect(session.place).toMatchObject({ search: '', filter: null, count: null });
  });

  it('blanks alone are no search', async () => {
    const shown = await open();
    const { session } = shown;
    expect(await session.setSearch('  ', { isNow })).toBe(true);
    expect(session.place).toMatchObject({ search: '  ', filter: null });
    expect(opened(shown)).toEqual([]);
    expect(await session.setSearch(' red ', { isNow })).toBe(true);
    expect(opened(shown)).toEqual([[' red ', '']]);
  });

  it('a new key stops the search before it', async () => {
    const shown = await open();
    const { session, backend, numbers } = shown;
    const { windows } = session.place as Place;
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const first = session.setSearch('red', { isNow });
    const second = session.setSearch('blue');
    backend.release(); // the old one is there before the pause is over
    await until(() => backend.count('view.close') === 1, 'the end of the old one');
    expect(session.place).toMatchObject({ windows, filter: null });
    expect(opened(shown)).toEqual([['red', '']]);
    expect(await Promise.all([first, second])).toEqual([false, true]);
    expect(opened(shown)).toEqual([
      ['red', ''],
      ['blue', ''],
    ]);
    await until(() => numbers()[0] === '3', 'the rows of the new one');
  });

  it('a key that is taken back leaves the view', async () => {
    const shown = await open();
    const { session, backend } = shown;
    await session.setSearch('red', { isNow });
    const { windows } = session.place as Place;
    backend.sent.length = 0;
    void session.setSearch('redd');
    expect(await session.setSearch('red')).toBe(true);
    expect(session.place).toMatchObject({ windows, opening: null, pause: null });
    expect(opened(shown)).toEqual([]);
  });

  it('search and filter do not end each other', async () => {
    const shown = await open();
    const { session } = shown;
    const last = () => opened(shown).at(-1);
    const steps: [what: 'search' | 'filter', text: string, spec: (string | null)[]][] = [
      ['search', 'red', ['red', '']],
      ['filter', 'n > 9', ['red', 'n > 9']],
      ['search', 'blue', ['blue', 'n > 9']],
      ['filter', 'n > 20', ['blue', 'n > 20']],
      ['search', '', [null, 'n > 20']],
      ['search', 'green', ['green', 'n > 20']],
      ['filter', '', ['green', '']],
      ['search', '', [null, '']],
      ['filter', 'n > 5', [null, 'n > 5']],
      ['search', 'red', ['red', 'n > 5']],
      ['search', '', [null, 'n > 5']],
      ['filter', '', [null, '']],
    ];
    for (const [what, text, spec] of steps) {
      const isApplied = what === 'search' ? session.setSearch(text, { isNow }) : session.setFilter(text);
      expect(await isApplied, `${what} ${text}`).toBe(true);
      expect(last(), `${what} ${text}`).toEqual(spec);
    }
    expect(session.place?.filter).toBeNull();
    expect(opened(shown)).toHaveLength(steps.length);
  });

  it('a filter within the pause takes the search with it', async () => {
    const shown = await open();
    const { session } = shown;
    const search = session.setSearch('red');
    expect(await session.setFilter('n > 9')).toBe(true);
    expect(await search).toBe(true);
    expect(opened(shown)).toEqual([['red', 'n > 9']]);
    expect(session.place).toMatchObject({ filter: { text: 'n > 9', search: 'red' }, pause: null });
  });

  it('a key while a filter is on its way takes the filter with it', async () => {
    const shown = await open();
    const { session, backend, history, notices } = { notices: vi.fn(), ...shown };
    session.on('notice', notices);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const filter = session.setFilter('n > 9');
    const search = session.setSearch('red');
    backend.release();
    expect(await Promise.all([filter, search])).toEqual([true, true]);
    expect(opened(shown)).toEqual([
      [null, 'n > 9'],
      ['red', 'n > 9'],
    ]);
    expect(await history()).toEqual(['n > 9']);
    expect(notices).not.toHaveBeenCalled();
  });

  it('nor is the filter lost when its answer comes behind the pause', async () => {
    const shown = await open();
    const { session, backend, history } = shown;
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const filter = session.setFilter('n > 9');
    const search = session.setSearch('red');
    await until(() => backend.count('view.open') === 2, 'the end of the pause');
    backend.release();
    expect(await Promise.all([filter, search])).toEqual([true, true]);
    expect(await history()).toEqual(['n > 9']);
  });

  it('a filter that waits for the pause makes room for the next one', async () => {
    const shown = await open();
    const { session, backend, history } = shown;
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const first = session.setFilter('n > 9');
    const search = session.setSearch('red');
    backend.release();
    await until(() => backend.count('view.close') === 1, 'the end of the old one');
    const second = session.setFilter('n > 20');
    expect(await Promise.all([first, search, second])).toEqual([false, true, true]);
    expect(await history()).toEqual(['n > 20']);
  });

  it('a filter that is there again when a key is taken back is told to be there', async () => {
    const shown = await open();
    const { session, backend, notices } = { notices: vi.fn(), ...shown };
    session.on('notice', notices);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const filter = session.setFilter('n > 9');
    void session.setSearch('red');
    const removed = session.setFilter(''); // with the search on its way
    const search = session.setSearch('');
    await until(() => (session.place as TabPlace).pause === null, 'the end of the pause');
    backend.release();
    expect(await Promise.all([filter, removed, search])).toEqual([false, true, true]);
    expect(session.place).toMatchObject({ filter: null, opening: null });
    expect(notices).not.toHaveBeenCalled();
  });

  it('an applied filter that is refused at last is not asked for again and again', async () => {
    const shown = await open();
    const { session, backend } = shown;
    await session.setFilter('n > 9');
    backend.sent.length = 0;
    backend.reply = ({ op }) => (op === 'view.open' ? failure('filter') : undefined);
    const search = session.setSearch('red');
    expect(await session.setFilter('n > 9')).toBe(false);
    expect(await search).toBe(false);
    await settle();
    expect(opened(shown)).toEqual([['red', 'n > 9']]);
  });

  describe('in one field', () => {
    const searchIn = { path: 'is' };
    /** What each `view.open` looks for, and where. */
    const links = ({ backend }: Shown) =>
      backend.requests('view.open').map(({ spec }) => {
        const [link] = (spec?.mode === 'filter' && spec.within) || [];
        return link ? [link.text, (link as { in?: SearchIn }).in ?? null] : null;
      });

    it('is asked for at once, and the text stays', async () => {
      const shown = await open();
      const { session } = shown;
      expect(await session.setSearch('red', { isNow })).toBe(true);
      expect(await session.setSearch('red', { isNow, searchIn })).toBe(true);
      expect(session.place).toMatchObject({ search: 'red', searchIn, filter: { search: 'red', searchIn } });
      // The next key stays in the field.
      expect(await session.setSearch('blue', { isNow })).toBe(true);
      expect(await session.setSearch('blue', { isNow, searchIn: null })).toBe(true);
      expect(session.place?.filter?.searchIn).toBeUndefined();
      expect(links(shown)).toEqual([
        ['red', null],
        ['red', searchIn],
        ['blue', searchIn],
        ['blue', null],
      ]);
    });

    it('asks for nothing without a text, and tells of the field', async () => {
      const shown = await open();
      const { session } = shown;
      const told = vi.fn();
      session.on('filter', told);
      expect(await session.setSearch('', { isNow, searchIn })).toBe(true);
      expect(told).toHaveBeenCalled();
      expect(await session.setSearch('  ', { isNow })).toBe(true);
      expect(session.place).toMatchObject({ searchIn, filter: null });
      expect(links(shown)).toEqual([]);
    });

    it('goes with a filter', async () => {
      const shown = await open();
      const { session } = shown;
      await session.setSearch('red', { isNow, searchIn });
      expect(await session.setFilter('n > 9')).toBe(true);
      expect(session.place?.filter).toMatchObject({ text: 'n > 9', search: 'red', searchIn });
      expect(links(shown).at(-1)).toEqual(['red', searchIn]);
    });

    it('an older one on its way never wins, whatever comes first', async () => {
      const shown = await open();
      const { session, backend } = shown;
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      const older = session.setSearch('red', { isNow, searchIn: { path: 'n' } });
      const newer = session.setSearch('red', { isNow, searchIn });
      backend.release();
      expect(await Promise.all([older, newer])).toEqual([false, true]);
      await settle();
      expect(session.place).toMatchObject({ opening: null, filter: { search: 'red', searchIn } });
      expect(backend.count('view.close')).toBeGreaterThanOrEqual(1);
    });

    it('Show in context ends it', async () => {
      const shown = await open();
      const { session } = shown;
      await session.setSearch('red', { isNow, searchIn });
      await session.showInContext({ id: '0', key: '[]', path: [], kind: 'compact' });
      expect(session.place).toMatchObject({ search: '', searchIn: null, filter: null });
    });

    it('a field that is refused is told with its reason, and the search of before stays', async () => {
      const shown = await open();
      const { session, backend } = shown;
      await session.setSearch('red', { isNow });
      const refused = failure('filter');
      backend.reply = (message) => {
        const isBad = message.op === 'view.open' && JSON.stringify(message.spec).includes('"in"');
        return isBad ? { ...refused, link: 0 } : undefined;
      };
      expect(await session.setSearch('red', { isNow, searchIn })).toBe(false);
      expect(session.notice).toBe((refused as { message: string }).message);
      expect(session.place).toMatchObject({ search: 'red', searchIn, filter: { search: 'red' } });
      expect(session.place?.filter?.searchIn).toBeUndefined();
      // Everywhere it is not refused.
      expect(await session.setSearch('red', { isNow, searchIn: null })).toBe(true);
    });

    it('is saved when it is picked, before anything is typed', async () => {
      const shown = await open();
      const { session } = shown;
      await session.setSearch('', { isNow, searchIn });
      expect(stateOf(session.files, session.active, session.inView).wanted).toEqual({ searchIn });
    });
  });

  it('one that is too long is not sent, and the one before stays', async () => {
    const shown = await open();
    const { session } = shown;
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    // The longest is sent.
    const most = 'r'.repeat(50_000);
    expect(await session.setSearch(most, { isNow })).toBe(true);
    expect(await session.setSearch('red', { isNow })).toBe(true);
    expect([opened(shown), notices]).toEqual([
      [
        [most, ''],
        ['red', ''],
      ],
      [],
    ]);
    const long = `${most}r`;
    expect(await session.setSearch(long, { isNow })).toBe(false);
    expect(notices).toEqual([viewBar.searchTooLong]);
    expect(session.place).toMatchObject({ search: long, filter: { search: 'red' } });
    // A filter goes with the search that is applied, and so does what the user goes on with.
    expect(await session.setFilter('n > 9')).toBe(true);
    expect(await session.setFilter('')).toBe(true);
    expect(opened(shown).slice(2)).toEqual([
      ['red', 'n > 9'],
      ['red', ''],
    ]);
    // Typed, it is told after the pause, and once.
    expect(await session.setSearch(`${long}r`)).toBe(false);
    expect(notices).toHaveLength(2);
    expect(await session.setSearch('', { isNow })).toBe(true);
    expect(session.place).toMatchObject({ search: '', filter: null });
    expect(notices).toHaveLength(2);
  });

  it('one that is refused is told, and not asked for again', async () => {
    const shown = await open();
    const { session, backend } = shown;
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    await session.setSearch('red', { isNow });
    const refused = { ...failure('regex'), link: 0, span: { start: 0, end: 4 } };
    backend.reply = (message) => {
      const isBad = message.op === 'view.open' && JSON.stringify(message.spec).includes('blue');
      return isBad ? refused : undefined;
    };
    expect(await session.setSearch('blue', { isNow })).toBe(false);
    expect(notices).toEqual([viewBar.searchTooLong]);
    expect(session.place).toMatchObject({ search: 'blue', refused: null, filter: { search: 'red' } });
    backend.sent.length = 0;
    expect(await session.setFilter('n > 9')).toBe(true);
    expect(opened(shown)).toEqual([['red', 'n > 9']]);
    expect(notices).toHaveLength(1);
  });

  it('two that are refused are not asked for in turn', async () => {
    const shown = await open();
    const { session, backend } = shown;
    await session.setSearch('red', { isNow });
    backend.sent.length = 0;
    // Both, from now on: also the one that is applied.
    backend.reply = (message) => {
      const isBad = message.op === 'view.open' && /blue|red/.test(JSON.stringify(message.spec));
      return isBad && opened(shown).length < 20 ? { ...failure('regex'), link: 0 } : undefined;
    };
    expect(await session.setSearch('blue', { isNow })).toBe(false);
    expect(await session.setFilter('n > 9')).toBe(true);
    expect(opened(shown)).toEqual([
      ['blue', ''],
      ['red', 'n > 9'],
      ['blue', 'n > 9'],
      [null, 'n > 9'],
    ]);
    expect(session.place?.filter).not.toHaveProperty('search');
  });

  it('a filter that comes with a search that is refused is applied all the same', async () => {
    const shown = await open();
    const { session, backend } = shown;
    backend.reply = (message) => {
      const isBad = message.op === 'view.open' && JSON.stringify(message.spec).includes('blue');
      return isBad ? { ...failure('filter'), link: 0 } : undefined;
    };
    const search = session.setSearch('blue');
    expect(await session.setFilter('n > 9')).toBe(true);
    expect(await search).toBe(false);
    expect(opened(shown)).toEqual([
      ['blue', 'n > 9'],
      [null, 'n > 9'],
    ]);
    expect(session.place).toMatchObject({ search: 'blue', refused: null, isDraft: false });
    expect(session.place?.filter).not.toHaveProperty('search');
  });

  it('an applied search that is refused at last leaves the filter', async () => {
    const shown = await open();
    const { session, backend } = shown;
    await session.setSearch('blue', { isNow });
    await session.setFilter('n > 9');
    backend.reply = (message) => {
      const isBad = message.op === 'view.open' && JSON.stringify(message.spec).includes('blue');
      return isBad ? { ...failure('filter'), link: 0 } : undefined;
    };
    backend.sent.length = 0;
    await session.setFilter('n > 8');
    expect(opened(shown).at(-1)).toEqual([null, 'n > 8']);
    expect(session.place?.filter).toMatchObject({ text: 'n > 8' });
  });

  it('blanks beside a filter are none', async () => {
    const { session } = await open();
    await session.setSearch('  ', { isNow });
    await session.setFilter('n > 9');
    expect(session.place?.filter).not.toHaveProperty('search');
    expect(session.place?.search).toBe('  ');
  });

  it('of two filters around a key only the last one counts', async () => {
    const shown = await open();
    const { session, backend, history, notices } = { notices: vi.fn(), ...shown };
    session.on('notice', notices);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const first = session.setFilter('n > 9');
    const search = session.setSearch('red');
    const second = session.setFilter('n > 20');
    backend.release();
    expect(await Promise.all([first, search, second])).toEqual([false, true, true]);
    expect(session.place?.filter).toMatchObject({ text: 'n > 20', search: 'red' });
    expect(await history()).toEqual(['n > 20']);
    expect(notices).not.toHaveBeenCalled();
  });

  it('a refused filter keeps the search', async () => {
    const shown = await open();
    const { session, numbers } = shown;
    await session.setSearch('blue', { isNow });
    await until(() => numbers()[0] === '3', 'the matches');
    const { windows } = session.place as Place;
    expect(await session.setFilter('level ==')).toBe(false);
    expect(session.place).toMatchObject({
      ...{ windows, search: 'blue', filter: { text: '', search: 'blue' } },
      refused: { message: 'Expected a value after "=="' },
    });
    expect(numbers()[0]).toBe('3');
  });

  it('nor is a search lost that came with it', async () => {
    const shown = await open();
    const { session } = shown;
    await session.setFilter('n > 9');
    const search = session.setSearch('blue');
    expect(await session.setFilter('level ==')).toBe(false);
    expect(await search).toBe(true);
    expect(opened(shown)).toEqual([
      [null, 'n > 9'],
      ['blue', 'level =='],
      ['blue', 'n > 9'],
    ]);
    expect(session.place).toMatchObject({
      ...{ draft: 'level ==', refused: { message: 'Expected a value after "=="' } },
      filter: { text: 'n > 9', search: 'blue' },
    });
  });

  it('calling a filter back leaves the search on its way', async () => {
    const shown = await open();
    const { session, backend } = shown;
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const search = session.setSearch('blue', { isNow });
    session.callBackFilter(); // no filter is on its way
    expect(session.place).toMatchObject({ opening: { wanted: { search: 'blue' } } });
    const filter = session.setFilter('n > 9');
    session.callBackFilter();
    backend.release();
    expect(await Promise.all([search, filter])).toEqual([true, false]);
    expect(session.place?.filter).toMatchObject({ text: '', search: 'blue' });
  });

  it('show in context ends both', async () => {
    const shown = await open();
    const { session, y, line, numbers } = shown;
    await session.setSearch('green', { isNow });
    await session.setFilter('n > 50');
    await until(() => numbers()[0] === '53', 'the matches');
    const target = line(4);
    const at = y(target);
    await session.showInContext(target);
    await drawn(shown);
    expect(opened(shown).at(-1)).toEqual([null, '']);
    expect(session.place).toMatchObject({ search: '', filter: null, draft: '', count: null });
    expect(y(target)).toBe(at);
    const now = numbers().indexOf('65');
    expect(numbers()[now + 1]).toBe('66');
  });

  it('show in context leaves a search that is typed meanwhile', async () => {
    const shown = await open();
    const { session, backend, line } = shown;
    await session.setSearch('green', { isNow });
    await session.setFilter('n > 50');
    await drawn(shown);
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    const context = session.showInContext(line(4));
    const search = session.setSearch('red');
    backend.release();
    await context;
    expect(await search).toBe(true);
    expect(session.place).toMatchObject({ search: 'red', draft: '', filter: { text: '', search: 'red' } });
  });

  it('whatever comes together, the records are those of the fields', async () => {
    const words = ['', 'red', 'green', 'blue', ' '];
    const filters = ['', 'n > 9', 'n > 20', 'level =='];
    /** Mostly keys and filters: only when many come together something can go wrong. */
    const what = ['key', 'key', 'key', 'enter', 'filter', 'filter', 'filter', 'answers', 'late', 'back'];
    const rare = ['switch', 'reload', 'rest', 'rest'];
    for (let seed = 1; seed <= 20; seed++) {
      let state = seed * 7_919;
      const random = (below: number) => {
        state = (state * 48_271) % 2_147_483_647;
        return state % below;
      };
      const pick = (from: readonly string[]) => from[random(from.length)] ?? '';
      const { session, backend, client, file } = await open({}, [numbered(20, 'other.jsonl')]);
      const place = session.place as TabPlace;
      const hold = () => {
        backend.reply = ({ op }) => (op === 'view.open' && random(2) === 0 ? 'hold' : undefined);
      };
      const ends: Promise<unknown>[] = [];
      /** The filter with which it has to end. */
      let filter = '';
      /** Whether the newest filter that has to come was told to be there. */
      let isTold: Promise<boolean> | null = null;
      /** The filters that the view has had, one after the other. */
      const had = [''];
      session.on('filter', () => {
        if (place.applied.filter !== had.at(-1)) had.push(place.applied.filter);
      });
      const isRight = async (step: number) => {
        const at = `seed ${seed}, step ${step}`;
        backend.release();
        await Promise.all(ends.splice(0));
        await until(() => client.state === 'open', `the connection, ${at}`);
        await settle();
        await until(() => !place.opening && !place.pause && place.windows !== null, `rest, ${at}`);
        const { search = '', text = '' } = place.filter ?? {};
        if (isTold) expect(await isTold, at).toBe(true);
        expect([text, search], at).toEqual([filter, place.search.trim() ? place.search : '']);
        const above = Number(text.slice(4) || -1);
        const rest = ['red', 'green', 'blue'].indexOf(search);
        const found = Array.from({ length: 300 }, (_, n) => n).filter(
          (n) => n > above && (!search || n % 3 === rest),
        );
        if (place.filter) await until(() => place.count?.done === true, `the count, ${at}`);
        expect(place.count?.matched ?? 300, at).toBe(found.length);
        hold();
      };
      hold();
      // It comes back only after a second, so not each run has one.
      const lost = seed % 5 === 0 ? random(12) : null;
      for (let step = 0; step < 12; step++) {
        if (step === lost) {
          backend.lose();
          filter = place.applied.filter; // one on its way is lost, and the user is told
          isTold = null;
        }
        const next = pick(random(4) === 0 ? rare : what);
        if (next === 'key' || next === 'enter') {
          ends.push(session.setSearch(pick(words), { isNow: next === 'enter' }));
        } else if (next === 'filter') {
          const text = pick(filters);
          const { applied } = place;
          const isRefused = text === 'level ==' || client.state !== 'open';
          const isThere = session.setFilter(text);
          const from = had.length - 1;
          const at = `"${text}" of seed ${seed}, step ${step}`;
          // One whose place another filter has taken is not told to be there.
          ends.push(
            // Of a list that is not on the screen no topic is told.
            isThere.then(
              (is) => is && expect([...had.slice(from), place.applied.filter], at).toContain(text),
            ),
          );
          filter = isRefused ? applied.filter : text;
          isTold = isRefused ? null : isThere;
        } else if (next === 'back') {
          session.callBackFilter();
          if (place.applied.filter !== filter) isTold = null;
          filter = place.applied.filter;
        } else if (next === 'answers') {
          const { pause, windows } = place;
          backend.release();
          hold();
          await settle();
          // A key has made it old: its rows never come.
          if (pause && place.pause === pause) expect(place.windows === windows, `seed ${seed}`).toBe(true);
        } else if (next === 'late') {
          // The pause is over before the answers come.
          await until(() => place.pause === null, `the end of the pause, seed ${seed}`);
        } else if (next === 'switch') {
          session.activate(file(1));
          if (random(2) === 0) await settle();
          session.activate(file(0));
        } else {
          await isRight(step);
          if (next === 'reload') await session.reload(file(0));
        }
      }
      await isRight(12);
      client.close();
    }
  }, 60_000);

  describe('a search survives', () => {
    it('a lost connection', async () => {
      const shown = await open();
      const { session, client, backend } = shown;
      await session.setFilter('n > 9');
      await session.setSearch('red', { isNow });
      await settle();
      void session.setSearch('blue'); // within the pause
      backend.lose();
      await until(() => client.state === 'open', 'the connection');
      await until(() => session.place?.windows !== null, 'the view');
      expect(opened(shown).at(-1)).toEqual(['blue', 'n > 9']);
      expect(session.place?.filter).toMatchObject({ text: 'n > 9', search: 'blue' });
    });

    /** The connection goes, and the next one stays on its way until the returned function is called. */
    const loseForLong = (backend: TestBackend) => {
      const connect = backend.connect.bind(backend);
      const listeners: ((state: 'closed') => void)[] = [];
      const transport = { state: 'connecting' as 'connecting' | 'closed', send: () => {}, close: () => {} };
      backend.connect = () =>
        Object.assign(transport, {
          onMessage: () => () => {},
          onState: (listener: (state: 'closed') => void) => {
            listeners.push(listener);
            return () => {};
          },
        });
      backend.lose();
      return () => {
        backend.connect = connect;
        transport.state = 'closed';
        for (const listener of listeners) listener('closed');
      };
    };

    it('a connection that is not back when the pause ends', async () => {
      const shown = await open();
      const { session, client, backend } = shown;
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
      const filter = session.setFilter('n > 9');
      const search = session.setSearch('red');
      const connectAgain = loseForLong(backend);
      expect(await Promise.all([filter, search])).toEqual([false, false]);
      expect(session.place).toMatchObject({ search: 'red', opening: null, pause: null });
      backend.reply = () => undefined;
      connectAgain();
      await until(() => client.state === 'open', 'the connection');
      await until(() => session.place?.filter?.search === 'red', 'the search');
    });

    it('a connection that goes while show in context looks for the line', async () => {
      const shown = await open();
      const { session, client, backend, line } = shown;
      await session.setSearch('green', { isNow });
      await drawn(shown);
      backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
      const context = session.showInContext(line(4));
      await until(() => backend.requests('view.open').at(-1)?.spec === null, 'the new view');
      await settle();
      const connectAgain = loseForLong(backend);
      await context;
      expect(session.place).toMatchObject({ search: 'green', opening: null });
      expect(await session.setSearch('red')).toBe(false);
      expect(session.place).toMatchObject({ opening: null, pause: null });
      backend.reply = () => undefined;
      connectAgain();
      await until(() => client.state === 'open', 'the connection');
      await until(() => session.place?.filter?.search === 'red', 'the search');
    });

    it('a reload of the file', async () => {
      const shown = await open();
      const { session, file } = shown;
      await session.setSearch('red', { isNow });
      const { windows } = session.place as Place;
      await session.reload(file(0));
      await until(() => Boolean(session.place?.windows && session.place.windows !== windows), 'the view');
      expect(opened(shown).at(-1)).toEqual(['red', '']);
    });

    it('another file and back, also within the pause', async () => {
      const shown = await open({}, [numbered(20, 'other.jsonl')]);
      const { session, file } = shown;
      const search = session.setSearch('red');
      session.activate(file(1));
      expect(session.place).toMatchObject({ search: 'red', filter: null });
      expect(await search).toBe(true);
      expect(session.place).toMatchObject({ search: 'red', filter: { search: 'red' } });
      session.activate(file(0));
      expect(session.place).toMatchObject({ search: 'red', filter: { search: 'red' } });
    });

    it('also the file, but not the last one', async () => {
      const shown = await open({}, [numbered(20, 'other.jsonl')]);
      const { session, file } = shown;
      const search = session.setSearch('red');
      await session.close(file(0));
      expect(await search).toBe(true);
      expect(session.place).toMatchObject({ search: 'red', filter: { search: 'red' } });
      const blue = session.setSearch('blue');
      await session.close(file(0));
      expect(await blue).toBe(false);
      expect(opened(shown)).not.toContainEqual(['blue', '']);
    });
  });
});

describe('the draft of the popup', () => {
  /** A page with an applied filter, and its draft. */
  const drafted = async (filter: string, samples?: SampleFile[], options: DemoOptions = {}) => {
    const shown = await show(samples, options);
    const { session } = shown;
    if (filter) await session.setFilter(filter);
    const place = session.place as Place;
    const draft = session.draftOf(place);
    await until(() => draft.state.is !== 'asking', 'the answer');
    return { ...shown, place, draft };
  };

  it('begins with the applied filter, and is one for all files and one for each list', async () => {
    const { session, place, draft, file, backend } = await drafted('n > 9', [
      numbered(20),
      { ...fileOf(['{"n": 10, "l": [1]}']), name: 'other.jsonl' },
    ]);
    expect(draft).toMatchObject({ text: 'n > 9', state: { is: 'right' } });
    expect(draft.tree?.nodes).toHaveLength(1);
    expect(backend.requests('analyze').at(-1)).toMatchObject({ file: 1, text: 'n > 9', tree: true });
    expect(session.draftOf(place)).toBe(draft);
    expect(place.filterDraft).toBe(draft);
    session.activate(file(1));
    expect(session.draftOf(session.place as Place)).toBe(draft);
    session.zoomTo(['0', 'l']);
    const other = session.draftOf(session.place as Place);
    expect(other).not.toBe(draft);
    expect(other.state).toEqual({ is: 'empty' });
  });

  it('typing in it applies nothing, and is told', async () => {
    const { session, place, draft, topics, filters } = await drafted('n > 9');
    const asked = filters().length;
    topics.length = 0;
    await draft.setText('n > 10');
    expect(topics).toContain('filter');
    expect(place).toMatchObject({ filter: { text: 'n > 9' }, isDraft: false });
    expect(filters()).toHaveLength(asked);
    expect(session.place?.filterDraft?.text).toBe('n > 10');
  });

  it('as it is applied, it begins anew with another filter', async () => {
    const { session, draft } = await drafted('n > 9 and odd');
    await draft.layOut(); // only white space
    expect(draft.text).toBe('n > 9\nand odd');
    await session.useCondition('n < 50', true);
    expect(draft.text).toBe('n > 9 and odd and n < 50');
    await until(() => draft.state.is === 'right', 'the answer');
    await draft.undo(); // the applied filter is no step
    expect(draft.text).toBe('n > 9 and odd and n < 50');
    // Taken away from the bar.
    await session.setFilter('');
    expect(draft).toMatchObject({ text: '', state: { is: 'empty' } });
    await session.useCondition('odd', true);
    expect(draft.text).toBe('odd');
  });

  it('one that differs stays', async () => {
    const { session, draft } = await drafted('n > 9');
    await draft.setText('n > 10');
    await session.useCondition('odd', true);
    expect(draft.text).toBe('n > 10');
    await session.setFilter('');
    expect(draft.text).toBe('n > 10');
  });

  it('one with a row that is not finished stays', async () => {
    const { session, draft } = await drafted('n > 9');
    const { tree } = draft;
    if (!tree) throw new Error('there is no tree');
    const row = { not: false, field: 'odd', op: '==', right: [], rightIs: 'value' as const };
    await draft.setTree({ ...tree, nodes: [...tree.nodes, row] });
    expect(draft.state).toMatchObject({ is: 'unfinished', field: 'odd' });
    await session.setFilter('n > 20');
    expect(draft.tree?.nodes).toHaveLength(2);
  });

  it('applied from the popup, it keeps its steps', async () => {
    const { session, draft } = await drafted('n > 9');
    await draft.setText('n > 10  and odd');
    expect(await session.setFilter(draft.text)).toBe(true);
    expect(draft.text).toBe('n > 10  and odd');
    await draft.layOut();
    await draft.undo();
    expect(draft.text).toBe('n > 9');
    await draft.undo(true);
    // The words are known, so it is as it is applied.
    await session.setFilter('n > 11');
    expect(draft.text).toBe('n > 11');
  });

  it('a search leaves it', async () => {
    const { session, draft } = await drafted('n > 9');
    await draft.setText('n > 10');
    await draft.setText('n > 9');
    await draft.setText('n > 9 and odd');
    await session.setFilter(draft.text);
    await draft.layOut();
    await session.setSearch('true', { isNow: true });
    expect(draft.text).toBe('n > 9\nand odd');
    await draft.undo(); // one step for all that was typed
    expect(draft.text).toBe('n > 9');
  });

  it('an answer that was lost is asked for again', async () => {
    const samples = [{ ...fileOf(['{"n": 10, "l": [1]}']), name: 'list.jsonl' }];
    const { session, backend, client, draft } = await drafted('n > 9', samples);
    backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
    const typed = draft.setText('n > 10');
    session.zoomTo(['0', 'l']);
    void session.draftOf(session.place as Place).setText('n > 1'); // it ends the request before
    backend.release();
    await typed;
    expect(draft.state).toEqual({ is: 'asking' });
    // As long as another list is on the screen, nobody is asked: it has other fields.
    const asked = backend.count('analyze');
    await draft.setText('n > 12');
    expect(backend.count('analyze')).toBe(asked);
    session.zoomTo([]);
    await until(() => draft.state.is === 'right', 'the answer');

    backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
    void draft.setText('n > 11');
    backend.lose();
    backend.reply = () => undefined;
    await until(() => client.state === 'open', 'the connection');
    await until(() => draft.state.is === 'right', 'the answer after the connection');
    expect(draft.text).toBe('n > 11');
  });

  it('a list under a box and the draft', async () => {
    const { session, backend, draft } = await drafted('n > 9');
    backend.sent.length = 0;
    const typed = draft.setText('n > 10');
    const input = session.analyze('n > 3', 5);
    const older = session.complete('n == ', 5);
    const completed = session.complete('odd == ', 7);
    await typed;
    expect(draft).toMatchObject({ state: { is: 'right' }, answer: { tree: { kind: 'level' } } });
    // Until v8 the bar of today asks too, in the lane of the lists of the program.
    expect(await input).toBeNull();
    expect(await older).toBeNull();
    const list = await completed;
    expect(list?.completions.map(({ label }) => label)).toContain('true');
    expect(list).not.toHaveProperty('tree');
    expect(backend.requests('analyze').map(({ text, tree }) => [text, tree])).toEqual([
      ['n > 10', true],
      ['n > 3', undefined],
      ['n == ', undefined],
      ['odd == ', undefined],
    ]);
  });
});
