// Tree: the filter of the popup as levels of `and` and `or`, and rows of one field, one comparison
// and one value (design of the popup, section 5). It edits the draft. What a text means, only the
// server knows: the rules for the words of a box stand in `filtervalue.ts`.
import { cut } from './completion.ts';
import { icon } from './dom.ts';
import { h, say, sayAs } from './doors.ts';
import type { FilterDraft } from './filterdraft.ts';
import { type Code, hasRight, isOfList, type Level, type Row, writtenOf } from './filtertext.ts';
import { rightOf, shownRight, switchOf, typesOf } from './filtervalue.ts';
import type {
  AnalyzeAnswer,
  Completion,
  CompletionKind,
  Field,
  FilterValue,
  ProfileGetAnswer,
  ValueType,
} from './protocol/index.ts';
import { data, type Text, told } from './text.ts';
import * as texts from './texts/filter_popup.ts';
import * as syntax from './texts/filter_syntax.ts';
import * as layout from './texts/layout.ts';

type Node = Level | Row | Code;
/** The boxes of a row. */
type Part = 'field' | 'op' | 'value' | 'code';
type Box = HTMLInputElement | HTMLTextAreaElement | HTMLButtonElement;

/** What the tree needs of the popup. */
export interface TreePopup {
  readonly session: {
    readonly fields: { readonly profile: ProfileGetAnswer | null };
    /** `null`: a newer list was asked for, or it failed. */
    complete(text: string, cursor: number): Promise<AnalyzeAnswer | null>;
  };
  readonly draft: FilterDraft;
  apply(): Promise<void>;
  showCode(): void;
}

export interface FilterTree {
  readonly host: HTMLElement;
  changed(): void;
  focus(): void;
  close(): void;
}

/** Levels that are drawn. What lies deeper is a row of code. */
const LEVELS = 6;
/** So long an unfinished word is not yet called an error, as in Code. */
const PATIENCE = 800;
/** Entries of a list that are drawn. */
const ENTRIES = 200;
/** So much of an entry and of a message is shown. */
const SHOWN = 200;
/** The least width of a list. */
const LIST_WIDTH = 270;
const COMPARISONS_WIDTH = 290;
/** Between a box and its list, and from there to the edge of the window. */
const GAP = 3;
const MARGIN = 8;
/** In a narrow window the field and the value share the room by their letters, between these. */
const LETTERS_MIN = 6;
const LETTERS_MAX = 40;
/** A name with a `$` that does not exist: everything is offered for it. */
const ANY_FIELD = '$field'; // not a text: syntax of the filter
/** Functions that no comparison follows, or that need more than a field. */
const OVER_ITEMS = /^(any|all|count|sum|exists|missing)\($/;
/** Signs that a box would drop, or that would turn the direction of its text. */
const UNSEEN = /[\p{Cc}\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu;

/**
 * A part in quotes. One that nobody closed goes to the end: to look for another end from each quote in
 * it would take seconds.
 */
const QUOTED = /"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)/gs;
const QUOTED_OR_SPACE = new RegExp(`${QUOTED.source}|\\s+`, 'gs');

const BADGES: Partial<Record<CompletionKind, Text>> = {
  field: layout.badgeField,
  record: layout.badgeField,
  function: layout.badgeFunction,
  value: layout.badgeValue,
  type: layout.badgeType,
};

const newRow = (field = ''): Row => ({ not: false, field, op: '==', right: [], rightIs: 'value' });
const isBlank = (node: Node): boolean =>
  'field' in node && node.field === '' && node.right.length === 0 && node.rightIs === 'value';
const otherJoin = ({ join }: Level) => (join === 'and' ? 'or' : 'and');
// not a text: the language of filters
const wordOf = ({ not, op }: Pick<Row, 'not' | 'op'>): string => (not ? `not ${op}` : op);
// not a text: the language of filters
const isKindOp = (op: string): boolean => op === 'is' || op === 'is not';

/** The words of one node alone. */
const aloneOf = (node: Node): string => writtenOf({ not: false, join: 'and', nodes: [node] });

const escaped = (text: string): string =>
  text.replace(UNSEEN, (sign) => `\\u${sign.charCodeAt(0).toString(16).padStart(4, '0')}`);

/** A field as its box shows it. Between its words a line break is only white space. */
const shownField = (field: string): string =>
  field.replace(QUOTED_OR_SPACE, (part) => (part.trim() ? escaped(part) : ' '));

/** The values of a row for a box of one line: a number can have a line break behind its sign. */
const onOneLine = (right: readonly FilterValue[]): FilterValue[] =>
  right.map((value) => (value.is === 'number' ? { ...value, text: value.text.replace(/\s+/g, ' ') } : value));

/** The right side as its box shows it. In quotes an escape means the same as its sign. */
function shownValue(row: Row, seen: readonly ValueType[]): string {
  const right = onOneLine(row.right);
  const shown = shownRight({ op: row.op, right }, seen);
  if (shown.search(UNSEEN) < 0) return shown;
  if (row.rightIs === 'field') return shownField(shown);
  return right.map(({ text }) => escaped(text)).join(', ');
}

/** What a value says: of a text in quotes, what is in them. */
function plainOf({ is, text, plain }: FilterValue): string {
  if (plain !== undefined || is !== 'text') return plain ?? text;
  const inside = text.slice(1, -1);
  const json = text.startsWith("'") ? inside.replace(/\\.|"/gs, (sign) => QUOTES[sign] ?? sign) : inside;
  try {
    return JSON.parse(`"${json}"`) as string;
  } catch {
    return text;
  }
}
/** A quote in single quotes, and as JSON has it. */
const QUOTES: Record<string, string> = { "\\'": "'", '"': '\\"' };

/** Whether a choice changes nothing. */
const isSameRow = (one: Row, other: Row): boolean =>
  wordsOfRow(one) === wordsOfRow(other) && one.isEmptyList === other.isEmptyList;
const wordsOfRow = ({ not, field, op, right, rightIs }: Row): string =>
  JSON.stringify([not, field, op, rightIs, right.map(({ is, text }) => [is, text])]);

/** How a node is drawn at this depth. The top has the depth 1. */
function shapeOf(node: Node, depth: number): 'level' | 'row' | 'code' {
  if ('nodes' in node) return depth <= LEVELS ? 'level' : 'code';
  if ('code' in node) return 'code';
  // A box of one line would drop the line break, and with it a part of the expression.
  return node.right.some(({ is, text }) => is === 'pattern' && /[\r\n]/.test(text)) ? 'code' : 'row';
}

/** The row with another comparison. It keeps its value where the new one can have it. */
function withComparison(row: Row, { op, not }: Pick<Row, 'op' | 'not'>, seen: readonly ValueType[]): Row {
  const { isEmptyList, ...rest } = row;
  const next = { ...rest, op, not };
  // It has none, and keeps the value for the next comparison.
  if (!hasRight(op)) return { ...row, op, not };
  if (row.rightIs === 'field') {
    return switchOf({ op, rightIs: 'field' }) ? next : { ...next, right: [], rightIs: 'value' };
  }
  const [first] = row.right;
  if (!first) return { ...next, ...(isEmptyList && isOfList(op) && { isEmptyList }) };
  if (isKindOp(op) !== (first.is === 'kind')) return { ...next, right: [] };
  if ((op === 'matches') !== (first.is === 'pattern')) {
    return { ...next, right: rightOf(next, plainOf(first), seen) };
  }
  return isOfList(op) ? next : { ...next, right: [first] };
}

/** What a list has. */
interface Offers {
  readonly entries: readonly Entry[];
  /** The one that is chosen when the list opens. */
  readonly at?: number;
  readonly width?: number;
}
/** What it offers, and what happens when it is taken. */
interface Entry {
  readonly badge?: Text | undefined;
  readonly label: string;
  readonly detail: string;
  take(): void;
}

let lists = 0;

/** The list under a box, which keeps the focus. No entry is chosen before an arrow key. */
class EntryList {
  readonly el: HTMLElement;
  #box: Box | null = null;
  /** The text of the box for which the list was made. */
  #text = '';
  #entries: readonly Entry[] = [];
  #at = -1;
  #width = 0;

  constructor() {
    lists += 1;
    this.el = h('div.completion.ft-list', { role: 'listbox', id: `filter-tree-list-${lists}`, hidden: true });
    sayAs(this.el, 'aria-label', layout.completions);
    // A press on an entry must not take the focus away from the box.
    for (const type of ['pointerdown', 'mousedown']) {
      this.el.addEventListener(type, (event) => event.preventDefault());
    }
    this.el.addEventListener('click', (event) => {
      const entry = (event.target as Element).closest('.item');
      if (entry) this.#take([...this.el.children].indexOf(entry));
    });
  }

  isOpenFor(box: Element): boolean {
    return this.#box === box;
  }

  show(box: Box, { entries, at = -1, width = LIST_WIDTH }: Offers): void {
    this.close();
    if (entries.length === 0) return;
    this.#box = box;
    this.#text = box.value;
    this.#entries = entries.slice(0, ENTRIES);
    this.#at = at;
    this.#width = width;
    this.el.replaceChildren(
      ...this.#entries.map(({ badge, label, detail }, index) =>
        h(
          'div.item',
          { role: 'option', id: `${this.el.id}-${index}` },
          badge ? h('span.kind', {}, badge) : null,
          h('span.text.mono', {}, data(cut(escaped(label), SHOWN))),
          h('span.hint', {}, told(cut(detail, SHOWN))),
        ),
      ),
    );
    this.el.classList.add('popover');
    this.el.hidden = false;
    box.setAttribute('aria-controls', this.el.id);
    box.setAttribute('aria-expanded', 'true');
    this.place();
    this.#mark();
  }

  close(): void {
    this.#box?.setAttribute('aria-expanded', 'false');
    this.#box?.removeAttribute('aria-activedescendant');
    this.#box = null;
    this.el.hidden = true;
    this.el.classList.remove('popover');
  }

  /** Below its box, or above it when there is no room. */
  place(): void {
    if (!this.#box) return;
    const at = this.#box.getBoundingClientRect();
    const { style } = this.el;
    const width = Math.min(window.innerWidth - 2 * MARGIN, Math.max(at.width, this.#width));
    style.width = `${width}px`;
    style.left = `${Math.max(MARGIN, Math.min(at.left, window.innerWidth - width - MARGIN))}px`;
    const height = this.el.offsetHeight;
    const above = at.top - GAP - height;
    const isBelow = at.bottom + GAP + height <= window.innerHeight - MARGIN || above < MARGIN;
    style.top = `${isBelow ? at.bottom + GAP : above}px`;
  }

  /** Whether the key was for the list. */
  key(event: KeyboardEvent): boolean {
    const { key, shiftKey, ctrlKey, metaKey } = event;
    if (!this.#box || shiftKey || ctrlKey || metaKey) return false;
    const count = this.#entries.length;
    const isTaken = (key === 'Enter' || key === 'Tab') && this.#at >= 0;
    if (key === 'ArrowDown') this.#at = (this.#at + 1) % count;
    else if (key === 'ArrowUp') this.#at = (this.#at <= 0 ? count : this.#at) - 1;
    else if (isTaken) this.#take(this.#at);
    else if (key === 'Escape') this.close();
    else return false;
    event.preventDefault();
    event.stopPropagation(); // the popup must not see this `Esc`
    this.#mark();
    return true;
  }

  #take(at: number): void {
    const entry = this.#entries[at];
    const isStale = !this.#box?.isConnected || this.#box.value !== this.#text;
    this.close();
    if (!isStale) entry?.take();
  }

  #mark(): void {
    if (!this.#box) return;
    const items = [...this.el.children];
    items.forEach((item, index) => {
      item.setAttribute('aria-selected', String(index === this.#at));
    });
    const chosen = items[this.#at];
    if (!chosen) return;
    chosen.scrollIntoView?.({ block: 'nearest' });
    this.#box.setAttribute('aria-activedescendant', chosen.id);
  }
}

/** What the drawings of the nodes ask of the tree. */
interface Owner {
  /** A drawing has another node now. `null`: it goes, and each level that it leaves empty. */
  put(view: View, node: Node | null, part?: Part): void;
  focusOn(node: Node, part: Part): void;
  offer(view: RowView, box: Box, isAll: boolean): void;
  typesOf(row: Pick<Row, 'field' | 'op'>): ValueType[];
}

let views = 0;

/** The drawing of one node. It stays as long as its node does. */
abstract class View {
  /** Names it for the steps of the draft. */
  readonly id: number;
  readonly owner: Owner;
  readonly parent: LevelView | null;
  readonly depth: number;
  abstract readonly el: HTMLElement;
  abstract readonly shape: 'level' | 'row' | 'code';
  abstract node: Node;

  constructor(owner: Owner, parent: LevelView | null) {
    views += 1;
    this.id = views;
    this.owner = owner;
    this.parent = parent;
    this.depth = parent ? parent.depth + 1 : 1;
  }

  /** Draws this node in place of the one before. */
  abstract draw(node: Node): void;
}

/** A row of boxes: that of a test, or of code. */
abstract class BoxView extends View {
  readonly el: HTMLElement = h('div.ft-row', { 'data-ft': '' });
  readonly #wrong: HTMLElement = h('p.ft-wrong', { id: `filter-tree-wrong-${this.id}` });

  box(part: Part | null): Box | null {
    return part && this.el.querySelector<Box>(`[data-part="${part}"]`);
  }

  /** Puts new boxes into the row. The focus stays in its box, behind the text. */
  protected fill(...children: (Node_ | null)[]): void {
    const active = this.el.contains(document.activeElement) ? document.activeElement : null;
    const part = active?.getAttribute('data-part') as Part | null | undefined;
    this.el.replaceChildren(...children.filter((child) => child !== null));
    if (part) this.focus(part);
  }

  focus(part: Part | null = null): void {
    const box = this.box(part) ?? this.el.querySelector<Box>('[data-part]');
    box?.focus();
    if (box && 'setSelectionRange' in box) box.setSelectionRange(box.value.length, box.value.length);
  }

  /** `null`: nothing is wrong any more. */
  mark(part: Part | null, message: Text | null = null): void {
    for (const box of this.el.querySelectorAll('[data-part]')) {
      box.removeAttribute('aria-invalid');
      box.removeAttribute('aria-describedby');
    }
    const box = this.box(part);
    if (!box || !message) {
      this.#wrong.remove();
      return;
    }
    box.setAttribute('aria-invalid', 'true');
    box.setAttribute('aria-describedby', this.#wrong.id);
    say(this.#wrong, message);
    this.el.append(this.#wrong);
  }

  /** Into a new level, and away. */
  protected buttons(remove: Text): HTMLElement {
    return h(
      'span.ft-act',
      {},
      // A level below the last one that is drawn could only be code.
      this.depth <= LEVELS ? iconButton(bracketIcon(), texts.intoLevel, () => this.#intoLevel()) : null,
      iconButton(icon('close'), remove, () => this.owner.put(this, null), 'ft-remove'),
    );
  }

  #intoLevel(): void {
    const join = this.parent ? otherJoin(this.parent.node) : 'or';
    const row = newRow();
    this.owner.put(this, { not: false, join, nodes: [this.node, row] });
    this.owner.focusOn(row, 'field');
  }
}
type Node_ = globalThis.Node;

function iconButton(sign: SVGSVGElement, label: Text, onclick: () => void, cls = ''): HTMLButtonElement {
  const button = h('button.icon-btn', { type: 'button', 'aria-label': label, title: label, onclick }, sign);
  if (cls) button.classList.add(cls);
  return button;
}

/** `+` in brackets. The icons of the page have none like it. */
function bracketIcon(): SVGSVGElement {
  const svg = icon('');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', 'M5 2.5H3v11h2M11 2.5h2v11h-2M6 8h4M8 6v4');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.replaceChildren(path);
  return svg;
}

const FIELD_PROPS = { spellcheck: false, autocomplete: 'off', autocapitalize: 'off' };

class RowView extends BoxView {
  readonly shape = 'row';
  node: Row;
  /** The row as its boxes were drawn: what nobody has typed since then keeps its words. */
  #drawn: Row;

  constructor(owner: Owner, parent: LevelView | null, node: Row) {
    super(owner, parent);
    this.node = node;
    this.#drawn = node;
    this.draw(node);
  }

  draw(node: Row): void {
    this.node = node;
    const value = shownValue(node, this.owner.typesOf(node));
    this.#drawn = node;
    this.fill(
      this.#input('field', shownField(node.field), texts.field, texts.field),
      h(
        'button.ft-op',
        {
          ...{ type: 'button', role: 'combobox', 'data-part': 'op', 'aria-expanded': 'false' },
          ...{ 'aria-haspopup': 'listbox', 'aria-label': texts.comparison, title: data(wordOf(node)) },
        },
        h('span', {}, data(wordOf(node))),
        icon('down'),
      ),
      hasRight(node.op) ? this.#value(node, value) : h('span'),
      this.buttons(texts.removeEmpty),
    );
    this.#follow();
  }

  #input(part: Part, value: string, label: Text, placeholder: Text): HTMLElement {
    const input = h('input', {
      ...{ ...FIELD_PROPS, type: 'text', value: data(value), role: 'combobox', 'data-part': part },
      ...{ 'aria-label': label, placeholder, 'aria-expanded': 'false', 'aria-autocomplete': 'list' },
    });
    return h(`span.ft-box.ft-${part}` as 'span', {}, input, icon('down'));
  }

  #value(node: Row, value: string): HTMLElement {
    const isField = node.rightIs === 'field';
    const kind = isOfList(node.op) ? texts.values : texts.value;
    const box = isField
      ? this.#input('value', value, texts.fieldToCompare, texts.field)
      : this.#input('value', value, kind, kind);
    const now = switchOf(node);
    if (!now) return box;
    const words = now === 'field' ? [texts.isField, texts.isFieldShort] : [texts.isValue, texts.isValueShort];
    const hint = now === 'field' ? texts.toValue : texts.toField;
    box.classList.add('ft-two');
    box.prepend(
      h(
        'button.ft-switch',
        { type: 'button', title: hint, 'aria-label': hint, onclick: () => this.#turn() },
        h('span.long', {}, words[0]),
        h('span.short', {}, words[1]),
      ),
    );
    return box;
  }

  /** From a value to a field, and back. */
  #turn(): void {
    const { isEmptyList: _, ...row } = this.node;
    this.take({ ...row, right: [], rightIs: row.rightIs === 'field' ? 'value' : 'field' }, 'value');
    const box = this.box('value');
    box?.focus();
    if (box) this.owner.offer(this, box, true);
  }

  /** Another row in place of this one, not from typing: its boxes are drawn anew. */
  take(row: Row, part: Part): void {
    const isSame = isSameRow(row, this.node);
    this.draw(isSame ? this.node : row);
    // The filter keeps the words that somebody wrote in Code, and there is no step to take back.
    if (!isSame) this.owner.put(this, row, part);
  }

  typed(part: Part, text: string): void {
    if (part === 'field') this.node = { ...this.node, field: text.trim() };
    if (part === 'value') {
      const { isEmptyList: _, ...row } = this.node;
      this.node = {
        ...row,
        right: rightOf(row, text, this.owner.typesOf(row), onOneLine(this.#drawn.right)),
      };
    }
    this.#follow();
    this.owner.put(this, this.node, part);
  }

  /** What stands beside the boxes and changes with their words. No box is drawn anew. */
  #follow(): void {
    const { field, right } = this.node;
    const label = field ? texts.removeRow(cut(shownField(field), SHOWN)) : texts.removeEmpty;
    const remove = this.el.querySelector('.ft-remove');
    if (remove) {
      sayAs(remove, 'aria-label', label);
      sayAs(remove, 'title', label);
    }
    this.box('value')?.setAttribute('data-is', right[0]?.is ?? '');
    const share = (part: Part, more = 0) => {
      const letters = (this.box(part)?.value.length ?? 0) + more;
      return `${Math.max(LETTERS_MIN, Math.min(letters, LETTERS_MAX))}fr`;
    };
    this.el.style.setProperty('--field', share('field'));
    this.el.style.setProperty('--value', share('value', 3));
  }
}

/** Everything that is no test of one field: it stays as it is written. */
class CodeView extends BoxView {
  readonly shape = 'code';
  node: Node;

  constructor(owner: Owner, parent: LevelView | null, node: Node) {
    super(owner, parent);
    this.node = node;
    this.el.classList.add('ft-code');
    this.draw(node);
  }

  draw(node: Node): void {
    this.node = node;
    // Typed code has parentheses in the text of the filter alone.
    const text = 'code' in node && !node.not ? node.code : aloneOf(node);
    const area = h('textarea', {
      ...{ ...FIELD_PROPS, value: data(text), 'data-part': 'code', 'aria-label': texts.asCode },
      ...{ rows: linesOf(text), wrap: 'off' },
    });
    this.fill(
      h('span.badge', { title: texts.staysText }, texts.code),
      h('span.ft-box', {}, area),
      this.buttons(texts.removeRow(cut(escaped(text), SHOWN))),
    );
  }

  typed(text: string): void {
    const area = this.box('code') as HTMLTextAreaElement;
    area.rows = linesOf(text);
    // Marked as the draft does it: with a node of its own the box would be drawn anew.
    this.node = { not: false, code: text.trim(), isTyped: true };
    this.owner.put(this, this.node, 'code');
  }
}

const linesOf = (text: string): number => Math.min(text.split('\n').length, 8);

class LevelView extends View {
  readonly shape = 'level';
  readonly el: HTMLElement;
  node: Level;
  views: View[] = [];
  readonly #joins: readonly HTMLButtonElement[];
  readonly #not: HTMLButtonElement;
  readonly #hint: HTMLElement = h('small');
  readonly #list: HTMLElement;

  constructor(owner: Owner, parent: LevelView | null, node: Level) {
    super(owner, parent);
    this.node = node;
    this.#joins = (['and', 'or'] as const).map((join) =>
      h('button', { type: 'button', onclick: () => this.#change({ join }) }, data(join)),
    );
    this.#not = h(
      'button.ft-not',
      { type: 'button', title: texts.turnLevel, onclick: () => this.#change({ not: !this.node.not }) },
      data('not'), // not a text: the language of filters
    );
    const add = (label: Text, make: () => [Node, Row]) =>
      h('button', { type: 'button', onclick: () => this.#add(...make()) }, label);
    this.#list = h(
      'ul',
      {},
      h(
        'li.ft-add',
        {},
        add(texts.addFilter, () => {
          const row = newRow();
          return [row, row];
        }),
        this.depth < LEVELS
          ? add(texts.addLevel, () => {
              const row = newRow();
              return [{ not: false, join: otherJoin(this.node), nodes: [row, newRow()] }, row];
            })
          : null,
      ),
    );
    this.el = h(
      'div.ft-level',
      { role: 'group', 'data-ft': '' },
      h(
        'div.ft-head',
        {},
        h('span.seg', { role: 'group', 'aria-label': texts.join }, ...this.#joins),
        this.#not,
        this.#hint,
        parent &&
          h(
            'span.ft-act',
            {},
            iconButton(icon('close'), texts.removeLevel, () => this.owner.put(this, null)),
          ),
      ),
      this.#list,
    );
    this.draw(node);
  }

  #change(change: Partial<Level>): void {
    if (change.join === this.node.join) return; // it is pressed already
    this.owner.put(this, { ...this.node, ...change });
  }

  #add(node: Node, row: Row): void {
    this.owner.put(this, { ...this.node, nodes: [...this.node.nodes, node] });
    this.owner.focusOn(row, 'field');
  }

  draw(node: Level): void {
    this.node = node;
    const isAnd = node.join === 'and';
    this.#joins.forEach((button, at) => {
      button.setAttribute('aria-pressed', String(isAnd === (at === 0)));
    });
    this.#not.setAttribute('aria-pressed', String(node.not));
    const hint = node.not
      ? isAnd
        ? texts.noneMayPass
        : texts.noOneMayPass
      : isAnd
        ? texts.allMustPass
        : texts.oneIsEnough;
    if (this.#hint.textContent !== hint) {
      say(this.#hint, hint);
      sayAs(this.el, 'aria-label', hint);
    }
    this.#drawNodes(node.nodes);
  }

  /** The same node is the same drawing. A changed one takes the place of one that has gone. */
  #drawNodes(nodes: readonly Node[]): void {
    const known = new Map(this.views.map((view) => [view.node, view]));
    const gone = new Set(this.views);
    for (const node of nodes) gone.delete(known.get(node) as View);
    this.views = nodes.map((node) => {
      const same = known.get(node);
      if (same) return same;
      const shape = shapeOf(node, this.depth + 1);
      const old = [...gone].find((view) => view.shape === shape);
      if (!old) return this.#make(node, shape);
      gone.delete(old);
      old.draw(node);
      return old;
    });
    for (const view of gone) view.el.parentElement?.remove();
    this.views.forEach(({ el }, at) => {
      const item = el.parentElement ?? h('li', {}, el);
      // One that stands right is not touched: it could have the focus.
      if (this.#list.children[at] !== item) this.#list.insertBefore(item, this.#list.children[at] ?? null);
    });
  }

  #make(node: Node, shape: View['shape']): View {
    if (shape === 'level') return new LevelView(this.owner, this, node as Level);
    if (shape === 'row') return new RowView(this.owner, this, node as Row);
    return new CodeView(this.owner, this, node);
  }

  /** The rows below it, in the order of the text. */
  rows(): BoxView[] {
    return this.views.flatMap((view) => (view instanceof LevelView ? view.rows() : [view as BoxView]));
  }
}

class Tree implements FilterTree, Owner {
  readonly host: HTMLElement;
  readonly #popup: TreePopup;
  readonly #body: HTMLElement = h('div.ft-body');
  readonly #list = new EntryList();
  readonly #listeners = new AbortController();
  /** `null` while there is no tree. */
  #top: LevelView | null = null;
  /** What stands there without a tree. */
  #note: Text | null = null;
  /** The tree of the draft that is drawn. */
  #drawn: Level | null = null;
  /** A field for which a row is still to be made. */
  #field: string | null;
  readonly #onRow: () => void;
  /** The row that gets the focus first. */
  #first: Row | null = null;
  /** The focus was here, or is wanted here, and there was no box for it. */
  #isFocusOwed = false;
  /** Where the focus was then. When it has gone on from there, nobody pulls it back. */
  #owedAt: Element | null = null;
  /** The box that is marked. */
  #wrong: { view: BoxView; part: Part } | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #fields: { of: ProfileGetAnswer; byPath: Map<string, Field> } | null = null;

  constructor(
    popup: TreePopup,
    { field = null, onRow = () => {} }: { field?: string | null; onRow?: () => void },
  ) {
    this.#popup = popup;
    this.#field = field;
    this.#onRow = onRow;
    this.host = h('div.filter-tree', {}, this.#body, this.#list.el);
    this.#listen();
    this.changed();
  }

  // ---------------------------------------------------------------- drawing

  changed(): void {
    if (this.#listeners.signal.aborted) return;
    const active = this.host.contains(document.activeElement) ? document.activeElement : null;
    const holder = active?.closest('[data-ft]');
    const at = this.#boxes().findIndex((box) => holder?.contains(box));
    const { tree } = this.#popup.draft;
    if (tree) this.#drawTree(tree);
    else this.#drawNote();
    const isLost = active !== null && !this.host.contains(document.activeElement);
    if (tree && isLost && at >= 0)
      this.#boxes()
        .at(Math.min(at, this.#boxes().length - 1))
        ?.focus();
    else if (isLost) this.focus();
    else if (this.#isFocusOwed && document.activeElement === this.#owedAt) this.focus();
    this.#mark();
  }

  #drawTree(tree: Level): void {
    if (this.#field !== null) {
      const field = this.#field;
      this.#field = null;
      this.#onRow();
      this.#addField(tree, field);
      return; // the draft has told of its change
    }
    if (tree === this.#drawn) return;
    this.#drawn = tree;
    this.#note = null;
    const top = tree.nodes.length > 0 ? tree : { ...tree, nodes: [newRow()] };
    if (this.#top) this.#top.draw(top);
    else this.#top = new LevelView(this, null, top);
    if (this.#body.firstChild !== this.#top.el) this.#body.replaceChildren(this.#top.el);
  }

  #drawNote(): void {
    const { answer } = this.#popup.draft;
    const note = !answer ? texts.reading : answer.error ? texts.hasError : texts.tooLong;
    if (note === this.#note) return;
    this.#note = note;
    this.#top = null;
    this.#drawn = null;
    this.#wrong = null;
    this.#list.close();
    const toCode = h('button.btn', { type: 'button', onclick: () => this.#popup.showCode() }, texts.goToCode);
    this.#body.replaceChildren(h('div.ft-note', {}, h('p', {}, note), answer ? toCode : null));
  }

  #boxes(): Box[] {
    return [...this.#body.querySelectorAll<Box>('[data-part]')];
  }

  focus(): void {
    const first = this.#first;
    this.#first = null;
    const target = this.#boxes()[0] ?? this.#body.querySelector('button');
    this.#isFocusOwed = !target;
    this.#owedAt = document.activeElement;
    if (first && this.#viewOf(first)) this.focusOn(first, 'value');
    else target?.focus();
  }

  #viewOf(node: Node): BoxView | undefined {
    return this.#top?.rows().find((view) => view.node === node);
  }

  focusOn(node: Node, part: Part): void {
    this.#viewOf(node)?.focus(part);
  }

  // ---------------------------------------------------------------- editing

  put(view: View, node: Node | null, part?: Part): void {
    let from = view;
    let now = node;
    for (let up = view.parent; up; up = up.parent) {
      const nodes: Node[] = [];
      for (const child of up.views) {
        if (child !== from) nodes.push(child.node);
        else if (now) nodes.push(now);
      }
      now = nodes.length > 0 || !up.parent ? { ...up.node, nodes } : null;
      from = up;
    }
    void this.#popup.draft.setTree(now as Level, part ? `${view.id} ${part}` : null);
    this.changed();
  }

  /** A row for a field that was clicked. An `or` or a `not` at the top becomes a level of its own. */
  #addField(tree: Level, field: string): void {
    const isOwn = tree.not || (tree.join === 'or' && tree.nodes.length > 1);
    // A row of this field that waits for its value is the one that the click asks for.
    const waits = (node: Node): node is Row =>
      'field' in node && node.field === field && hasRight(node.op) && node.right.length === 0;
    const row = (isOwn ? undefined : tree.nodes.find(waits)) ?? newRow(field);
    this.#first = row;
    const before = isOwn ? [tree] : tree.nodes.filter((node) => !isBlank(node) && node !== row);
    void this.#popup.draft.setTree({ not: false, join: 'and', nodes: [...before, row] });
    this.changed();
  }

  /** The types that the sample has seen: `contains` asks for those of the items of a list. */
  typesOf({ field, op }: Pick<Row, 'field' | 'op'>): ValueType[] {
    const profile = this.#popup.session.fields.profile;
    if (!profile) return [];
    if (this.#fields?.of !== profile) {
      this.#fields = { of: profile, byPath: new Map(profile.fields.map((one) => [one.path, one])) };
    }
    const { byPath } = this.#fields;
    const path = field.replaceAll('[*]', '[]');
    const types = typesOf(byPath.get(path));
    const isList = types.includes('array') && types.every((type) => type === 'array' || type === 'null');
    return op === 'contains' && isList ? typesOf(byPath.get(`${path}[]`)) : types;
  }

  // ----------------------------------------------------- the lists of the boxes

  offer(view: RowView, box: Box, isAll: boolean): void {
    void this.#offer(view, box, isAll);
  }

  async #offer(view: RowView, box: Box, isAll: boolean): Promise<void> {
    const part = box.dataset.part as Part;
    const text = box.value;
    const made =
      part === 'field'
        ? await this.#fieldEntries(view, box, isAll ? '' : text)
        : part === 'op'
          ? await this.#comparisons(view)
          : await this.#valueEntries(view, isAll ? '' : text);
    // The box has gone on meanwhile, or a newer list was asked for.
    if (!made || document.activeElement !== box || box.value !== text) return;
    const [only] = made.entries;
    const isThere = !isAll && made.entries.length === 1 && only?.label === text;
    this.#list.show(box, isThere ? { entries: [] } : made);
  }

  async #ask(text: string, cursor = text.length): Promise<readonly Completion[] | null> {
    return (await this.#popup.session.complete(text, cursor))?.completions ?? null;
  }

  async #fieldEntries(view: RowView, box: Box, text: string): Promise<Offers | null> {
    const isTyped = text !== '' && 'selectionStart' in box;
    const cursor = isTyped ? (box.selectionStart ?? text.length) : text.length;
    const offers = await this.#ask(text, cursor);
    const entries = offers
      ?.filter(({ kind, insert }) => isOperand(kind) && !OVER_ITEMS.test(insert))
      .map((offer) => ({
        ...entryOf(offer),
        take: () => {
          const field = closed(replaced(text, offer), offer);
          view.take({ ...view.node, field }, 'field');
          const next = view.box('field');
          if (!next || offer.kind !== 'function') return;
          this.offer(view, next, false); // a function asks for its field
        },
      }));
    return entries ? { entries } : null;
  }

  async #comparisons(view: RowView): Promise<Offers | null> {
    const { node } = view;
    const named = await this.#ask(`${node.field || ANY_FIELD} `);
    if (!named) return null;
    const isOperator = ({ kind }: Completion) => kind === 'operator';
    // What cannot be read as a field says nothing of its type.
    const offers = named.some(isOperator) ? named : await this.#ask(`${ANY_FIELD} `);
    if (!offers) return null;
    const found = comparisonsOf(offers.filter(isOperator));
    const now = wordOf(node);
    if (!found.some((one) => wordOf(one) === now)) found.push({ op: node.op, not: node.not, detail: '' });
    const entries = found.map(({ op, not, detail }) => ({
      ...{ label: wordOf({ op, not }), detail },
      take: () => view.take(withComparison(view.node, { op, not }, this.typesOf({ ...view.node, op })), 'op'),
    }));
    return { entries, at: entries.findIndex(({ label }) => label === now), width: COMPARISONS_WIDTH };
  }

  async #valueEntries(view: RowView, text: string): Promise<Offers | null> {
    const { node } = view;
    const { op, rightIs } = node;
    const base = `${node.field || ANY_FIELD} ${op} ${isOfList(op) ? '[' : ''}`;
    if (rightIs === 'field') {
      const asked = base + text;
      const offers = await this.#ask(asked);
      const fields = offers?.filter(({ kind }) => isOperand(kind));
      const entries = fields?.map((offer) => ({
        ...entryOf(offer),
        take: () => this.#takeField(view, closed(replaced(asked, offer).slice(base.length), offer)),
      }));
      return entries ? { entries } : null;
    }
    const seen = this.typesOf(node);
    // Of a list only its last item is still being typed.
    const typed = rightOf(node, text, seen);
    const last = isOfList(op) ? (/,\s*$/.test(text) ? undefined : typed.at(-1)) : undefined;
    const needle = isOfList(op) ? (last ? plainOf(last) : '') : text.trim();
    /** The items beside the one that is being typed. */
    const keptOf = ({ right }: Row) => (last ? right.slice(0, -1) : right);
    const has = new Set(isOfList(op) ? keptOf(node).map(plainOf) : []);
    const offers = await this.#ask(base);
    const entries = offers
      ?.filter(({ kind }) => kind !== 'function' && kind !== 'operator')
      .filter(({ kind, label }) => startsWith(kind, label, needle))
      .flatMap((offer): Entry[] => {
        if (isOperand(offer.kind)) {
          const take = () => this.#takeField(view, offer.insert.trim());
          return isOfList(op) ? [] : [{ ...entryOf(offer), take }];
        }
        const value = filterValueOf(offer, node, seen);
        if (!value || has.has(plainOf(value))) return [];
        const take = () => {
          const { isEmptyList: _, ...row } = view.node;
          view.take({ ...row, right: isOfList(op) ? [...keptOf(view.node), value] : [value] }, 'value');
        };
        return [{ ...entryOf(offer), label: plainOf(value), take }];
      });
    return entries ? { entries } : null;
  }

  #takeField(view: RowView, text: string): void {
    view.take({ ...view.node, right: [{ is: 'field', text }], rightIs: 'field' }, 'value');
  }

  // --------------------------------------------------------- pointer and keys

  #listen(): void {
    const { signal } = this.#listeners;
    const listen = (type: string, run: (event: Event) => void, options = {}) =>
      this.#body.addEventListener(type, run, { signal, ...options });
    /** The box of an event, and its row. */
    const boxOf = ({ target }: Event): { box: Box; view: BoxView } | null => {
      const box = (target as Element).closest<Box>('[data-part]');
      const view = this.#top?.rows().find(({ el }) => el.contains(box));
      return box && view ? { box, view } : null;
    };
    listen('input', (event) => {
      const at = boxOf(event);
      if (at?.view instanceof CodeView) at.view.typed(at.box.value);
      if (!(at?.view instanceof RowView)) return;
      this.#list.close(); // it was made for the text of before
      at.view.typed(at.box.dataset.part as Part, at.box.value);
      this.offer(at.view, at.box, false);
    });
    listen(
      'click',
      ({ target }) => {
        // Not every browser gives a pressed button the focus.
        (target as Element).closest<HTMLElement>('button')?.focus();
      },
      { capture: true },
    );
    listen('click', (event) => {
      const at = boxOf(event);
      if (!(at?.view instanceof RowView)) return;
      const isOpen = this.#list.isOpenFor(at.box);
      if (!isOpen) this.offer(at.view, at.box, true);
      else if (at.box.dataset.part === 'op') this.#list.close();
    });
    listen('keydown', (event) => {
      const at = boxOf(event);
      if (at) this.#key(event as KeyboardEvent, at.box, at.view);
    });
    listen('focusout', () => {
      this.#list.close();
      // Who leaves a box is not waited for. Not at once: the box can be going away just now.
      queueMicrotask(() => this.#mark());
    });
    // Scrolling does not bubble. The list goes with its box.
    const follow = ({ target }: Event) => {
      if (target !== this.#list.el) this.#list.place();
    };
    document.addEventListener('scroll', follow, { capture: true, passive: true, signal });
  }

  #key(event: KeyboardEvent, box: Box, view: BoxView): void {
    if (event.isComposing) return;
    const at = this.#boxes().indexOf(box);
    const hasTaken = this.#list.isOpenFor(box) && this.#list.key(event);
    if (hasTaken) {
      if (event.key === 'Tab') this.#boxes()[at + 1]?.focus();
      return;
    }
    if (event.shiftKey || event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.key === 'ArrowDown' && view instanceof RowView) {
      event.preventDefault();
      this.offer(view, box, true);
    } else if (event.key === 'Enter' && box.dataset.part !== 'op') {
      event.preventDefault();
      void this.#popup.apply();
    }
  }

  // --------------------------------------------------------- what is wrong

  /** Marks the box that is wrong. One that is still being typed gets some time. */
  #mark(): void {
    const { draft } = this.#popup;
    // The mark of before stays until the answer.
    if (draft.state.is === 'asking' || !draft.answer) return;
    clearTimeout(this.#timer);
    const { wrong } = draft;
    const view = wrong?.box && this.#viewOf(wrong.box.node);
    const place = view ? { view, part: partOf(view, wrong.box.part) } : null;
    const before = this.#wrong;
    if (before && (before.view !== place?.view || before.part !== place.part)) {
      before.view.mark(null);
      this.#wrong = null;
    }
    if (!place || !wrong) return;
    const show = () => {
      this.#wrong = place;
      place.view.mark(place.part, told(cut(escaped(wrong.message), SHOWN)));
    };
    const isTyped = document.activeElement === place.view.box(place.part);
    if (this.#wrong || !isTyped) show();
    else this.#timer = setTimeout(show, PATIENCE);
  }

  close(): void {
    clearTimeout(this.#timer);
    this.#listeners.abort();
    this.#list.close();
  }
}

/** The box of a drawing that shows this part of its node. */
const partOf = ({ shape }: BoxView, part: 'field' | 'right' | 'code'): Part =>
  shape === 'code' ? 'code' : part === 'right' ? 'value' : part;

const isOperand = (kind: CompletionKind): boolean =>
  kind === 'field' || kind === 'record' || kind === 'function';

const entryOf = ({ kind, label, detail }: Completion) => ({ badge: BADGES[kind], label, detail });

const replaced = (text: string, { from, to, insert }: Completion): string =>
  text.slice(0, from) + insert.trimEnd() + text.slice(to);

/** A field that was chosen inside of a function ends it. */
function closed(text: string, { kind }: Completion): string {
  // A name in quotes can have parentheses of its own.
  const isOpen = /^[a-z]+\([^()]*$/i.test(text.replace(QUOTED, ''));
  return isOpen && kind !== 'function' ? `${text})` : text;
}

/** Whether an entry goes on with what was typed: a field by one of its names, a value anywhere. */
function startsWith(kind: CompletionKind, label: string, typed: string): boolean {
  const [text, needle] = [label.toLowerCase(), typed.toLowerCase()];
  if (!isOperand(kind)) return text.includes(needle);
  return text.startsWith(needle) || text.split('.').some((name) => name.startsWith(needle));
}

/** A value of a list as the filter has it. */
function filterValueOf(
  { kind, insert }: Completion,
  row: Row,
  seen: readonly ValueType[],
): FilterValue | undefined {
  if (kind === 'type') return { is: 'kind', text: insert };
  if (insert.startsWith('"')) return { is: 'text', text: insert, plain: JSON.parse(insert) as string };
  return rightOf(row, insert, seen)[0];
}

interface Comparison extends Pick<Row, 'op' | 'not'> {
  readonly detail: string;
}

/** The comparisons for a field, from what may stand behind it in Code. */
function comparisonsOf(offers: readonly Completion[]): Comparison[] {
  const has = new Set(offers.map(({ label }) => label));
  const found = offers.flatMap(({ label: op, detail }): Comparison[] => {
    // not a text: the language of filters
    if (op === '== null') return []; // a value, and no comparison
    const own = { op, not: false, detail };
    if (op === 'contains') {
      const others: Comparison[] = [{ op, not: true, detail: '' }];
      // It is for texts alone, and `contains` is for lists too.
      if (has.has('startswith')) others.push({ op: 'icontains', not: false, detail: syntax.wordIcontains });
      return [own, ...others];
    }
    // not a text: the language of filters
    if (op === 'in') return [own, { op: 'not in', not: false, detail: syntax.wordNoneOf }];
    // not a text: the language of filters
    if (op === 'is') return [own, { op: 'is not', not: false, detail: syntax.wordHasOtherType }];
    return [own];
  });
  return [
    ...found,
    { op: 'exists', not: false, detail: syntax.wordExists },
    { op: 'missing', not: false, detail: syntax.wordMissing },
  ];
}

/** `field`: a new row for it, with the focus in its value. `onRow` is called when it is there. */
export function filterTree(
  popup: TreePopup,
  options: { field?: string; onRow?: () => void } = {},
): FilterTree {
  return new Tree(popup, options);
}
