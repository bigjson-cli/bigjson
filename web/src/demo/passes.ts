// Testing the records of a sample container against a condition: the count of a
// view, and the pace at which the demo server tests. What the product does with
// chunks and threads is one loop over the records here.
import type { ViewCount } from '../protocol/index.ts';
import { memberName, wholeText } from './containers.ts';
import type { Condition, Tested } from './evaluate.ts';
import type { Index } from './indexing.ts';
import { DENSITY_PARTS, PROGRESS_EVENTS_PER_SECOND, TESTED_BYTES } from './limits.ts';
import { type DemoRow, type DemoRows, type Key, KeySet } from './overlay.ts';
import { utf8Length } from './text.ts';

/** Without the option `filtering`, so many records are tested in one turn of the event loop … */
const RECORDS_A_TURN = 1_000;
/** … and so many before a window gets its first answer. */
const RECORDS_AT_ONCE = 5_000;

/** So long the records that a change has touched are tested in one go, in milliseconds. */
const WORK_MS = 50;

/** Lets the test decide when passes go on. */
export class Stepper {
  #waiting: (() => void)[] = [];

  /** Lets every pass test its next records. */
  next(): void {
    for (const go of this.#waiting.splice(0)) go();
  }

  /** Resolves with the next call of `next`. */
  wait(): Promise<void> {
    return new Promise((resolve) => this.#waiting.push(resolve));
  }
}

/** Passes test so many records at a time, `every` milliseconds apart, or when the test calls `step`. */
export type Filtering = { records: number; every: number } | { records: number; step: Stepper };

/** So many records that a change has touched are tested before anybody is told of it. */
export const TESTED_AT_ONCE = 5_000;

/** How fast records are tested. */
export class Pace {
  readonly #filtering: Filtering | undefined;

  constructor(filtering?: Filtering) {
    this.#filtering = filtering;
  }

  /** How many records are tested in one go. */
  get records(): number {
    return this.#filtering?.records ?? RECORDS_A_TURN;
  }

  /** How many are tested before the first answer to a window. */
  get recordsAtOnce(): number {
    return this.#filtering?.records ?? RECORDS_AT_ONCE;
  }

  /** The first records are counted before the first `view.count`. */
  get startsAtOnce(): boolean {
    return this.#filtering === undefined;
  }

  /** Resolves when the next records may be tested. */
  next(): Promise<void> {
    if (this.#filtering && 'step' in this.#filtering) return this.#filtering.step.wait();
    const every = this.#filtering?.every ?? 0;
    return new Promise((resolve) => setTimeout(resolve, every));
  }

  /** Whether progress that was told last at `since` may be told again. Every step of a test is told. */
  mayTell(since: number): boolean {
    return this.waitToTell(since) === 0;
  }

  /** How long that still takes, in milliseconds. */
  waitToTell(since: number): number {
    if (this.#filtering && 'step' in this.#filtering) return 0;
    return Math.max(0, since + 1_000 / PROGRESS_EVENTS_PER_SECOND - performance.now());
  }
}

/** What a condition can see of a record. A new one has no number. */
function seen({ record, key }: DemoRow): Tested {
  const raw = wholeText(record);
  const line = typeof key === 'number' ? key + 1 : undefined;
  const facts = { line, bytes: record.bytes, key: record.key, raw: raw ?? record.text };
  if (record.valid === false) return { ...facts, state: 'broken' };
  return raw === null
    ? { ...facts, state: 'large' }
    : { ...facts, state: 'valid', value: JSON.parse(raw) as unknown };
}

/** `null`: the record is too large to say. A broken one that cannot be answered does not match. */
export function matches(condition: Condition, row: DemoRow): boolean | null {
  const tested = seen(row);
  const result = condition.test(tested);
  return tested.state === 'large' ? result : result === true;
}

/** What was found out about a record. */
const UNTESTED = 0;
const NO_MATCH = 1;
const MATCH = 2;
const BROKEN_MATCH = 3;
const TOO_LARGE = 4;
/** Marked deleted: it does not count. */
const DELETED = 5;
/** It matches and is too large to be read, so nobody knows whether it is broken. */
const LARGE_MATCH = 6;

const isMatching = (result: number): boolean =>
  result === MATCH || result === BROKEN_MATCH || result === LARGE_MATCH;

const RESULTS = 4_096;

/** What was found out about each record of the file. What nobody has looked at takes no room. */
class Results {
  readonly #blocks = new Map<number, Uint8Array>();

  get(index: number): number {
    return this.#blocks.get(Math.floor(index / RESULTS))?.[index % RESULTS] ?? UNTESTED;
  }

  set(index: number, result: number): void {
    const at = Math.floor(index / RESULTS);
    let block = this.#blocks.get(at);
    if (!block) {
      block = new Uint8Array(RESULTS);
      this.#blocks.set(at, block);
    }
    block[index % RESULTS] = result;
  }

  *matches(): Generator<number, void> {
    for (const [at, block] of this.#blocks) {
      for (const [index, result] of block.entries()) {
        if (isMatching(result)) yield at * RESULTS + index;
      }
    }
  }
}

/** What a view lists although it does not match: it was listed when a change came. */
export class Kept {
  readonly #condition: Condition;
  readonly #keys = new Set<Key>();
  /** Large changes. Whether a record was listed before one is found out when somebody asks. */
  #before: { touched: KeySet; rows: DemoRows }[] = [];

  constructor(condition: Condition) {
    this.#condition = condition;
  }

  /** Before a change of these records. */
  note(touched: KeySet, rows: DemoRows): void {
    if (touched.size > TESTED_AT_ONCE) {
      this.#before.push({ touched, rows });
      return;
    }
    for (const index of touched.positions()) this.#noteOne(index, rows);
    for (const id of touched.news) this.#noteOne(id, rows);
  }

  #noteOne(key: Key, rows: DemoRows): void {
    const row = this.#keys.has(key) ? null : rows.row(key);
    if (row && matches(this.#condition, row)) this.#keys.add(key);
  }

  has(key: Key): boolean {
    for (const { touched, rows } of this.#before) if (touched.has(key)) this.#noteOne(key, rows);
    return this.#keys.has(key);
  }

  /** All changes are gone, so nothing is kept any more. */
  settle(): void {
    this.#keys.clear();
    this.#before = [];
  }
}

/** Counts the matches of a view, from the first record to the last, and follows its changes. */
export class Count {
  /** The records as they look at this moment. */
  readonly #rows: () => DemoRows;
  readonly #condition: Condition;
  readonly #index: Index;
  readonly #pace: Pace;
  readonly #isOpen: () => boolean;
  readonly #tell: (count: Omit<ViewCount, 'view'>) => void;

  #at = 0;
  readonly #results = new Results();
  /** The new records that were tested, and the part of the container in which each stands. */
  readonly #news = new Map<Key, { result: number; part: number }>();
  /** What a large change has touched and is still to be tested again. */
  #again: Iterator<number, void>[] = [];
  /** What has changed while the list was gone. */
  readonly #missed: KeySet[] = [];
  /** So many records have each result. */
  readonly #sums = new Array<number>(LARGE_MATCH + 1).fill(0);
  readonly #ticks = new Array<number>(DENSITY_PARTS).fill(0);
  #bytes = 0;
  #startedAt = 0;
  #elapsed: number | null = null;
  #toldAt = 0;
  #isStopped = false;
  #isRunning = false;

  /**
   * @param isOpen  the view is still there; when it is not, the count ends silently
   * @param tell    sends a `view.count`
   */
  constructor(
    rows: () => DemoRows,
    condition: Condition,
    index: Index,
    pace: Pace,
    isOpen: () => boolean,
    tell: (count: Omit<ViewCount, 'view'>) => void,
  ) {
    this.#rows = rows;
    this.#condition = condition;
    this.#index = index;
    this.#pace = pace;
    this.#isOpen = isOpen;
    this.#tell = tell;
  }

  get #isDone(): boolean {
    return this.#index.done && this.#at >= this.#rows().container.count && this.#again.length === 0;
  }

  /** Tells the first count before it returns. */
  async run(): Promise<void> {
    this.#startedAt = performance.now();
    for (const row of this.#rows().news()) this.#testNew(row);
    if (this.#pace.startsAtOnce) this.#testSome();
    this.#report();
    await this.#goOn();
  }

  async #goOn(): Promise<void> {
    if (this.#isRunning) return;
    this.#isRunning = true;
    while (!this.#isDone && !this.#isStopped) {
      const isWaiting = this.#again.length === 0 && this.#at >= this.#index.records;
      await (isWaiting ? this.#index.next(new AbortController().signal) : this.#pace.next());
      if (this.#isStopped || !this.#isOpen()) break;
      this.#testSome();
      if (this.#isDone || this.#pace.mayTell(this.#toldAt)) this.#report();
    }
    this.#isRunning = false;
  }

  /** Does nothing when all is counted already. */
  stop(): void {
    if (this.#isStopped || this.#isDone) return;
    this.#isStopped = true;
    this.#report();
  }

  /**
   * After a change of these records. A few are tested again at once, many in the pace of the
   * count; no other one is. Gives what tells the page.
   */
  follow(touched: KeySet): () => void {
    const rows = this.#rows();
    if (rows.isGone) {
      this.#missed.push(touched);
      return () => this.#report();
    }
    for (const one of this.#missed.splice(0)) this.follow(one);
    for (const id of touched.news) {
      const row = rows.newRow(id);
      if (row) this.#testNew(row);
      else this.#dropNew(id);
    }
    const isLarge = touched.size > TESTED_AT_ONCE;
    if (isLarge && !this.#isStopped) {
      this.#again.push(touched.positions());
      return () => {
        this.#report();
        void this.#goOn();
      };
    }
    for (const index of touched.positions()) {
      if (index >= this.#at || this.#results.get(index) === UNTESTED) continue;
      // Nobody goes on with a count that was stopped.
      if (isLarge) this.#put(index, UNTESTED);
      else this.#test(index, rows);
    }
    return () => this.#report();
  }

  /** The records that count now. `null`: they are not all counted. */
  freeze(): KeySet | null {
    return this.#isDone ? this.counted() : null;
  }

  /**
   * The bytes of the file that the matches so far take: each from its start to that of the next
   * record. A changed record has its size in the file, and a new one takes nothing.
   */
  get bytes(): number {
    return this.#rows().isGone ? 0 : this.#bytes;
  }

  /** How many of those that were found so far are too large to be read. */
  get large(): number {
    return this.#rows().isGone ? 0 : (this.#sums[LARGE_MATCH] ?? 0);
  }

  /** Those that were found so far. */
  counted(): KeySet {
    const set = new KeySet();
    // Nothing counts in a list that a change has taken away.
    if (this.#rows().isGone) return set;
    for (const index of this.#results.matches()) set.add(index);
    for (const [id, { result }] of this.#news) {
      if (isMatching(result)) set.add(id);
    }
    return set;
  }

  #testSome(): void {
    const rows = this.#rows();
    let left = this.#pace.records;
    const begun = performance.now();
    for (let [work] = this.#again; work && left > 0; [work] = this.#again) {
      // They lie far from each other, and a sample makes the records around each of them.
      if (this.#pace.startsAtOnce && performance.now() - begun > WORK_MS) return;
      const { done, value } = work.next();
      if (done) {
        this.#again.shift();
        continue;
      }
      left -= 1;
      if (value < this.#at) this.#test(value, rows);
    }
    const last = Math.min(this.#at + left, this.#index.records);
    for (; this.#at < last; this.#at++) this.#test(this.#at, rows);
  }

  #resultOf(row: DemoRow): number {
    if (row.state === 'deleted') return DELETED;
    const isMatch = matches(this.#condition, row);
    if (isMatch === null) return TOO_LARGE;
    if (!isMatch) return NO_MATCH;
    if (row.record.bytes > TESTED_BYTES) return LARGE_MATCH;
    return row.record.valid === false ? BROKEN_MATCH : MATCH;
  }

  #test(index: number, rows: DemoRows): void {
    this.#put(index, this.#resultOf(rows.at(index)));
  }

  #put(index: number, result: number): void {
    const before = this.#results.get(index);
    if (before === result) return;
    const { container } = this.#rows();
    const { at, bytes, key } = container.record(index);
    const part = this.#partOf(at);
    this.#sum(before, part, -1);
    this.#sum(result, part, 1);
    if (isMatching(before) !== isMatching(result)) {
      // The last one goes to the end of its text, which stands behind its name.
      const end = at + utf8Length(memberName(key)) + bytes;
      const next = index + 1 < container.count ? container.record(index + 1).at : end;
      this.#bytes += isMatching(result) ? next - at : at - next;
    }
    this.#results.set(index, result);
  }

  #testNew(row: DemoRow): void {
    this.#dropNew(row.id);
    const one = { result: this.#resultOf(row), part: this.#partOf(row.record.at) };
    this.#news.set(row.id, one);
    this.#sum(one.result, one.part, 1);
  }

  #dropNew(id: Key): void {
    const known = this.#news.get(id);
    if (known) this.#sum(known.result, known.part, -1);
    this.#news.delete(id);
  }

  #partOf(at: number): number {
    const { start, end } = this.#rows().container;
    const part = Math.floor(((at - start) / Math.max(1, end - start)) * DENSITY_PARTS);
    return Math.min(DENSITY_PARTS - 1, Math.max(0, part));
  }

  #sum(result: number, part: number, by: 1 | -1): void {
    this.#sums[result] = (this.#sums[result] ?? 0) + by;
    if (isMatching(result)) this.#ticks[part] = (this.#ticks[part] ?? 0) + by;
  }

  #report(): void {
    this.#toldAt = performance.now();
    const rows = this.#rows();
    const { start, end, count, record } = rows.container;
    const isDone = this.#isDone;
    const next = this.#at < count ? record(this.#at).at : end;
    const [, none = 0, matching = 0, broken = 0, skipped = 0] = rows.isGone ? [] : this.#sums;
    const large = this.large;
    if (isDone) this.#elapsed ??= Math.round(this.#toldAt - this.#startedAt);
    this.#tell({
      matched: matching + broken + large,
      checked: none + matching + broken + large + skipped,
      total: rows.isGone ? 0 : this.#index.done ? count - rows.deleted + rows.added : null,
      share: isDone || end === start ? 1 : (next - start) / (end - start),
      done: isDone,
      ...(this.#isStopped && { cancelled: true }),
      skipped,
      broken,
      elapsed: this.#elapsed ?? Math.round(this.#toldAt - this.#startedAt),
      ticks: rows.isGone ? this.#ticks.map(() => 0) : this.#ticks,
    });
  }
}
