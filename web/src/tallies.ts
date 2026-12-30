// How many records of each open file match, also of files that are not in view (design of the
// simple view, section 7). One tally of the program counts them; what it has told is kept here.
// No DOM.
import type { FileId } from './protocol/index.ts';

/** Files that one tally takes. */
export const TALLY_FILES_MAX = 500;
/** So many filters keep their counts. While a search is typed, each pause makes another one. */
export const KEPT_FILTERS = 20;

/** What the program says of a file. */
export interface FileCount {
  readonly file: FileId;
  /** The change state that was counted. */
  readonly rev: number;
  readonly matched: number;
  /** What the matches take in the file. */
  readonly bytes: number;
  readonly checked: number;
  readonly done: boolean;
  /** It cannot be counted. The other numbers say nothing then. */
  readonly failed?: boolean;
}

export interface TallyCounts {
  readonly tally: number;
  readonly counts: readonly FileCount[];
  readonly done: boolean;
}

/** An open file, as the page knows it now. */
export interface Countable {
  readonly id: FileId;
  /** One that is an object has no records to count. */
  readonly isList: boolean;
  /** Its change state. */
  readonly rev: number;
  /** Another text when the file was read again or has grown. */
  readonly reading: string;
}

export interface TallyHost {
  /** Counts these files in this order, by what narrows the list now. `null`: it was refused. */
  open(files: readonly FileId[]): Promise<number | null>;
  close(tally: number): void;
  /** `of` and `all` can say something else. */
  changed(): void;
}

/** `matched` of one that is counting: so many were found so far. */
export type Says =
  | { readonly is: 'counting'; readonly matched: number }
  | { readonly is: 'known'; readonly matched: number; readonly bytes: number }
  | { readonly is: 'failed' };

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
  tally: number | null;
  /** What came before the answer. */
  readonly early: TallyCounts[];
}

const COUNTING: Says = { is: 'counting', matched: 0 };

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
   * what narrows the list, or `null` when nothing does.
   */
  look(key: string | null, files: readonly Countable[], inView: readonly FileId[]): void {
    this.#key = key;
    this.#files = new Map(files.map((file) => [file.id, file]));
    this.#tidy();
    const running = this.#running;
    if (running) running.files = running.files.filter((id) => this.#files.has(id));
    const viewed = new Set(inView);
    if (key !== null) {
      const wanted = this.#wanted(viewed);
      const isAsked = (id: FileId) => running?.key === key && running.files.includes(id);
      if (!wanted.every(isAsked) || this.#isLate(viewed)) this.#ask(key, wanted);
    }
    if (running && running === this.#running && running.key !== key) this.#end(running);
    this.#host.changed();
  }

  /** The files that are to be counted, in their order. */
  #wanted(inView: ReadonlySet<FileId>): FileId[] {
    const lists = [...this.#files.values()].filter(({ isList }) => isList).map(({ id }) => id);
    const first = lists.filter((id) => inView.has(id));
    const others = lists.filter((id) => !inView.has(id));
    return [...first, ...others].slice(0, TALLY_FILES_MAX).filter((id) => !this.#known(id));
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
    const running: Running = { key, files, begun: new Set(), tally: null, early: [] };
    this.#running = running;
    const connection = this.#connection;
    void this.#host.open(files).then((tally) => {
      if (tally === null || connection !== this.#connection) return;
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

  /** The newest count of a file, when it is of the file as it is now. */
  #count(id: FileId): FileCount | null {
    const file = this.#files.get(id);
    const kept = this.#kept.get(this.#key ?? '')?.get(id);
    return file && kept && kept.rev === file.rev && kept.reading === file.reading ? kept.count : null;
  }

  #known(id: FileId): boolean {
    const count = this.#count(id);
    return count !== null && (count.done || count.failed === true);
  }

  /** What the row of a file says. `null`: nothing, for nothing narrows the list or it is an object. */
  of(id: FileId): Says | null {
    if (this.#key === null || !this.#files.get(id)?.isList) return null;
    const count = this.#count(id);
    if (!count) return COUNTING;
    const { matched, bytes, failed, done } = count;
    if (failed) return { is: 'failed' };
    return done ? { is: 'known', matched, bytes } : { is: 'counting', matched };
  }

  /** What `All files` says: the sum over the lists that can be counted. */
  get all(): Says | null {
    const says = [...this.#files.keys()].flatMap((id) => this.of(id) ?? []);
    if (says.length === 0) return null;
    if (says.every(({ is }) => is === 'failed')) return { is: 'failed' };
    let [matched, bytes, isCounting] = [0, 0, false];
    for (const one of says) {
      if (one.is === 'failed') continue;
      matched += one.matched;
      if (one.is === 'known') bytes += one.bytes;
      else isCounting = true;
    }
    return isCounting ? { is: 'counting', matched } : { is: 'known', matched, bytes };
  }
}
