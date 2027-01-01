// Display line -> element. Whatever comes from a file is put in as text nodes only.
//
// `data-act` marks what does something when it is clicked: see `dataview.ts`.
// `data-path` marks the values of a record with their path, for the row actions.
//
// A closed row that is cut before the first thing that the search has found in it shows that at
// its right. Whether it is cut there is known at once when the letters are not drawn at all;
// otherwise `showFound` measures it after the frame.
import { h, icon, say } from './dom.ts';
import { keyOf } from './folds.ts';
import { formatBytes, formatCount } from './format.ts';
import { around, foundAt } from './found.ts';
import { type At, pathOf, ROOT, type Token, type TokenKind, tokensOf } from './jsontext.ts';
import {
  type Action,
  arrowAction,
  closedTokens,
  isFirstLine,
  isNewRecord,
  type Line,
  MOST_GUIDES,
  stateOf,
} from './lines.ts';
import { clip, type LineOfMarks, type Marks, type Range, type Search } from './marks.ts';
import { pathText } from './paths.ts';
import type { RecordState, ViewRecord } from './protocol/index.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as editing from './texts/editing.ts';
import * as records from './texts/records.ts';
import * as sidebar from './texts/sidebar.ts';
import * as viewBar from './texts/view_bar.ts';

// The signs of JSON around the values, which are data.
const COLON = data(': '); // not a text: a sign of JSON
const COMMA = data(','); // not a text: a sign of JSON
const BRACKETS = {
  list: { open: data('['), close: data(']'), folded: data('[…]') }, // not a text: signs of JSON
  object: { open: data('{'), close: data('}'), folded: data('{…}') }, // not a text: signs of JSON
};

/** A closed row, with what the search has found in its text. */
interface Closed {
  readonly text: string;
  readonly found: readonly Range[];
  readonly search: Search;
}

/** The first place that was found, as far as it is drawn. */
interface First {
  readonly element: HTMLElement;
  readonly place: Range;
  /** It is in the key of the member. */
  readonly isKey?: boolean;
}

/** Puts texts of the record into their elements, with their marks. */
class Ink {
  readonly #marks: Marks | null;
  readonly #line: LineOfMarks | undefined;
  readonly #closed: Closed | null;
  /** How far the text of the closed row is drawn, and the place that is next. */
  #at = 0;
  #next = 0;
  /** The name of the record, in an object. */
  readonly #key: string | undefined;
  first: First | null = null;

  constructor(marks: Marks | null, closed: Closed | null, key: string | undefined) {
    this.#marks = marks;
    this.#key = key;
    this.#line = marks?.newLine();
    this.#closed = closed;
  }

  /** @param at  the place of the value: the search can be about one field */
  value(element: HTMLElement, text: string, at: At, after = ''): HTMLElement {
    const found = this.#foundIn(element, text, at, false);
    if (this.#marks && this.#line) this.#marks.put(element, text, this.#line, after, found);
    else say(element, data(text + after));
    return element;
  }

  /** A name or a sign. Of these only the search is marked. */
  name(element: HTMLElement, text: string, at: At): HTMLElement {
    const found = this.#foundIn(element, text, at, true);
    if (this.#marks && this.#line) this.#marks.putName(element, text, this.#line, found);
    else say(element, data(text));
    return element;
  }

  /** The key of a member. It stands before the text of the closed row, and the search looks there first. */
  key(element: HTMLElement, text: string): HTMLElement {
    // A field is inside the value, also when it is that of this key alone.
    const found = this.#marks?.field ? [] : this.#marks?.search?.placesInKey(text);
    if (this.#marks && this.#line) this.#marks.putName(element, text, this.#line, found);
    else say(element, data(text));
    const [place] = found ?? [];
    if (place) this.first = { element, place, isKey: true };
    return element;
  }

  /** The blanks between the parts of a closed row are not drawn. */
  skipBlanks(): void {
    const { text } = this.#closed ?? {};
    if (text === undefined) return;
    BLANKS.lastIndex = this.#at;
    if (BLANKS.test(text)) this.#at = BLANKS.lastIndex;
  }

  /** `undefined`: nobody has looked yet. */
  #foundIn(element: HTMLElement, text: string, at: At, isName: boolean): Range[] | undefined {
    if (!this.#closed) return this.#marks?.field?.has(at, isName, this.#key) === false ? [] : undefined;
    const { found } = this.#closed;
    const from = this.#at;
    this.#at += text.length;
    while ((found[this.#next]?.end ?? this.#at) <= from) this.#next += 1;
    const inside = clip(found, from, this.#at, this.#next);
    const [place] = inside;
    if (place) this.first ??= { element, place };
    return inside;
  }
}

const BLANKS = /[ \t\r\n]+/y;

/**
 * @param record  the record of the line; `null` if it is not there
 * @param marks   those of the filter, inside values and in the text of broken records, and those of
 *                the search, in names too
 */
export function renderLine(
  line: Line,
  record: ViewRecord | null,
  wrap: boolean,
  marks: Marks | null = null,
): HTMLElement {
  const isFirst = isFirstLine(line);
  const row = h('div', { role: 'listitem' });
  row.className = `row k-${line.kind}`;
  if (record?.state === 'deleted' && line.kind !== 'syntax-error') row.classList.add('deleted');
  const closed = isFirst && record ? closedOf(line, record, marks) : null;
  const ink = new Ink(marks, closed, record?.key);
  // Without Wrap the text is cut at the edge of the view. What can be done about it, and how much is
  // missing, has a place of its own behind it, or nobody would see it.
  const isApart = !wrap && (line.action === 'more' || line.action === 'copy' || line.rest > 0);
  row.append(gutter(line, record, isFirst), code(line, wrap, ink, isApart));
  if (isApart) row.append(h('div.behind', {}, ...remarks(line)));
  if (line.reason !== undefined && line.kind === 'raw') row.append(h('span.why', {}, line.reason));
  if (isFirst && record?.kept) {
    row.append(h('span.stray', { title: editing.staysListed }, editing.noLongerMatches));
  }
  const { first } = ink;
  if (closed && (first || closed.found.length > 0)) {
    const note = () =>
      first?.isKey ? keyNote(line.name ?? '', first.place) : foundNote(closed, line.kind === 'raw');
    if (!first) row.children[1]?.after(note());
    else if (!wrap) unsure.set(row, { ...first, note, shown: null, seenAt: '' });
  }
  return row;
}

// ------------------------------------------------------- what the search has found

/** `null`: nothing is searched for, or the record is open. */
function closedOf(line: Line, record: ViewRecord, marks: Marks | null): Closed | null {
  const { kind, isOpen } = line;
  if (!marks?.search || isOpen || !['compact', 'lazy', 'value', 'raw'].includes(kind)) return null;
  let { text } = line;
  // The line of a list to go into has no text, and that of a long text only its start.
  if (kind === 'lazy' || kind === 'value') {
    text = record.text.trim();
    if (line.text.length > text.length) return null; // it was asked for in full, and can be very long
  }
  // What is broken has no fields.
  const found = kind === 'raw' && marks.field ? [] : marks.foundIn(text, record.key);
  return { text, found, search: marks.search };
}

/** So much of the path and of a long mark is seen in any case. The letters of the font differ in width. */
const MARK_LETTERS = 8;
const SPARE_LETTERS = 2;
const START = { start: 0, end: 0 };

/** The first place that was found: its path, and the value around it. */
function foundNote({ text, found, search }: Closed, isBroken: boolean): HTMLElement {
  const { path, value, place } = foundAt(text, found[0] as Range, isBroken);
  const name = path.length > 0 ? pathText(path) : '';
  // Of a name that was found, the end of the path shows.
  const part = value === null ? partAround(name, search.placesIn(name).at(-1)) : partAround(value, place);
  const said = part.textContent;
  if (value === null) return foundRow(viewBar.foundName(said), part);
  if (name === '') return foundRow(viewBar.foundNear(said), part);
  const start = data(around(name, START).behind);
  return foundRow(viewBar.foundAt(start, said), h('span.path', {}, start), h('span', {}, COLON), part);
}

/** The key of a member that is so long that the row is cut before what was found in it. */
function keyNote(name: string, { start, end }: Range): HTMLElement {
  const part = partAround(name.slice(1, -1), { start: start - 1, end: end - 1 }); // without its quotes
  return foundRow(viewBar.foundName(part.textContent), part);
}

const foundRow = (label: Text, ...parts: HTMLElement[]) =>
  h('span.why.found-at', { role: 'img', 'aria-label': label }, ...parts);

function partAround(text: string, place: Range | null = START): HTMLElement {
  const { before, marked, behind } = around(text, place ?? START);
  const mark = marked === '' ? null : h('mark', {}, data(marked));
  const part = h('span.part', {}, data(before), mark, data(behind));
  const letters = before.length + Math.min(marked.length, MARK_LETTERS) + SPARE_LETTERS;
  part.style.setProperty('--letters', String(Math.min(letters, part.textContent.length)));
  return part;
}

/** A closed row in which the first place is drawn, but may be cut away by the edge of the view. */
interface Unsure extends First {
  readonly note: () => HTMLElement;
  /** What stands at its right now. */
  shown: HTMLElement | null;
  /** The size of the view in which that was found out. */
  seenAt: string;
}

const unsure = new WeakMap<Element, Unsure>();

/** So much of the end of a row fades away: `mask-image` in data.css. Others end with `…`. */
const FADE = 56;
const ELLIPSIS = 10;
/** So much of a place has to be seen, in pixels. */
const SEEN = 56;

/**
 * Shows at the right of each closed row what was found first, if the row is cut before it. To be
 * called when rows were drawn. Everything is measured before anything is changed, and only once.
 */
export function showFound(host: ParentNode): void {
  const rows: [HTMLElement, Unsure][] = [];
  for (const row of host.querySelectorAll<HTMLElement>('.row')) {
    const known = unsure.get(row);
    if (known) rows.push([row, known]);
  }
  const [first] = rows;
  if (!first) return;
  const gutter = first[0].firstElementChild as HTMLElement;
  const width = first[0].clientWidth;
  const size = `${width} ${gutter.offsetWidth}`;
  if (width === 0) return; // it is hidden
  const wrong: [HTMLElement, Unsure][] = [];
  for (const [row, known] of rows) {
    if (known.seenAt === size) continue;
    known.seenAt = size;
    if (isCutBefore(row, known) !== (known.shown !== null)) wrong.push([row, known]);
  }
  for (const [row, known] of wrong) {
    if (known.shown) known.shown.remove();
    known.shown = known.shown ? null : known.note();
    if (known.shown) row.children[1]?.after(known.shown);
  }
}

function isCutBefore(row: HTMLElement, { element, place, shown }: Unsure): boolean {
  const range = document.createRange();
  range.setStart(...letterAt(element, place.start));
  range.setEnd(...letterAt(element, place.end));
  const { left, width } = range.getBoundingClientRect();
  // What stands at the right has taken its room from the code.
  const { right } = (shown ?? (row.children[1] as Element)).getBoundingClientRect();
  const end = right - (row.classList.contains('k-compact') ? FADE : ELLIPSIS);
  return left + Math.min(width, SEEN) > end;
}

/** A letter of an element in the text nodes around and in its marks. */
function letterAt(element: HTMLElement, at: number): [Node, number] {
  let left = at;
  let last: Node = element;
  for (const child of element.childNodes) {
    last = child.firstChild ?? child;
    const size = last.textContent?.length ?? 0;
    if (left <= size) return [last, left];
    left -= size;
  }
  return [last, last === element ? 0 : (last.textContent?.length ?? 0)];
}

/** The number as it is shown in the gutter. */
export function numberText({ number, estimate }: ViewRecord): string {
  if (number !== null) return formatCount(number);
  return estimate === undefined ? '' : `≈${formatCount(estimate)}`;
}

function gutter(line: Line, record: ViewRecord | null, isFirst: boolean): HTMLElement {
  let number: string = '';
  if (isFirst && record) number = isNewRecord(record) ? editing.newNumber : numberText(record);
  return h('div.gut', {}, bar(line, record), h('span.num', {}, data(number)), isFirst ? arrow(line) : null);
}

const BARS: Record<RecordState, Text> = {
  edited: editing.barChanged,
  inserted: editing.barNew,
  deleted: editing.barDeleted,
};

/** Its colour alone would tell nothing to those who cannot see it. */
function bar(line: Line, record: ViewRecord | null): HTMLElement | null {
  const state = stateOf(line, record);
  return state && h(`i.bar.${state}`, { role: 'img', 'aria-label': BARS[state] });
}

function arrow(line: Line): HTMLElement {
  const act = arrowAction(line);
  if (!act) return h('i.fold.none');
  const element = h('i.fold', { 'data-act': act }, icon('chevron'));
  element.classList.toggle('open', line.isOpen);
  return element;
}

/** @param isApart  what stands after the value is not in it: it has a place of its own in the row */
function code(line: Line, wrap: boolean, ink: Ink, isApart: boolean): HTMLElement {
  const element = h('div.code');
  element.style.setProperty('--d', String(line.depth));
  for (let level = 0; level < Math.min(line.depth, MOST_GUIDES); level++) {
    const guide = h('i.guide');
    guide.style.left = `${level * 2}ch`;
    element.append(guide);
  }
  if (line.at !== ROOT && line.foldable) element.append(arrow(line));
  if (line.name !== undefined) {
    const name = h('span.k');
    if (line.at === ROOT) ink.key(name, line.name);
    else ink.name(name, line.name, line.at);
    element.append(name, h('span.p', {}, COLON));
  }
  element.append(...content(line, wrap, ink));
  if (line.comma && line.kind !== 'open') element.append(h('span.p', {}, COMMA));
  if (!isApart) element.append(...remarks(line));
  return element;
}

const note = (text: Text) => h('span.note', {}, text);
const button = (act: Action, text: Text) =>
  h('button.link', { type: 'button', 'data-act': act, tabindex: -1 }, text);

function content(line: Line, wrap: boolean, ink: Ink): HTMLElement[] {
  const { kind, text, isList, isCut } = line;
  const brackets = isList ? BRACKETS.list : BRACKETS.object;
  switch (kind) {
    case 'compact':
      return closedTokens(text, isCut, wrap).map((token) => closedToken(token, ink));
    case 'open':
      return [h('span.p', {}, brackets.open)];
    case 'close':
      return [h('span.p', {}, brackets.close)];
    case 'folded':
    case 'lazy':
    case 'stub': {
      const act = kind === 'folded' ? 'fold' : line.action;
      return [h('span.p.stub', { 'data-act': act }, text ? data(text) : brackets.folded)];
    }
    case 'value':
      return [...tokensOf(text, isCut)].map((token) => valueToken(line, token, ink));
    case 'raw':
      return [ink.value(h('span.raw'), text, line.at, isCut ? '…' : '')];
    case 'waiting':
      if (line.reason === undefined) return [note(records.reading)];
      return [
        h('span.fault', {}, line.reason),
        ...(line.action === 'again' ? [button('again', common.tryAgain)] : []),
      ];
    case 'more':
      return [button('zoom', records.zoomToSeeAll)];
    case 'syntax-error':
      return [h('span.fault', {}, line.reason ?? data(''))]; // not a text: nothing
    // Drawn by the data view, which has the editor.
    case 'editor':
    case 'gone':
      return [];
  }
}

/** What stands after the value. */
function remarks(line: Line): HTMLElement[] {
  const { kind, size, bytes, isList, action, rest } = line;
  if (kind === 'syntax-error') {
    const context = h('span.raw.context', {}, data(line.text));
    return action === 'reopen' ? [button('reopen', sidebar.reopenJsonl), context] : [context];
  }
  if (action === 'more') return [note(records.moreBytes(rest)), button('more', records.showMore)];
  if (rest > 0) return [note(records.moreBytes(rest))]; // the rest is on its way
  let fact: Text | null = null;
  if (size !== null) fact = isList ? records.itemCount(size) : records.keyCount(size);
  if (bytes !== null) {
    fact = fact === null ? data(formatBytes(bytes)) : records.countAndSize(fact, bytes);
  }
  const elements = fact === null ? [] : [note(fact)];
  return action === 'copy' ? [...elements, button('copy', records.copyValue)] : elements;
}

/** The colours of the tokens. Everything else is punctuation. */
const CLASSES: Partial<Record<TokenKind, string>> = {
  name: 'k',
  string: 's',
  number: 'n',
  bool: 'b',
  null: 'z',
};

const isPartOfValue = ({ kind }: Token) => !['name', 'comma', 'colon', 'other'].includes(kind);

/** Texts, numbers and words. Brackets and names have no marks of the filter. */
const isMarked = (kind: TokenKind) => ['string', 'number', 'bool', 'null'].includes(kind);

/** What `closedTokens` puts in place of the rest. It is no text of the record. */
const REST = '…';

function closedToken(token: Token, ink: Ink): HTMLElement {
  let element = h('span');
  ink.skipBlanks();
  if (token.kind === 'other' && token.text === REST) element = h('span', {}, data(REST));
  else if (isMarked(token.kind)) ink.value(element, token.text, token.at);
  else ink.name(element, token.text, token.at);
  element.className = CLASSES[token.kind] ?? 'p';
  if (token.kind === 'comma' || token.kind === 'colon') element.classList.add('gap');
  if (isPartOfValue(token)) element.dataset.path = keyOf(pathOf(token.at));
  return element;
}

/** Every part of a closed record with a path, in the order of the line. */
export const partsOf = (row: Element) => [...row.querySelectorAll<HTMLElement>('[data-path]')];

/** Which of the values with its path a part of a closed record is: their order is that of the text. */
export function nthOf(part: HTMLElement): number {
  const row = part.closest('.row');
  if (!row) return 1;
  // A list or an object has a part for each of its brackets.
  const isStart = ({ dataset, textContent }: HTMLElement) =>
    dataset.path === part.dataset.path && !['}', ']'].includes(textContent ?? '');
  const parts = partsOf(row);
  return Math.max(1, parts.slice(0, parts.indexOf(part) + 1).filter(isStart).length);
}

function valueToken(line: Line, token: Token, ink: Ink): HTMLElement {
  // The tokens were read from the text of the value alone, so their place is not that of the line.
  const element = ink.value(
    h('span', { 'data-path': keyOf(line.path) }),
    token.text,
    line.at,
    token.isCut ? '…' : '',
  );
  element.className = CLASSES[token.kind] ?? 'p';
  return element;
}
