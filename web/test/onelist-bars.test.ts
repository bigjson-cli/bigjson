// @vitest-environment happy-dom
// What the page says of several files in view: the count in the search field, the status bar, the
// message when nothing matches, and the line between two files.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { FileTab } from '../src/files.ts';
import { buildLayout } from '../src/layout.ts';
import { isGivenUp, Marks } from '../src/marks.ts';
import { mountPanels } from '../src/panels.ts';
import { Session } from '../src/session.ts';
import type { Says } from '../src/tallies.ts';
import type { ServerMessage } from '../src/transport.ts';
import type { Windows } from '../src/windows.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

vi.mock('../src/marks.ts', async (load) => {
  const marks = await load<typeof import('../src/marks.ts')>();
  return { ...marks, isGivenUp: vi.fn(marks.isGivenUp) };
});

let session: Session;
let backend: TestBackend;
const sizes: number[] = [];
beforeEach(async () => {
  giveSizes();
  document.body.replaceChildren();
  // `a` has 3 records, `b` 4 and `c` 5.
  const samples: SampleFile[] = ['a', 'b', 'c'].map((name, at) => ({
    ...fileOf(Array.from({ length: at + 3 }, (_, n) => `{"f":"${name}","n":${n}}`)),
    name: `${name}.jsonl`,
  }));
  // One object, which no list of several files has.
  const [order] = SAMPLE_FILES.filter(({ kind }) => kind === 'json') as [SampleFile];
  samples.push({ ...order, name: 'one.json' });
  backend = new TestBackend(new DemoServer({ samples, sessions: [] }));
  buildLayout(document.body);
  session = new Session(testClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  await session.start();
  await settle();
  sizes.splice(0, 3, ...session.files.map(({ info }) => info.size));
});
afterEach(() => {
  closePages();
  session.client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const file = (at: number) => session.files[at] as FileTab;
const rows = () => [...$('viewport').querySelectorAll<HTMLElement>('.flow .row')];
async function show(...at: number[]): Promise<void> {
  session.choose({ files: at.map((one) => file(one).info.id), before: null, last: null });
  await settle();
}
const said = (id: string) => ($(id).closest('[hidden]') ? null : $(id).textContent);
const nothing = () => {
  const message = $('viewport').querySelector<HTMLElement>('.nothing:not([hidden])');
  const buttons = [...(message?.querySelectorAll<HTMLElement>('button:not([hidden])') ?? [])];
  return message && { text: message.querySelector('span')?.textContent, buttons };
};
const point = async (row: number, type = 'pointermove') => {
  const target = rows()[row]?.querySelector('.code') as Element;
  target.dispatchEvent(new PointerEvent(type, { bubbles: type === 'pointermove' }));
  await settle();
};

it('the count is that of all files in view, and not of the others', async () => {
  await show(0, 1);
  await session.setFilter('n >= 2');
  await settle();
  // 1 of 3 and 2 of 4.
  expect(said('search-count')).toBe('3 match · 42.9%');
  expect(said('st-count')).toBe('3 matches · 42.86%');
  await show(0, 1, 2);
  expect(said('search-count')).toBe('6 match · 50%');
  await show(2);
  expect(said('search-count')).toBe('3 match · 60%');
});

it('as long as a file is not counted it is the number so far', async () => {
  await show(0, 1);
  let isHeld = true;
  const third = file(1).info.id;
  backend.keepsBack = (message: ServerMessage) =>
    isHeld &&
    'ev' in message &&
    message.ev === 'tally.counts' &&
    message.counts.some((one) => one.file === third);
  await session.setFilter('n >= 2');
  await settle();
  expect(said('search-count')).toMatch(/^\d so far$/);
  expect($('search-count').getAttribute('aria-busy')).toBe('true');
  expect(said('st-count')).toMatch(/^Counting… \d+%$/);
  isHeld = false;
  backend.letIn();
  await settle();
  expect(said('search-count')).toBe('3 match · 42.9%');
  expect($('search-count').getAttribute('aria-busy')).toBe('false');
});

it('the facts are the sums', async () => {
  const { formatBytes } = await import('../src/format.ts');
  await show(0, 2);
  expect(said('st-format')).toBe('JSONL');
  expect(said('st-records')).toBe('8 records');
  expect(said('st-size')).toBe(formatBytes((sizes[0] ?? 0) + (sizes[2] ?? 0)));
  expect(said('st-index')).toBe('indexed');
  await show(1);
  expect(said('st-records')).toBe('4 records');
});

it('the place is the record under the mouse with its file, or else the first one', async () => {
  await show(0, 1);
  expect(said('st-position')).toBe('a.jsonl · record 1');
  await point(4);
  expect(said('st-position')).toBe('b.jsonl · record 2');
  $('viewport').dispatchEvent(new PointerEvent('pointerleave'));
  await settle();
  expect(said('st-position')).toBe('a.jsonl · record 1');
  // One file alone is as before.
  await show(1);
  expect(said('st-position')).toMatch(/^Record 1 · /);
});

it('Go to says of which file it is', async () => {
  await show(0, 1);
  $('st-position').click();
  expect(document.querySelector('.goto .form-note')?.textContent).toMatch(
    /^a\.jsonl · A record number up to 3,/,
  );
});

it('without a match it names the files, and offers those that have some', async () => {
  await show(0, 1);
  await session.setFilter('n == 4');
  await until(() => nothing() !== null, 'the message');
  await settle();
  expect(nothing()?.text).toBe('No record matches in these 2 files');
  expect(nothing()?.buttons.map((it) => it.textContent)).toEqual([
    'Look in all files, 1 match',
    'Show all records',
  ]);
  nothing()?.buttons[0]?.focus();
  nothing()?.buttons[0]?.click();
  // The button goes, and the focus goes to the records.
  expect(document.activeElement).toBe($('viewport'));
  await settle();
  expect(document.activeElement).toBe($('viewport'));
  // The object is not among them.
  expect(session.files).toHaveLength(4);
  expect(session.inView.map(({ info }) => info.name)).toEqual(['a.jsonl', 'b.jsonl', 'c.jsonl']);
  expect(nothing()).toBeNull();
  expect(rows()).toHaveLength(1);
  // One file alone offers it, too.
  await show(1);
  expect(nothing()?.text).toBe('No record matches in b.jsonl');
  expect(nothing()?.buttons.map((it) => it.textContent)).toContain('Look in all files, 1 match');
  await session.setFilter('n == 9');
  await settle();
  expect(nothing()?.buttons.map((it) => it.textContent)).toEqual(['Show all records']);
});

it('a line stands between two files, and none above the first', async () => {
  await show(0, 1, 2);
  const starts = () => rows().flatMap((row, at) => (row.classList.contains('file-start') ? [at] : []));
  expect(starts()).toEqual([3, 7]);
  await session.setFilter('n == 2');
  await settle();
  expect(starts()).toEqual([1, 2]);
  await show(1);
  expect(starts()).toEqual([]);
});

it('what was searched is marked in the rows of all files', async () => {
  await show(0, 1, 2);
  // What takes long is marked later, by the marks of each file: these have to see the rows.
  const look = vi.spyOn(Marks.prototype, 'look');
  await session.setSearch('"n":2', { isNow: true });
  await settle();
  const marked = () => rows().map((row) => row.querySelectorAll('mark').length > 0);
  expect(marked()).toEqual([true, true, true]);
  expect(new Set(look.mock.contexts).size).toBe(3);
});

it('Cancel stops the search in all files in view', async () => {
  await show(0, 1);
  await session.setFilter('n >= 2');
  await settle();
  const stops = [0, 1].map((at) => vi.spyOn(file(at).place.windows as Windows, 'stopSearching'));
  vi.spyOn(file(1).place.windows as Windows, 'searching', 'get').mockReturnValue(true);
  session.emit('count');
  // It is offered as long as one of them searches, also when it is not that of the first row.
  expect($('st-cancel').hidden).toBe(false);
  $('st-cancel').click();
  expect(stops.map((stop) => stop.mock.calls.length)).toEqual([1, 1]);
});

it('matches that are not marked are told for each file in view', async () => {
  await show(0, 1);
  await session.setFilter('n >= 2');
  await settle();
  const told = () =>
    [...document.querySelectorAll<HTMLElement>('.st-filter span')].some(
      ({ hidden, textContent }) => !hidden && textContent === 'Some matches are not marked',
    );
  expect(told()).toBe(false);
  vi.mocked(isGivenUp).mockImplementation((filter) => filter === file(1).place.filter);
  session.emit('frame');
  expect(told()).toBe(true);
});

it('when a file cannot be counted it is the sum of the others, without a share', async () => {
  await show(0, 1);
  const { tallies } = session;
  await session.setFilter('n >= 2');
  await settle();
  const of = tallies.of.bind(tallies);
  let says: Says = { is: 'failed' };
  vi.spyOn(tallies, 'of').mockImplementation((id) => (id === file(1).info.id ? says : of(id)));
  const count = vi.spyOn(file(1).place, 'count', 'get').mockReturnValue(null);
  const bars = () => {
    session.emit('counts');
    return [said('search-count'), said('st-count')];
  };
  expect(bars()).toEqual(['1 match', '1 match']);
  // Nobody counts it for the list at the side, and its own view is not done.
  says = { is: 'unknown', matched: 0 };
  expect(bars()).toEqual(['1 so far', null]);
  // Its own view has counted it.
  count.mockRestore();
  expect(bars()).toEqual(['3 match · 42.9%', '3 matches · 42.86%']);
});

it('with all lists in view nothing else is offered, also when an object is open', async () => {
  await show(0, 1, 2);
  await session.setFilter('n == 9');
  await until(() => nothing() !== null, 'the message');
  vi.spyOn(session.tallies, 'all', 'get').mockReturnValue({ is: 'known', matched: 7, bytes: 7 });
  session.emit('counts');
  expect(nothing()?.buttons.map((it) => it.textContent)).toEqual(['Show all records']);
  await show(0);
  await until(() => nothing() !== null, 'the message');
  expect(nothing()?.buttons).toHaveLength(2);
});

it('the focus goes to the records when the button goes by itself', async () => {
  await show(0, 1);
  await session.setFilter('n == 4');
  await until(() => nothing()?.buttons.length === 2, 'the message');
  nothing()?.buttons[0]?.focus();
  // The file with the matches is closed, or changed.
  vi.spyOn(session.tallies, 'all', 'get').mockReturnValue({ is: 'known', matched: 0, bytes: 0 });
  session.emit('counts');
  expect(document.activeElement).toBe($('viewport'));
});
