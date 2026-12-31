// @vitest-environment happy-dom
// The scrollbar, alone and with the data view. The track is 440 pixels high.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { Stepper } from '../src/demo/server.ts';
import type { ViewRecord } from '../src/protocol/index.ts';
import { Scrollbar } from '../src/scrollbar.ts';
import { data } from '../src/text.ts';
import * as records from '../src/texts/records.ts';
import { type TestBackend, until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];
const HEIGHT = 20 * LINE;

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

/** A pointer on a track. */
function pointerOn(host: HTMLElement) {
  const track = host.querySelector<HTMLElement>('.track') ?? host;
  track.setPointerCapture = () => {};
  const send = (type: string, clientY: number) =>
    track.dispatchEvent(new PointerEvent(type, { clientY, bubbles: true, cancelable: true }));
  return {
    press: (y: number) => send('pointerdown', y),
    move: (y: number) => send('pointermove', y),
    release: () => send('pointerup', 0),
  };
}

/** The records above and below the first window do not come, so the list is never here as a whole. */
const notWhole = (backend: TestBackend): void => {
  backend.reply = (message) =>
    message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive ? 'hold' : undefined;
};

it('the thumb shows the place in bytes', async () => {
  // Fifty small records take as many bytes as five large ones.
  const large = Array.from({ length: 5 }, () => `"${'x'.repeat(997)}"`);
  const small = Array.from({ length: 295 }, (_, i) => `"${String(i).padEnd(97, 'x')}"`);
  const shown = await showView({ samples: [fileOf([...large, ...small])] }, { height: 4 * LINE }, notWhole);
  open.push(shown);
  await drawn(shown);
  const { root } = shown.backend.server.file(1);
  shown.session.goTo({ number: 41 });
  await settle();
  const expected = root.record(40).at / root.end;
  expect(expected - 40 / root.count).toBeGreaterThan(0.03); // its number says something else
  const { top, height } = shown.thumb();
  expect(top / (4 * LINE - height)).toBeCloseTo(expected, 5);
  expect(shown.view.top?.fraction).toBeCloseTo(expected, 5);
});

it('the scrollbar is hidden from readers', async () => {
  const track = document.createElement('div');
  new Scrollbar(track, { seek() {}, page() {}, release() {}, tip: () => data('') });
  expect(track.getAttribute('aria-hidden')).toBe('true');
  // Nothing in it takes the focus: what is hidden must not.
  expect(track.querySelector('button, a, input, [tabindex]')).toBeNull();
});

it('the height of the thumb', async () => {
  const text = `"${'x'.repeat(97)}"`;
  const some = await show({ samples: [fileOf(Array(200).fill(text))] });
  expect(some.thumb().height).toBeCloseTo(HEIGHT / 10, 0); // 20 of 200 records
  const host = document.createElement('div');
  const events = { seek: vi.fn(), page: vi.fn(), release: vi.fn(), tip: () => data('') };
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(10_000);
  const bar = new Scrollbar(host, events);
  const heightAt = (share: number) => {
    bar.update(0, share, false);
    return (host.querySelector('.thumb') as HTMLElement).style.height;
  };
  expect(heightAt(0.01)).toBe('100px');
  expect(heightAt(0.000001)).toBe('28px');
});

it('the thumb stays under the pointer', async () => {
  let isLate = false;
  let running = 0;
  let most = 0;
  const shown = await show({
    samples: [events],
    delay: ({ op, ...fields }) => {
      if (!isLate || op !== 'view.window' || !('fraction' in (fields as { from: object }).from)) return 0;
      running += 1;
      most = Math.max(most, running);
      setTimeout(() => {
        running -= 1;
      }, 5);
      return 5;
    },
  });
  isLate = true;
  const { press, move, release } = pointerOn(shown.host);
  press(10);
  expect(shown.thumb().top).toBe(0);
  for (let y = 10; y <= 200; y += 5) {
    move(y);
    expect(shown.thumb().top).toBeCloseTo(y - 10, 5);
    await new Promise((resolve) => setTimeout(resolve, 1));
    expect(shown.thumb().top).toBeCloseTo(y - 10, 5);
  }
  const expected = 190 / (HEIGHT - 28);
  await until(() => Math.abs((shown.view.top?.fraction ?? 0) - expected) < 0.0001, 'the newest place');
  await settle();
  expect(shown.thumb().top).toBeCloseTo(190, 5);
  expect(most).toBe(1);
  release();
  move(300);
  await settle();
  expect(shown.thumb().top).toBeCloseTo(190, 1);
});

it('the bottom is the end', async () => {
  const shown = await show({ samples: [events], indexing: { steps: 4, every: 1_000_000 } });
  const goTo = vi.spyOn(shown.session, 'goTo');
  const { press, move, release } = pointerOn(shown.host);
  press(5);
  move(2_000);
  expect(goTo).toHaveBeenLastCalledWith('last');
  await settle();
  release();
  const { root } = shown.backend.server.file(1);
  const last = shown.line(shown.rows().length - 1);
  expect(last.id).toBe(root.record(root.count - 1).id);
  expect(shown.y(last)).toBe(HEIGHT - LINE);
});

it('the tip', async () => {
  let facts: Partial<ViewRecord> = {};
  const shown = await show({ samples: [events] });
  const { windows } = shown.place();
  const real = windows?.record.bind(windows);
  vi.spyOn(windows as NonNullable<typeof windows>, 'record').mockImplementation((id) => {
    const record = real?.(id);
    return record ? { ...record, ...facts } : null;
  });
  const { press, move } = pointerOn(shown.host);
  press(5);
  const tip = shown.host.querySelector('.thumb-tip') as HTMLElement;
  const texts: (string | null)[] = [];
  for (facts of [{ number: 1_204_331 }, { number: null, estimate: 1_204_000 }, { number: null }]) {
    move(5 + 0.6 * (HEIGHT - 28));
    await settle();
    expect(tip.hidden).toBe(false);
    texts.push(tip.textContent);
  }
  expect(texts).toEqual([
    records.scrollTip('1,204,331', '60%'),
    records.scrollTip('≈1,204,000', '60%'),
    '60%',
  ]);
});

/**
 * The list of orders in a document that is indexed in `steps`, after the first of them.
 * The test takes the further steps with `indexOn`: with a clock of its own, a busy
 * machine would index on while the test still looks.
 */
async function ordersHalfIndexed(steps: number) {
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
  const shown = await showView({ samples: [orders], indexing: { steps, every: 100 } });
  open.push(shown);
  const indexOn = (by: number) => vi.advanceTimersByTime(100 * by);
  indexOn(steps); // the document itself, whose members are the rows
  await until(() => shown.rows().length === 3, 'the members');
  shown.session.zoomIn(shown.line(2));
  await settle();
  indexOn(1);
  await until(() => shown.texts()[0]?.startsWith('{"id"') === true, 'the orders');
  return { shown, indexOn };
}

it('a document stops at its indexed part', async () => {
  const { shown, indexOn } = await ordersHalfIndexed(4);
  const { press, move, release } = pointerOn(shown.host);
  press(5);
  move(5 + 0.9 * (HEIGHT - 28));
  await until(() => (shown.view.top?.fraction ?? 0) > 0.1, 'the last record');
  await until(() => shown.notes().length > 0, 'the note');
  expect(shown.notes()).toEqual([records.readingFile]);
  expect(shown.view.top?.fraction).toBeLessThan(0.8);
  expect(shown.place().windows?.view.records).toBeNull();
  const last = shown.line(shown.rows().length - 1);
  expect(shown.y(last)).toBeLessThanOrEqual(HEIGHT - 2 * LINE); // the note is in the view
  release();
  indexOn(3);
  await until(() => shown.place().windows?.view.records === 250_000);
  await settle();
  expect(shown.notes()).toEqual([]);
  shown.session.goTo('last');
  await settle();
  expect(shown.numbers().at(-1)).toBe('250,000');
});

it('the end of the indexed part can be asked for again', async () => {
  const { shown } = await ordersHalfIndexed(2);
  const last = () => shown.numbers().at(-1);
  shown.key('End');
  await until(() => shown.numbers()[0] !== '1', 'the last indexed record');
  await settle();
  const number = last();
  expect(shown.place().windows?.view.records).toBeNull();
  const wheelUp = async () => {
    shown.wheel(-50 * LINE);
    await settle();
    expect(last()).not.toBe(number);
  };
  await wheelUp();
  shown.key('End');
  await settle();
  expect(last()).toBe(number);

  // A new drag does it too, but not each move of one drag.
  const { press, move, release } = pointerOn(shown.host);
  for (let i = 0; i < 2; i++) {
    await wheelUp();
    const before = shown.backend.count('view.window');
    press(shown.thumb().top + 5);
    for (const y of [300, 310, 320]) {
      move(y);
      await settle();
    }
    release();
    expect(last()).toBe(number);
    expect(
      shown.backend
        .requests('view.window')
        .slice(before)
        .filter(({ from }) => 'number' in from),
    ).toHaveLength(1);
  }
});

it('the track pages', async () => {
  const shown = await show({ samples: [events] });
  shown.session.goTo({ number: 500_000 });
  await settle();
  const { press } = pointerOn(shown.host);
  press(HEIGHT - 5);
  await settle();
  expect(shown.numbers()[0]).toBe('500,019');
  press(5);
  press(5);
  await settle();
  expect(shown.numbers()[0]).toBe('499,981');
});

/** What was painted on the canvas since it was cleared last: the opacity of each row of pixels. */
function paintings() {
  const rows = new Map<number, number>();
  const pen = {
    globalAlpha: 1,
    fillStyle: '',
    clearRect: () => rows.clear(),
    fillRect: (_x: number, y: number, _width: number, height: number) => {
      for (let row = y; row < y + height; row++) {
        if (rows.has(row)) throw new Error(`Row ${row} is painted twice.`);
        rows.set(row, pen.globalAlpha);
      }
    },
  };
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(pen as never);
  return { rows, pen };
}

describe('the marks', () => {
  const make = () => {
    const track = document.createElement('div');
    document.body.replaceChildren(track);
    const bar = new Scrollbar(track, { seek: vi.fn(), page: vi.fn(), release: vi.fn(), tip: () => data('') });
    bar.update(0, 0.1, false);
    return { bar, canvas: track.querySelector('canvas') as HTMLCanvasElement };
  };

  it('marks on the scrollbar', () => {
    const { rows } = paintings();
    const { bar } = make();
    bar.setTicks([0, 1, 100, 0]); // each is 110 pixels high
    expect(rows.get(0)).toBeUndefined();
    expect(rows.get(109)).toBeUndefined();
    expect(rows.get(110)).toBe(0.12);
    expect(rows.get(219)).toBe(0.12);
    expect(rows.get(220)).toBe(0.55);
    expect(rows.get(330)).toBeUndefined();
    // More parts than pixels: one that has something is seen, and nothing adds up.
    const ticks = Array<number>(1_024).fill(0);
    Object.assign(ticks, { 0: 50, 1: 100, 512: 1 });
    bar.setTicks(ticks);
    expect([...rows]).toEqual([
      [0, 0.55],
      [220, 0.12],
    ]);
  });

  it('the marks fit the height and the theme', () => {
    const { rows, pen } = paintings();
    const { bar, canvas } = make();
    expect(canvas.hidden).toBe(true);
    bar.setTicks([1, 0]);
    expect([canvas.hidden, canvas.height, rows.size]).toEqual([false, HEIGHT, HEIGHT / 2]);
    canvas.style.color = 'red';
    bar.drawTicks();
    expect(pen.fillStyle).toBe('red');
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(100);
    bar.update(0, 0.1, false);
    expect([canvas.height, rows.size]).toEqual([100, 50]);
    bar.setTicks(null);
    expect(canvas.hidden).toBe(true);
  });
});

/** `count` records of one size. Every fourth has `"hit":1`. */
const sparse = (count: number) =>
  fileOf(Array.from({ length: count }, (_, n) => `{"hit":${n % 4 === 0 ? 1 : 0},"n":${10_000 + n}}`));

it('a filter does not move the thumb', async () => {
  const shown = await showView({ samples: [sparse(250)] }, {}, notWhole);
  open.push(shown);
  await drawn(shown);
  shown.session.goTo({ number: 101 });
  await settle();
  const before = shown.thumb();
  const fraction = shown.view.top?.fraction;
  expect(fraction).toBeCloseTo(0.4, 2);
  await shown.session.setFilter('hit == 1');
  await until(() => shown.numbers()[1] === '105', 'the matches');
  await settle();
  expect(shown.numbers()[0]).toBe('101');
  expect(shown.view.top?.fraction).toBe(fraction);
  expect(before.height).toBeGreaterThan(28);
  // The records on screen now lie far apart, but there are no more of them.
  expect(shown.thumb().height).toBeCloseTo(before.height, 0);
  expect(shown.thumb().top).toBeCloseTo(before.top, 0);
});

it('a count draws no row', async () => {
  const { rows: painted } = paintings();
  const filtering = { records: 1, step: new Stepper() };
  const shown = await show({ samples: [sparse(100)], filtering });
  const { session, backend } = shown;
  await session.setFilter('hit == 1');
  await until(() => shown.numbers()[0] === '1', 'the first match');
  // The next one is searched for until the test ends. After this note nothing is left to draw.
  await until(() => shown.notes().length > 0, 'the note');
  const frame = vi.fn();
  session.on('frame', frame);
  const view = session.place?.windows?.view.id;
  for (let checked = 1; checked <= 10; checked++) {
    const facts = { matched: 1, checked, total: 100, share: 0.1, skipped: 0, broken: 0, elapsed: 1 };
    backend.push({ ev: 'view.count', view, ...facts, done: false, ticks: [0, 0, checked, 0] });
    await settle();
  }
  expect(painted.get(220)).toBe(0.55);
  expect(frame).not.toHaveBeenCalled();
  await session.setFilter('');
  await settle();
  expect((shown.host.querySelector('canvas') as HTMLElement).hidden).toBe(true);
});

it('another theme paints the marks again', async () => {
  const { pen } = paintings();
  const shown = await show({ samples: [sparse(100)] });
  document.body.append(shown.host);
  await shown.session.setFilter('hit == 1');
  await until(() => shown.session.place?.count?.done === true, 'the count');
  const canvas = shown.host.querySelector('canvas') as HTMLCanvasElement;
  canvas.style.color = 'blue'; // as the style sheet would do
  shown.session.setTheme('light');
  expect(pen.fillStyle).toBe('blue');
});
