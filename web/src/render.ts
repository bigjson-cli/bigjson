// Display line -> element. Whatever comes from a file is put in as text nodes only.
//
// `data-act` marks what does something when it is clicked: see `dataview.ts`.
// `data-path` marks the values of a record with their path, for the row actions.
import { icon } from './dom.ts';
import { h, say } from './doors.ts';
import { keyOf } from './folds.ts';
import { formatBytes, formatCount } from './format.ts';
import { pathOf, ROOT, type Token, type TokenKind, tokensOf } from './jsontext.ts';
import { type Action, closedTokens, isFirstLine, isNewRecord, type Line, stateOf } from './lines.ts';
import type { LineOfMarks, Marks } from './marks.ts';
import type { RecordState, ViewRecord } from './protocol/index.ts';
import { data, type Text } from './text.ts';
import * as editing from './texts/editing.ts';
import * as records from './texts/records.ts';
import * as sidebar from './texts/sidebar.ts';

/** Guides further to the right than this are outside every view. */
const MOST_GUIDES = 100;

// The signs of JSON around the values, which are data.
const COLON = data(': '); // not a text: a sign of JSON
const COMMA = data(','); // not a text: a sign of JSON
const BRACKETS = {
  list: { open: data('['), close: data(']'), folded: data('[…]') }, // not a text: signs of JSON
  object: { open: data('{'), close: data('}'), folded: data('{…}') }, // not a text: signs of JSON
};

/** Puts the text of a value into its element. */
type Put = (element: HTMLElement, text: string, after?: string) => HTMLElement;

/**
 * @param record  the record of the line; `null` if it is not there
 * @param marks   those of the filter, inside values and in the text of broken records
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
  row.append(gutter(line, record, isFirst), code(line, wrap, putter(marks)));
  if (line.reason !== undefined && line.kind === 'raw') row.append(h('span.why', {}, line.reason));
  if (isFirst && record?.kept) {
    row.append(h('span.stray', { title: editing.staysListed }, editing.noLongerMatches));
  }
  return row;
}

function putter(marks: Marks | null): Put {
  const places: LineOfMarks | undefined = marks?.newLine();
  return (element, text, after = '') => {
    if (marks && places) marks.put(element, text, places, after);
    else say(element, data(text + after));
    return element;
  };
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
  if (!line.foldable) return h('i.fold.none');
  // A stub is not there yet, so its arrow does what the stub does.
  const act: Action = line.kind === 'stub' || line.kind === 'lazy' ? (line.action ?? 'fold') : 'fold';
  const element = h('i.fold', { 'data-act': act }, icon('chevron'));
  element.classList.toggle('open', line.isOpen);
  return element;
}

function code(line: Line, wrap: boolean, put: Put): HTMLElement {
  const element = h('div.code');
  element.style.setProperty('--d', String(line.depth));
  for (let level = 0; level < Math.min(line.depth, MOST_GUIDES); level++) {
    const guide = h('i.guide');
    guide.style.left = `${level * 2}ch`;
    element.append(guide);
  }
  if (line.at !== ROOT && line.foldable) element.append(arrow(line));
  if (line.name !== undefined) element.append(h('span.k', {}, data(line.name)), h('span.p', {}, COLON));
  element.append(...content(line, wrap, put));
  if (line.comma && line.kind !== 'open') element.append(h('span.p', {}, COMMA));
  element.append(...remarks(line));
  return element;
}

const note = (text: Text) => h('span.note', {}, text);
const button = (act: Action, text: Text) =>
  h('button.link', { type: 'button', 'data-act': act, tabindex: -1 }, text);

function content(line: Line, wrap: boolean, put: Put): HTMLElement[] {
  const { kind, text, isList, isCut } = line;
  const brackets = isList ? BRACKETS.list : BRACKETS.object;
  switch (kind) {
    case 'compact':
      return closedTokens(text, isCut, wrap).map((token) => closedToken(token, put));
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
      return [...tokensOf(text, isCut)].map((token) => valueToken(line, token, put));
    case 'raw':
      return [put(h('span.raw'), text, isCut ? '…' : '')];
    case 'waiting':
      return [line.reason === undefined ? note(records.reading) : h('span.fault', {}, line.reason)];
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

/** Texts, numbers and words. Brackets and names have no marks. */
const isMarked = (kind: TokenKind) => ['string', 'number', 'bool', 'null'].includes(kind);

function closedToken(token: Token, put: Put): HTMLElement {
  const element = isMarked(token.kind) ? put(h('span'), token.text) : h('span', {}, data(token.text));
  element.className = CLASSES[token.kind] ?? 'p';
  if (token.kind === 'comma' || token.kind === 'colon') element.classList.add('gap');
  if (isPartOfValue(token)) element.dataset.path = keyOf(pathOf(token.at));
  return element;
}

function valueToken(line: Line, token: Token, put: Put): HTMLElement {
  // The tokens were read from the text of the value alone, so their place is not that of the line.
  const element = put(h('span', { 'data-path': keyOf(line.path) }), token.text, token.isCut ? '…' : '');
  element.className = CLASSES[token.kind] ?? 'p';
  return element;
}
