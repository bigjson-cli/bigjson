// @vitest-environment happy-dom
// Popovers, menus, dialogs and toasts.
import { readFile } from 'node:fs/promises';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { h } from '../src/dom.ts';
import {
  arrowKeys,
  closePopover,
  openDialog,
  openMenu,
  openPopover,
  resetLayers,
  toast,
  togglePopover,
} from '../src/layers.ts';

let anchor: HTMLButtonElement;
beforeEach(() => {
  document.body.replaceChildren();
  anchor = h('button', {}, 'open');
  document.body.append(anchor);
});
afterEach(() => {
  resetLayers();
  vi.useRealTimers();
});

const popovers = () => [...document.querySelectorAll('.popover')];
const press = (key: string, target: Element | null = document.activeElement) =>
  target?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));

it('the sentences at the start of a dialog describe it', () => {
  const describe_ = (body: Node) => {
    const { el, close } = openDialog({ title: 'Title', body, actions: [{ label: 'Close' }] });
    const ids = el.getAttribute('aria-describedby');
    const said = ids?.split(' ').map((id) => document.getElementById(id)?.textContent);
    close();
    return said;
  };
  expect(describe_(h('p', {}, 'It is lost.'))).toEqual(['It is lost.']);
  const alert = h('p', { role: 'alert' }, 'Wrong.');
  const own = h('p', { id: 'own' }, 'Two.');
  const form = h('div.form', {}, h('p', {}, 'One.'), alert, own, h('input'), h('p', {}, 'Below the field.'));
  expect(describe_(form)).toEqual(['One.', 'Two.']);
  expect(own.id).toBe('own');
  expect(describe_(h('ul', {}, h('li', {}, 'a')))).toBeUndefined();
  expect(describe_(document.createTextNode('text'))).toBeUndefined();
});

it('one popover at a time', () => {
  openPopover(anchor, h('p', {}, 'one'));
  openPopover(anchor, h('p', {}, 'two'));
  expect(popovers().map((el) => el.textContent)).toEqual(['two']);
});

it('escape gives the focus back', () => {
  anchor.focus();
  openPopover(anchor, h('button', {}, 'inside'));
  expect(document.activeElement?.textContent).toBe('inside');
  press('Escape');
  expect(popovers()).toEqual([]);
  expect(document.activeElement).toBe(anchor);
});

it('a press outside closes, the button that opened it toggles', () => {
  const build = () => openPopover(anchor, h('p', {}, 'x'));
  togglePopover(anchor, build);
  anchor.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  expect(popovers()).toHaveLength(1);
  togglePopover(anchor, build);
  expect(popovers()).toHaveLength(0);
  togglePopover(anchor, build);
  document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  expect(popovers()).toHaveLength(0);
});

it('a press on what belongs to a popover does not close it', () => {
  // The list of a box lies beside the popover, not in it.
  const item = h('button', {}, 'item');
  const list = h('div', {}, item);
  document.body.append(list);
  openPopover(anchor, h('input'), { isKept: ({ target }) => list.contains(target as Node) });
  item.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  expect(popovers()).toHaveLength(1);
  document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  expect(popovers()).toHaveLength(0);
});

it('escape closes what lies above a popover first', () => {
  let isListOpen = true;
  const input = h('input', {
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === 'Escape') isListOpen = false;
    },
  });
  anchor.focus();
  openPopover(anchor, input, { isKept: (event) => event.type === 'keydown' && isListOpen });
  press('Escape');
  expect(isListOpen).toBe(false);
  expect(popovers()).toHaveLength(1);
  expect(document.activeElement).toBe(input);
  press('Escape');
  expect(popovers()).toHaveLength(0);
  expect(document.activeElement).toBe(anchor);
});

it('arrows go round in a menu', () => {
  const run = vi.fn();
  openMenu(anchor, [
    { label: 'a', run },
    { label: 'b', run },
    { label: 'c', run },
  ]);
  const focused = () => document.activeElement?.textContent;
  press('End');
  expect(focused()).toBe('c');
  press('ArrowDown');
  expect(focused()).toBe('a');
  press('ArrowUp');
  expect(focused()).toBe('c');
  press('Home');
  expect(focused()).toBe('a');
  press('End');
  expect(focused()).toBe('c');
  (document.activeElement as HTMLButtonElement).click();
  expect(run).toHaveBeenCalledOnce();
  expect(popovers()).toEqual([]);
});

it('arrows go into a list that has the focus itself', () => {
  const buttons = ['a', 'b', 'c'].map((name) => h('button', {}, name));
  const list = h('div', { tabIndex: -1 }, ...buttons);
  document.body.append(list);
  arrowKeys(list);
  for (const [key, name] of [
    ['ArrowUp', 'c'],
    ['ArrowDown', 'a'],
  ] as const) {
    list.focus();
    press(key);
    expect([key, document.activeElement?.textContent]).toEqual([key, name]);
  }
  list.remove();
});

it('a dialog closes and gives the focus back', () => {
  anchor.focus();
  const onClose = vi.fn();
  const dialog = openDialog({ title: 'T', body: h('p', {}, 'body'), actions: [{ label: 'OK' }], onClose });
  expect(document.querySelector('dialog[open]')).toBe(dialog.el);
  (dialog.buttons[0] as HTMLButtonElement).focus();
  press('Escape');
  expect(document.querySelector('dialog')).toBeNull();
  expect(onClose).toHaveBeenCalledOnce();
  expect(document.activeElement).toBe(anchor);
  closePopover();
});

it('a click beside a dialog closes it when it is over', () => {
  anchor.focus();
  const { el } = openDialog({ title: 'T', body: h('p', {}, 'body'), actions: [{ label: 'OK' }] });
  const send = (target: Element, ...types: string[]) => {
    for (const type of types) target.dispatchEvent(new MouseEvent(type, { bubbles: true }));
  };
  // Text that is marked can end beside it: the browser tells of a click on the dialog then.
  send(el.querySelector('p') as Element, 'pointerdown', 'click');
  send(el.querySelector('p') as Element, 'pointerdown');
  send(el, 'click');
  expect(el.isConnected).toBe(true);
  // What the browser does with the press comes after it, and would move the focus.
  send(el, 'pointerdown', 'mousedown');
  expect(el.isConnected).toBe(true);
  send(el, 'click');
  expect(el.isConnected).toBe(false);
  expect(document.activeElement).toBe(anchor);
});

it('notices wait for each other', () => {
  vi.useFakeTimers();
  const shown = () => [...document.querySelectorAll('.toast')].map((el) => el.textContent);
  toast('first');
  toast('second');
  toast('second');
  expect(shown()).toEqual(['first']);
  vi.advanceTimersByTime(3499);
  expect(shown()).toEqual(['first']);
  vi.advanceTimersByTime(1);
  expect(shown()).toEqual(['second']);
  vi.advanceTimersByTime(3500);
  expect(shown()).toEqual([]);
});

it('a notice outlives the dialog that was open', () => {
  vi.useFakeTimers();
  const dialog = openDialog({ title: 'T', body: h('p', {}, 'x'), actions: [] });
  toast('kept');
  expect(dialog.el.querySelector('.toast')).not.toBeNull();
  dialog.close();
  vi.advanceTimersByTime(1);
  expect(document.body.querySelector(':scope > .toast')?.textContent).toBe('kept');
});

it('what is opened right after a dialog stays', async () => {
  anchor.focus();
  const dialog = openDialog({ title: 'T', body: h('p', {}, 'x'), actions: [] });
  // A browser tells of the close later, not inside the call.
  dialog.el.close = () => {
    dialog.el.removeAttribute('open');
    setTimeout(() => dialog.el.dispatchEvent(new Event('close')));
  };
  dialog.close();
  openPopover(anchor, h('input'));
  await new Promise((resolve) => setTimeout(resolve, 5));
  expect(popovers()).toHaveLength(1);
  expect(document.activeElement?.tagName).toBe('INPUT');
});

it('a dialog opened from a popover gives the focus back to where that came from', () => {
  anchor.focus();
  const other = h('button', {}, 'position');
  document.body.append(other);
  openPopover(other, h('input'));
  const dialog = openDialog({ title: 'T', body: h('p', {}, 'x'), actions: [] });
  dialog.close();
  expect(document.activeElement).toBe(anchor);
  // With nothing focused before the popover, its button takes the focus.
  anchor.blur();
  openPopover(other, h('input'));
  openDialog({ title: 'T', body: h('p', {}, 'x'), actions: [] }).close();
  expect(document.activeElement).toBe(other);
});

it('the focus goes to the records when its place is hidden', () => {
  const viewport = h('div', { id: 'viewport', tabIndex: 0 });
  const empty = h('div', {}, anchor);
  document.body.append(viewport, empty);
  anchor.focus();
  const dialog = openDialog({ title: 'T', body: h('p', {}, 'x'), actions: [] });
  empty.hidden = true; // a file was opened from the empty screen
  dialog.close();
  expect(document.activeElement).toBe(viewport);
});

it('a dialog that nothing had the focus before leaves it on what is shown', () => {
  const viewport = h('div', { id: 'viewport', tabIndex: 0 });
  const content = h('main', {}, viewport);
  const button = h('button', { id: 'empty-open' });
  const empty = h('main', {}, button);
  document.body.append(content, empty);
  for (const [hidden, expected] of [
    [empty, viewport],
    [content, button],
  ] as const) {
    content.hidden = hidden === content;
    empty.hidden = hidden === empty;
    (document.activeElement as HTMLElement).blur();
    expect(document.activeElement).toBe(document.body);
    openDialog({ title: 'T', body: h('p', {}, 'x'), actions: [] }).close();
    expect(document.activeElement).toBe(expected);
  }
});

it('tab leaves a menu and closes it', () => {
  anchor.focus();
  openMenu(anchor, [{ label: 'a', run: () => {} }]);
  const event = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
  document.activeElement?.dispatchEvent(event);
  expect(popovers()).toEqual([]);
  expect(document.activeElement).toBe(anchor);
  // The browser goes on from the button of the menu.
  expect(event.defaultPrevented).toBe(false);
});

it('a long notice wraps within the window', async () => {
  // vitest runs in `web/`, and it hands no text of a style sheet to an import.
  const css = await readFile('src/styles/layers.css', 'utf8');
  const rule = /\.toast \{([^}]*)\}/.exec(css)?.[1] ?? '';
  expect(rule).not.toContain('nowrap');
  // Without a width of its own, a box at `left: 50%` wraps at half the window.
  expect(rule).toMatch(/\bwidth: max-content/);
  expect(rule).toMatch(/max-width: calc\(100vw - 16px\)/);
  expect(rule).toMatch(/overflow-wrap: anywhere/);
});
