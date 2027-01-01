// @vitest-environment happy-dom
// The data view on the demo server: scrolling, folding, keys and clicks. The view
// has 20 lines, unless a test says otherwise.
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile, type SampleList, type SampleRecord } from '../src/demo/data.ts';
import type { Editing } from '../src/editing.ts';
import type { LineRef } from '../src/files.ts';
import type { FileId } from '../src/protocol/index.ts';
import { Scroller, type Source } from '../src/scroller.ts';
import { data } from '../src/text.ts';
import * as pending from '../src/texts/pending.ts';
import * as recordTexts from '../src/texts/records.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];
const SLOW = { indexing: { steps: 4, every: 1_000_000 } }; // the first step never comes
/** Records that open to 5 lines: `{`, three members, `}`. */
const records = (count: number) =>
  fileOf(Array.from({ length: count }, (_, i) => `{"n":${i + 1},"b":"x","c":null}`));
const small = records(1_000);

/**
 * For tests that draw thousands of rows: they need seconds, and more when other jobs run beside.
 * They end by what the view shows, and this only when it never does.
 */
const PATIENCE = 60_000;

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

async function show(...args: Parameters<typeof showView>): Promise<Shown> {
  const shown = await showView(...args);
  open.push(shown);
  await drawn(shown);
  return shown;
}
const showSmall = (sizes?: Parameters<typeof showView>[1]) => show({ samples: [small] }, sizes);

async function goTo(shown: Shown, target: Parameters<Shown['session']['goTo']>[0]): Promise<void> {
  shown.session.goTo(target);
  await settle();
}
/** Clicks on a row, not on something that acts. With Alt, which leaves a record as it is. */
async function select(shown: Shown, index: number): Promise<void> {
  shown.click(shown.rows()[index], { altKey: true });
  await settle();
}
async function press(shown: Shown, key: string, more?: KeyboardEventInit): Promise<KeyboardEvent> {
  const event = shown.key(key, more);
  await settle();
  return event;
}
/** The number of the record at the top. */
const top = ({ view }: Shown) => view.top?.record.number;
const lastLine = (shown: Shown) => shown.line(shown.rows().length - 1);
/** mulberry32, from 0 to 1. */
function random(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

describe('scrolling', () => {
  async function goDownAndUp(isOpen: boolean): Promise<void> {
    const heightOf = (row: HTMLElement) => LINE * (1 + ((row.textContent?.length ?? 0) % 3));
    const shown = await show({ samples: [isOpen ? events : records(20_000)] }, isOpen ? { heightOf } : {});
    if (isOpen) {
      shown.session.look.wrap = true;
      shown.session.emit('look');
      shown.session.foldAll(true, 3);
    }
    await goTo(shown, { number: 5_000 });
    shown.wheel(7);
    await settle();
    const start = { ...shown.anchor() };
    expect(start.px).toBe(7);

    const next = random(1);
    const steps = Array.from({ length: 500 }, () => Math.floor(next() * 400));
    const pause = async () => {
      if (next() < 0.3) await new Promise((resolve) => setTimeout(resolve));
    };
    for (const step of steps) {
      shown.wheel(step);
      await pause();
    }
    await until(() => (top(shown) ?? 0) > 5_000 + (isOpen ? 50 : 3_000));
    await settle();
    for (const step of steps) {
      shown.wheel(-step);
      await pause();
    }
    await until(() => shown.anchor().id === start.id);
    await settle();
    expect(shown.anchor()).toEqual(start);
  }

  it(
    'down and up again',
    async () => {
      await goDownAndUp(false);
      await goDownAndUp(true); // open records, whose lines have several heights
    },
    PATIENCE,
  );

  it('wheel units', async () => {
    const shown = await showSmall();
    shown.wheel(3, { deltaMode: 1 });
    await settle();
    expect(top(shown)).toBe(4);
    shown.wheel(1, { deltaMode: 2 });
    await settle();
    expect(top(shown)).toBe(24);
    expect(shown.wheel(100, { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(shown.wheel(0, { deltaX: 100 }).defaultPrevented).toBe(false);
    await settle();
    expect(top(shown)).toBe(24);
  });

  it('the anchor survives late records', async () => {
    const shown = await show({ samples: [events] });
    await goTo(shown, { number: 1_000 });
    shown.wheel(180 * LINE + 5); // still in the cache
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    await settle();
    shown.wheel(15 * LINE);
    await settle();
    const line = shown.line(0);
    const y = shown.y(line);
    const count = shown.rows().length;
    expect(count).toBeLessThan(20); // the records below are not there
    shown.backend.release();
    await until(() => shown.rows().length > count);
    await settle();
    expect(shown.line(0)).toEqual(line);
    expect(shown.y(line)).toBe(y);
  });

  it('the end has no gap', async () => {
    const shown = await showSmall({ height: 445 });
    await goTo(shown, 'last');
    expect(shown.numbers().at(-1)).toBe('1,000');
    expect(shown.y(lastLine(shown))).toBe(445 - LINE);
    shown.wheel(10_000);
    await settle();
    expect(shown.y(lastLine(shown))).toBe(445 - LINE);

    const { place } = shown;
    shown.session.toggleFold(lastLine(shown));
    await settle();
    await goTo(shown, 'first');
    await goTo(shown, 'last');
    expect(lastLine(shown)).toMatchObject({ kind: 'close', id: place().anchor && lastLine(shown).id });
    expect(shown.y(lastLine(shown))).toBe(445 - LINE);
  });

  it('a short container starts at the top', async () => {
    const shown = await show({ samples: [fileOf(['1', '2', '3'])] });
    expect(shown.numbers()).toEqual(['1', '2', '3']);
    expect(shown.y(shown.line(0))).toBe(0);
    expect(shown.thumb().isHidden).toBe(true);
    await goTo(shown, 'last');
    shown.wheel(500);
    await settle();
    expect(shown.y(shown.line(0))).toBe(0);
    expect(shown.thumb().isHidden).toBe(true);
  });
});

describe('what stays in place', () => {
  it('folding keeps the line', async () => {
    const shown = await showSmall();
    shown.wheel(100 * LINE + 9);
    await settle();
    const line = shown.line(8);
    const y = shown.y(line);
    expect(y).toBe(8 * LINE - 9);
    shown.session.toggleFold(line);
    await settle();
    expect(shown.y({ ...line, kind: 'open' })).toBe(y);
    expect(shown.rows()).toHaveLength(24); // 20, a part of one, and three more
    expect(shown.texts().slice(8, 13)).toEqual(['{', '"n": 109,', '"b": "x",', '"c": null', '}']);
    shown.session.toggleFold(shown.line(8));
    await settle();
    expect(shown.y(line)).toBe(y);
    expect(shown.texts()[9]).toMatch(/^\{"n":110/);
  });

  it('a line that is held keeps its place when lines above it come or go', async () => {
    const text = '{"a":{"x":1,"y":2},"b":1,"c":2,"d":3,"e":4,"f":5}';
    const shown = await showView({ samples: [fileOf(Array.from({ length: 60 }, () => text))] });
    await drawn(shown);
    shown.session.foldAll(true, 9);
    shown.session.goTo({ number: 30 });
    await until(() => shown.numbers()[0] === '30', 'the record');
    await settle();
    // `{`, `a`, `x`, `y`, `}`, `b`: the line of `a` is folded above it.
    const [root, a, b] = [shown.line(0), shown.line(1), shown.line(5)];
    expect(b.key).toBe('["b"]');
    const y = shown.y(b);
    const { folds } = shown.place();
    shown.session.view.update(() => folds.setOpen(a.id, a.path, false), b);
    await settle();
    expect(shown.y(b)).toBe(y);
    // It goes with its record, which has fewer lines then: that takes its place.
    shown.session.view.update(() => folds.setOpen(root.id, [], false), b);
    await settle();
    expect(shown.y({ ...root, kind: 'compact' })).toBe(y);
    // Also at the top, and where each line has a height of its own.
    shown.session.view.update(() => folds.setOpen(root.id, [], true));
    shown.session.toggleLook('wrap');
    await settle();
    shown.wheel(shown.y(b));
    await settle();
    expect(shown.y(b)).toBe(0);
    shown.session.view.update(() => folds.setOpen(root.id, [], false), b);
    await settle();
    expect(shown.y({ ...root, kind: 'compact' })).toBe(0);
  });

  it('collapse all keeps the top', async () => {
    const shown = await showSmall();
    shown.session.foldAll(true, 2);
    await settle();
    shown.wheel(12 * LINE + 3); // in the third record
    await settle();
    expect(shown.line(0).path).toEqual(['b']);
    const { id } = shown.line(0);
    shown.session.foldAll(false);
    await settle();
    expect(shown.anchor()).toEqual({ id, line: 0, px: 0 });
    expect(top(shown)).toBe(3);
  });

  it('another depth keeps the top line', async () => {
    const texts = Array.from({ length: 50 }, (_, i) => `{"a":{"x":1,"y":2},"b":${i}}`);
    const shown = await show({ samples: [fileOf(texts)] });
    shown.session.foldAll(true, 2);
    shown.wheel(12 * LINE + 3);
    await settle();
    const line = shown.line(0);
    expect(line.path).toEqual(['b']);
    shown.session.foldAll(true, 1);
    await settle();
    expect(shown.line(0)).toEqual(line);
    expect(shown.anchor()).toMatchObject({ line: 2, px: 3 });
  });

  it('wrap keeps the top line', async () => {
    const heightOf = (row: HTMLElement) =>
      shownIsWrapped() ? 3 * LINE + (row.textContent?.length ?? 0) : LINE;
    const shownIsWrapped = () => document.querySelector('.wrap') !== null;
    const shown = await showSmall({ heightOf });
    shown.session.foldAll(true, 2);
    shown.wheel(203 * LINE + 6);
    await settle();
    const line = shown.line(0);
    expect(line.path).toEqual(['c']);
    for (const wraps of [true, false]) {
      shown.session.toggleLook('wrap');
      await settle();
      expect(shown.host.classList.contains('wrap')).toBe(wraps);
      expect(shown.line(0)).toEqual(line);
      expect(shown.y(line)).toBe(-6);
    }
  });

  it('a resize keeps the top line', async () => {
    const shown = await showSmall({ heightOf: (_, width) => (width < 500 ? 5 * LINE : 2 * LINE) });
    shown.session.toggleLook('wrap');
    shown.wheel(100 * LINE + 30);
    await settle();
    const line = shown.line(0);
    expect(shown.y(line)).toBe(-30);
    expect(shown.rows()).toHaveLength(13);
    shown.resize({ width: 400 });
    await settle();
    expect(shown.line(0)).toEqual(line);
    expect(shown.y(line)).toBe(-30);
    expect(shown.rows()).toHaveLength(5);
    shown.wheel(60); // 90 pixels, which is more than the line is high afterwards
    await settle();
    shown.resize({ width: 800 });
    await settle();
    expect(shown.line(0)).toEqual(line);
    expect(shown.y(line)).toBe(0);
  });

  it('the place comes back', async () => {
    const shown = await show({ samples: [small, events] });
    const { session } = shown;
    shown.wheel(300 * LINE);
    await settle();
    session.toggleFold(shown.line(2));
    await settle();
    await select(shown, 4);
    shown.wheel(3 * LINE + 4);
    await settle();
    const anchor = { ...shown.anchor() };
    const line = shown.line(1);
    expect(anchor).toMatchObject({ line: 1, px: 4 });
    expect(shown.place().current).toEqual(line);

    session.activate(session.files[1] as never);
    await drawn(shown);
    expect(shown.texts()[0]).toMatch(/"ts"/);
    expect(shown.place().current).toBeNull();
    session.activate(session.files[0] as never);
    await drawn(shown);
    expect(shown.anchor()).toEqual(anchor);
    expect(shown.rows()[1]?.classList.contains('current')).toBe(true);

    // Also when the view was closed in the meantime.
    session.activate(session.files[1] as never);
    session.files[0]?.place.windows?.close();
    Object.assign(session.files[0]?.place as object, { windows: null });
    await drawn(shown);
    session.activate(session.files[0] as never);
    await until(() => shown.texts()[0]?.startsWith('"n"') === true);
    expect(shown.anchor()).toEqual(anchor);
    expect(shown.place().current).toEqual(line);
  });

  it('the place in a large record comes back', async () => {
    const text = JSON.stringify(Array.from({ length: 2_000 }, (_, i) => i));
    const shown = await show({ samples: [fileOf(['1', text, '3']), small] });
    const { session } = shown;
    session.toggleFold(shown.line(1));
    await until(() => shown.rows().length > 20);
    shown.wheel(1_000 * LINE + 1);
    await settle();
    const anchor = { ...shown.anchor() };
    expect(anchor).toMatchObject({ line: 999, px: 1 });
    session.activate(session.files[1] as never);
    await drawn(shown);
    session.files[0]?.place.windows?.close();
    Object.assign(session.files[0]?.place as object, { windows: null });
    session.activate(session.files[0] as never);
    await until(() => shown.texts()[0] === '998,', 'the line');
    expect(shown.anchor()).toEqual(anchor);
  });

  it('an opened text does not move the rows', async () => {
    const text = JSON.stringify(Array.from({ length: 2_000 }, (_, i) => i));
    const texts = Array.from({ length: 400 }, (_, i) => (i === 200 ? text : `"record ${i}"`));
    const shown = await show({ samples: [fileOf(texts)] });
    shown.place().folds.setOpen(idOf(shown, 200), [], true);
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await goTo(shown, { number: 205 });
    shown.wheel(-5 * LINE + 5); // up, until the reading is seen, and a part of the line above it
    await settle();
    expect(shown.texts().slice(0, 3)).toEqual(['[', recordTexts.reading, '"record 201"']);
    const line = shown.line(2);
    const y = shown.y(line);
    shown.backend.release();
    await until(() => shown.texts()[1] !== recordTexts.reading);
    expect(shown.y(line)).toBe(y);
    expect(shown.texts().slice(0, 2)).toEqual(['1999', ']']);
    shown.wheel(-LINE);
    await settle();
    expect(shown.texts()[0]).toBe('1998,');

    // Opened by hand, the text grows downwards.
    shown.place().folds.setAll(false);
    await goTo(shown, { number: 199 });
    shown.place().windows?.stopOpening(idOf(shown, 200));
    const record = shown.line(2);
    const at = shown.y(record);
    shown.session.toggleFold(record);
    await until(() => shown.texts()[3] === '0,');
    expect(shown.y({ ...record, kind: 'open' })).toBe(at);
  });

  it('two texts within one frame do not move the rows', async () => {
    const list = JSON.stringify(Array.from({ length: 2_000 }, (_, i) => i));
    const texts = Array.from({ length: 400 }, (_, i) => (i === 200 || i === 201 ? list : `"record ${i}"`));
    const shown = await show({ samples: [fileOf(texts)] });
    for (const position of [200, 201]) shown.place().folds.setOpen(idOf(shown, position), [], true);
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await goTo(shown, { number: 206 });
    shown.wheel(-6 * LINE + 5);
    await settle();
    expect(shown.texts().slice(0, 4)).toEqual([
      recordTexts.reading,
      '[',
      recordTexts.reading,
      '"record 202"',
    ]);
    const line = shown.line(1); // the first line of the lower record
    const y = shown.y(line);
    // Both answers in one turn, the lower record first: no frame comes between them.
    const asked = shown.backend.requests('record.get');
    for (const position of [201, 200]) {
      const request = asked.find(({ record }) => record === idOf(shown, position));
      const facts = { rev: 0, bytes: list.length, valid: true };
      shown.backend.push({ re: request?.id, ...facts, text: list });
    }
    await until(() => !shown.texts().includes(recordTexts.reading), 'the texts');
    await settle();
    expect(shown.y(line)).toBe(y);
    // The upper list has grown upwards, out of the view.
    expect(shown.texts().slice(0, 3)).toEqual([']', '[', '0,']);
  });

  it('a text that comes after a small scroll up does not move the rows', async () => {
    const list = JSON.stringify(Array.from({ length: 2_000 }, (_, i) => i));
    const texts = Array.from({ length: 400 }, (_, i) => (i === 210 ? list : `"record ${i}"`));
    const shown = await show({ samples: [fileOf(texts)] });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await goTo(shown, { number: 201 });
    shown.session.toggleFold(shown.line(10));
    await settle();
    shown.wheel(-30);
    await settle();
    const above = shown.rows().slice(0, 13);
    expect(shown.texts()[12]).toBe('[');
    const lines = above.map((row) => shown.view.lineAt(row) as LineRef);
    const places = lines.map(shown.y);
    shown.backend.release();
    await until(() => shown.texts()[13] === '0,', 'the text');
    expect(lines.map(shown.y)).toEqual(places);
  });

  it('a record that is gone', async () => {
    const shown = await showSmall();
    await goTo(shown, { number: 500 });
    // The server does not know the last record any more. What it gives instead lies elsewhere.
    const { root } = shown.backend.server.file(1);
    const elsewhere = [900, 901].map((position) => {
      const { id, at, bytes, valid, text } = root.record(position);
      return { id, at, bytes, valid, text, number: position + 1 };
    });
    const answers = [failure('bad_id'), { records: elsewhere, end: null, checked: 0, rev: 0 }];
    shown.backend.reply = ({ op }) => (op === 'view.window' ? answers.shift() : undefined);
    shown.place().windows?.next(root.record(100).id, 1); // a record that is not in the cache
    await until(() => answers.length === 0);
    await settle();
    expect(shown.place().windows?.record(root.record(499).id)).not.toBeNull();
    expect(shown.numbers()[0]).toBe('500');
    shown.wheel(3 * LINE);
    await settle();
    expect(shown.numbers()[0]).toBe('503');
  });
});

/** The id of a record by its position. */
function idOf({ backend, place }: Shown, position: number): string {
  return backend.server.file(place().file.info.id as FileId).root.record(position).id;
}

describe('searches', () => {
  it('rows get dim after 150 ms', async () => {
    let delay = 0;
    const shown = await show({ samples: [events], delay: ({ op }) => (op === 'view.window' ? delay : 0) });
    const flow = shown.host.querySelector('.flow') as HTMLElement;
    const wasDim = async (after: number, number: number) => {
      delay = after;
      let isDim = false;
      shown.session.goTo({ number });
      await until(() => {
        if (flow.classList.contains('waiting')) isDim = true;
        expect(shown.view.waiting).toBe(flow.classList.contains('waiting'));
        return top(shown) === number;
      });
      await settle();
      expect(shown.view.waiting).toBe(false);
      return isDim;
    };
    expect(await wasDim(200, 400_000)).toBe(true);
    delay = 0;
    await settle();
    expect(await wasDim(100, 500_000)).toBe(false);
  });

  it('a jump to a number', async () => {
    const shown = await show({ samples: [events] });
    await goTo(shown, { number: 500_000 });
    expect(shown.numbers()[0]).toBe('500,000');
    expect(shown.y(shown.line(0))).toBe(0);
    expect(shown.place().current).toEqual(shown.line(0));
    expect(shown.rows()[0]?.classList.contains('current')).toBe(true);
  });

  it('go to first makes it current', async () => {
    const shown = await showSmall();
    await goTo(shown, { number: 500 });
    await goTo(shown, 'last');
    expect(shown.place().current?.id).toBe(idOf(shown, 499)); // as it was
    await goTo(shown, 'first');
    expect(shown.numbers()[0]).toBe('1');
    expect(shown.place().current).toEqual(shown.line(0));
    // Not the start of the file as a share.
    await goTo(shown, { number: 7 });
    await goTo(shown, { fraction: 0 });
    expect(shown.numbers()[0]).toBe('1');
    expect(shown.place().current?.id).toBe(idOf(shown, 6));
  });

  it('a jump to a share', async () => {
    const shown = await show({ samples: [events] });
    await goTo(shown, { fraction: 0.6 });
    const { root } = shown.backend.server.file(1);
    const expected = root.record(root.indexFrom(Math.floor(0.6 * root.end))).id;
    expect(shown.anchor()).toEqual({ id: expected, line: 0, px: 0 });
    expect(shown.place().current).toBeNull();
  });

  it('a jump is cancelled by the wheel', async () => {
    const shown = await show({ samples: [events], ...SLOW });
    const { session } = shown;
    const line = shown.line(3);
    session.goTo({ number: 900_000 });
    await settle();
    expect(session.going).toEqual({ number: 900_000 });
    shown.wheel(LINE);
    await settle();
    expect(session.going).toBeNull();
    expect(shown.place().windows?.seeking).toBe(false);
    expect(shown.backend.count('cancel')).toBe(1);
    expect(shown.view.waiting).toBe(false);
    expect(shown.y(line)).toBe(2 * LINE);
  });

  it('a jump before the view is open', async () => {
    const shown = await showView({ samples: [events] }, {}, (backend) => {
      backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    });
    open.push(shown);
    shown.session.goTo({ number: 7_000 });
    shown.backend.release();
    await drawn(shown);
    expect(shown.numbers()[0]).toBe('7,000');
  });
});

describe('a record that is shown', () => {
  it('stands a third of the way down', async () => {
    const shown = await showSmall();
    const { session } = shown;
    const idAt = (number: number) =>
      shown.backend.server.file(session.active?.info.id ?? 0).root.record(number - 1).id;
    const placeOf = async (number: number) => {
      expect(await session.goToRecord([], idAt(number))).toBe(true);
      await settle();
      const { current } = shown.place();
      expect(current).toMatchObject({ id: idAt(number), key: '[]', kind: 'compact' });
      return Math.round(shown.y(current as LineRef));
    };
    const third = Math.round((20 * LINE) / 3);
    expect(await placeOf(500)).toBe(third); // far away
    expect(await placeOf(501)).toBe(third); // on the screen
    // Where there is not so much above it, or below it, the list begins or ends.
    expect(await placeOf(3)).toBe(2 * LINE);
    expect(await placeOf(999)).toBe(18 * LINE);
  });
});

it('showing a line ends the search that runs', async () => {
  const shown = await showSmall();
  const line = shown.line(5);
  shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
  shown.session.goTo({ number: 900 });
  await settle();
  shown.view.showLine?.(line);
  expect(shown.place().windows?.seeking).toBe(false);
  shown.backend.release();
  await settle();
  expect(shown.place().current?.id).toBe(line.id);
  expect(shown.numbers()).toContain('6');
});

describe('the row of the JSON editor', () => {
  /** The page with an editor of its own, 8 lines high. */
  async function withEditor(sample: SampleFile = small) {
    const element = document.createElement('div');
    element.append(document.createElement('textarea'));
    const height = { of: 8 * LINE };
    const heightOf = (row: HTMLElement) => (row.contains(element) ? height.of : LINE);
    const shown = await showView({ samples: [sample] }, { heightOf });
    open.push(shown);
    await until(() => shown.rows().length > 0 || shown.view.nothing === 'empty', 'the view');
    await settle();
    const { session, host, rows } = shown;
    const editor = {
      open: () => {},
      insert: () => {},
      element: () => element,
      rename: () => {},
      hasDraft: () => false,
      holds: () => false,
      commitName: async () => true,
      isNaming: false,
    };
    session.attachEditors({ editor, editing: {} as Editing });
    const area = element.querySelector('textarea') as HTMLTextAreaElement;
    const row = () => host.querySelector<HTMLElement>('.k-editor');
    const kinds = () => rows().map((_, index) => shown.line(index).kind);
    return { ...shown, element, area, row, kinds, height };
  }

  it('it stands in place of its record, below it, or above the first', async () => {
    const shown = await withEditor();
    const { session, element, row, rows, texts, kinds, numbers } = shown;
    session.changes.openEditor(shown.line(2).id, '{}', false);
    await settle();
    expect(kinds().slice(0, 5)).toEqual(['compact', 'compact', 'editor', 'compact', 'compact']);
    expect(numbers().slice(0, 5)).toEqual(['1', '2', '', '4', '5']);
    expect(row()?.contains(element)).toBe(true);
    expect(row()?.getAttribute('role')).toBe('listitem');
    // It is as high as it is: the rows below know it.
    expect(shown.y(shown.line(3)) - shown.y(shown.line(2))).toBe(8 * LINE);
    expect(shown.place().current).toMatchObject({ id: shown.line(2).id, kind: 'editor' });

    session.changes.openEditor(shown.line(1).id, '{}', true);
    await settle();
    expect(kinds().slice(0, 5)).toEqual(['compact', 'compact', 'editor', 'compact', 'compact']);
    expect(shown.line(2).id).toBe(shown.line(1).id);
    expect(numbers()[3]).toBe('3');

    session.changes.openEditor(null, '{}', true);
    await settle();
    expect(kinds().slice(0, 3)).toEqual(['editor', 'compact', 'compact']);
    expect(shown.y(shown.line(0))).toBe(0);
    const before = row();
    // Another tab changes the record beside it: the element stays where it is.
    const move = vi.spyOn(rows()[0]?.parentElement as HTMLElement, 'insertBefore');
    const id = shown.line(1).id;
    await session.changes.add({ kind: 'set', container: [], id, path: ['n'], text: '77' });
    await until(() => texts()[1]?.includes('77') === true, 'the change');
    expect(row()).toBe(before);
    expect(move.mock.calls.map(([node]) => node)).not.toContain(before);

    session.changes.closeEditor();
    await settle();
    expect(row()).toBeNull();
    expect(numbers().slice(0, 2)).toEqual(['1', '2']);
    expect(shown.place().current).toMatchObject({ kind: 'compact' });
  });

  it('it is brought into sight, and its height can change', async () => {
    const shown = await withEditor();
    const { session, height } = shown;
    const id = shown.line(19).id;
    session.changes.openEditor(id, '{}', false);
    await settle();
    const editor = () => shown.place().current as LineRef;
    expect(shown.y(editor())).toBe(12 * LINE);
    shown.resize({}); // from now on the view knows its width
    await settle();
    const before = shown.rows().length;
    height.of = 10 * LINE;
    shown.resize({});
    await settle();
    expect(shown.rows()).toHaveLength(before - 2); // there is no room for them any more
    const next = shown.line(shown.rows().findIndex((row) => row.classList.contains('k-editor')) + 1);
    expect(shown.y(next) - shown.y(editor())).toBe(10 * LINE);
  });

  it('it stands in a list without records', async () => {
    const make = (): SampleRecord => ({ text: '', valid: true });
    const empty: SampleFile = { ...small, content: { count: 0, recordBytes: 10, make } };
    const shown = await withEditor(empty);
    const { session, view, row } = shown;
    expect(view.nothing).toBe('empty');
    session.changes.openEditor(null, '{}', true);
    await until(() => shown.rows().length > 0, 'the editor');
    expect([view.nothing, shown.rows()]).toEqual([null, [row()]]);
    session.changes.closeEditor();
    await until(() => view.nothing === 'empty', 'the empty list');
    await settle();
    expect(shown.rows()).toEqual([]);
    // What it writes stands in its place.
    session.changes.openEditor(null, '{}', true);
    await until(() => row() !== null, 'the editor');
    session.changes.closeEditor();
    await session.changes.add({ kind: 'insert', container: [], after: null, text: '{"a":1}' });
    await until(() => shown.texts()[0] === '{"a":1}', 'the record');
    expect(view.nothing).toBeNull();
  });

  it('above the first record it is on the screen, also when that is known late', async () => {
    const shown = await withEditor();
    const { session, backend, row } = shown;
    session.changes.openEditor(null, '{}', true);
    await settle();
    shown.key('End');
    await until(() => row() === null, 'the end');
    await settle();
    // What stands above the first record comes after it.
    backend.reply = (message) => (message.op === 'view.window' && message.dir === -1 ? 'hold' : undefined);
    shown.key('Home');
    await until(() => shown.numbers()[0] === '1', 'the start');
    await settle();
    expect(row()).toBeNull();
    backend.release();
    await until(() => row() !== null, 'the editor');
    await settle();
    expect([shown.y(shown.line(0)), shown.kinds()[0]]).toEqual([0, 'editor']);
    // Who has scrolled on already keeps the place.
    shown.key('End');
    await until(() => row() === null, 'the end');
    await settle();
    backend.reply = (message) => (message.op === 'view.window' && message.dir === -1 ? 'hold' : undefined);
    shown.key('Home');
    await until(() => shown.numbers()[0] === '1', 'the start');
    shown.wheel(10);
    await settle();
    const first = shown.line(0);
    backend.release();
    await settle();
    await settle();
    expect([shown.y(first), row()]).toEqual([-10, null]);
  });

  it('off the screen it gives the focus to the records, and gets it back', async () => {
    const shown = await withEditor();
    const { session, area, host, row } = shown;
    session.changes.openEditor(shown.line(2).id, '{}', false);
    await settle();
    area.value = 'half';
    area.focus();
    area.setSelectionRange(1, 3);
    shown.wheel(3_000);
    await settle();
    expect(row()).toBeNull();
    expect(document.activeElement).toBe(host);
    shown.wheel(-3_000);
    await settle();
    expect(row()).not.toBeNull();
    expect(document.activeElement).toBe(area);
    expect([area.value, area.selectionStart, area.selectionEnd]).toEqual(['half', 1, 3]);
    // Whoever has it keeps it.
    shown.wheel(3_000);
    await settle();
    const other = document.body.appendChild(document.createElement('input'));
    other.focus();
    shown.wheel(-3_000);
    await settle();
    expect(row()).not.toBeNull();
    expect(document.activeElement).toBe(other);
  });

  it('a click in it is its own, and a key says nothing of it', async () => {
    const shown = await withEditor();
    const { session, area, host } = shown;
    session.changes.openEditor(shown.line(2).id, '{}', false);
    await settle();
    await select(shown, 0);
    shown.key('ArrowDown');
    await settle();
    area.focus();
    shown.click(area);
    await settle();
    expect(shown.place().current?.id).toBe(shown.line(1).id);
    expect(document.activeElement).toBe(area);
    host.focus();
    shown.key('ArrowDown');
    await settle();
    expect(shown.place().current?.kind).toBe('editor');
    for (const key of ['ArrowRight', 'ArrowLeft']) shown.key(key);
    shown.key('ArrowRight', { shiftKey: true });
    await settle();
    expect(shown.place().current?.kind).toBe('editor');
    expect(shown.place().folds.isOpen(shown.line(2).id, [])).toBe(false);
    // `Enter` leads into it.
    shown.key('Enter');
    expect(document.activeElement).toBe(area);
    await new Promise((resolve) => setTimeout(resolve, 250));
    expect(host.querySelector('.said')?.textContent).toBe('');
  });
});

describe('what is kept', () => {
  /** Frees all memory that nothing refers to. */
  const collect = () => {
    setFlagsFromString('--expose-gc');
    (runInNewContext('gc') as () => void)();
  };

  it('the lines of records that are gone are freed', async () => {
    const shown = await show({ samples: [events] });
    shown.session.foldAll(true, 3);
    await settle();
    const { id } = shown.line(0);
    const record = new WeakRef(shown.place().windows?.record(id) as object);
    await goTo(shown, { number: 500_000 });
    expect(shown.place().windows?.record(id)).toBeNull();
    collect();
    expect(record.deref()).toBeUndefined();
  });

  /** How often the lines of a record are built while something is done. */
  async function builds(shown: Shown, id: string, run: () => Promise<void>): Promise<number> {
    const isOpen = vi.spyOn(shown.place().folds, 'isOpen');
    await run();
    const count = isOpen.mock.calls.filter(([of, path]) => of === id && path.length === 0).length;
    isOpen.mockRestore();
    return count;
  }
  const scroll = async (shown: Shown, lines: number) => {
    const pages = Math.abs(lines) / 1_000;
    for (let i = 0; i < pages; i++) {
      shown.wheel(Math.sign(lines) * 1_000 * LINE);
      await settle();
    }
  };

  it(
    'row elements are kept for a while',
    async () => {
      const shown = await showSmall();
      const [first] = shown.rows();
      // From here on the clock is that of the test: it goes on until the rows are there, however
      // long the machine takes to draw them.
      vi.useFakeTimers();
      const pages = async (key: string, count: number) => {
        const dir = key === 'PageDown' ? 1 : -1;
        for (let i = 0; i < count; i++) {
          const wanted = (top(shown) ?? 0) + dir * 19;
          shown.key(key);
          for (let turn = 0; turn < 1_000 && top(shown) !== wanted; turn++)
            await vi.advanceTimersByTimeAsync(1);
          expect(top(shown)).toBe(wanted);
        }
      };
      await pages('PageDown', 5);
      await pages('PageUp', 5);
      expect(shown.rows()[0]).toBe(first);
      await pages('PageDown', 25); // more than 400 rows
      await pages('PageUp', 25);
      expect(shown.texts()[0]).toBe(first?.querySelector('.code')?.textContent);
      expect(shown.rows()[0]).not.toBe(first);
    },
    PATIENCE,
  );

  it('a place that is not shown any more draws nothing', async () => {
    const shown = await show({ samples: [small, events] });
    const { session } = shown;
    const { windows } = shown.place();
    session.activate(session.files[1] as never);
    await drawn(shown);
    await new Promise((resolve) => setTimeout(resolve, 200)); // the switch may still look at the clock
    const drew = vi.fn();
    session.on('frame', drew);
    const changed = vi.fn();
    windows?.onChange(changed);
    windows?.seek({ fraction: 0.5 }, 1, () => {});
    await until(() => changed.mock.calls.length > 0);
    await settle();
    expect(drew).not.toHaveBeenCalled();
  });

  it('nobody waits for the text of a record that was closed again', async () => {
    const shown = await show({ samples: [fileOf([JSON.stringify(Array(3_000).fill(1)), '2'])] });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.toggleFold(shown.line(0));
    await settle();
    expect(shown.texts()[1]).toBe(recordTexts.reading);
    expect(shown.backend.count('cancel')).toBe(0);
    shown.session.toggleFold(shown.line(0));
    await settle();
    expect(shown.backend.requests('cancel').map(({ target }) => target)).toEqual(
      shown.backend.requests('record.get').map(({ id }) => id),
    );
  });

  it('lines are kept for a number of records', async () => {
    const shown = await show({ samples: [records(5_000)] });
    const { id } = shown.line(0);
    const thereAndBack = (lines: number) => async () => {
      await scroll(shown, lines);
      expect(shown.place().windows?.record(id)).not.toBeNull();
      await scroll(shown, -lines);
      expect(shown.line(0).id).toBe(id);
    };
    shown.wheel(500 * LINE);
    await settle();
    expect(
      await builds(shown, id, async () => {
        shown.wheel(-500 * LINE);
        await settle();
      }),
    ).toBe(0);
    expect(await builds(shown, id, thereAndBack(2_000))).toBe(1);
  });

  it('lines are kept up to a total', async () => {
    const list = JSON.stringify(Array(2_000).fill(1)); // not cut, and 2,002 lines
    const shown = await show({ samples: [fileOf(Array(200).fill(list))] });
    shown.session.foldAll(true, 1);
    await settle();
    const { id } = shown.line(0);
    const thereAndBack = (count: number) => async () => {
      for (const dir of [1, -1]) {
        shown.wheel(dir * count * 2_002 * LINE);
        await settle();
        expect(shown.numbers()[0]).toBe(String(dir === 1 ? count + 1 : 1));
      }
    };
    expect(await builds(shown, id, thereAndBack(40))).toBe(0);
    expect(await builds(shown, id, thereAndBack(190))).toBeGreaterThan(0);
  });
});

describe('when the server is slow or fails', () => {
  it('a note says that records are waited for', async () => {
    const shown = await show({ samples: [events] });
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    const start = performance.now();
    shown.wheel(195 * LINE);
    await until(() => shown.notes().length > 0);
    expect(performance.now() - start).toBeGreaterThan(149);
    expect(shown.notes()).toEqual([recordTexts.searching]);
    shown.backend.release();
    await until(() => shown.notes().length === 0);
    expect(shown.rows().length).toBeGreaterThan(20);
  });

  it('a jump that fails leaves the rows', async () => {
    const shown = await show({ samples: [events] });
    const texts = shown.texts();
    shown.backend.reply = ({ op }) => (op === 'view.window' ? failure('read_failed') : undefined);
    await goTo(shown, { fraction: 0.5 });
    await new Promise((resolve) => setTimeout(resolve, 200)); // longer than it takes to get dim
    expect(shown.texts()).toEqual(texts);
    expect(shown.view.waiting).toBe(false);
    expect(shown.view.nothing).toBeNull();
    shown.backend.release();
    await goTo(shown, { number: 500_000 });
    expect(shown.numbers()[0]).toBe('500,000');
  });

  it('a first window that fails', async () => {
    const shown = await showView({ samples: [events] }, {}, (backend) => {
      backend.reply = ({ op }) => (op === 'view.window' ? failure('read_failed') : undefined);
    });
    open.push(shown);
    await until(() => shown.view.nothing === 'failed');
    shown.backend.release();
    await press(shown, 'Home');
    expect(shown.view.nothing).toBeNull();
    expect(top(shown)).toBe(1);
  });

  it('a lost connection keeps the rows', async () => {
    const shown = await show({ samples: [events] });
    await goTo(shown, { number: 300_000 });
    shown.wheel(5);
    await settle();
    const anchor = { ...shown.anchor() };
    const { windows } = shown.place();
    shown.backend.lose();
    expect(shown.numbers()[0]).toBe('300,000');
    await until(() => shown.place().windows !== null && shown.place().windows !== windows, 'the new view');
    expect(shown.numbers()[0]).toBe('300,000');
    await settle();
    expect(shown.anchor()).toEqual(anchor);
    await press(shown, 'PageDown');
    expect(shown.numbers()[0]).toBe('300,019');
  });
});

describe('when there are no rows', () => {
  it('an empty container', async () => {
    const empty = {
      ...small,
      name: 'empty.json',
      kind: 'json' as const,
      content: [{ key: 'a', value: '[]' }],
    };
    const shown = await show({ samples: [empty] });
    expect(shown.view.nothing).toBeNull();
    shown.session.zoomIn(shown.line(0));
    await until(() => shown.view.nothing === 'empty');
    expect(shown.rows()).toEqual([]);
    expect(shown.view.top).toBeNull();
    expect(shown.thumb().isHidden).toBe(true);
    shown.session.up();
    await drawn(shown);
    expect(shown.view.nothing).toBeNull();
  });

  it('a view that cannot be opened', async () => {
    const shown = await showView({ samples: [events] }, {}, (backend) => {
      backend.reply = ({ op }) => (op === 'view.open' ? failure('read_failed') : undefined);
    });
    open.push(shown);
    await until(() => shown.view.nothing === 'failed');
    expect(shown.rows()).toEqual([]);
  });

  it('a document that is an error from the start', async () => {
    const syntaxError = { offset: 1, reason: 'unexpected character', context: '}}' };
    const shown = await showView({ samples: [orders] }, {}, (backend) => {
      backend.reply = ({ op }) =>
        op === 'view.window' ? { records: [], end: 'end', checked: 0, rev: 0, syntaxError } : undefined;
    });
    open.push(shown);
    await drawn(shown);
    expect(shown.line(0).kind).toBe('syntax-error');
    expect(shown.view.nothing).toBeNull();
  });
});

describe('keys', () => {
  it('up and down', async () => {
    const shown = await showSmall();
    await press(shown, 'ArrowDown');
    expect(shown.place().current).toEqual(shown.line(0));
    await press(shown, 'ArrowDown');
    expect(shown.place().current).toEqual(shown.line(1));
    await press(shown, 'ArrowUp');
    expect(shown.place().current).toEqual(shown.line(0));

    shown.wheel(50 * LINE + 5);
    await settle();
    await press(shown, 'ArrowDown'); // the current line is off screen
    expect(shown.place().current).toEqual(shown.line(1)); // the first whole one
    await press(shown, 'ArrowUp');
    expect(shown.place().current).toEqual(shown.line(0));
    expect(shown.y(shown.line(0))).toBe(0);

    await select(shown, 19);
    await press(shown, 'ArrowDown');
    expect(shown.place().current).toEqual(shown.line(19));
    expect(top(shown)).toBe(52);
  });

  it('fast presses go on from line to line', async () => {
    const shown = await showSmall();
    const current = () => shown.view.lineAt(shown.host.querySelector('.current') as Element);
    await goTo(shown, { number: 3 });
    await select(shown, 18); // record 21
    for (let i = 0; i < 9; i++) shown.key('ArrowDown'); // all before the next frame
    await settle();
    expect(current()).toEqual(shown.line(19));
    expect(shown.numbers()[19]).toBe('30');
    for (let i = 0; i < 25; i++) shown.key('ArrowUp');
    await settle();
    expect(current()).toEqual(shown.line(0));
    expect(shown.numbers()[0]).toBe('5');
  });

  it('a current line just below the view is off screen', async () => {
    const shown = await showSmall();
    await goTo(shown, { number: 100 });
    await select(shown, 19); // record 119
    shown.wheel(-2 * LINE); // it is still drawn, but out of sight
    await settle();
    expect(shown.numbers()).toContain('119');
    await press(shown, 'ArrowDown');
    expect(shown.place().current).toEqual(shown.line(0));
    expect(shown.numbers()[0]).toBe('98');
  });

  it('pages', async () => {
    const shown = await showSmall();
    await press(shown, 'PageDown');
    expect(top(shown)).toBe(20);
    expect((await press(shown, ' ')).defaultPrevented).toBe(true);
    expect(top(shown)).toBe(39);
    await press(shown, 'PageUp');
    expect(top(shown)).toBe(20);
    await press(shown, ' ', { shiftKey: true });
    expect(top(shown)).toBe(1);
  });

  it('home and end', async () => {
    const shown = await showSmall();
    await press(shown, 'End');
    expect(shown.numbers().at(-1)).toBe('1,000');
    expect(shown.y(lastLine(shown))).toBe(19 * LINE);
    expect(shown.thumb()).toEqual({ top: 20 * LINE - 28, height: 28, isHidden: false });
    await press(shown, 'Home');
    expect(top(shown)).toBe(1);
    expect(shown.y(shown.line(0))).toBe(0);
  });

  it('right', async () => {
    const shown = await show({ samples: [small, orders] });
    const { session } = shown;
    await select(shown, 0);
    await press(shown, 'ArrowRight');
    expect(shown.texts()[1]).toBe('"n": 1,');
    await press(shown, 'ArrowRight'); // it is open already
    expect(shown.texts()[1]).toBe('"n": 1,');

    session.activate(session.files[1] as never);
    await drawn(shown);
    const zoomIn = vi.spyOn(session, 'zoomIn').mockImplementation(() => {});
    const lazy = shown.line(2);
    expect(lazy.kind).toBe('lazy');
    await select(shown, 2);
    await press(shown, 'ArrowRight');
    expect(zoomIn.mock.calls).toEqual([[lazy]]);
  });

  it('right on a stub', async () => {
    const listOf = (length: number) => JSON.stringify(Array(length).fill('x'.repeat(997)));
    const texts = [listOf(300), JSON.stringify('x'.repeat(300_000)), listOf(1_100)];
    const shown = await show({ samples: [fileOf([`{"a":${texts[0]},"b":${texts[1]},"c":${texts[2]}}`])] });
    shown.session.toggleFold(shown.line(0));
    await until(() => shown.rows().length === 5);
    expect([1, 2, 3].map((index) => shown.line(index).kind)).toEqual(['stub', 'stub', 'stub']);
    expect(shown.texts()[1]).toBe(`"a": […],${recordTexts.itemCount(300)} · 300 KB`);

    const zoomIn = vi.spyOn(shown.session, 'zoomIn').mockImplementation(() => {});
    await select(shown, 3);
    await press(shown, 'ArrowRight');
    expect(zoomIn.mock.calls).toEqual([[shown.line(3)]]);

    await select(shown, 2);
    await press(shown, 'ArrowRight');
    await until(() => shown.line(2).kind === 'value');
    expect(shown.texts()[2]).toHaveLength(300_000 + '"b": "",'.length);

    await select(shown, 1);
    await press(shown, 'ArrowRight');
    await until(() => shown.texts()[2]?.startsWith('"xxx') === true);
    expect(shown.line(1).kind).toBe('open');
    expect(shown.place().current).toMatchObject({ kind: 'open', path: ['a'] });
    await press(shown, 'ArrowLeft');
    expect(shown.texts()[1]).toBe(`"a": […],${recordTexts.itemCount(300)}`);
    await press(shown, 'ArrowRight');
    expect(shown.texts()[2]).toMatch(/^"xxx/);
  });

  it('a stub that could not be read is tried again', async () => {
    const list = JSON.stringify(Array(300).fill('x'.repeat(997)));
    const text = JSON.stringify('x'.repeat(300_000));
    const last = JSON.stringify(Array(800).fill('x'.repeat(997)));
    const shown = await show({ samples: [fileOf([`{"a":${text},"b":${list},"c":${last}}`])] });
    shown.session.toggleFold(shown.line(0));
    await until(() => shown.rows().length === 5);
    const click = (row: number) => shown.click(shown.rows()[row]?.querySelector('[data-act]'));

    for (const [row, isRead] of [
      [2, () => shown.texts()[3]?.startsWith('"xxx') === true],
      [1, () => shown.line(1).kind === 'value'],
    ] as const) {
      shown.backend.reply = ({ op }) => (op === 'record.get' ? failure('read_failed') : undefined);
      click(row);
      await until(() => shown.texts()[row + 1] === 'The server says read_failed.');
      const count = shown.backend.count('record.get');
      await settle();
      expect(shown.backend.count('record.get')).toBe(count); // nobody asked for it
      shown.backend.release();
      click(row); // a list folds first
      await settle();
      if (!isRead()) click(row);
      await until(isRead, 'the value');
    }
  });

  it('left', async () => {
    const shown = await show({ samples: [fileOf(['{"a":{"b":1,"c":[2]},"a":{"d":3}}', '4'])] });
    shown.session.toggleFold(shown.line(0), true);
    await settle();
    const all = shown.texts();
    expect(all).toHaveLength(12);
    await select(shown, 4); // 2, in the list
    for (const [key, kind] of [
      ['["a","c"]', 'open'],
      ['["a","c"]', 'folded'],
      ['["a"]', 'open'],
      ['["a"]', 'folded'],
      ['[]', 'open'],
      ['[]', 'compact'],
    ]) {
      await press(shown, 'ArrowLeft');
      expect(shown.place().current).toMatchObject({ key, kind });
    }
    // From a closing bracket, and with a name that occurs twice.
    shown.session.toggleFold(shown.line(0), true);
    await settle();
    await select(shown, 8);
    await press(shown, 'ArrowLeft');
    expect(shown.place().current?.key).toBe('["a"]#2');
    await select(shown, 9);
    await press(shown, 'ArrowLeft');
    expect(shown.place().current).toMatchObject({ key: '["a"]#2', kind: 'open' });
  });

  it('left on a closed record does nothing', async () => {
    const shown = await showSmall();
    await select(shown, 3);
    const texts = shown.texts();
    const line = shown.line(3);
    await press(shown, 'ArrowLeft');
    expect(shown.place().current).toEqual(line);
    expect(shown.texts()).toEqual(texts);
  });

  it('keys with a modifier are ignored', async () => {
    const shown = await showSmall();
    await select(shown, 3);
    const before = [shown.texts(), { ...shown.anchor() }, shown.place().current];
    const keys = [
      ['ArrowDown', { ctrlKey: true }],
      ['ArrowRight', { altKey: true }],
      ['End', { metaKey: true }],
    ] as const;
    for (const [key, modifier] of keys) {
      expect((await press(shown, key, modifier)).defaultPrevented).toBe(false);
    }
    expect([shown.texts(), shown.anchor(), shown.place().current]).toEqual(before);
  });

  describe('a key that comes right after a jump', () => {
    /** Far down with a current line, and the answers to what is looked for are held. */
    async function far(): Promise<Shown & { current(): number }> {
      const shown = await showSmall();
      await goTo(shown, { number: 500 });
      shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
      shown.host.focus();
      const current = () => {
        const { place } = shown;
        return place().windows?.record(place().current?.id ?? '')?.number ?? 0;
      };
      return { ...shown, current };
    }
    async function answer({ backend }: Shown): Promise<void> {
      backend.release();
      await settle();
      await settle();
    }

    it('is done when the first record is there', async () => {
      const shown = await far();
      expect(shown.key('Home').defaultPrevented).toBe(true);
      const down = shown.key('ArrowDown');
      // Neither the browser nor another part of the page does anything with it meanwhile.
      expect(down.defaultPrevented).toBe(true);
      await settle();
      expect(shown.current()).toBe(500);
      await answer(shown);
      expect([shown.current(), top(shown)]).toEqual([2, 1]);
    });

    it('several are done in their order, with Shift', async () => {
      const shown = await far();
      shown.key('Home');
      shown.key('ArrowDown');
      shown.key('ArrowRight');
      shown.key('ArrowDown');
      shown.key('ArrowUp');
      shown.key('ArrowUp');
      await answer(shown);
      expect([0, 1, 2].map((row) => shown.line(row).kind)).toEqual(['compact', 'open', 'value']);
      expect(shown.current()).toBe(1);
      shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
      shown.key('End');
      shown.key(' ', { shiftKey: true });
      await answer(shown);
      expect(top(shown)).toBe(981 - 19); // the last page, and one less a line up
    });

    it('is done after the jump that came last', async () => {
      const shown = await far();
      shown.key('Home');
      shown.key('ArrowDown');
      shown.session.goTo({ number: 700 });
      shown.key('ArrowDown');
      await answer(shown);
      expect(shown.current()).toBe(701);
    });

    it('is the same key again, also held, and none for another part of the page', async () => {
      const shown = await far();
      const heard: [string, boolean, boolean][] = [];
      shown.host.addEventListener('keydown', ({ key, shiftKey, repeat }) => {
        heard.push([key, shiftKey, repeat]);
      });
      const inner = shown.host.appendChild(document.createElement('button'));
      shown.key('Home');
      heard.length = 0;
      shown.key('Enter', { repeat: true });
      shown.key('F10', { shiftKey: true });
      expect(heard).toEqual([]);
      // These are for others, who get them at once.
      expect(shown.key('ArrowDown', { ctrlKey: true }).defaultPrevented).toBe(false);
      const event = new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true, cancelable: true });
      inner.dispatchEvent(event);
      shown.key('F10');
      expect(event.defaultPrevented).toBe(false);
      expect(heard.splice(0).map(([key]) => key)).toEqual(['ArrowDown', 'ArrowUp', 'F10']);
      await answer(shown);
      expect(heard).toEqual([
        ['Enter', false, true],
        ['F10', true, false],
      ]);
    });

    it('is not kept when a pointer has made the jump', async () => {
      const shown = await far();
      document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
      shown.session.goTo({ number: 700 });
      shown.key('ArrowDown');
      expect(shown.current()).toBe(501);
    });

    it('is not kept once the rows are dimmed, and one from before that is done', async () => {
      const shown = await far();
      shown.key('Home');
      shown.key('ArrowDown');
      await until(() => shown.view.waiting, 'the dim rows');
      shown.key('ArrowDown');
      await answer(shown);
      expect(shown.current()).toBe(2);
    });

    it('is not kept when it leads to a place itself', async () => {
      const shown = await far();
      const goTo = vi.spyOn(shown.session, 'goTo');
      shown.key('Home');
      shown.key('ArrowDown');
      shown.key('End');
      // What is looked for can take minutes: nobody has to wait for it.
      expect(goTo.mock.calls).toEqual([['first'], ['last']]);
      await answer(shown);
      expect(shown.numbers().at(-1)).toBe('1,000');
    });

    it('is dropped when the focus has gone elsewhere', async () => {
      const shown = await far();
      shown.key('Home');
      shown.key('ArrowDown');
      shown.host.blur();
      await answer(shown);
      expect(shown.current()).toBe(1);
    });
  });

  it('keys of an element in the view are its own', async () => {
    const shown = await showSmall();
    const button = shown.host.appendChild(document.createElement('button'));
    const event = new KeyboardEvent('keydown', { key: 'End', bubbles: true, cancelable: true });
    button.dispatchEvent(event);
    await settle();
    expect(event.defaultPrevented).toBe(false);
    expect(top(shown)).toBe(1);
  });
});

describe('what a screen reader is told', () => {
  const IMAGE = '<img src=x onerror="alert(1)">';
  const keys = (count: number) => Array.from({ length: count }, (_, i) => `"k${i}":${i}`).join(',');
  const LONG = 'é'.repeat(500);
  /** Record 41 has 14 keys, 42 is broken, 43 is a list, 44 a plain value. */
  const mixed = (): SampleFile => {
    const texts = Array.from({ length: 100 }, (_, i) => `{"n":${i + 1}}`);
    texts[40] = `{"level":"error","text":"${LONG}","user":{"id":7},"tags":[],"list":[1,2],${keys(9)}}`;
    texts[42] = '[3,{"a":1}]';
    texts[43] = '44';
    const file = fileOf(texts);
    const { make } = file.content as SampleList;
    const broken = {
      text: '{"a":\n<b>',
      valid: false,
      reason: 'a value is\nmissing',
    } as unknown as SampleRecord;
    const unexplained = { text: '{', valid: false } as unknown as SampleRecord;
    return {
      ...file,
      content: {
        ...file.content,
        make: (i: number) => (i === 41 ? broken : i === 44 ? unexplained : make(i)),
      },
    };
  };
  const status = ({ host }: Shown) => host.querySelector('.said') as HTMLElement;
  /** What is said after a key. The element is empty until then. */
  async function heard(shown: Shown, key: string, more?: KeyboardEventInit): Promise<string | null> {
    shown.key(key, more);
    expect(status(shown).textContent).toBe('');
    await until(() => status(shown).textContent !== '', `a sentence after ${key}`);
    return status(shown).textContent;
  }
  /** The clock of the test goes on for so long that everything has been said. */
  const wait = () => vi.advanceTimersByTimeAsync(2_000);

  it('the current line is said', async () => {
    const shown = await show({ samples: [mixed()] });
    expect(status(shown).getAttribute('role')).toBe('status');
    await goTo(shown, { number: 40 });
    expect(await heard(shown, 'ArrowDown')).toBe('Record 41, collapsed, 14 keys');
    expect(await heard(shown, 'ArrowRight')).toBe('Record 41, expanded, 14 keys');
    expect(await heard(shown, 'ArrowDown')).toBe('level: "error"');
    expect(await heard(shown, 'ArrowDown')).toBe(`text: "${'é'.repeat(99)}…`);
    expect(await heard(shown, 'ArrowDown')).toBe('user, expanded, 1 key');
    expect(await heard(shown, 'ArrowLeft')).toBe('user, collapsed, 1 key');
    expect(await heard(shown, 'ArrowRight')).toBe('user, expanded, 1 key');
    expect(await heard(shown, 'ArrowDown')).toBe('id: 7');
    expect(await heard(shown, 'ArrowDown')).toBe('user, end');
    expect(await heard(shown, 'ArrowDown')).toBe('tags: []');
    expect(await heard(shown, 'ArrowDown')).toBe('list, expanded, 2 items');
    await goTo(shown, { number: 41 });
    expect(await heard(shown, 'ArrowLeft')).toBe('Record 41, collapsed, 14 keys');
    expect(await heard(shown, 'ArrowDown')).toBe('Record 42, not valid JSON: a value is missing');
    expect(await heard(shown, 'ArrowDown')).toBe('Record 43, collapsed, 2 items');
    expect(await heard(shown, 'ArrowRight', { shiftKey: true })).toBe('Record 43, expanded, 2 items');
    expect(await heard(shown, 'ArrowDown')).toBe('[0]: 3');
    for (let i = 0; i < 4; i++) shown.key('ArrowDown');
    expect(await heard(shown, 'ArrowUp')).toBe('[1], end');
    shown.key('ArrowDown');
    expect(await heard(shown, 'ArrowDown')).toBe('Record 44: 44');
    expect(await heard(shown, 'ArrowUp')).toBe('Record 43, end');
  });

  it('a number that is not known yet is about', async () => {
    const shown = await show({ samples: [events], ...SLOW });
    await goTo(shown, { fraction: 0.5 });
    const about = shown.numbers()[1]?.replace('≈', '') ?? '';
    expect(about).toMatch(/^[\d,]+$/);
    shown.key('ArrowDown');
    expect(await heard(shown, 'ArrowDown')).toMatch(
      new RegExp(`^About record ${about}, collapsed, \\d+ keys$`),
    );
  });

  it('a record without a number, and one that is a key of an object', async () => {
    const shown = await show({ samples: [orders] });
    const record = shown.place().windows?.record(shown.line(0).id);
    expect(record?.key).toBeDefined();
    expect(await heard(shown, 'ArrowDown')).toMatch(new RegExp(`^Record 1, ${record?.key}(:|,) `));
    Object.assign(record as object, { number: null });
    expect(await heard(shown, 'ArrowUp')).toMatch(new RegExp(`^Record, ${record?.key}(:|,) `));
  });

  /** A deleted, a changed and a new record, and what `↓` says of each. */
  async function withChanges() {
    const shown = await show({ samples: [records(20)] });
    const { session } = shown;
    const container: [] = [];
    const id = (row: number) => shown.line(row).id;
    await session.changes.add({ kind: 'set', container, id: id(1), path: ['b'], text: '"y"' });
    await session.changes.add({ kind: 'duplicate', container, id: id(3) });
    await session.changes.add({ kind: 'delete', container, id: id(0) });
    await until(() => shown.rows()[0]?.classList.contains('deleted') === true, 'the changes');
    await settle();
    const said = async (count: number) => {
      const sentences: (string | null)[] = [];
      for (let i = 0; i < count; i++) sentences.push(await heard(shown, 'ArrowDown'));
      return sentences;
    };
    return { shown, session, said, id };
  }

  it('the state of a line is said', async () => {
    const { shown, said } = await withChanges();
    expect(await said(5)).toEqual([
      'Record 1, collapsed, 3 keys, deleted',
      'Record 2, collapsed, 3 keys, changed',
      'Record 3, collapsed, 3 keys',
      'Record 4, collapsed, 3 keys',
      'New record, collapsed, 3 keys',
    ]);
    expect(await heard(shown, 'ArrowRight')).toBe('New record, expanded, 3 keys');
    expect(await said(4)).toEqual([
      'n: 4, new record',
      'b: "x", new record',
      'c: null, new record',
      'New record, end',
    ]);
  });

  it('so is that of a line inside a changed record, and that it no longer matches', async () => {
    const { shown, session, said, id } = await withChanges();
    await goTo(shown, { number: 2 });
    expect(await heard(shown, 'ArrowRight')).toBe('Record 2, expanded, 3 keys, changed');
    expect(await said(4)).toEqual(['n: 2', 'b: "y", changed', 'c: null', 'Record 2, end']);
    await goTo(shown, 'first');
    expect(await heard(shown, 'ArrowRight')).toBe('Record 1, expanded, 3 keys, deleted');
    expect(await said(1)).toEqual(['n: 1, deleted']);

    // What stays listed says that, too.
    await session.setFilter('n == 2 or n == 9');
    await settle();
    await session.changes.add({ kind: 'set', container: [], id: id(0), path: ['n'], text: '7' });
    await until(() => shown.host.querySelector('.stray') !== null, 'the words');
    await settle();
    expect(await heard(shown, 'ArrowUp')).toBe('Record 2, expanded, 3 keys, changed, no longer matches');
    expect(await heard(shown, 'ArrowDown')).toBe('n: 7, changed');
  });

  it('values that are not here have a size or the state of their reading', async () => {
    const list = JSON.stringify(Array(3_000).fill(1));
    const shown = await show({ samples: [fileOf([list, '2'])] });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    // Its text is cut: how many items there are, nobody knows yet.
    expect(await heard(shown, 'ArrowDown')).toBe('Record 1, collapsed');
    expect(await heard(shown, 'ArrowRight')).toBe('Record 1, expanded');
    expect(await heard(shown, 'ArrowDown')).toBe(recordTexts.reading);
    shown.backend.release();
    await until(() => shown.rows().length > 10, 'the items');
    await goTo(shown, 'first');
    expect(await heard(shown, 'ArrowRight')).toBe('Record 1, expanded, 3,000 items');

    const { place } = shown;
    const outline = {
      parts: [
        '{"text":',
        { path: ['text'], kind: 'string', bytes: 5_200_000, children: null },
        ',"many":',
        { path: ['many'], kind: 'array', bytes: 9_000_000, children: 1_234 },
      ],
      cut: true,
    };
    vi.spyOn(place().windows as object as { opened(): unknown }, 'opened').mockReturnValue({
      state: 'outline',
      outline,
    });
    shown.session.foldAll(false);
    await settle();
    await goTo(shown, 'first');
    expect(await heard(shown, 'ArrowRight')).toBe('Record 1, expanded'); // the outline is cut
    expect(await heard(shown, 'ArrowDown')).toBe('text, a text of 5.2 MB');
    expect(await heard(shown, 'ArrowDown')).toBe('many, collapsed, 1,234 items');
    expect(await heard(shown, 'ArrowDown')).toBe(recordTexts.zoomToSeeAll);

    // A list in it that is still being read is one value of it, and its lines are not.
    vi.spyOn(
      place().windows as object as { opened(id: string, path?: unknown[]): unknown },
      'opened',
    ).mockImplementation((_, path) =>
      path?.length
        ? { state: 'pending' }
        : { state: 'outline', outline: { parts: [...outline.parts, '}'], cut: false } },
    );
    outline.parts[3] = { path: ['many'], kind: 'array', bytes: 10, children: 1_234 };
    shown.view.update(() => {
      place().folds.showInFull(shown.line(0).id, ['many']);
      place().folds.setOpen(shown.line(0).id, ['many'], true);
    });
    await settle();
    expect(shown.texts()).toContain(recordTexts.reading);
    await goTo(shown, 'first');
    // It is unfolded already: `→` changes nothing, and it is said again.
    expect(await heard(shown, 'ArrowRight')).toBe('Record 1, expanded, 2 keys');
  });

  it('a fault is said', async () => {
    const lines = await show({ samples: [mixed()] });
    await goTo(lines, { number: 46 });
    expect(await heard(lines, 'ArrowUp')).toBe('Record 45, not valid JSON'); // nobody has said why

    const syntaxError = { offset: 9, reason: 'unexpected character', context: '}}' };
    const shown = await show({ samples: [orders] });
    const windows = shown.place().windows as NonNullable<ReturnType<Shown['place']>['windows']>;
    vi.spyOn(windows, 'syntaxError', 'get').mockReturnValue(syntaxError);
    shown.session.foldAll(false);
    await settle();
    for (let i = 0; i < 3; i++) shown.key('ArrowDown');
    expect(await heard(shown, 'ArrowDown')).toBe(recordTexts.syntaxError(9, 'unexpected character'));
  });

  it('a fault is one line, and cut', async () => {
    const reason = `a\n\u202e${'x'.repeat(400)}`;
    const shown = await show({ samples: [orders] });
    const windows = shown.place().windows as NonNullable<ReturnType<Shown['place']>['windows']>;
    vi.spyOn(windows, 'syntaxError', 'get').mockReturnValue({ offset: 9, reason, context: '}}' });
    shown.session.foldAll(false);
    await settle();
    for (let i = 0; i < 3; i++) shown.key('ArrowDown');
    const start = recordTexts.syntaxError(9, 'a \ufffd');
    expect(await heard(shown, 'ArrowDown')).toBe(`${start}${'x'.repeat(300 - start.length)}…`);

    const texts = { text: '{', valid: false, reason } as unknown as SampleRecord;
    const file = fileOf(['1']);
    const broken = await show({ samples: [{ ...file, content: { ...file.content, make: () => texts } }] });
    expect(await heard(broken, 'ArrowDown')).toBe(
      `Record 1, not valid JSON: a \ufffd${'x'.repeat(300 - 3)}…`,
    );
  });

  it('held keys say the last one', async () => {
    const shown = await showSmall();
    vi.useFakeTimers();
    const told = vi.fn();
    const watch = new MutationObserver(() => {
      if (status(shown).textContent) told(status(shown).textContent);
    });
    watch.observe(status(shown), { childList: true, characterData: true, subtree: true });
    for (let i = 0; i < 30; i++) {
      shown.key('ArrowDown', { repeat: i > 0 });
      await vi.advanceTimersByTimeAsync(100); // a slow repeat
    }
    expect(told).not.toHaveBeenCalled();
    await wait();
    watch.disconnect();
    expect(told.mock.calls).toEqual([['Record 30, collapsed, 3 keys']]);
  });

  it('at the end the same sentence comes again', async () => {
    const shown = await show({ samples: [records(2)] });
    shown.key('ArrowDown');
    for (let i = 0; i < 2; i++) expect(await heard(shown, 'ArrowDown')).toBe('Record 2, collapsed, 3 keys');
  });

  it('the pointer says nothing', async () => {
    const shown = await showSmall();
    vi.useFakeTimers();
    shown.click(shown.rows()[3], { altKey: true });
    await wait();
    expect(shown.place().current?.id).toBe(idOf(shown, 3));
    expect(status(shown).textContent).toBe('');
    // What a key was about to say, or has said, is not about the new line.
    shown.key('ArrowDown');
    shown.click(shown.rows()[8], { altKey: true });
    await wait();
    expect(status(shown).textContent).toBe('');
    shown.key('ArrowDown');
    await wait();
    expect(status(shown).textContent).toBe('Record 10, collapsed, 3 keys');
    shown.click(shown.rows()[8], { altKey: true });
    expect(status(shown).textContent).toBe('');
  });

  it('a click that expands or collapses says nothing', async () => {
    const shown = await showSmall();
    vi.useFakeTimers();
    const click = async (kind: string) => {
      shown.key('ArrowDown'); // the last thing that was used is a key, as for a screen reader
      shown.click(shown.rows()[3]?.querySelector('.num'));
      await wait();
      expect(shown.line(3).kind).toBe(kind);
      expect(shown.place().current).toEqual(shown.line(3));
      expect(status(shown).textContent).toBe('');
    };
    await click('open');
    await click('compact');
  });

  it('home and go to are said when they were done by key', async () => {
    const shown = await showSmall();
    vi.useFakeTimers();
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    shown.session.goTo({ number: 500 }); // as from the list of keys in the sidebar
    await wait();
    expect(shown.place().current?.id).toBe(idOf(shown, 499));
    expect(status(shown).textContent).toBe('');
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    shown.session.goTo({ number: 600 });
    await wait();
    expect(status(shown).textContent).toBe('Record 600, collapsed, 3 keys');
    shown.key('Home');
    await wait();
    expect(status(shown).textContent).toBe('Record 1, collapsed, 3 keys');
  });

  it('values are text', async () => {
    const line = `{"${IMAGE.replaceAll('"', '\\"')}":"${IMAGE.replaceAll('"', '\\"')}","c\u2028d":"a\u2028b\u202ec","":1}`;
    const shown = await show({ samples: [fileOf([line])] });
    shown.key('ArrowDown');
    await press(shown, 'ArrowRight');
    expect(await heard(shown, 'ArrowDown')).toBe(`${IMAGE}: "${IMAGE.replaceAll('"', '\\"')}"`);
    expect(status(shown).childElementCount).toBe(0);
    expect(await heard(shown, 'ArrowDown')).toBe('c\ufffdd: "a\ufffdb\ufffdc"');
    expect(await heard(shown, 'ArrowDown')).toBe('"": 1');
  });

  it('nothing is said of rows that are out of date', async () => {
    const shown = await showSmall();
    vi.useFakeTimers();
    shown.key('ArrowDown');
    const { waiting } = shown.view;
    expect(waiting).toBe(false);
    // A search that takes long: its rows are out of date before the moment is over.
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    shown.session.goTo({ fraction: 0.9 });
    await wait();
    expect(shown.view.waiting).toBe(true);
    expect(status(shown).textContent).toBe('');
    shown.key('ArrowDown');
    await wait();
    expect(status(shown).textContent).toBe('');
  });

  it('without a line nothing is said', async () => {
    const empty = { ...small, kind: 'json' as const, content: [{ key: 'a', value: '[]' }] };
    const shown = await show({ samples: [empty] });
    shown.session.zoomIn(shown.line(0));
    await until(() => shown.view.nothing === 'empty', 'the empty list');
    vi.useFakeTimers();
    shown.key('ArrowDown');
    await wait();
    expect(status(shown).textContent).toBe('');
  });

  it('another list takes back what was to be said', async () => {
    const shown = await show({ samples: [small, records(5)] });
    vi.useFakeTimers();
    shown.key('ArrowDown');
    await wait();
    expect(status(shown).textContent).not.toBe('');
    shown.session.activate(shown.session.files[1] as never);
    expect(status(shown).textContent).toBe('');
    shown.session.activate(shown.session.files[0] as never);
    await wait();
    shown.key('ArrowDown');
    shown.session.activate(shown.session.files[1] as never);
    await wait();
    expect(status(shown).textContent).toBe('');
  });

  it('a sentence does not come after the focus has left the records', async () => {
    const shown = await showSmall();
    const field = document.createElement('input');
    document.body.append(field);
    shown.host.focus();
    vi.useFakeTimers();
    shown.key('ArrowDown');
    field.focus();
    await wait();
    expect(status(shown).textContent).toBe('');
    // Back in the records the next key speaks.
    shown.host.focus();
    shown.key('ArrowDown');
    await wait();
    expect(status(shown).textContent).toBe('Record 2, collapsed, 3 keys');
  });

  it('a text that comes before the next frame is counted', async () => {
    const shown = await show({ samples: [records(2)] });
    const many = { path: ['many'], kind: 'array', bytes: 10, children: 3 };
    const outer = { state: 'outline', outline: { parts: ['{"many":', many, '}'], cut: false } };
    let inner: unknown = { state: 'pending' };
    const windows = shown.place().windows as object as { opened(id: string, path?: unknown[]): unknown };
    vi.spyOn(windows, 'opened').mockImplementation((_, path) => (path?.length ? inner : outer));
    const { id } = shown.line(0);
    shown.view.update(() => {
      shown.place().folds.setOpen(id, [], true);
      shown.place().folds.showInFull(id, ['many']);
      shown.place().folds.setOpen(id, ['many'], true);
    });
    await settle();
    expect(await heard(shown, 'ArrowDown')).toBe('Record 1, expanded, 1 key');
    vi.useFakeTimers();
    shown.key('ArrowDown');
    await vi.advanceTimersByTimeAsync(50); // the frame of the key, before the moment is over
    // No frame is drawn any more: the text is there, and the rows do not know it yet.
    vi.stubGlobal('requestAnimationFrame', () => 0);
    inner = { state: 'text', text: '[1,2,3]', cut: false, bytes: 7 };
    shown.session.emit('profile'); // every line is looked at again
    await wait();
    expect(status(shown).textContent).toBe('many, expanded, 3 items');
  });

  it('a growing file says nothing', async () => {
    const shown = await showSmall();
    vi.useFakeTimers();
    shown.key('ArrowDown');
    await wait();
    const told = vi.fn();
    const watch = new MutationObserver(told);
    watch.observe(status(shown), { childList: true, characterData: true, subtree: true });
    for (let i = 0; i < 5; i++) {
      shown.session.emit('profile'); // each row is looked at again
      await wait();
    }
    watch.disconnect();
    expect(told).not.toHaveBeenCalled();
  });

  it('the current row is marked for readers', async () => {
    const shown = await showSmall();
    const marked = () =>
      shown.rows().flatMap((row, i) => (row.getAttribute('aria-current') === 'true' ? [i] : []));
    expect(marked()).toEqual([]);
    await press(shown, 'ArrowDown');
    await press(shown, 'ArrowDown');
    expect(marked()).toEqual([1]);
    await select(shown, 5);
    expect(marked()).toEqual([5]);
  });
});

describe('clicks', () => {
  const act = (shown: Shown, row: number, action: string) =>
    shown.rows()[row]?.querySelector(`[data-act="${action}"]`);

  it('a click makes a line current', async () => {
    const shown = await showSmall();
    const told = vi.fn();
    shown.session.on('current', told);
    await select(shown, 3);
    const line = shown.line(3);
    expect(shown.place().current).toEqual(line);
    expect(told).toHaveBeenCalledOnce();
    expect(
      shown
        .rows()
        .map((row) => row.classList.contains('current'))
        .indexOf(true),
    ).toBe(3);

    shown.click(act(shown, 5, 'fold'));
    await settle();
    expect(shown.texts()[5]).toBe('{');
    expect(shown.place().current).toEqual(line);
  });

  it('a button gives the focus to the view', async () => {
    const shown = await show({ samples: [fileOf([`{"a":${JSON.stringify('x'.repeat(500))}}`])] });
    shown.session.toggleFold(shown.line(0));
    await settle();
    const button = act(shown, 1, 'more') as HTMLElement;
    button.focus(); // as a browser does with a press
    expect(document.activeElement).toBe(button);
    shown.click(button);
    await settle();
    expect(document.activeElement).toBe(shown.host);

    // The focus of another part of the page is left alone.
    const other = document.body.appendChild(document.createElement('button'));
    other.focus();
    shown.click(act(shown, 0, 'fold'));
    expect(document.activeElement).toBe(other);
  });

  it('a click with selected text does not', async () => {
    const shown = await showSmall();
    await select(shown, 3);
    const line = shown.line(3);
    const text = shown.rows()[5]?.querySelector('.code') as Element;
    getSelection()?.selectAllChildren(text);
    for (const altKey of [true, false]) {
      shown.click(text, { altKey });
      await settle();
      expect(shown.place().current).toEqual(line);
      expect(shown.line(5).kind).toBe('compact');
    }
    getSelection()?.removeAllRanges();
  });

  it('alt click unfolds fully', async () => {
    const shown = await show({ samples: [fileOf(['{"a":{"b":{"c":[1]}}}', '2'])] });
    for (let i = 0; i < 2; i++) {
      shown.click(act(shown, 0, 'fold'), { altKey: true });
      await settle();
      expect(shown.texts()).toEqual(['{', '"a": {', '"b": {', '"c": [', '1', ']', '}', '}', '}', '2']);
    }
  });

  it('zoom from a lazy line', async () => {
    const shown = await show({ samples: [orders] });
    const zoomIn = vi.spyOn(shown.session, 'zoomIn');
    const lazy = shown.line(2);
    shown.click(shown.rows()[2]?.querySelector('.stub'));
    expect(zoomIn.mock.calls).toEqual([[lazy]]);
    await until(() => shown.texts()[0]?.startsWith('{"id"') === true);
    shown.session.up();
    await drawn(shown);
    expect(shown.line(2)).toEqual(lazy);
  });

  it('copy from a large text', async () => {
    const shown = await show({ samples: [fileOf([`{"a":${JSON.stringify('x'.repeat(1_100_000))}}`])] });
    const copyValue = vi.spyOn(shown.session, 'copyValue').mockResolvedValue();
    shown.session.toggleFold(shown.line(0));
    await until(() => shown.rows().length === 3);
    shown.click(act(shown, 1, 'open'));
    await until(() => Boolean(act(shown, 1, 'copy')));
    expect(shown.texts()[1]).toMatch(new RegExp(`^"a": "x{4095}…1\\.1 MB${recordTexts.copyValue}$`));
    shown.click(act(shown, 1, 'copy'));
    expect(copyValue.mock.calls).toEqual([[shown.line(0).id, ['a'], 'value']]);
  });

  it('a long text is shown in full', async () => {
    const shown = await show({ samples: [fileOf([`{"a":${JSON.stringify('x'.repeat(500))}}`])] });
    shown.session.toggleFold(shown.line(0));
    await settle();
    shown.click(act(shown, 1, 'more'));
    await settle();
    expect(shown.texts()[1]).toBe(`"a": "${'x'.repeat(500)}"`);
  });

  it('a broken record that was cut opens and closes', async () => {
    const shown = await show({ samples: [fileOf([`{"a":"${'x'.repeat(5_000)}`], false)] });
    expect(shown.texts()[0]).toHaveLength(4_096 + 1);
    for (const length of [5_006, 4_097]) {
      shown.click(act(shown, 0, 'fold'));
      await until(() => shown.texts()[0]?.length === length);
    }
  });

  it('the button of the error row', async () => {
    const syntaxError = { offset: 9, reason: 'unexpected character', context: '}}' };
    const shown = await show({ samples: [orders] });
    const reload = vi.spyOn(shown.session, 'reload').mockResolvedValue();
    const { windows } = shown.place();
    vi.spyOn(windows as NonNullable<typeof windows>, 'syntaxError', 'get').mockReturnValue(syntaxError);
    shown.session.foldAll(false);
    await settle();
    expect(shown.line(3)).toMatchObject({ kind: 'syntax-error', id: shown.line(2).id });
    shown.click(act(shown, 3, 'reopen'));
    expect(reload.mock.calls.map((call) => call.slice(0, 2))).toEqual([[shown.session.active, 'jsonl']]);
  });

  it('the button of the error row asks before changes are lost', async () => {
    const syntaxError = { offset: 9, reason: 'unexpected character', context: '}}' };
    const shown = await show({ samples: [orders] });
    const { backend, session } = shown;
    const { windows } = shown.place();
    vi.spyOn(windows as NonNullable<typeof windows>, 'syntaxError', 'get').mockReturnValue(syntaxError);
    session.foldAll(false);
    await settle();
    const facts = { count: 2, rev: 7, undoable: true, redoable: false, touched: [] };
    backend.push({ ev: 'changes.updated', file: session.active?.info.id, ...facts });
    await settle();
    const question = () => document.querySelector('dialog');
    const ask = () => shown.click(act(shown, 3, 'reopen'));
    ask();
    expect(question()?.querySelector('h2')?.textContent).toBe(pending.readAgain('orders.json'));
    expect(question()?.querySelector('.dialog-body')?.textContent).toBe(pending.willBeLost(2));
    const [cancel] = question()?.querySelectorAll('footer button') ?? [];
    shown.click(cancel);
    await settle();
    expect([question(), backend.count('file.reload')]).toEqual([null, 0]);
    ask();
    shown.click(question()?.querySelector('footer .primary'));
    await until(() => backend.count('file.reload') === 1, 'the request');
    expect(backend.requests('file.reload')[0]).toMatchObject({ as: 'jsonl', drop: 7 });
    // Without changes it is sent at once.
    backend.push({ ev: 'changes.updated', file: session.active?.info.id, ...facts, count: 0, rev: 8 });
    await settle();
    ask();
    expect(question()).toBeNull();
    await until(() => backend.count('file.reload') === 2, 'the request');
    expect(backend.requests('file.reload')[1]).not.toHaveProperty('drop');
  });
});

it('lines and elements find each other', async () => {
  const { view, line, rows, host } = await showSmall();
  expect(view.elementOf(line(4))).toBe(rows()[4]);
  expect(view.lineAt(rows()[4]?.querySelector('.p') as Element)).toEqual(line(4));
  expect(view.lineAt(host)).toBeNull();
  expect(view.elementOf({ id: 'x', key: '[]', path: [], kind: 'compact' })).toBeNull();
});

it('a stopped search is not made again when the record on top is gone', async () => {
  const state = { isThere: true, stopped: false };
  const seek = vi.fn();
  const source = {
    has: () => state.isThere,
    get stopped() {
      return state.stopped;
    },
    seeking: false,
    isEmpty: false,
    seek,
  } as unknown as Source;
  const events = {
    frame() {},
    current() {},
    left() {},
    drag() {},
    release() {},
    tip: () => data(''),
    isOff: () => false,
  };
  const scroller = new Scroller(document.createElement('div'), events);
  scroller.show(source, { anchor: { id: '1', line: 0, px: 0 }, fraction: 0, current: null }, false);
  state.stopped = true;
  state.isThere = false;
  scroller.changed();
  expect(seek).not.toHaveBeenCalled();
  // Without the stop it is looked for.
  state.stopped = false;
  scroller.changed();
  expect(seek).toHaveBeenCalledTimes(1);
});
