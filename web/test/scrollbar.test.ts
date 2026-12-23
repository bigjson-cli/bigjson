// @vitest-environment happy-dom
// The scrollbar, alone and with the data view. The track is 440 pixels high.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import type { ViewRecord } from '../src/protocol/index.ts';
import { Scrollbar } from '../src/scrollbar.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];
const HEIGHT = 20 * LINE;

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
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

it('the thumb shows the place in bytes', async () => {
  // Fifty small records take as many bytes as five large ones.
  const small = Array.from({ length: 50 }, (_, i) => `"${String(i).padEnd(97, 'x')}"`);
  const large = Array.from({ length: 5 }, () => `"${'x'.repeat(997)}"`);
  const shown = await show({ samples: [fileOf([...small, ...large])] }, { height: 4 * LINE });
  const { root } = shown.backend.server.file(1);
  const middle = root.indexFrom(root.end / 2);
  shown.session.goTo({ number: middle + 1 });
  await settle();
  const expected = root.record(middle).at / root.end;
  expect(Math.abs(expected - 0.5)).toBeLessThan(0.05);
  expect(middle / root.count).toBeGreaterThan(0.7); // its number says something else
  const { top, height } = shown.thumb();
  expect(top / (4 * LINE - height)).toBeCloseTo(expected, 5);
  expect(shown.view.top?.fraction).toBeCloseTo(expected, 5);
});

it('the height of the thumb', async () => {
  const text = `"${'x'.repeat(97)}"`;
  const some = await show({ samples: [fileOf(Array(200).fill(text))] });
  expect(some.thumb().height).toBeCloseTo(HEIGHT / 10, 0); // 20 of 200 records
  const host = document.createElement('div');
  const events = { seek: vi.fn(), page: vi.fn(), release: vi.fn(), tip: () => '' };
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
  expect(texts).toEqual(['record 1,204,331 · 60%', 'record ≈1,204,000 · 60%', '60%']);
});

it('a document stops at its indexed part', async () => {
  const shown = await showView({ samples: [orders], indexing: { steps: 4, every: 80 } });
  open.push(shown);
  await until(() => shown.rows().length === 3);
  shown.session.zoomIn(shown.line(2));
  await until(() => shown.texts()[0]?.startsWith('{"id"') === true);
  const { press, move, release } = pointerOn(shown.host);
  press(5);
  move(5 + 0.9 * (HEIGHT - 28));
  await until(() => (shown.view.top?.fraction ?? 0) > 0.1, 'the last record');
  await until(() => shown.notes().length > 0, 'the note');
  expect(shown.notes()).toEqual(['reading the file…']);
  expect(shown.view.top?.fraction).toBeLessThan(0.8);
  expect(shown.place().windows?.view.records).toBeNull();
  const last = shown.line(shown.rows().length - 1);
  expect(shown.y(last)).toBeLessThanOrEqual(HEIGHT - 2 * LINE); // the note is in the view
  release();
  await until(() => shown.place().windows?.view.records === 250_000);
  await settle();
  expect(shown.notes()).toEqual([]);
  shown.session.goTo('last');
  await settle();
  expect(shown.numbers().at(-1)).toBe('250,000');
});

it('the end of the indexed part can be asked for again', async () => {
  const shown = await showView({ samples: [orders], indexing: { steps: 2, every: 2_500 } });
  open.push(shown);
  await until(() => shown.rows().length === 3);
  shown.session.zoomIn(shown.line(2));
  await until(() => shown.texts()[0]?.startsWith('{"id"') === true);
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
}, 10_000);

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
