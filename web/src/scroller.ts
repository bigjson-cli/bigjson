// The virtual scroller.
//
// There is no tall scrolling element: a billion records would need a page far
// higher than any browser allows. Instead one small fact says where we are,
//
//     anchor = { id, line, px }
//
// the record at the top of the view, the line within that record, and how many
// pixels of that line are scrolled past. Everything else follows: a frame starts
// at the anchor and takes lines downwards until the view is full. Scrolling walks
// the anchor over line heights. Because the anchor names a record, it stays right
// when anything around it changes: folding, wrapping, resizing, late records.
//
// Records come from the server, so a neighbour may be `pending`. The frame then
// draws what it has, and `changed` tells when to go on.
import { h, say } from './dom.ts';
import type { Anchor, LineRef } from './files.ts';
import { shownText } from './format.ts';
import { ROOT, tokensOf } from './jsontext.ts';
import { LineCount, type Stretch } from './linecount.ts';
import { findLine, isFirstLine, isNewRecord, type Line, stateOf } from './lines.ts';
import { pathText } from './paths.ts';
import type { Direction, RecordId, ValuePath, ViewRecord, WindowFrom } from './protocol/index.ts';
import { Scrollbar } from './scrollbar.ts';
import { data, type Text, told } from './text.ts';
import * as editing from './texts/editing.ts';
import * as reader from './texts/reader.ts';
import { Touch } from './touch.ts';

/** The height of a line that is not wrapped, as `--line` in tokens.css. */
export const LINE = 22;
const OVERSCAN = 3 * LINE;
/** Elements kept for reuse. */
const POOL = 400;
/** Milliseconds for which a record is pointed out. */
const FLASH_TIME = 900;
/** Milliseconds a search may take before the rows on screen count as out of date. */
const PATIENCE = 150;
/** Milliseconds without a further key before a line is said. A held key comes again sooner. */
const MOMENT = 200;
/** So many characters of a value or a name are said. */
const SAID = 100;
/** So many of a sentence that a line shows itself, such as a fault. */
const SAID_FAULT = 300;

/** The records of a list in their order, as far as they are here. */
export interface Listed {
  /** The id of a record, or how many are not here in this place. */
  readonly rows: readonly (RecordId | number)[];
  /** Each of them is here. */
  readonly isWhole: boolean;
  /** Some are not, and they are on their way. */
  readonly isComing: boolean;
}

/** What the scroller reads: the records of one container. */
export interface Source {
  /** The record is in the cache. */
  has(id: RecordId): boolean;
  record(id: RecordId): ViewRecord | null;
  /** Its lines. The same array as before, as long as nothing in it has changed. */
  lines(id: RecordId): readonly Line[];
  draw(line: Line): HTMLElement;
  next(id: RecordId, dir: Direction): RecordId | 'pending' | 'end';
  /** While `next` is `pending`: why what is beyond could not be read. A list of several files goes on behind it. */
  failure(dir: Direction): Text | null;
  /** What has failed is asked for again when `next` needs it. */
  retry(): void;
  /**
   * `next` goes on behind this row, so that what is there stays drawn, but the place must not: what
   * stands between the two is on its way.
   */
  waits?(id: RecordId, dir: Direction): boolean;
  /** Only the records that match are in it: the next one is looked for, and that can take minutes. */
  readonly isNarrowed?: boolean;
  /** Nothing is listed beyond the records that are here, and nothing is looked for there any more. */
  hasEnded?(dir: Direction): boolean;
  /** Where a place in a record is in the bytes of the container; `share` is the part of the record above it. */
  fraction(id: RecordId, share: number): number;
  /**
   * All records, when the list is short: its place is counted in lines. What is not here yet is asked
   * for. `null`: it is counted in bytes. Only the length of the list decides.
   */
  inLines(): Listed | null;
  /** The same for a list of which somebody else knows that it is short, and how many records it has. */
  listed(total: number): Listed;
  /**
   * How many lines a record takes. Nothing is asked for: of an expanded one whose text is not here it
   * is an estimate.
   */
  size(id: RecordId): number;
  /** The sizes of some records are only about right, and the next count knows more of them. */
  readonly hasMore: boolean;
  /** Another text whenever the lines of its records can be other ones: after a fold, or an edit. */
  readonly state: string;
  /** Whether some record is expanded, also one that is not here. */
  readonly isAnyOpen: boolean;
  /** `found` gets `null` when there are no records. It is not called when the search fails or is replaced. */
  seek(from: WindowFrom, dir: Direction, found: (id: RecordId | null) => void): void;
  stopSeek(): void;
  readonly seeking: boolean;
  /** The user has stopped the search: no record is looked for by itself. */
  readonly stopped: boolean;
  /** The user has moved through the records. */
  moved(): void;
  /** The first record of the container. */
  isFirstRecord(id: RecordId): boolean;
  /** Whether there are no records at all, as far as is known. */
  readonly isEmpty: boolean;
  /** Tells what is on screen. */
  look(top: RecordId, bottom: RecordId, dir: Direction): void;
  /** What to say while records are waited for. */
  readonly note: Text | '';
  /** Records that are missing are not read from the file yet, so it can take a while. */
  readonly isPartly: boolean;
  /** How many characters the numbers of these records need, at least. */
  digits(ids: ReadonlySet<RecordId>): number;
}

export interface ScrollerEvents {
  /** A frame was drawn, or the state of the view has changed. */
  frame(): void;
  /** The current line has changed. */
  current(): void;
  /** The user goes on from the rows that are here, and not to where the last jump leads. */
  left(): void;
  /** The thumb was dragged. */
  drag(fraction: number): void;
  release(): void;
  /** The text beside the thumb. */
  tip(fraction: number): Text;
  /** The rows are out of date, or something stands over them: nothing is said of them. */
  isOff(): boolean;
  /** What a reader hears of a line, when it is not only the line. */
  told?(line: Line, said: Text): Text;
}

/** What a frame has shown of a short list: the row at its top, and of what its place was counted. */
interface Drawn {
  readonly count: LineCount;
  readonly state: string;
  readonly id: RecordId;
  readonly index: number;
  readonly part: number;
}

interface Row {
  id: RecordId;
  line: Line;
  index: number;
  /** All lines of the record, as they were when this was drawn. */
  lines: readonly Line[];
  y: number;
  height: number;
}

interface Layout {
  rows: Row[];
  /** Why there are no more rows. `null`: the view is full. */
  tail: 'pending' | 'end' | null;
  /** Where the last row ends. */
  bottom: number;
}

/** How a record is pointed out: with a movement, or without. The rules are in data.css. */
const LOOKS = ['flash', 'found'] as const;

/** What the scroller looks for. */
interface Search {
  since: number;
  again: () => void;
  /** What is done when it is found. `null`: no key has asked for it. */
  held: (() => void)[] | null;
}

const NO_ROWS: Layout = { rows: [], tail: null, bottom: 0 };

export const isWaiting = ({ kind, reason }: Line) => kind === 'waiting' && reason === undefined;

const hasFailed = ({ kind, reason }: Line) => kind === 'waiting' && reason !== undefined;

// ------------------------------------------------------- what is said of a line

/** A key as it is heard. It can be an empty text. */
const keyText = (key: string): string => shownText(key || '""', SAID);

const recordText = (facts: ViewRecord): Text => {
  if (isNewRecord(facts)) return editing.barNew;
  const { number, estimate, key } = facts;
  let record = reader.recordWithoutNumber;
  if (number !== null) record = reader.record(number);
  else if (estimate !== undefined) record = reader.aboutRecord(estimate);
  return key === undefined ? record : reader.recordWithKey(keyText(key), record);
};

/** A value in a record by its key, an item by its position, as in a path: `[0]`. */
function nameText({ at: { step } }: Line): Text {
  if (typeof step === 'number') return data(pathText([step]));
  return data(keyText(step ?? ''));
}

/** The items or keys of a line that has some. `null`: not all of them are here. */
function sizeOf(line: Line, lines: readonly Line[]): number | null {
  if (line.kind === 'compact') {
    if (line.isCut) return null;
    let size = 0;
    for (const { kind, at } of tokensOf(line.text)) {
      if (at.depth === 1 && !['name', 'colon', 'comma', 'close', 'space'].includes(kind)) size += 1;
    }
    return size;
  }
  if (line.kind !== 'open') return line.size;
  let size = 0;
  for (const { at, kind } of lines) {
    const isRest = kind === 'waiting' || kind === 'more';
    if (isRest && at === line.at) return null;
    if (!isRest && kind !== 'close' && at.parent === line.at) size += 1;
  }
  return size;
}

function foldText(line: Line, lines: readonly Line[], name: Text): Text {
  const { isOpen, isList } = line;
  const size = sizeOf(line, lines);
  if (size === null) return isOpen ? reader.unfolded(name) : reader.folded(name);
  if (isOpen) return isList ? reader.unfoldedItems(size, name) : reader.unfoldedKeys(size, name);
  return isList ? reader.foldedItems(size, name) : reader.foldedKeys(size, name);
}

/** The same sentence, and what the bar of the line and the words behind it show. */
function withState(said: Text, line: Line, record: ViewRecord): Text {
  let text = said;
  const state = stateOf(line, record);
  const isNamed = line.at === ROOT; // "New record" begins it
  if (state === 'edited') text = editing.saidChanged(text);
  else if (state === 'deleted') text = editing.saidDeleted(text);
  else if (state === 'inserted' && !isNamed) text = editing.saidNew(text);
  return record.kept && isFirstLine(line) ? editing.saidNoMatch(text) : text;
}

/** One sentence for a reader. Of the file, only data is in it: on one line, and cut. */
function lineText(line: Line, lines: readonly Line[], record: ViewRecord | null): Text | null {
  const text = plainText(line, lines, record);
  return text && record ? withState(text, line, record) : text;
}

function plainText(line: Line, lines: readonly Line[], record: ViewRecord | null): Text | null {
  const { kind, text, reason, bytes } = line;
  // They show a sentence of their own.
  if (kind === 'waiting' || kind === 'more' || kind === 'syntax-error') {
    return told(shownText(reason ?? text, SAID_FAULT));
  }
  if (!record) return null;
  const name = line.at === ROOT ? recordText(record) : nameText(line);
  switch (kind) {
    case 'raw':
      if (reason === undefined) return reader.notJson(name);
      return reader.notJsonBecause(told(shownText(reason, SAID_FAULT)), name);
    case 'value':
      return reader.value(name, shownText(text, SAID));
    case 'stub':
      // Of a list or object it has no text.
      return text && bytes !== null ? reader.longText(name, bytes) : foldText(line, lines, name);
    case 'close':
      return reader.end(name);
    case 'compact':
    case 'open':
    case 'folded':
    case 'lazy':
      return foldText(line, lines, name);
    case 'editor':
    case 'gone':
      return null;
  }
}

export class Scroller {
  readonly #host: HTMLElement;
  readonly #on: ScrollerEvents;
  readonly #rowsEl = h('div.rows', { role: 'list' });
  readonly #tailEl = h('div.edge-note', { hidden: true });
  readonly #headEl = h('div.edge-note.head', { hidden: true });
  readonly #flow = h('div.flow', {}, this.#rowsEl, this.#tailEl);
  readonly #measureEl = h('div.rows.measure', { 'aria-hidden': 'true' });
  /** The one way in which the records speak to a screen reader. */
  readonly #saidEl = h('div.said', { role: 'status' });
  readonly #bar: Scrollbar;
  readonly #touch: Touch;

  #source: Source | null = null;
  #anchor: Anchor | null = null;
  /** A place inside a record whose text is still being read. */
  #isPlaceWaiting = false;
  #current: Line | null = null;
  /** As told when the place was shown; the line is looked up when its record is there. */
  #currentRef: LineRef | null = null;
  #currentLines: readonly Line[] | null = null;

  #layout = NO_ROWS;
  /** The anchor is the one from which `#layout` was made. */
  #isDrawn = false;
  /** It is not, only because a row was held where `#layout` has it, and no frame was drawn since. */
  #isHeld = false;
  /** The user has gone to the anchor, and no frame was drawn since: `#layout` tells nothing of it. */
  #isNew = false;
  /** Where the place waits, see `Source.waits`, and what stood behind that row. */
  #waiting: { at: RecordId; behind: RecordId } | null = null;
  /** Pixels that were asked for and are not walked yet. */
  #wheel = 0;
  /** The part of them that is left of a way down, because what was found so far has ended. */
  #rest = 0;
  /** When the user has moved last. */
  #movedAt = 0;
  #dir: Direction = 1;
  /** The last line goes to the bottom as soon as it is certain which one that is. */
  #toEnd = false;
  #search: Search | null = null;
  /** The search that the user has stopped, to be made again. */
  #again: (() => void) | null = null;
  #isDim = false;
  #nothing: 'empty' | 'failed' | 'stopped' | null = null;
  /** Records above or below are waited for since then. */
  readonly #pendingSince = { head: 0, tail: 0 };
  /** The place of the thumb: in lines when the list is short, else in bytes. */
  #fraction = 0;
  /** The same place in bytes always, as the server knows no other. */
  #inBytes = 0;
  /** `null`: the bytes count. `undefined`: the list has to be looked at again. */
  #count: LineCount | null | undefined;
  /** The last one for which each record was here. It holds while some are read again. */
  #whole: LineCount | null = null;
  /** Records are on their way, so `#count` is no place. */
  #isComing = false;
  /** The last frame that showed the true place, or one that follows from it, and the row at its top. */
  #drawn: Drawn | null = null;
  /**
   * What the user has done last. `set`: a jump, a fold or something else that sets the true place.
   * `share`: gone to a share, which the thumb shows from then on. `scrolled`: a step of the way.
   */
  #last: 'set' | 'share' | 'scrolled' = 'set';
  /** The part of the list that was on the screen last. `null`: nothing was drawn of it. */
  #share: number | null = null;
  /** Where the thumb stood when a count changed under it: see `#shown`. `null`: it is at the true place. */
  #bend: { place: number; thumb: number } | null = null;
  /** The records of the last count. When they are more or fewer, the thumb goes to the true place. */
  #records: number | null = null;
  /**
   * A share leads into a record that is not here, or whose text is not: how to go on when it is. Each
   * move of the user ends that.
   */
  #goInto: (() => void) | null = null;
  /** The height that the JSON editor had when it was on the screen last. */
  #editorHeight = LINE;
  #ticks: readonly number[] | null = null;

  #wrap = false;
  #width = 0;
  #digits = 0;
  readonly #pool = new Map<string, { line: Line; element: HTMLElement }>();
  #heights = new WeakMap<Line, number>();
  #flashing: { id: RecordId; look: (typeof LOOKS)[number] } | null = null;
  #isScheduled = false;
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** What is said when no further key comes. */
  #toSay: ReturnType<typeof setTimeout> | undefined;
  /** The user has pressed a key last, and not the pointer. */
  #isByKey = false;
  /** What had the focus in a row that has left the screen. It gets it back with its row. */
  #away: HTMLElement | null = null;
  /** The row of the JSON editor alone has a height of its own, and it can get another one. */
  #editorLine: { line: Line; element: HTMLElement } | null = null;

  constructor(host: HTMLElement, on: ScrollerEvents) {
    this.#host = host;
    this.#on = on;
    const track = h('div.track');
    host.append(this.#flow, this.#headEl, this.#measureEl, track, this.#saidEl);
    this.#bar = new Scrollbar(track, {
      seek: (fraction) => on.drag(fraction),
      page: (dir) => {
        this.#straighten();
        this.page(dir);
      },
      release: () => {
        on.release();
        this.schedule();
      },
      tip: (fraction) => on.tip(fraction),
    });
    host.addEventListener('wheel', (event) => this.#wheeled(event), { passive: false });
    this.#touch = new Touch(host, {
      moveBy: (pixels) => this.moveBy(pixels),
      stop: () => {
        this.#halt();
      },
      rows: () => this.#layout.rows,
    });
    // What was about to be said would come into the filter or a dialog.
    host.addEventListener('focusout', () => this.#hush());
    // Anywhere on the page: "Go to" has a field of its own.
    for (const type of ['keydown', 'pointerdown']) {
      document.addEventListener(type, () => this.#noteUse(type === 'keydown'), true);
    }
    // Selecting text can make the browser scroll the clipped content.
    host.addEventListener('scroll', () => host.scrollTo(0, 0));
    new ResizeObserver(() => {
      if (host.clientWidth !== this.#width) this.#forgetHeights();
      this.schedule();
    }).observe(host);
  }

  #editorResized(): void {
    if (!this.#editorLine) return;
    const { line, element } = this.#editorLine;
    if (element.getBoundingClientRect().height === this.#heights.get(line)) return;
    this.#heights.delete(line);
    this.schedule();
  }

  #noteUse(isByKey: boolean): void {
    this.#isByKey = isByKey;
  }

  // -------------------------------------------------------------- the state

  get #height(): number {
    return this.#host.clientHeight;
  }
  get waiting(): boolean {
    return this.#isDim;
  }
  get nothing(): 'empty' | 'failed' | 'stopped' | null {
    return this.#nothing;
  }
  get current(): Line | null {
    return this.#current;
  }
  get anchor(): Anchor | null {
    return this.#anchor;
  }
  /** What was looked for last is not on the screen yet, and can still get there. */
  get isOnItsWay(): boolean {
    return this.#nothing === null && (!this.#isDrawn || this.#search !== null);
  }
  /** The place of the thumb. */
  get fraction(): number {
    return this.#fraction;
  }

  /** The line that an element in a row shows. */
  lineAt(element: Element): Line | null {
    const row = element.closest('.row');
    const index = row ? [...this.#rowsEl.children].indexOf(row) : -1;
    return this.#layout.rows[index]?.line ?? null;
  }

  elementOf(line: LineRef): HTMLElement | null {
    const row = this.#rowOf(line);
    const element = row && this.#rowsEl.children[this.#layout.rows.indexOf(row)];
    return (element as HTMLElement | null | undefined) ?? null;
  }

  #rowOf({ id, key }: LineRef): Row | null {
    return this.#layout.rows.find((row) => row.id === id && row.line.key === key) ?? null;
  }

  // --------------------------------------------------------------- changing

  /**
   * Shows the records of a source.
   *
   * @param source    `null`: they are still to come
   * @param place     where to begin, and the current line
   * @param keepRows  the rows on screen are of the same container: they stay until there are new ones
   * @param goOn      makes the jump again that was on its way in the rows of before. What the keys
   *                  behind it do waits for it here, too
   */
  show(
    source: Source | null,
    place: { anchor: Anchor | null; fraction: number; current: LineRef | null },
    keepRows: boolean,
    goOn?: () => void,
  ): void {
    const held = this.#search?.held ?? [];
    this.#hush();
    this.#touch.stop();
    this.#source = source;
    this.#search = null;
    this.#again = null;
    this.#anchor = null;
    this.#isPlaceWaiting = false;
    this.#isDrawn = false;
    this.#isHeld = false;
    this.#isNew = false;
    this.#halt();
    this.#toEnd = false;
    this.#dir = 1;
    this.#nothing = null;
    this.#current = null;
    this.#currentRef = place.current;
    this.#currentLines = null;
    // The thumb stays where it is until the records are here, when they are of the same list.
    if (!keepRows) {
      this.#fraction = place.fraction;
      this.#share = null;
    }
    this.#inBytes = place.fraction;
    this.#straighten();
    this.#count = undefined;
    this.#whole = null;
    this.#goInto = null;
    this.#pool.clear();
    if (!keepRows) {
      this.#clear();
      this.#digits = 0;
    }
    if (!source) return;
    const { anchor, fraction } = place;
    const take = (id: RecordId) => {
      this.#anchor = anchor?.id === id ? { ...anchor } : { id, line: 0, px: 0 };
      this.#isPlaceWaiting = this.#anchor.line > 0;
    };
    if (anchor && source.has(anchor.id)) take(anchor.id);
    else if (!goOn) this.#seek(anchor ? { id: anchor.id } : { fraction }, 1, take);
    this.schedule();
    if (!goOn) return;
    goOn();
    for (const run of held) run(); // which holds it again
  }

  /** The rows of one container must never be seen under the name of another. */
  #clear(): void {
    this.#layout = NO_ROWS;
    this.#rowsEl.replaceChildren();
    this.#note(this.#headEl, false);
    this.#note(this.#tailEl, false);
    this.#setDim(false);
    this.#bar.update(0, 1, true);
    this.#on.frame();
  }

  /** The container cannot be read. */
  fail(): void {
    this.#nothing = 'failed';
    this.#clear();
  }

  /** It is known that no record is left: nothing is looked for any more. */
  none(): void {
    if (!this.#source) return;
    const isSearching = this.#search !== null;
    this.#search = null;
    this.#anchor = null;
    this.#halt();
    this.#nothing = 'empty';
    if (isSearching) this.#source.stopSeek();
    this.schedule();
  }

  setWrap(wrap: boolean): void {
    if (wrap === this.#wrap) return;
    this.#wrap = wrap;
    this.#forgetHeights();
    this.#pool.clear(); // a closed record is longer with Wrap
    this.schedule();
  }

  /**
   * Runs `change`, which alters lines or their look, and keeps the place: the line
   * at the top stays there, or the nearest one around it if it was folded away.
   * With `pin` that line keeps its place on screen instead, or stands so many pixels lower: what is
   * above the records can have gone. `isNews`: the user does nothing now, it is the edit of `pin` that
   * is told. Where they have gone since, or are on the way to, is not left for it.
   */
  update(change: () => void, pin?: LineRef, lower = 0, isNews = false): void {
    const top = this.#lineAtAnchor();
    const isGoing = isNews && (this.#isNew || this.#goInto !== null || this.#wheel !== 0);
    const pinned = pin && !isGoing ? this.#rowOf(pin) : null;
    change();
    this.#count = undefined;
    if (!isGoing) this.#goInto = null;
    const { anchor } = this;
    const source = this.#source;
    if (!source || !anchor || !source.has(anchor.id)) return;
    if (!isGoing) {
      this.#toEnd = false;
      this.#dir = 1; // what is opened grows downwards
    }
    if (pin && pinned && source.has(pin.id)) {
      this.#on.left(); // here and not in `mark`, which can come late, behind a newer jump
      this.#halt();
      const lines = source.lines(pin.id);
      const found = findLine(lines, pin);
      // A key that has another name now stands where it stood, and not where its record begins.
      const isRenamed = lines[found]?.key !== pin.key && pinned.index < lines.length;
      const index = isRenamed ? pinned.index : found;
      if (isNews) this.#place(pin.id, index, pinned.y);
      else this.#goTo(pin.id, index, pinned.y + lower);
    } else if (top) {
      const lines = source.lines(anchor.id);
      const line = findLine(lines, top);
      if (lines[line]?.key !== top.key) anchor.px = 0;
      anchor.line = line;
      this.#isDrawn = false;
      this.#isHeld = false;
    }
    this.#settleCurrent();
    this.schedule();
  }

  /**
   * Records, texts or the state of a search have changed. `hold`: a row that keeps its place on the
   * screen, when it is there: something has come above it.
   */
  changed(hold?: RecordId): void {
    const source = this.#source;
    if (!source) return;
    this.#count = undefined;
    const isHolding = hold !== undefined && !this.#isNew;
    const held = isHolding ? this.#layout.rows.find(({ id }) => id === hold) : undefined;
    if (held && this.#anchor && source.has(held.id)) {
      // What has come above it is part of the way up, and nobody has seen it.
      if (this.#wheel < 0) this.#wheel = Math.min(0, this.#wheel + Math.max(0, held.y));
      this.#place(held.id, held.index, held.y);
    }
    if (!source.stopped) this.#again = null;
    if (this.#search && !source.seeking) {
      if (source.stopped) this.#again = this.#search.again;
      this.#search = null; // it has failed, or it was stopped
      if (!this.#anchor) this.#nothing = source.stopped ? 'stopped' : 'failed';
    }
    if (this.#anchor && !source.has(this.#anchor.id)) {
      // The server does not know it any more, and the cache has started anew.
      if (!source.seeking && !source.stopped) this.#lookAgain();
    } else if (this.#nothing === 'empty' && !source.isEmpty && !this.#search) {
      this.#seek({ fraction: 0 }, 1, (id) => this.#place(id, 0, 0));
    } else {
      this.#keepPlace();
      this.#goInto?.();
    }
    this.schedule();
  }

  /**
   * After the user has stopped a search: a search for a place is made again, from where
   * it started. What waits beside the rows is asked for with the next frame.
   */
  resume(): void {
    const again = this.#again;
    this.#again = null;
    again?.();
    this.schedule();
  }

  /** What is known of the length of the list is new. */
  recount(isCertain = false): void {
    if (!this.#source) return;
    this.#count = undefined;
    if (isCertain) {
      this.schedule();
      return;
    }
    // Most news change nothing here, and then no row is drawn for them.
    if ((this.#lineCount()?.records ?? null) !== this.#records) this.schedule();
  }

  #lookAgain(): void {
    this.#anchor = null;
    this.#isDrawn = false;
    this.#isHeld = false;
    this.#halt();
    this.#seek({ fraction: this.#inBytes }, 1, (id) => this.#place(id, 0, 0));
  }

  /**
   * A record on screen may have got more lines, because its text has come. The rows
   * that the user sees must not move, so one of them is held where it is.
   */
  #keepPlace(): void {
    const source = this.#source;
    const { rows } = this.#layout;
    // Before the frame, `#layout` is still what is on screen: a second change is held by it too.
    if (!source || !(this.#isDrawn || this.#isHeld)) return;
    if (!rows.some((row) => source.has(row.id) && source.lines(row.id) !== row.lines)) return;
    // A value that begins above the view grows upwards when the user came from below:
    // then the rows after it are held. One that begins on screen grows downwards.
    const waiting = rows.findIndex(({ line }) => isWaiting(line));
    const beginsAbove = waiting >= 0 && (rows[waiting - 1]?.y ?? -1) < 0;
    const from = this.#dir === -1 && beginsAbove ? waiting + 1 : 0;
    const canHold = ({ id, line }: Row) => !isWaiting(line) && source.has(id);
    const held = rows.slice(from).find(canHold) ?? rows.find(canHold);
    if (!held) return;
    const lines = source.lines(held.id);
    // That a record is the first one can be known later than the record. The draft of a new one
    // stands above it then: at the start of the list it is on the screen, and not just above.
    const isDraftAbove = lines[0]?.kind === 'editor' && held.index === 0 && held.y >= 0;
    this.#place(held.id, isDraftAbove ? 0 : findLine(lines, held.line), held.y);
    this.#isHeld = true;
  }

  /** The current line follows to the same line, or to the nearest one around it. */
  #settleCurrent(): void {
    const source = this.#source;
    const before = this.#current ?? this.#currentRef;
    if (!source || !before || !source.has(before.id)) return;
    const lines = source.lines(before.id);
    if (lines === this.#currentLines) return;
    const line = lines[findLine(lines, before)] as Line;
    if (line.key !== before.key && lines.some(isWaiting)) return; // it may come back
    this.#currentLines = lines;
    this.#current = line.kind === 'gone' ? null : line;
    this.#currentRef = null;
    if (line.key !== before.key || line.kind !== before.kind) this.#on.current();
  }

  #lineAtAnchor(): Line | undefined {
    const { id, line } = this.#anchor ?? { id: '', line: 0 };
    return this.#source?.has(id) ? this.#source.lines(id)[line] : undefined;
  }

  // ----------------------------------------------------------------- moving

  #wheeled(event: WheelEvent): void {
    if (event.ctrlKey || !event.deltaY) return; // zooming with two fingers, a sideways swipe
    const target = event.target as Element;
    // not a text: a selector of elements
    if (target.closest('textarea, .popover')) return; // these scroll on their own
    event.preventDefault();
    const unit = event.deltaMode === 1 ? LINE : event.deltaMode === 2 ? this.#height : 1;
    this.moveBy(event.deltaY * unit);
  }

  moveBy(pixels: number): void {
    if (!this.#source || !pixels) return;
    // Without a record there is nothing to move through: scrolling on takes the search up.
    if (this.#nothing === 'stopped') {
      this.resume();
      return;
    }
    if (this.#search && this.#anchor) {
      this.#search = null;
      this.#source.stopSeek();
    }
    if (!this.#search) this.#on.left();
    this.#again = null;
    this.#source.moved();
    this.#isPlaceWaiting = false;
    this.#goInto = null;
    this.#toEnd = false;
    this.#last = 'scrolled';
    if (pixels < 0) this.#dropRest();
    this.#movedAt = performance.now();
    this.#wheel += pixels;
    this.#dir = pixels > 0 ? 1 : -1;
    this.schedule();
  }

  page(dir: Direction): void {
    this.moveBy(dir * (this.#height - LINE));
  }

  /**
   * Keeps what a key does until the place is there to which the key before it leads: else the
   * answer would override it. `false`: nothing is waited for, or for so long that the rows are dim.
   */
  hold(run: () => void): boolean {
    const held = this.#search?.held;
    if (!held || this.#isDim) return false;
    held.push(run);
    return true;
  }

  /** Starts looking for a record. `then` places the anchor. `held`: see `Search`. */
  #seek(from: WindowFrom, dir: Direction, then: (id: RecordId) => void, held: Search['held'] = null): void {
    // Another target does not make the rows any fresher.
    const since = this.#search?.since ?? performance.now();
    const search: Search = { since, again: () => this.#seek(from, dir, then), held };
    this.#search = search;
    this.#again = null;
    this.#goInto = null;
    if (this.#nothing === 'stopped') this.#nothing = null;
    this.#source?.seek(from, dir, (id) => {
      if (this.#search !== search) return;
      this.#search = null;
      this.#nothing = id === null ? 'empty' : null;
      this.#straighten();
      if (id === null) this.#anchor = null;
      else then(id);
      this.schedule();
      if (!held?.length) return;
      this.#frame(); // the keys are about rows that are on the screen, and not out of date
      for (const run of held) run();
    });
    this.#wakeAfter(search.since);
  }

  /** Looks at the clock again when something has been waited for long enough. */
  #wakeAfter(since: number): void {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.schedule(), Math.max(0, since + PATIENCE - performance.now()) + 1);
  }

  /**
   * Jumps to a record.
   *
   * @param to  its first line at the top, and `select` makes it current; or its last
   *            line at the bottom of the view; or that, with room for a note below it.
   *            A share of the list with `top` leads into an expanded record, to the line for it
   */
  jump(from: WindowFrom, dir: Direction, to: 'top' | 'select' | 'bottom' | 'above-note'): void {
    if (!this.#source) return;
    this.#halt();
    this.#toEnd = false;
    this.#isPlaceWaiting = false;
    const isByKey = this.#isByKey;
    const found = (id: RecordId) => {
      const lines = this.#source?.lines(id) ?? [];
      const last = lines.length - 1;
      this.#halt();
      this.#dir = dir;
      if (to === 'top' || to === 'select') {
        this.#goTo(id, 0, 0);
        if (to === 'top' && 'fraction' in from) this.#enter(id, from.fraction);
        if (to !== 'select') return;
        this.#setCurrent(lines[0] as Line);
        if (isByKey) this.sayCurrent();
        return;
      }
      this.#toEnd = to === 'bottom';
      const room = to === 'bottom' ? 0 : LINE;
      this.#goTo(id, last, this.#height - room - this.#heightOf(lines[last] as Line));
    };
    this.#seek(from, dir, found, isByKey ? [] : null);
    this.schedule();
  }

  /**
   * The server leads to the first record that begins at a share or after it, and the share can lie in
   * the expanded record before that one. Goes to the line there.
   */
  #enter(found: RecordId, fraction: number): void {
    this.#goInto = null;
    const source = this.#source;
    if (!source?.isAnyOpen || !source.has(found)) return;
    const again = () => this.#enter(found, fraction);
    let id = found;
    if (source.fraction(found, 0) > fraction) {
      const before = source.next(found, -1);
      if (before === 'pending') this.#goInto = again;
      if (before === 'pending' || before === 'end' || source.fraction(before, 1) <= fraction) return;
      id = before;
    }
    const lines = source.lines(id);
    const [from, to] = [source.fraction(id, 0), source.fraction(id, 1)];
    if (to <= from || fraction <= from) return;
    if (lines.some(isWaiting)) this.#goInto = again;
    else if (lines.length === 1) return;
    // A share that was worked out from a line can come out a little too low.
    const line = Math.floor(((fraction - from) / (to - from)) * lines.length + 1e-6);
    this.#goTo(id, Math.min(lines.length - 1, line), 0);
  }

  /**
   * Goes to a share of the lines, when these count, and tells so. Else the server has to look the
   * place up: see `jump`.
   *
   * @param waited  the record whose text had to come first; `null`: it was not here itself
   */
  goToShare(fraction: number, waited?: RecordId | null): boolean {
    const source = this.#source;
    const count = this.#lineCount();
    if (!source || !count) return false;
    if (waited && source.has(waited) && source.lines(waited).some(hasFailed)) {
      // Without its text the list has fewer lines, and the place is another one. The reason stays in sight.
      this.#goInto = null;
      this.#goTo(waited, 0, 0);
      return true;
    }
    const { id, index, part, share } = count.at(fraction * this.#lastTop(count));
    if (id === null || !source.has(id)) {
      // It is on its way, as all of a short list is. Until then the nearest place in the bytes is shown.
      if (waited === undefined) {
        this.#fraction = fraction;
        this.#seek({ fraction }, 1, (found) => {
          this.#goTo(found, 0, 0);
          this.#goInto = () => void this.goToShare(fraction, null);
        });
      }
      return true;
    }
    if (this.#search) {
      this.#search = null;
      source.stopSeek();
    }
    this.#again = null;
    source.moved();
    this.#isPlaceWaiting = false;
    this.#goInto = null;
    this.#toEnd = false;
    this.#halt();
    this.#dir = 1;
    const lines = source.lines(id);
    this.#straighten();
    this.#fraction = fraction;
    const isRead = !lines.some(isWaiting);
    // The text can be on its way: then there are fewer lines than were counted.
    const line = isRead ? Math.min(index, lines.length - 1) : Math.floor(share * lines.length);
    this.#goTo(id, line, 0);
    if (isRead) {
      this.#walk(part * this.#heightOf(lines[line] as Line));
      // Texts of others can come before the next frame: the thumb is where one has gone all the same.
      this.#drawn = { count, state: this.#stateOf(count), id, index: line, part };
      this.#last = 'share';
      // Records are on their way, and the place is another one when they are here.
      if (this.#isComing) this.#goInto = () => void this.goToShare(fraction, null);
    } else this.#goInto = () => void this.goToShare(fraction, id);
    this.schedule();
    return true;
  }

  /** Makes a line current, a third of the way down. It is looked for when it is not here. */
  showLine(line: LineRef): void {
    const source = this.#source;
    if (!source) return;
    this.#on.left();
    if (!source.has(line.id)) {
      this.#seek({ id: line.id }, 1, (id) => {
        if (id === line.id) this.showLine(line);
        else this.#goTo(id, 0, 0); // it is gone
      });
      return;
    }
    if (this.#search && this.#anchor) {
      this.#search = null;
      source.stopSeek();
    }
    this.#again = null;
    source.moved();
    this.#isPlaceWaiting = false;
    this.#goInto = null;
    this.#toEnd = false;
    this.#halt();
    this.#dir = 1;
    const lines = source.lines(line.id);
    const index = findLine(lines, line);
    this.#straighten();
    this.#setCurrent(lines[index] as Line);
    this.#goTo(line.id, index, Math.round(this.#height / 3));
    this.schedule();
  }

  /** Puts a line so many pixels below the top of the view. */
  #place(id: RecordId, line: number, y: number): void {
    this.#anchor = { id, line, px: 0 };
    this.#isDrawn = false;
    this.#isHeld = false;
    this.#isNew = false;
    this.#walk(-y);
  }

  /** The same for a place that the user has asked for. */
  #goTo(id: RecordId, line: number, y: number): void {
    this.#place(id, line, y);
    this.#isNew = true;
  }

  /** The line after or before a line, across records. */
  #step(
    { id, line }: { id: RecordId; line: number },
    dir: Direction,
  ): Pick<Anchor, 'id' | 'line'> | 'pending' | 'end' {
    const source = this.#source as Source;
    const to = line + dir;
    if (to >= 0 && to < source.lines(id).length) return { id, line: to };
    const next = source.next(id, dir);
    if (next === 'pending' || next === 'end') return next;
    return { id: next, line: dir > 0 ? 0 : source.lines(next).length - 1 };
  }

  /**
   * On the way up the place is above the other rows already. When one of them waits, what is to come
   * above it would be passed.
   */
  #waitsAbove(): boolean {
    const source = this.#source as Source;
    if (!source.waits) return false;
    const ids = new Set(this.#layout.rows.map(({ id }) => id));
    // `next` first: it is what asks.
    return [...ids].some((id) => source.has(id) && source.next(id, -1) !== 'end' && source.waits?.(id, -1));
  }

  /**
   * What the place has waited for is here, below the first row. The rest of the way down would pass
   * its first rows, and nobody has seen them. On the way up all of them come into sight.
   */
  #hasNews(at: Anchor): boolean {
    const waiting = this.#waiting;
    if (waiting?.at !== at.id || this.#wheel < 0 || this.#source?.waits?.(at.id, 1)) return false;
    this.#waiting = null;
    const next = this.#step(at, 1);
    return typeof next === 'string' || next.id !== waiting.behind;
  }

  /** A step of the place itself. See `Source.waits`. */
  #go(at: { id: RecordId; line: number }, dir: Direction): Pick<Anchor, 'id' | 'line'> | 'pending' | 'end' {
    const next = this.#step(at, dir);
    if (typeof next === 'string' || next.id === at.id) return next;
    if (!this.#source?.waits?.(at.id, dir)) return next;
    this.#waiting = { at: at.id, behind: next.id };
    return 'pending';
  }

  /**
   * Moves the anchor by pixels. What cannot be walked yet is kept for the next
   * frame, unless `keepsRest` is false. Says whether records above are waited for.
   */
  #walk(pixels: number, keepsRest = true): boolean {
    const { anchor } = this;
    const source = this.#source;
    if (!anchor || !source) return false;
    const height = () => this.#heightOf(source.lines(anchor.id)[anchor.line] as Line);
    anchor.px += pixels;
    while (anchor.px < 0) {
      const previous = this.#go(anchor, -1);
      if (typeof previous === 'string') {
        if (previous === 'pending' && keepsRest) this.#wheel += anchor.px;
        anchor.px = 0;
        return previous === 'pending';
      }
      Object.assign(anchor, previous);
      anchor.px += height();
    }
    for (;;) {
      const past = anchor.px - height();
      if (past < 0) return false;
      const next = this.#go(anchor, 1);
      if (typeof next === 'string') {
        // One pixel of the last line stays, so that there is an anchor.
        if (next === 'pending' && keepsRest) this.#wheel += past + 1;
        anchor.px -= past + 1;
        return false;
      }
      anchor.px = past;
      Object.assign(anchor, next);
    }
  }

  /** Points a record out for a moment. */
  flash(id: RecordId, look: (typeof LOOKS)[number]): void {
    const flashing = { id, look };
    this.#flashing = flashing;
    this.schedule();
    setTimeout(() => {
      if (this.#flashing !== flashing) return;
      this.#flashing = null;
      this.schedule();
    }, FLASH_TIME);
  }

  // ---------------------------------------------------------------- drawing

  schedule(): void {
    if (this.#isScheduled) return;
    this.#isScheduled = true;
    requestAnimationFrame(() => {
      this.#isScheduled = false;
      this.#frame();
    });
  }

  #frame(): void {
    const source = this.#source;
    if (!this.#height) return; // the page shows something else
    if (source && !this.#search) this.#setDim(false);
    const { anchor } = this;
    if (!source || !anchor || !source.has(anchor.id)) {
      if (this.#nothing) this.#clear();
      else this.#wait();
      return;
    }
    if (this.#isPlaceWaiting) {
      const lines = source.lines(anchor.id);
      if (anchor.line >= lines.length - 1 && lines.some(isWaiting)) return; // `changed` goes on
      this.#isPlaceWaiting = false;
    }
    let isAboveWaited = this.#layOut();
    const digits = source.digits(new Set(this.#layout.rows.map(({ id }) => id)));
    if (digits !== this.#digits) {
      this.#digits = digits;
      this.#host.style.setProperty('--digits', String(digits));
      if (this.#wrap) {
        this.#forgetHeights();
        isAboveWaited = this.#layOut();
      }
    }
    this.#settleCurrent();
    this.#paint(isAboveWaited);
    this.#wait();
  }

  /** While a search runs, the rows get dim after a while, and a note over them says how it goes. */
  #wait(): void {
    if (!this.#search) return;
    if (performance.now() - this.#search.since < PATIENCE) {
      this.#wakeAfter(this.#search.since);
      return;
    }
    this.#note(this.#layout.rows.length === 0 ? this.#tailEl : this.#headEl, true);
    if (this.#isDim) return;
    this.#setDim(true);
    this.#on.frame();
  }

  #setDim(isDim: boolean): void {
    this.#isDim = isDim;
    this.#flow.classList.toggle('waiting', isDim);
  }

  /** Finds the rows of a frame. Says whether records above are waited for. */
  #layOut(): boolean {
    const source = this.#source as Source;
    const anchor = this.#anchor as Anchor;
    let isAboveWaited = false;
    let walked = 0;
    this.#dropOldRest();
    // Lines may have become fewer or lower since the anchor was set.
    anchor.line = Math.min(anchor.line, source.lines(anchor.id).length - 1);
    if (anchor.px >= this.#heightOf(source.lines(anchor.id)[anchor.line] as Line)) anchor.px = 0;
    if (this.#wheel < 0 && this.#waitsAbove()) {
      isAboveWaited = true;
    } else if (this.#wheel) {
      const pixels = this.#hasNews(anchor) ? 0 : this.#wheel;
      this.#wheel = 0;
      isAboveWaited = this.#walk(pixels);
      walked = pixels - this.#wheel;
    }
    this.#layout = this.#fill();
    if (this.#stays(walked)) this.#layout = this.#fill();
    // The view ends with the last line, never below it.
    const over = this.#layout.bottom - this.#height;
    if (this.#layout.tail === 'end' && (over < 0 || (over > 0 && this.#toEnd))) {
      isAboveWaited = this.#walk(over, false) || isAboveWaited;
      this.#layout = this.#fill();
    }
    if (this.#layout.tail === 'end') this.#toEnd = false;
    this.#isNew = false;
    return isAboveWaited;
  }

  /**
   * After a way down of so many pixels: while more matches are looked for, the last one that was
   * found stays at the bottom of the view, and does not leave it. The rest of the way is kept for what
   * comes at once: see `#dropOldRest`. Says whether the place is another one now.
   */
  #stays(walked: number): boolean {
    const { tail, bottom } = this.#layout;
    const back = Math.max(0, Math.min(walked, this.#height - bottom));
    if (!this.#source?.isNarrowed || tail !== 'pending') return false;
    this.#walk(-back, false);
    this.#wheel += back;
    this.#rest = Math.max(0, this.#wheel);
    return back > 0;
  }

  /** A search can take minutes, and what it finds would fly by unseen. */
  #dropOldRest(): void {
    if (performance.now() - this.#movedAt >= PATIENCE) this.#dropRest();
    this.#rest = 0;
  }

  /** The user goes on in another way. */
  #dropRest(): void {
    this.#wheel -= this.#rest;
    this.#rest = 0;
  }

  /** Nothing is left to walk. */
  #halt(): void {
    this.#wheel = 0;
    this.#rest = 0;
  }

  /** Lines from the anchor down until the view, and a little more, is full. */
  #fill(): Layout {
    const source = this.#source as Source;
    const rows: Row[] = [];
    let at: Pick<Anchor, 'id' | 'line'> = this.#anchor as Anchor;
    let y = -(this.#anchor as Anchor).px;
    while (y < this.#height + OVERSCAN) {
      const lines = source.lines(at.id);
      const line = lines[at.line] as Line;
      const height = this.#heightOf(line);
      rows.push({ id: at.id, line, index: at.line, lines, y, height });
      y += height;
      const next = this.#step(at, 1);
      if (typeof next === 'string') return { rows, tail: next, bottom: y };
      at = next;
    }
    return { rows, tail: null, bottom: y };
  }

  #elementFor(line: Line): HTMLElement {
    const key = `${line.id} ${line.key}`;
    const known = this.#pool.get(key);
    if (known?.line === line) return known.element;
    const element = (this.#source as Source).draw(line);
    this.#pool.set(key, { line, element });
    return element;
  }

  /** Wrapped lines are measured once, in a hidden copy of the rows. */
  #heightOf(line: Line): number {
    const isEditor = line.kind === 'editor';
    if (!this.#wrap && !isEditor) return LINE;
    let height = this.#heights.get(line);
    if (height === undefined) {
      const element = this.#elementFor(line);
      if (isEditor) this.#watchEditor(line, element);
      if (!element.isConnected) this.#measureEl.append(element);
      height = element.getBoundingClientRect().height || LINE;
      if (isEditor) this.#editorHeight = height;
      this.#heights.set(line, height);
    }
    return height;
  }

  #watchEditor(line: Line, element: HTMLElement): void {
    if (this.#editorLine?.element !== element) {
      new ResizeObserver(() => this.#editorResized()).observe(element);
    }
    this.#editorLine = { line, element };
  }

  #forgetHeights(): void {
    this.#width = this.#host.clientWidth;
    this.#heights = new WeakMap();
  }

  #paint(isAboveWaited: boolean): void {
    const { rows, tail } = this.#layout;
    const shown = rows.map(({ line }) => this.#elementFor(line));
    const kept = new Set<Element>(shown);
    // The rows that left go first, so the ones that stay are never moved.
    for (const element of [...this.#rowsEl.children]) if (!kept.has(element)) this.#takeAway(element);
    let cursor = this.#rowsEl.firstChild;
    shown.forEach((element, index) => {
      const isCurrent = rows[index]?.line === this.#current;
      element.classList.toggle('current', isCurrent);
      if (isCurrent) element.setAttribute('aria-current', 'true');
      else element.removeAttribute('aria-current');
      for (const look of LOOKS) {
        element.classList.toggle(
          look,
          this.#flashing?.look === look && rows[index]?.id === this.#flashing.id,
        );
      }
      if (element === cursor) cursor = cursor.nextSibling;
      else this.#rowsEl.insertBefore(element, cursor);
    });
    this.#giveFocusBack();
    this.#measureEl.replaceChildren();
    if (this.#pool.size > POOL) {
      for (const [key, { element }] of this.#pool) if (!kept.has(element)) this.#pool.delete(key);
    }
    const ratio = window.devicePixelRatio || 1;
    const { px } = this.#anchor as Anchor;
    this.#flow.style.transform = `translateY(${-Math.round(px * ratio) / ratio}px)`;
    this.#isDrawn = true;
    this.#isHeld = false;
    this.#noteAfterAWhile('head', isAboveWaited);
    this.#noteAfterAWhile('tail', tail === 'pending');
    this.#updateBar();
    this.#lookAround();
    this.#on.frame();
  }

  #takeAway(row: Element): void {
    const focused = document.activeElement;
    const hadFocus = row.contains(focused);
    row.remove();
    if (!hadFocus) return;
    this.#away = focused as HTMLElement;
    this.#host.focus({ preventScroll: true }); // so that the keys go on
  }

  #giveFocusBack(): void {
    if (!this.#away?.isConnected) return;
    if (document.activeElement === this.#host) this.#away.focus({ preventScroll: true });
    this.#away = null;
  }

  #lookAround(): void {
    const source = this.#source as Source;
    const { rows } = this.#layout;
    if (source.seeking) return; // these rows are about to go
    const bottom = rows.findLast(({ y }) => y < this.#height) ?? rows[0];
    if (rows[0] && bottom) source.look(rows[0].id, bottom.id, this.#dir);
  }

  /** An ordinary request is answered so fast that a note would only flash. The end of the indexed part is no such. */
  #noteAfterAWhile(edge: 'head' | 'tail', isPending: boolean): void {
    const now = performance.now();
    if (!isPending) this.#pendingSince[edge] = 0;
    else if (!this.#pendingSince[edge]) this.#pendingSince[edge] = now;
    const since = this.#pendingSince[edge];
    const isLong = isPending && (this.#source?.isPartly === true || now - since >= PATIENCE);
    this.#note(edge === 'head' ? this.#headEl : this.#tailEl, isLong);
    if (isPending && !isLong) this.#wakeAfter(since);
  }

  #note(element: HTMLElement, isShown: boolean): void {
    say(element, isShown && this.#source ? this.#source.note : '');
    element.hidden = element.textContent === '';
  }

  /** The lines of a short list. `null`: the bytes count. */
  #lineCount(): LineCount | null {
    if (this.#count === undefined) this.#count = this.#countLines();
    const count = this.#count;
    if (count) count.tall = this.#tallLine();
    return count;
  }

  #countLines(): LineCount | null {
    const source = this.#source;
    const listed = source?.inLines();
    this.#isComing = listed?.isComing ?? false;
    if (!source || !listed || listed.rows.length === 0) {
      this.#whole = null;
      return null;
    }
    const sizes = (row: RecordId | number): Stretch =>
      typeof row === 'number' ? { id: null, lines: row } : { id: row, lines: source.size(row) };
    if (listed.isWhole) {
      this.#whole = new LineCount(listed.rows.map(sizes));
      return this.#whole;
    }
    // Some are read again: they are as they were.
    const before = this.#whole;
    if (before && this.#anchor && before.has(this.#anchor.id)) {
      this.#isComing = false;
      const now = ({ id, lines }: Stretch) => ({ id, lines: id && source.has(id) ? source.size(id) : lines });
      return new LineCount(before.stretches.map(now));
    }
    return new LineCount(listed.rows.map(sizes));
  }

  #tallLine(): LineCount['tall'] {
    const id = this.#editorLine?.line.id;
    if (id === undefined || !this.#source?.has(id)) return null;
    const index = this.#source.lines(id).findIndex(({ kind }) => kind === 'editor');
    return index < 0 ? null : { id, index, size: this.#editorHeight / LINE };
  }

  /** The place of the view, in lines, at which the last line stands at its bottom. */
  #lastTop(count: LineCount): number {
    const source = this.#source as Source;
    const { id } = count.at(count.all);
    const about = Math.max(0, count.all - this.#height / LINE);
    if (!this.#wrap || id === null || !source.has(id)) return about;
    let top = 0;
    let room = this.#height;
    let at: Pick<Anchor, 'id' | 'line'> | 'pending' | 'end' = { id, line: source.lines(id).length - 1 };
    while (typeof at === 'object') {
      const line = source.lines(at.id)[at.line] as Line;
      // One that is not on the screen has no height to measure.
      const height = line.kind === 'editor' ? this.#editorHeight : this.#heightOf(line);
      if (height >= room) {
        top = count.above(at.id, at.line, 1 - room / height) ?? about;
        break;
      }
      room -= height;
      at = this.#step(at, -1);
      if (at === 'pending') top = about;
    }
    this.#measureEl.replaceChildren();
    return top;
  }

  /** The thumb shows the place in the lines of a short list, and in the bytes of every other. */
  #updateBar(): void {
    const source = this.#source as Source;
    const { rows, tail, bottom } = this.#layout;
    const first = rows[0] as Row;
    const last = rows.findLast(({ y }) => y < this.#height) ?? first;
    const isAtEnd = tail === 'end' && bottom <= this.#height + 0.5;
    const isAll = isAtEnd && first.index === 0 && first.y === 0 && source.next(first.id, -1) === 'end';
    const top = source.fraction(first.id, first.index / first.lines.length);
    // Where all fits, the top is still somewhere: a filter can leave records far down only.
    // A list that fits and begins at the start of the container is at 0.
    if (isAll) this.#inBytes = source.isFirstRecord(first.id) ? 0 : top;
    else this.#inBytes = isAtEnd ? 1 : top;
    const count = this.#lineCount();
    this.#records = count?.records ?? null;
    let share: number;
    if (count && this.#isComing) {
      // A count of which records are missing is no place. The thumb stays, and goes to the true place
      // when they are here.
      this.#straighten();
      share = this.#share ?? Math.min(1, this.#height / LINE / count.all);
    } else if (count) {
      const lastTop = Math.max(1e-9, this.#lastTop(count));
      const state = this.#stateOf(count);
      const drawn = this.#drawn;
      if (drawn && (drawn.count !== count || drawn.state !== state)) {
        const list = drawn.state === state ? count.after(drawn.count) : 'other';
        const isBetter =
          list === 'same' ? this.#last !== 'set' : list === 'more' && this.#last === 'scrolled';
        if (isBetter) this.#bendAt(drawn, count, lastTop);
        else this.#straighten();
      }
      const hidden = -first.y / first.height;
      const place = count.above(first.id, first.index, hidden);
      this.#drawn = { count, state, id: first.id, index: first.index, part: hidden };
      const part = Math.min(1, (this.#height - last.y) / last.height);
      const below = count.above(last.id, last.index, part);
      share =
        place === null || below === null ? this.#height / LINE / count.all : (below - place) / count.all;
      if (isAll) this.#fraction = 0;
      // Records whose text is on its way are short, and then the end is here for a moment only.
      else if (isAtEnd && !rows.some(({ line }) => isWaiting(line))) this.#fraction = 1;
      // A row that is no record, and that nobody has counted, moves nothing.
      else if (place !== null) this.#fraction = this.#shown(Math.min(1, place / lastTop));
    } else {
      this.#straighten();
      share = this.#shareOnScreen(rows.slice(0, rows.indexOf(last) + 1));
      this.#fraction = this.#inBytes;
    }
    // The marks are places in the bytes: beside a place in the lines they would be wrong.
    this.#bar.setTicks(count ? null : this.#ticks);
    this.#share = share;
    this.#bar.update(this.#fraction, share, isAll);
    if (count && source.hasMore) this.recount(true);
  }

  /** The user goes to a place, or folds something: the thumb goes to the true place. */
  #straighten(): void {
    this.#bend = null;
    this.#drawn = null;
    this.#last = 'set';
  }

  /** Another text when the place of a row can be another one, and not only an estimate is better. */
  #stateOf({ tall }: LineCount): string {
    const width = this.#wrap ? this.#host.clientWidth : 0;
    const editor = tall ? `${tall.id} ${tall.size}` : '';
    return `${this.#source?.state} ${this.#height} ${width} ${editor}`;
  }

  /**
   * For one case only: nothing is folded or edited, no record is gone, and while the user scrolls the
   * sizes of some are known better, or the file has grown. The thumb does not move for an estimate: it
   * stays where it was for the row that was at the top, and the error melts away on the rest of the
   * way. Lines that have come to the list move it by their own share only.
   */
  #bendAt({ id, index, part, count: before }: Drawn, count: LineCount, lastTop: number): void {
    const lines = count.above(id, index, part);
    const added = count.addedTo(before, id);
    const thumb = (this.#fraction * Math.max(0, lastTop - added.all) + added.above) / lastTop;
    const place = lines === null ? 0 : Math.min(1, lines / lastTop);
    // At an end nothing is left over which it could be spread.
    const isInside = place > 0 && place < 1 && thumb > 0 && thumb < 1;
    this.#bend = isInside ? { place, thumb } : null;
  }

  /**
   * Where the thumb stands for a place, both from 0 to 1. On both sides of the bend it goes evenly to
   * the end of the bar: so each step moves it the way of the step, and it is at 0 and at 1 with the list.
   */
  #shown(place: number): number {
    const bend = this.#bend;
    if (!bend) return place;
    if (place <= bend.place) return (bend.thumb * place) / bend.place;
    return bend.thumb + ((place - bend.place) * (1 - bend.thumb)) / (1 - bend.place);
  }

  /** The bytes of the records on screen, as a part of all. What a filter hides between them does not count. */
  #shareOnScreen(rows: readonly Row[]): number {
    const source = this.#source as Source;
    let share = 0;
    rows.forEach((row, index) => {
      if (rows[index - 1]?.id === row.id) return;
      const last = rows.findLast(({ id }) => id === row.id) as Row;
      const count = row.lines.length;
      share += source.fraction(row.id, (last.index + 1) / count) - source.fraction(row.id, row.index / count);
    });
    return share;
  }

  /** The matches in each part of the container, for the scrollbar. No row is drawn for it. */
  setTicks(ticks: readonly number[] | null): void {
    this.#ticks = ticks;
    this.#bar.setTicks(this.#count ? null : ticks);
  }

  /** The colours of the page are others now. */
  recolour(): void {
    this.#bar.drawTicks();
  }

  // -------------------------------------------------------- the current line

  #setCurrent(line: Line): void {
    this.#hush();
    this.#goInto = null; // the user looks at this one now
    this.#current = line;
    this.#currentRef = null;
    this.#currentLines = this.#source?.lines(line.id) ?? null;
    this.#on.current();
  }

  /** Several keys may come before the next frame. Each has to see what the one before it did. */
  #catchUp(): void {
    if (this.#wheel || !this.#isDrawn) this.#frame();
    this.#dropRest();
  }

  /** Makes a line current, and scrolls just enough to show all of it. */
  select(line: Line): void {
    this.#catchUp();
    this.#on.left();
    this.#setCurrent(line);
    const row = this.#rowOf(line);
    if (row) {
      this.#reveal(row.y, row.height);
    } else if (this.#source?.has(line.id)) {
      this.#again = null;
      this.#source.moved();
      this.#halt();
      this.#straighten();
      this.#goTo(line.id, findLine(this.#source.lines(line.id), line), this.#height / 3);
    }
    this.schedule();
  }

  /** Makes a line current where it stands. One that is not on the screen is left alone: `false`. */
  mark(line: Line): boolean {
    this.#catchUp();
    const row = this.#rowOf(line);
    if (!row || row.y >= this.#height || row.y + row.height <= 0) return false;
    this.#setCurrent(line);
    this.schedule();
    return true;
  }

  /** Scrolls just enough to show the line in which a part of a row begins. */
  showElement(element: Element): void {
    const part = element.getClientRects()[0];
    if (!part) return;
    const view = this.#host.getBoundingClientRect();
    const room = (LINE - part.height) / 2;
    const above = part.top - room - view.top;
    const below = part.bottom + room - view.bottom;
    // A line has no whole number of pixels around its text.
    if (above < -1) this.moveBy(above);
    else if (below > 1) this.moveBy(below);
  }

  #reveal(y: number, height: number): void {
    const below = y + height - this.#height;
    if (y < 0) this.moveBy(y);
    // Of a line that is higher than the view, the start is shown.
    else if (below > 0) this.moveBy(Math.min(y, below));
  }

  /** Makes the next or the previous line current; the first one on screen, if the current one is not there. */
  selectNeighbour(dir: Direction): void {
    this.#catchUp();
    const { rows } = this.#layout;
    const row = this.#current && this.#rowOf(this.#current);
    const isOnScreen = row && row.y < this.#height && row.y + row.height > 0;
    if (!row || !isOnScreen) {
      const first = rows.find(({ y }) => y >= 0) ?? rows[0];
      if (first) this.select(first.line);
      return;
    }
    const here = { id: row.id, line: row.index };
    let next = this.#step(here, dir);
    if (next === 'pending' && this.#source?.stopped) {
      // Moving on beyond the last record that was found takes the search up.
      this.#again = null;
      this.#source.moved();
      this.#dir = dir;
      next = this.#step(here, dir); // which asks for what is beyond
      this.schedule();
    }
    next = this.#go(here, dir);
    if (typeof next === 'string') return;
    const line = this.#source?.lines(next.id)[next.line] as Line;
    this.#on.left();
    this.#setCurrent(line);
    const height = this.#heightOf(line);
    this.#reveal(dir > 0 ? row.y + row.height : row.y - height, height);
    this.schedule();
  }

  /** The line that holds another one. `null` for the first line of a record. */
  holderOf(line: Line): Line | null {
    const lines = this.#source?.lines(line.id) ?? [];
    const depth = line.kind === 'close' ? line.depth : line.depth - 1;
    return (
      lines.slice(0, lines.indexOf(line)).findLast((other) => other.isOpen && other.depth === depth) ?? null
    );
  }

  // ------------------------------------------------- for those who cannot see it

  /** Says what the current line is. Only a key asks for it: else a growing file would never be silent. */
  sayCurrent(): void {
    this.#sayAfterAMoment(() => {
      // The text of a value can have come since the last frame, with new lines.
      this.#settleCurrent();
      const line = this.#current;
      const source = this.#source;
      if (!line || !source) return null;
      const said = lineText(line, source.lines(line.id), source.record(line.id));
      return said && (this.#on.told?.(line, said) ?? said);
    });
  }

  /** The same for what a menu or a field has done: they do not know what has pressed them. */
  sayAfterKey(): void {
    if (this.#isByKey) this.sayCurrent();
  }

  /** Says a value in the current line that a key has picked. */
  sayValue(path: ValuePath, value: string): void {
    const name = data(shownText(pathText(path), SAID));
    this.#sayAfterAMoment(() => reader.value(name, shownText(value, SAID)));
  }

  /** Of keys that come fast, only what the last one did is said. */
  #sayAfterAMoment(sentence: () => Text | null): void {
    this.#hush();
    this.#toSay = setTimeout(() => {
      if (!this.#on.isOff()) say(this.#saidEl, sentence() ?? '');
    }, MOMENT);
  }

  /** An empty element first: the same sentence twice would be silent the second time. */
  #hush(): void {
    clearTimeout(this.#toSay);
    say(this.#saidEl, '');
  }
}
