// @vitest-environment happy-dom
// The global keys and the list of shortcuts.
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $, h } from '../src/dom.ts';
import type { TabPlace } from '../src/files.ts';
import * as helpDialog from '../src/texts/help_dialog.ts';
import * as pending from '../src/texts/pending.ts';
import { closePages, openPage, press } from './panels-page.ts';

/** The tree in the sidebar is there only as far as the key goes. */
const focusTree = vi.hoisted(() => vi.fn());
vi.mock('../src/stagespanel.ts', () => ({ mountStagesPanel: () => ({ focus: focusTree }) }));

/** What the panel of the pending changes does with the keys is its own matter. */
const { save, undo, redo } = vi.hoisted(() => ({ save: vi.fn(), undo: vi.fn(), redo: vi.fn() }));
vi.mock('../src/pending.ts', () => ({ mountPending: () => ({ save, undo, redo }) }));

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);
afterEach(() => {
  for (const key of [save, undo, redo]) key.mockClear();
});

const help = () => document.querySelector(`dialog[aria-label="${helpDialog.title}"]`);
/** The groups of the dialog, each with its keys and what they do. */
const groups = () =>
  [...(help()?.querySelectorAll('section') ?? [])].map((group) => ({
    title: group.querySelector('h3')?.textContent,
    keys: [...group.querySelectorAll('.shortcut')].map((row) => [
      row.querySelector('kbd')?.textContent,
      row.querySelector('span')?.textContent,
    ]),
  }));
const browser = () => document.querySelector('dialog.browser');
const goTo = () => document.querySelector('.goto');
const closeAll = () => {
  for (const dialog of document.querySelectorAll('dialog')) dialog.close();
  if (goTo()) press('Escape');
};

it('the shortcuts dialog says below the keys what surprises in a query', async () => {
  await openPage({ samples: [orders] });
  $('show-help').click();
  const notes = [...(help()?.querySelectorAll('.shortcuts > p') ?? [])].map((note) => note.textContent);
  expect(notes).toEqual(
    [
      helpDialog.queryFilterAlone,
      helpDialog.queryFilterName,
      helpDialog.queryFunctions,
      helpDialog.queryItemItself,
    ].map(String),
  );
});

it('the shortcuts dialog lists what works', async () => {
  await openPage({ samples: [orders] });
  $('show-help').click();
  const keys = [...(help()?.querySelectorAll('.shortcut') ?? [])].map((row) => [
    row.querySelector('kbd')?.textContent,
    row.querySelector('span')?.textContent,
  ]);
  expect(keys).toEqual(
    expect.arrayContaining([
      ['/', helpDialog.goToSearch],
      ['Enter', helpDialog.searchToRecords],
      ['F', helpDialog.openFilter],
      ['Ctrl Enter', helpDialog.applyFilter],
      ['Tab', helpDialog.acceptCompletion],
      ['↓', helpDialog.openCompletion],
      ['Ctrl Space', helpDialog.openCompletion],
      ['↑ ↓ Enter', helpDialog.moveInCompletions],
      [helpDialog.shiftClick, helpDialog.addConditionWithAnd],
      ['N', helpDialog.makeStage],
      ['T', helpDialog.treeOfStages],
      ['↑ ↓', helpDialog.previousNextLine],
      ['Space', helpDialog.pageDown],
      ['PgUp PgDn', helpDialog.pageUpDown],
      ['Home End', helpDialog.firstLast],
      ['G', helpDialog.goTo],
      ['Backspace', helpDialog.backToParent],
      ['→ ←', helpDialog.unfoldFold],
      [helpDialog.altClick, helpDialog.unfoldRecord],
      ['Ctrl O', helpDialog.openFiles],
      ['Ctrl Enter', helpDialog.exportKeys],
      ['Shift S', helpDialog.allSessions],
      ['I', helpDialog.indexes],
      ['?', helpDialog.thisList],
      ['Esc', helpDialog.closeMenu],
      ['↑ ↓ Home End', helpDialog.moveInMenu],
      ['→ ←', helpDialog.intoCard],
    ]),
  );
  expect(keys).toHaveLength(40);
  expect(groups().map(({ title }) => title)).toEqual([
    helpDialog.groupFilter,
    helpDialog.groupMove,
    helpDialog.groupFold,
    helpDialog.edit,
    helpDialog.groupGeneral,
  ]);
  expect(groups()[1]?.keys).toContainEqual(['. ,', helpDialog.nextValue]);
  expect(groups()[2]?.keys).toContainEqual(['Shift →', helpDialog.unfoldRecord]);
  expect(groups()[4]?.keys).toContainEqual(['Shift Enter', helpDialog.addWithAnd]);
  expect(groups()[3]?.keys).toEqual([
    ['Enter', helpDialog.editCurrent],
    [helpDialog.doubleClick, helpDialog.editValue],
    ['Enter', helpDialog.applyValue],
    ['Esc', helpDialog.leaveValue],
    ['Ctrl Enter', helpDialog.applyRecord],
    ['Esc', helpDialog.leaveRecord],
    ['Ctrl Z', pending.undo],
    ['Ctrl Shift Z', pending.redo],
    ['Ctrl Y', pending.redo],
    ['Ctrl S', pending.save],
  ]);
});

it('global keys', async () => {
  const { session } = await openPage({ samples: [orders] });
  const up = vi.spyOn(session, 'up');
  const key = (name: string, init: KeyboardEventInit = {}, target: EventTarget = document.body) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const openDialogByKey = () => {
    expect(key('o', { ctrlKey: true })).toBe(true);
    expect(browser()).not.toBeNull();
    closeAll();
  };

  expect(key('?')).toBe(true);
  expect(help()).not.toBeNull();
  closeAll();
  for (const g of ['g', 'G']) {
    expect(key(g)).toBe(true);
    expect(goTo()).not.toBeNull();
    closeAll();
  }
  // At the file itself there is nothing above, and the browser keeps the key.
  expect(key('Backspace')).toBe(false);
  expect(up).not.toHaveBeenCalled();
  session.zoomTo(['x'], 'x');
  expect(key('Backspace')).toBe(true);
  expect(up).toHaveBeenCalledOnce();
  openDialogByKey();
  expect(key('o', { metaKey: true })).toBe(true);
  closeAll();

  // With a modifier a plain key is not ours.
  expect(key('g', { ctrlKey: true })).toBe(false);
  expect(key('?', { altKey: true })).toBe(false);

  // In a text field only Open files works.
  session.zoomTo(['x'], 'x');
  up.mockClear();
  const field = h('input');
  document.body.append(field);
  for (const name of ['?', 'g', 'Backspace']) expect(key(name, {}, field)).toBe(false);
  expect([help(), goTo(), up.mock.calls.length]).toEqual([null, null, 0]);
  expect(key('o', { ctrlKey: true }, field)).toBe(true);
  closeAll();

  // While a dialog is open, nothing.
  $('show-help').click();
  for (const name of ['g', 'Backspace']) expect(key(name)).toBe(false);
  expect(key('o', { ctrlKey: true })).toBe(false);
  expect([goTo(), browser(), up.mock.calls.length]).toEqual([null, null, 0]);
});

it('the keys of the search and the filter', async () => {
  const { session } = await openPage({ samples: [events] });
  const press = (name: string) =>
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
  const field = $('search') as HTMLInputElement;
  const popup = () => document.querySelector('.filter-popup');
  field.value = 'abc';
  field.setSelectionRange(1, 1);
  press('/');
  expect(document.activeElement).toBe(field);
  expect([field.selectionStart, field.selectionEnd]).toEqual([0, 3]);
  field.blur();
  for (const name of ['f', 'F']) {
    press(name);
    expect(popup()).not.toBeNull();
    $('filter-button').click();
    expect(popup()).toBeNull();
  }

  // Without a file there is nothing to look in.
  await session.close(session.files[0] as (typeof session.files)[number]);
  expect(session.active).toBeNull();
  (document.activeElement as HTMLElement | null)?.blur();
  // The browser keeps both keys.
  expect([press('/'), press('f')]).toEqual([true, true]);
  expect(document.activeElement).not.toBe(field);
  expect(popup()).toBeNull();
});

it('the keys of sessions and indexes', async () => {
  const { session } = await openPage({ samples: [orders] });
  const key = (name: string, init: KeyboardEventInit = {}, target: EventTarget = document.body) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const sessions = () => document.querySelector('dialog[aria-label="Sessions"]');

  // Without Shift, `s` is not taken; `I` and `i` both are, with a file.
  expect(key('s')).toBe(false);
  expect(key('S')).toBe(false);
  expect(key('i')).toBe(true);
  expect(key('I', { shiftKey: true })).toBe(true);
  for (const more of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) {
    expect(key('i', more)).toBe(false);
    expect(key('S', { shiftKey: true, ...more })).toBe(false);
  }

  const field = h('input');
  document.body.append(field);
  expect(key('S', { shiftKey: true }, field)).toBe(false);
  expect(key('i', {}, field)).toBe(false);
  expect(sessions()).toBeNull();

  // With Caps Lock, `Shift S` gives a small letter.
  expect(key('s', { shiftKey: true })).toBe(true);
  closeAll();
  expect(key('S', { shiftKey: true })).toBe(true);
  expect(sessions()).not.toBeNull();
  // Not while a dialog is open.
  expect(key('S', { shiftKey: true })).toBe(false);
  expect(key('i')).toBe(false);
  expect(document.querySelectorAll('dialog')).toHaveLength(1);
  closeAll();

  await session.close(session.files[0] as never);
  expect(key('i')).toBe(false);
  expect(key('S', { shiftKey: true })).toBe(true);
});

it('the keys of stages', async () => {
  const { session } = await openPage({ samples: [orders] });
  const next = vi.spyOn(session.stages, 'next').mockResolvedValue(true);
  focusTree.mockClear();
  const key = (name: string, init: KeyboardEventInit = {}, target: EventTarget = document.body) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const calls = () => [next.mock.calls.length, focusTree.mock.calls.length];

  // Without a tree there is nothing to go to.
  expect(key('t')).toBe(false);
  expect(key('n')).toBe(true);
  expect(key('N', { shiftKey: true })).toBe(true);
  expect(calls()).toEqual([2, 0]);
  (session.place as TabPlace).stages = [{ id: 1, text: 'a == 1' }];
  expect(key('t')).toBe(true);
  expect(key('T', { shiftKey: true })).toBe(true);
  expect(calls()).toEqual([2, 2]);

  const field = h('input');
  document.body.append(field);
  $('show-help').click();
  for (const name of ['n', 't']) expect(key(name)).toBe(false);
  closeAll();
  for (const name of ['n', 't']) {
    expect(key(name, {}, field)).toBe(false);
    for (const more of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) {
      expect(key(name, more)).toBe(false);
    }
  }
  await session.close(session.files[0] as never);
  for (const name of ['n', 't']) expect(key(name)).toBe(false);
  expect(calls()).toEqual([2, 2]);
});

/** Presses a key, and says whether it was taken from the browser. */
const isTaken = (name: string, init: KeyboardEventInit = {}, target: EventTarget = document.body) => {
  const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(event);
  return event.defaultPrevented;
};
const [ctrl, shift] = [{ ctrlKey: true }, { ctrlKey: true, shiftKey: true }];

/** A page with an open file, and what is called of its changes. */
async function editing() {
  const { session } = await openPage({ samples: [orders] });
  const calls = () => [save, undo, redo].map(({ mock }) => mock.calls.length);
  return { session, calls };
}

it('save works while typing', async () => {
  const { session, calls } = await editing();
  const area = h('textarea');
  document.body.append(area);
  let times = 0;
  for (const target of [$('search'), area, document.body]) {
    expect(isTaken('s', ctrl, target)).toBe(true);
    times += 1;
    expect(calls()).toEqual([times, 0, 0]);
  }
  expect(isTaken('s', { metaKey: true })).toBe(true);
  // With Caps Lock.
  expect(isTaken('S', ctrl)).toBe(true);
  expect(calls()).toEqual([5, 0, 0]);
  // Another key of the browser, and a letter of some keyboards.
  expect(isTaken('S', shift)).toBe(false);
  expect(isTaken('s', { ...ctrl, altKey: true })).toBe(false);
  expect(isTaken('s')).toBe(false);
  expect(calls()).toEqual([5, 0, 0]);
  // Without a file too, the browser would save the page.
  await session.close(session.files[0] as never);
  expect(isTaken('s', ctrl)).toBe(true);
});

it('undo belongs to the field while typing', async () => {
  const { calls } = await editing();
  const keys = [['z', ctrl] as const, ['Z', shift] as const, ['y', ctrl] as const];
  const area = h('textarea');
  document.body.append(area);
  for (const field of [$('search'), area]) {
    for (const [name, init] of keys) expect(isTaken(name, init, field)).toBe(false);
  }
  expect(calls()).toEqual([0, 0, 0]);
  expect(isTaken('z', ctrl)).toBe(true);
  expect(isTaken('z', { metaKey: true })).toBe(true);
  expect(isTaken('Z', ctrl)).toBe(true); // with Caps Lock
  expect(calls()).toEqual([0, 3, 0]);
});

it('redo has two keys', async () => {
  const { session, calls } = await editing();
  expect(isTaken('Z', shift)).toBe(true);
  expect(isTaken('z', { metaKey: true, shiftKey: true })).toBe(true);
  expect(isTaken('y', ctrl)).toBe(true);
  expect(calls()).toEqual([0, 0, 3]);
  expect(isTaken('Y', shift)).toBe(false);
  for (const name of ['z', 'y']) {
    expect(isTaken(name)).toBe(false);
    expect(isTaken(name, { ...ctrl, altKey: true })).toBe(false);
  }
  await session.close(session.files[0] as never);
  for (const name of ['z', 'y']) expect(isTaken(name, ctrl)).toBe(false);
  expect(calls()).toEqual([0, 0, 3]);
});

it('a dialog keeps its keys', async () => {
  const { calls } = await editing();
  $('show-help').click();
  const keys = [['s', ctrl] as const, ['z', ctrl] as const, ['Z', shift] as const, ['y', ctrl] as const];
  for (const [name, init] of keys) expect(isTaken(name, init)).toBe(false);
  expect(calls()).toEqual([0, 0, 0]);
  closeAll();
  for (const [name, init] of keys) expect(isTaken(name, init)).toBe(true);
  expect(calls()).toEqual([1, 1, 2]);
});

it('read-only has no keys of editing', async () => {
  const { session, calls } = await editing();
  vi.spyOn(session, 'readOnly', 'get').mockReturnValue(true);
  // The browser would save the page.
  expect(isTaken('s', ctrl)).toBe(true);
  expect(isTaken('s', ctrl, $('search'))).toBe(true);
  // The browser would take back what was typed into the filter earlier.
  const meta = { metaKey: true };
  const undoKeys = [
    ['z', ctrl],
    ['Z', shift],
    ['y', ctrl],
    ['z', meta],
    ['Z', { ...meta, shiftKey: true }],
    ['y', meta],
  ] as const;
  for (const [name, init] of undoKeys) expect(isTaken(name, init)).toBe(true);
  // An input has an undo of its own.
  for (const [name, init] of undoKeys) expect(isTaken(name, init, $('search'))).toBe(false);
  expect(calls()).toEqual([0, 0, 0]);
  $('show-help').click();
  expect(groups().map(({ title }) => title)).toEqual([
    helpDialog.groupFilter,
    helpDialog.groupMove,
    helpDialog.groupFold,
    helpDialog.groupGeneral,
  ]);
  closeAll();
  // Without a file there is nothing that the keys could be about.
  await session.close(session.files[0] as never);
  for (const [name, init] of undoKeys) expect(isTaken(name, init)).toBe(false);
});
