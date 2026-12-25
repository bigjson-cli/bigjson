// @vitest-environment happy-dom
// The global keys and the list of shortcuts.
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $, h } from '../src/dom.ts';
import type { TabPlace } from '../src/files.ts';
import { closePages, openPage, press } from './panels-page.ts';

/** The tree in the sidebar is there only as far as the key goes. */
const focusTree = vi.hoisted(() => vi.fn());
vi.mock('../src/stagespanel.ts', () => ({ mountStagesPanel: () => ({ focus: focusTree }) }));

const [, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

const help = () => document.querySelector('dialog[aria-label="Keyboard shortcuts"]');
const browser = () => document.querySelector('dialog.browser');
const goTo = () => document.querySelector('.goto');
const closeAll = () => {
  for (const dialog of document.querySelectorAll('dialog')) dialog.close();
  if (goTo()) press('Escape');
};

it('the shortcuts dialog lists what works', async () => {
  await openPage({ samples: [orders] });
  $('show-help').click();
  const keys = [...(help()?.querySelectorAll('.shortcut') ?? [])].map((row) => [
    row.querySelector('kbd')?.textContent,
    row.querySelector('span')?.textContent,
  ]);
  expect(keys).toEqual(
    expect.arrayContaining([
      ['/', 'Focus the filter'],
      ['Enter', 'Apply the filter'],
      ['Tab', 'Accept a completion'],
      ['↓', 'Open completion'],
      ['Ctrl Space', 'Open completion'],
      ['↑ ↓ Enter', 'Move in the completion list, accept'],
      ['Esc', 'Back to the applied filter'],
      ['Shift click', 'Add a condition with "and"'],
      ['N', 'Make the filter a stage'],
      ['Ctrl Enter', 'Apply and make it a stage'],
      ['T', 'The tree of stages'],
      ['↑ ↓', 'Previous, next line'],
      ['Space', 'Page down (Shift: up)'],
      ['PgUp PgDn', 'Page up, down'],
      ['Home End', 'First, last record'],
      ['G', 'Go to a record or percentage'],
      ['Backspace', 'Back to the parent list'],
      ['→ ←', 'Unfold, fold'],
      ['Alt click', 'Unfold a record fully'],
      ['Ctrl O', 'Open files'],
      ['Ctrl Enter', 'Export, in the export dialog'],
      ['Shift S', 'All sessions'],
      ['I', 'Indexes of the container on screen'],
      ['?', 'This list'],
      ['Esc', 'Close a menu, dialog or card'],
      ['↑ ↓ Home End', 'Move in a menu or the file list'],
      ['→ ←', 'Into the card of a field and back'],
    ]),
  );
  expect(keys).toHaveLength(27);
  const all = help()?.textContent ?? '';
  for (const later of ['Save', 'Undo', 'Redo', 'Edit']) {
    expect(all).not.toContain(later);
  }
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
