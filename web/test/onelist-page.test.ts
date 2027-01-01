// @vitest-environment happy-dom
// A list of several files on the whole page: what it offers for a record, and that what the page says
// around the list names the file it is about.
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
const EDITS = ['Edit', 'Rename key…', 'Insert record below', 'Duplicate record', 'Delete record'];

it.each([
  ['a whole record', false, EDITS],
  ['a value', true, [...EDITS.slice(0, 1), 'Edit record as JSON', ...EDITS.slice(1)]],
])('the menu of a row has the same entries as with one file: %s', async (_, isPicked, edits) => {
  const entries = async (row: number) => {
    await select(row);
    if (isPicked) $('viewport').dispatchEvent(new KeyboardEvent('keydown', { key: '.', bubbles: true }));
    button('More').click();
    const items = itemsOf(document.querySelector('.popover .menu'));
    button('More').click(); // closes it
    return items;
  };
  await show(1);
  const alone = await entries(1);
  expect(alone.map(({ text }) => text).filter((text) => edits.includes(text ?? ''))).toEqual(edits);
  expect(alone.some(({ text }) => text === 'Edit record as JSON')).toBe(isPicked);
  await show(0, 1);
  expect(await entries(4)).toEqual(alone);
});

it('in an empty list of several files no file is meant, so none gets a record', async () => {
  await show(0, 1);
  session.editors?.editing.insertAbove(null);
  await settle();
  expect(session.changes.edited).toBeNull();
  expect(backend.requests('change.add')).toEqual([]);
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
