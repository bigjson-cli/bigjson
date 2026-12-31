// @vitest-environment happy-dom
// A list of several files on the whole page. Nothing is edited there yet, and the page says why wherever
// one would edit; and what the page says around the list names the file it is about.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { FileTab, LineRef } from '../src/files.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import { Session } from '../src/session.ts';
import * as banners from '../src/texts/banners.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

let session: Session;
let backend: TestBackend;
beforeEach(async () => {
  giveSizes();
  document.body.replaceChildren();
  const samples = ['a', 'b', 'c'].map((name) => ({
    ...fileOf([0, 1, 2].map((n) => `{"f":"${name}","n":${n}}`)),
    name: `${name}.jsonl`,
  }));
  backend = new TestBackend(new DemoServer({ samples, sessions: [] }));
  buildLayout(document.body);
  session = new Session(testClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  await session.start();
  await settle();
});
afterEach(() => {
  closePages();
  session.client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const WHY = 'Show one file to edit its records';
const rows = () => [...$('viewport').querySelectorAll<HTMLElement>('.flow .row')];
const line = (row: number) => session.view.lineAt(rows()[row] as Element) as LineRef;
const file = (at: number) => session.files[at] as FileTab;
async function show(...at: number[]): Promise<void> {
  session.choose({ files: at.map((one) => file(one).info.id), before: null, last: null });
  await until(() => rows().length === 3 * at.length, 'the rows of the files');
  await settle();
}
async function select(row: number): Promise<void> {
  session.view.select?.(line(row));
  session.view.focus();
  await settle();
}
const button = (name: string) =>
  $('viewport').querySelector(`.row-actions [aria-label="${name}"]`) as HTMLButtonElement;
const itemsOf = (menu: Element | null) =>
  [...(menu?.querySelectorAll<HTMLButtonElement>('button.item') ?? [])].map((it) => ({
    text: it.querySelector('.text')?.textContent,
    hint: it.querySelector('.hint')?.textContent ?? '',
    isOff: it.disabled || it.getAttribute('aria-disabled') === 'true',
  }));
const EDITS = [
  'Edit',
  'Edit record as JSON',
  'Rename key…',
  'Insert record below',
  'Duplicate record',
  'Delete record',
];

it('`Edit` in the menu of a row is on again with one file', async () => {
  const edit = async (row: number) => {
    await select(row);
    button('More').click();
    const found = itemsOf(document.querySelector('.popover .menu')).find(({ text }) => text === 'Edit');
    button('More').click(); // closes it
    return found;
  };
  await show(0, 1);
  expect(await edit(4)).toEqual({ text: 'Edit', hint: 'show one file first', isOff: true });
  await show(1);
  expect(await edit(1)).toEqual({ text: 'Edit', hint: 'Enter', isOff: false });
});

it('the menu of a row has its entries, off, with one reason', async () => {
  await show(0, 1);
  await select(4);
  button('More').click();
  const items = itemsOf(document.querySelector('.popover .menu')).filter(({ text }) =>
    EDITS.includes(text ?? ''),
  );
  expect(items.map(({ text }) => text)).toEqual(EDITS);
  expect(items.every(({ isOff }) => isOff)).toBe(true);
  expect(items.map(({ hint }) => hint)).toEqual(['show one file first', '', '', '', '', '']);
});

it('no other way leads to a change either', async () => {
  await show(0, 1);
  const editing = session.editors?.editing;
  const of = line(4);
  const ways: [string, () => void][] = [
    ['a value', () => editing?.edit(of, ['n'])],
    ['a record', () => editing?.editRecord(of)],
    ['a key', () => editing?.rename(of, ['n'])],
    ['a new one below', () => editing?.insertBelow(of)],
    ['a new one above', () => editing?.insertAbove(of)],
    ['a new one in an empty list', () => editing?.insertAbove(null)],
    ['a copy', () => editing?.duplicate(of)],
    ['delete', () => editing?.remove(of)],
    ['restore', () => editing?.restore(of)],
  ];
  const tell = vi.spyOn(session, 'tell');
  for (const [name, run] of ways) {
    tell.mockClear();
    run();
    await settle();
    expect(tell.mock.calls, name).toEqual([[WHY]]);
  }
  expect(backend.requests('change.add')).toEqual([]);
  expect(session.changes.edited).toBeNull();
});

it('the menu of the bar says why all matches cannot be changed, and nothing exported', async () => {
  await show(0, 1);
  await session.setFilter('n = 1');
  await settle();
  $('view-menu').click();
  const bulk = () =>
    itemsOf(document.querySelector('.view-menu')).find(({ text }) => text?.startsWith('Bulk'));
  // It would write the file of the first row alone.
  const exports = () =>
    itemsOf(document.querySelector('.view-menu')).find(({ text }) => text?.startsWith('Export'));
  expect(exports()).toEqual({ text: 'Export…', hint: 'show one file first', isOff: true });
  expect(bulk()).toEqual({ text: 'Bulk edit', hint: 'show one file first', isOff: true });
  session.choose({ files: [file(1).info.id], before: null, last: null });
  await settle();
  expect(bulk()).toMatchObject({ hint: '', isOff: false });
  expect(exports()).toEqual({ text: 'Export 1 record…', hint: '', isOff: false });
});

it('the bar and the drawer name the file they speak of', async () => {
  await show(0);
  session.editors?.editing.remove(line(1));
  await settle();
  const said = () => ($('pending').hidden ? null : $('pending-text').textContent);
  expect(said()).toBe('1 pending change');
  await show(0, 1);
  expect(said()).toBe('a.jsonl · 1 pending change');
  $('pending-review').click();
  await settle();
  expect($('drawer').querySelector('footer')?.textContent).toContain('a.jsonl · 1 pending change');
  $('pending-undo').click();
  await settle();
  expect([file(0).pending.count, file(1).pending.count]).toEqual([0, 0]);
  expect(said()).toBeNull();
});

it('the banner names each file in view that was replaced on the disk', async () => {
  await show(0, 1);
  const said = () => {
    const banner = document.querySelector<HTMLElement>('.banner.disk');
    return banner?.hidden ? null : [...(banner?.children ?? [])].map(({ textContent }) => textContent);
  };
  const changed = (name: string) => [banners.changed(name), 'Reload'];
  const replaced = (at: number) =>
    backend.push({ ev: 'file.changed', file: file(at).info.id, what: 'changed', canSaveAs: true });
  expect(said()).toBeNull();
  replaced(1);
  expect(said()).toEqual(changed('b.jsonl'));
  replaced(0);
  // First that of the first row, and then the other one.
  expect(said()).toEqual(changed('a.jsonl'));
  // The user has scrolled to the second file, and back.
  session.standAt(file(1));
  expect(said()).toEqual(changed('b.jsonl'));
  session.standAt(file(0));
  expect(said()).toEqual(changed('a.jsonl'));
  const reload = async () => {
    document.querySelector<HTMLElement>('.banner.disk button')?.click();
    await settle();
  };
  await reload();
  expect(said()).toEqual(changed('b.jsonl'));
  await reload();
  expect(said()).toBeNull();
  expect(backend.requests('file.reload').map((ask) => ask.file)).toEqual([file(0).info.id, file(1).info.id]);
  expect(rows()).toHaveLength(6);
});

it('a record of each file opens, closes and opens to the end', async () => {
  const texts = () =>
    rows().map((row) => row.querySelector('.code')?.textContent?.replaceAll('\u00a0', ' ') ?? '');
  const arrow = (row: number) => rows()[row]?.querySelector('.fold') as HTMLElement;
  const click = async (row: number, isFull = false) => {
    arrow(row).dispatchEvent(new MouseEvent('click', { bubbles: true, altKey: isFull }));
    await settle();
  };
  await show(0, 1);
  const closed = texts();
  // The second record of the second file, and then of the first one.
  for (const row of [4, 1]) {
    await click(row);
    expect([rows().length, line(row).kind]).toEqual([9, 'open']);
    await click(row);
    expect(texts()).toEqual(closed);
    await click(row, true);
    expect([rows().length, line(row).kind]).toEqual([9, 'open']);
    await click(row);
    expect(texts()).toEqual(closed);
  }
});

it('the banner names the file also when its pending changes are in the way', async () => {
  await show(1);
  session.editors?.editing.remove(line(1));
  await settle();
  backend.push({ ev: 'file.changed', file: file(1).info.id, what: 'changed', canSaveAs: true });
  const said = () => document.querySelector('.banner.disk span')?.textContent;
  const TEXT = 'This file changed on the disk. Its pending changes cannot be applied to it.';
  expect(said()).toBe(TEXT);
  await show(0, 1);
  expect(said()).toBe(`b.jsonl · ${TEXT}`);
});

/** Of each record on the screen: its file and whether it is open. */
const opened = () =>
  rows().flatMap((_, at) => {
    const { file: of, kind, path } = line(at);
    const name = session.files.find(({ info }) => info.id === of)?.info.name[0];
    return path.length === 0 && (kind === 'open' || kind === 'compact') ? [`${name}:${kind}`] : [];
  });
const level = (text: string) =>
  [...document.querySelectorAll<HTMLElement>('.view-menu .levels button')].find(
    ({ textContent }) => textContent === text,
  ) as HTMLElement;
const pressed = () =>
  [...document.querySelectorAll('.view-menu .levels [aria-checked="true"]')].map((it) => it.textContent);
const collapse = () =>
  itemsOf(document.querySelector('.view-menu')).find(({ text }) => text === 'Collapse all');

it('the levels and `Collapse all` are for the records of all files in view', async () => {
  await show(0, 1);
  const all = (kind: string) => ['a', 'b'].flatMap((name) => Array(3).fill(`${name}:${kind}`));
  $('view-menu').click();
  expect([pressed(), collapse()?.isOff]).toEqual([[], true]);
  level('2').click();
  await settle();
  expect(opened()).toEqual(all('open'));
  expect([pressed(), collapse()?.isOff]).toEqual([['2'], false]);
  // The third file was not in view: it is as a file that is opened anew, and one level is not that of all.
  session.choose({ files: session.files.map(({ info }) => info.id), before: null, last: null });
  await settle();
  expect([pressed(), collapse()?.isOff]).toEqual([[], false]);
  // Records of the first file are open, while another one stands at the top.
  session.standAt(file(2));
  expect(collapse()?.isOff).toBe(false);
  session.foldAll(false);
  await settle();
  expect(opened()).toEqual([...all('compact'), ...Array(3).fill('c:compact')]);
  expect(collapse()?.isOff).toBe(true);
});
