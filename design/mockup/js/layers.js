// Everything that floats: popovers, menus, dialogs and toasts. One popover is
// open at a time; it closes on Esc and on a press outside, and gives the focus
// back to where it was.
import { h, icon } from './dom.js';

let open = null; // the open popover: { el, close }

const GAP = 4; // between a popover and its anchor
const MARGIN = 8; // to the edge of the window

/** Layers opened from a dialog must live in it, or it would cover them. */
const layerHost = () => document.querySelector('dialog[open]') ?? document.body;

/**
 * @param anchor   an element, or a rectangle { left, right, top, bottom }
 * @param options  { side: 'below' | 'right', align: 'left' | 'right', focus, width, cls, label, onClose }
 *                 `focus: false` leaves the focus where it is
 */
export function openPopover(anchor, content, options = {}) {
  closePopover();
  const { focus = true, cls = '', label, width, onClose } = options;
  const before = document.activeElement;
  const el = h('div.popover', { role: 'dialog', 'aria-label': label, tabIndex: -1 }, content);
  if (cls) el.classList.add(...cls.split(' '));
  if (width) el.style.width = `${width}px`;
  layerHost().append(el);
  position(el, anchor, options);

  const outside = (event) => {
    if (!el.contains(event.target) && !(anchor instanceof Element && anchor.contains(event.target))) close(false);
  };
  const keys = (event) => {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    close(true);
  };
  const close = (refocus = true) => {
    if (open?.el !== el) return;
    open = null;
    const hadFocus = el.contains(document.activeElement);
    el.remove();
    document.removeEventListener('pointerdown', outside, true);
    document.removeEventListener('keydown', keys, true);
    if (refocus && hadFocus && before?.isConnected) before.focus();
    onClose?.();
  };
  document.addEventListener('pointerdown', outside, true);
  document.addEventListener('keydown', keys, true);
  open = { el, close, anchor };
  if (focus) (el.querySelector('[autofocus], input, button:not(:disabled)') ?? el).focus();
  return open;
}

export const closePopover = (refocus = true) => open?.close(refocus);

/** Buttons that open a popover close it when pressed again. */
export function togglePopover(anchor, build) {
  if (open?.anchor === anchor) closePopover();
  else build();
}

function position(el, anchor, { side = 'below', align = 'left' }) {
  const at = anchor instanceof Element ? anchor.getBoundingClientRect() : anchor;
  const { width, height } = el.getBoundingClientRect();
  let left = side === 'right' ? at.right + GAP : align === 'right' ? at.right - width : at.left;
  let top = side === 'right' ? at.top : at.bottom + GAP;
  const room = window.innerHeight - MARGIN;
  if (top + height > room) top = side === 'right' ? room - height : at.top - GAP - height > MARGIN ? at.top - GAP - height : room - height;
  left = Math.min(left, window.innerWidth - width - MARGIN);
  el.style.left = `${Math.max(MARGIN, left)}px`;
  el.style.top = `${Math.max(MARGIN, top)}px`;
}

/** Arrow keys walk the buttons of a list; Home and End jump. */
export function arrowKeys(container, selector = 'button:not(:disabled)') {
  container.addEventListener('keydown', (event) => {
    const items = [...container.querySelectorAll(selector)];
    const at = items.indexOf(document.activeElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1 }[event.key];
    if (to === undefined || !items.length) return;
    event.preventDefault();
    items[(to + items.length) % items.length].focus();
  });
}

/**
 * @param items  { label, hint, mono, danger, disabled, run(event) }, { title }, or '-' for a divider
 */
export function openMenu(anchor, items, options = {}) {
  const list = h('div.menu', { role: 'menu' }, ...items.map((item) => {
    if (item === '-') return h('hr');
    if (item.title) return h('div.menu-title', {}, item.title);
    const button = h('button.item', { role: 'menuitem', disabled: Boolean(item.disabled), onclick: (event) => {
      closePopover();
      item.run(event);
    } }, h(`span.text${item.mono ? '.mono' : ''}`, {}, item.label), item.hint ? h('span.hint', {}, item.hint) : null);
    if (item.danger) button.classList.add('danger');
    return button;
  }));
  arrowKeys(list);
  return openPopover(anchor, list, { cls: 'has-menu', ...options });
}

// ----------------------------------------------------------------- dialogs

/**
 * @param actions  [{ label, primary, danger, run }]; `run` returning false keeps the dialog open
 * @returns { el, close, buttons } where `buttons` are the action buttons in order
 */
export function openDialog({ title, body, actions, cls, onClose }) {
  closePopover(false);
  const el = h('dialog.dialog', { 'aria-label': title });
  if (cls) el.classList.add(cls);
  const close = () => el.close();
  const buttons = actions.map(({ label, primary, danger, run }) => h(`button.btn${primary ? '.primary' : ''}${danger ? '.destructive' : ''}`, {
    type: primary ? 'submit' : 'button',
    onclick: (event) => {
      event.preventDefault();
      if (run?.() !== false) close();
    },
  }, label));
  el.append(h('form', { onsubmit: (event) => event.preventDefault() },
    h('header', {}, h('h2', {}, title), h('button.icon-btn', { type: 'button', 'aria-label': 'Close', title: 'Close', onclick: close }, icon('close'))),
    h('div.dialog-body', {}, body),
    h('footer', {}, ...buttons)));
  el.addEventListener('close', () => {
    closePopover(false);
    el.remove();
    onClose?.();
  });
  el.addEventListener('pointerdown', (event) => {
    if (event.target === el) close(); // the scrim: the form covers the dialog itself
  });
  document.body.append(el);
  el.showModal();
  return { el, close, buttons };
}

export function confirmDialog({ title, text, action, run }) {
  openDialog({ title, body: h('p', {}, text), actions: [{ label: 'Cancel' }, { label: action, danger: true, run }] });
}

// ------------------------------------------------------------------ toasts

let toastTimer = 0;

export function toast(text) {
  document.querySelector('.toast')?.remove();
  clearTimeout(toastTimer);
  const el = h('div.toast', { role: 'status' }, text);
  layerHost().append(el);
  toastTimer = setTimeout(() => el.remove(), 3500);
}
