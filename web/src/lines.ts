// The line model: a record -> the display lines it takes with the current folding.
// No DOM. A closed record is one line; an open one has one member per line, each
// text as it is in the file.
import type { LineKind, LineRef } from './files.ts';
import { type FoldState, keyOf } from './folds.ts';
import { type At, pathOf, ROOT, type Token, tokensOf } from './jsontext.ts';
import { UI_ONE_LINE_CHARS, UI_ONE_LINE_CHARS_WRAPPED } from './limits.ts';
import type {
  DocumentError,
  OutlinePart,
  RecordId,
  RecordState,
  Stub,
  ValuePath,
  ViewRecord,
} from './protocol/index.ts';
import { type Text, told } from './text.ts';
import * as records from './texts/records.ts';
import type { Opened } from './windows.ts';

/** Characters of a text that are shown before "Show more". */
const LONG_TEXT = 400;
/** Characters of a member name that are shown. The server cuts the name of a record at the same length. */
const LONG_NAME = 4 * 1024;
/**
 * Lists and objects below this level are not unfolded. They would be far outside
 * the view, and the key of each line would be as long as its path.
 */
const DEEPEST = 500;
/** A row has at most so many vertical lines. Those further to the right are outside every view. */
export const MOST_GUIDES = 100;

/** What a click on the marked part of a line does: the attribute `data-act`. */
export type Action = 'fold' | 'zoom' | 'more' | 'open' | 'copy' | 'reopen' | 'again';

export class Line implements LineRef {
  readonly id: RecordId;
  readonly at: At;
  readonly depth: number;
  kind: LineKind;
  /** What `key` has after the path. */
  readonly #suffix: string;
  #path: ValuePath | null = null;
  #key: string | null = null;

  /** The member name as it is in the file, with its quotes. */
  name: string | undefined;
  /** What is shown of the value, or the message of a line without one. */
  text = '';
  /** Square brackets, not curly ones. */
  isList = false;
  /** The number of items or members. `null` when it is not known. */
  size: number | null = null;
  /** The size of a value that is not shown whole. `null` when that is no matter. */
  bytes: number | null = null;
  /** The bytes that are left out of a long text. */
  rest = 0;
  /** Why the line is as it is: the fault of a record, or of reading it. */
  reason: Text | undefined;
  comma = false;
  /** It has an arrow. */
  foldable = false;
  /** The arrow points down. */
  isOpen = false;
  /** What its marked part does, besides folding. */
  action: Action | null = null;
  /** The text goes on, although nothing can be done about it here. */
  isCut = false;

  constructor(id: RecordId, at: At, kind: LineKind, suffix = '', depth: number = at.depth) {
    this.id = id;
    this.at = at;
    this.kind = kind;
    this.depth = depth;
    this.#suffix = suffix;
  }

  get path(): ValuePath {
    this.#path ??= pathOf(this.at);
    return this.#path;
  }

  get key(): string {
    this.#key ??= keyOf(this.path) + this.#suffix;
    return this.#key;
  }

  /** Makes the key different from the one of an equal path before it. */
  setOccurrence(occurrence: number): void {
    if (occurrence > 1) this.#key = `${keyOf(this.path)}#${occurrence}${this.#suffix}`;
  }
}

/** What the lines of a record are made from. */
export interface LinesOf {
  /** `null`: it is not there. */
  record: ViewRecord | null;
  /** Only needed without a record. */
  id?: RecordId;
  /** The id of its lines, when it is not that of the record: see `rowkey.ts`. */
  name?: string;
  folds: FoldState;
  /** `Windows.opened` for this record. Only called for what must be unfolded. */
  opened(path: ValuePath): Opened;
  /** The record is a member of an object. A large list is then a line to zoom into. */
  isMember: boolean;
  /** The number of items of such a list, if it is known. */
  children: number | null;
  /** The largest value that is sent whole, in bytes. */
  openWhole: number;
}

export function buildLines(source: LinesOf): Line[] {
  const { record, folds, id = '', name = id } = source;
  if (!record) return [new Line(name, ROOT, 'gone')];
  const builder = new Builder(source, record);
  if (record.valid === false) builder.addBroken();
  else if (/^\s*[[{]/.test(record.text)) builder.addContainer(folds.isOpen(record.id, []));
  else builder.addText(ROOT, builder.nameOfRecord, record.text.trim(), record.cut ? record.bytes : null);
  return builder.finish();
}

/** The row after the last record of a document that a syntax error has ended. */
export function errorLine(id: RecordId, error: DocumentError, canReopen: boolean): Line {
  const line = new Line(id, ROOT, 'syntax-error', '!');
  line.text = onOneLine(error.context);
  line.reason = records.syntaxError(error.offset, error.reason);
  if (canReopen) line.action = 'reopen';
  return line;
}

/** The JSON editor in place of a record, or as a new one beside it. */
export const editorLine = (id: RecordId, isNew: boolean): Line =>
  new Line(id, ROOT, 'editor', isNew ? 'n' : '');

/**
 * Which of several values with the same path a line shows: see `LineRef.key`. On the one line of a
 * closed record nobody can tell, so it counts as the first.
 */
export const occurrenceOf = ({ key, path }: LineRef): number =>
  Number(/^#(\d+)/.exec(key.slice(keyOf(path).length))?.[1] ?? 1);

/**
 * Index of the line with this key, or of the nearest line around it that is there.
 * Keys are long in a deep record, so only those of lines on the path are built.
 */
export function findLine(lines: readonly Line[], { key, path }: LineRef): number {
  let nearest = 0;
  let depth = 0;
  for (const [index, line] of lines.entries()) {
    const own = line.at.depth;
    const isNearer = own > depth;
    if ((!isNearer && own !== path.length) || !isOnPath(line.at, path)) continue;
    if (own === path.length && line.key === key) return index;
    if (isNearer && line.key === keyOf(line.path)) {
      nearest = index;
      depth = own;
    }
  }
  return nearest;
}

/** What a click on the arrow of a line does, or on the line. `null`: it has none. */
export function arrowAction({ kind, foldable, action }: Line): Action | null {
  if (!foldable) return null;
  // A stub is not there yet, so its arrow does what the stub does.
  return kind === 'stub' || kind === 'lazy' ? (action ?? 'fold') : 'fold';
}

/** Lines beside a value that have its path. */
const BESIDE_VALUE: ReadonlySet<LineKind> = new Set<LineKind>([
  ...(['close', 'more', 'waiting', 'gone', 'syntax-error', 'editor'] as const),
]);

/** The line of the `nth` value with this path, if it is among the lines. */
export function valueLine(lines: readonly Line[], path: ValuePath, nth: number): Line | null {
  const isOfValue = ({ at, kind }: Line) =>
    at.depth === path.length && !BESIDE_VALUE.has(kind) && isOnPath(at, path);
  return lines.filter(isOfValue)[nth - 1] ?? null;
}

/** The place is that of the path, or of a value around it. */
export function isOnPath(at: At, path: ValuePath): boolean {
  if (at.depth > path.length) return false;
  for (let place = at; place.parent; place = place.parent) {
    if (place.step !== path[place.depth - 1]) return false;
  }
  return true;
}

/** The place is that of the path, or in the value there. */
function isUnder(at: At, path: ValuePath): boolean {
  if (at.depth < path.length) return false;
  let place = at;
  while (place.depth > path.length && place.parent) place = place.parent;
  return isOnPath(place, path);
}

/**
 * The vertical line of a row that a place is on, or at most one letter beside. Each level is two
 * letters wide, and its line stands half a letter in. `null`: over the text or the arrow of the row.
 *
 * @param place  in letters from the left edge of the code
 */
export function levelAt({ at, depth, foldable }: Line, place: number): number | null {
  const level = Math.floor((place + 0.5) / 2);
  const hasArrow = at !== ROOT && foldable;
  const count = Math.min(depth - (hasArrow ? 1 : 0), MOST_GUIDES);
  return level >= 0 && level < count ? level : null;
}

/** The place at this level around a line. A closing bracket, or a line that waits, has that of its value. */
export function placeAt({ at }: Line, level: number): At {
  let place = at;
  while (place.depth > level && place.parent) place = place.parent;
  return place;
}

/** The open line that a vertical line of a row belongs to, with its level. `lines` are those of its record. */
export function parentAt(lines: readonly Line[], line: Line, level: number): Line | null {
  const place = placeAt(line, level);
  return lines.find(({ at, isOpen }) => isOpen && at === place) ?? null;
}

/** The line that has the number of its record. */
export const isFirstLine = ({ at, kind }: Line): boolean =>
  at === ROOT && !['close', 'more', 'waiting', 'syntax-error', 'editor'].includes(kind);

/**
 * What a line shows of the pending changes of its record: all lines of a new or a deleted one,
 * and of an edited one the first and those at or in a value that was changed.
 */
export function stateOf(line: Line, record: ViewRecord | null): RecordState | null {
  if (!record?.state || line.kind === 'syntax-error' || line.kind === 'editor') return null;
  if (record.state !== 'edited' || isFirstLine(line)) return record.state;
  return record.changed?.some((path) => isUnder(line.at, path)) ? 'edited' : null;
}

/** A record that is not in the file. It never has a number, also when it was marked deleted. */
export const isNewRecord = ({ state, number, estimate }: ViewRecord): boolean =>
  state === 'inserted' || (state === 'deleted' && number === null && estimate === undefined);

/**
 * A closed record: its tokens without the blanks between them, up to a number of
 * characters. When something is left out, the last token is `…`.
 */
export function closedTokens(text: string, isCut: boolean, wrap: boolean): Token[] {
  let left = wrap ? UI_ONE_LINE_CHARS_WRAPPED : UI_ONE_LINE_CHARS;
  const tokens: Token[] = [];
  const more = (): Token => ({ kind: 'other', text: '…', at: ROOT, isCut: true });
  for (const token of tokensOf(text, isCut)) {
    if (token.kind === 'space') continue;
    if (left === 0) return [...tokens, more()];
    if (token.text.length > left) return [...tokens, { ...token, text: token.text.slice(0, left) }, more()];
    tokens.push(token);
    left -= token.text.length;
  }
  return isCut ? [...tokens, more()] : tokens;
}

const encoder = new TextEncoder();
const utf8Length = (text: string) => encoder.encode(text).length;

/**
 * Each line break becomes a blank, together with the blanks around it. Not with one
 * expression for all of that: it would try every blank of a long run as a start.
 */
function onOneLine(text: string): string {
  const parts = text.split(/[\r\n]+/);
  const last = parts.length - 1;
  if (last === 0) return text;
  return parts
    .map((part, index) => {
      const rest = index > 0 ? part.trimStart() : part;
      return index < last ? rest.trimEnd() : rest;
    })
    .filter((part, index) => part !== '' || index === 0 || index === last)
    .join(' ');
}

const shownName = (name: string) => (name.length > LONG_NAME ? `${name.slice(0, LONG_NAME)}…` : name);

/** Where a text in quotes is cut: after so many characters, and never inside one. */
function endOfStart(json: string): number {
  let end = 1;
  for (let count = 0; count < LONG_TEXT && end < json.length; count++) {
    if (json[end] !== '\\') end += 1;
    else end += json[end + 1] === 'u' ? 6 : 2;
  }
  const isInsidePair = /[\ud800-\udbff]/.test(json[end - 1] ?? '') && /[\udc00-\udfff]/.test(json[end] ?? '');
  return isInsidePair ? end + 1 : end;
}

/** An open array or object, while its members are read. */
interface Frame {
  line: Line;
  /** The names that were there. */
  names: Set<string>;
}

class Builder {
  readonly #source: LinesOf;
  readonly #record: ViewRecord;
  readonly #lines: Line[] = [];
  /** The closing lines with the lines that they belong to. */
  readonly #openers = new Map<Line, Line>();
  #hasRepeats = false;

  constructor(source: LinesOf, record: ViewRecord) {
    this.#source = source;
    this.#record = record;
  }

  get nameOfRecord(): string | undefined {
    const { key } = this.#record;
    return key === undefined ? undefined : shownName(JSON.stringify(key));
  }

  finish(): Line[] {
    if (this.#hasRepeats) this.#countRepeats();
    return this.#lines;
  }

  #add(at: At, kind: LineKind, suffix?: string, depth?: number): Line {
    const line = new Line(this.#source.name ?? this.#record.id, at, kind, suffix, depth);
    this.#lines.push(line);
    return line;
  }

  addBroken(): void {
    const { id, text, cut = false, reason } = this.#record;
    const line = this.#add(ROOT, 'raw');
    line.name = this.nameOfRecord;
    line.text = onOneLine(text);
    line.reason = reason === undefined ? undefined : told(reason);
    line.isCut = cut;
    line.foldable = cut;
    line.isOpen = cut && this.#source.folds.isOpen(id, []);
    if (!line.isOpen) return;
    const opened = this.#source.opened([]);
    if (opened.state === 'text') {
      line.text = onOneLine(opened.text);
      line.isCut = opened.cut;
      if (opened.cut) this.#tooLarge(line, opened.bytes);
    } else {
      this.#addWaiting(ROOT, opened);
    }
  }

  /** The record is an array or object. */
  addContainer(isOpen: boolean): void {
    const { text, cut = false, bytes } = this.#record;
    const { isMember, children, openWhole } = this.#source;
    const isList = text.trimStart().startsWith('[');
    if (isMember && isList && cut && (bytes === null || bytes > openWhole)) {
      const line = this.#add(ROOT, 'lazy');
      Object.assign(line, {
        name: this.nameOfRecord,
        isList,
        foldable: true,
        action: 'zoom',
        size: children,
      });
    } else if (/^\s*(\[\s*\]|\{\s*\})\s*$/.test(text)) {
      const line = this.#add(ROOT, 'value');
      Object.assign(line, { name: this.nameOfRecord, isList, text: isList ? '[]' : '{}' });
    } else if (!isOpen) {
      const line = this.#add(ROOT, 'compact');
      Object.assign(line, { name: this.nameOfRecord, isList, foldable: true, text, isCut: cut });
    } else {
      this.#addOpened(ROOT, this.nameOfRecord, isList);
    }
  }

  /** The members of a value that is open, or the state of reading it. Gives its last line. */
  #addOpened(at: At, name: string | undefined, isList: boolean): Line {
    const opened = this.#source.opened(pathOf(at));
    if (opened.state === 'text') return this.#read([opened.text], opened.cut, at, name);
    if (opened.state === 'outline') {
      const { parts, cut } = opened.outline;
      const last = this.#read(parts, cut, at, name);
      if (!cut) return last;
      const more = this.#add(at, 'more', '+', at.depth + 1);
      more.text = records.zoomToSeeAll;
      more.action = 'zoom';
      return more;
    }
    const line = this.#add(at, 'open');
    Object.assign(line, { name, isList, foldable: true, isOpen: true });
    this.#addWaiting(at, opened);
    return line;
  }

  #addWaiting(at: At, opened: Opened): void {
    const line = this.#add(at, 'waiting', '?', at.depth + 1);
    if (opened.state === 'failed') line.reason = opened.error.message;
    else line.text = records.reading;
  }

  /** Reads a text that is unfolded. Gives the line that a comma after it belongs to. */
  #read(parts: readonly OutlinePart[], isCut: boolean, root: At, nameOfRoot: string | undefined): Line {
    const frames: Frame[] = [];
    /** A closed value whose members are only counted. */
    let closed: Line | null = null;
    /** An array or object of which only the bracket was read. */
    let undecided: Line | null = null;
    let name = nameOfRoot;
    let last = this.#lines.at(-1) as Line;

    for (const token of tokensOf(parts, isCut, root)) {
      const { kind, text, at } = token;
      if (kind === 'space') continue;
      if (undecided) {
        const line: Line = undecided;
        undecided = null;
        if (kind === 'close') {
          line.kind = 'value';
          line.text = line.isList ? '[]' : '{}';
          last = line;
          continue;
        }
        line.foldable = true;
        if (line.depth >= DEEPEST) {
          line.kind = 'lazy';
          line.action = 'zoom';
        } else if (this.#source.folds.isOpen(this.#record.id, line.path)) {
          line.isOpen = true;
          frames.push({ line, names: new Set() });
        } else {
          line.kind = 'folded';
        }
        if (!line.isOpen) {
          line.size = 0;
          closed = line;
        }
      }
      if (closed) {
        const isMember = at.depth === closed.depth + 1;
        if (kind === 'close' && at === closed.at) {
          last = closed;
          closed = null;
        } else if (isMember && kind !== 'name' && kind !== 'comma' && kind !== 'colon' && kind !== 'close') {
          closed.size = (closed.size ?? 0) + 1;
        }
        continue;
      }
      switch (kind) {
        case 'colon':
          break;
        case 'comma':
          if (frames.length > 0) last.comma = true;
          break;
        case 'name': {
          name = shownName(text);
          const { names } = frames.at(-1) as Frame;
          const step = String(at.step);
          if (names.has(step)) this.#hasRepeats = true;
          names.add(step);
          break;
        }
        case 'close': {
          const frame = frames.pop();
          if (!frame) break; // text that is not JSON
          last = this.#add(frame.line.at, 'close', '/');
          last.isList = frame.line.isList;
          this.#openers.set(last, frame.line);
          break;
        }
        case 'open':
          undecided = this.#add(at, 'open');
          undecided.name = name;
          undecided.isList = text === '[';
          last = undecided;
          name = undefined;
          break;
        case 'stub':
          last = this.#addStub(at, name, token.stub as Stub);
          name = undefined;
          break;
        default:
          last = this.addText(at, name, text, null);
          name = undefined;
      }
    }
    return last;
  }

  #addStub(at: At, name: string | undefined, { kind, bytes, children }: Stub): Line {
    const { folds, openWhole } = this.#source;
    const { id } = this.#record;
    const path = pathOf(at);
    const isText = kind === 'string';
    const isList = kind === 'array';
    const canOpen = isText || bytes <= openWhole;
    const isOpened = canOpen && folds.isFull(id, path);
    if (isOpened && !isText) {
      if (folds.isOpen(id, path)) return this.#addOpened(at, name, isList);
      const line = this.#add(at, 'folded');
      return Object.assign(line, { name, isList, foldable: true, size: children });
    }
    const opened = isOpened ? this.#source.opened(path) : null;
    if (opened?.state === 'text') return this.#addWhole(at, name, opened);
    const line = this.#add(at, 'stub');
    Object.assign(line, { name, isList, bytes, size: children, text: isText ? '"…"' : '' });
    line.foldable = true;
    line.action = canOpen ? 'open' : 'zoom';
    if (opened) this.#addWaiting(at, opened);
    return line;
  }

  /**
   * A value without members.
   *
   * @param bytes  the size of the whole value, if `text` is only its start
   */
  addText(at: At, name: string | undefined, text: string, bytes: number | null): Line {
    // Most values are short, and need no path for this.
    const isLong = bytes !== null || text.length > LONG_TEXT;
    const isFull = isLong && this.#source.folds.isFull(this.#record.id, pathOf(at));
    const opened = isFull && bytes !== null ? this.#source.opened(pathOf(at)) : null;
    if (opened?.state === 'text') return this.#addWhole(at, name, opened);
    const line = this.#add(at, 'value');
    line.name = name;
    line.text = text;
    const isText = text.startsWith('"');
    if (isText && (!isFull || opened)) {
      const end = endOfStart(text);
      if (bytes !== null || end < text.length - 1) {
        line.text = text.slice(0, end);
        line.rest = bytes === null ? utf8Length(text.slice(end, -1)) : bytes - utf8Length(line.text);
        if (opened?.state !== 'pending') line.action = 'more';
      }
    } else if (bytes !== null && opened?.state !== 'pending') {
      line.isCut = true; // a number with thousands of digits
      line.action = 'more';
      line.rest = bytes - utf8Length(text);
    }
    if (opened) this.#addWaiting(at, opened);
    return line;
  }

  /** A text that was asked for in full. */
  #addWhole(at: At, name: string | undefined, { text, cut, bytes }: Opened & { state: 'text' }): Line {
    const line = this.#add(at, 'value');
    line.name = name;
    line.text = text.trim();
    line.isCut = cut;
    if (cut) this.#tooLarge(line, bytes);
    return line;
  }

  #tooLarge(line: Line, bytes: number): void {
    line.bytes = bytes;
    line.action = 'copy';
  }

  /** Numbers the lines with the same path. A path names the last of them, and all have its folds. */
  #countRepeats(): void {
    const seen = new Map<string, number>();
    const numbers = new Map<Line, number>();
    for (const line of this.#lines) {
      const opener = this.#openers.get(line);
      const { key } = line;
      const number = opener ? (numbers.get(opener) ?? 1) : (seen.get(key) ?? 0) + 1;
      if (!opener) {
        seen.set(key, number);
        numbers.set(line, number);
      }
      line.setOccurrence(number);
    }
  }
}
