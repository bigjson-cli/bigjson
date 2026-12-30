// The completion list under the caret of the filter input, or of a field of several
// lines. The server says what is offered. The input keeps the focus; this only
// listens to its keys.
import { h, sayAs } from './doors.ts';
import type { CompletionKind, Completion as Item } from './protocol/index.ts';
import { data, type Text, told } from './text.ts';
import * as layout from './texts/layout.ts';

const BADGES: Record<CompletionKind, Text> = {
  field: layout.badgeField,
  function: layout.badgeFunction,
  record: data('$'), // not a text: syntax of the query
  operator: layout.badgeOperator,
  value: layout.badgeValue,
  type: layout.badgeType,
  method: layout.badgeMethod,
  query: layout.badgeQuery,
};
/** So many rows are drawn; a server offers far fewer. */
const ROWS = 200;
/** So much of a label and of a detail is shown. */
const SHOWN = 200;
/** Letters from one tab stop to the next, as in a browser. */
const TAB = 8;
/** Between the text and the list. */
const GAP = 5;
/** To the edge of the window. */
const MARGIN = 8;

export type TextField = HTMLInputElement | HTMLTextAreaElement;

export interface CompletionSource {
  /** The list is wanted for the text and the caret as they are now. */
  want(): void;
  /** It is not wanted any more, also when an answer is on its way. */
  drop(): void;
}

/** What the rows were made for. Another text or caret makes them stale. */
interface Offer {
  text: string;
  cursor: number;
  items: readonly Item[];
}

/** A text for the page: a long one is cut, the whole stays with whoever uses it. */
export function cut(text: string, length: number): string {
  if (text.length <= length) return text;
  // Not between the two halves of a character.
  return `${text.slice(0, length).replace(/[\ud800-\udbff]$/, '')}…`;
}

/** Replaces part of an input's text the way typing would, so that undo keeps working. */
export function replaceText(input: TextField, from: number, to: number, text: string): void {
  input.focus();
  input.setSelectionRange(from, to);
  if (document.execCommand?.(text ? 'insertText' : 'delete', false, text)) return;
  input.setRangeText(text, from, to, 'end');
  input.dispatchEvent(new InputEvent('input', { bubbles: true }));
}

export class CompletionList {
  readonly #input: TextField;
  readonly #source: CompletionSource;
  readonly #list: HTMLElement;
  readonly #listeners = new AbortController();
  #offer: Offer | null = null;
  #at = 0;
  /** The caret right after a space that a completion added. */
  #addedSpace = -1;
  #canvas: HTMLCanvasElement | null = null;

  /**
   * Its listeners come before those added later: what it takes, they do not see. `id` is
   * that of the list, which stands in `host`: outside of an open dialog it would lie under it.
   * Without one it stands in the part of the page that has the field.
   */
  constructor(input: TextField, source: CompletionSource, options: { id?: string; host?: Element } = {}) {
    const { id = 'completion', host = input.closest('main') ?? document.body } = options;
    const { signal } = this.#listeners;
    this.#input = input;
    this.#source = source;
    this.#list = h('div.completion', { role: 'listbox', id, hidden: true });
    sayAs(this.#list, 'aria-label', layout.completions);
    document.getElementById(id)?.remove();
    host.append(this.#list);
    input.setAttribute('aria-controls', id);
    input.setAttribute('aria-autocomplete', 'list');
    // ARIA has no `combobox` with several lines. A field of that kind says that it has a list, and
    // the active completion says that the list is open.
    if (this.#isLong) input.setAttribute('aria-haspopup', 'listbox');
    else input.setAttribute('role', 'combobox');
    this.#tellOpen(false);

    const listen = (type: string, run: (event: Event) => void) =>
      input.addEventListener(type, run, { signal });
    listen('keydown', (event) => this.#key(event as KeyboardEvent));
    // Someone who types the space that was just inserted for them wants only one.
    listen('beforeinput', (event) => {
      if ((event as InputEvent).data === ' ' && input.selectionStart === this.#addedSpace) {
        event.preventDefault();
      }
      this.#addedSpace = -1;
    });
    // An empty input only opens the list when asked to, by ArrowDown or Ctrl+Space.
    listen('input', () => (input.value.trim() ? source.want() : this.close()));
    listen('blur', () => this.close());
    const moves = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
    if (this.#isLong) moves.push('PageUp', 'PageDown');
    const hasText = () => (this.#isLong ? input.value.trim() : input.value) !== '';
    listen('click', () => (hasText() ? source.want() : this.close()));
    listen('keyup', (event) => {
      const { key } = event as KeyboardEvent;
      if (hasText() && moves.includes(key)) source.want();
    });
    if (this.#isLong) {
      // The field itself, or a dialog around it. Scrolling does not bubble.
      const follow = (event: Event) => {
        if (this.#offer && (event.target as Node).contains(input)) this.#place(this.#offer);
      };
      document.addEventListener('scroll', follow, { capture: true, passive: true, signal });
    }
    // Pressing a row must not take the focus away from the input.
    for (const type of ['pointerdown', 'mousedown']) {
      this.#list.addEventListener(type, (event) => event.preventDefault());
    }
    this.#list.addEventListener('click', (event) => {
      const row = (event.target as Element).closest('.item');
      if (row && this.#isCurrent()) this.#accept([...this.#list.children].indexOf(row));
    });
  }

  get isOpen(): boolean {
    return this.#offer !== null;
  }

  /** The field has several lines, and keys of its own for them. */
  get #isLong(): boolean {
    return this.#input instanceof HTMLTextAreaElement;
  }

  /** Takes the list and its listeners away. */
  remove(): void {
    this.close();
    this.#listeners.abort();
    this.#list.remove();
  }

  close(): void {
    this.#source.drop();
    this.#hide();
  }

  /** The answer for `text` with the caret at `cursor`. */
  show(text: string, cursor: number, items: readonly Item[]): void {
    const input = this.#input;
    const isSelection = input.selectionStart !== input.selectionEnd;
    const isStale = input.value !== text || input.selectionStart !== cursor;
    if (isStale) return;
    if (items.length === 0 || isSelection || document.activeElement !== input) {
      this.#hide();
      return;
    }
    this.#offer = { text, cursor, items: items.slice(0, ROWS) };
    this.#at = 0;
    this.#list.replaceChildren(
      ...this.#offer.items.map((item, index) =>
        h(
          'div.item',
          { role: 'option', id: `${this.#list.id}-${index}` },
          h('span.kind', {}, BADGES[item.kind]),
          h('span.text.mono', {}, data(cut(item.label, SHOWN))),
          h('span.hint', {}, told(cut(item.detail, SHOWN))),
        ),
      ),
    );
    // A popover only while it shows: who looks for an open popover does not find it.
    this.#list.classList.add('popover');
    this.#list.hidden = false;
    this.#tellOpen(true);
    this.#place(this.#offer);
    this.#mark();
  }

  #hide(): void {
    this.#offer = null;
    this.#list.hidden = true;
    this.#list.classList.remove('popover');
    this.#tellOpen(false);
    this.#input.removeAttribute('aria-activedescendant');
  }

  /** Only a `combobox` has this attribute. */
  #tellOpen(isOpen: boolean): void {
    if (!this.#isLong) this.#input.setAttribute('aria-expanded', String(isOpen));
  }

  #isCurrent(): boolean {
    const offer = this.#offer;
    const { value, selectionStart, selectionEnd } = this.#input;
    const isCaret = selectionStart === selectionEnd;
    return offer !== null && isCaret && offer.text === value && offer.cursor === selectionStart;
  }

  /** Below the input, or below the line of the caret, at the start of what is replaced. */
  #place({ text, items }: Offer): void {
    const input = this.#input;
    const box = input.getBoundingClientRect();
    const style = getComputedStyle(input);
    const before = text.slice(0, items[0]?.from ?? 0);
    const caret = this.#widthOf(before.slice(before.lastIndexOf('\n') + 1), style) - input.scrollLeft;
    // The column of the badges hangs out to the left.
    const left = box.left + (Number.parseFloat(style.paddingLeft) || 0) + Math.max(0, caret) - 40;
    const room = window.innerWidth - this.#list.offsetWidth - MARGIN;
    this.#list.style.left = `${Math.max(MARGIN, Math.min(left, room))}px`;
    const top = this.#isLong ? this.#besideLine(before, box, style) : box.bottom + GAP;
    this.#list.style.top = `${top}px`;
  }

  /** Below the last line of this text, or above it when there is no room. The field does not wrap. */
  #besideLine(before: string, box: DOMRect, style: CSSStyleDeclaration): number {
    const height = Number.parseFloat(style.lineHeight) || Number.parseFloat(style.fontSize) * 1.2;
    const start = box.top + this.#input.clientTop + (Number.parseFloat(style.paddingTop) || 0);
    const line = start + (before.split('\n').length - 1) * height - this.#input.scrollTop;
    // A line that is scrolled out of the field is not looked for outside of it.
    const within = (y: number) => Math.max(box.top, Math.min(y, box.bottom));
    const below = within(line + height) + GAP;
    const above = within(line) - GAP - this.#list.offsetHeight;
    const isBelow = below + this.#list.offsetHeight <= window.innerHeight - MARGIN;
    return isBelow || above < MARGIN ? below : above;
  }

  /** As the field draws a line. */
  #widthOf(line: string, style: CSSStyleDeclaration): number {
    this.#canvas ??= document.createElement('canvas');
    const context = this.#canvas.getContext('2d');
    if (!context) return 0;
    context.font = `${style.fontSize} ${style.fontFamily}`;
    const [first = '', ...others] = line.split('\t');
    let width = context.measureText(first).width;
    const stop = context.measureText(' ').width * TAB;
    for (const part of others) {
      width = (Math.floor(width / stop) + 1) * stop + context.measureText(part).width;
    }
    return width;
  }

  #mark(): void {
    const rows = [...this.#list.children];
    rows.forEach((row, index) => {
      row.setAttribute('aria-selected', String(index === this.#at));
    });
    const current = rows[this.#at];
    if (!current) return;
    current.scrollIntoView?.({ block: 'nearest' });
    this.#input.setAttribute('aria-activedescendant', current.id);
  }

  #accept(index: number): void {
    const item = this.#offer?.items[index];
    if (!item) return;
    this.#hide();
    const { from, to, insert } = item;
    // A space that is there already is not doubled.
    const spaced = insert.endsWith(' ') && this.#input.value[to] === ' ' ? insert.slice(0, -1) : insert;
    replaceText(this.#input, from, to, spaced);
    this.#addedSpace = spaced.endsWith(' ') ? (this.#input.selectionStart ?? -1) : -1;
  }

  /** `↓` has nowhere else to go. In an empty field it asks for nothing. */
  #isAtLastLine(): boolean {
    const { value, selectionEnd } = this.#input;
    return value.trim() !== '' && !value.includes('\n', selectionEnd ?? 0);
  }

  #key(event: KeyboardEvent): void {
    if (event.isComposing) return;
    if (!this.isOpen) {
      if (event.key !== 'ArrowDown' && !(event.key === ' ' && event.ctrlKey)) return;
      if (event.shiftKey) return;
      if (event.key === 'ArrowDown' && this.#isLong && !this.#isAtLastLine()) return;
      event.preventDefault();
      this.#source.want();
      return;
    }
    if (event.shiftKey) return;
    if (this.#isLong && event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      this.close(); // it presses a button of the dialog around the field
      return;
    }
    const count = this.#offer?.items.length ?? 0;
    // Rows for an older text stay until the new ones are there, but they are not taken.
    const isCurrent = this.#isCurrent();
    const step = (by: number) => () => {
      this.#at = (this.#at + by) % count;
      this.#mark();
    };
    const actions: Record<string, (() => void) | undefined> = {
      ArrowDown: step(1),
      ArrowUp: step(count - 1),
      Tab: isCurrent ? () => this.#accept(this.#at) : undefined,
      Enter: isCurrent ? () => this.#accept(this.#at) : undefined,
      Escape: () => this.close(),
    };
    const action = actions[event.key];
    if (!action) return;
    event.preventDefault();
    event.stopImmediatePropagation(); // the filter bar must not see this Enter or Esc
    action();
  }
}
