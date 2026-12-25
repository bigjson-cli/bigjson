// The completion list under the caret of the filter input. The server says what
// is offered. The input keeps the focus; this only listens to its keys.
import { h } from './dom.ts';
import type { CompletionKind, Completion as Item } from './protocol/index.ts';

const BADGES: Record<CompletionKind, string> = {
  field: 'field',
  function: 'fn',
  record: '$',
  operator: 'op',
  value: 'val',
  type: 'type',
  method: 'method',
  query: 'query',
};
/** So many rows are drawn; a server offers far fewer. */
const ROWS = 200;
/** So much of a label and of a detail is shown. */
const SHOWN = 200;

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
export function replaceText(input: HTMLInputElement, from: number, to: number, text: string): void {
  input.focus();
  input.setSelectionRange(from, to);
  if (document.execCommand?.(text ? 'insertText' : 'delete', false, text)) return;
  input.setRangeText(text, from, to, 'end');
  input.dispatchEvent(new InputEvent('input', { bubbles: true }));
}

export class CompletionList {
  readonly #input: HTMLInputElement;
  readonly #source: CompletionSource;
  readonly #list: HTMLElement;
  #offer: Offer | null = null;
  #at = 0;
  /** The caret right after a space that a completion added. */
  #addedSpace = -1;
  #canvas: HTMLCanvasElement | null = null;

  /** Its listeners come before those added later: what it takes, they do not see. */
  constructor(input: HTMLInputElement, source: CompletionSource) {
    this.#input = input;
    this.#source = source;
    this.#list = h('div.completion', { role: 'listbox', id: 'completion', hidden: true });
    this.#list.setAttribute('aria-label', 'Completions');
    document.getElementById('completion')?.remove();
    document.body.append(this.#list);
    input.setAttribute('role', 'combobox');
    input.setAttribute('aria-controls', 'completion');
    input.setAttribute('aria-autocomplete', 'list');
    input.setAttribute('aria-expanded', 'false');

    input.addEventListener('keydown', (event) => this.#key(event));
    // Someone who types the space that was just inserted for them wants only one.
    input.addEventListener('beforeinput', (event) => {
      if ((event as InputEvent).data === ' ' && input.selectionStart === this.#addedSpace) {
        event.preventDefault();
      }
      this.#addedSpace = -1;
    });
    // An empty input only opens the list when asked to, by ArrowDown or Ctrl+Space.
    input.addEventListener('input', () => (input.value.trim() ? source.want() : this.close()));
    input.addEventListener('blur', () => this.close());
    input.addEventListener('click', () => (input.value ? source.want() : this.close()));
    input.addEventListener('keyup', (event) => {
      if (input.value && ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) source.want();
    });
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
          { role: 'option', id: `completion-${index}` },
          h('span.kind', {}, BADGES[item.kind]),
          h('span.text.mono', {}, cut(item.label, SHOWN)),
          h('span.hint', {}, cut(item.detail, SHOWN)),
        ),
      ),
    );
    // A popover only while it shows: who looks for an open popover does not find it.
    this.#list.classList.add('popover');
    this.#list.hidden = false;
    input.setAttribute('aria-expanded', 'true');
    this.#place(this.#offer);
    this.#mark();
  }

  #hide(): void {
    this.#offer = null;
    this.#list.hidden = true;
    this.#list.classList.remove('popover');
    this.#input.setAttribute('aria-expanded', 'false');
    this.#input.removeAttribute('aria-activedescendant');
  }

  #isCurrent(): boolean {
    const offer = this.#offer;
    return offer !== null && offer.text === this.#input.value && offer.cursor === this.#input.selectionStart;
  }

  /** Below the input, at the start of what is replaced. */
  #place({ text, items }: Offer): void {
    const input = this.#input;
    const box = input.getBoundingClientRect();
    const style = getComputedStyle(input);
    this.#canvas ??= document.createElement('canvas');
    const context = this.#canvas.getContext('2d');
    let caret = 0;
    if (context) {
      context.font = `${style.fontSize} ${style.fontFamily}`;
      caret = context.measureText(text.slice(0, items[0]?.from ?? 0)).width - input.scrollLeft;
    }
    // The column of the badges hangs out to the left.
    const left = box.left + (Number.parseFloat(style.paddingLeft) || 0) + Math.max(0, caret) - 40;
    const room = window.innerWidth - this.#list.offsetWidth - 8;
    this.#list.style.left = `${Math.max(8, Math.min(left, room))}px`;
    this.#list.style.top = `${box.bottom + 5}px`;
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

  #key(event: KeyboardEvent): void {
    if (event.isComposing) return;
    if (!this.isOpen) {
      if (event.key !== 'ArrowDown' && !(event.key === ' ' && event.ctrlKey)) return;
      if (event.shiftKey) return;
      event.preventDefault();
      this.#source.want();
      return;
    }
    if (event.shiftKey) return;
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
