// @vitest-environment happy-dom
// Where the thumb stands, and where it leads to. A list that is here as a whole is counted in lines,
// every other one in bytes. The view has 20 lines, unless a test says otherwise.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import type { Place } from '../src/files.ts';
import * as tokens from '../src/jsontext.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const [events] = SAMPLE_FILES as [SampleFile];
const VIEW = 20;
const HEIGHT = VIEW * LINE;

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

const items = (count: number) => `[${Array.from({ length: count }, (_, n) => `{"n":${n}}`).join(',')}]`;
const objectOf = (members: Record<string, string>): SampleFile => ({
  ...{ dir: '/', name: 'test.json', kind: 'json', sizeLabel: '' },
  content: Object.entries(members).map(([key, value]) => ({ key, value })),
});
/** The first key is nearly all of the bytes, and one line on the screen. */
const HEAVY = objectOf({ first: items(40_000), second: items(300) });
/** The second one opens to two brackets and three lines for each item: with the first line there are 903. */
const ALL = 903;
const QUERY = objectOf({ query: '"select 1"', rows: items(300) });
/** The text of its second key is so long that it is asked for when it is expanded. */
const LARGE = objectOf({ first: items(40_000), rows: items(1_000) });
const small = (count: number) =>
  fileOf(Array.from({ length: count }, (_, i) => `{"n":${i + 1},"b":"x","c":null}`));

const place = ({ view }: Shown) => view.top?.fraction ?? Number.NaN;
/** The place that the bar shows, from its pixels. */
function placeOnBar(shown: Shown): number {
  const { top, height } = shown.thumb();
  return top / (HEIGHT - height);
}
/** The place of a line in a list of so many. */
const at = (line: number, all: number) => line / (all - VIEW);

async function settled(shown: Shown): Promise<void> {
  await settle();
  // The number beside the records and the bar are never two.
  expect(placeOnBar(shown)).toBeCloseTo(place(shown), 6);
}
async function expand(shown: Shown, row: number, lines = 21): Promise<void> {
  shown.session.toggleFold(shown.line(row));
  await until(() => shown.rows().length >= lines && !shown.host.querySelector('.k-waiting'), 'its lines');
  await settled(shown);
}
async function goTo(shown: Shown, target: Parameters<Shown['session']['goTo']>[0]): Promise<void> {
  shown.session.goTo(target);
  await settled(shown);
}
async function wheel(shown: Shown, lines: number): Promise<void> {
  shown.wheel(lines * LINE);
  await settled(shown);
}

function pointerOn({ host }: Shown) {
  const track = host.querySelector('.track') as HTMLElement;
  track.setPointerCapture = () => {};
  const send = (type: string, clientY: number) =>
    track.dispatchEvent(new PointerEvent(type, { clientY, bubbles: true, cancelable: true }));
  return {
    press: (y: number) => send('pointerdown', y),
    move: (y: number) => send('pointermove', y),
    release: () => send('pointerup', 0),
  };
}

describe('a list that is here as a whole counts lines', () => {
  it('and not the bytes of a key that is one line', async () => {
    const shown = await show({ samples: [HEAVY] });
    await expand(shown, 1);
    expect(place(shown)).toBe(0);
    expect(shown.thumb().height).toBe(28);
    let before = 0;
    for (let line = 1; line <= 883; line += 18) {
      await wheel(shown, line === 1 ? 1 : 18);
      expect(place(shown)).toBeCloseTo(at(line, ALL), 6);
      expect(place(shown)).toBeGreaterThan(before);
      before = place(shown);
    }
    await wheel(shown, 10);
    expect(place(shown)).toBe(1);
    // There was no jump before it.
    await wheel(shown, -1);
    expect(place(shown)).toBeCloseTo(882 / 883, 6);
  });

  it('expanding and collapsing change it at once', async () => {
    const shown = await show({ samples: [small(100)] });
    await wheel(shown, 40);
    expect(place(shown)).toBeCloseTo(40 / 80, 6);
    await expand(shown, 5, 20); // four more lines
    expect(place(shown)).toBeCloseTo(40 / 84, 6);
    shown.session.toggleFold(shown.line(5));
    await settled(shown);
    expect(place(shown)).toBeCloseTo(40 / 80, 6);
    // Those that nobody has seen count, too.
    await goTo(shown, 'first');
    shown.session.foldAll(true, 2);
    await wheel(shown, 48);
    expect(place(shown)).toBeCloseTo(at(48, 500), 6);
    expect(shown.thumb().height).toBe(28);
    shown.session.foldAll(false);
    await settled(shown);
    expect(shown.thumb().height).toBeCloseTo(HEIGHT / 5, 6);
  });

  it('while the text of an expanded record is read, nothing goes back to the bytes', async () => {
    const shown = await show({ samples: [LARGE] });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.toggleFold(shown.line(1));
    await settled(shown);
    expect(shown.host.querySelector('.k-waiting')).not.toBeNull();
    expect(place(shown)).toBe(0);
    shown.backend.release();
    await until(() => shown.rows().length > 20, 'the lines');
    await settled(shown);
    expect(place(shown)).toBe(0);
  });

  it('expanded records that nobody has seen are not asked for', async () => {
    const long = Array.from({ length: 60 }, (_, n) => `{"n":${n},"rows":${items(1_000)}}`);
    const shown = await show({ samples: [fileOf(long)] });
    const asked = () => shown.backend.count('record.get');
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.foldAll(true, 1);
    await settled(shown);
    expect(asked()).toBeGreaterThan(0);
    expect(asked()).toBeLessThan(25);
  });

  it('with Wrap, whatever height the lines have', async () => {
    const heightOf = (row: HTMLElement) =>
      document.querySelector('.wrap') && /"n":\d*[05],/.test(row.textContent ?? '') ? 3 * LINE : LINE;
    const shown = await show({ samples: [small(100)] }, { heightOf });
    shown.session.toggleLook('wrap');
    await settled(shown);
    expect(place(shown)).toBe(0);
    await goTo(shown, 'last');
    expect(place(shown)).toBe(1);
    shown.wheel(-1);
    await settled(shown);
    expect(place(shown)).toBeLessThan(1);
    expect(place(shown)).toBeGreaterThan(0.99);
    await goTo(shown, { fraction: 0.5 });
    expect(place(shown)).toBeCloseTo(0.5, 6);
    shown.resize({ heightOf: () => LINE });
  });

  it('a filter counts the lines that it leaves, and shows no marks beside them', async () => {
    const shown = await show({ samples: [small(200)] });
    const marks = shown.host.querySelector('.track canvas') as HTMLCanvasElement;
    await goTo(shown, { number: 101 });
    expect(place(shown)).toBeCloseTo(at(100, 200), 6);
    await shown.session.setFilter('n > 50');
    await until(
      () => shown.place().count?.done === true && Math.abs(place(shown) - 50 / 130) < 1e-6,
      'lines',
    );
    await settled(shown);
    expect(marks.hidden).toBe(true);
    await shown.session.setFilter('');
    await until(() => Math.abs(place(shown) - 100 / 180) < 1e-6, 'all of them');
    await settled(shown);
  });

  it('where all of it fits it is at 0', async () => {
    const shown = await show({ samples: [small(3)] });
    expect(place(shown)).toBe(0);
    expect(shown.thumb().isHidden).toBe(true);
  });

  it('nothing is counted again while nothing changes', async () => {
    const shown = await show({ samples: [HEAVY] });
    await expand(shown, 1);
    const { windows } = shown.place();
    const all = vi.spyOn(windows as NonNullable<typeof windows>, 'all', 'get');
    for (let step = 0; step < 5; step++) await wheel(shown, 3);
    expect(all).not.toHaveBeenCalled();
  });
});

describe('all other lists count bytes', () => {
  it('a long one, from its first line to its last', async () => {
    const shown = await show({ samples: [events] });
    await goTo(shown, { number: 500_000 });
    const { root } = shown.backend.server.file(1);
    expect(place(shown)).toBeCloseTo(root.record(499_999).at / root.end, 6);
    await goTo(shown, 'last');
    expect(place(shown)).toBe(1);
  });
});

describe('the bar leads into an open record', () => {
  it('dragging, where lines are counted', async () => {
    for (const file of [HEAVY, QUERY]) {
      const shown = await show({ samples: [file] });
      await expand(shown, 1);
      const { press, move, release } = pointerOn(shown);
      const room = HEIGHT - shown.thumb().height;
      press(5);
      const seen = new Set<string>();
      for (const share of [0.05, 0.25, 0.5, 0.75, 0.98]) {
        move(5 + share * room);
        await settled(shown);
        expect(place(shown)).toBeCloseTo(share, 6);
        seen.add(shown.line(0).key);
      }
      expect(seen.size).toBe(5);
      move(5 + 0.5 * room);
      release();
      await settled(shown);
      expect(placeOnBar(shown)).toBeCloseTo(0.5, 6);
      expect(shown.line(0).path).toEqual([146, 'n']); // 441 lines are above, 439 of them of items
    }
  });

  it('a share that is typed', async () => {
    const shown = await show({ samples: [HEAVY] });
    await expand(shown, 1);
    for (const fraction of [0.5, 0.123, 0.999, 0]) {
      await goTo(shown, { fraction });
      expect(place(shown)).toBeCloseTo(fraction, 6);
    }
  });

  it('a press beside the thumb moves one page', async () => {
    const shown = await show({ samples: [HEAVY] });
    await expand(shown, 1);
    const { press } = pointerOn(shown);
    press(HEIGHT - 5);
    await settled(shown);
    expect(place(shown)).toBeCloseTo(at(VIEW - 1, ALL), 6);
    await goTo(shown, { fraction: 0.5 });
    press(1);
    await settled(shown);
    expect(place(shown)).toBeCloseTo(0.5 - at(VIEW - 1, ALL), 6);
  });

  it('goes to the place also when the text of the record is still to come', async () => {
    const shown = await show({ samples: [LARGE] });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.toggleFold(shown.line(1));
    await settle();
    shown.session.goTo({ fraction: 0.5 });
    await settle();
    shown.backend.release();
    await until(() => shown.rows().length > 20, 'the lines');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(0.5, 6);
  });

  it.each([
    ['a jump', (shown: Shown) => shown.session.goTo('last')],
    ['the wheel', (shown: Shown) => shown.wheel(-LINE)],
    ['a click', (shown: Shown) => shown.click(shown.rows()[0])],
  ])('and not when the user has moved on since, with %s', async (_, moveOn) => {
    const shown = await show({ samples: [LARGE] });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.toggleFold(shown.line(1));
    await settle();
    shown.session.goTo({ fraction: 0.5 });
    await settle();
    moveOn(shown);
    await settle();
    shown.backend.release();
    await until(() => shown.rows().length > 20, 'the lines');
    await settled(shown);
    expect(place(shown)).toBe(0);
  });

  it('when its text cannot be read, the reason stays in sight', async () => {
    const texts = Array.from({ length: 60 }, (_, n) =>
      n === 20 ? `{"rows":${items(1_000)}}` : `{"n":${n}}`,
    );
    const shown = await show({ samples: [fileOf(texts)] });
    await goTo(shown, { number: 21 });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.toggleFold(shown.line(0));
    await settle();
    shown.session.goTo({ fraction: 0.5 });
    await settle();
    shown.backend.reply = ({ op }) => (op === 'record.get' ? failure('read_failed') : undefined);
    const { windows } = shown.place();
    const real = windows?.opened.bind(windows) as NonNullable<typeof windows>['opened'];
    const failed = { state: 'failed' as const, error: { code: 'read_failed', message: 'No.' } as never };
    vi.spyOn(windows as NonNullable<typeof windows>, 'opened').mockImplementation((id, path) =>
      real(id, path).state === 'pending' ? failed : real(id, path),
    );
    shown.session.emit('profile'); // the rows are looked at again
    await settled(shown);
    expect(shown.numbers()[0]).toBe('21');
    expect(shown.texts()[1]).toContain('No.');
  });

  it('and not when something was folded since', async () => {
    const shown = await show({ samples: [LARGE] });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.toggleFold(shown.line(1));
    await settle();
    shown.session.goTo({ fraction: 0.5 });
    await settle();
    shown.view.update(() => {});
    shown.backend.release();
    await until(() => shown.rows().length > 20, 'the lines');
    await settled(shown);
    expect(place(shown)).toBe(0);
  });

  it('a record at the top that is gone is looked for by its bytes', async () => {
    const shown = await show({ samples: [HEAVY] });
    await expand(shown, 1);
    await goTo(shown, { fraction: 0.5 });
    const windows = shown.place().windows as NonNullable<Place['windows']>;
    const real = windows.record.bind(windows);
    const { id } = shown.line(0);
    vi.spyOn(windows, 'record').mockImplementation((one) => (one === id ? null : real(one)));
    const seek = vi.spyOn(windows, 'seek').mockImplementation(() => {});
    shown.session.emit('profile');
    expect(seek).toHaveBeenCalledTimes(1);
    const from = seek.mock.calls[0]?.[0] as { fraction: number };
    expect(from.fraction).toBeGreaterThan(0.9);
  });

  it('where bytes are counted, from each line back to the same one', async () => {
    const shown = await show({ samples: [events] });
    await goTo(shown, { number: 700_001 });
    await expand(shown, 0, 20);
    const { id } = shown.line(0);
    const lines = shown.rows().findIndex((_, row) => shown.line(row).id !== id);
    for (let row = 1; row < lines; row++) {
      await wheel(shown, 1);
      expect(shown.anchor()).toMatchObject({ id, line: row });
      const fraction = place(shown);
      shown.session.goTo({ fraction });
      await settle();
      expect(shown.anchor()).toEqual({ id, line: row, px: 0 });
    }
  });

  it('where bytes are counted, when the record or its text is still to come', async () => {
    const large = `{"rows":${items(1_000)}}`;
    const texts = Array.from({ length: 1_000 }, (_, n) => (n === 500 ? large : `{"n":${n}}`));
    const shown = await show({ samples: [fileOf(texts)] });
    await goTo(shown, { number: 501 });
    await expand(shown, 0);
    const { id } = shown.line(0);
    const { root } = shown.backend.server.file(1);
    const record = root.record(500);
    const fraction = (record.at + record.bytes / 2) / root.end;
    // Far away, where the page has forgotten it.
    await goTo(shown, { number: 1 });
    const held: string[] = [];
    shown.backend.reply = ({ op, ...fields }) => {
      const isBeside = op === 'view.window' && !(fields as { inclusive?: boolean }).inclusive;
      if (!isBeside && op !== 'record.get') return undefined;
      held.push(op);
      return 'hold';
    };
    shown.session.goTo({ fraction });
    await settle();
    expect(shown.anchor().id).not.toBe(id);
    expect(held).toContain('view.window');
    shown.backend.release();
    await until(() => shown.anchor().id === id && shown.anchor().line > 100, 'the line');
    expect(Math.abs(place(shown) - fraction) * root.end).toBeLessThan(record.bytes / 1_000);
  });

  it('where bytes are counted, from one place to another in the text that comes', async () => {
    const large = `{"rows":${items(1_000)}}`;
    const texts = Array.from({ length: 1_000 }, (_, n) => (n === 500 ? large : `{"n":${n}}`));
    const shown = await show({ samples: [fileOf(texts)] });
    await goTo(shown, { number: 501 });
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    shown.session.toggleFold(shown.line(0));
    await settle();
    const { root } = shown.backend.server.file(1);
    const record = root.record(500);
    shown.session.goTo({ fraction: (record.at + record.bytes / 2) / root.end });
    await settle();
    shown.backend.release();
    await until(() => shown.anchor().line > 400, 'the line');
    expect(shown.anchor().id).toBe(record.id);
  });

  it('where bytes are counted', async () => {
    const shown = await show({ samples: [events] });
    await goTo(shown, { number: 500_000 });
    await expand(shown, 0, 20);
    const { id } = shown.line(0);
    const lines = shown.rows().findIndex((_, row) => shown.line(row).id !== id);
    expect(lines).toBeGreaterThan(4);
    const { root } = shown.backend.server.file(1);
    const record = root.record(499_999);
    for (const row of [0, 2, lines - 1]) {
      const share = (row + 0.5) / lines;
      const fraction = (record.at + share * record.bytes) / root.end;
      shown.session.goTo({ fraction });
      await settle();
      expect(shown.anchor()).toEqual({ id, line: row, px: 0 });
      expect(Math.abs(place(shown) - fraction) * root.end).toBeLessThan(record.bytes / lines);
    }
  });
});

describe('an open JSON editor', () => {
  it('takes the room that it has on the screen', async () => {
    const heightOf = (row: HTMLElement) => (row.classList.contains('k-editor') ? 10 * LINE : LINE);
    const shown = await show({ samples: [small(100)] }, { heightOf });
    const element = document.createElement('textarea');
    shown.session.attachEditors({ editor: { element: () => element } } as never);
    const { id } = shown.line(3);
    Object.assign(shown.place(), { editor: { id, isNew: false } });
    shown.session.emit('changes');
    await settled(shown);
    expect(shown.host.querySelector('.k-editor')).not.toBeNull();
    expect(place(shown)).toBe(0);
    await wheel(shown, 5); // two lines into it
    expect(place(shown)).toBeCloseTo(5 / 89, 6);
    await wheel(shown, 45); // it has left the screen
    expect(place(shown)).toBeCloseTo(50 / 89, 6);
    await goTo(shown, { fraction: 8 / 89 });
    expect(shown.anchor()).toMatchObject({ id, line: 0, px: 5 * LINE });
    shown.resize({ heightOf: () => LINE });
  });
});

it('of very much expanded text only a part is read at once, and the rest is estimated', async () => {
  const text = JSON.stringify(Array.from({ length: 200 }, (_, n) => ({ n, text: 'some text' })));
  const shown = await show({ samples: [fileOf(Array(400).fill(text))] });
  await until(() => shown.place().windows?.all !== null, 'all of them');
  shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
  const parse = vi.spyOn(tokens, 'tokensOf');
  shown.session.foldAll(true, 1);
  await settle();
  // Each start has 4 KiB, and 256 KiB are read for a count.
  expect(parse.mock.calls.length).toBeGreaterThan(20);
  expect(parse.mock.calls.length).toBeLessThan(200);
  parse.mockRestore();
  shown.backend.release();
  await until(() => !shown.host.querySelector('.k-waiting'), 'the text');
  await goTo(shown, { fraction: 0.5 });
  await until(() => !shown.host.querySelector('.k-waiting'), 'the text');
  await settle();
  expect(place(shown)).toBeCloseTo(0.5, 1);
  await until(
    () => Math.abs(Number(shown.numbers().find(Boolean) ?? shown.view.top?.record.number) - 200) < 15,
  );
}, 30_000);

it('an expanded record is read for the count only once', async () => {
  const shown = await show({ samples: [small(300)] });
  await until(() => shown.place().windows?.all !== null, 'all of them');
  shown.session.foldAll(true, 2);
  await settled(shown);
  const parse = vi.spyOn(tokens, 'tokensOf');
  shown.session.toggleFold(shown.line(0));
  await settled(shown);
  expect(parse.mock.calls.length).toBeLessThan(60); // those on the screen
  expect(place(shown)).toBe(0);
  await goTo(shown, { fraction: 0.5 });
  expect(place(shown)).toBeCloseTo(0.5, 6);
});

describe('several files in view', () => {
  async function both(first: SampleFile, second: SampleFile): Promise<Shown> {
    const samples = [first, second].map((file, n) => ({ ...file, name: `${n}.jsonl` }));
    const shown = await show({ samples });
    const files = shown.session.files.map(({ info }) => info.id);
    shown.session.choose({ files, before: null, last: null });
    await settled(shown);
    return shown;
  }

  it('count lines when all of them are here', async () => {
    const heavy = fileOf([items(10_000), '1', '2']);
    const shown = await both(heavy, small(97));
    await wheel(shown, 40);
    expect(place(shown)).toBeCloseTo(at(40, 100), 6);
    await expand(shown, 0, 20); // four more lines
    expect(place(shown)).toBeCloseTo(at(40, 104), 6);
    await goTo(shown, { fraction: 0.25 });
    expect(place(shown)).toBeCloseTo(0.25, 6);
    await goTo(shown, 'last');
    expect(place(shown)).toBe(1);
  });

  it('count the bytes of all of them when one is long', async () => {
    const shown = await both(small(50), { ...events });
    const [first, second] = shown.session.files.map(({ info }) => info.size) as [number, number];
    await wheel(shown, 25);
    const { root } = shown.backend.server.file(1);
    expect(place(shown)).toBeCloseTo(root.record(25).at / (first + second), 6);
    await goTo(shown, { fraction: 0.5 });
    expect(place(shown)).toBeCloseTo(0.5, 5);
  });
});

it('a list goes from bytes to lines and back when it gets short under a filter', async () => {
  const shown = await show({ samples: [small(5_000)] });
  await goTo(shown, { number: 2_501 });
  const { root } = shown.backend.server.file(1);
  expect(place(shown)).toBeCloseTo(root.record(2_500).at / root.end, 6);
  await shown.session.setFilter('n > 2400 and n <= 2550');
  await until(() => Math.abs(place(shown) - at(100, 150)) < 1e-6, 'the lines');
  await settled(shown);
  await shown.session.setFilter('');
  await until(() => shown.place().filter === null && place(shown) < 0.55, 'the bytes');
  await settled(shown);
  expect(shown.numbers()[0]).toBe('2,501');
  expect(place(shown)).toBeCloseTo(root.record(2_500).at / root.end, 6);
});

describe('the unit belongs to the list, and not to what the page has of it', () => {
  /** The first hundred are large, so that bytes and lines say very different things. */
  const uneven = (count: number, size: number) =>
    fileOf(
      Array.from({ length: count }, (_, n) => (n < 100 ? `"${'x'.repeat(size)}"` : `"${1_000_000 + n}"`)),
    );
  /** Scrolls down to the end, and gives the places. The thumb never goes up on the way. */
  async function goDown(shown: Shown, lines: number): Promise<void> {
    let before = place(shown);
    for (let i = 0; i < 500 && place(shown) < 1; i++) {
      shown.wheel(lines * LINE);
      await settled(shown);
      expect(place(shown)).toBeGreaterThanOrEqual(before);
      before = place(shown);
    }
    expect(place(shown)).toBe(1);
  }

  it('a list of a thousand counts bytes from its start to its end, and back', async () => {
    const shown = await show({ samples: [uneven(1_000, 2_000)] });
    await goDown(shown, 40);
    const { root } = shown.backend.server.file(1);
    await wheel(shown, -400);
    const { id } = shown.anchor();
    expect(place(shown)).toBeCloseTo(Number(id) / root.end, 6);
  }, 30_000);

  it('an edit and its undo change nothing', async () => {
    const shown = await show({ samples: [uneven(900, 300)] });
    await goDown(shown, 40);
    await goTo(shown, { number: 700 });
    const before = place(shown);
    const id = shown.line(5).id;
    const file = shown.session.files[0]?.info.id as number;
    const change = { kind: 'delete' as const, container: [], id };
    await shown.client.request('change.add', { file, change });
    await settled(shown);
    expect(place(shown)).toBeCloseTo(before, 6);
    await shown.client.request('change.undo', { file });
    await settled(shown);
    expect(place(shown)).toBeCloseTo(before, 6);
  }, 30_000);

  it('many short files that are opened as one comes to them count bytes', async () => {
    const samples = Array.from({ length: 14 }, (_, n) => ({
      ...fileOf(Array.from({ length: 40 }, (_, i) => (n < 2 ? `"${'x'.repeat(3_000)}"` : `${100 + i}`))),
      name: `${n}.jsonl`,
    }));
    const shown = await show({ samples });
    const files = shown.session.files.map(({ info }) => info.id);
    shown.session.choose({ files, before: null, last: null });
    await settled(shown);
    await goDown(shown, 9);
  }, 30_000);

  it('a few short files count lines at once, also those that are not open', async () => {
    const samples = Array.from({ length: 5 }, (_, n) => ({ ...small(60), name: `${n}.jsonl` }));
    const shown = await show({ samples });
    shown.backend.reply = (message) =>
      message.op === 'view.open' && message.file === 5 ? 'hold' : undefined;
    const files = shown.session.files.map(({ info }) => info.id);
    shown.session.choose({ files, before: null, last: null });
    await settled(shown);
    const before = place(shown);
    await wheel(shown, 70);
    expect(place(shown)).toBe(before); // nobody knows it yet
    shown.backend.release();
    await until(() => place(shown) !== before, 'the last file');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(at(70, 300), 6);
    await goDown(shown, 9);
  }, 30_000);

  it('all files of a short list are read at once', async () => {
    const samples = Array.from({ length: 12 }, (_, n) => ({ ...small(30), name: `${n}.jsonl` }));
    const shown = await show({ samples });
    const files = shown.session.files.map(({ info }) => info.id);
    shown.session.choose({ files, before: null, last: null });
    await until(() => shown.session.files.every(({ place }) => Boolean(place.windows?.all)), 'all of them');
    shown.session.foldAll(true, 2);
    await settled(shown);
    await wheel(shown, 90);
    expect(place(shown)).toBeCloseTo(at(90, 12 * 30 * 5), 6);
  });

  it('while records are read again, they count as they were', async () => {
    const shown = await show({ samples: [small(380)] });
    await until(() => Boolean(shown.place().windows?.all), 'all of them');
    shown.session.foldAll(true, 2);
    await goTo(shown, { number: 200 });
    const before = place(shown);
    expect(before).toBeCloseTo(at(199 * 5, 380 * 5), 6);
    shown.backend.reply = (message) =>
      message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive ? 'hold' : undefined;
    shown.place().windows?.refresh(1, null);
    await goTo(shown, { number: 200 });
    expect(shown.place().windows?.all).toBeNull();
    expect(place(shown)).toBeCloseTo(before, 6);
    shown.backend.release();
    await until(() => Boolean(shown.place().windows?.all), 'all of them');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(before, 6);
  });

  it('while records of a short list are on their way the thumb stays, and then goes to the true place', async () => {
    const shown = await showView({ samples: [uneven(300, 900)] }, {}, (backend) => {
      backend.reply = (message) =>
        message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive ? 'hold' : undefined;
    });
    open.push(shown);
    await drawn(shown);
    await wheel(shown, 20);
    expect(place(shown)).toBe(0);
    shown.backend.release();
    await until(() => shown.place().windows?.all !== null, 'the others');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(at(20, 300), 6);
  });

  it('a share that is typed before all records are here is gone to when they are', async () => {
    const shown = await showView({ samples: [uneven(300, 900)] }, {}, (backend) => {
      backend.reply = (message) =>
        message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive ? 'hold' : undefined;
    });
    open.push(shown);
    await drawn(shown);
    shown.session.goTo({ fraction: 0.9 });
    await settle();
    shown.backend.release();
    await until(() => shown.place().windows?.all !== null, 'the others');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(0.9, 6);
  });

  it('also when the place of the share is among the records that are here', async () => {
    const shown = await showView({ samples: [small(300)] }, {}, (backend) => {
      backend.reply = (message) =>
        message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive ? 'hold' : undefined;
    });
    open.push(shown);
    await drawn(shown);
    shown.session.foldAll(true, 2);
    await settle();
    shown.session.goTo({ fraction: 0.3 });
    await settle();
    shown.backend.release();
    await until(() => shown.place().windows?.all !== null, 'the others');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(0.3, 6);
    expect(shown.view.top?.record.number).toBe(Math.floor((0.3 * (300 * 5 - VIEW)) / 5) + 1);
  });

  it('the thumb does not wait for records whose request has failed', async () => {
    const shown = await showView({ samples: [small(300)] }, {}, (backend) => {
      backend.reply = (message) =>
        message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive ? 'hold' : undefined;
    });
    open.push(shown);
    await drawn(shown);
    await wheel(shown, 28);
    expect(place(shown)).toBe(0);
    const { backend } = shown;
    const held = backend.sent.filter(
      (message) => message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive,
    );
    expect(held).toHaveLength(2); // above and below
    for (const { id } of held) backend.push({ ...failure('read_failed'), re: id });
    await until(() => place(shown) > 0, 'a place');
    expect(place(shown)).toBeCloseTo(at(28, 300), 6);
  });

  it('while a filter brings its records, the thumb stays where it is', async () => {
    const shown = await show({ samples: [small(300)] });
    await goTo(shown, { number: 150 });
    const before = place(shown);
    const seen: number[] = [];
    shown.session.on('frame', () => seen.push(place(shown)));
    shown.backend.reply = (message) =>
      message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive ? 'hold' : undefined;
    await shown.session.setFilter('n > 0');
    await until(() => shown.place().count?.done === true, 'the count');
    await settled(shown);
    expect(shown.place().windows?.all).toBeNull();
    expect(seen.length).toBeGreaterThan(0);
    shown.backend.release();
    await until(() => shown.place().windows?.all !== null, 'the others');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(before, 6);
    // Until the matches are counted it is the place in the bytes, which are the same for each record.
    for (const one of seen.filter((one) => !Number.isNaN(one)))
      expect(Math.abs(one - before)).toBeLessThan(0.05);
  });

  it('when they cannot be read, what is here has to do', async () => {
    let isBroken = true;
    const shown = await showView({ samples: [small(300)] }, {}, (backend) => {
      backend.reply = (message) => {
        const isBeside = message.op === 'view.window' && !(message as { inclusive?: boolean }).inclusive;
        return isBroken && isBeside ? failure('read_failed') : undefined;
      };
    });
    open.push(shown);
    await drawn(shown);
    await wheel(shown, 28);
    await until(() => place(shown) > 0, 'a place');
    expect(place(shown)).toBeCloseTo(at(28, 300), 6);
    isBroken = false;
    await wheel(shown, 140); // near the end of what is here, and it is asked for again
    await until(() => shown.place().windows?.all !== null, 'the others');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(at(168, 300), 6);
  });
});

it('the same search in one field finds another list, with a length of its own', async () => {
  // `needle` stands in 900 records, and in the field `a` of 300 of them.
  const text = (n: number) => (n < 300 ? `{"a":"needle","b":${n}}` : `{"a":${n},"b":"needle"}`);
  const shown = await show({ samples: [fileOf(Array.from({ length: 900 }, (_, n) => text(n)))] });
  await shown.session.setSearch('needle', { isNow: true });
  await until(() => shown.place().count?.done === true, 'the count');
  await settled(shown);
  await wheel(shown, 28);
  const { root } = shown.backend.server.file(1);
  expect(place(shown)).toBeCloseTo(root.record(28).at / root.end, 6);
  await shown.session.setSearch('needle', { isNow: true, searchIn: { path: 'a' } });
  await until(() => shown.place().count?.done === true && shown.place().count?.matched === 300, 'its count');
  await settled(shown);
  await wheel(shown, 28);
  const above = (shown.view.top?.record.number as number) - 1;
  expect(above).toBeGreaterThan(0);
  expect(place(shown)).toBeCloseTo(at(above, 300), 6);
});

describe('the thumb goes with the user, however wrong an estimate was', () => {
  const list = (count: number, make: (n: number) => string) =>
    JSON.stringify(Array.from({ length: count }, (_, n) => make(n)));
  const values = (count: number) => JSON.stringify(Array.from({ length: count }, (_, n) => 100_000 + n));
  /** 18 KB: long texts first, and most of the lines behind them. */
  const NOTES = `{"n":1,"notes":${list(60, (n) => `${n} `.padEnd(170, 'x'))},"values":${values(1_500)}}`;
  const COMMENTS = `{"n":1,"comments":${list(16, (n) => `${n} `.padEnd(170, 'x'))},"values":${values(1_200)}}`;
  const DENSE = `{"n":1,"values":${values(1_500)}}`;
  const THIN = list(40, (n) => `${n} `.padEnd(170, 'x'));

  interface Step {
    /** How far the thumb has gone, how far the view has, and how far the two are apart now. */
    readonly thumb: number;
    readonly view: number;
    readonly off: number;
    readonly record: number;
  }
  /** Turns the wheel until the end. `linesOf`: how many lines each record really has. */
  async function goDown(
    shown: Shown,
    lines: number | (() => number),
    linesOf: (n: number) => number,
    count: number,
  ) {
    const above = [0];
    for (let n = 0; n < count; n++) above.push((above[n] as number) + linesOf(n));
    const truth = () => {
      const number = shown.view.top?.record.number as number;
      return ((above[number - 1] as number) + shown.anchor().line) / ((above[count] as number) - VIEW);
    };
    const steps: Step[] = [];
    let [bar, view] = [place(shown), truth()];
    for (let i = 0; i < 3_000 && place(shown) < 1; i++) {
      shown.wheel((typeof lines === 'number' ? lines : lines()) * LINE);
      await settled(shown);
      const now = [place(shown), truth()] as const;
      const record = shown.view.top?.record.number as number;
      steps.push({ thumb: now[0] - bar, view: now[1] - view, off: Math.abs(now[0] - now[1]), record });
      [bar, view] = now;
    }
    expect(place(shown)).toBe(1);
    return steps;
  }
  async function expanded(texts: string[]): Promise<Shown> {
    const shown = await show({ samples: [fileOf(texts)] });
    await until(() => Boolean(shown.place().windows?.all), 'all of them');
    shown.session.foldAll(true, 9);
    await settled(shown);
    return shown;
  }
  /** `{`, `n`, two lists with their brackets, `}`. */
  const linesIn = (text: string) => (JSON.stringify(JSON.parse(text), null, 1).match(/\n/g)?.length ?? 0) + 1;

  it.each([
    ['notes and values', NOTES, 230],
    ['notes and values, fast', NOTES, 545],
    ['comments and values', COMMENTS, 230],
    ['comments and values, fast', COMMENTS, 1_900],
  ])(
    'in equal records, all expanded: %s',
    async (_, text, lines) => {
      const count = 40;
      const shown = await expanded(Array(count).fill(text));
      const steps = await goDown(shown, lines, () => linesIn(text), count);
      for (const { thumb, view, off, record } of steps) {
        expect(thumb).toBeGreaterThan(0);
        expect(thumb).toBeLessThan(3 * view + 0.01);
        if (record > 10) expect(off).toBeLessThan(0.04);
      }
    },
    60_000,
  );

  it('one line up moves it by less than a point', async () => {
    const shown = await expanded(Array(60).fill(NOTES));
    for (let i = 0; i < 12; i++) await wheel(shown, 545);
    const before = place(shown);
    await wheel(shown, -1);
    expect(place(shown)).toBeLessThan(before);
    expect(place(shown)).toBeGreaterThan(before - 0.01);
    for (let i = 0; i < 200 && place(shown) > 0; i++) {
      const last = place(shown);
      await wheel(shown, -545);
      expect(place(shown)).toBeLessThan(last);
    }
    expect(place(shown)).toBe(0);
  }, 60_000);

  it('when half of the records are collapsed', async () => {
    const shown = await expanded(Array(60).fill(NOTES));
    const { folds, windows } = shown.place();
    shown.view.update(() => {
      windows?.all?.forEach(({ id }, n) => {
        if (n % 2) folds.setOpen(id, [], false);
      });
    });
    await settled(shown);
    const steps = await goDown(shown, 300, (n) => (n % 2 ? 1 : linesIn(NOTES)), 60);
    for (const { thumb, view, off, record } of steps) {
      expect(thumb).toBeGreaterThan(0);
      expect(thumb).toBeLessThan(3 * view + 0.01);
      if (record > 20) expect(off).toBeLessThan(0.05);
    }
  }, 60_000);

  it.each([
    ['many lines behind few', (n: number) => (n < 15 ? THIN : DENSE)],
    ['few lines behind many', (n: number) => (n < 4 ? DENSE : THIN)],
  ])(
    'when the first records are quite unlike the rest: %s',
    async (_, textOf) => {
      const shown = await expanded(Array.from({ length: 40 }, (_, n) => textOf(n)));
      // Slowly over the short ones, so that each is read when one comes to it.
      const next = () => (textOf((shown.view.top?.record.number as number) - 1) === THIN ? 15 : 300);
      const steps = await goDown(shown, next, (n) => linesIn(textOf(n)), 40);
      expect(steps.length).toBeGreaterThan(60);
      // A quick turn passes several records before their text is here, and the thumb goes with it.
      for (const { thumb, view } of steps) {
        expect(thumb).toBeGreaterThan(0);
        expect(thumb).toBeLessThan(4 * view + 0.03);
      }
    },
    60_000,
  );

  it('after a jump the texts that come set the true place, until the user scrolls', async () => {
    const shown = await expanded([...Array(10).fill(THIN), ...Array(30).fill(DENSE)]);
    shown.place().windows?.setWhole(false); // so that the texts come after the jump
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await goTo(shown, { number: 25 });
    const before = place(shown);
    shown.backend.release();
    await until(() => !shown.host.querySelector('.k-waiting'), 'the text');
    await settled(shown);
    const now = place(shown);
    expect(Math.abs(now - before)).toBeGreaterThan(0.01);
    await goTo(shown, { number: 25 });
    expect(place(shown)).toBeCloseTo(now, 6);
  }, 30_000);

  it('texts that are here are all counted, over some frames', async () => {
    // Below 4 KiB a record has its whole text at once. Together they are far more than one count reads.
    const dense = `{"values":${values(400)}}`;
    const thin = `{"values":${list(3, () => 'x'.repeat(900))}}`;
    const textOf = (n: number) => (n < 150 ? dense : thin);
    const shown = await expanded(Array.from({ length: 300 }, (_, n) => textOf(n)));
    await new Promise((resolve) => setTimeout(resolve)); // nothing is on its way any more
    await settled(shown);
    await goTo(shown, { fraction: 0.5 });
    const all = 150 * linesIn(dense) + 150 * linesIn(thin);
    const number = shown.view.top?.record.number as number;
    const above = Math.min(150, number - 1) * linesIn(dense) + Math.max(0, number - 151) * linesIn(thin);
    expect(at(above + shown.anchor().line, all)).toBeCloseTo(0.5, 3);
  }, 30_000);

  it('a press on the bar goes from the true place', async () => {
    const texts = [...Array(3).fill(THIN), ...Array(37).fill(DENSE)];
    const shown = await expanded(texts);
    for (let i = 0; i < 12; i++) await wheel(shown, 15);
    const all = texts.reduce((sum, text) => sum + linesIn(text), 0);
    const truth = () => {
      const number = shown.view.top?.record.number as number;
      const above = texts.slice(0, number - 1).reduce((sum, text) => sum + linesIn(text), 0);
      return at(above + shown.anchor().line, all);
    };
    expect(place(shown) - truth()).toBeGreaterThan(0.01);
    pointerOn(shown).press(HEIGHT - 2);
    await settled(shown);
    expect(Math.abs(place(shown) - truth())).toBeLessThan(0.002);
  }, 30_000);

  it('another height of the window sets the true place', async () => {
    const texts = [...Array(3).fill(THIN), ...Array(37).fill(DENSE)];
    const shown = await expanded(texts);
    for (let i = 0; i < 12; i++) await wheel(shown, 15);
    const all = texts.reduce((sum, text) => sum + linesIn(text), 0);
    const truth = (view: number) => {
      const number = shown.view.top?.record.number as number;
      const above = texts.slice(0, number - 1).reduce((sum, text) => sum + linesIn(text), 0);
      return (above + shown.anchor().line) / (all - view);
    };
    expect(place(shown) - truth(VIEW)).toBeGreaterThan(0.01);
    shown.resize({ height: 24 * LINE });
    await settle();
    expect(Math.abs(place(shown) - truth(24))).toBeLessThan(0.002);
    shown.resize({ height: HEIGHT });
  }, 30_000);

  it('records that are new in the list count at once', async () => {
    const shown = await show({ samples: [small(60)] });
    await goTo(shown, { fraction: 0.5 });
    const file = shown.session.files[0]?.info.id as number;
    const after = shown.place().windows?.all?.at(-1)?.id as string;
    for (let n = 0; n < 20; n++) {
      const change = { kind: 'insert' as const, container: [], after, text: '1' };
      await shown.client.request('change.add', { file, change });
    }
    await until(() => shown.place().windows?.all?.length === 80, 'the new ones');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(20 / 60, 6);
  });

  it('a text that comes moves nothing, and a jump goes to the true place', async () => {
    const shown = await expanded([...Array(5).fill(THIN), ...Array(40).fill(DENSE)]);
    shown.backend.reply = ({ op }) => (op === 'record.get' ? 'hold' : undefined);
    await wheel(shown, 25);
    expect(shown.host.querySelector('.k-waiting')).not.toBeNull();
    const before = place(shown);
    shown.backend.release();
    await until(() => !shown.host.querySelector('.k-waiting'), 'the text');
    await settled(shown);
    expect(place(shown)).toBeCloseTo(before, 6);
    await goTo(shown, { fraction: 0.4 });
    expect(place(shown)).toBeCloseTo(0.4, 6);
    const { press, move, release } = pointerOn(shown);
    const room = HEIGHT - shown.thumb().height;
    press(shown.thumb().top + 5);
    move(5 + 0.7 * room);
    await settled(shown);
    release();
    await settled(shown);
    expect(placeOnBar(shown)).toBeCloseTo(0.7, 6);
  }, 30_000);
});
