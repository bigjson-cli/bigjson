// Everything that floats: popovers, menus, dialogs and toasts. One popover is
// open at a time; it closes on Esc and on a press outside, and gives the focus
// back to where it was.
import { h, icon } from './dom.ts';
import type { Text } from './text.ts';
import * as common from './texts/common.ts';

const GAP = 4; // between a popover and its anchor
const MARGIN = 8; // to the edge of the window
const TOAST_TIME = 3_500;

/** Where a popover goes: below the anchor, or to its right. */
export interface PopoverOptions {
  side?: 'below' | 'right';
  align?: 'left' | 'right';
  width?: number;
  cls?: string;
  label?: Text;
  /** `false` leaves the focus where it is. */
  focus?: boolean;
  /**
   * Asked for a press outside and for each Esc, before anything else hears of them. `true` keeps the
   * popover: the list of a box, which may lie beside it, has the event.
   */
  isKept?: (event: Event) => boolean;
  onClose?: () => void;
}

export interface Popover {
  readonly el: HTMLElement;
  readonly anchor: Element;
  close(refocus?: boolean): void;
}

let open: Popover | null = null;

/** Layers opened from a dialog must live in it, or it would cover them. */
const layerHost = (): Element => [...document.querySelectorAll('dialog[open]')].at(-1) ?? document.body;

export function openPopover(anchor: Element, content: Node, options: PopoverOptions = {}): Popover {
  closePopover();
  const { focus = true, cls = '', label, width, isKept, onClose } = options;
  const before = document.activeElement as HTMLElement | null;
  const el = h('div.popover', { role: 'dialog', 'aria-label': label, tabIndex: -1 }, content);
  if (cls) el.classList.add(...cls.split(' '));
  if (width) el.style.width = `${width}px`;
  layerHost().append(el);
  position(el, anchor, options);

  const outside = (event: Event) => {
    const target = event.target as Node;
    if (el.contains(target) || anchor.contains(target) || isKept?.(event)) return;
    popover.close(false);
  };
  const keys = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || isKept?.(event)) return;
    event.preventDefault();
    event.stopPropagation();
    popover.close(true);
  };
  const popover: Popover = {
    el,
    anchor,
    close(refocus = true) {
      if (open !== popover) return;
      open = null;
      const hadFocus = el.contains(document.activeElement);
      el.remove();
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('keydown', keys, true);
      if (refocus && hadFocus && before?.isConnected) before.focus();
      onClose?.();
    },
  };
  document.addEventListener('pointerdown', outside, true);
  document.addEventListener('keydown', keys, true);
  open = popover;
  if (focus) (el.querySelector<HTMLElement>('[autofocus], input, button:not(:disabled)') ?? el).focus();
  return popover;
}

export const closePopover = (refocus = true): void => open?.close(refocus);

/** A button that opens a popover closes it when it is pressed again. */
export function togglePopover(anchor: Element, build: () => void): void {
  if (open?.anchor === anchor) closePopover();
  else build();
}

function position(el: HTMLElement, anchor: Element, { side = 'below', align = 'left' }: PopoverOptions) {
  const at = anchor.getBoundingClientRect();
  const { width, height } = el.getBoundingClientRect();
  let left = side === 'right' ? at.right + GAP : align === 'right' ? at.right - width : at.left;
  let top = side === 'right' ? at.top : at.bottom + GAP;
  const room = window.innerHeight - MARGIN;
  if (top + height > room) {
    const above = at.top - GAP - height;
    top = side !== 'right' && above > MARGIN ? above : room - height;
  }
  left = Math.min(left, window.innerWidth - width - MARGIN);
  el.style.left = `${Math.max(MARGIN, left)}px`;
  el.style.top = `${Math.max(MARGIN, top)}px`;
}

/** Arrow keys walk the buttons of a list and go round; Home and End jump. */
export function arrowKeys(container: HTMLElement, selector = 'button:not(:disabled)'): void {
  container.addEventListener('keydown', (event) => {
    const items = [...container.querySelectorAll<HTMLElement>(selector)];
    const at = items.indexOf(document.activeElement as HTMLElement);
    // Until one of them has the focus, `↑` goes to the last.
    const up = Math.max(at, 0) - 1;
    const to = { ArrowDown: at + 1, ArrowUp: up, Home: 0, End: items.length - 1 }[event.key];
    if (to === undefined || items.length === 0) return;
    event.preventDefault();
    items[(to + items.length) % items.length]?.focus();
  });
}

export interface MenuItem {
  label: Text;
  hint?: Text;
  disabled?: boolean;
  run: () => void;
}

/** `'-'` is a divider. */
export function openMenu(anchor: Element, items: (MenuItem | '-')[], options: PopoverOptions = {}): Popover {
  const list = h(
    'div.menu',
    { role: 'menu' },
    ...items.map((item) => {
      if (item === '-') return h('hr');
      return h(
        'button.item',
        {
          type: 'button',
          role: 'menuitem',
          disabled: Boolean(item.disabled),
          onclick: () => {
            closePopover();
            item.run();
          },
        },
        h('span.text', {}, item.label),
        item.hint ? h('span.hint', {}, item.hint) : null,
      );
    }),
  );
  arrowKeys(list);
  // Tab closes the menu and goes on from its button, so the key is not stopped.
  list.addEventListener('keydown', (event) => {
    if (event.key === 'Tab') closePopover();
  });
  return openPopover(anchor, list, { cls: 'has-menu', ...options });
}

// ----------------------------------------------------------------- dialogs

export interface DialogAction {
  label: Text;
  primary?: boolean;
  /** Returning `false` keeps the dialog open. */
  run?: () => unknown;
}

export interface Dialog {
  readonly el: HTMLDialogElement;
  close(): void;
  /** The action buttons, in order. */
  readonly buttons: HTMLButtonElement[];
}

export interface DialogOptions {
  title: Text;
  body: Node;
  actions: DialogAction[];
  cls?: string;
  onClose?: () => void;
}

const dialogs = new Set<Dialog>();
/** Who waits until no dialog is open. */
const waitingForNone: (() => void)[] = [];

/** Resolves when no dialog is open, also none that one of them has led to. */
export async function untilNoDialog(): Promise<void> {
  while (dialogs.size > 0) await new Promise<void>((resolve) => waitingForNone.push(resolve));
}

/** Gives each sentence that describes a dialog an id of its own. */
let described = 0;

/**
 * The ids of the sentences with which a dialog begins: a reader says them behind its title. What
 * comes after the first field, or a list, is read on the way. A message that is told when it comes
 * is none of them.
 */
function describedBy(body: Node): string | null {
  const ids: string[] = [];
  if (!(body instanceof Element)) return null;
  for (const part of body.matches('p') ? [body] : body.children) {
    if (part.getAttribute('role') === 'alert') continue;
    if (!part.matches('p')) break;
    if (part.id === '') {
      described += 1;
      part.id = `dialog-says-${described}`;
    }
    ids.push(part.id);
  }
  return ids.length > 0 ? ids.join(' ') : null;
}

export function openDialog({ title, body, actions, cls, onClose }: DialogOptions): Dialog {
  // A popover gives the focus back first. When that leads nowhere, the button
  // that opened it is the place to come back to.
  const anchor = open?.anchor as HTMLElement | undefined;
  closePopover();
  const active = document.activeElement as HTMLElement | null;
  const before = active === document.body ? (anchor ?? active) : active;
  const el = h('dialog.dialog', { 'aria-label': title, 'aria-describedby': describedBy(body) });
  if (cls) el.classList.add(cls);
  // A browser tells of a close only later. What has to happen then happens at
  // once, so that it cannot hit what is opened after it.
  const close = () => {
    if (el.open) el.close();
    closed();
  };
  const buttons = actions.map(({ label, primary, run }) =>
    h(
      `button.btn${primary ? '.primary' : ''}`,
      {
        type: primary ? 'submit' : 'button',
        onclick: (event: Event) => {
          event.preventDefault();
          if (run?.() !== false) close();
        },
      },
      label,
    ),
  );
  el.append(
    h(
      'form',
      { onsubmit: (event: Event) => event.preventDefault() },
      h(
        'header',
        {},
        h('h2', {}, title),
        h(
          'button.icon-btn.dialog-close',
          { type: 'button', 'aria-label': common.close, title: common.close, onclick: close },
          icon('close'),
        ),
      ),
      h('div.dialog-body', {}, body),
      h('footer', {}, ...buttons),
    ),
  );
  const dialog: Dialog = { el, close, buttons };
  function closed(): void {
    if (!dialogs.delete(dialog)) return;
    closePopover(false);
    keepToast(el);
    el.remove();
    // What is hidden by now, such as the empty screen, cannot have the focus. Nor is it to be
    // nowhere: that is what it was before the first key on a new page.
    const canHaveIt = (it: HTMLElement | null) =>
      it?.isConnected && it !== document.body && !it.closest('[hidden]');
    const places = [before, document.getElementById('viewport'), document.getElementById('empty-open')];
    places.find(canHaveIt)?.focus();
    onClose?.();
    if (dialogs.size === 0) for (const go of waitingForNone.splice(0)) go();
  }
  // The browser can close a dialog by itself.
  el.addEventListener('close', closed);
  el.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    close();
  });
  // The form covers the dialog itself, so only a click beside it lands on the dialog. It closes with
  // the end of the click: what a browser does with a press would take the focus away again. And a
  // press in the form that ends beside it, as when text is marked, is no click beside it.
  let isBeside = false;
  el.addEventListener('pointerdown', (event) => {
    isBeside = event.target === el;
  });
  el.addEventListener('click', (event) => {
    if (event.target === el && isBeside) close();
  });
  dialogs.add(dialog);
  document.body.append(el);
  el.showModal();
  return dialog;
}

// ------------------------------------------------------------------ toasts

let shown: { el: HTMLElement; text: Text; timer: ReturnType<typeof setTimeout> } | null = null;
const waiting: Text[] = [];

/** Shows a short message. One at a time: the next waits until this one has gone. */
export function toast(text: Text): void {
  if (shown?.text === text || waiting.includes(text)) return;
  if (shown) waiting.push(text);
  else show(text);
}

function show(text: Text): void {
  const el = h('div.toast', { role: 'status' }, text);
  layerHost().append(el);
  const timer = setTimeout(() => {
    el.remove();
    shown = null;
    const next = waiting.shift();
    if (next !== undefined) show(next);
  }, TOAST_TIME);
  shown = { el, text, timer };
}

/** A toast in a dialog that closes stays on the page for the rest of its time. */
function keepToast(dialog: Element): void {
  if (shown && dialog.contains(shown.el)) document.body.append(shown.el);
}

/** Takes everything away. */
export function resetLayers(): void {
  closePopover(false);
  for (const dialog of [...dialogs]) dialog.close();
  waiting.length = 0;
  if (shown) {
    clearTimeout(shown.timer);
    shown.el.remove();
    shown = null;
  }
}
