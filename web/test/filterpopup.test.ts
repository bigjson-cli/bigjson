// @vitest-environment happy-dom
// The popup of the filter: its views, its foot, its keys, and what `Apply` does. The tree and the
// lists beside it are stand-ins here.
import { readFileSync } from 'node:fs';
import { afterEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { $, h, keyLabel } from '../src/dom.ts';
import type { FilterDraft } from '../src/filterdraft.ts';
import { type FilterPopup, mountFilterPopup, type PopupHost, type PopupPart } from '../src/filterpopup.ts';
import type { Level, Row } from '../src/filtertext.ts';
import { openPopover, resetLayers } from '../src/layers.ts';
import type { Session } from '../src/session.ts';
import { data } from '../src/text.ts';
import * as common from '../src/texts/common.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as filterPopup from '../src/texts/filter_popup.ts';
import { type TestBackend, until } from './backend.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage } from './panels-page.ts';
import { fileOf } from './view.ts';

// The bar has the popup of the page, and not this one with its stand-ins.
vi.mock('../src/searchbar.ts', async () => {
  const { $, h } = await import('../src/dom.ts');
  return { mountSearchBar: () => $('search-bar').append(h('i', { id: 'count-progress' })) };
});

afterEach(() => {
  closePages();
  vi.restoreAllMocks();
});

const few = (name = 'few.jsonl') => ({
  ...fileOf(Array.from({ length: 100 }, (_, n) => JSON.stringify({ level: n % 2 ? 'error' : 'info', n }))),
  name,
});

interface Made {
  popup: PopupHost;
  field: string | undefined;
  changed: number;
  isClosed: boolean;
}

interface Opened {
  backend: TestBackend;
  session: Session;
  popup: FilterPopup;
  trees: Made[];
  lists: Made[];
  draft(): FilterDraft;
}

const toasts = () => [...document.querySelectorAll('.toast')].map((one) => one.textContent);

/** A toast stands for 3.5 seconds. */
function shortenToasts(): void {
  const later = globalThis.setTimeout;
  vi.spyOn(globalThis, 'setTimeout').mockImplementation(((run: () => void, time?: number) =>
    later(run, time === 3_500 ? 30 : time)) as typeof setTimeout);
}

/** Takes away the toasts, those that wait among them, and leaves the popup open. */
async function goneToasts(): Promise<string[]> {
  const said: string[] = [];
  for (let one = toasts()[0]; one != null; one = toasts()[0]) {
    said.push(one);
    await until(() => toasts()[0] !== one, 'the next toast');
  }
  return said;
}

const LEFT = 'box-of-the-tree';

async function page(samples: SampleFile[] = [few()], options = {}): Promise<Opened> {
  const { backend, session } = await openPage({ samples, ...options });
  $('content').prepend(h('button', { type: 'button', id: 'filter-button' }, data('Filter')));
  const trees: Made[] = [];
  const lists: Made[] = [];
  const part = (all: Made[], popup: PopupHost, field?: string): PopupPart => {
    const made: Made = { popup, field, changed: 0, isClosed: false };
    all.push(made);
    const input = h('input', { id: all === trees ? LEFT : 'box-of-the-lists' });
    return {
      host: h('div', {}, input),
      changed: () => {
        made.changed += 1;
      },
      focus: () => input.focus(),
      close: () => {
        made.isClosed = true;
      },
    };
  };
  const popup = mountFilterPopup(session, {
    tree: (host, { field }) => part(trees, host, field),
    lists: (host) => part(lists, host),
  });
  return {
    ...{ backend, session, popup, trees, lists },
    draft: () => session.draftOf(session.place as NonNullable<Session['place']>),
  };
}

const frame = () => document.querySelector<HTMLElement>('.filter-popup');
const inPopup = <E extends HTMLElement>(selector: string) => frame()?.querySelector(selector) as E;
const area = () => inPopup<HTMLTextAreaElement>('textarea');
const state = () => inPopup('.popup-foot [role="status"]').textContent;
const named = (name: string) =>
  [...(frame()?.querySelectorAll('button') ?? [])].find((one) => one.textContent?.startsWith(name));
const apply = () => named(filterPopup.apply) as HTMLButtonElement;
const says = (text: string) => until(() => state() === text, `“${text}”, and not “${state()}”`);

/** Types a text as a user does: the whole of it at once, the caret at its end. */
function type(value: string): void {
  const field = area();
  field.focus();
  field.value = value;
  field.setSelectionRange(value.length, value.length);
  field.dispatchEvent(new InputEvent('input', { bubbles: true }));
}

/** Presses a key where the focus is. Whether somebody took it. */
function key(name: string, more: KeyboardEventInit = {}): boolean {
  const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...more });
  (document.activeElement ?? document.body).dispatchEvent(event);
  return event.defaultPrevented;
}

const row = (field: string, op: string, ...right: string[]): Row => ({
  ...{ not: false, field, op, rightIs: 'value' },
  right: right.map((text) => ({ is: 'text', text })),
});
const level = (...nodes: Level['nodes']): Level => ({ not: false, join: 'and', nodes });

async function openCode(opened: Opened): Promise<void> {
  opened.session.setFilterView('code');
  opened.popup.open();
  await until(() => state() !== '', 'the state');
}

it('the popup opens in the view used last', async () => {
  const { session, popup, trees } = await page();
  popup.open();
  expect(popup.isOpen).toBe(true);
  expect(frame()?.getAttribute('role')).toBe('dialog');
  expect(document.activeElement?.id).toBe(LEFT);
  const [code, tree] = [named(filterPopup.code), named(filterPopup.tree)];
  expect([code, tree].map((tab) => tab?.getAttribute('aria-selected'))).toEqual(['false', 'true']);
  expect(inPopup('kbd').textContent).toBe('Enter');
  expect(named(filterPopup.tidyUp)?.hidden).toBe(true);
  code?.click();
  expect(document.activeElement).toBe(area());
  expect(trees[0]?.isClosed).toBe(true);
  expect(session.filterView).toBe('code');
  expect(inPopup('kbd').textContent).toBe(keyLabel('Enter'));
  expect(named(filterPopup.tidyUp)?.hidden).toBe(false);
  popup.close();
  expect([popup.isOpen, frame()]).toEqual([false, null]);
  popup.open();
  expect(area()).not.toBeNull();
  // The arrows go from tab to tab, and only the chosen one is a stop of `Tab`.
  named(filterPopup.code)?.focus();
  key('ArrowRight');
  expect(document.activeElement).toBe(named(filterPopup.tree));
  expect(session.filterView).toBe('tree');
  expect([named(filterPopup.code)?.tabIndex, named(filterPopup.tree)?.tabIndex]).toEqual([-1, 0]);
});

it('a field opens the tree with a row for it', async () => {
  const opened = await page();
  const { popup, trees, session } = opened;
  await openCode(opened);
  popup.open({ field: 'n' });
  expect(trees.map(({ field }) => field)).toEqual(['n']);
  expect(session.filterView).toBe('tree');
  popup.close();
  popup.open({ field: 'level' });
  expect(trees.map(({ field }) => field)).toEqual(['n', 'level']);
  // Without one, what is open stays as it is.
  popup.open();
  expect(trees).toHaveLength(2);
});

it('the state of the draft', async () => {
  const opened = await page();
  const { session, draft } = opened;
  await openCode(opened);
  expect(state()).toBe(filterPopup.noFilter);
  expect([apply().disabled, named(filterPopup.clear)?.disabled]).toEqual([false, true]);
  type('level == "error"');
  await says(filterPopup.notAppliedYet);
  expect([apply().disabled, named(filterPopup.clear)?.disabled]).toEqual([false, false]);
  await session.setFilter('level == "error"');
  await says(filterPopup.applied);
  // White space is no difference, and another word is.
  type('level ==\n  "error"');
  await says(filterPopup.applied);
  type('level == "info"');
  await says(filterPopup.notAppliedYet);
  type('level === "error"\nand n > 1');
  await until(() => inPopup('.error') !== null, 'the error');
  expect(state()?.endsWith(filterBar.atLineColumn(9, 1, ''))).toBe(true);
  expect(apply().disabled).toBe(true);
  expect(named(filterPopup.tidyUp)?.disabled).toBe(true);
  type('n > 1\nand level === "error"');
  await until(() => state()?.endsWith(filterBar.atLineColumn(13, 2, '')) === true, 'the second line');
  type('');
  await says(filterPopup.notAppliedYet);
  expect(apply().disabled).toBe(false);

  named(filterPopup.tree)?.click();
  void draft().setTree(level(row('status', '==')));
  await says(filterPopup.chooseValue('status'));
  expect(apply().disabled).toBe(true);
  expect(inPopup('.warn')).not.toBeNull();
  void draft().setTree(level({ ...row('status', '=='), rightIs: 'field' }));
  await says(filterPopup.chooseOther('status'));
  void draft().setTree(level(row('', '==', '5')));
  await says(filterPopup.chooseField);
});

it('the words of the applied filter are asked for when nobody knows them', async () => {
  const opened = await page();
  const { session, draft } = opened;
  await openCode(opened);
  type('n >  5');
  await says(filterPopup.notAppliedYet);
  await session.setFilter('n > 5');
  await says(filterPopup.applied);
  expect(draft().text).toBe('n >  5');
});

it('the state is said when it changes, and not on each key', async () => {
  const opened = await page();
  await openCode(opened);
  let said = 0;
  new MutationObserver((records) => {
    said += records.filter(({ addedNodes }) => addedNodes.length > 0).length;
  }).observe(inPopup('.popup-foot [role="status"]'), { childList: true, characterData: true, subtree: true });
  for (const text of ['l == 1', 'le == 1', 'lev == 1', 'level == 1']) {
    type(text);
    await settle();
  }
  expect(state()).toBe(filterPopup.notAppliedYet);
  expect(said).toBe(1);
});

it('half a filter has patience', async () => {
  const opened = await page();
  await openCode(opened);
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  const turns = async () => {
    for (let turn = 0; turn < 40; turn++) await vi.advanceTimersByTimeAsync(0);
  };
  const isError = () => state()?.endsWith(filterBar.atLineColumn(9, 1, '')) === true;
  type('level ==');
  await turns();
  expect(state()).toBe(filterPopup.notAppliedYet);
  expect(apply().disabled).toBe(true); // that is known at once
  // While the list is open, the wait begins again.
  const list = () => document.getElementById(area().getAttribute('aria-controls') ?? '');
  expect(list()?.hidden).toBe(false);
  await vi.advanceTimersByTimeAsync(2_000);
  expect(state()).toBe(filterPopup.notAppliedYet);
  key('Escape');
  expect(opened.popup.isOpen).toBe(true);
  await vi.advanceTimersByTimeAsync(800);
  expect(isError()).toBe(true);
  // Then it stays, also when something else about the same text is asked.
  opened.session.emit('filter');
  await turns();
  expect(isError()).toBe(true);

  type('level == 1 and');
  await turns();
  expect(isError()).toBe(true); // the earlier one, until its time is over
  area().blur();
  expect(state()?.endsWith(filterBar.atLineColumn(15, 1, ''))).toBe(true);
});

it('a slow answer is said after a while', async () => {
  const opened = await page();
  await openCode(opened);
  opened.backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  type('n > 1');
  await vi.advanceTimersByTimeAsync(400);
  opened.session.emit('filter'); // something else has changed: the wait does not begin again
  await vi.advanceTimersByTimeAsync(399);
  expect(state()).toBe(filterPopup.noFilter);
  await vi.advanceTimersByTimeAsync(1);
  expect(state()).toBe(filterPopup.reading);
  opened.backend.release();
  for (let turn = 0; turn < 40; turn++) await vi.advanceTimersByTimeAsync(0);
  expect(state()).toBe(filterPopup.notAppliedYet);
});

it('an answer that is lost is asked for once more', async () => {
  const opened = await page();
  await openCode(opened);
  opened.backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  type('n > 1');
  const before = opened.backend.count('analyze');
  opened.session.emit('filter');
  opened.session.emit('filter');
  await vi.advanceTimersByTimeAsync(5_000);
  expect(opened.backend.count('analyze')).toBe(before + 1);
});

it('apply closes the popup', async () => {
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  const views = backend.count('view.open');
  const set = vi.spyOn(session, 'setFilter');
  type('level == "error"\nand n > 50');
  expect(key('Enter', { ctrlKey: true })).toBe(true); // the answer is not there yet
  key('Enter', { ctrlKey: true });
  await until(() => !popup.isOpen, 'the popup to close');
  expect(set).toHaveBeenCalledOnce();
  expect(document.activeElement?.id).toBe('filter-button');
  expect(session.place?.filter?.text).toBe('level == "error"\nand n > 50');
  expect(backend.count('view.open')).toBe(views + 1);
  expect((await session.history()).map(({ text }) => text)).toEqual(['level == "error"\nand n > 50']);
  // Applied again in another layout: the same filter.
  popup.open();
  await says(filterPopup.applied);
  type('level == "error"   and n > 50');
  await says(filterPopup.applied);
  apply().click();
  await until(() => !popup.isOpen, 'the popup to close');
  expect(backend.count('view.open')).toBe(views + 1);
  expect(await session.history()).toHaveLength(1);
});

it('a second apply counts while the first still waits for its answer', async () => {
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('n > 5');
  key('Enter', { ctrlKey: true });
  type('n > 50');
  key('Enter', { ctrlKey: true });
  type('n > 5');
  key('Enter', { ctrlKey: true });
  type('n > 50');
  key('Enter', { ctrlKey: true });
  const set = vi.spyOn(session, 'setFilter');
  backend.release();
  await until(() => !popup.isOpen, 'the popup to close');
  await settle();
  // The first one with this text was given up.
  expect(set.mock.calls).toEqual([['n > 50']]);
  expect(session.place?.filter?.text).toBe('n > 50');
});

it('a second apply counts while the view of the first is on its way', async () => {
  const opened = await page();
  const { backend, session, popup, draft } = opened;
  await session.setFilter('n < 100');
  await openCode(opened);
  await says(filterPopup.applied);
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  key('Enter', { ctrlKey: true });
  await until(() => backend.sent.at(-1)?.op === 'view.open', 'the request');
  // The same text again is the same wish.
  const views = backend.count('view.open');
  key('Enter', { ctrlKey: true });
  await settle();
  expect(backend.count('view.open')).toBe(views);
  key('z', { ctrlKey: true });
  key('Enter', { ctrlKey: true });
  await until(() => !popup.isOpen, 'the popup to close');
  backend.release();
  await settle();
  expect(session.place?.filter?.text).toBe('n < 100');
  expect(draft().text).toBe('n < 100');
});

it('a tree that nobody has read yet is not applied', async () => {
  const { backend, session, popup, draft } = await page();
  popup.open();
  const set = vi.spyOn(session, 'setFilter');
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  const turns = async () => {
    for (let turn = 0; turn < 40; turn++) await vi.advanceTimersByTimeAsync(0);
  };
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  // A filter, but another one than the tree shows.
  void draft().setTree(level(row('n == 1 or level', '==', '"x"')));
  apply().click();
  await vi.advanceTimersByTimeAsync(800);
  await turns();
  expect(state()).toBe(filterPopup.reading);
  expect([popup.isOpen, set.mock.calls.length]).toEqual([true, 0]);
  backend.release();
  for (let turn = 0; turn < 20; turn++) await vi.advanceTimersByTimeAsync(10);
  expect(state()).toBe(filterPopup.noFieldName);
  expect(apply().disabled).toBe(true);
  expect(set).not.toHaveBeenCalled();
});

it('a filter that is not whole is not applied', async () => {
  const opened = await page();
  const { session, popup } = opened;
  await openCode(opened);
  const set = vi.spyOn(session, 'setFilter');
  type('level ==');
  key('Enter', { ctrlKey: true });
  // Whoever wants to apply it is told at once.
  await until(() => inPopup('.error') !== null, 'the error');
  expect([popup.isOpen, set.mock.calls.length]).toEqual([true, 0]);
});

it('a row that is not finished is not applied by a key', async () => {
  const { session, popup, draft } = await page();
  const set = vi.spyOn(session, 'setFilter');
  popup.open();
  await draft().setTree(level(row('n', '>', '5'), row('status', '==')));
  await says(filterPopup.chooseValue('status'));
  key('Enter', { ctrlKey: true });
  await settle();
  expect([popup.isOpen, set.mock.calls.length]).toEqual([true, 0]);
});

it('a text that changes while it waits to be applied is not applied', async () => {
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  const set = vi.spyOn(session, 'setFilter');
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('n > 5');
  key('Enter', { ctrlKey: true });
  type('n > 50');
  backend.release();
  await says(filterPopup.notAppliedYet);
  await settle();
  expect([popup.isOpen, set.mock.calls.length]).toEqual([true, 0]);
});

it('a popup that was closed before its filter is there leaves the focus alone', async () => {
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  key('Enter', { ctrlKey: true });
  await until(() => backend.sent.at(-1)?.op === 'view.open', 'the request');
  popup.close();
  $('viewport').focus();
  backend.release();
  await until(() => session.place?.filter?.text === 'n > 5', 'the filter');
  await settle();
  expect(document.activeElement?.id).toBe('viewport');
});

it('a code that nobody reads goes to the server after a while', async () => {
  const opened = await page();
  const { backend, session } = opened;
  await openCode(opened);
  const set = vi.spyOn(session, 'setFilter');
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  type('n > 5');
  key('Enter', { ctrlKey: true });
  await vi.advanceTimersByTimeAsync(799);
  expect(set).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  expect(set.mock.calls).toEqual([['n > 5']]);
});

it('a key of an input method is no key of the popup', async () => {
  const opened = await page();
  const { session, popup } = opened;
  await openCode(opened);
  const set = vi.spyOn(session, 'setFilter');
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  key('Escape', { isComposing: true });
  key('Enter', { ctrlKey: true, isComposing: true });
  await settle();
  expect([popup.isOpen, set.mock.calls.length]).toEqual([true, 0]);
});

it('a question that the server refuses has its reason in the foot', async () => {
  const opened = await page();
  const { backend, popup, draft, session } = opened;
  await openCode(opened);
  const refuse = (message: string) => {
    backend.reply = ({ op, id }) =>
      op === 'analyze' ? { ev: 'error', re: id, code: 'filter', message } : undefined;
  };
  refuse('Much too long');
  type('n > 5');
  await says('Much too long');
  expect(inPopup('.error')).not.toBeNull();
  // Another text is another question: its answer is on its way.
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('n > 50');
  await says(filterPopup.reading);
  backend.release();
  await says(filterPopup.notAppliedYet);
  // A tree that cannot be read is not applied, and the reason stays.
  named(filterPopup.tree)?.click();
  const set = vi.spyOn(session, 'setFilter');
  refuse('Not like this');
  void draft().setTree(level(row('n', '>', '6')));
  await says('Not like this');
  key('Enter', { ctrlKey: true });
  await settle();
  expect([popup.isOpen, state(), set.mock.calls.length]).toEqual([true, 'Not like this', 0]);
});

it('what is shown is what is sent, also for half of a pair', async () => {
  const opened = await page();
  await openCode(opened);
  type('level == "\ud83d"');
  expect(area().value).toBe('level == "\ufffd"');
  expect(area().selectionStart).toBe(11);
  await says(filterPopup.notAppliedYet);
  key('Enter', { ctrlKey: true });
  await until(() => !opened.popup.isOpen, 'the popup to close');
  expect(opened.session.place?.filter?.text).toBe('level == "\ufffd"');
});

it('apply takes back a filter that is empty now', async () => {
  const opened = await page();
  const { session, popup } = opened;
  await session.setFilter('level == "error"');
  await openCode(opened);
  await says(filterPopup.applied);
  named(filterPopup.clear)?.click();
  await says(filterPopup.notAppliedYet);
  expect(session.place?.filter?.text).toBe('level == "error"');
  apply().click();
  await until(() => !popup.isOpen, 'the popup to close');
  expect(session.place?.filter).toBeNull();
});

it('a refusal of the server stays', async () => {
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  const rows = session.place?.windows;
  type('level == "error"\nand  n > 50');
  backend.reply = ({ op, id }) =>
    op === 'view.open'
      ? { ev: 'error', re: id, code: 'filter', message: 'Too much', span: { start: 22, end: 23 } }
      : undefined;
  key('Enter', { ctrlKey: true });
  await says(filterBar.atLineColumn(6, 2, 'Too much'));
  expect(popup.isOpen).toBe(true);
  expect(session.place?.windows).toBe(rows);
  expect(apply().disabled).toBe(false);
  // Until the text is another one.
  type('level == "error"\nand  n > 51');
  await says(filterPopup.notAppliedYet);

  // A reason that is not about the filter.
  backend.reply = ({ op, id }) =>
    op === 'view.open' ? { ev: 'error', re: id, code: 'busy', message: 'Too busy' } : undefined;
  key('Enter', { ctrlKey: true });
  await says('Too busy');
  // The foot says it, and nobody else.
  await settle();
  expect(toasts()).toEqual([]);
});

it('a reason that the popup does not show any more is told elsewhere', async () => {
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  backend.reply = ({ op, id }) =>
    op === 'view.open' ? { ev: 'error', re: id, code: 'busy', message: 'Too busy' } : undefined;
  const set = vi.spyOn(session, 'setFilter');
  key('Enter', { ctrlKey: true });
  await until(() => set.mock.calls.length === 1, 'the filter on its way');
  popup.close();
  await until(() => toasts().length === 1, 'the toast');
  expect(toasts()).toEqual(['Too busy']);
  // Without a popup it is as always.
  resetLayers();
  await session.setFilter('n > 6');
  expect(toasts()).toEqual(['Too busy']);
});

it('no other notice is lost while a filter is being applied', async () => {
  shortenToasts();
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  /** Applies the draft, tells of other things meanwhile, and then lets the answer come. */
  const during = async (...told: string[]) => {
    backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
    key('Enter', { ctrlKey: true });
    await until(() => session.place?.applying != null, 'the filter on its way');
    for (const text of told) session.tell(data(text));
    expect(toasts()).toEqual([]);
  };
  // Refused: the foot has the reason of the filter, and the others are told one after the other.
  await during('One', 'Two');
  backend.lose();
  await says(filterBar.notAppliedLost);
  expect(await goneToasts()).toEqual(['One', 'Two']);
  expect(popup.isOpen).toBe(true);
  // From then on a notice is shown at once.
  session.tell(data('Three'));
  expect(await goneToasts()).toEqual(['Three']);
  await until(() => session.client.state === 'open', 'the connection');
  // Applied: the popup goes, and what was told meanwhile is shown.
  await during('Four');
  backend.reply = () => undefined;
  backend.release();
  await until(() => !popup.isOpen, 'the popup to close');
  expect(await goneToasts()).toEqual(['Four']);
});

it.each([
  ['the popup was closed meanwhile', true],
  ['the refusal names a place in the text', false],
])('a notice is told, too, when %s', async (_, isClosed) => {
  if (isClosed) shortenToasts();
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  // The answer comes when the notice is there.
  let answer = () => {};
  const isTold = new Promise<void>((resolve) => {
    answer = resolve;
  });
  const set = session.setFilter.bind(session);
  vi.spyOn(session, 'setFilter').mockImplementation(async (text) => {
    await isTold;
    return set(text);
  });
  const span = isClosed ? {} : { span: { start: 4, end: 5 } };
  backend.reply = ({ op, id }) =>
    op === 'view.open'
      ? { ev: 'error', re: id, code: isClosed ? 'busy' : 'filter', message: 'Refused', ...span }
      : undefined;
  key('Enter', { ctrlKey: true });
  await until(() => vi.mocked(session.setFilter).mock.calls.length === 1, 'the filter on its way');
  session.tell(data('Another'));
  expect(toasts()).toEqual([]);
  if (isClosed) key('Escape');
  expect(popup.isOpen).toBe(!isClosed);
  answer();
  if (!isClosed) await says(filterBar.atLineColumn(5, 1, 'Refused'));
  // Without a popup the refusal is a toast as well, and comes first.
  if (isClosed) await until(() => toasts()[0] === 'Refused', 'the refusal');
  if (isClosed) await until(() => toasts()[0] === 'Another', 'the other notice');
  expect(toasts()).toEqual(['Another']);
});

it('Tab stays in the popup', async () => {
  const opened = await page();
  await openCode(opened);
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  const cross = inPopup<HTMLElement>(`[aria-label="${common.close}"]`);
  const first = inPopup<HTMLElement>('.popup-head [role="tab"][tabindex="0"]');
  apply().focus();
  expect(key('Tab')).toBe(true);
  expect(document.activeElement).toBe(first);
  expect(key('Tab', { shiftKey: true })).toBe(true);
  expect(document.activeElement).toBe(apply());
  // Between them the browser goes on by itself.
  cross.focus();
  expect(key('Tab')).toBe(false);
  expect(document.activeElement).toBe(cross);
});

it('without a connection the tree says that it was lost, as Code does', async () => {
  const { backend, session, popup, draft } = await page();
  popup.open();
  await draft().setTree(level(row('level', '==', '"x"')));
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  void draft().setTree(level(row('level', '==', '"y"')));
  const set = vi.spyOn(session, 'setFilter');
  Object.assign(session.client, { state: 'reconnecting' });
  key('Enter', { ctrlKey: true });
  await says(filterBar.notAppliedLost);
  expect(inPopup('.error')).not.toBeNull();
  // It is read when the connection is back, and may be applied.
  expect(set).not.toHaveBeenCalled();
  Object.assign(session.client, { state: 'open' });
  backend.reply = () => undefined;
  backend.lose();
  await says(filterPopup.notAppliedYet);
  expect(apply().disabled).toBe(false);
});

it('who writes on is not disturbed by an answer', async () => {
  const opened = await page();
  const { backend, popup } = opened;
  await openCode(opened);
  type('n > 50');
  await says(filterPopup.notAppliedYet);
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  key('Enter', { ctrlKey: true });
  await until(() => backend.sent.at(-1)?.op === 'view.open', 'the request');
  type('n > 50 or n < 5');
  backend.release();
  await settle();
  expect(popup.isOpen).toBe(true);
  expect(area().value).toBe('n > 50 or n < 5');
});

it('closing keeps the draft', async () => {
  const opened = await page([few('a.jsonl'), few('b.jsonl')]);
  const { session, popup, draft, lists } = opened;
  const text = 'level == "x" and';
  const isKept = () => {
    expect(popup.isOpen).toBe(false);
    expect(draft().text).toBe(text);
    popup.open();
    expect(area().value).toBe(text);
  };
  await openCode(opened);
  type(text);
  button(common.close, frame() as HTMLElement).click();
  isKept();
  key('Escape');
  isKept();
  document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  isKept();
  openPopover($('viewport'), h('p'));
  isKept();
  const [first, second] = session.files;
  session.activate(session.active === first ? (second as never) : (first as never));
  // It is that of all files, and a press on their list leaves it open.
  $('files')
    .querySelector('.file .open')
    ?.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  expect(popup.isOpen).toBe(true);
  await until(() => Boolean(session.place?.windows), 'the other file');
  expect([popup.isOpen, draft().text, area().value]).toEqual([true, text, text]);
  popup.close();
  session.activate(session.active === first ? (second as never) : (first as never));
  isKept();
  expect(lists.filter(({ isClosed }) => !isClosed)).toHaveLength(1);

  // Also with a row that is not finished.
  named(filterPopup.tree)?.click();
  await draft().setTree(level(row('status', '==')));
  popup.close();
  popup.open();
  await says(filterPopup.chooseValue('status'));
});

it('the focus goes back to where it was', async () => {
  const { popup } = await page();
  $('viewport').focus();
  popup.open();
  key('Escape');
  expect([popup.isOpen, document.activeElement?.id]).toEqual([false, 'viewport']);
  (document.activeElement as HTMLElement).blur();
  popup.open();
  key('Escape');
  expect(document.activeElement?.id).toBe('filter-button');
  // Also when the focus was on nothing at the end.
  (document.activeElement as HTMLElement).blur();
  popup.open();
  (document.activeElement as HTMLElement).blur();
  key('Escape');
  expect([popup.isOpen, document.activeElement?.id]).toEqual([false, 'filter-button']);
});

it('the bar hears that it opens and closes', async () => {
  const { session, popup } = await page();
  const heard: boolean[] = [];
  session.on('filter', () => heard.push(popup.isOpen));
  popup.open();
  await settle();
  expect(heard.at(-1)).toBe(true);
  heard.length = 0;
  popup.close();
  expect(heard).toEqual([false]);
});

it('clear applies nothing', async () => {
  const opened = await page();
  const { session, backend, draft } = opened;
  await session.setFilter('level == "error"');
  await openCode(opened);
  const views = backend.count('view.open');
  named(filterPopup.clear)?.click();
  expect([draft().text, area().value]).toEqual(['', '']);
  expect(document.activeElement).toBe(area());
  await settle();
  expect(session.place?.filter?.text).toBe('level == "error"');
  expect(backend.count('view.open')).toBe(views);
  void draft().undo();
  expect(area().value).toContain('level');
});

it('a text is laid out when Code opens', async () => {
  const opened = await page();
  const { session, popup, draft } = opened;
  await session.setFilter('level == "error" and (n > 5 or n < 2)');
  await openCode(opened);
  const laid = 'level == "error"\nand (\n  n > 5\n  or n < 2\n)';
  await until(() => area().value === laid, 'the layout');
  await says(filterPopup.applied);
  // While somebody types, the layout is theirs, until it is asked for.
  type('n > 5 and   n < 9');
  await says(filterPopup.notAppliedYet);
  await settle();
  expect(area().value).toBe('n > 5 and   n < 9');
  named(filterPopup.tidyUp)?.click();
  await until(() => area().value === 'n > 5\nand n < 9', 'the layout');
  expect(document.activeElement).toBe(area());

  // With an error, and when it is long: as it was typed.
  for (const text of ['n >  5 and', `n in [${'1,  '.repeat(6_000)}1]`]) {
    popup.close();
    await draft().setText(text);
    popup.open();
    await settle();
    expect(area().value).toBe(text);
  }
});

it('what is typed before the first answer is not laid out', async () => {
  const opened = await page();
  const { backend, popup, draft, session } = opened;
  await draft().setText('n > 5 and n < 9');
  session.setFilterView('code');
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  void draft().setText('n > 5 and n < 8');
  popup.open();
  type('n > 5 and n < 8 ');
  backend.release();
  await says(filterPopup.notAppliedYet);
  await settle();
  expect(area().value).toBe('n > 5 and n < 8 ');
});

it('undo stays in the popup', async () => {
  const opened = await page();
  const { session, draft } = opened;
  const undo = vi.spyOn(session.changes, 'undo');
  const redo = vi.spyOn(session.changes, 'redo');
  await openCode(opened);
  type('n > 5');
  for (const more of [{ ctrlKey: true }, { metaKey: true }]) {
    expect(key('z', more)).toBe(true);
    expect([draft().text, area().value]).toEqual(['', '']);
    expect(key('Z', { ...more, shiftKey: true })).toBe(true);
    expect(area().value).toBe('n > 5');
  }
  key('z', { ctrlKey: true });
  expect(key('y', { ctrlKey: true })).toBe(true);
  expect(area().value).toBe('n > 5');
  // From the menu of the browser, and from a button.
  const event = new InputEvent('beforeinput', { inputType: 'historyUndo', bubbles: true, cancelable: true });
  area().dispatchEvent(event);
  expect([event.defaultPrevented, area().value]).toEqual([true, '']);
  named(filterPopup.clear)?.focus();
  apply().focus();
  key('z', { ctrlKey: true, shiftKey: true });
  expect(area().value).toBe('n > 5');
  expect([undo.mock.calls.length, redo.mock.calls.length]).toEqual([0, 0]);
});

it('the first undo', async () => {
  const opened = await page();
  const { session, draft } = opened;
  await session.setFilter('n > 5 and n < 9');
  await openCode(opened);
  await until(() => area().value.includes('\n'), 'the layout');
  key('z', { ctrlKey: true });
  await settle();
  expect(draft().text.replace(/\s+/g, ' ')).toBe('n > 5 and n < 9');
});

it('the keys of the page rest', async () => {
  const opened = await page();
  const { popup } = opened;
  popup.open();
  const heard = vi.fn();
  document.addEventListener('keydown', heard);
  apply().focus();
  for (const name of ['g', '?', '/', 'i', 'Backspace']) expect(key(name)).toBe(false);
  document.removeEventListener('keydown', heard);
  expect(heard).not.toHaveBeenCalled();
  expect(document.querySelector('dialog[open]')).toBeNull();
});

it('keys without a focus belong to the popup, and not to the page', async () => {
  const opened = await page();
  const { session, popup, draft } = opened;
  const undo = vi.spyOn(session.changes, 'undo');
  const redo = vi.spyOn(session.changes, 'redo');
  await openCode(opened);
  type('n > 5');
  const heard = vi.fn();
  document.addEventListener('keydown', heard);
  /** The element with the focus goes, and the focus with it. */
  const lose = () => {
    const gone = h('button', { type: 'button' }, data('x'));
    inPopup('.popup-side').append(gone);
    gone.focus();
    gone.remove();
    (document.activeElement as HTMLElement).blur();
    expect(document.activeElement).toBe(document.body);
  };
  lose();
  expect(key('z', { ctrlKey: true })).toBe(true);
  expect(draft().text).toBe('');
  expect(document.activeElement).toBe(frame());
  lose();
  expect(key('y', { ctrlKey: true })).toBe(true);
  expect(draft().text).toBe('n > 5');
  lose();
  key('z', { metaKey: true });
  lose();
  key('Z', { ctrlKey: true, shiftKey: true });
  expect(draft().text).toBe('n > 5');
  for (const name of ['Delete', 'e', 'n', 'g', '?', 'Enter', 'ArrowDown', 'Backspace']) {
    lose();
    expect([name, key(name)]).toEqual([name, false]);
  }
  // The browser would save the page.
  lose();
  expect(key('s', { ctrlKey: true })).toBe(true);
  expect(key('s', { ctrlKey: true })).toBe(true); // with the focus in the popup, too
  document.removeEventListener('keydown', heard);
  expect(heard).not.toHaveBeenCalled();
  expect([undo.mock.calls.length, redo.mock.calls.length, popup.isOpen]).toEqual([0, 0, true]);

  // `Esc` closes it, and the focus goes back as always.
  lose();
  key('Escape');
  expect(popup.isOpen).toBe(false);
  // Then the keys are those of the page again.
  document.addEventListener('keydown', heard, { once: true });
  key('ArrowDown');
  expect(heard).toHaveBeenCalledOnce();
});

it('without a focus a card takes the first Esc, too', async () => {
  const { popup } = await page();
  popup.open();
  // As the card of the help does it.
  const card = (event: Event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  window.addEventListener('keydown', card, { capture: true });
  (document.activeElement as HTMLElement).blur();
  key('Escape');
  window.removeEventListener('keydown', card, { capture: true });
  expect(popup.isOpen).toBe(true);
});

it('the last key without a focus applies the draft', async () => {
  const opened = await page();
  await openCode(opened);
  type('n > 5');
  area().blur();
  expect(document.activeElement).toBe(document.body);
  key('Enter', { ctrlKey: true });
  await until(() => !opened.popup.isOpen, 'the popup to close');
  expect(opened.session.place?.filter?.text).toBe('n > 5');
});

it('Esc is asked for last', async () => {
  const { popup } = await page();
  popup.open();
  const inner = $(LEFT);
  inner.addEventListener('keydown', (event) => event.preventDefault(), { once: true });
  key('Escape');
  expect(popup.isOpen).toBe(true);
  key('Escape');
  expect(popup.isOpen).toBe(false);
});

it('code and tree show one draft', async () => {
  const opened = await page();
  const { draft, trees, session } = opened;
  await openCode(opened);
  type('n > 5 and');
  named(filterPopup.tree)?.click();
  expect(draft().text).toBe('n > 5 and');
  await until(() => inPopup('.error') !== null, 'the error');
  trees.at(-1)?.popup.showCode();
  expect(area().value).toBe('n > 5 and');
  expect(session.filterView).toBe('code');

  // A row that is not finished stays, when nothing is typed in Code.
  named(filterPopup.tree)?.click();
  const tree = level(row('n', '>', '5'), row('status', '=='));
  await draft().setTree(tree);
  await says(filterPopup.chooseValue('status'));
  named(filterPopup.code)?.click();
  expect(area().value).toBe('n > 5');
  await says(filterPopup.notAppliedYet); // Code cannot show the row
  expect(apply().disabled).toBe(false);
  await settle();
  named(filterPopup.tree)?.click();
  expect(draft().tree).toEqual(tree);
  await says(filterPopup.chooseValue('status'));
});

it('the parts hear of each change', async () => {
  const { popup, trees, lists, draft } = await page();
  popup.open();
  const before = [trees[0]?.changed ?? 0, lists[0]?.changed ?? 0] as const;
  await draft().setText('n > 5');
  expect(trees[0]?.changed).toBeGreaterThan(before[0]);
  expect(lists[0]?.changed).toBeGreaterThan(before[1]);
  popup.close();
  const last = [trees[0]?.changed, lists[0]?.changed];
  await draft().setText('n > 6');
  expect([trees[0]?.changed, lists[0]?.changed]).toEqual(last);
});

it('a tree that was being read when the connection broke is read again', async () => {
  const { backend, session, popup, draft } = await page();
  popup.open();
  const lose = async () => {
    backend.lose();
    await until(() => session.client.state !== 'open', 'the loss');
    backend.reply = () => undefined;
  };
  // The answer about the whole is there, and that about the box is lost.
  backend.reply = (request) =>
    request.op === 'analyze' && request.text.endsWith('== 1') ? 'hold' : undefined;
  void draft().setTree(level(row('n == 1 or level', '==', '"x"')));
  await until(() => draft().answer !== null, 'the first answer');
  await lose();
  expect(draft().state.is).toBe('asking');
  await says(filterPopup.noFieldName);
  expect(apply().disabled).toBe(true);
});

it('what is typed without a connection is read when it is back', async () => {
  const opened = await page();
  const { backend, session, popup } = opened;
  await openCode(opened);
  backend.lose();
  await until(() => session.client.state !== 'open', 'the loss');
  type('n > 5');
  await says(filterPopup.notAppliedYet);
  key('Enter', { ctrlKey: true });
  await until(() => !popup.isOpen, 'the popup to close');
  expect(session.place?.filter?.text).toBe('n > 5');
});

it('a lost answer is asked for again when the connection is back', async () => {
  const opened = await page();
  const { backend, session } = opened;
  await openCode(opened);
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('n > 5');
  backend.lose();
  await until(() => session.client.state !== 'open', 'the loss');
  backend.reply = () => undefined;
  await says(filterPopup.notAppliedYet);
});

it('names are text', async () => {
  const { popup, draft } = await page();
  popup.open();
  void draft().setTree(level(row(`<img src=x>\u202e${'x'.repeat(1_000)}`, '==')));
  await until(() => state() !== filterPopup.noFilter, 'the state');
  expect(document.querySelector('img')).toBeNull();
  expect(state()).toContain('<img src=x>\ufffd');
  expect(state()?.length).toBeLessThan(340);
});

it('it stands below the button, at the right edge of the records', async () => {
  const { popup } = await page();
  const rects: Record<string, object> = {
    content: { left: 260, right: 1280, top: 40, bottom: 700, width: 1020 },
    'filter-button': { left: 1000, right: 1080, top: 48, bottom: 78, width: 80 },
  };
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return (rects[this.id] ?? { left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0 }) as DOMRect;
  });
  popup.open();
  const { style } = frame() as HTMLElement;
  const place = () => [style.width, style.left, style.top, style.maxHeight];
  expect(place()).toEqual(['920px', '352px', '86px', '604px']);
  rects.content = { left: 0, right: 390, top: 40, bottom: 800, width: 390 };
  window.dispatchEvent(new Event('resize'));
  expect(place()).toEqual(['374px', '8px', '86px', '704px']);
});

it('the real tree, lists and code work on one draft', async () => {
  const { session } = await openPage({ samples: [few()] });
  await session.setFilter('level == "error" and (n > 5 or n < 2)');
  const popup = mountFilterPopup(session);
  popup.open();
  await says(filterPopup.applied);
  const boxes = () => [...(frame()?.querySelectorAll<HTMLInputElement>('.popup-edit input') ?? [])];
  expect(boxes().map(({ value }) => value)).toEqual(['level', 'error', 'n', '5', 'n', '2']);
  expect(document.activeElement).toBe(boxes()[0]);

  // A suggestion goes into the draft, and a step back takes it out again.
  await until(() => inPopup('.popup-side button.use') !== null, 'the suggestions');
  inPopup<HTMLElement>('.popup-side button.use').click();
  await until(() => boxes().length === 8, 'the new row');
  await says(filterPopup.notAppliedYet);
  key('z', { ctrlKey: true });
  await until(() => boxes().length === 6, 'the step back');
  await says(filterPopup.applied);

  // The list of a box takes the first `Esc`, the popup the second.
  boxes()[0]?.focus();
  key('ArrowDown');
  await until(() => boxes()[0]?.getAttribute('aria-expanded') === 'true', 'the list');
  key('Escape');
  expect(popup.isOpen).toBe(true);

  named(filterPopup.code)?.click();
  await until(() => area().value === 'level == "error"\nand (\n  n > 5\n  or n < 2\n)', 'the code');
  type('n > 90');
  named(filterPopup.tree)?.click();
  await until(() => boxes().length === 2, 'the tree of the code');
  key('Enter');
  await until(() => !popup.isOpen, 'the popup to close');
  expect(session.place?.filter?.text).toBe('n > 90');

  // A field of the sidebar: a row for it, with the focus in its value.
  popup.open({ field: 'level' });
  await says(filterPopup.chooseValue('level'));
  expect(boxes().map(({ value }) => value)).toEqual(['n', '90', 'level', '']);
  expect(document.activeElement).toBe(boxes()[3]);
});

it('a field that was clicked over an error gets its row once the text is mended', async () => {
  const { session } = await openPage({ samples: [few()] });
  session.setFilterView('code');
  const popup = mountFilterPopup(session);
  const boxes = () => [...(frame()?.querySelectorAll<HTMLInputElement>('.popup-edit input') ?? [])];
  popup.open();
  type('level ==');
  popup.close();
  popup.open({ field: 'n' });
  await until(() => inPopup('.ft-note button') !== null, 'the way to the code');
  inPopup<HTMLElement>('.ft-note button').click();
  type('level == "error"');
  named(filterPopup.tree)?.click();
  await until(() => boxes().length === 4, 'the row of the field');
  expect(boxes().map(({ value }) => value)).toEqual(['level', 'error', 'n', '']);
  expect(document.activeElement).toBe(boxes()[3]);
  // Once: the next look into the tree makes no other row, and neither does the next opening.
  named(filterPopup.code)?.click();
  named(filterPopup.tree)?.click();
  await settle();
  expect(boxes()).toHaveLength(4);
  popup.close();
  popup.open();
  await settle();
  expect(boxes()).toHaveLength(4);
});

it('it works in an object, too', async () => {
  const { session } = await openPage();
  const file = session.files.find(({ info }) => info.name === 'orders.json');
  session.activate(file as NonNullable<typeof file>);
  await until(() => Boolean(session.place?.windows), 'the object');
  expect(session.place?.windows?.view.kind).toBe('object');
  const popup = mountFilterPopup(session);
  popup.open();
  await says(filterPopup.noFilter);
  named(filterPopup.code)?.click();
  type('$key startswith "o"');
  await says(filterPopup.notAppliedYet);
  named(filterPopup.tree)?.click();
  await until(() => inPopup<HTMLInputElement>('.popup-edit input')?.value === '$key', 'the row');
  apply().click();
  await until(() => !popup.isOpen, 'the popup to close');
  expect(session.place?.filter?.text).toBe('$key startswith "o"');
});

it('its styles stay in the popup', () => {
  const css = readFileSync('src/styles/popup.css', 'utf8').replace(/\/\*.*?\*\//gs, '');
  const selectors = [...css.matchAll(/([^{};]+)\{/g)]
    .flatMap(([, list = '']) => list.split(/,(?![^(]*\))/))
    .map((selector) => selector.trim())
    .filter((selector) => !selector.startsWith('@'));
  expect(selectors.length).toBeGreaterThan(20);
  // Names of this part alone. `.code` by itself is a row of the records.
  const own = /^\.(popover\.filter-popup|popup-[a-z]+|code-(lines|area|copy)|is-wrong \.code-lines)(?![\w-])/;
  expect(selectors.filter((selector) => !own.test(selector))).toEqual([]);
});
