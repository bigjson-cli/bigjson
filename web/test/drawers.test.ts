// @vitest-environment happy-dom
// The one drawer at the right, and which panel has it.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { $, h } from '../src/dom.ts';
import { type DrawerPanel, type Drawers, makeDrawers } from '../src/drawers.ts';
import { indexPanel } from '../src/indexpanel.ts';
import { buildLayout } from '../src/layout.ts';
import { data } from '../src/text.ts';
import { title } from '../src/texts/index_panel.ts';
import { until } from './backend.ts';
import { button, closePages, openPage, press, setWidth } from './panels-page.ts';

/** The drawer of the newest page, or of the newest test. */
const made = vi.hoisted(() => ({ drawers: null as unknown }));
vi.mock('../src/drawers.ts', async (original) => {
  const real = await original<typeof import('../src/drawers.ts')>();
  const makeDrawers = () => {
    made.drawers = real.makeDrawers();
    return made.drawers;
  };
  return { ...real, makeDrawers };
});

let drawers: Drawers;
let opener: HTMLButtonElement;

beforeEach(() => {
  buildLayout(document.body);
  setWidth(1_200);
  drawers = makeDrawers();
  opener = h('button', {}, 'opens it');
  $('viewport').before(opener);
});
afterEach(closePages);

/** A panel with one button, which gets the focus. */
function panel(name: string) {
  const inside = h('button', {}, name);
  const made = {
    label: data(name),
    inside,
    show: vi.fn(() => {
      $('drawer').replaceChildren(inside);
      inside.focus();
    }),
    leave: vi.fn(),
  };
  return made satisfies DrawerPanel;
}

/** What the drawer says of itself: whether it is there, its label, and what is in it. */
const shown = () => {
  const { hidden, ariaLabel, textContent } = $('drawer');
  return hidden ? null : [ariaLabel ?? $('drawer').getAttribute('aria-label'), textContent];
};

it('one panel has the drawer', () => {
  const [a, b] = [panel('A'), panel('B')];
  expect(shown()).toBeNull();
  drawers.open(a);
  expect([shown(), drawers.isOpen(a), drawers.isOpen(b)]).toEqual([['A', 'A'], true, false]);
  drawers.open(a);
  expect([a.show.mock.calls.length, a.leave.mock.calls.length]).toEqual([1, 0]);
  drawers.open(b);
  expect([shown(), drawers.isOpen(a), drawers.isOpen(b)]).toEqual([['B', 'B'], false, true]);
  drawers.close(a);
  expect([shown(), drawers.isOpen(b)]).toEqual([['B', 'B'], true]);
  expect([a.leave.mock.calls.length, b.leave.mock.calls.length]).toEqual([1, 0]);

  drawers.toggle(a);
  expect(shown()).toEqual(['A', 'A']);
  drawers.toggle(a);
  expect([shown(), drawers.isOpen(a)]).toEqual([null, false]);
  expect([a.leave.mock.calls.length, b.leave.mock.calls.length]).toEqual([2, 1]);
});

it('the focus goes back', () => {
  const [a, b] = [panel('A'), panel('B')];
  opener.focus();
  drawers.open(a);
  expect(document.activeElement).toBe(a.inside);
  drawers.close(a);
  expect(document.activeElement).toBe(opener);

  // Also when another panel was there in between.
  drawers.open(a);
  drawers.open(b);
  drawers.close(b);
  expect(document.activeElement).toBe(opener);

  // Opened from somewhere else, while the first one was there.
  drawers.open(a);
  $('query').focus();
  drawers.open(b);
  drawers.close(b);
  expect(document.activeElement).toBe($('query'));
  opener.focus();

  // The focus had fallen to the page in between: that is no place to go back to.
  drawers.open(a);
  a.inside.blur();
  expect(document.activeElement).toBe(document.body);
  drawers.open(b);
  drawers.close(b);
  expect(document.activeElement).toBe(opener);
  // Nor is one of an earlier time.
  opener.blur();
  drawers.open(a);
  drawers.close(a);
  expect(document.activeElement).toBe($('viewport'));
  opener.focus();

  // The button is hidden by then, or gone: the records.
  drawers.open(a);
  opener.hidden = true;
  drawers.close(a);
  expect(document.activeElement).toBe($('viewport'));
  opener.hidden = false;
  opener.focus();
  drawers.open(a);
  opener.remove();
  drawers.close(a);
  expect(document.activeElement).toBe($('viewport'));

  // The user is somewhere else.
  drawers.open(a);
  $('query').focus();
  drawers.close(a);
  expect(document.activeElement).toBe($('query'));
});

it('a panel that closes itself when it is left', () => {
  const [a, b] = [panel('A'), panel('B')];
  a.leave.mockImplementation(() => drawers.close(a));
  drawers.open(a);
  drawers.open(b);
  expect(a.leave).toHaveBeenCalledOnce();
  expect([shown(), drawers.isOpen(b)]).toEqual([['B', 'B'], true]);
  drawers.open(a);
  drawers.close(a);
  expect([a.leave.mock.calls.length, shown()]).toEqual([2, null]);
});

it('a panel that opens another one', () => {
  const [a, b] = [panel('A'), panel('B')];
  a.show.mockImplementation(() => drawers.open(b));
  opener.focus();
  drawers.open(a);
  expect([shown(), drawers.isOpen(a), drawers.isOpen(b)]).toEqual([['B', 'B'], false, true]);
  expect([a.leave.mock.calls.length, b.leave.mock.calls.length]).toEqual([1, 0]);
  drawers.close(b);
  expect([a.leave.mock.calls.length, b.leave.mock.calls.length]).toEqual([1, 1]);
  expect(document.activeElement).toBe(opener);
});

it('a panel that opens another one when it is left', () => {
  const [a, b, c] = [panel('A'), panel('B'), panel('C')];
  a.leave.mockImplementationOnce(() => drawers.open(b));
  opener.focus();
  drawers.open(a);
  drawers.close(a);
  expect([shown(), drawers.isOpen(b)]).toEqual([['B', 'B'], true]);
  expect(document.activeElement).toBe(b.inside);
  // Nor is what stood in the drawer a place to go back to.
  drawers.close(b);
  expect(document.activeElement).toBe(opener);

  a.leave.mockImplementationOnce(() => drawers.open(b));
  drawers.open(a);
  drawers.open(c);
  expect([shown(), drawers.isOpen(b), drawers.isOpen(c)]).toEqual([['B', 'B'], true, false]);
  expect(c.show).not.toHaveBeenCalled();
});

it('Esc closes the panel that has the drawer', () => {
  const [a, b] = [panel('A'), panel('B')];
  drawers.open(a);
  drawers.open(b);
  const own = (event: Event) => event.preventDefault();
  b.inside.addEventListener('keydown', own);
  press('Escape', b.inside);
  expect(shown()).toEqual(['B', 'B']);
  b.inside.removeEventListener('keydown', own);
  press('Enter', b.inside);
  expect(shown()).toEqual(['B', 'B']);
  const isLeft = press('Escape', b.inside);
  expect([shown(), isLeft]).toEqual([null, false]);
  expect([a.leave.mock.calls.length, b.leave.mock.calls.length]).toEqual([1, 1]);
});

it('a narrow sidebar makes room', () => {
  const [a, main, side] = [panel('A'), $('main'), $('toggle-side')];
  const toggle = vi.fn(() => main.classList.toggle('no-side'));
  side.onclick = toggle;
  drawers.open(a);
  expect(toggle).not.toHaveBeenCalled();
  setWidth(800);
  // Also for a panel that has the drawer already.
  drawers.open(a);
  expect([toggle.mock.calls.length, main.className]).toEqual([1, 'main no-side']);
  drawers.close(a);
  drawers.open(a);
  expect(toggle).toHaveBeenCalledOnce();
  drawers.close(a);
  main.classList.remove('no-side');
  drawers.open(a);
  expect(toggle).toHaveBeenCalledTimes(2);
});

it('the indexes share the drawer', async () => {
  const { session, backend } = await openPage();
  const indexes = indexPanel(session);
  const page = made.drawers as Drawers;
  const a = panel('A');
  indexes.open();
  expect(shown()?.[0]).toBe(title);
  button('Rebuild all…', $('drawer')).hidden = false;
  button('Rebuild all…', $('drawer')).click();
  await until(() => document.querySelector('dialog') !== null, 'the question');
  page.open(a);
  // What was opened from the panel closes, and nothing of it comes back by itself.
  expect(document.querySelector('dialog')).toBeNull();
  const asked = backend.count('storage.get');
  session.emit('connection');
  expect([shown(), backend.count('storage.get')]).toEqual([['A', 'A'], asked]);
  indexes.open();
  expect(a.leave).toHaveBeenCalledOnce();
  expect(shown()?.[0]).toBe(title);
  expect($('drawer').querySelector('h2')?.textContent).toBe(title);
  expect($('drawer').contains(a.inside)).toBe(false);
  expect($('drawer').contains(document.activeElement)).toBe(true);
  // Chosen in a menu, which has given the focus back to its button: it stays open.
  $('bulk-menu').hidden = false;
  ($('bulk-menu') as HTMLButtonElement).disabled = false; // without a filter it is off
  $('bulk-menu').focus();
  indexes.open();
  expect(shown()?.[0]).toBe(title);
  expect($('drawer').contains(document.activeElement)).toBe(true);
  indexes.open();
  expect(shown()).toBeNull();
});
