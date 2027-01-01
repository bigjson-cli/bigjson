// The marks on what the filter and the search look for. Plain texts are found here, at once. A
// pattern of the user can take very long in a browser, so it never runs on the
// page's own thread: `markworker.ts` tries it, one text at a time, and is ended
// when a text takes too long. The rows are drawn without those marks first.
import { say } from './dom.ts';
import type { AppliedFilter } from './files.ts';
import type { Highlight, ViewKind } from './protocol/index.ts';
import { Field, fieldIn } from './searchfield.ts';
import { data } from './text.ts';

/** Places that are marked in one line. */
const PLACES_MAX = 1_000;
/** A pattern is tried on texts of so many bytes. */
const PATTERN_TEXT_BYTES = 4 * 1024;
/** So long may the patterns of a filter take for one text, in milliseconds. */
const PATTERN_TIME = 200;
/**
 * The work of the plain texts is counted in steps of a few nanoseconds: letters that
 * are read, and places that are found. After so many the page has its turn again …
 */
const TURN_STEPS = 500_000;
/** … and after so many for one text the rest of a very long filter is not looked for in it. */
const TEXT_STEPS = 20_000_000;
/** A plain text longer than this is not marked: it has to be read before anything can be looked for. */
const NEEDLE_LETTERS = 64 * 1024;
/** What a place costs: it becomes an element. */
const PLACE_STEPS = 200;
/** Texts whose places are remembered, so that a row that is drawn again has its marks. */
const KNOWN_TEXTS = 2_000;

/** A part of a text. */
export interface Range {
  start: number;
  end: number;
}

type Pattern = Omit<Extract<Highlight, { kind: 'pattern' }>, 'kind'>;

/** What the worker is asked: one text with all patterns of the filter. */
export interface MarkJob {
  id: number;
  text: string;
  patterns: Pattern[];
}

/** What it says: that it is loaded, or the places that it has found, in any order. */
export type MarkAnswer = { ready: true } | { id: number; places: [start: number, end: number][] };

/** The part of a `Worker` that is used. */
export interface MarkWorker {
  onmessage: ((event: MessageEvent) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
  postMessage(job: MarkJob): void;
  terminate(): void;
}

/** The page's security policy wants a file of its own: no `blob:` and no `data:`. */
const loadWorker = (): MarkWorker =>
  new Worker(new URL('./markworker.ts', import.meta.url), { type: 'module' });

/** How far the search for one needle has come. */
interface Reading {
  /** The next letter of the text. */
  at: number;
  /** So many letters of the needle stand before it. */
  length: number;
  found: Range[];
  /** For a search: where each of the last letters stands, as many as it has, and how many were read. */
  places?: Uint32Array;
  count?: number;
}

/** Looks for one text. */
interface Seeker {
  /** It is looked for in the text in lower case. */
  readonly ignoreCase: boolean;
  /** Reads on, for about `most` steps, until `reading.at` is the end of the text. Gives the steps that it took. */
  read(text: string, reading: Reading, most: number): number;
}

/** A plain text of the filter, as it is looked for. */
class Needle implements Seeker {
  /** As it is written in the file. */
  readonly text: string;
  readonly ignoreCase: boolean;
  /**
   * For each letter: how many letters up to it are also the start of the needle. With
   * it no letter of a text is read again, so the work is that of the text and the
   * needle together. `indexOf` can need their product, and both may be long.
   */
  #starts: Uint32Array | null = null;

  constructor(text: string, ignoreCase: boolean) {
    this.text = JSON.stringify(ignoreCase ? text.toLowerCase() : text).slice(1, -1);
    this.ignoreCase = ignoreCase;
  }

  read(text: string, reading: Reading, most: number): number {
    const { text: wanted } = this;
    const { found } = reading;
    if (wanted.length > Math.min(text.length, NEEDLE_LETTERS)) {
      reading.at = text.length;
      return 1;
    }
    let steps = 0;
    if (!this.#starts) {
      this.#starts = startsOf(wanted.length, (at) => wanted.charCodeAt(at));
      steps += 2 * wanted.length;
    }
    const starts = this.#starts;
    let { at, length } = reading;
    for (; at < text.length && steps < most; at++) {
      steps += 1;
      const letter = text.charCodeAt(at);
      while (length > 0 && letter !== wanted.charCodeAt(length)) {
        length = starts[length - 1] as number;
        steps += 1;
      }
      if (letter === wanted.charCodeAt(length)) length += 1;
      if (length < wanted.length) continue;
      length = 0;
      const start = at + 1 - wanted.length;
      const last = found.at(-1);
      if (last?.end === start) last.end = at + 1;
      else if (found.length === PLACES_MAX) at = text.length;
      else {
        found.push({ start, end: at + 1 });
        steps += PLACE_STEPS;
      }
    }
    Object.assign(reading, { at, length });
    return steps;
  }
}

function startsOf(size: number, letterAt: (at: number) => number | undefined): Uint32Array {
  const starts = new Uint32Array(size);
  let length = 0;
  for (let at = 1; at < size; at++) {
    const letter = letterAt(at);
    while (length > 0 && letter !== letterAt(length)) length = starts[length - 1] as number;
    if (letter === letterAt(length)) length += 1;
    starts[at] = length;
  }
  return starts;
}

const A = 65;
const Z = 90;
const TO_LOWER = 32;
const ASCII = 128;
const BACKSLASH = 92;
/** What the program reads in place of half a pair. */
const BROKEN = 0xfffd;
/** The letters that stand for others. */
const folds = new Map<number, number>();

/**
 * One letter for all that differ in the case alone. The search of the program folds letter by
 * letter, as an expression of the browser with `iu` does: `ß` stays `ß`, and `K` for Kelvin is `k`.
 */
function folded(letter: number): number {
  if (letter < ASCII) return letter >= A && letter <= Z ? letter + TO_LOWER : letter;
  let one = folds.get(letter);
  if (one === undefined) {
    const text = String.fromCodePoint(letter);
    const upper = text.toUpperCase();
    const lower = (isOneLetter(upper) ? upper : text).toLowerCase();
    // The browser has the last word: `ı` is no `i`, although both are `I`.
    const isSame = lower !== text && isOneLetter(lower) && new RegExp(lower, 'iu').test(text);
    one = isSame ? (lower.codePointAt(0) as number) : letter;
    folds.set(letter, one);
  }
  return one;
}

const isOneLetter = (text: string) => text.length === ((text.codePointAt(0) as number) > 0xffff ? 2 : 1);

/** The escapes of JSON that stand for something else than the letter in them. */
const ESCAPES: Record<string, number> = { b: 8, f: 12, n: 10, r: 13, t: 9 };
const FOUR_DIGITS = /[\da-f]{4}/iy;

/** The code unit of the escape `\u00e9` at this place, if there is one. */
function unitAt(text: string, at: number): number | null {
  if (text[at] !== '\\' || text[at + 1] !== 'u') return null;
  FOUR_DIGITS.lastIndex = at + 2;
  const digits = FOUR_DIGITS.exec(text)?.[0];
  return digits === undefined ? null : Number.parseInt(digits, 16);
}

/**
 * What stands in the field of the search, as the program looks for it: in the text of a record as
 * it is written, or, with `readsEscapes`, in the same text with every escape of JSON read. The
 * places are those of the written text in both, so that a whole escape is marked.
 */
class SearchNeedle implements Seeker {
  readonly ignoreCase = false;
  readonly #wanted: Uint32Array;
  readonly #readsEscapes: boolean;
  #starts: Uint32Array | null = null;

  constructor(text: string, readsEscapes: boolean) {
    this.#wanted = Uint32Array.from(text, (letter) => folded(letter.codePointAt(0) as number));
    this.#readsEscapes = readsEscapes;
  }

  read(text: string, reading: Reading, most: number): number {
    const wanted = this.#wanted;
    const size = wanted.length;
    const isWanted = size <= Math.min(text.length, NEEDLE_LETTERS);
    if (!isWanted || (this.#readsEscapes && reading.at === 0 && !text.includes('\\'))) {
      reading.at = text.length;
      return 1;
    }
    let steps = 0;
    if (!this.#starts) {
      this.#starts = startsOf(size, (at) => wanted[at]);
      steps += 2 * size;
    }
    const starts = this.#starts;
    reading.places ??= new Uint32Array(size);
    const { found, places } = reading;
    let { at, length, count = 0 } = reading;
    while (at < text.length && steps < most) {
      steps += 1;
      places[count % size] = at;
      count += 1;
      let letter = text.charCodeAt(at);
      if (letter === BACKSLASH && this.#readsEscapes) {
        const next = text[at + 1];
        const unit = unitAt(text, at);
        if (unit !== null) {
          at += 6;
          const second = unit >= 0xd800 && unit < 0xdc00 ? unitAt(text, at) : null;
          if (second !== null && second >= 0xdc00 && second < 0xe000) {
            letter = String.fromCharCode(unit, second).codePointAt(0) as number;
            at += 6;
          } else letter = unit >= 0xd800 && unit < 0xe000 ? BROKEN : unit;
        } else if (next === undefined || next === 'u') at += 1;
        else {
          const escaped = text.codePointAt(at + 1) as number;
          letter = Object.hasOwn(ESCAPES, next) ? (ESCAPES[next] as number) : escaped;
          at += escaped > 0xffff ? 3 : 2;
        }
      } else if (letter < ASCII) at += 1;
      else {
        letter = text.codePointAt(at) as number;
        at += letter > 0xffff ? 2 : 1;
      }
      letter = folded(letter);
      while (length > 0 && letter !== wanted[length]) {
        length = starts[length - 1] as number;
        steps += 1;
      }
      if (letter === wanted[length]) length += 1;
      if (length < size) continue;
      length = 0;
      const start = places[count % size] as number;
      const last = found.at(-1);
      if (last?.end === start) last.end = at;
      else if (found.length === PLACES_MAX) at = text.length;
      else {
        found.push({ start, end: at });
        steps += PLACE_STEPS;
      }
    }
    Object.assign(reading, { at, length, count });
    return steps;
  }
}

/** Blanks alone are no search. Beside other letters they count. */
const searchNeedles = (search: string): Seeker[] =>
  search.trim() === '' ? [] : [new SearchNeedle(search, false), new SearchNeedle(search, true)];

/** The search of the page, for texts that are short, such as the closed row of a record. */
export class Search {
  readonly #needles: readonly Seeker[];

  constructor(text: string) {
    this.#needles = searchNeedles(text);
  }

  /** Where it is found in a text as it is written in the file, in order. */
  placesIn(text: string): Range[] {
    return placesOf(text, this.#needles);
  }

  /**
   * Where it is found in the key of a member, which stands here as JSON, cut or whole. The program
   * looks in the key itself: its escapes are read, and the quotes around it are no part of it.
   */
  placesInKey(name: string): Range[] {
    const key = name.slice(1, -1); // without its last quote, or the sign for the rest
    const [asWritten, withEscapes] = this.#needles;
    const needle = key.includes('\\') ? withEscapes : asWritten;
    const found = needle ? placesOf(key, [needle]) : [];
    return found.map(({ start, end }) => ({ start: start + 1, end: end + 1 }));
  }
}

function placesOf(text: string, needles: readonly Seeker[]): Range[] {
  const search = new PlainSearch(text, needles);
  while (!search.isDone) search.step(TURN_STEPS);
  return search.places();
}

/** Each only once. */
function needlesOf(highlights: readonly Highlight[]): Needle[] {
  const needles = new Map<string, Needle>();
  for (const highlight of highlights) {
    if (highlight.kind !== 'text' || highlight.text === '') continue;
    const { text, ignoreCase } = highlight;
    const key = `${ignoreCase} ${text}`;
    if (!needles.has(key)) needles.set(key, new Needle(text, ignoreCase));
  }
  return [...needles.values()];
}

/** The search for the needles in one text. It can stop, and go on later. */
class PlainSearch {
  readonly #needles: readonly Seeker[];
  readonly #text: string;
  #lower: string | null = null;
  #next = 0;
  #reading: Reading = { at: 0, length: 0, found: [] };
  #spent = 0;
  #found: Range[] = [];

  constructor(text: string, needles: readonly Seeker[]) {
    this.#text = text;
    this.#needles = needles;
  }

  get isDone(): boolean {
    return this.#next >= this.#needles.length || this.#spent >= TEXT_STEPS;
  }

  /** Reads on for about `most` steps. Gives how many it took. */
  step(most: number): number {
    const needle = this.#needles[this.#next] as Seeker;
    let steps = 0;
    let text = this.#text;
    if (needle.ignoreCase) {
      if (this.#lower === null) steps += text.length;
      this.#lower ??= text.toLowerCase();
      text = this.#lower;
    }
    const reading = this.#reading;
    steps += needle.read(text, reading, most);
    this.#spent += steps;
    if (reading.at < text.length) return steps;

    this.#next += 1;
    this.#reading = { at: 0, length: 0, found: [] };
    this.#found.push(...(needle.ignoreCase ? inText(reading.found, this.#text, text) : reading.found));
    // The first places of a line are marked, so of many more only these have to stay.
    if (this.#found.length > 10 * PLACES_MAX) this.#found = this.places();
    return steps;
  }

  places(): Range[] {
    return joined(this.#found).slice(0, PLACES_MAX);
  }
}

/**
 * Places in a text in lower case, as places in the text itself.
 *
 * `icontains` of the server compares both sides in lower case, by the full mapping of
 * Unicode, and `toLowerCase` has the same one. In it only `İ` gets longer: it becomes
 * `i` and a dot of its own. A part of the two marks the whole letter.
 *
 * What still differs from the server, because the marks are looked for in the text as
 * it is written in the file: a letter that is written as `\u00c9` is not found; and a
 * `Σ` before an escape such as `\n`, or where the text is cut, may be taken for the last
 * or not the last letter of a word (`ς` or `σ`) when the server sees the other. Letters
 * newer than the Unicode version of the browser, or of the server, may differ too.
 */
function inText(places: Range[], text: string, lower: string): Range[] {
  if (places.length === 0 || lower.length === text.length) return places;
  /** Where the first half of each `İ` stands in `lower`, as far as the last place. */
  const longer: number[] = [];
  const last = places.at(-1)?.end ?? 0;
  for (let at = text.indexOf('İ'); at >= 0 && at + longer.length < last; at = text.indexOf('İ', at + 1)) {
    longer.push(at + longer.length);
  }
  let before = 0; // the places go up, and so does this
  const placeOf = (at: number): number => {
    while (before < longer.length && (longer[before] as number) < at) before += 1;
    return at - before;
  };
  return places.map(({ start, end }) => ({ start: placeOf(start), end: placeOf(end - 1) + 1 }));
}

/**
 * The parts of a text to mark for the plain texts, in order, without overlap.
 * Patterns are left out: they are never run on the page's own thread.
 */
export function marksIn(text: string, highlights: readonly Highlight[]): Range[] {
  return placesOf(text, needlesOf(highlights));
}

/** The parts of the places that lie in a part of the text, counted from its start. Those before `first` do not. */
export function clip(ranges: readonly Range[], from: number, to: number, first = 0): Range[] {
  const inside: Range[] = [];
  for (let next = first; next < ranges.length; next++) {
    const { start, end } = ranges[next] as Range;
    if (start >= to) break;
    if (end > from) inside.push({ start: Math.max(start, from) - from, end: Math.min(end, to) - from });
  }
  return inside;
}

/** In order; parts that overlap or touch are one. */
function joined(ranges: readonly Range[]): Range[] {
  const all: Range[] = [];
  for (const { start, end } of ranges.toSorted((a, b) => a.start - b.start)) {
    const last = all.at(-1);
    if (last && start <= last.end) last.end = Math.max(last.end, end);
    else all.push({ start, end });
  }
  return all;
}

/** The filters whose patterns take too long. They are not tried again, wherever the filter is shown. */
const givenUp = new WeakSet<AppliedFilter>();

/** Whether the matches of the filter's patterns are not marked, because that took too long. */
export const isGivenUp = (filter: AppliedFilter): boolean => givenUp.has(filter);

/** How many places may still be marked in a line. Its values share them. */
export interface LineOfMarks {
  left: number;
}

/** An element whose marks are not all there yet. */
interface Waiting {
  text: string;
  /** What stands after the text and is no part of it. */
  after: string;
  /** The search for the plain texts. `null` when it is done, and only the patterns are missing. */
  search: PlainSearch | null;
  /** What is known already, and then all places of plain texts. */
  plain: readonly Range[];
  line: LineOfMarks;
}

/**
 * The highlights of a filter without the one that the server gives for the search: the text as it
 * was typed, with `ignoreCase`. The marks of such a text compare both sides in lower case, and the
 * search finds more: escapes, and another case of a few letters.
 */
function ofFilter({ highlights, search }: AppliedFilter): readonly Highlight[] {
  const [first, ...others] = highlights;
  const isSearch = search?.trim() && first?.kind === 'text' && first.ignoreCase && first.text === search;
  return isSearch ? others : highlights;
}

/** The marks of one applied filter and its search. */
export class Marks {
  /** `null`: nothing is searched for. */
  readonly search: Search | null;
  /** The field that it looks in. `null`: everywhere. */
  readonly field: Field | null;
  readonly #filter: AppliedFilter;
  /** Those of the filter. */
  readonly #needles: readonly Seeker[];
  /** The same with those of the search, for texts in which it was not looked for yet. */
  readonly #all: readonly Seeker[];
  readonly #patterns: Pattern[];
  readonly #makeWorker: () => MarkWorker;
  readonly #onGivenUp: () => void;
  readonly #waiting = new WeakMap<Element, Waiting>();
  /** What the worker has found, by text. The oldest first. */
  readonly #known = new Map<string, Range[]>();
  /** The texts on screen that were not tried yet, with their elements. */
  #queue = new Map<string, HTMLElement[]>();
  #worker: MarkWorker | null = null;
  #isLoaded = false;
  #isStopped = false;
  #job: MarkJob | null = null;
  #lastId = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** The elements on screen in which the plain texts are still to be looked for. */
  #late: HTMLElement[] = [];
  /** There was more to do than one turn allows, so elements may wait for plain texts. */
  #hasLate = false;
  #turn: ReturnType<typeof setTimeout> | undefined;
  #left = TURN_STEPS;
  /** The work for plain texts so far. */
  steps = 0;

  /**
   * @param makeWorker  the tests give another one
   * @param onGivenUp   the patterns take too long: `isGivenUp` is true from now on
   * @param kind        of the records: the field of the search can be one of another file
   */
  constructor(
    filter: AppliedFilter,
    makeWorker = loadWorker,
    onGivenUp: () => void = () => {},
    kind: ViewKind = 'object',
  ) {
    this.#filter = filter;
    const { search = '', searchIn } = filter;
    this.search = search.trim() === '' ? null : new Search(search);
    this.field = this.search && searchIn ? new Field(fieldIn(kind, searchIn)) : null;
    const highlights = ofFilter(filter);
    this.#needles = needlesOf(highlights);
    this.#all = [...searchNeedles(search), ...this.#needles];
    this.#patterns = highlights.flatMap((highlight) =>
      highlight.kind === 'pattern' ? [{ pattern: highlight.pattern, flags: highlight.flags }] : [],
    );
    this.#makeWorker = makeWorker;
    this.#onGivenUp = onGivenUp;
  }

  newLine(): LineOfMarks {
    return { left: PLACES_MAX };
  }

  /**
   * Where the search is found in the text of a record: a place that leaves its field is none.
   *
   * @param key  the name of the record, in an object container
   */
  foundIn(text: string, key?: string): Range[] {
    const { search, field } = this;
    if (!search) return [];
    if (!field) return search.placesIn(text);
    const found: Range[] = [];
    for (const part of field.partsOf(text, key)) {
      if (found.length >= PLACES_MAX) break;
      const { start: from } = part;
      const places = search.placesIn(text.slice(from, part.end));
      found.push(...places.map(({ start, end }) => ({ start: from + start, end: from + end })));
    }
    return found.slice(0, PLACES_MAX);
  }

  /**
   * Puts a text into an element, with its marks. Those that take long come later, and those of the patterns.
   *
   * @param found  where the search was found in it; left out when nobody has looked yet
   */
  put(element: HTMLElement, text: string, line: LineOfMarks, after = '', found?: readonly Range[]): void {
    fill(element, text, [], after);
    const needles = found ? this.#needles : this.#all;
    const search = needles.length > 0 ? new PlainSearch(text, needles) : null;
    this.#goOn(element, { text, after, search, plain: found ?? [], line });
  }

  /** The same for a name or a sign: only the search is marked in it. */
  putName(element: HTMLElement, text: string, line: LineOfMarks, found = this.search?.placesIn(text)): void {
    const places = found?.slice(0, line.left) ?? [];
    line.left -= places.length;
    fill(element, text, places, '');
  }

  /** Looks for the plain texts as long as this turn allows it, and then marks them. */
  #goOn(element: HTMLElement, waiting: Waiting): void {
    const { search, text, line } = waiting;
    while (search && !search.isDone && this.#left > 0) {
      const steps = search.step(this.#left);
      this.steps += steps;
      this.#left -= steps;
    }
    if (search && !search.isDone) {
      this.#hasLate = true;
      this.#waiting.set(element, waiting);
      return;
    }
    waiting.search = null;
    this.#waiting.delete(element);
    const found = search?.places() ?? [];
    const all = waiting.plain.length > 0 ? joined([...waiting.plain, ...found]) : found;
    waiting.plain = all.slice(0, line.left);
    line.left -= waiting.plain.length;
    if (waiting.plain.length > 0) fill(element, text, waiting.plain, waiting.after);
    if (!this.#isTried || !isShort(text)) return;
    const known = this.#known.get(text);
    if (known) this.#add(element, waiting, known);
    else this.#waiting.set(element, waiting);
  }

  /** To be called when rows were drawn. Only what is on screen is looked at; the `hosts` hold the rows. */
  look(...hosts: readonly ParentNode[]): void {
    this.#left = TURN_STEPS;
    if (this.#isStopped || !(this.#isTried || this.#hasLate)) return;
    this.#queue = new Map();
    this.#late = [];
    for (const host of hosts) {
      for (const element of host.querySelectorAll<HTMLElement>('[data-path], .raw')) {
        const waiting = this.#waiting.get(element);
        if (waiting?.search) this.#late.push(element);
        else if (waiting) this.#enqueue(element, waiting);
      }
    }
    if (this.#late.length > 0) this.#turn ??= setTimeout(() => this.#nextTurn(), 0);
    this.#next();
  }

  /** Goes on with the plain texts, between two frames. */
  #nextTurn(): void {
    this.#turn = undefined;
    this.#left = TURN_STEPS;
    while (this.#late.length > 0 && this.#left > 0) {
      const element = this.#late[0] as HTMLElement;
      const waiting = this.#waiting.get(element);
      if (waiting?.search) this.#goOn(element, waiting);
      const rest = this.#waiting.get(element);
      if (rest?.search) break;
      this.#late.shift();
      if (rest) this.#enqueue(element, rest);
    }
    if (this.#late.length > 0) this.#turn = setTimeout(() => this.#nextTurn(), 0);
    this.#next();
  }

  /** The patterns are to be tried on this element. */
  #enqueue(element: HTMLElement, waiting: Waiting): void {
    if (!this.#isTried) return;
    const known = this.#known.get(waiting.text);
    const elements = this.#queue.get(waiting.text);
    if (known) this.#add(element, waiting, known);
    else if (elements) elements.push(element);
    else this.#queue.set(waiting.text, [element]);
  }

  /** The rows of this filter are not shown any more. */
  stop(): void {
    this.#isStopped = true;
    clearTimeout(this.#turn);
    this.#late = [];
    this.#endWorker();
  }

  get #isTried(): boolean {
    return this.#patterns.length > 0 && !this.#isStopped && !givenUp.has(this.#filter);
  }

  #add(element: HTMLElement, { text, after, plain, line }: Waiting, found: Range[]): void {
    this.#waiting.delete(element);
    if (found.length === 0) return;
    const copies = [...plain, ...found].map((range) => ({ ...range }));
    const all = joined(copies).slice(0, plain.length + line.left);
    line.left -= Math.max(0, all.length - plain.length);
    fill(element, text, all, after);
  }

  // ------------------------------------------------------------- the worker

  /** Sends the next text, when the worker has nothing to do. */
  #next(): void {
    const [text] = this.#queue.keys();
    if (text === undefined || this.#job || !this.#isTried) return;
    if (!this.#worker) this.#startWorker();
    if (!this.#worker || !this.#isLoaded) return;
    this.#lastId += 1;
    this.#job = { id: this.#lastId, text, patterns: this.#patterns };
    this.#worker.postMessage(this.#job);
    this.#timer = setTimeout(() => {
      // When the page itself was busy, the answer may be there already.
      this.#timer = setTimeout(() => this.#giveUp(), 0);
    }, PATTERN_TIME);
  }

  #startWorker(): void {
    try {
      const worker = this.#makeWorker();
      worker.onmessage = ({ data }) => this.#heard(data as MarkAnswer);
      worker.onerror = (event) => {
        event.preventDefault();
        this.#giveUp();
      };
      this.#worker = worker;
    } catch {
      this.#giveUp(); // this browser has none
    }
  }

  #heard(answer: MarkAnswer): void {
    if ('ready' in answer) this.#isLoaded = true;
    else if (this.#job?.id === answer.id) {
      const { text } = this.#job;
      this.#job = null;
      clearTimeout(this.#timer);
      this.#take(
        text,
        answer.places.map(([start, end]) => ({ start, end })),
      );
    }
    this.#next();
  }

  #take(text: string, found: Range[]): void {
    this.#known.set(text, found);
    const [oldest] = this.#known.keys();
    if (this.#known.size > KNOWN_TEXTS && oldest !== undefined) this.#known.delete(oldest);
    for (const element of this.#queue.get(text) ?? []) {
      const waiting = this.#waiting.get(element);
      if (waiting) this.#add(element, waiting, found);
    }
    this.#queue.delete(text);
  }

  #giveUp(): void {
    givenUp.add(this.#filter);
    this.#endWorker();
    this.#onGivenUp();
  }

  #endWorker(): void {
    clearTimeout(this.#timer);
    if (this.#worker) {
      this.#worker.onmessage = null;
      this.#worker.onerror = null;
      this.#worker.terminate();
    }
    this.#worker = null;
    this.#job = null;
    this.#queue.clear();
  }
}

/** A letter takes at least one byte, so most long texts need not be measured. */
const isShort = (text: string) =>
  text.length <= PATTERN_TEXT_BYTES && new TextEncoder().encode(text).length <= PATTERN_TEXT_BYTES;

function fill(element: HTMLElement, text: string, ranges: readonly Range[], after: string): void {
  if (ranges.length === 0) {
    say(element, data(text + after)); // most texts of a row
    return;
  }
  const parts: (Node | string)[] = [];
  let at = 0;
  for (const { start, end } of ranges) {
    if (start > at) parts.push(text.slice(at, start));
    const mark = document.createElement('mark');
    say(mark, data(text.slice(start, end)));
    parts.push(mark);
    at = end;
  }
  element.replaceChildren(...parts, text.slice(at) + after);
}
