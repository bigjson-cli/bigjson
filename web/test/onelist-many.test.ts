// @vitest-environment happy-dom
// 128 files in view and a filter with few matches, while they are counted: what was found stays on
// the screen, comes in order, and nothing is asked or drawn more often than it has to be.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { GoTarget } from '../src/session.ts';
import type { ServerMessage } from '../src/transport.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

const FILES = 128;
const RECORDS = 6;
/** How many records of each file match: 0, 1 or 2, and 79 in all. */
const MATCHES = Array.from({ length: FILES }, (_, at) => (at % 8 === 3 ? 2 : at % 8 < 3 ? 1 : 0)).map(
  (count, at) => (at === 64 ? 0 : count),
);

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const SAMPLES: SampleFile[] = MATCHES.map((count, at) => ({
  ...fileOf(Array.from({ length: RECORDS }, (_, n) => `{"f":${at},"n":${n},"hit":${n < count}}`)),
  name: `part-${String(at).padStart(3, '0')}.jsonl`,
}));
/** `3.1`: the second record of the fourth file. */
const ALL = MATCHES.flatMap((count, at) => Array.from({ length: count }, (_, n) => `${at}.${n}`));

const rowsOf = (shown: Shown) =>
  shown.texts().map((text) => {
    const [, file, n] = /"f":\s*(\d+).*"n":\s*(\d+)/.exec(text) ?? [];
    return file ? `${file}.${n}` : text;
  });
/** Those with at least a pixel in the view: what a person sees. */
function seen(shown: Shown): string[] {
  const texts = rowsOf(shown);
  return shown.rows().flatMap((_, at) => {
    const y = shown.y(shown.line(at));
    return y + LINE > 1 && y < shown.host.clientHeight - 1 ? [texts[at] as string] : [];
  });
}

/**
 * All files in view, `from` a place on, and nothing of them counted: `count` tells the page so many
 * more files in the order in which it has asked for them. `top`: the place of the file of the first row.
 */
async function filtered(from: GoTarget, height = 20 * LINE) {
  const shown = await showView({ samples: SAMPLES }, { height });
  open.push(shown);
  const { session, backend } = shown;
  await settle();
  const files = session.files.map(({ info }) => info.id);
  session.choose({ files, before: null, last: null });
  await settle();
  session.goTo(from);
  await settle();
  const top = files.indexOf(session.active?.info.id as number);
  backend.keepsBack = (message: ServerMessage) => 'ev' in message && message.ev === 'tally.counts';
  void session.setFilter('hit == true');
  await until(() => backend.count('tally.open') > 0 && session.place?.filter != null, 'the filter');
  await settle();
  const asked = backend.requests('tally.open').at(-1);
  const order = asked?.files.map(({ file }) => files.indexOf(file)) ?? [];
  let told = 0;
  const count = async (more: number) => {
    const counts = order.slice(told, told + more).map((at) => ({
      ...{ file: files[at], rev: 0, matched: MATCHES[at], bytes: 30 * (MATCHES[at] as number) },
      ...{ checked: RECORDS, done: true },
    }));
    told += more;
    backend.push({ ev: 'tally.counts', tally: asked?.id, counts, done: told >= order.length });
    await settle();
  };
  return { shown, top, order, count };
}

it('has the matches of the case that was seen', () => {
  expect(ALL).toHaveLength(79);
});

it('what was found stays on the screen when one scrolls on, and nothing flies by later', async () => {
  const { shown, count } = await filtered('first');
  await count(8);
  const found = ALL.filter((key) => Number.parseInt(key, 10) < 8);
  expect(rowsOf(shown)).toEqual(expect.arrayContaining(found));
  let now = performance.now();
  vi.spyOn(performance, 'now').mockImplementation(() => now);
  for (let turn = 0; turn < 10; turn++) {
    shown.wheel(20 * LINE);
    await settle();
    expect(seen(shown)).not.toEqual([]);
  }
  const before = seen(shown);
  // Nobody scrolls any more, and nothing new has come for a while.
  now += 1_000;
  shown.resize({});
  await settle();
  expect(seen(shown)).toEqual(before);
  // What is found then comes below, and moves nothing.
  const top = shown.anchor();
  for (let turn = 0; turn < 15; turn++) {
    await count(8);
    expect(shown.anchor()).toEqual(top);
    const rows = seen(shown);
    expect(rows.slice(0, before.length)).toEqual(before);
    expect(rows).toEqual(ALL.slice(ALL.indexOf(rows[0] as string)).slice(0, rows.length));
  }
  expect(seen(shown)).toHaveLength(20);
});

/** A clock that stands still until the test moves it on. */
function clock() {
  let now = performance.now();
  vi.spyOn(performance, 'now').mockImplementation(() => now);
  return (ms: number) => {
    now += ms;
  };
}

it('the whole way is gone when the matches come at once', async () => {
  const { shown, count } = await filtered('first');
  await count(8);
  clock();
  shown.wheel(10 * LINE);
  await settle();
  await count(40);
  expect(seen(shown)).toEqual(ALL.slice(10, 30));
});

it('the rest of the way ends soon after the last move, however fast matches come', async () => {
  const { shown, count } = await filtered('first');
  await count(40);
  await until(() => seen(shown).length === 20, 'a full screen');
  const goOn = clock();
  shown.wheel(3_000);
  const tops: (string | undefined)[] = [];
  for (let turn = 0; turn < 12; turn++) {
    await settle();
    goOn(100);
    await count(8);
    tops.push(seen(shown)[0]);
  }
  // It goes on for 150 ms.
  expect(tops[0]).toBe(ALL[10]);
  for (const top of tops) expect(top).toBe(ALL[10]);
});

it.each([
  ['a move the other way', (shown: Shown) => shown.wheel(-2 * LINE)],
  ['a key that goes to a line', (shown: Shown) => shown.key('ArrowDown')],
  ['a jump', (shown: Shown) => shown.key('Home')],
])('%s ends the rest of the way at once', async (_, act) => {
  const { shown, count } = await filtered('first');
  await count(40);
  await until(() => seen(shown).length === 20, 'a full screen');
  clock();
  shown.wheel(3_000);
  await settle();
  act(shown);
  await settle();
  const top = ALL.indexOf(seen(shown)[0] as string);
  for (let turn = 0; turn < 5; turn++) {
    await count(8);
    expect(ALL.indexOf(seen(shown)[0] as string)).toBe(top);
  }
});

it('in several files, too, a row says what was found behind its end', async () => {
  const wide = 'x'.repeat(300);
  const samples = ['a', 'b'].map((name) => ({
    ...fileOf([`{"f":"${name}","text":"${wide}needle"}`]),
    name: `${name}.jsonl`,
  }));
  const shown = await showView({ samples });
  open.push(shown);
  const { session } = shown;
  session.choose({ files: session.files.map(({ info }) => info.id), before: null, last: null });
  await settle();
  const box = { top: 0, left: 0, right: 800, width: 800, height: LINE } as DOMRect;
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue(box);
  // Where the letters of the match stand: far to the right of the page.
  vi.spyOn(Range.prototype, 'getBoundingClientRect').mockReturnValue({ left: 2_000, width: 50 } as DOMRect);
  void session.setSearch('needle');
  await until(() => shown.host.querySelectorAll('.found-at').length === 2, 'what was found');
});

it('one in the middle of the files gets the matches around that place first', async () => {
  const { shown, top, order, count } = await filtered({ fraction: 0.5 });
  expect(top).toBeGreaterThan(50);
  expect(order.slice(0, 3)).toEqual([top, top + 1, top + 2]);
  expect(order[FILES - top]).toBe(top - 1);
  expect(order.toSorted((a, b) => a - b)).toEqual(Array.from({ length: FILES }, (_, at) => at));
  await count(40);
  const from = ALL.findIndex((key) => Number.parseInt(key, 10) >= top);
  expect(seen(shown)).toEqual(ALL.slice(from, from + 20));
});

it('one at the end of the files gets the last matches first', async () => {
  const { shown, top, order, count } = await filtered('last');
  expect(top).toBeGreaterThan(120);
  expect(order[0]).toBe(top);
  expect(order.indexOf(top - 1)).toBe(FILES - top);
  await count(40);
  expect(seen(shown)).toEqual(ALL.slice(-20));
});

it('the files that fill the screen are opened together, and each of them once', async () => {
  const { shown, count } = await filtered('first', 60 * LINE);
  const { backend } = shown;
  const views = () => backend.requests('view.open').filter(({ spec }) => spec).length;
  await count(FILES);
  await until(() => seen(shown).length === 60, 'a full screen');
  await settle();
  expect(seen(shown)).toEqual(ALL.slice(0, 60));
  const files = new Set(ALL.slice(0, 60).map((key) => Number.parseInt(key, 10))).size;
  expect(views()).toBeLessThanOrEqual(files + 1 + 8);
});

it('each row is looked at for its marks once in a frame, and not once for each file', async () => {
  const { shown, count } = await filtered('first');
  // One that is never ready: the marks wait for it.
  vi.stubGlobal(
    'Worker',
    class {
      terminate(): void {}
    },
  );
  await count(FILES);
  const all = Element.prototype.querySelectorAll;
  let [looked, frames] = [0, 0];
  vi.spyOn(Element.prototype, 'querySelectorAll').mockImplementation(function (this: Element, what: string) {
    const found = all.call(this, what);
    if (what.includes('data-path')) looked += found.length;
    if (what === '.row' && this.matches('.flow')) frames += 1;
    return found as NodeListOf<Element>;
  });
  void shown.session.setFilter('hit == true and $raw matches /hit/');
  await until(() => shown.session.place?.filter?.text.includes('matches') === true, 'the filter');
  await settle();
  await count(0);
  [looked, frames] = [0, 0];
  shown.resize({});
  await settle();
  const marked = shown.rows().flatMap((row) => [...all.call(row, '[data-path], .raw')]).length;
  expect(marked).toBeGreaterThan(0);
  expect(frames).toBeGreaterThan(0);
  expect(looked).toBe(marked * frames);
});

it('in one file, too, what was found stays while more is looked for', async () => {
  const sample = fileOf(Array.from({ length: 1_000 }, (_, n) => `{"f":0,"n":${n}}`));
  const shown = await showView({ samples: [sample] });
  open.push(shown);
  const { session, backend } = shown;
  // The first window comes, and behind it the search finds nothing.
  backend.reply = (message) =>
    message.op === 'view.window' && 'id' in message.from
      ? { records: [], end: 'pending', checked: 100, rev: 0 }
      : undefined;
  await session.setFilter('n >= 0');
  await until(() => seen(shown).length === 20, 'the matches');
  for (let turn = 0; turn < 30; turn++) {
    shown.wheel(20 * LINE);
    await settle();
    expect(seen(shown).length).toBeGreaterThanOrEqual(20);
  }
  const last = session.place?.windows?.records.at(-1);
  expect(seen(shown).at(-1)).toBe(`0.${(last?.number ?? 0) - 1}`);
});

it('while it is counted each place is reached: End, a jump back, and the rest of the way once it is there', async () => {
  const { shown, order, count } = await filtered('first');
  await count(8);
  for (let turn = 0; turn < 5; turn++) {
    shown.wheel(20 * LINE);
    await settle();
  }
  await count(40);
  shown.key('End');
  await count(order.length);
  await until(() => seen(shown).at(-1) === ALL.at(-1), 'the last match');
  shown.key('Home');
  await until(() => seen(shown)[0] === ALL[0] && seen(shown).length === 20, 'the first matches');
  const reached = new Set(seen(shown));
  for (let turn = 0; turn < 60 && !reached.has(ALL.at(-1) as string); turn++) {
    shown.wheel(5 * LINE);
    await settle();
    for (const key of seen(shown)) reached.add(key);
  }
  expect([...reached]).toEqual(ALL);
});

it('scrolling to other files while they are counted does not begin the count anew', async () => {
  const { shown, count } = await filtered('first');
  const { backend, session } = shown;
  await count(40);
  const before = backend.count('tally.open');
  const { active } = session;
  shown.wheel(10 * LINE);
  await settle();
  await count(40);
  expect(session.active).not.toBe(active);
  expect(backend.count('tally.open')).toBe(before);
});

it('while the last file is still looked through, the one before it is not opened', async () => {
  const samples = ['a', 'b'].map((name, file) => ({
    ...fileOf(Array.from({ length: 1_000 }, (_, n) => `{"f":${file},"n":${n}}`)),
    name: `${name}.jsonl`,
  }));
  const shown = await showView({ samples });
  open.push(shown);
  const { session, backend } = shown;
  const [a, b] = session.files.map(({ info }) => info.id);
  session.choose({ files: session.files.map(({ info }) => info.id), before: null, last: null });
  await settle();
  session.goTo({ fraction: 0.75 });
  await settle();
  expect(session.active?.info.id).toBe(b);
  // The first window comes, and behind it the search goes on.
  backend.reply = (message) =>
    message.op === 'view.window' && !message.inclusive
      ? { records: [], end: 'pending', checked: 100, rev: 0 }
      : undefined;
  await session.setFilter('n >= 0');
  await until(() => session.place?.windows?.records.length === 200, 'the first window');
  await settle();
  expect(seen(shown)).toHaveLength(20);
  const opened = backend.requests('view.open').filter(({ spec }) => spec);
  expect(opened.map(({ file }) => file)).toContain(b);
  expect(opened.map(({ file }) => file)).not.toContain(a);
});
