// How many records of each open file match, also of files that are not in view (design of the
// simple view, section 7). One tally of the program counts them; what it has told is kept here.
// No DOM.
import { TALLY_FILES_MAX } from './limits.ts';
import type { FileCount, FileId, TallyCounts, TallyId } from './protocol/index.ts';

/** So many filters keep their counts. While a search is typed, each pause makes another one. */
export const KEPT_FILTERS = 20;

/** An open file, as the page knows it now. */
export interface Countable {
  readonly id: FileId;
  /** Its change state. */
  readonly rev: number;
  /** Another text when the file was read again or has grown. */
  readonly reading: string;
}

export interface TallyHost {
  /** Counts these files in this order, by what narrows the list now. `null`: it was refused. */
  open(files: readonly FileId[]): Promise<TallyId | null>;
  close(tally: TallyId): void;
  /** `of` and `all` can say something else. */
  changed(): void;
}

/**
 * `counting`: more comes, and `matched` were found so far. `unknown`: nobody counts it, as those
 * behind the first 500 files, so nobody may wait for it.
 */
export type Says =
  | { readonly is: 'counting' | 'unknown'; readonly matched: number }
  | { readonly is: 'known'; readonly matched: number; readonly bytes: number }
  | { readonly is: 'failed' };

/** What some files say together. */
export interface Sum {
  readonly matched: number;
  /** The records that were tested. */
  readonly checked: number;
  /** All of them are counted, but for those that cannot be. */
  readonly isWhole: boolean;
  /** One cannot be counted: its row says why, and nobody knows a share. */
  readonly hasFailed: boolean;
  /** More comes. */
  readonly isCounting: boolean;
}

/** A count, and of which state of the file it is. */
interface Kept {
  readonly count: FileCount;
  readonly rev: number;
  readonly reading: string;
}

/** The newest tally that was asked for. */
interface Running {
  readonly key: string;
  /** In the order in which they are counted. One that is closed goes. */
  files: readonly FileId[];
  /** Those of which it has told something. */
  readonly begun: Set<FileId>;
  /** `null` until the answer is there. */
  tally: TallyId | null;
  /** What came before the answer. */
  readonly early: TallyCounts[];
  /** `ended`: what has no count yet gets none, but a change is followed. */
  state: 'counting' | 'ended' | 'refused';
}

export class Tallies {
  readonly #host: TallyHost;
  /** In the order of the list. */
  #files: ReadonlyMap<FileId, Countable> = new Map();
  #key: string | null = null;
  /** The counts by filter and file. The filter that was looked at last stands at the end. */
  readonly #kept = new Map<string, Map<FileId, Kept>>();
  #running: Running | null = null;
  /** Counts the connections. */
  #connection = 0;

  constructor(host: TallyHost) {
    this.#host = host;
  }

  /**
   * Asks for what is not known. To be called when one of these is another one. `key` is `keyOf` of
   * what narrows the list, or `null` when nothing does. `top`: the file of the first row.
   */
  look(
    key: string | null,
    files: readonly Countable[],
    inView: readonly FileId[],
    top: FileId | null = null,
  ): void {
    this.#key = key;
    this.#files = new Map(files.map((file) => [file.id, file]));
    this.#tidy();
    const running = this.#running;
    if (running) running.files = running.files.filter((id) => this.#files.has(id));
    const viewed = new Set(inView);
    if (key !== null) {
      const wanted = this.#wanted(viewed, top);
      const isAsked = (id: FileId) => running?.key === key && running.files.includes(id);
      if (!wanted.every(isAsked) || this.#isLate(viewed)) this.#ask(key, wanted);
    }
    if (running && running === this.#running && running.key !== key) this.#end(running);
    this.#host.changed();
  }

  /**
   * The files that are to be counted, in their order. Where the user is, rows are waited for: so those
   * in view are counted from there to the end, and then back from there.
   */
  #wanted(inView: ReadonlySet<FileId>, top: FileId | null): FileId[] {
    const all = [...this.#files.keys()];
    const before = new Set(top === null ? [] : all.slice(0, Math.max(0, all.indexOf(top))));
    const first = all.filter((id) => inView.has(id));
    const others = all.filter((id) => !inView.has(id));
    const counted = [...first, ...others].slice(0, TALLY_FILES_MAX);
    const isAbove = (id: FileId) => inView.has(id) && before.has(id);
    const above = counted.filter(isAbove).reverse();
    const below = counted.filter((id) => inView.has(id) && !isAbove(id));
    const rest = counted.filter((id) => !inView.has(id));
    return [...below, ...above, ...rest].filter((id) => !this.#known(id));
  }

  /** Whether a file in view waits while files are counted that are not. */
  #isLate(inView: ReadonlySet<FileId>): boolean {
    const running = this.#running;
    if (!running) return false;
    const waiting = running.files.filter((id) => !running.begun.has(id));
    const other = waiting.findIndex((id) => !inView.has(id));
    return other >= 0 && waiting.slice(other).some((id) => inView.has(id));
  }

  #ask(key: string, files: readonly FileId[]): void {
    const before = this.#running?.tally ?? null;
    const running: Running = {
      ...{ key, files, begun: new Set(), tally: null, early: [] },
      state: 'counting',
    };
    this.#running = running;
    const connection = this.#connection;
    void this.#host.open(files).then((tally) => {
      if (connection !== this.#connection) return;
      if (tally === null) {
        running.state = 'refused';
        // The program goes on with the one before, which nobody wants any more.
        if (before !== null) this.#host.close(before);
        if (this.#running === running) this.#host.changed();
        return;
      }
      running.tally = tally;
      if (this.#running === running) for (const told of running.early.splice(0)) this.told(told);
      // A newer tally ends this one by itself.
      else if (!this.#running) this.#host.close(tally);
    });
  }

  #end({ tally }: Running): void {
    this.#running = null;
    if (tally !== null) this.#host.close(tally);
  }

  /** The event `tally.counts`. */
  told(told: TallyCounts): void {
    const running = this.#running;
    if (!running) return;
    if (running.tally === null) {
      running.early.push(told);
      return;
    }
    if (told.tally !== running.tally) return;
    const kept = this.#kept.get(running.key);
    for (const count of told.counts) {
      const file = this.#files.get(count.file);
      if (!file) continue; // it was closed
      running.begun.add(count.file);
      const { rev, reading } = file;
      kept?.set(count.file, { count, rev: count.failed ? rev : count.rev, reading });
    }
    running.state = told.done ? 'ended' : 'counting';
    this.#host.changed();
  }

  /** The connection is gone, and the tally with it. The counts stay. */
  lost(): void {
    this.#connection += 1;
    this.#running = null;
  }

  /** Forgets files that were closed, and old filters. */
  #tidy(): void {
    if (this.#key !== null) {
      const counts = this.#kept.get(this.#key) ?? new Map<FileId, Kept>();
      this.#kept.delete(this.#key);
      this.#kept.set(this.#key, counts);
    }
    for (const [key, counts] of this.#kept) {
      if (this.#kept.size > KEPT_FILTERS) this.#kept.delete(key);
      for (const id of counts.keys()) if (!this.#files.has(id)) counts.delete(id);
    }
  }

  #keptOf(id: FileId): Kept | null {
    return this.#kept.get(this.#key ?? '')?.get(id) ?? null;
  }

  /**
   * The newest count of a file, when it is of the file as it is now. The number of a change state
   * only rises, and the page does not hear of each: a higher one is newer than what it knows.
   */
  #count(id: FileId): FileCount | null {
    const file = this.#files.get(id);
    const kept = this.#keptOf(id);
    return file && kept && kept.rev >= file.rev && kept.reading === file.reading ? kept.count : null;
  }

  /** Whether the tally that runs has still something to tell of a file. */
  #isComing(id: FileId): boolean {
    const running = this.#running;
    if (!running?.files.includes(id)) return false;
    // It follows the files that it has counted to their ends.
    return (
      running.state === 'counting' || (running.state === 'ended' && this.#keptOf(id)?.count.done === true)
    );
  }

  #known(id: FileId): boolean {
    const count = this.#count(id);
    return count !== null && (count.done || count.failed === true);
  }

  /** What the row of a file says. `null`: nothing, for nothing narrows the list. */
  of(id: FileId): Says | null {
    if (this.#key === null || !this.#files.has(id)) return null;
    const { matched = 0, bytes = 0, failed = false, done = false } = this.#count(id) ?? {};
    const isRefused = this.#running?.state === 'refused';
    if (failed || (isRefused && !done)) return { is: 'failed' };
    if (done) return { is: 'known', matched, bytes };
    return { is: this.#isComing(id) ? 'counting' : 'unknown', matched };
  }

  /** What `All files` says: the sum over the files that can be counted. */
  get all(): Says | null {
    const says = [...this.#files.keys()].flatMap((id) => this.of(id) ?? []);
    if (says.length === 0) return null;
    if (says.every(({ is }) => is === 'failed')) return { is: 'failed' };
    const counted = says.filter((one) => one.is !== 'failed');
    const matched = counted.reduce((sum, one) => sum + one.matched, 0);
    const open = counted.filter((one) => one.is !== 'known');
    if (open.length > 0)
      return { is: open.some(({ is }) => is === 'counting') ? 'counting' : 'unknown', matched };
    return {
      is: 'known',
      matched,
      bytes: counted.reduce((sum, one) => sum + ('bytes' in one ? one.bytes : 0), 0),
    };
  }

  /**
   * Some files together. `null`: nothing narrows the list, or none of them can be counted. `own`: what
   * the view of a file has counted to its end. It stands in for a tally that does not come.
   */
  sum(
    files: readonly FileId[],
    own: (id: FileId) => Pick<Sum, 'matched' | 'checked'> | null = () => null,
  ): Sum | null {
    const sum = { matched: 0, checked: 0, isWhole: true, hasFailed: false, isCounting: false };
    let isAny = false;
    for (const id of files) {
      const says = this.of(id);
      if (!says) continue;
      const isLost = says.is === 'failed' || says.is === 'unknown';
      const counted = isLost ? own(id) : null;
      if (counted) {
        sum.matched += counted.matched;
        sum.checked += counted.checked;
      } else if (says.is === 'failed') {
        sum.hasFailed = true;
        continue;
      } else {
        sum.matched += says.matched;
        sum.checked += this.#count(id)?.checked ?? 0;
        if (says.is !== 'known') sum.isWhole = false;
        if (says.is === 'counting') sum.isCounting = true;
      }
      isAny = true;
    }
    return isAny ? sum : null;
  }
}
