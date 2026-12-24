// Testing the records of a sample container against a condition: the count of a
// view, and the pace at which the demo server tests. What the product does with
// chunks and threads is one loop over the records here.
import type { ViewCount } from '../protocol/index.ts';
import type { Container, DemoRecord } from './containers.ts';
import type { Condition, Tested } from './evaluate.ts';
import type { Index } from './indexing.ts';
import { DENSITY_PARTS, PROGRESS_EVENTS_PER_SECOND } from './limits.ts';

/** Without the option `filtering`, so many records are tested in one turn of the event loop … */
const RECORDS_A_TURN = 1_000;
/** … and so many before a window gets its first answer. */
const RECORDS_AT_ONCE = 5_000;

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
    if (this.#filtering && 'step' in this.#filtering) return true;
    return performance.now() - since >= 1_000 / PROGRESS_EVENTS_PER_SECOND;
  }
}

/** What a condition can see of a record. */
function seen(record: DemoRecord, position: number): Tested {
  const { bytes, text: raw } = record;
  const facts = { line: position + 1, bytes, raw };
  if (record.valid === false) return { ...facts, state: 'broken' };
  try {
    // Of a long list only the start is here, so it does not parse: the demo cannot
    // read it, as the product does not read a record above 64 MiB.
    if (record.valid) return { ...facts, state: 'valid', value: JSON.parse(raw) as unknown };
  } catch {}
  return { ...facts, state: 'large' };
}

/** `null`: the record is too large to say. A broken one that cannot be answered does not match. */
export function matches(condition: Condition, record: DemoRecord, position: number): boolean | null {
  const tested = seen(record, position);
  const result = condition.test(tested);
  return tested.state === 'large' ? result : result === true;
}

/** Counts the matches of a view, from the first record to the last. */
export class Count {
  readonly #container: Container;
  readonly #condition: Condition;
  readonly #index: Index;
  readonly #pace: Pace;
  readonly #isOpen: () => boolean;
  readonly #tell: (count: Omit<ViewCount, 'view'>) => void;

  #at = 0;
  #matched = 0;
  #skipped = 0;
  #broken = 0;
  readonly #ticks = new Array<number>(DENSITY_PARTS).fill(0);
  #startedAt = 0;
  #toldAt = 0;
  #isStopped = false;

  /**
   * @param isOpen  the view is still there; when it is not, the count ends silently
   * @param tell    sends a `view.count`
   */
  constructor(
    container: Container,
    condition: Condition,
    index: Index,
    pace: Pace,
    isOpen: () => boolean,
    tell: (count: Omit<ViewCount, 'view'>) => void,
  ) {
    this.#container = container;
    this.#condition = condition;
    this.#index = index;
    this.#pace = pace;
    this.#isOpen = isOpen;
    this.#tell = tell;
  }

  get #isDone(): boolean {
    return this.#index.done && this.#at >= this.#container.count;
  }

  /** Tells the first count before it returns. */
  async run(): Promise<void> {
    this.#startedAt = performance.now();
    if (this.#pace.startsAtOnce) this.#testSome();
    this.#report();
    while (!this.#isDone) {
      const isWaiting = this.#at >= this.#index.records;
      await (isWaiting ? this.#index.next(new AbortController().signal) : this.#pace.next());
      if (this.#isStopped || !this.#isOpen()) return;
      this.#testSome();
      if (this.#isDone || this.#pace.mayTell(this.#toldAt)) this.#report();
    }
  }

  /** Does nothing when all is counted already. */
  stop(): void {
    if (this.#isStopped || this.#isDone) return;
    this.#isStopped = true;
    this.#report();
  }

  #testSome(): void {
    const { start, end } = this.#container;
    const last = Math.min(this.#at + this.#pace.records, this.#index.records);
    for (; this.#at < last; this.#at++) {
      const record = this.#container.record(this.#at);
      const isMatch = matches(this.#condition, record, this.#at);
      if (isMatch === null) this.#skipped += 1;
      if (!isMatch) continue;
      this.#matched += 1;
      if (record.valid === false) this.#broken += 1;
      const part = Math.floor(((record.at - start) / (end - start)) * DENSITY_PARTS);
      this.#ticks[part] = (this.#ticks[part] ?? 0) + 1;
    }
  }

  #report(): void {
    this.#toldAt = performance.now();
    const { start, end, count } = this.#container;
    const next = this.#at < count ? this.#container.record(this.#at).at : end;
    this.#tell({
      matched: this.#matched,
      checked: this.#at,
      total: this.#index.done ? count : null,
      share: this.#isDone ? 1 : (next - start) / (end - start),
      done: this.#isDone,
      ...(this.#isStopped && { cancelled: true }),
      skipped: this.#skipped,
      broken: this.#broken,
      elapsed: Math.round(this.#toldAt - this.#startedAt),
      ticks: this.#ticks,
    });
  }
}
