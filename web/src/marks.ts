// The marks on what the filter looks for. Plain texts are found here, at once. A
// pattern of the user can take very long in a browser, so it never runs on the
// page's own thread: `markworker.ts` tries it, one text at a time, and is ended
// when a text takes too long. The rows are drawn without those marks first.
import type { AppliedFilter } from './files.ts';
import type { Highlight } from './protocol/index.ts';

/** Places that are marked in one line. */
const PLACES_MAX = 1_000;
/** A pattern is tried on texts of so many bytes. */
const PATTERN_TEXT_BYTES = 4 * 1024;
/** So long may the patterns of a filter take for one text, in milliseconds. */
const PATTERN_TIME = 200;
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

/**
 * The parts of a text to mark for the plain texts, in order, without overlap.
 * Patterns are left out: they are never run on the page's own thread.
 */
export function marksIn(text: string, highlights: readonly Highlight[]): Range[] {
  const found = highlights.flatMap((highlight) => {
    if (highlight.kind !== 'text' || highlight.text === '') return [];
    // As it is written in the file.
    const wanted = JSON.stringify(highlight.text).slice(1, -1);
    return highlight.ignoreCase ? inAnyCase(text, wanted) : exactly(text, wanted);
  });
  return joined(found).slice(0, PLACES_MAX);
}

/** One more place. When it touches the last one, the two are one. */
function note(found: Range[], start: number, end: number): void {
  const last = found.at(-1);
  if (last?.end === start) last.end = end;
  else found.push({ start, end });
}

function exactly(text: string, wanted: string): Range[] {
  const found: Range[] = [];
  let start = text.indexOf(wanted);
  while (start >= 0 && found.length <= PLACES_MAX) {
    note(found, start, start + wanted.length);
    start = text.indexOf(wanted, start + wanted.length);
  }
  return found;
}

/** Not by a copy in small letters: some letters are longer there, and all places after them wrong. */
function inAnyCase(text: string, wanted: string): Range[] {
  const literal = new RegExp(wanted.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&'), 'giu');
  const found: Range[] = [];
  for (const { index, 0: hit } of text.matchAll(literal)) {
    note(found, index, index + hit.length);
    if (found.length > PLACES_MAX) break;
  }
  return found;
}

/** In order; parts that overlap or touch are one. */
function joined(ranges: Range[]): Range[] {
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

/** An element whose text was not tried yet. */
interface Waiting {
  text: string;
  /** What stands after the text and is no part of it. */
  after: string;
  plain: Range[];
  line: LineOfMarks;
}

/** The marks of one applied filter. */
export class Marks {
  readonly #filter: AppliedFilter;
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

  /**
   * @param makeWorker  the tests give another one
   * @param onGivenUp   the patterns take too long: `isGivenUp` is true from now on
   */
  constructor(filter: AppliedFilter, makeWorker = loadWorker, onGivenUp: () => void = () => {}) {
    this.#filter = filter;
    this.#patterns = filter.highlights.flatMap((highlight) =>
      highlight.kind === 'pattern' ? [{ pattern: highlight.pattern, flags: highlight.flags }] : [],
    );
    this.#makeWorker = makeWorker;
    this.#onGivenUp = onGivenUp;
  }

  newLine(): LineOfMarks {
    return { left: PLACES_MAX };
  }

  /** Puts a text into an element, with its marks. Those of the patterns may come later. */
  put(element: HTMLElement, text: string, line: LineOfMarks, after = ''): void {
    const plain = marksIn(text, this.#filter.highlights).slice(0, line.left);
    line.left -= plain.length;
    fill(element, text, plain, after);
    if (!this.#isTried || !isShort(text)) return;
    const waiting = { text, after, plain, line };
    const known = this.#known.get(text);
    if (known) this.#add(element, waiting, known);
    else this.#waiting.set(element, waiting);
  }

  /** To be called when rows were drawn. Only what is on screen is tried; `host` holds the rows. */
  look(host: ParentNode): void {
    if (!this.#isTried) return;
    this.#queue = new Map();
    for (const element of host.querySelectorAll<HTMLElement>('[data-path], .raw')) {
      const waiting = this.#waiting.get(element);
      if (!waiting) continue;
      const known = this.#known.get(waiting.text);
      const elements = this.#queue.get(waiting.text);
      if (known) this.#add(element, waiting, known);
      else if (elements) elements.push(element);
      else this.#queue.set(waiting.text, [element]);
    }
    this.#next();
  }

  /** The rows of this filter are not shown any more. */
  stop(): void {
    this.#isStopped = true;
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
  const parts: (Node | string)[] = [];
  let at = 0;
  for (const { start, end } of ranges) {
    if (start > at) parts.push(text.slice(at, start));
    const mark = document.createElement('mark');
    mark.textContent = text.slice(start, end);
    parts.push(mark);
    at = end;
  }
  element.replaceChildren(...parts, text.slice(at) + after);
}
