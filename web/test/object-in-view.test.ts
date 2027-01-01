// @vitest-environment happy-dom
// A file that is one object, in view together with others: its rows are its keys, what one does with
// a row goes by the kind of its file, and the bars count records as soon as one file is a list.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { viewAll, viewOnly } from '../src/chosen.ts';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { FileTab, LineRef } from '../src/files.ts';
import { formatBytes } from '../src/format.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import type { OpenFile } from '../src/protocol/index.ts';
import { Session } from '../src/session.ts';
import * as banners from '../src/texts/banners.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

const list = (name: string, count: number): SampleFile => ({
  ...fileOf(Array.from({ length: count }, (_, n) => `{"n":${n},"to":"/${name}/${n}"}`)),
  name: `${name}.jsonl`,
});
const object = (name: string, members: Record<string, unknown>): SampleFile => ({
  ...{ dir: '/', name: `${name}.json`, kind: 'json', sizeLabel: '' },
  content: Object.entries(members).map(([key, value]) => ({ key, value: JSON.stringify(value) })),
});
/** Two keys, and one of them is a list. */
const REDIRECTS = object('redirects', { total: 3, moved: [{ to: '/a' }, { to: '/b' }, { to: '/c' }] });
const EXPORTS = list('exports', 4);
const PLANS = object('plans', { gold: { to: '/gold' }, free: { to: '/free' }, total: 9 });

let session: Session;
let backend: TestBackend;
beforeEach(giveSizes);
afterEach(() => {
  closePages();
  session.client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

async function open(...samples: SampleFile[]): Promise<void> {
  document.body.replaceChildren();
  backend = new TestBackend(new DemoServer({ samples, sessions: [] }));
  buildLayout(document.body);
  session = new Session(testClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  await session.start();
  await settle();
}
const file = (at: number) => session.files[at] as FileTab;
async function show(...at: number[]): Promise<void> {
  session.choose({ files: at.map((one) => file(one).info.id), before: null, last: null });
  await settle();
}
const inView = () => session.inView.map(({ info }) => info.name);
const rows = () => [...$('viewport').querySelectorAll<HTMLElement>('.flow .row')];
const codes = () =>
  rows().map((row) => row.querySelector('.code')?.textContent?.replaceAll('\u00a0', ' ') ?? '');
const numbers = () => rows().map((row) => row.querySelector('.num')?.textContent ?? '');
const starts = () => rows().flatMap((row, at) => (row.classList.contains('file-start') ? [at] : []));
const line = (row: number) => session.view.lineAt(rows()[row] as Element) as LineRef;
const said = (id: string) => ($(id).closest('[hidden]') ? null : $(id).textContent);
const field = () => ($('search') as HTMLInputElement).placeholder;
const click = async (element: Element | null | undefined) => {
  if (!element) throw new Error('nothing to click on');
  element.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 }));
  await settle();
};
const press = async (key: string) => {
  $('viewport').dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  await settle();
};
const point = async (row: number) => {
  const target = rows()[row]?.querySelector('.code') as Element;
  target.dispatchEvent(new PointerEvent('pointermove', { bubbles: true }));
  await settle();
};
async function select(row: number): Promise<void> {
  session.view.select?.(line(row));
  session.view.focus();
  await settle();
}
const action = (name: string) =>
  $('viewport').querySelector<HTMLElement>(`.row-actions [aria-label="${name}"]`);
const marks = () => rows().map((row) => [...row.querySelectorAll('.code mark')].map((it) => it.textContent));
const listedLines = () =>
  [...document.querySelectorAll('#files .listed')].map((row) =>
    [...row.querySelectorAll('small')].map((it) => it.textContent),
  );

describe('the rows', () => {
  it('of an object are its keys with its own numbers, as when it is alone, and a line parts the files', async () => {
    await open(EXPORTS, REDIRECTS, PLANS);
    const alone: string[][][] = [];
    for (const at of [0, 1, 2]) {
      await show(at);
      alone.push([codes(), numbers()]);
    }
    expect(alone[1]).toEqual([
      ['"total": 3', expect.stringContaining('"moved": [')],
      ['1', '2'],
    ]);
    await show(0, 1, 2);
    expect(codes()).toEqual(alone.flatMap(([text = []]) => text));
    expect(numbers()).toEqual(alone.flatMap(([, number = []]) => number));
    expect(starts()).toEqual([4, 6]);
  });

  it('expand, collapse and copy by their file', async () => {
    await open(EXPORTS, REDIRECTS);
    await show(0, 1);
    const closed = codes();
    await click(rows()[5]?.querySelector('.fold'));
    expect(codes()[5]).toMatch(/^"moved": \[/);
    expect(rows().length).toBeGreaterThan(closed.length);
    expect(line(5)).toMatchObject({ file: 2, kind: 'open', path: [] });
    await press('ArrowLeft');
    await click(rows()[5]?.querySelector('.fold'));
    expect(codes()).toEqual(closed);
    const copy = vi.spyOn(session, 'copyText').mockResolvedValue();
    await select(4);
    await click(action('More'));
    const [path] = document.querySelectorAll<HTMLElement>('.popover .menu .item');
    expect(path?.textContent).toContain('total');
    await click(path);
    expect(copy).toHaveBeenCalledWith('total');
  });

  it('a list too long for its row says how many items it has, also below another file', async () => {
    const long = {
      ...REDIRECTS,
      content: [
        { key: 'total', value: '3' },
        { key: 'moved', value: { count: 60_000, recordBytes: 40, make: () => ({ text: '1', valid: true }) } },
      ],
    } as SampleFile;
    await open(EXPORTS, long);
    await show(1);
    const alone = codes();
    expect(alone[1]).toContain('60,000 items');
    await open(EXPORTS, long);
    await show(0, 1);
    expect(codes().slice(4)).toEqual(alone);
  });
});

describe('a key of an object', () => {
  it('is zoomed into alone, and the files come back', async () => {
    await open(EXPORTS, REDIRECTS);
    await show(0, 1);
    session.zoomIn(line(5));
    await settle();
    expect([inView(), session.place?.path.length, said('place-line')]).toEqual([
      ['redirects.json'],
      1,
      expect.stringContaining('moved'),
    ]);
    session.up();
    await settle();
    expect([inView(), said('place-line')]).toEqual([['exports.jsonl', 'redirects.json'], null]);
  });

  it('is a field to search in, and in a list the field with its name', async () => {
    await open(list('exports', 2), object('one', { to: '/exports/1', other: '/exports/1' }));
    await show(0, 1);
    await select(2);
    await click(action('Search in to'));
    await session.setSearch('exports/1', { isNow: true });
    await settle();
    expect(session.place?.searchIn).toEqual({ key: 'to' });
    expect(codes()).toEqual(['{"n":1,"to":"/exports/1"}', '"to": "/exports/1"']);
    expect(marks()).toEqual([['exports/1'], ['exports/1']]);
    expect(session.tallies.all).toMatchObject({ is: 'known', matched: 2 });
    expect(said('search-count')).toBe('2 match · 50%');
  });

  it('a value of a list that is searched in is a path in the object', async () => {
    await open(list('exports', 2), PLANS);
    await show(0, 1);
    await session.setSearch('/', { isNow: true, searchIn: { path: 'to' } });
    await settle();
    expect(numbers()).toEqual(['1', '2', '1', '2']);
    expect(session.tallies.all).toMatchObject({ is: 'known', matched: 4 });
  });

  it('is gone to by its number while its file has the first row', async () => {
    await open(REDIRECTS, EXPORTS);
    await show(0, 1);
    session.goTo({ number: 2 });
    await settle();
    expect(session.view.current).toMatchObject({ file: 1, id: line(1).id });
  });
});

describe('the bars', () => {
  it('count records as soon as one file is a list, and keys when all are objects', async () => {
    await open(EXPORTS, REDIRECTS, PLANS);
    await show(0, 1);
    expect([said('st-records'), field()]).toEqual(['6 records', viewBar.search]);
    expect($('search').getAttribute('aria-label')).toBe(viewBar.searchName);
    await show(1, 2);
    expect([said('st-records'), field()]).toEqual(['5 keys', viewBar.searchInObject]);
    expect($('search').getAttribute('aria-label')).toBe(viewBar.searchInObject);
    // The object has the first row, and a list is below it.
    await open(REDIRECTS, EXPORTS);
    await show(0, 1);
    expect([session.active?.info.name, said('st-records'), field()]).toEqual([
      'redirects.json',
      '6 records',
      viewBar.search,
    ]);
    await show(0);
    expect([said('st-records'), field()]).toEqual(['2 keys', viewBar.searchInObject]);
  });

  it('name the place of the row by its file', async () => {
    await open(EXPORTS, REDIRECTS);
    await show(0, 1);
    expect(said('st-position')).toBe('exports.jsonl · record 1');
    await point(5);
    expect(said('st-position')).toBe('redirects.json · key number 2');
    await point(3);
    expect(said('st-position')).toBe('exports.jsonl · record 4');
  });

  it('have no line of the place while several files are in view', async () => {
    await open(REDIRECTS, EXPORTS);
    expect(said('place-line')).toContain('redirects.json');
    await show(0, 1);
    expect(said('place-line')).toBeNull();
    await show(0);
    expect(said('place-line')).toContain('redirects.json');
  });

  it('say the matches of each file and of all', async () => {
    await open(EXPORTS, REDIRECTS);
    await show(0, 1);
    await session.setSearch('/', { isNow: true });
    await settle();
    const sizes = session.files.map(({ info }) => formatBytes(info.size));
    const [all, records, keys] = listedLines();
    expect(all?.[0]).toMatch(/^5 match · /);
    expect(all?.[1]).toMatch(/^6 records · /);
    expect(records).toEqual([expect.stringMatching(/^4 match · /), `4 records · ${sizes[0]}`]);
    expect(keys).toEqual([expect.stringMatching(/^1 match · /), `2 keys · ${sizes[1]}`]);
    expect([said('search-count'), said('st-count')]).toEqual(['5 match · 83.3%', '5 matches · 83.33%']);
  });

  it('the fields are those of the values of its keys, together with the list', async () => {
    await open(EXPORTS, PLANS);
    const fields = () => [...document.querySelectorAll('#fields .path')].map((it) => it.textContent);
    await show(1);
    expect(fields()).toEqual(['gold', 'free', 'total']);
    await show(0, 1);
    await until(() => session.fields.profile !== null, 'the fields');
    await settle();
    expect(document.querySelector('.fields-head h2')?.textContent).toBe('Fields of 2 files');
    expect(fields().toSorted()).toEqual(['n', 'to']);
  });
});

describe('without a match', () => {
  it('the message is about all files in view, and `Look in all files` counts and shows every file', async () => {
    await open(EXPORTS, PLANS, REDIRECTS);
    await show(0, 2);
    await session.setSearch('gold', { isNow: true });
    await settle();
    const message = () => $('viewport').querySelector<HTMLElement>('.nothing:not([hidden])');
    expect(message()?.textContent).toContain(viewBar.noMatchInFiles(2));
    const button = [...(message()?.querySelectorAll('button') ?? [])].find(
      ({ textContent }) => textContent === viewBar.lookInAll(1),
    );
    await click(button);
    expect(inView()).toEqual(['exports.jsonl', 'plans.json', 'redirects.json']);
    expect(codes()).toEqual([expect.stringMatching(/^"gold": /)]);
    expect(message()).toBeNull();
  });

  it('an empty object beside an empty list is not all that is said to be empty', async () => {
    const nothing = () => $('viewport').querySelector('.nothing:not([hidden]) span')?.textContent;
    await open(object('left', {}), object('right', {}), list('none', 0));
    await show(0, 1);
    expect(nothing()).toBe(banners.objectEmpty);
    await show(0, 2);
    expect(nothing()).toBe(banners.fileEmpty);
  });
});

describe('a file that is read again', () => {
  const become = async (id: number, holds: 'object' | 'list', isHere: boolean) => {
    const { info } = session.files.find((one) => one.info.id === id) as FileTab;
    const now: OpenFile = { ...info, holds, moved: (info.moved ?? 0) + 1 };
    if (isHere) {
      backend.reply = ({ op }) => (op === 'file.reload' ? { file: now } : undefined);
      await session.reload(session.files.find((one) => one.info.id === id) as FileTab);
      backend.reply = () => undefined;
    }
    backend.push({
      ev: 'files.updated',
      files: session.files.map((one) => (one.info.id === id ? now : one.info)),
    });
    await settle();
  };

  it.each([
    ['this tab', true, 1],
    ['this tab, below the first', true, 2],
    ['another tab', false, 1],
    ['another tab, below the first', false, 2],
  ])('by %s, as an object and as a list again, stays in view with the others', async (_, isHere, id) => {
    await open(EXPORTS, list('second', 3));
    await show(0, 1);
    await session.setSearch('/', { isNow: true });
    await settle();
    const before = { ...session.chosen };
    await become(id, 'object', isHere);
    expect([session.chosen, rows().length]).toEqual([before, 7]);
    expect(session.place?.filter).toMatchObject({ search: '/' });
    expect(said('st-records')).toBe('7 records');
    await become(id === 1 ? 2 : 1, 'object', isHere);
    expect([session.chosen, said('st-records')]).toEqual([before, '7 keys']);
    await become(id, 'list', isHere);
    expect([session.chosen, rows().length, said('st-records')]).toEqual([before, 7, '7 records']);
  });
});

it('a click on a name shows one file, and the box of `All files` all and back', async () => {
  await open(REDIRECTS, EXPORTS);
  const now = () => [inView().length, rows().length];
  session.choose(viewAll(session.chosen, session.listed));
  await settle();
  expect(now()).toEqual([2, 6]);
  session.choose(viewOnly(session.chosen, 1));
  await settle();
  expect([inView(), rows().length]).toEqual([['redirects.json'], 2]);
  session.choose(viewOnly(session.chosen, 1));
  await settle();
  expect(now()).toEqual([1, 2]);
  session.choose(viewAll(session.chosen, session.listed));
  await settle();
  expect(now()).toEqual([2, 6]);
  session.choose(viewAll(session.chosen, session.listed));
  await settle();
  expect(now()).toEqual([1, 2]);
});
