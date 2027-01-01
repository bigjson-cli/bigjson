// @vitest-environment happy-dom
// The joined list between the real scroller and the real window caches, on the demo server.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { Joined, type Part } from '../src/joined.ts';
import { ROOT } from '../src/jsontext.ts';
import { UI_FILES_AHEAD, UI_VIEWS_KEPT } from '../src/limits.ts';
import { Line } from '../src/lines.ts';
import type {
  Direction,
  Limits,
  OpenFile,
  RecordId,
  RequestMessage,
  WindowFrom,
} from '../src/protocol/index.ts';
import { rowKey, splitKey } from '../src/rowkey.ts';
import { type Listed, Scroller, type Source } from '../src/scroller.ts';
import { data, type Text } from '../src/text.ts';
import { Windows } from '../src/windows.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { randomFrom } from './joined.ts';
import { fileOf, giveSizes, LINE } from './view.ts';

/** They draw thousands of rows. They end by what the list shows, and this only when it never does. */
const LONG = 60_000;

let ends: (() => void)[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const end of ends.splice(0)) end();
  ends = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** What the data view makes of a window cache, as far as the list asks for it: one line for each record. */
class Rows implements Source {
  readonly key: string;
  readonly windows: Windows;
  readonly #lines = new Map<RecordId, readonly Line[]>();

  constructor(key: string, windows: Windows) {
    this.key = key;
    this.windows = windows;
  }
  has = (id: RecordId) => this.windows.record(id) !== null;
  record = (id: RecordId) => this.windows.record(id);
  lines(id: RecordId): readonly Line[] {
    const known = this.#lines.get(id) ?? [new Line(rowKey(this, id), ROOT, 'compact')];
    this.#lines.set(id, known);
    return known;
  }
  draw = (line: Line) => rowOf(line);
  next(id: RecordId, dir: Direction): RecordId | 'pending' | 'end' {
    const next = this.windows.next(id, dir);
    return typeof next === 'string' ? next : next.id;
  }
  failure = (dir: Direction) => this.windows.failure(dir)?.message ?? null;
  retry = () => this.windows.retry();
  fraction(id: RecordId, share: number): number {
    const { start, end } = this.windows.view;
    const record = this.windows.record(id);
    return record && end ? (record.at - start + share * (record.bytes ?? 0)) / (end - start) : 0;
  }
  inLines = (): null => null;
  listed(): Listed {
    this.windows.complete();
    return {
      rows: this.windows.records.map(({ id }) => id),
      isWhole: this.windows.all !== null,
      isComing: false,
    };
  }
  size = (id: RecordId) => this.lines(id).length;
  readonly isAnyOpen = false;
  readonly hasMore = false;
  readonly state = '';
  seek(from: WindowFrom, dir: Direction, found: (id: RecordId | null) => void): void {
    this.windows.seek(from, dir, (record) => found(record?.id ?? null));
  }
  stopSeek = () => this.windows.stopSeek();
  get seeking(): boolean {
    return this.windows.seeking;
  }
  get stopped(): boolean {
    return this.windows.stopped !== null;
  }
  moved = () => this.windows.moved();
  isFirstRecord = (id: RecordId) => this.windows.record(id)?.number === 1;
  /** Nobody counts here, so of a filtered file it is not known. */
  get isEmpty(): boolean {
    return this.windows.isEmpty && !this.windows.view.records;
  }
  look = (top: RecordId, bottom: RecordId, dir: Direction) => this.windows.look(top, bottom, dir);
  readonly note = '';
  readonly isPartly = false;
  digits = () => 3;
}

function rowOf(line: Line): HTMLElement {
  const row = document.createElement('div');
  row.className = 'row';
  row.dataset.key = line.id;
  return row;
}

interface Options {
  filter?: string;
  /** Called when all has been read once. */
  prepare?: (backend: TestBackend) => void;
}

/** Shows files with so many records each, of which record `n` is `{"n":n}`. */
async function show(counts: readonly number[], { filter, prepare }: Options = {}) {
  const samples = counts.map(
    (count, at): SampleFile => ({
      ...fileOf(Array.from({ length: count }, (_, i) => `{"n":${i}}`)),
      name: `${at}.jsonl`,
    }),
  );
  const backend = new TestBackend(new DemoServer({ samples }));
  const client = testClient(backend);
  await until(() => client.hello !== null, 'the answer to hello');
  const infos = client.hello?.files as OpenFile[];
  const live: string[] = [];
  const opened: string[] = [];
  let most = 0;

  class Place implements Part {
    readonly key: string;
    readonly info: OpenFile;
    readonly isEmpty = false;
    readonly isCounting = false;
    readonly records = null;
    readonly reading = '';
    source: Rows | null = null;
    failed: Text | null = null;
    #isOpening = false;

    constructor(info: OpenFile) {
      this.info = info;
      this.key = `${info.id}`;
    }
    get bytes(): number {
      return this.info.size;
    }
    open(): void {
      if (this.#isOpening) return;
      this.#isOpening = true;
      void this.#open().then(() => joined.changed());
    }
    async #open(): Promise<void> {
      const { id, size } = this.info;
      const spec = filter === undefined ? null : ({ mode: 'filter', text: filter } as const);
      try {
        const { view } = await client.request('view.open', { file: id, container: [], spec });
        const limits = client.hello?.limits;
        if (!limits) return;
        const windows = new Windows(client, id, [], view, limits, { fraction: 0, size }, spec !== null);
        windows.onChange(() => joined.changed());
        windows.onFailure(() => joined.changed());
        this.source = new Rows(this.key, windows);
        opened.push(this.key);
        live.push(this.key);
        most = Math.max(most, live.length);
        // The oldest one that nobody needs goes.
        const old = live.map((key) => places.get(key) as Place).find((place) => !joined.needs(place));
        if (live.length > UI_VIEWS_KEPT) old?.close();
      } catch {
        this.failed = data('It is locked.');
      } finally {
        this.#isOpening = false;
      }
    }
    close(): void {
      this.source?.windows.close();
      this.source = null;
      live.splice(live.indexOf(this.key), 1);
    }
  }

  const places = new Map(infos.map((info) => [`${info.id}`, new Place(info)]));
  const joined = new Joined([...places.values()], {
    changed: (hold) => scroller.changed(hold),
    length: () => null,
    draw: rowOf,
  });
  const host = document.createElement('div');
  document.body.replaceChildren(host);
  /** The ids of the records of a file that is read alone. */
  const readAlone = async ({ id, size }: OpenFile): Promise<string[]> => {
    const spec = filter === undefined ? null : ({ mode: 'filter', text: filter } as const);
    const { view } = await client.request('view.open', { file: id, container: [], spec });
    const limits = client.hello?.limits as Limits;
    const windows = new Windows(client, id, [], view, limits, { fraction: 0, size }, true);
    let first: string | null | undefined;
    windows.seek({ fraction: 0 }, 1, (record) => {
      first = record?.id ?? null;
    });
    await until(() => first !== undefined, 'the first record');
    const found: string[] = [];
    for (let at = first ?? 'end'; at !== 'end'; ) {
      found.push(`${id}/${at}`);
      await until(() => windows.next(at, 1) !== 'pending', 'the next record');
      const next = windows.next(at, 1);
      at = typeof next === 'string' ? 'end' : next.id;
    }
    windows.close();
    return found;
  };
  const all = (await Promise.all(infos.map(readAlone))).flat();
  prepare?.(backend);

  const keys = () =>
    [...host.querySelectorAll<HTMLElement>('.flow .row')].map(({ dataset }) => dataset.key as string);
  /** All that was on the screen. */
  const seen = new Set<string>();
  /** Frames in which rows stood together that are no neighbours. */
  const wrong: string[][] = [];
  /** What may be left out between two rows, because its file has failed. */
  let expected = all;
  const nothing = () => {};
  const scroller: Scroller = new Scroller(host, {
    frame: () => {
      const shown = keys();
      for (const key of shown) seen.add(key);
      const at = expected.indexOf(shown[0] as string);
      if (shown.some((key, i) => expected[at + i] !== key)) wrong.push(shown);
    },
    current: nothing,
    left: nothing,
    drag: (fraction) => scroller.jump({ fraction }, fraction >= 1 ? -1 : 1, fraction >= 1 ? 'bottom' : 'top'),
    release: nothing,
    tip: () => data(''),
    isOff: () => false,
  });
  ends.push(() => client.close());
  return {
    ...{ backend, client, joined, scroller, host, places, all, keys, wrong, opened, live },
    most: () => most,
    expect: (keys: string[]) => {
      expected = keys;
    },
    start: () => scroller.show(joined, { anchor: null, fraction: 0, current: null }, false),
    /** Moves until a record is on the screen, and gives all that were seen, in the order of the list. */
    scroll: async (move: () => void, to: string, isFull = true): Promise<Set<string>> => {
      seen.clear();
      for (const key of keys()) seen.add(key);
      while (!keys().includes(to)) {
        const before = scroller.anchor && { ...scroller.anchor };
        move();
        // Until it has moved: a border can wait for the server.
        await until(() => {
          const now = scroller.anchor;
          return keys().includes(to) || now?.id !== before?.id || now?.px !== before?.px;
        }, `a move from ${before?.id}`);
        // What a move could not walk yet comes on top of the next one.
        await settle();
        if (isFull) await until(() => keys().includes(to) || keys().length > 20, `rows behind ${before?.id}`);
      }
      return new Set(seen);
    },
  };
}

const page = 20 * LINE;

it(
  'every record once and in order, by wheel, by page and by thumb',
  async () => {
    const random = randomFrom(3);
    const list = await show(Array.from({ length: 60 }, () => Math.max(0, random(40) - 10)));
    list.start();
    await until(() => list.keys().length > 20, 'the first rows');
    expect(list.keys()[0]).toBe(list.all[0]);
    const [first, last] = [list.all[0] as string, list.all.at(-1) as string];
    const down = await list.scroll(() => list.scroller.moveBy(1 + random(page)), last);
    expect([...down]).toEqual(list.all);
    const up = await list.scroll(() => list.scroller.page(-1), first);
    expect(up).toEqual(new Set(list.all));
    list.scroller.jump({ fraction: 1 }, -1, 'bottom');
    await until(() => list.keys().includes(last), 'the last row');
    list.scroller.jump({ fraction: 0.5 }, 1, 'top');
    await until(() => list.scroller.anchor?.id !== undefined && !list.keys().includes(last), 'the middle');
    await settle();
    expect(list.scroller.fraction).toBeGreaterThan(0.4);
    expect(list.scroller.fraction).toBeLessThan(0.6);
    expect(list.wrong).toEqual([]);
    expect(list.most()).toBeLessThanOrEqual(UI_VIEWS_KEPT + 1); // the new one is there before the old one goes
  },
  LONG,
);

it(
  'with a filter that most files have nothing for',
  async () => {
    const random = randomFrom(5);
    const counts = Array.from({ length: 50 }, () => 5 + random(20));
    const list = await show(counts, { filter: 'n >= 18' });
    expect(list.all.length).toBeGreaterThan(20);
    list.start();
    const [first, last] = [list.all[0] as string, list.all.at(-1) as string];
    await until(() => list.keys().includes(first), 'the first rows');
    const down = await list.scroll(() => list.scroller.moveBy(3 * LINE), last);
    expect([...down]).toEqual(list.all);
    await list.scroll(() => list.scroller.moveBy(-3 * LINE), first);
    expect(list.wrong).toEqual([]);
  },
  LONG,
);

it('nothing matches in forty files, and nobody counts', async () => {
  const list = await show(
    Array.from({ length: 40 }, () => 3),
    { filter: 'n > 100' },
  );
  list.start();
  await until(() => list.scroller.nothing === 'empty', 'the end of the search');
  await settle();
  expect(list.scroller.nothing).toBe('empty');
  expect(list.opened.length).toBeLessThanOrEqual(80);
  const { length } = list.opened;
  list.joined.changed();
  await settle();
  expect(list.opened).toHaveLength(length);
});

it('the next files are there before one comes to the border', async () => {
  const list = await show(Array.from({ length: 200 }, () => 30));
  list.start();
  await until(() => list.keys().length > 20, 'the first rows');
  await settle();
  expect(list.opened).toHaveLength(1 + UI_FILES_AHEAD);
  for (let i = 0; i < 60; i++) {
    list.scroller.moveBy(5 * LINE);
    await settle();
    // The view and its margin are full with each frame: nobody waits.
    expect(list.keys().length).toBeGreaterThanOrEqual(23);
  }
  expect(splitKey(list.scroller.anchor?.id as string).file).not.toBe('1');
  expect(list.wrong).toEqual([]);
});

it('a file whose windows fail, and one that cannot be opened', async () => {
  const list = await show([30, 30, 30, 30], {
    prepare: (backend) => {
      backend.reply = (message) =>
        message.op === 'view.open' && message.file === 3 ? failure('internal') : undefined;
    },
  });
  const { backend, places } = list;
  const refuse = backend.reply;
  backend.reply = (message) => {
    const broken = places.get('2')?.source?.windows.view.id;
    if (message.op === 'view.window' && message.view === broken) return failure('internal');
    return refuse(message);
  };
  const readable = list.all.filter((key) => !/^[23]\//.test(key));
  const expected = readable.toSpliced(30, 0, '2/unread', '3/');
  list.expect(expected);
  list.start();
  await until(() => list.keys().length > 20, 'the first rows');
  const seen = await list.scroll(() => list.scroller.moveBy(3 * LINE), list.all.at(-1) as string);
  expect([...seen]).toEqual(expected);
  expect(list.wrong).toEqual([]);
});

it('a border whose window has failed once goes on with the next move', async () => {
  let failures = 0;
  const list = await show([30, 30]);
  list.backend.reply = (message) => {
    const { view } = list.places.get('2')?.source?.windows ?? {};
    // The question whether something stands before the first record.
    if (message.op !== 'view.window' || message.view !== view?.id || message.dir !== -1) return undefined;
    failures += 1;
    return failures === 1 ? failure('internal') : undefined;
  };
  list.expect(list.all.toSpliced(30, 0, '2/above'));
  list.start();
  await until(() => list.keys().length > 20, 'the first rows');
  const seen = await list.scroll(() => list.scroller.moveBy(5 * LINE), list.all.at(-1) as string, false);
  expect(failures).toBeGreaterThan(1);
  expect([...seen].filter((key) => key !== '2/above')).toEqual(list.all);
});

it(
  'more files on the screen than views are kept',
  async () => {
    const list = await show(Array.from({ length: 90 }, () => 1));
    list.start();
    await until(() => list.keys().length > 20, 'the first rows');
    const [first, last] = [list.all[0] as string, list.all.at(-1) as string];
    expect([...(await list.scroll(() => list.scroller.moveBy(3 * LINE), last))]).toEqual(list.all);
    await list.scroll(() => list.scroller.moveBy(-3 * LINE), first);
    // It comes to rest: no view is opened in the place of another one.
    await settle();
    const { length } = list.opened;
    await settle();
    expect(list.opened).toHaveLength(length);
    expect(list.wrong).toEqual([]);
  },
  LONG,
);

it(
  'by the arrow keys over borders',
  async () => {
    const list = await show([3, 0, 2, 1, 30]);
    list.start();
    await until(() => list.keys().length > 20, 'the first rows');
    list.scroller.jump({ fraction: 0 }, 1, 'select');
    await until(() => list.scroller.current !== null, 'a current line');
    const walk = async (dir: Direction) => {
      const keys = [list.scroller.current?.id];
      for (let i = 1; i < list.all.length; i++) {
        list.scroller.selectNeighbour(dir);
        await until(() => list.scroller.current?.id !== keys.at(-1), `the row beside ${keys.at(-1)}`);
        keys.push(list.scroller.current?.id);
      }
      return keys;
    };
    expect(await walk(1)).toEqual(list.all);
    expect(await walk(-1)).toEqual(list.all.toReversed());
    expect(list.wrong).toEqual([]);
  },
  LONG,
);

it(
  'a disk that fails in the middle of a file',
  async () => {
    const list = await show([100, 1_000, 50]);
    let isBroken = true;
    list.backend.reply = (message) => {
      const { view } = list.places.get('2')?.source?.windows ?? {};
      if (!isBroken || message.op !== 'view.window' || message.view !== view?.id) return undefined;
      return 'id' in message.from && message.dir === 1 ? failure('internal') : undefined;
    };
    const there = list.all
      .filter((key) => key.startsWith('2/'))
      .slice(0, list.client.hello?.limits.windowRecords);
    const others = (file: string) => list.all.filter((key) => key.startsWith(file));
    const expected = [...others('1/'), ...there, '2/below', ...others('3/')];
    list.expect(expected);
    list.start();
    await until(() => list.keys().length > 20, 'the first rows');
    const [first, last] = [expected[0] as string, expected.at(-1) as string];
    expect([...(await list.scroll(() => list.scroller.page(1), last))]).toEqual(expected);
    expect(await list.scroll(() => list.scroller.page(-1), first)).toEqual(new Set(expected));
    expect(list.wrong).toEqual([]);
    isBroken = false;
    list.scroller.jump({ fraction: 0 }, 1, 'top');
    // It is asked again when it comes near, and the rest takes the place of the row.
    await list.scroll(() => list.scroller.page(1), there.at(-1) as string);
    await until(
      () => list.joined.next(there.at(-1) as string, 1) === list.all[100 + there.length],
      'the rest',
    );
    list.expect(list.all);
    list.wrong.length = 0;
    list.scroller.jump({ fraction: 0 }, 1, 'top');
    await until(() => list.keys()[0] === first, 'the first rows');
    expect([...(await list.scroll(() => list.scroller.page(1), last))]).toEqual(list.all);
    expect(list.wrong).toEqual([]);
  },
  LONG,
);

it('one failure from below: the last records take the place of the row, and nothing is passed unseen', async () => {
  const list = await show([100, 1_000, 50]);
  let failures = 0;
  list.backend.reply = (message) => {
    const { view } = list.places.get('2')?.source?.windows ?? {};
    if (message.op !== 'view.window' || message.view !== view?.id || failures > 0) return undefined;
    failures += 1;
    return failure('internal');
  };
  const third = list.all.findIndex((key) => key.startsWith('3/'));
  list.expect(list.all.toSpliced(third, 0, '2/unread'));
  list.start();
  await until(() => list.keys().length > 20, 'the first rows');
  // Near the end, so that the file above is met from below.
  list.scroller.jump({ id: list.all[third] as string }, 1, 'top');
  await until(() => list.keys().some((key) => key.startsWith('3/')), 'the last file');
  await list.scroll(() => list.scroller.moveBy(-LINE), '2/unread', false);
  await settle();
  expect(list.keys().slice(0, 2)).toEqual(['2/unread', list.all[third]]);
  list.scroller.moveBy(-LINE);
  await until(() => list.keys()[0] === list.all[third - 1], 'the last record of the file');
  await settle();
  expect(list.keys()).toContain(list.all[third]);
  expect(list.keys()).not.toContain('2/unread');
  list.expect(list.all); // the row has gone
  list.wrong.length = 0;
  await list.scroll(() => list.scroller.moveBy(-3 * LINE), list.all[third - 60] as string, false);
  expect(list.wrong).toEqual([]);
});

it('the end stays the end when records take the place of a row above it', async () => {
  const list = await show([100, 1_000, 5]);
  let isBroken = true;
  list.backend.reply = (message) => {
    const { view } = list.places.get('2')?.source?.windows ?? {};
    return isBroken && message.op === 'view.window' && message.view === view?.id
      ? failure('internal')
      : undefined;
  };
  list.expect([]);
  list.start();
  await until(() => list.keys().length > 20, 'the first rows');
  list.scroller.jump({ fraction: 1 }, -1, 'bottom');
  await until(() => list.keys().includes('2/unread') && list.keys().length === 20, 'the end');
  await settle();
  const last = list.all.slice(-5);
  expect(list.keys().slice(-6)).toEqual(['2/unread', ...last]);
  isBroken = false;
  list.joined.moved();
  list.scroller.schedule();
  await until(() => !list.keys().includes('2/unread'), 'the records');
  await settle();
  expect(list.keys()).toEqual(list.all.slice(-20));
});

it('records that take the place of a row do not undo a jump that no frame has shown', async () => {
  const list = await show([100, 1_000, 5]);
  const isOfSecond = (message: object) =>
    'view' in message && message.view === list.places.get('2')?.source?.windows.view.id;
  const isRead = (message: RequestMessage) => message.op === 'view.window' && isOfSecond(message);
  list.backend.reply = (message) => (isRead(message) ? failure('internal') : undefined);
  list.start();
  await until(() => list.keys().length > 20, 'the first rows');
  list.scroller.jump({ fraction: 1 }, -1, 'bottom');
  await until(() => list.keys().includes('2/unread') && list.keys().length === 20, 'the end');
  await settle();
  list.backend.reply = (message) => (isRead(message) ? 'hold' : undefined);
  list.joined.moved();
  list.scroller.schedule();
  await settle();
  const frames: (() => void)[] = [];
  vi.stubGlobal('requestAnimationFrame', (frame: () => void) => frames.push(frame));
  list.scroller.jump({ fraction: 0 }, 1, 'top');
  await settle();
  expect(list.scroller.anchor?.id).toBe(list.all[0]);
  list.backend.release();
  await settle();
  vi.stubGlobal('requestAnimationFrame', (frame: () => void) => setTimeout(frame));
  for (const frame of frames) frame();
  await settle();
  expect(list.keys()[0]).toBe(list.all[0]);
});

/** Files of 100, 1,000 and 100 records. A window beside those of the second one that are here fails one way. */
async function failingBeside(way: Direction) {
  const list = await show([100, 1_000, 100]);
  const state = { isBroken: true };
  list.backend.reply = (message) => {
    const { view } = list.places.get('2')?.source?.windows ?? {};
    const isBeside = message.op === 'view.window' && message.view === view?.id && !message.inclusive;
    return state.isBroken && isBeside && message.dir === way ? failure('internal') : undefined;
  };
  list.expect(list.all);
  list.start();
  await until(() => list.keys().length > 20, 'the first rows');
  return { list, state, second: list.all.filter((key) => key.startsWith('2/')) };
}

it(
  'a page and the wheel pass nothing unseen after one failure in the middle of a file',
  async () => {
    for (const [way, move] of [
      [1, 'page'],
      [-1, 'page'],
      [-1, 'wheel'],
    ] as const) {
      const { list, state, second } = await failingBeside(way);
      const row = way === 1 ? '2/below' : '2/above';
      const go = () => (move === 'page' ? list.scroller.page(way) : list.scroller.moveBy(way * 3 * LINE));
      list.scroller.jump({ id: (way === 1 ? second[0] : second.at(-1)) as string }, way, 'top');
      await until(() => list.keys().some((key) => key.startsWith('2/')), 'the file');
      const before = await list.scroll(go, row, false);
      await settle();
      state.isBroken = false;
      const end = (way === 1 ? second.at(-1) : second[0]) as string;
      const after = await list.scroll(go, end, false);
      expect(second.filter((key) => !before.has(key) && !after.has(key))).toEqual([]);
    }
  },
  LONG,
);

it(
  'the rows behind a file that fails for good stay drawn while it is asked again',
  async () => {
    const list = await show([60, 1_000, 60]);
    list.backend.inTurns = true;
    list.backend.reply = (message) => {
      const { view } = list.places.get('2')?.source?.windows ?? {};
      return message.op === 'view.window' && message.view === view?.id ? failure('internal') : undefined;
    };
    list.expect(list.all.filter((key) => !key.startsWith('2/')).toSpliced(60, 0, '2/unread'));
    list.start();
    await until(() => list.keys().length > 20, 'the first rows');
    await list.scroll(() => list.scroller.moveBy(3 * LINE), '2/unread', false);
    await list.scroll(() => list.scroller.moveBy(3 * LINE), '3/0', false);
    for (let frame = 0; frame < 150; frame++) {
      list.scroller.moveBy(4);
      await new Promise((resolve) => setTimeout(resolve));
      expect(list.keys().length).toBeGreaterThanOrEqual(23);
    }
    expect(list.wrong).toEqual([]);
  },
  LONG,
);

it('the arrow keys wait at a row too, while what is missing there is on its way', async () => {
  const { list, state, second } = await failingBeside(1);
  list.scroller.jump({ id: second[0] as string }, 1, 'top');
  await until(() => list.keys()[0] === second[0], 'the file');
  await list.scroll(() => list.scroller.page(1), '2/below', false);
  await settle();
  const next = second[second.indexOf(list.joined.next('2/below', -1)) + 1];
  list.scroller.select(list.joined.lines('2/below')[0] as Line);
  expect(list.scroller.current?.id).toBe('2/below');
  state.isBroken = false;
  list.backend.reply = () => 'hold';
  list.scroller.moveBy(1);
  await settle();
  list.scroller.selectNeighbour(1);
  expect(list.scroller.current?.id).toBe('2/below');
  list.backend.release();
  await until(() => list.keys().includes(next as string), 'the rest of the file');
});
