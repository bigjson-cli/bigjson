// The completion list under the caret of the filter input. The input keeps the
// focus; this only listens to its keys while the list is open.
import { h } from './dom.js';
import { complete } from './query.js';

const KIND_BADGES = { field: 'field', function: 'fn', record: '$', operator: 'op', value: 'val', type: 'type' };

/** Replaces part of an input's text the way typing would, so undo keeps working. */
export function replaceText(input, from, to, text) {
  input.focus();
  input.setSelectionRange(from, to);
  if (document.execCommand(text ? 'insertText' : 'delete', false, text)) return;
  input.setRangeText(text, from, to, 'end');
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

export class Completion {
  constructor(input, getProfile) {
    this.input = input;
    this.getProfile = getProfile;
    this.offer = null; // { from, to, items } while the list is open
    this.at = 0;
    this.addedSpace = -1; // caret position right after a space that a completion added
    this.list = h('div.popover.completion', { role: 'listbox', id: 'completion', hidden: true });
    document.body.append(this.list);
    input.setAttribute('role', 'combobox');
    input.setAttribute('aria-controls', 'completion');
    input.setAttribute('aria-expanded', 'false');
    input.addEventListener('keydown', (event) => this.#key(event));
    // Someone who types the space that was just inserted for them wants only one.
    input.addEventListener('beforeinput', (event) => {
      if (event.data === ' ' && input.selectionStart === this.addedSpace) event.preventDefault();
      this.addedSpace = -1;
    });
    // An empty input only opens the list when asked to, by ArrowDown or Ctrl+Space.
    input.addEventListener('input', () => (input.value.trim() ? this.refresh() : this.close()));
    input.addEventListener('blur', () => this.close());
    input.addEventListener('click', () => (this.input.value ? this.refresh() : this.close()));
    input.addEventListener('keyup', (event) => {
      if (input.value && ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) this.refresh();
    });
    // Pressing a row must not take the focus away from the input.
    this.list.addEventListener('pointerdown', (event) => event.preventDefault());
    this.list.addEventListener('mousedown', (event) => event.preventDefault());
    this.list.addEventListener('click', (event) => {
      const row = event.target.closest('.item');
      if (row) this.#accept([...this.list.children].indexOf(row));
    });
  }

  get isOpen() {
    return this.offer !== null;
  }

  close() {
    this.offer = null;
    this.list.hidden = true;
    this.input.setAttribute('aria-expanded', 'false');
    this.input.removeAttribute('aria-activedescendant');
  }

  refresh() {
    const { input } = this;
    const profile = this.getProfile();
    if (!profile?.tree || input.selectionStart !== input.selectionEnd) return this.close();
    const offer = complete(input.value, input.selectionStart, profile);
    if (!offer.items.length) return this.close();
    this.offer = offer;
    this.at = 0;
    this.list.replaceChildren(...offer.items.map((item, i) => h('div.item', { role: 'option', id: `completion-${i}` },
      h('span.kind', {}, KIND_BADGES[item.kind]), h('span.text.mono', {}, item.label), h('span.hint', {}, item.detail))));
    this.list.hidden = false;
    input.setAttribute('aria-expanded', 'true');
    this.#position();
    return this.#mark();
  }

  #position() {
    const { input, list } = this;
    const box = input.getBoundingClientRect();
    const style = getComputedStyle(input);
    const context = (this.canvas ??= document.createElement('canvas')).getContext('2d');
    context.font = `${style.fontSize} ${style.fontFamily}`;
    const caret = context.measureText(input.value.slice(0, this.offer.from)).width - input.scrollLeft;
    const left = box.left + parseFloat(style.paddingLeft) + Math.max(0, caret) - 40; // the badge column hangs out to the left
    list.style.left = `${Math.max(8, Math.min(left, window.innerWidth - list.offsetWidth - 8))}px`;
    list.style.top = `${box.bottom + 5}px`;
  }

  #mark() {
    [...this.list.children].forEach((row, i) => row.setAttribute('aria-selected', String(i === this.at)));
    this.list.children[this.at].scrollIntoView({ block: 'nearest' });
    this.input.setAttribute('aria-activedescendant', `completion-${this.at}`);
  }

  #accept(at) {
    const { from, to, items } = this.offer;
    const { insert } = items[at];
    this.close();
    // Do not double a space that is already there.
    const spaced = insert.endsWith(' ') && this.input.value[to] === ' ' ? insert.slice(0, -1) : insert;
    replaceText(this.input, from, to, spaced);
    this.addedSpace = spaced.endsWith(' ') ? this.input.selectionStart : -1;
  }

  #key(event) {
    if (event.isComposing) return;
    if (!this.isOpen) {
      if (event.key !== 'ArrowDown' && !(event.key === ' ' && event.ctrlKey)) return;
      event.preventDefault();
      this.refresh();
      return;
    }
    const count = this.offer.items.length;
    const actions = {
      ArrowDown: () => (this.at = (this.at + 1) % count),
      ArrowUp: () => (this.at = (this.at + count - 1) % count),
      Tab: () => this.#accept(this.at),
      Enter: () => this.#accept(this.at),
      Escape: () => this.close(),
    };
    if (!actions[event.key] || event.shiftKey) return;
    event.preventDefault();
    event.stopImmediatePropagation(); // the filter bar must not see this Enter or Esc
    actions[event.key]();
    if (this.isOpen && event.key.startsWith('Arrow')) this.#mark();
  }
}
