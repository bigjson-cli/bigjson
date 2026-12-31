// @vitest-environment happy-dom
// A walk in random order over short lists with expanded records. Whatever is done, the thumb is at
// the true place after it, and scrolling moves it the way of the step. `BIGJSON_SEED` begins at
// another seed, and `BIGJSON_RUNS` says how many are walked.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { FileTab } from '../src/files.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const RUNS = Number(process.env.BIGJSON_RUNS ?? 8);
const FIRST = Number(process.env.BIGJSON_SEED ?? 1);
const STEPS = 22;

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** mulberry32: the same numbers for the same seed. */
function randomFrom(seed: number): (below: number) => number {
  let state = seed * 2_654_435_761;
  return (below) => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), state | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) % below;
  };
}

const notes = JSON.stringify(Array.from({ length: 10 }, (_, n) => `${n} `.padEnd(170, 'x')));
const values = JSON.stringify(Array.from({ length: 500 }, (_, n) => 1_000 + n));
/** Its text is not sent whole with the list, and its start says little of the lines behind it. */
const long = (n: number) => `{"n":${n},"notes":${notes},"values":${values}}`;
/** Texts of very different lengths, which wrap into so many lines. All of them come at once. */
const uneven = (n: number) => `{"n":${n},"notes":"${'x'.repeat((n * 37) % 900)}"}`;

type Make = (n: number) => string;
const listOf = (count: number, make: Make, name: string): SampleFile => ({
  ...fileOf(Array.from({ length: count }, (_, n) => make(n + 1))),
  name,
});

const place = ({ view }: Shown) => view.top?.fraction ?? Number.NaN;

/** Waits until nothing is on its way any more. */
async function allCome(shown: Shown): Promise<void> {
  let before = '';
  await until(() => !shown.host.querySelector('.k-waiting'), 'the texts');
  for (let quiet = 0; quiet < 3; ) {
    await new Promise((resolve) => setTimeout(resolve, 4));
    await settle();
    const { sent } = shown.backend;
    const now = `${sent.length} ${place(shown)} ${JSON.stringify(shown.place().anchor)}`;
    quiet = now === before && !shown.host.querySelector('.k-waiting') ? quiet + 1 : 0;
    before = now;
  }
}

/**
 * Goes to the line that is at the top, as somebody would who knows its number, and gives the place.
 * `null`: with `Wrap`, how far that is below the start of the record is only known near it.
 */
async function placeByGoTo(shown: Shown, heightOf: (row: HTMLElement) => number): Promise<number | null> {
  const { line, px } = shown.anchor();
  shown.session.goTo({ number: shown.view.top?.record.number as number });
  await allCome(shown);
  const isWrapped = shown.host.classList.contains('wrap');
  if (isWrapped && line >= shown.rows().length) return null;
  const above = isWrapped
    ? shown
        .rows()
        .slice(0, line)
        .reduce((sum, row) => sum + heightOf(row), 0)
    : line * LINE;
  if (above + px > 0) shown.wheel(above + px);
  await allCome(shown);
  return place(shown);
}

const recordsOf = ({ session }: Shown) =>
  session.inView.flatMap(({ info, place }) =>
    (place.windows?.all ?? []).map(({ id }) => ({ file: info.id, id })),
  );
function isAtFirstLine(shown: Shown): boolean {
  const { id, file = recordsOf(shown)[0]?.file } = shown.line(0);
  const first = recordsOf(shown)[0];
  return first?.id === id && first.file === file && shown.anchor().line === 0 && shown.anchor().px === 0;
}
/** How much of the last line of the list is in sight: nothing is drawn below it, so it is the last row. */
function lastLineShown(shown: Shown): 'none' | 'part' | 'whole' {
  const row = shown.line(shown.rows().length - 1);
  const last = recordsOf(shown).at(-1);
  if (!last || row.id !== last.id || (row.file ?? last.file) !== last.file || row.path.length > 0)
    return 'none';
  const { height } = (shown.rows().at(-1) as HTMLElement).getBoundingClientRect();
  const y = shown.y(row);
  if (y >= shown.host.clientHeight) return 'none';
  return y + height <= shown.host.clientHeight ? 'whole' : 'part';
}

const seeds = Array.from({ length: RUNS }, (_, n) => FIRST + n);
it.each(seeds)(
  'the thumb is at the true place after each step: seed %i',
  async (seed) => {
    const random = randomFrom(seed);
    const make = seed % 2 ? long : uneven;
    const heightOf = (row: HTMLElement) =>
      row.classList.contains('k-editor')
        ? 9 * LINE
        : document.querySelector('.wrap')
          ? LINE * Math.max(1, Math.ceil((row.textContent?.length ?? 0) / 100))
          : LINE;
    const samples = [listOf(60, make, 'a.jsonl'), listOf(20, make, 'b.jsonl')];
    const delay = () => random(9); // answers come late, and in another order
    const shown = await showView({ samples, delay }, { height: 20 * LINE, heightOf });
    open.push(shown);
    await drawn(shown);
    const { session } = shown;
    const element = document.createElement('textarea');
    session.attachEditors({ editor: { element: () => element } } as never);
    const own = () => session.files[0] as FileTab;
    const done: string[] = [];
    const told = () => `seed ${seed}: ${done.join(', ')}`;

    const isTrue = async () => {
      await allCome(shown);
      // In an object, and in bytes, there is another rule. At the end the thumb says that it is there.
      const before = place(shown);
      if (shown.thumb().isHidden) return;
      if (lastLineShown(shown) === 'whole') {
        expect(before, told()).toBe(1);
        return;
      }
      if (isAtFirstLine(shown)) {
        expect(before, told()).toBe(0);
        return;
      }
      const after = await placeByGoTo(shown, heightOf);
      if (after !== null && lastLineShown(shown) === 'none')
        expect(Math.abs(after - before), `${told()}: ${before}, right is ${after}`).toBeLessThan(0.005);
    };
    const choose = (files: FileTab[]) =>
      session.choose({ files: files.map(({ info }) => info.id), before: null, last: null });

    const steps: Record<string, () => unknown> = {
      'filter, some': () => session.setFilter(`n < ${30 + random(20)}`),
      'filter, all': () => session.setFilter('n >= 0'),
      'no filter': () => session.setFilter(''),
      'search, all': () => session.setSearch('notes', { isNow: true }),
      'no search': () => session.setSearch('', { isNow: true }),
      reload: async () => {
        const { root } = shown.backend.server.file(own().info.id);
        const count = root.count + random(11) - 5;
        shown.backend.server.rewrite(own().info.id, listOf(count, make, 'a.jsonl'));
        await session.reload(own());
      },
      'fold one': () => {
        const { id } = shown.line(0);
        const isOpen = shown.place().folds.isOpen(id, []);
        session.toggleFold({ id, key: '[]', path: [], kind: isOpen ? 'open' : 'compact' });
      },
      // As a click on a vertical line does it: before the next frame.
      'fold one and move': () => {
        steps['fold one']?.();
        shown.wheel((random(40) - 20) * LINE);
      },
      'expand all': () => session.foldAll(true, 9),
      'one level': () => session.foldAll(true, 1),
      'collapse all': () => session.foldAll(false),
      'go to a record': () => session.goTo({ number: 1 + random(20) }),
      'two files': () => choose([...session.files]),
      'one file': () => choose([own()]),
      wrap: () => session.toggleLook('wrap'),
      height: () => shown.resize({ height: (12 + random(16)) * LINE }),
      'delete and undo': async () => {
        const change = { kind: 'delete' as const, container: [], id: shown.line(0).id };
        const file = session.active?.info.id as number;
        await shown.client.request('change.add', { file, change });
        await isTrue();
        await shown.client.request('change.undo', { file });
      },
      'zoom and back': async () => {
        session.zoomIn({ ...shown.line(0), path: [], key: '[]', kind: 'folded' });
        await until(() => shown.place().path.length > 0, 'the record');
        await allCome(shown);
        session.up();
        await until(() => shown.place().path.length === 0, 'the list');
      },
      'the editor and Cancel': async () => {
        if (session.inView.length > 1) return;
        session.changes.openEditor(shown.line(0).id, '{}', false);
        await isTrue();
        session.changes.closeEditor();
      },
    };
    session.foldAll(true, 9);
    await allCome(shown);
    session.goTo({ number: 30 });
    await isTrue();
    const names = Object.keys(steps);
    for (let step = 0; step < STEPS; step++) {
      if (random(3) === 0) {
        const lines = (1 + random(random(2) ? 5 : 400)) * (random(2) ? 1 : -1);
        done.push(`wheel ${lines}`);
        const before = place(shown);
        shown.wheel(lines * LINE);
        await allCome(shown);
        const now = place(shown);
        const isAtEnd = lines > 0 ? now === 1 : now === 0;
        const isItsWay = lines > 0 ? now > before : now < before;
        expect(isAtEnd || isItsWay, `${told()}: ${before} -> ${now}`).toBe(true);
        continue;
      }
      const name = names[random(names.length)] as string;
      done.push(name);
      await steps[name]?.();
      await isTrue();
    }
    for (const [target, at] of [
      ['first', 0],
      ['last', 1],
    ] as const) {
      session.goTo(target);
      await allCome(shown);
      // Where all of it fits, it is at its start.
      if (!shown.thumb().isHidden) expect(place(shown), told()).toBe(at);
    }
  },
  60_000,
);
