// @vitest-environment happy-dom
// The row actions. The rows are those of a stand-in for the data view, built as
// "Clicks inside a row" of the plan says.
import { readFile } from 'node:fs/promises';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { $, h } from '../src/dom.ts';
import type { Editors } from '../src/editing.ts';
import type { FileTab, LineKind, LineRef } from '../src/files.ts';
import { keyOf } from '../src/folds.ts';
import { closePopover } from '../src/layers.ts';
import { buildLayout } from '../src/layout.ts';
import { UI_ONE_LINE_CHARS } from '../src/limits.ts';
import { mountPanels } from '../src/panels.ts';
import type { Change, ValuePath, ViewRecord } from '../src/protocol/index.ts';
import type { RecordEditor } from '../src/recordeditor.ts';
import { isFilled } from '../src/rowactions.ts';
import { Session } from '../src/session.ts';
import { data } from '../src/text.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as recordEditor from '../src/texts/record_editor.ts';
import * as records from '../src/texts/records.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import type { Windows } from '../src/windows.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { button, closePages, openPage, press } from './panels-page.ts';
import { fileOf, giveSizes, LINE } from './view.ts';

afterEach(closePages);

const RECORD = '{"user":{"email":"a@example.com"},"list":[1,2],"empty":[],"none":{},"n":5,"s":"[1]"}';

const sample: SampleFile = {
  dir: '/',
  name: 'rows.jsonl',
  kind: 'jsonl',
  sizeLabel: '',
  content: { count: 1, recordBytes: 200, make: () => ({ text: RECORD, valid: true }) },
};

/** The page with one row on screen, of one line, and a `lineAt` that reads it. */
async function withRow(kind: LineKind = 'compact', options: { lines?: boolean; file?: SampleFile } = {}) {
  const row = h('div.row');
  const lines = new Map<Element, LineRef>();
  const page = await openPage({ samples: [options.file ?? sample] }, undefined, {
    lineAt: (element) =>
      options.lines === false ? null : (lines.get(element.closest('.row') as Element) ?? null),
    elementOf: (line) => [...lines].find(([, known]) => known.key === line.key)?.[0] as HTMLElement | null,
  });
  let id = '';
  page.session.place?.windows?.seek({ fraction: 0 }, 1, (record) => {
    id = record?.id ?? '';
  });
  await until(() => id !== '', 'the record');
  const value = (path: ValuePath, text: string) => {
    const span = h('span', {}, data(text));
    span.dataset.path = keyOf(path);
    return span;
  };
  const fold = h('button', {}, data('>'));
  fold.dataset.act = 'fold';
  row.append(
    fold,
    value(['user', 'email'], '"a@example.com"'),
    value(['list'], '[1,2]'),
    value(['empty'], '[]'),
    value(['none'], '{}'),
    value(['n'], '5'),
    value(['s'], '"[1]"'),
  );
  lines.set(row, { id, key: '[]', path: [], kind });
  $('viewport').append(row);
  const hover = (element: Element = row) =>
    element.dispatchEvent(new Event('pointermove', { bubbles: true }));
  /** Hovers the row and picks a value in it by a click. */
  const pick = (path: ValuePath) => {
    const element = row.querySelector(`[data-path='${keyOf(path)}']`) as HTMLElement;
    hover(element);
    element.click();
  };
  const group = () => document.querySelector('.row-actions:not([hidden])') as HTMLElement | null;
  const menu = () => {
    button(common.more, group() as HTMLElement).click();
    return [...document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')];
  };
  const entry = (label: string) =>
    menu().find((item) => item.querySelector('.text')?.textContent === label) as HTMLButtonElement;
  return { ...page, row, id, fold, hover, pick, group, menu, entry };
}

it('copy value, path and record', async () => {
  const { session, id, pick, group, entry } = await withRow();
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  const copyText = vi.spyOn(session, 'copyText').mockResolvedValue();
  pick(['user', 'email']);
  button(records.copyValue, group() as HTMLElement).click();
  expect(copyValue).toHaveBeenLastCalledWith(id, ['user', 'email'], 'value');
  const path = entry(records.copyPath);
  expect(path.querySelector('.hint')?.textContent).toBe('user.email');
  path.click();
  expect(copyText).toHaveBeenCalledExactlyOnceWith('user.email');
  entry(records.copyRecord).click();
  expect(copyValue).toHaveBeenLastCalledWith(id, [], 'json');
  expect(copyValue).toHaveBeenCalledTimes(2);
});

it('the whole record has no path', async () => {
  const { hover, entry } = await withRow();
  hover();
  expect(entry(records.copyPath).disabled).toBe(true);
});

it('no rows, no actions', async () => {
  const { hover, group, session } = await withRow('compact', { lines: false });
  expect(() => hover()).not.toThrow();
  session.emit('frame');
  expect(group()).toBeNull();
});

it('a click on an action of the row picks nothing', async () => {
  const { session, id, fold, hover, group, pick } = await withRow();
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  pick(['n']);
  hover(fold);
  fold.click();
  button(records.copyValue, group() as HTMLElement).click();
  expect(copyValue).toHaveBeenLastCalledWith(id, ['n'], 'value');
});

it('zoom in', async () => {
  const { session, pick, menu } = await withRow();
  const zoomIn = vi.spyOn(session, 'zoomIn').mockImplementation(() => {});
  const offers = (path: ValuePath) => {
    pick(path);
    const items = menu();
    const found = items.find((item) => item.textContent === suggestions.zoomIn);
    button(common.more).click(); // closes the menu
    return found;
  };
  const list = offers(['list']);
  expect(list).toBeDefined();
  list?.click();
  expect(zoomIn).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ path: ['list'] }));
  expect(offers(['user', 'email'])).toBeUndefined();
  expect(offers(['empty'])).toBeUndefined();
  expect(offers(['none'])).toBeUndefined();
  expect(offers(['n'])).toBeUndefined();
  expect(offers(['s'])).toBeUndefined();
});

it('a list to zoom into is not copied', async () => {
  const { session, hover, group, entry } = await withRow('lazy');
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  hover();
  button(records.copyValue, group() as HTMLElement).click();
  expect(copyValue).not.toHaveBeenCalled();
  expect(session.notice).toBe(records.zoomToCopy);
  expect(entry(records.copyRecord).disabled).toBe(true);
});

it('lines that are no values have no actions', async () => {
  for (const kind of ['waiting', 'more', 'syntax-error'] as const) {
    const { hover, group } = await withRow(kind);
    hover();
    expect(group()).toBeNull();
    closePages();
  }
});

it('the actions follow the current line and hide while the wheel turns', async () => {
  const { session, row, group } = await withRow();
  if (session.place) session.place.current = session.view.lineAt(row);
  session.emit('current');
  expect(group()).not.toBeNull();
  vi.useFakeTimers();
  $('viewport').dispatchEvent(new Event('wheel'));
  expect(group()).toBeNull();
  vi.advanceTimersByTime(139);
  expect(group()).toBeNull();
  vi.advanceTimersByTime(1);
  expect(group()).not.toBeNull();
  // They come back when the data view has replaced all that was in the viewport.
  $('viewport').replaceChildren(row);
  session.emit('frame');
  expect(group()).not.toBeNull();
});

it('no control of a later phase', async () => {
  const { hover, menu } = await withRow();
  hover();
  menu();
  const controls = () =>
    [...document.querySelectorAll('button, [role="menuitem"]')].flatMap((control) => [
      control.textContent?.trim(),
      control.getAttribute('aria-label'),
      control.getAttribute('title'),
    ]);
  const check = () => expect(controls()).not.toContain('Schema check');
  check();
  button('More', $('files')).click();
  check();
  $('show-help').click();
  check();
  $('open-files').click();
  check();
});

it('a press on an action does not reach the keys of the records', async () => {
  const { hover, group } = await withRow();
  const keys = vi.fn();
  $('viewport').addEventListener('keydown', keys);
  hover();
  const copy = button(records.copyValue, group() as HTMLElement);
  for (const key of [' ', 'Enter']) press(key, copy);
  expect(keys).not.toHaveBeenCalled();
  press('ArrowDown', copy);
  expect(keys).toHaveBeenCalledOnce();
});

it('in an object the path starts with the name of the member', async () => {
  const file: SampleFile = { ...sample, kind: 'json', content: [{ key: 'meta', value: RECORD }] };
  const { session, hover, pick, entry } = await withRow('compact', { file });
  const copyText = vi.spyOn(session, 'copyText').mockResolvedValue();
  hover();
  expect(entry(records.copyPath).querySelector('.hint')?.textContent).toBe('meta');
  pick(['user', 'email']);
  entry(records.copyPath).click();
  expect(copyText).toHaveBeenCalledExactlyOnceWith('meta.user.email');
});

it('the picked value has the accent outline', async () => {
  const { row, pick } = await withRow();
  pick(['n']);
  expect([...row.querySelectorAll('.picked')].map((value) => value.textContent)).toEqual(['5']);
  const css = await readFile('src/styles/panels.css', 'utf8');
  expect(/\.picked \{([^}]*)\}/.exec(css)?.[1]).toMatch(/outline: 1px solid var\(--accent\)/);
});

it('the menu unfolds a record fully', async () => {
  const entryOf = (items: HTMLElement[]) =>
    items.find((item) => item.querySelector('.text')?.textContent === records.unfoldFully);
  for (const kind of ['compact', 'open', 'close'] as const) {
    const { session, id, hover, menu } = await withRow(kind);
    const toggleFold = vi.spyOn(session, 'toggleFold').mockImplementation(() => {});
    hover();
    entryOf(menu())?.click();
    expect(toggleFold).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ id, path: [] }), true);
    expect(document.activeElement).toBe($('viewport'));
    closePages();
  }
  // A record that is a plain value, one that is broken, and a list to zoom into.
  for (const kind of ['value', 'raw', 'lazy'] as const) {
    const { hover, menu } = await withRow(kind);
    hover();
    expect(entryOf(menu())).toBeUndefined();
    closePages();
  }
  // With a picked value the menu is about that value.
  const { pick, menu } = await withRow();
  pick(['n']);
  expect(entryOf(menu())).toBeUndefined();
});

const altClick = (element: Element | null | undefined) =>
  element?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, altKey: true }));

/** The rows of the real data view under the panels. */
async function withRecords(file: SampleFile, options: DemoOptions = {}) {
  vi.unstubAllGlobals();
  giveSizes();
  document.body.replaceChildren();
  const backend = new TestBackend(new DemoServer({ samples: [file], ...options }));
  buildLayout(document.body);
  const session = new Session(testClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  open.push(session);
  await session.start();
  const rows = () => [...document.querySelectorAll<HTMLElement>('.flow .row')];
  await until(() => rows().length > 0, 'the rows');
  await settle();
  /** Clicks on a row, or on the value with this text in it. Alt keeps a closed record closed. */
  const pick = async (row: number, path?: ValuePath) => {
    const element = rows()[row] as HTMLElement;
    const value = path && element.querySelector<HTMLElement>(`[data-path='${keyOf(path)}']`);
    altClick(value ?? (element.querySelector('.num') as HTMLElement));
    await settle();
  };
  const items = () => [...document.querySelectorAll<HTMLButtonElement>('.popover [role="menuitem"]')];
  /** The conditions that are offered for what was picked. */
  const offered = async (row: number, path?: ValuePath) => {
    await pick(row, path);
    button(records.filterByThis).click();
    const texts = items().map(({ textContent }) => textContent);
    button(records.filterByThis).click(); // closes it
    expect(items()).toEqual([]);
    return texts;
  };
  const y = (line: LineRef) => {
    const element = session.view.elementOf(line) as HTMLElement;
    const flow = element.closest('.flow') as HTMLElement;
    const shift = Number(/-?[\d.]+/.exec(flow.style.transform)?.[0]);
    return shift + LINE * rows().indexOf(element);
  };
  return { backend, session, rows, pick, items, offered, y };
}
const open: Session[] = [];
afterEach(() => {
  for (const { client } of open.splice(0)) client.close();
});

it('filter by a value', async () => {
  const texts = ['{"n":9007199254740993,"s":"a","t":["x"]}', '{"n":1}'];
  const { offered } = await withRecords(fileOf(texts));
  expect(await offered(0, ['n'])).toEqual([
    'n == 9007199254740993',
    'n != 9007199254740993',
    'n > 9007199254740993',
    'n < 9007199254740993',
    'exists(n)',
    'missing(n)',
  ]);
  expect((await offered(0, ['t', 0]))[0]).toBe('t contains "x"');
  expect((await offered(0, ['t']))[0]).toBe('len(t) == 1');
  expect(await offered(0)).toEqual(['n == 9007199254740993', 's == "a"']);
});

it('the actions stand as in the preview', async () => {
  const { group, hover } = await withRow();
  hover();
  const shown = [...(group()?.children ?? [])].filter((action) => !(action as HTMLElement).hidden);
  const names = shown.map((action) => action.getAttribute('aria-label'));
  expect(names).toEqual([viewBar.searchRecord, records.copyValue, records.filterByThis, common.more]);
  // A button with only an icon has the same words as its tooltip.
  expect(shown.map((action) => action.getAttribute('title'))).toEqual(names);
});

describe('search in the field of a value', () => {
  const field = () => $('search') as HTMLInputElement;
  const searchButton = (group: HTMLElement | null) => group?.querySelector('button') as HTMLButtonElement;

  it('names the picked value, and puts its field into the search', async () => {
    const { session, hover, pick, group } = await withRow();
    hover();
    expect(searchButton(group()).title).toBe('Search');
    pick(['user', 'email']);
    expect(searchButton(group()).title).toBe('Search in user.email');
    expect(searchButton(group()).getAttribute('aria-label')).toBe('Search in user.email');
    searchButton(group()).click();
    expect(session.place).toMatchObject({ search: '', searchIn: { path: 'user.email' } });
    expect(document.activeElement).toBe(field());
  });

  it('a text that is there is looked for at once, and selected', async () => {
    const { session, pick, group } = await withRow();
    await session.setSearch('example', { isNow: true });
    pick(['user', 'email']);
    const setSearch = vi.spyOn(session, 'setSearch');
    searchButton(group()).click();
    const searchIn = { path: 'user.email' };
    expect(setSearch).toHaveBeenCalledExactlyOnceWith('example', { isNow: true, searchIn });
    expect([field().value, field().selectionStart, field().selectionEnd]).toEqual(['example', 0, 7]);
    expect(document.activeElement).toBe(field());
  });

  it('a whole record goes to the search without a field', async () => {
    const { session, hover, group } = await withRow();
    await session.setSearch('', { isNow: true, searchIn: { path: 'n' } });
    hover();
    searchButton(group()).click();
    expect(session.place?.searchIn).toBeNull();
    expect(document.activeElement).toBe(field());
  });

  it('in an object the line of a key is that key alone', async () => {
    const file: SampleFile = { ...sample, kind: 'json', content: [{ key: 'a.b', value: RECORD }] };
    const { session, row, hover, pick, group } = await withRow('compact', { file });
    hover();
    expect(searchButton(group()).title).toBe('Search in "a.b"');
    pick(['user', 'email']);
    expect(searchButton(group()).title).toBe('Search in user.email');
    row.click();
    searchButton(group()).click();
    expect(session.place?.searchIn).toEqual({ key: 'a.b' });
  });

  it('it takes the field that it names, also when another record stands there by now', async () => {
    const file: SampleFile = { ...sample, kind: 'json', content: [{ key: 'archive', value: RECORD }] };
    const { session, hover, group, id } = await withRow('compact', { file });
    hover();
    expect(searchButton(group()).title).toBe('Search in archive');
    const windows = session.place?.windows as Windows;
    const record = windows.record(id) as ViewRecord;
    // The file was read again, and the row is not drawn anew yet.
    vi.spyOn(windows, 'record').mockReturnValue({ ...record, key: 'users' });
    searchButton(group()).click();
    expect(session.place?.searchIn).toEqual({ key: 'archive' });
    session.emit('frame');
    expect(searchButton(group()).title).toBe('Search in users');
  });

  it('a deleted record has none', async () => {
    const { session, hover, group, id } = await withRow();
    hover();
    const windows = session.place?.windows as Windows;
    const record = windows.record(id) as ViewRecord;
    vi.spyOn(windows, 'record').mockReturnValue({ ...record, state: 'deleted' });
    session.emit('frame');
    expect(searchButton(group()).hidden).toBe(true);
  });
});

it('`Edit` is the first of what changes a record, and does what `Enter` does', async () => {
  const { session, pick, menu, entry, id } = await withRow();
  const edit = vi.spyOn(session.editors?.editing as Editors['editing'], 'edit').mockImplementation(() => {});
  pick(['n']);
  const words = menu().map((item) => item.querySelector('.text')?.textContent);
  expect(words.indexOf(editing.edit)).toBe(words.indexOf(editing.editRecord) - 1);
  expect(entry(editing.edit).querySelector('.hint')?.textContent).toBe('Enter');
  entry(editing.edit).click();
  expect(edit).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ id }), ['n'], true);
});

it('filter by a broken line', async () => {
  const { offered } = await withRecords(fileOf(['{"a":'], false));
  expect(await offered(0)).toEqual(['$valid == false']);
});

it('a click uses a condition, Shift adds it', async () => {
  const { session, pick, items } = await withRecords(fileOf(['{"n":1,"s":"a"}', '{"n":1,"s":"b"}']));
  const use = async (path: ValuePath, text: string, shiftKey: boolean) => {
    await pick(0, path);
    button(records.filterByThis).click();
    const title = document.querySelector('.popover .menu-title');
    expect(title?.textContent).toBe(filterBar.clickToUse);
    const item = items().find(({ textContent }) => textContent === text);
    item?.dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey }));
    await until(() => session.place?.count?.done === true && !session.place.isDraft, 'the filter');
    await settle();
    return session.place?.filter?.text;
  };
  expect(await use(['n'], 'n == 1', false)).toBe('n == 1');
  expect(document.querySelector('.popover')).toBeNull();
  expect(document.activeElement).toBe($('viewport'));
  expect(await use(['s'], 's == "a"', true)).toBe('n == 1 and s == "a"');
  expect(await use(['s'], 's == "a"', false)).toBe('s == "a"');
});

it('the arrow keys walk the conditions', async () => {
  const { pick, items } = await withRecords(fileOf(['{"n":1}']));
  await pick(0, ['n']);
  button(records.filterByThis).click();
  expect(document.activeElement).toBe(items()[0]);
  press('ArrowDown');
  expect(document.activeElement).toBe(items()[1]);
  press('Tab');
  expect(items()).toEqual([]);
});

it('filter by a value that is not here as a whole', async () => {
  const long = 'x'.repeat(5_000);
  const { offered, rows } = await withRecords(
    fileOf([`{"n":12,"s":"${long}"}`, `{"n":12,"l":[1,"${long}"]}`, `"${long}"`]),
  );
  expect(rows()).toHaveLength(3);
  expect((await offered(0, ['n']))[0]).toBe('n == 12');
  expect(await offered(0, ['s'])).toEqual(['exists(s)', 'missing(s)']);
  expect(await offered(1, ['l'])).toEqual(['exists(l)', 'missing(l)']);
  // The record itself is always there, and nothing else can be said about it.
  expect(await offered(2)).toEqual([]);
});

it('filter by a value of an open record', async () => {
  const long = 'x'.repeat(5_000);
  const text = `{"s":"${long}","o":{"deep":[{"n":1.50}]},"n":null}`;
  const { session, offered, rows } = await withRecords(fileOf([text]));
  session.foldAll(true, Number.POSITIVE_INFINITY);
  const rowOf = (part: string) => rows().findIndex(({ textContent }) => textContent.includes(part));
  await until(() => rowOf('"deep"') >= 0, 'the members');
  await settle();
  expect((await offered(rowOf('1.50')))[0]).toBe('o.deep[].n == 1.50');
  expect((await offered(rowOf('"n": null')))[0]).toBe('n == null');
  expect((await offered(rowOf('"s"')))[0]).toBe(`s startswith "${'x'.repeat(60)}"`);
  expect(await offered(rowOf('"o"'))).toEqual(['exists(o)', 'missing(o)']);
});

it('filter by a value of a part that was opened', async () => {
  const stub = { path: ['big'], kind: 'object' as const, bytes: 9_000, children: 2 };
  const list = { path: ['list'], kind: 'array' as const, bytes: 9_000_000, children: 7 };
  const outline = { parts: ['{"a":1,"big":', stub, ',"list":', list, '}'], cut: false };
  const { session, backend, offered, rows } = await withRecords(
    fileOf([`{"a":1,"big":"${'x'.repeat(5_000)}"}`]),
  );
  backend.reply = (message) => {
    if (message.op !== 'record.get') return undefined;
    const facts = { rev: 0, bytes: 9_000, valid: true };
    return message.path ? { ...facts, text: '{"in":{"n":7},"m":2}' } : { ...facts, outline };
  };
  session.foldAll(true, 3);
  const rowOf = (part: string) => rows().findIndex(({ textContent }) => textContent.includes(part));
  await until(() => rowOf('"list"') >= 0, 'the outline');
  await settle();
  expect(await offered(rowOf('"list"'))).toEqual([
    'len(list) == 7',
    'len(list) > 7',
    'exists(list)',
    'missing(list)',
  ]);
  expect(await offered(rowOf('"big"'))).toEqual(['exists(big)', 'missing(big)']);
  expect(backend.requests('record.get')).toHaveLength(1); // looking asks for nothing
  rows()[rowOf('"big"')]?.querySelector<HTMLElement>('.stub')?.click();
  await until(() => rowOf('"n"') >= 0, 'the part');
  await settle();
  expect((await offered(rowOf('"n"')))[0]).toBe('big.in.n == 7');
});

it('filter by a member of an object', async () => {
  const file: SampleFile = {
    ...sample,
    kind: 'json',
    content: [
      { key: 'meta', value: '{"v":2}' },
      { key: 'n', value: '5' },
    ],
  };
  const { offered } = await withRecords(file);
  expect((await offered(0, ['v']))[0]).toBe('v == 2');
  expect((await offered(1))[0]).toBe('. == 5');
});

/** Lines with the numbers from 0. */
const numbered = (count: number) =>
  fileOf(Array.from({ length: count }, (_, n) => `{"n":${n},"odd":${n % 2 === 1}}`));

it('show in context flashes', async () => {
  const { session, rows, pick, items, y } = await withRecords(numbered(500));
  await session.setFilter('odd == true');
  session.goTo({ number: 202 });
  await until(() => rows()[0]?.querySelector('.num')?.textContent === '202', 'the jump');
  await settle();
  const show = async () => {
    await pick(5);
    const line = session.view.lineAt(rows()[5] as Element) as LineRef;
    const place = y(line);
    button(common.more, $('viewport')).click();
    const entry = items().find((item) => item.textContent.startsWith(records.showInContext));
    expect(entry?.querySelector('.hint')?.textContent).toBe(records.clearsFilter);
    vi.useFakeTimers({ toFake: ['performance', 'setTimeout', 'clearTimeout'] });
    entry?.click();
    await vi.advanceTimersByTimeAsync(100);
    expect(session.place?.filter).toBeNull();
    expect(y(line)).toBe(place);
    return session.view.elementOf(line);
  };
  const row = await show();
  expect(row?.classList.contains('flash')).toBe(true);
  expect(rows().filter((other) => other.classList.contains('flash'))).toEqual([row]);
  await vi.advanceTimersByTimeAsync(780);
  expect(row?.classList.contains('flash')).toBe(true);
  await vi.advanceTimersByTimeAsync(60);
  expect(row?.classList.contains('flash')).toBe(false);
  vi.useRealTimers();

  // Without movement, when the system asks for that.
  vi.spyOn(window, 'matchMedia').mockImplementation(
    (query) => ({ matches: query === '(prefers-reduced-motion: reduce)' }) as MediaQueryList,
  );
  await session.setFilter('odd == true');
  await settle();
  const still = await show();
  expect([...(still?.classList ?? [])]).toEqual(expect.arrayContaining(['found']));
  expect(still?.classList.contains('flash')).toBe(false);
  await vi.advanceTimersByTimeAsync(900);
  expect(still?.classList.contains('found')).toBe(false);
  vi.useRealTimers();
});

it('the menu unfolds all levels, and not a line inside', async () => {
  const { rows, pick, items } = await withRecords(fileOf(['{"a":{"b":{"c":1}}}', '5']));
  const open = async (row: number) => {
    await pick(row);
    button(common.more, $('viewport')).click();
    return items().find(({ textContent }) => textContent === records.unfoldFully);
  };
  expect(await open(1)).toBeUndefined();
  (await open(0))?.click();
  await settle();
  const texts = rows().map((row) => row.querySelector('.code')?.textContent);
  expect(texts).toEqual(['{', '"a": {', '"b": {', '"c": 1', '}', '}', '}', '5']);
  expect(await open(1)).toBeUndefined();
  expect(await open(0)).toBeDefined();
  expect(await open(6)).toBeDefined();
});

it('show in context says what it ends', async () => {
  const { session, pick, items } = await withRecords(numbered(50));
  const hint = async (filter: string, search: string) => {
    await session.setSearch(search, { isNow: true });
    await session.setFilter(filter);
    await settle();
    await pick(0);
    button(common.more, $('viewport')).click();
    const entry = items().find((item) => item.textContent.startsWith(records.showInContext));
    closePopover();
    return entry?.querySelector('.hint')?.textContent;
  };
  expect(await hint('odd == true', '')).toBe(records.clearsFilter);
  expect(await hint('odd == true', '1')).toBe(records.clearsBoth);
  expect(await hint('', '1')).toBe(records.clearsSearch);
});

it('show in context needs a filter', async () => {
  const { pick, items } = await withRecords(numbered(5));
  await pick(0);
  button(common.more, $('viewport')).click();
  expect(items().map(({ textContent }) => textContent)).not.toContain(
    `${records.showInContext}${records.clearsFilter}`,
  );
});

it('a picked list behind the cut can be zoomed', async () => {
  expect(isFilled('{"a":[', ['a'], true)).toBe(true);
  expect(isFilled('{"a":[ ', ['a'], true)).toBe(true);
  expect(isFilled('{"a":[]', ['a'], true)).toBe(false);
  expect(isFilled('{"a":[', ['a'], false)).toBe(false);
  expect(isFilled('{"a":"', ['a'], true)).toBe(false);
  // The text of a closed record ends after 4 KiB: here right behind the bracket.
  const start = '{"s":"';
  const middle = '","list":[';
  const filled = 'x'.repeat(4_096 - start.length - middle.length);
  const zoom = async (list: string) => {
    const { session, pick, items, rows } = await withRecords(fileOf([`${start}${filled}${middle}${list}]}`]));
    session.toggleLook('wrap'); // or the list would not be on the line
    await settle();
    await pick(0, ['list']);
    button(common.more, $('viewport')).click();
    const entry = items().find(({ textContent }) => textContent === suggestions.zoomIn);
    expect(entry).toBeDefined();
    entry?.click();
    await until(() => session.place?.path.length === 2 && Boolean(session.place.windows), 'the list');
    await settle();
    return { session, rows };
  };
  expect((await zoom('1,2')).rows()).toHaveLength(2);
  const empty = await zoom('');
  expect(empty.rows()).toEqual([]);
  expect(empty.session.view.nothing).toBe('empty');
});

/** The rows with the first one current, and what the keys pick there. */
async function withKeys(texts: string[]) {
  const shown = await withRecords(fileOf(texts));
  const { session, rows } = shown;
  const viewport = $('viewport');
  const key = async (name: string, init: KeyboardEventInit = {}, target: Element = viewport) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    await settle();
    return event.defaultPrevented;
  };
  /** The picked values with their paths. */
  const picked = () =>
    rows().flatMap((row) =>
      [...row.querySelectorAll<HTMLElement>('.picked')].map((value) => [
        value.dataset.path,
        value.textContent,
      ]),
    );
  viewport.focus();
  await key('ArrowDown');
  expect(session.place?.current?.kind).toBe('compact');
  return { ...shown, viewport, key, picked };
}

it('. and , go through the values of a closed record', async () => {
  const { session, key, picked, items } = await withKeys(['{"a": 1, "b": {"c": 2}, "d": [3]}']);
  const seen: unknown[] = [];
  for (const name of ['.', '.', '.', '.', ',']) {
    expect(await key(name)).toBe(true);
    seen.push(picked());
  }
  expect(seen).toEqual([
    [['["a"]', '1']],
    [['["b","c"]', '2']],
    [['["d",0]', '3']],
    [['["d",0]', '3']],
    [['["b","c"]', '2']],
  ]);

  // The three actions are about it.
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  const id = session.place?.current?.id;
  button(records.copyValue).click();
  expect(copyValue).toHaveBeenCalledExactlyOnceWith(id, ['b', 'c'], 'value');
  button(records.filterByThis).click();
  expect(items()[0]?.textContent).toBe('b.c == 2');
  button(records.filterByThis).click();
  button(common.more, $('viewport')).click();
  expect(items()[0]?.querySelector('.hint')?.textContent).toBe('b.c');
  button(common.more, $('viewport')).click();

  // Before the first value there is none either.
  for (let i = 0; i < 3; i++) await key(',');
  expect(picked()).toEqual([['["a"]', '1']]);
});

it('a value of a record that Home has just brought is picked', async () => {
  const lines = Array.from({ length: 1_000 }, (_, n) => `{"n":${n}}`);
  const { session, key, picked } = await withKeys(lines);
  session.goTo('last');
  await until(() => $('viewport').textContent.includes('{"n":999}'), 'the end');
  $('viewport').focus();
  // Both at once: the first record is not on the screen yet.
  void key('Home');
  void key('.');
  await until(() => picked().length > 0, 'the pick');
  expect(picked()).toEqual([['["n"]', '0']]);
});

it.each([
  ['F10', { shiftKey: true }],
  ['ContextMenu', {}],
])('the menu that is asked for right after Home is that of the first record: %s', async (name, init) => {
  const lines = Array.from({ length: 1_000 }, (_, n) => `{"n":${n}}`);
  const { session, key, items, viewport } = await withKeys(lines);
  const isOpen = () => items().length > 0;
  session.goTo('last');
  await until(() => viewport.textContent.includes('{"n":999}'), 'the end');
  viewport.focus();
  const native = () => {
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    viewport.dispatchEvent(event);
    return event.defaultPrevented;
  };
  void key('Home');
  void key('ArrowDown');
  void key(name, init);
  // The browser tells of the key once more, and opens no menu of its own.
  expect([isOpen(), native()]).toEqual([false, true]);
  await until(isOpen, 'the menu');
  expect(session.place?.windows?.record(session.place.current?.id ?? '')?.number).toBe(2);
  await key('Escape', {}, document.activeElement as Element);
  // One by the pointer is left to the browser.
  void key('Home');
  void key(name, init);
  viewport.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  expect(native()).toBe(false);
});

it('the picked value is said', async () => {
  const long = 'é'.repeat(200);
  const { key } = await withKeys([`{"a":1,"b":{"c":2},"d":[3,[]],"<i>":"${long}"}`]);
  const status = () => $('viewport').querySelector('.said')?.textContent ?? '';
  const heard = async (name: string) => {
    await key(name); // which takes the sentence before it away
    await until(() => status() !== '', `a sentence after ${name}`);
    return status();
  };
  expect(await heard('.')).toBe('a: 1');
  expect(await heard('.')).toBe('b.c: 2');
  expect(await heard('.')).toBe('d[0]: 3');
  expect(await heard('.')).toBe('d[1]: []');
  const last = `."<i>": "${'é'.repeat(99)}…`;
  expect(await heard('.')).toBe(last);
  expect(await heard('.')).toBe(last); // the last one
  expect(await heard(',')).toBe('d[1]: []');
  // An open record has no pick.
  expect(await heard('ArrowRight')).toBe('Record 1, expanded, 4 keys');
  expect(await heard('ArrowDown')).toBe('a: 1');
  await key('.');
  expect(status()).toBe('a: 1');
});

it('the path of a picked value is cut, and on one line', async () => {
  const { key } = await withKeys([`{"a\u2028${'b'.repeat(200)}":1}`]);
  const status = () => $('viewport').querySelector('.said')?.textContent ?? '';
  await key('.');
  await until(() => status() !== '', 'the value');
  expect(status()).toBe(`."a\ufffd${'b'.repeat(96)}…: 1`);
});

it('nothing is picked in rows that are out of date, and nothing is said', async () => {
  const { backend, session, key, picked } = await withKeys(['{"a":1,"b":2}', '{"a":3}']);
  const status = () => $('viewport').querySelector('.said')?.textContent ?? '';
  await key('.');
  await until(() => status() === 'a: 1', 'the value');
  backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
  session.goTo('last');
  await until(() => session.view.waiting, 'the rows to be out of date');
  await key('.');
  expect(picked()).toEqual([['["a"]', '1']]);
  expect(status()).toBe('a: 1');
});

it('a picked value that the line does not show whole says so', async () => {
  // The line ends within the text, after fewer signs than are said.
  const { key } = await withKeys([`{"a":"${'x'.repeat(UI_ONE_LINE_CHARS - 50)}","b":"${'y'.repeat(400)}"}`]);
  const status = () => $('viewport').querySelector('.said')?.textContent ?? '';
  await key(',');
  await until(() => status() !== '', 'the value');
  expect(status()).toMatch(/^b: "y{10,60}…$/);
});

it('. and , begin at the start and at the end', async () => {
  const text = '{"none":[],"o":{"x":[[],{}]},"s":"<img src=x onerror=alert(1)>","s":null,"t":true}';
  const { key, picked } = await withKeys([text]);
  await key(',');
  expect(picked()).toEqual([['["t"]', 'true']]);
  await key('ArrowUp'); // the same line: the pick stays
  const seen = [];
  for (let i = 0; i < 6; i++) {
    seen.push(picked()[0]?.[0]);
    await key(',');
  }
  // Two values with one name are two places. An empty list is a value.
  expect(seen).toEqual(['["t"]', '["s"]', '["s"]', '["o","x",1]', '["o","x",0]', '["none"]']);
  expect(document.querySelector('.flow img')).toBeNull();
});

it('a key takes the actions back from the row under the pointer', async () => {
  const { session, key, rows } = await withKeys(['{"a":1}', '{"a":2}']);
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  rows()[1]?.dispatchEvent(new Event('pointermove', { bubbles: true }));
  await key('.');
  button(records.copyValue).click();
  expect(copyValue).toHaveBeenCalledExactlyOnceWith(session.place?.current?.id, ['a'], 'value');
});

it('a click and the keys go on from each other', async () => {
  const { key, picked, pick } = await withKeys(['{"a":1,"b":2,"c":3}']);
  await pick(0, ['b']);
  await key('.');
  expect(picked()).toEqual([['["c"]', '3']]);
});

it('the pick stays the same value when the row is drawn anew', async () => {
  const { session, key, picked } = await withKeys(['{"a":1,"a":2,"b":3}']);
  await key('.');
  await key('.');
  expect(picked()).toEqual([['["a"]', '2']]);
  session.toggleLook('wrap');
  await settle();
  await key('.');
  expect(picked()).toEqual([['["b"]', '3']]);
});

it('the pick is still seen when a late answer draws the row anew', async () => {
  const { session, key, picked, rows, pick } = await withKeys(['{"a":1,"a":2,"b":3}']);
  const windows = session.place?.windows;
  const id = session.place?.current?.id ?? '';
  const record = windows?.record(id);
  if (!windows || !record) throw new Error('no record');
  /** The record comes again. */
  const drawAnew = async (text = record.text) => {
    const [before] = rows();
    vi.spyOn(windows, 'record').mockReturnValue({ ...record, text });
    session.emit('profile');
    await settle();
    expect(rows()[0]).not.toBe(before);
  };
  await key('.');
  await key('.');
  await drawAnew();
  expect(picked()).toEqual([['["a"]', '2']]);
  await pick(0, ['b']);
  await drawAnew();
  expect(picked()).toEqual([['["b"]', '3']]);
  // Another value stands there now.
  await drawAnew('{"a":1,"a":2,"c":3}');
  expect(picked()).toEqual([]);
});

it('the keys find back from behind the end of the line', async () => {
  // Without `Wrap` a line has 700 characters.
  const { session, key, picked } = await withKeys([`{"a":1,"s":"${'x'.repeat(800)}","b":2,"c":3}`]);
  session.toggleLook('wrap');
  await settle();
  await key(',');
  expect(picked()).toEqual([['["c"]', '3']]);
  session.toggleLook('wrap');
  await settle();
  await key('.');
  expect(picked()).toEqual([]);
  await key(',');
  expect(picked()[0]?.[0]).toBe('["s"]');
});

it('the keys begin anew when the pick is in another record', async () => {
  const { key, picked, rows } = await withKeys(['{"a":1,"b":2}', '{"a":3,"b":4}']);
  // A click with a selected text picks a value, and does not make its line the current one.
  const value = rows()[1]?.querySelector<HTMLElement>('[data-path=\'["a"]\']') as HTMLElement;
  getSelection()?.selectAllChildren(value);
  value.click();
  getSelection()?.removeAllRanges();
  expect(picked()).toEqual([['["a"]', '3']]);
  await key('.');
  expect(picked()).toEqual([['["a"]', '1']]);
});

it('the pick goes with its record', async () => {
  const { session, key, picked } = await withKeys(['{"a":1}', '{"a":2}']);
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  const copied = () => {
    button(records.copyValue).click();
    return copyValue.mock.lastCall?.[1];
  };
  await key('.');
  expect(copied()).toEqual(['a']);
  await key('ArrowDown');
  expect(picked()).toEqual([]);
  expect(copied()).toEqual([]);
  // It is not there again when the record is.
  await key('ArrowUp');
  expect(picked()).toEqual([]);
  expect(copied()).toEqual([]);
  // Nor when the record was open meanwhile.
  await key('.');
  await key('ArrowRight');
  await key('ArrowLeft');
  expect(session.place?.current?.kind).toBe('compact');
  expect(picked()).toEqual([]);
  expect(copied()).toEqual([]);
});

it('. and , leave other keys, fields and lines alone', async () => {
  const { session, key, picked, viewport } = await withKeys(['{"a":1,"b":2}', '5']);
  for (const init of [{ ctrlKey: true }, { altKey: true }, { metaKey: true }]) {
    expect(await key('.', init)).toBe(false);
    expect(await key(',', init)).toBe(false);
  }
  const field = h('input');
  viewport.append(field);
  expect(await key('.', {}, field)).toBe(false);
  expect(picked()).toEqual([]);
  // While other rows are looked for, these are out of date.
  const waiting = vi.spyOn(session.view, 'waiting', 'get').mockReturnValue(true);
  await key('.');
  expect(picked()).toEqual([]);
  waiting.mockRestore();
  // A record that is a plain value, and a line of an open one.
  await key('ArrowDown');
  await key('.');
  expect(picked()).toEqual([]);
  await key('ArrowUp');
  await key('ArrowRight');
  await key('.');
  expect(picked()).toEqual([]);
});

// -------------------------------------------------------- what changes a record

const wordOf = (item: Element): string => item.querySelector('.text')?.textContent ?? '';

/** The entries of the menu `More` that change something, and whether each is on. */
async function withMenu(file: SampleFile, options: DemoOptions = {}) {
  const shown = await withRecords(file, options);
  const { session, pick, rows, items, backend } = shown;
  const changing = new Set<string>([
    editing.edit,
    ...[editing.editRecord, editing.renameKey, editing.insertAbove, editing.insertBelow],
    ...[editing.duplicateRecord, editing.deleteRecord, editing.restoreRecord],
  ]);
  const openMenu = async (row: number, path?: ValuePath) => {
    await pick(row, path);
    button(common.more, $('viewport')).click();
  };
  const offers = async (row: number, path?: ValuePath) => {
    await openMenu(row, path);
    const all = items().filter((item) => changing.has(wordOf(item)));
    button(common.more, $('viewport')).click(); // closes it
    return Object.fromEntries(all.map((item) => [wordOf(item), !item.disabled]));
  };
  const choose = async (row: number, label: string, path?: ValuePath) => {
    await openMenu(row, path);
    items()
      .find((item) => wordOf(item) === label)
      ?.click();
    await settle();
  };
  const container = () => session.place?.path ?? [];
  const id = (row: number) => session.view.lineAt(rows()[row] as Element)?.id ?? '';
  const change = async (made: Change) => {
    await session.changes.add(made);
    await settle();
  };
  const sent = () => backend.sent.filter(({ op }) => op.startsWith('change.') && op !== 'change.list');
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  const buttons = () =>
    [...$('viewport').querySelectorAll<HTMLElement>('.row-actions > *')]
      .filter(({ hidden }) => !hidden)
      .map((one) => one.getAttribute('aria-label') ?? one.textContent);
  return { ...shown, offers, choose, openMenu, container, id, change, sent, notices, buttons };
}

it('the menu keeps which value was picked, and when it was seen', async () => {
  const text = '{"a":1,"b":{"a":2},"a":[3],"a":4}';
  const page = await withMenu(fileOf([text, text]));
  const { session, rows, items, backend } = page;
  const rename = vi.spyOn(session.editors?.editor as RecordEditor, 'rename');
  const parts = (path: ValuePath) => [
    ...(rows()[1] as Element).querySelectorAll<HTMLElement>(`[data-path='${keyOf(path)}']`),
  ];
  const chosen = async (part: HTMLElement | undefined) => {
    altClick(part);
    button(common.more, $('viewport')).click();
    items()
      .find(({ textContent }) => textContent === editing.renameKey)
      ?.click();
    await settle();
    return rename.mock.lastCall;
  };
  const id = page.id(1);
  // Of the list, a click on either bracket.
  const [first, start, end, last] = parts(['a']);
  for (const [part, nth] of [
    [first, 1],
    [start, 2],
    [end, 2],
    [last, 3],
  ] as const) {
    expect(await chosen(part)).toEqual([expect.objectContaining({ id, nth, rev: 0 }), ['a']]);
  }
  expect((await chosen(parts(['b', 'a'])[0]))?.[0].nth).toBeUndefined();

  // The file is read again while the menu is open.
  altClick(first);
  button(common.more, $('viewport')).click();
  const remove = items().find(({ textContent }) => textContent === editing.deleteRecord);
  const zoom = items().find(({ textContent }) => textContent === suggestions.zoomIn);
  expect(zoom).toBeUndefined();
  Object.assign(backend.server.file(1), { rev: 30 });
  backend.server.pending.forget(1);
  // The page has the new rows by then.
  const { windows } = session.place ?? {};
  vi.spyOn(windows as NonNullable<typeof windows>, 'seenRev').mockReturnValue(31);
  remove?.click();
  await settle();
  expect(backend.requests('change.add').at(-1)).toMatchObject({ change: { kind: 'delete', id }, rev: 0 });
  expect(backend.server.pending.count(backend.server.file(1))).toBe(0);
  expect(page.notices).toEqual([editing.nothingChanged]);
});

describe('the server is told when the record was seen for which the menu was opened', () => {
  type Menu = Awaited<ReturnType<typeof withMenu>>;
  const isMarked = (page: Menu) => page.change({ kind: 'delete', container: [], id: page.id(1) });
  const isNew = (page: Menu) => page.change({ kind: 'duplicate', container: [], id: page.id(0) });
  const isEdited = (page: Menu) =>
    page.change({ kind: 'set', container: [], id: page.id(1), path: ['n'], text: '[1]' });
  it.each([
    [suggestions.zoomIn, isEdited, ['a'], 'container.find'],
    [editing.deleteRecord, isNew, undefined, 'change.revert'],
    [editing.restoreRecord, isMarked, undefined, 'change.revert'],
  ] as const)('%s', async (label, prepare, path, op) => {
    const page = await withMenu(fileOf(['{"a":[1],"n":1}', '{"a":[2],"n":2}']));
    const { session, items, backend } = page;
    await prepare(page);
    await page.openMenu(1, path && [...path]);
    const { windows } = session.place ?? {};
    const seen = windows?.seenRev(page.id(1));
    expect(seen).toBe(1);
    // The file is read again meanwhile, and the page has the new rows.
    vi.spyOn(windows as NonNullable<typeof windows>, 'seenRev').mockReturnValue(31);
    items()
      .find(({ textContent }) => textContent === label)
      ?.click();
    await until(() => backend.count(op) > 0, op);
    expect(backend.requests(op)).toMatchObject([{ rev: seen }]);
  });
});

describe('a menu that was open while another tab', () => {
  const ENTRIES = [
    [editing.insertAbove, 0, []],
    [editing.insertBelow, 1, []],
    [editing.editRecord, 1, ['n']],
    [editing.edit, 1, []],
  ] as [string, number, ValuePath][];
  const pageAfter = async (
    [label, row, path]: [string, number, ValuePath],
    op: 'file.reload' | 'change.add',
  ) => {
    const page = await withMenu(fileOf(['{"n":1}', '{"n":2}', '{"n":3}']));
    const { session, items, backend } = page;
    await page.openMenu(row, path);
    const entry = items().find((item) => wordOf(item) === label);
    expect(entry).toBeDefined();
    const { windows } = session.place ?? {};
    const other = connect(backend.server);
    if (op === 'file.reload') {
      await other.ask(op, { file: 1 });
      await until(() => session.place?.windows !== windows && !!session.place?.windows, 'the view');
    } else {
      await other.ask(op, { file: 1, change: { kind: 'delete', container: [], id: page.id(2) } });
    }
    await settle();
    entry?.click();
    await settle();
    other.transport.close();
    return page;
  };
  it.each(ENTRIES)('had the file read again reaches no record: %s', async (...chosen) => {
    const { session, notices } = await pageAfter(chosen, 'file.reload');
    expect([session.place?.editor, notices]).toEqual([null, [editing.menuOutdated]]);
  });
  it('has deleted a record above and saved: a value opens no field for another record', async () => {
    const page = await withMenu(fileOf(['{"n":1}', '{"n":2}', '{"n":3}']));
    const { session, items, backend } = page;
    await page.openMenu(1, ['n']);
    const entry = items().find((item) => wordOf(item) === editing.edit);
    const { windows } = session.place ?? {};
    const other = connect(backend.server);
    await other.ask('change.add', { file: 1, change: { kind: 'delete', container: [], id: page.id(0) } });
    await other.ask('save', { file: 1 });
    await until(() => session.place?.windows !== windows && !!session.place?.windows, 'the view');
    await settle();
    entry?.click();
    await settle();
    other.transport.close();
    expect(document.querySelector('.value-input')).toBeNull();
    expect(page.notices).toEqual([editing.menuOutdated]);
  });
  it('had the file read again opens no field for a new name', async () => {
    const page = await withMenu(fileOf(['{"n":1}', '{"n":2}']));
    const { session, items, backend } = page;
    await page.openMenu(1, ['n']);
    const entry = items().find(({ textContent }) => textContent === editing.renameKey);
    const { windows } = session.place ?? {};
    const other = connect(backend.server);
    await other.ask('file.reload', { file: 1 });
    await until(() => session.place?.windows !== windows && !!session.place?.windows, 'the view');
    await settle();
    entry?.click();
    await settle();
    other.transport.close();
    expect(document.querySelector('.new-key')).toBeNull();
    expect(page.notices).toEqual([editing.menuOutdated]);
  });
  it.each([editing.deleteRecord, editing.duplicateRecord, editing.restoreRecord, editing.renameKey])(
    'has deleted a record and saved: %s',
    async (label) => {
      const page = await withMenu(fileOf(['{"n":1}', '{"n":2}', '{"n":3}']));
      const { session, items, backend } = page;
      const id = page.id(2);
      const other = connect(backend.server);
      const remove = (one: string) =>
        other.ask('change.add', { file: 1, change: { kind: 'delete', container: [], id: one } });
      if (label === editing.restoreRecord) await remove(id);
      await settle();
      await page.openMenu(2, label === editing.renameKey ? ['n'] : undefined);
      const entry = items().find(({ textContent }) => textContent === label);
      expect(entry).toBeDefined();
      const { windows } = session.place ?? {};
      if (label !== editing.restoreRecord) await remove(id);
      await other.ask('save', { file: 1 });
      await until(() => session.place?.windows !== windows && !!session.place?.windows, 'the view');
      await settle();
      const sent = page.sent().length;
      entry?.click();
      await settle();
      other.transport.close();
      expect(page.notices).toHaveLength(1);
      expect(page.notices[0]).toContain('This menu is out of date. Open it again');
      expect(page.sent()).toHaveLength(sent);
    },
  );
  it.each([editing.deleteRecord, editing.duplicateRecord])(
    'has saved, before this one hears of it: %s',
    async (label) => {
      const page = await withMenu(fileOf(['{"n":1}', '{"n":2}', '{"n":3}']));
      const { items, backend } = page;
      const other = connect(backend.server);
      await other.ask('change.add', { file: 1, change: { kind: 'delete', container: [], id: page.id(0) } });
      await settle();
      await page.openMenu(1);
      // All that the server tells by itself is on its way.
      backend.keepsBack = (message) => 'ev' in message && message.ev !== 'error';
      await other.ask('save', { file: 1 });
      items()
        .find(({ textContent }) => textContent === label)
        ?.click();
      await until(() => page.notices.length > 0, 'the word');
      other.transport.close();
      expect(page.notices).toEqual(['The file was saved or read again, so nothing was changed. Try again.']);
      expect(backend.server.pending.count(backend.server.file(1))).toBe(0);
      backend.letIn();
    },
  );
  it.each(ENTRIES)('has changed something still works: %s', async (...chosen) => {
    const { session, notices } = await pageAfter(chosen, 'change.add');
    expect(session.place?.editor).not.toBeNull();
    expect(notices).toEqual([]);
  });
});

it.each([
  ['this record', true],
  ['another one', false],
])('while the menu is open another tab changes %s: a new name', async (_, isOwn) => {
  const page = await withMenu(fileOf(['{"a":1,"a":2,"a":3}', '{"a":4}']));
  const { session, items, backend, notices } = page;
  const rename = vi.spyOn(session.editors?.editor as RecordEditor, 'rename');
  await page.openMenu(0, ['a']);
  const entry = items().find(({ textContent }) => textContent === editing.renameKey);
  const other = connect(backend.server);
  const id = page.id(isOwn ? 0 : 1);
  await other.ask('change.add', {
    file: 1,
    change: { kind: 'rename', container: [], id, path: ['a'], to: 'mine', nth: 1 },
  });
  await settle();
  other.transport.close();
  entry?.click();
  await settle();
  // Nobody can say any more which of the three was meant.
  expect([rename.mock.calls.length, notices]).toEqual(isOwn ? [0, [recordEditor.menuOutdated]] : [1, []]);
});

it.each([
  ['nothing', 1],
  ['its rows are there', 0],
  ['its rows are on their way', 0],
])('the same of a name behind the cut of a long record: %s', async (how, times) => {
  const long = `{"s":"${'x'.repeat(9_000)}","a":1,"a":2,"a":3}`;
  const page = await withMenu(fileOf([long, '{"n":1}']));
  const { session, rows, items, backend, notices } = page;
  const rename = vi.spyOn(session.editors?.editor as RecordEditor, 'rename');
  const id = page.id(0);
  expect(session.place?.windows?.record(id)?.cut).toBe(true);
  session.toggleFold(session.view.lineAt(rows()[0] as Element) as LineRef);
  const rowOf = () => rows().findIndex((row) => row.textContent?.includes('"a": 2'));
  await until(() => rowOf() > 0, 'the lines');
  await settle();
  await page.openMenu(rowOf(), ['a']);
  const entry = items().find(({ textContent }) => textContent === editing.renameKey);
  if (how.includes('way')) backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
  const other = connect(backend.server);
  if (how !== 'nothing') {
    const first = { kind: 'rename' as const, container: [], id, path: ['a'], to: 'mine', nth: 1 };
    await other.ask('change.add', { file: 1, change: first });
  }
  await settle();
  expect(session.place?.windows?.isOutdated).toBe(how.includes('way'));
  entry?.click();
  await settle();
  other.transport.close();
  expect(rename.mock.calls.length).toBe(times);
  expect(notices).toEqual(times === 0 ? [recordEditor.menuOutdated] : []);
  if (times > 0) expect(rename.mock.lastCall).toEqual([expect.objectContaining({ id, nth: 2 }), ['a']]);
});

describe('the menu knows what is possible', () => {
  const ON = {
    [editing.edit]: true,
    [editing.renameKey]: false,
    [editing.insertBelow]: true,
    [editing.duplicateRecord]: true,
    [editing.deleteRecord]: true,
  };
  const FIRST = { ...ON, [editing.insertAbove]: true };

  it('in a list', async () => {
    const page = await withMenu(numbered(50));
    expect(await page.offers(0)).toEqual(FIRST);
    expect(await page.offers(1)).toEqual(ON);
    expect(await page.offers(1, ['n'])).toEqual({
      ...ON,
      ...{ [editing.editRecord]: true, [editing.renameKey]: true },
    });
    expect(Object.keys(await page.offers(0, ['n']))).toEqual([
      ...[editing.edit, editing.editRecord, editing.renameKey, editing.insertAbove, editing.insertBelow],
      ...[editing.duplicateRecord, editing.deleteRecord],
    ]);
    await page.openMenu(1);
    const danger = page.items().filter(({ classList }) => classList.contains('danger'));
    expect(danger.map(({ textContent }) => textContent)).toEqual([editing.deleteRecord]);
    // An item of a list inside has no key.
    const nested = await withMenu(fileOf(['{"a":[1]}']));
    expect((await nested.offers(0, ['a', 0]))[editing.renameKey]).toBe(false);
    expect((await nested.offers(0, ['a']))[editing.renameKey]).toBe(true);
  });

  it('above the first record only', async () => {
    const page = await withMenu(numbered(50));
    await page.change({ kind: 'insert', container: [], after: null, text: '{"new":1}' });
    page.session.goTo('first'); // it came above the screen
    await settle();
    expect(page.rows().map((row) => row.querySelector('.num')?.textContent)[1]).toBe('1');
    expect(await page.offers(0)).toEqual(FIRST);
    expect(await page.offers(1)).toEqual(ON);
    // What a filter hides above it, nobody sees.
    await page.session.setFilter('n > 3');
    await settle();
    expect(await page.offers(0)).toEqual(ON);
    await page.session.setFilter('n < 3');
    await settle();
    expect(await page.offers(0)).toEqual(FIRST);
  });

  it('in an object', async () => {
    // Large by its few long texts: to read 700,000 numbers took most of the time of a test.
    const list = Array(20).fill('x'.repeat(70_000));
    const content = [
      { key: 'meta', value: '{"v":2}' },
      { key: 'many', value: JSON.stringify(list) },
    ];
    const page = await withMenu({ ...sample, kind: 'json', content });
    const inObject = {
      ...ON,
      ...{ [editing.renameKey]: true, [editing.insertBelow]: false, [editing.duplicateRecord]: false },
    };
    expect(await page.offers(0)).toEqual({ ...inObject, [editing.insertAbove]: false });
    // A list that is too large to be shown in its record.
    expect(page.session.place?.current?.kind).toBe('compact');
    expect(await page.offers(1)).toEqual(inObject);
    expect(page.session.place?.current?.kind).toBe('lazy');
    await page.choose(1, editing.edit);
    expect(page.notices).toEqual([editing.zoomToEdit]);
  });

  it('of a broken line, a deleted and a new record', async () => {
    const broken = await withMenu(fileOf(['{"a":', '{"b":'], false));
    expect(await broken.offers(1)).toEqual({ ...ON, [editing.duplicateRecord]: false });

    const page = await withMenu(numbered(50));
    await page.change({ kind: 'delete', container: [], id: page.id(1) });
    const { [editing.deleteRecord]: _, [editing.edit]: __, ...others } = ON;
    expect(await page.offers(1)).toEqual({
      ...others,
      ...{ [editing.duplicateRecord]: false, [editing.restoreRecord]: true },
    });
    expect(await page.offers(1, ['n'])).not.toHaveProperty([editing.editRecord]);
    expect((await page.offers(1, ['n']))[editing.renameKey]).toBe(false);
    expect(page.buttons()).toEqual([records.copyValue, editing.restore, common.more]);
    await page.pick(2);
    expect(page.buttons()).toEqual([
      ...[viewBar.searchRecord, records.copyValue, records.filterByThis, common.more],
    ]);

    await page.change({ kind: 'duplicate', container: [], id: page.id(2) });
    expect(await page.offers(3)).toEqual(ON);
  });

  it('while a save runs', async () => {
    const step = new Stepper();
    const page = await withMenu(numbered(50), { saving: { steps: 3, step } });
    await page.change({ kind: 'delete', container: [], id: page.id(1) });
    page.session.changes.save(page.session.active as FileTab).catch(() => {}); // it never ends
    await until(() => page.session.active?.pending.saving !== null, 'the save');
    const off = Object.keys(FIRST).map((label) => [label, false]);
    expect(await page.offers(0)).toEqual(Object.fromEntries(off));
    await page.openMenu(0);
    const edit = page.items().find((item) => wordOf(item) === editing.edit);
    expect(edit?.querySelector('.hint')?.textContent).toBe(editing.saveFirst);
    button(common.more, $('viewport')).click();
    expect((await page.offers(1))[editing.restoreRecord]).toBe(false);
    // Nor by any other way.
    const line = page.session.view.lineAt(page.rows()[0] as Element) as LineRef;
    const { editing: rows, editor } = page.session.editors as Editors;
    const opened = [vi.spyOn(editor, 'open'), vi.spyOn(editor, 'insert'), vi.spyOn(editor, 'rename')];
    const before = page.sent().length;
    rows.editRecord(line);
    rows.insertAbove(line);
    rows.insertBelow(line);
    rows.rename(line, []);
    rows.duplicate(line);
    rows.remove(line);
    rows.restore(line);
    await settle();
    expect(page.notices).toEqual(Array(7).fill(editing.waitForSave));
    for (const spy of opened) expect(spy).not.toHaveBeenCalled();
    expect(page.sent()).toHaveLength(before);
  });
});

describe('`Edit record as JSON` is there only where `Edit` does something else', () => {
  type Menu = Awaited<ReturnType<typeof withMenu>>;
  const has = async (page: Menu, row: number, path?: ValuePath) =>
    Object.hasOwn(await page.offers(row, path), editing.editRecord);
  /** Chooses `Edit`, and says what has opened. */
  const opens = async (page: Menu, row: number, path?: ValuePath) => {
    await page.choose(row, editing.edit, path);
    const isField = document.querySelector('.value-input') !== null;
    const isEditor = page.session.place?.editor !== null;
    expect(isField).not.toBe(isEditor);
    return isField ? 'field' : 'record';
  };
  /** The row of an expanded record with this text. */
  const rowOf = (page: Menu, text: string) => {
    const at = page.rows().findIndex((row) => row.querySelector('.code')?.textContent === text);
    expect(at).toBeGreaterThanOrEqual(0);
    return at;
  };
  const unfold = async (page: Menu, row = 0) => {
    page.session.toggleFold(page.session.view.lineAt(page.rows()[row] as Element) as LineRef);
    await settle();
  };
  const MIXED = '{"s":"a","n":5,"o":{"in":1},"l":[1,2],"e":{},"twice":1,"twice":2}';

  it.each([
    ['the whole record', undefined, 'record'],
    ['a string', ['s'], 'field'],
    ['a number', ['n'], 'field'],
    ['a value in an object', ['o', 'in'], 'field'],
    ['an item of a list', ['l', 0], 'field'],
    ['an object', ['o'], 'record'],
    ['a list', ['l'], 'record'],
    ['an empty object', ['e'], 'record'],
    ['the first of two with one name', ['twice'], 'record'],
  ] as [string, ValuePath | undefined, string][])('of a closed record: %s', async (_, path, what) => {
    const page = await withMenu(fileOf([MIXED]));
    expect(await has(page, 0, path)).toBe(what === 'field');
    expect(await opens(page, 0, path)).toBe(what);
  });

  it.each([
    ['the first line', '{', 'record'],
    ['a string', '"s": "a",', 'field'],
    ['a number', '"n": 5,', 'field'],
    ['an open object', '"o": {', 'record'],
    ['an open list', '"l": [', 'record'],
    ['the last line', '}', 'record'],
    ['the first of two with one name', '"twice": 1,', 'record'],
    ['the last of two with one name', '"twice": 2', 'field'],
  ])('of an expanded record: %s', async (_, text, what) => {
    const page = await withMenu(fileOf([MIXED]));
    await unfold(page);
    const row = text === '}' ? page.rows().length - 1 : rowOf(page, text);
    expect(await has(page, row)).toBe(what === 'field');
    expect(await opens(page, row)).toBe(what);
  });

  it('of an object that is closed in an expanded record', async () => {
    const page = await withMenu(fileOf([MIXED]));
    await unfold(page);
    const row = rowOf(page, '"o": {');
    await unfold(page, row);
    expect(page.session.view.lineAt(page.rows()[row] as Element)?.kind).toBe('folded');
    expect(await has(page, row)).toBe(false);
    expect(await opens(page, row)).toBe('record');
  });

  it('of a record that is one value', async () => {
    const page = await withMenu(fileOf(['5', '[1]']));
    expect([await has(page, 0), await has(page, 1)]).toEqual([true, false]);
    expect(await opens(page, 0)).toBe('field');
  });

  it('in a file that is one object', async () => {
    const content = [
      { key: 'name', value: '"a"' },
      { key: 'meta', value: '{"v":2}' },
    ];
    const page = await withMenu({ ...sample, kind: 'json', content });
    expect([await has(page, 0), await has(page, 1), await has(page, 1, ['v'])]).toEqual([true, false, true]);
    expect(await opens(page, 0)).toBe('field');
  });

  it('a text that is cut is not known yet, and both stay', async () => {
    const page = await withMenu(fileOf([`{"s":"${'x'.repeat(300_000)}","o":{"in":1}}`]));
    expect(await has(page, 0)).toBe(false);
    expect(await has(page, 0, ['s'])).toBe(true);
  });

  it('a broken line', async () => {
    const page = await withMenu(fileOf(['{"a":'], false));
    expect(await has(page, 0)).toBe(false);
    expect(await opens(page, 0)).toBe('record');
  });

  it('a deleted record has neither', async () => {
    const page = await withMenu(fileOf([MIXED, MIXED]));
    await page.change({ kind: 'delete', container: [], id: page.id(1) });
    for (const path of [undefined, ['n']]) {
      const offers = await page.offers(1, path);
      expect(offers).not.toHaveProperty([editing.edit]);
      expect(offers).not.toHaveProperty([editing.editRecord]);
    }
  });
});

it('each entry does what it says', async () => {
  const page = await withMenu(numbered(50));
  const { session, choose, id, notices, rows, sent } = page;
  const editor = session.editors?.editor as RecordEditor;
  const open = vi.spyOn(editor, 'open').mockImplementation(() => {});
  const insert = vi.spyOn(editor, 'insert').mockImplementation(() => {});
  const rename = vi.spyOn(editor, 'rename').mockImplementation(() => {});
  const line = expect.objectContaining({ id: id(0), path: [] });
  await choose(0, editing.editRecord, ['n']);
  expect(open.mock.calls).toEqual([[line]]);
  await choose(0, editing.insertAbove);
  await choose(0, editing.insertBelow);
  expect(insert.mock.calls).toEqual([
    [line, true],
    [line, false],
  ]);
  await choose(0, editing.renameKey, ['n']);
  expect(rename.mock.calls).toEqual([[line, ['n']]]);
  expect(sent()).toEqual([]);

  const target = id(1);
  await choose(1, editing.duplicateRecord);
  expect(sent()).toMatchObject([{ change: { kind: 'duplicate', container: [], id: target } }]);
  expect(notices).toEqual(['Duplicated below']);
  expect(rows()[2]?.querySelector('.num')?.textContent).toBe('new');
  expect(document.activeElement).toBe($('viewport'));

  await choose(1, editing.deleteRecord);
  expect(sent().at(-1)).toMatchObject({ change: { kind: 'delete', container: [], id: target } });
  expect(rows()[1]?.className).toContain('deleted');
  button('Restore').click();
  await settle();
  expect(sent().at(-1)).toMatchObject({ op: 'change.revert' });
  expect(rows()[1]?.className).not.toContain('deleted');
  await choose(1, editing.deleteRecord);
  await choose(1, editing.restoreRecord);
  expect(rows()[1]?.className).not.toContain('deleted');
  expect(notices).toEqual(['Duplicated below']);
});

it('delete of a new record takes it back', async () => {
  const page = await withMenu(numbered(50));
  const { session, change, choose, sent, notices, rows, backend } = page;
  await change({ kind: 'duplicate', container: [], id: page.id(1) });
  const made = page.id(2);
  await change({ kind: 'set', container: [], id: made, path: ['n'], text: '7' });
  await change({ kind: 'insert', container: [], after: made, text: '{"last":1}' });
  const [first] = session.active?.pending.entries ?? [];
  expect(first).toBeUndefined(); // nobody has asked for them
  await choose(2, editing.deleteRecord);
  expect(sent().at(-1)).toMatchObject({ op: 'change.revert', seq: 1 });
  expect(rows()[2]?.textContent).toContain('"last"');
  expect(session.active?.pending.count).toBe(1);
  await choose(2, editing.deleteRecord);
  expect(session.active?.pending.count).toBe(0);
  expect(rows()[2]?.querySelector('.num')?.textContent).toBe('3');
  expect(notices).toEqual([]);

  // It is among older ones that were not asked for at first.
  await change({ kind: 'insert', container: [], after: page.id(0), text: '{"old":1}' });
  const seq = 4;
  const listed: (number | undefined)[] = [];
  backend.reply = (message) => {
    if (message.op !== 'change.list') return undefined;
    listed.push(message.before);
    const facts = { rev: session.active?.pending.rev, undoable: true, redoable: false };
    const entry = { seq: 9, kind: 'delete', container: [], id: '0', number: 1 };
    if (message.before === undefined) return { ...facts, changes: [entry], older: 1 };
    return { ...facts, changes: [{ ...entry, seq, kind: 'insert', id: page.id(1), after: '' }] };
  };
  await choose(1, editing.deleteRecord);
  await until(() => sent().at(-1)?.op === 'change.revert' && sent().length === 7, 'the revert');
  expect(sent().at(-1)).toMatchObject({ seq });
  expect(listed.slice(0, 2)).toEqual([undefined, 9]);

  // It is not among them at all, or they cannot be read.
  await change({ kind: 'insert', container: [], after: page.id(0), text: '{"old":1}' });
  const before = sent().length;
  backend.reply = ({ op }) => (op === 'change.list' ? failure('internal') : undefined);
  await choose(1, editing.deleteRecord);
  expect(sent()).toHaveLength(before);
  expect(notices).toEqual(['The server says internal.', editing.noSuchChange]);
  // Or only the older ones cannot.
  backend.reply = (message) => {
    if (message.op !== 'change.list') return undefined;
    if (message.before !== undefined) return failure('internal');
    const entry = { seq: 9, kind: 'delete', container: [], id: '0', number: 1 };
    const facts = { rev: session.active?.pending.rev, undoable: true, redoable: false };
    return { ...facts, changes: [entry], older: 1 };
  };
  await choose(1, editing.deleteRecord);
  expect(sent()).toHaveLength(before);
  expect(new Set(notices.slice(2))).toEqual(new Set(['The server says internal.', editing.noSuchChange]));
});

it('another file is on the screen before the changes are listed', async () => {
  const page = await withMenu(numbered(50), { samples: [numbered(50), { ...numbered(5), name: 'b.jsonl' }] });
  const { session, change, choose, sent, notices, backend } = page;
  await change({ kind: 'duplicate', container: [], id: page.id(1) });
  backend.reply = ({ op }) => (op === 'change.list' ? 'hold' : undefined);
  await choose(2, editing.deleteRecord);
  session.activate(session.files[1] as FileTab);
  backend.release();
  await settle();
  expect(sent().map(({ op }) => op)).toEqual(['change.add']);
  expect(notices).toEqual([]);
});

it('a duplicate that is refused is not told as made', async () => {
  const page = await withMenu(numbered(50));
  page.backend.reply = ({ op }) => (op === 'change.add' ? failure('change_refused') : undefined);
  await page.choose(1, editing.duplicateRecord);
  expect(page.notices).toEqual(['The server says change_refused.']);
});

it('a new record that is taken back leaves the one beside it current', async () => {
  const page = await withMenu(numbered(5));
  const { session, change, choose, rows } = page;
  const status = () => $('viewport').querySelector('.said')?.textContent ?? '';
  const current = () =>
    rows()
      .find((row) => row.classList.contains('current'))
      ?.querySelector('.num');
  const press = (key: string) =>
    $('viewport').dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  await change({ kind: 'duplicate', container: [], id: page.id(1) });
  press('Shift'); // a key was used last
  await choose(2, editing.deleteRecord);
  expect(current()?.textContent).toBe('3');
  await until(() => status() !== '', 'a sentence');
  expect(status()).toBe('Record 3, collapsed, 2 keys');
  press('ArrowDown');
  await settle();
  expect(current()?.textContent).toBe('4');
  // The last one leads to the one above it.
  await change({ kind: 'duplicate', container: [], id: page.id(4) });
  await choose(5, editing.deleteRecord);
  expect(current()?.textContent).toBe('5');
  // Another line that is current stays so.
  await change({ kind: 'duplicate', container: [], id: page.id(1) });
  await page.pick(0);
  session.editors?.editing.remove(session.view.lineAt(rows()[2] as Element) as LineRef);
  await settle();
  expect([rows().length, current()?.textContent]).toEqual([5, '1']);
  // It is refused, and something else changes: the line stays.
  await change({ kind: 'duplicate', container: [], id: page.id(1) });
  page.backend.reply = ({ op }) => (op === 'change.revert' ? failure('change_refused') : undefined);
  await choose(2, editing.deleteRecord);
  await change({ kind: 'set', container: [], id: page.id(0), path: ['n'], text: '9' });
  expect(current()?.textContent).toBe('new');
});

it('pointing at a row starts no search', async () => {
  const step = new Stepper();
  const page = await withMenu(numbered(5_000), { filtering: { records: 100, step } });
  const { session, backend, rows } = page;
  const setting = session.setFilter('n == 2500 or n == 2600');
  await settle();
  await setting;
  for (let i = 0; i < 27; i++) step.next();
  session.goTo({ fraction: 0.5 });
  await until(() => rows()[0]?.textContent?.includes('2500') === true, 'the match');
  await settle();
  const back = () => backend.requests('view.window').filter(({ dir }) => dir === -1).length;
  const before = back();
  rows()[0]?.dispatchEvent(new Event('pointermove', { bubbles: true }));
  await settle();
  expect(back()).toBe(before);
  await page.offers(0);
  expect(back()).toBe(before);
});

it('zoom into a changed record asks first', async () => {
  const page = await withMenu(fileOf(['{"a":[1,2],"b":[3]}', '{"a":[4]}']));
  const { backend, session, change, choose, notices } = page;
  const asked = () => backend.requests('container.find');
  await change({ kind: 'rename', container: [], id: page.id(0), path: ['a'], to: 'c' });
  await choose(0, suggestions.zoomIn, ['c']);
  await until(() => session.place?.path.length === 2, 'the list');
  expect(asked()).toMatchObject([{ record: '0', path: ['c'] }]);
  expect(session.place?.path).toEqual(['0', 'a']); // as it is called in the file
  session.zoomTo([]);
  await settle();

  await change({ kind: 'set', container: [], id: page.id(0), path: ['b'], text: '[5,6]' });
  await choose(0, suggestions.zoomIn, ['b']);
  expect([asked().length, session.place?.path, notices]).toEqual([2, [], [editing.notInTheFile]]);
  // One that nobody has changed is not asked about.
  await choose(1, suggestions.zoomIn, ['a']);
  await until(() => session.place?.path.length === 2, 'the other list');
  expect(asked()).toHaveLength(2);
});

describe('everything has a key', () => {
  it('the menu key opens the menu', async () => {
    const { key, items, session, viewport } = await withKeys(['{"a":1}', '{"a":2}']);
    const isOpen = () => items().length > 0;
    expect(await key('ContextMenu')).toBe(true);
    expect(isOpen()).toBe(true);
    expect(items()).toContain(document.activeElement);
    // The browser opens none of its own.
    const native = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    viewport.dispatchEvent(native);
    expect(native.defaultPrevented).toBe(true);
    await key('Escape', {}, document.activeElement as Element);
    expect(isOpen()).toBe(false);
    viewport.focus();
    expect(await key('F10')).toBe(false);
    expect(isOpen()).toBe(false);
    expect(await key('F10', { shiftKey: true })).toBe(true);
    expect(isOpen()).toBe(true);
    await key('Escape', {}, document.activeElement as Element);
    // That of the pointer is left to the browser.
    viewport.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    const byPointer = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    viewport.dispatchEvent(byPointer);
    expect(byPointer.defaultPrevented).toBe(false);

    // A picked value: the menu is about that.
    viewport.focus();
    await key('.');
    await key('ContextMenu');
    expect(items()[0]?.querySelector('.hint')?.textContent).toBe('a');
    const rename = vi.spyOn(session.editors?.editor as RecordEditor, 'rename');
    items()
      .find(({ textContent }) => textContent === editing.renameKey)
      ?.click();
    expect(rename).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ id: '0' }), ['a']);
  });

  it('a line that has to be read again gets the menu when it is there', async () => {
    const texts = Array.from({ length: 5_000 }, (_, n) => `{"a":${n}}`);
    const { key, items, session, backend, rows } = await withKeys(texts);
    session.goTo({ fraction: 0.8 });
    await settle();
    backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    await key('ContextMenu');
    session.emit('frame');
    expect(items()).toEqual([]);
    backend.release();
    await until(() => items().length > 0, 'the menu');
    expect(rows().find((row) => row.classList.contains('current'))?.textContent).toContain('"a":0');
  });

  it('a menu that was asked for goes with its list', async () => {
    const texts = Array.from({ length: 5_000 }, (_, n) => `{"a":${n}}`);
    const { key, items, session, backend } = await withKeys(texts);
    session.goTo({ fraction: 0.8 });
    await settle();
    backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    await key('ContextMenu');
    backend.release();
    await session.setFilter('a > 7');
    session.emit('place');
    const line = session.view.lineAt(document.querySelector('.flow .row') as Element) as LineRef;
    session.view.showLine?.(line);
    await settle();
    expect(items()).toEqual([]);
  });

  it('the line comes back for it, and without one there is no menu', async () => {
    const texts = Array.from({ length: 200 }, (_, n) => `{"a":${n}}`);
    const { key, items, rows, viewport, session } = await withKeys(texts);
    const event = new WheelEvent('wheel', { deltaY: 2_000, bubbles: true, cancelable: true });
    Object.defineProperty(event, 'ctrlKey', { value: false });
    viewport.dispatchEvent(event);
    await settle();
    expect(rows()[0]?.textContent).not.toContain('"a":0');
    await key('ContextMenu');
    await until(() => items().length > 0, 'the menu');
    expect(rows().some((row) => row.classList.contains('current'))).toBe(true);
    expect(session.place?.current?.id).toBe('0');

    const page = await withRecords(numbered(5));
    const press = async (target: Element) => {
      target.dispatchEvent(new KeyboardEvent('keydown', { key: 'ContextMenu', bubbles: true }));
      await settle();
      return page.items().length;
    };
    expect(await press($('viewport'))).toBe(0);
    await page.pick(1);
    // The key of a field is its own, and so are rows that are out of date.
    expect(await press($('viewport').appendChild(h('input')))).toBe(0);
    const waiting = vi.spyOn(page.session.view, 'waiting', 'get').mockReturnValue(true);
    const back = vi.spyOn(page.session.view, 'showLine');
    expect(await press($('viewport'))).toBe(0);
    expect(back).not.toHaveBeenCalled();
    waiting.mockRestore();
    expect(await press($('viewport'))).toBeGreaterThan(0);
  });

  it('what a key has done from the menu is said', async () => {
    const { key, items } = await withKeys(['{"a":{"b":1}}', '{"a":2}']);
    const status = () => $('viewport').querySelector('.said')?.textContent ?? '';
    const choose = async (label: string, isByPointer = false) => {
      await key('ContextMenu');
      const item = items().find(({ textContent }) => textContent === label) as HTMLElement;
      if (isByPointer) item.dispatchEvent(new Event('pointerdown', { bubbles: true }));
      item.click();
      await settle();
    };
    await choose(records.unfoldFully);
    await until(() => status() !== '', 'a sentence');
    expect(status()).toBe('Record 1, expanded, 1 key');
    await choose(editing.deleteRecord);
    await until(() => status() !== '', 'a sentence');
    expect(status()).toBe('Record 1, expanded, 1 key, deleted');
    await choose(editing.restoreRecord, true);
    expect($('viewport').querySelector('.row.deleted')).toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 250));
    expect(status()).toBe('');
  });
});

it('the actions leave room for the words beside a line', async () => {
  const page = await withMenu(numbered(50));
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(110);
  const group = () => $('viewport').querySelector<HTMLElement>('.row-actions');
  await page.session.setFilter('n < 3');
  await settle();
  await page.pick(0);
  expect(group()?.style.right).toBe('18px');
  await page.change({ kind: 'set', container: [], id: page.id(0), path: ['n'], text: '9' });
  expect(group()?.style.right).toBe('128px');
});

it('the actions leave room for the button behind a long text', async () => {
  const page = await withMenu(fileOf([`{"s":${JSON.stringify('x'.repeat(500))},"n":1}`]));
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(110);
  const right = () => $('viewport').querySelector<HTMLElement>('.row-actions')?.style.right;
  page.session.toggleFold(page.session.view.lineAt(page.rows()[0] as Element) as LineRef);
  await settle();
  await page.pick(2);
  expect(right()).toBe('18px');
  await page.pick(1);
  expect(right()).toBe('128px');
});
