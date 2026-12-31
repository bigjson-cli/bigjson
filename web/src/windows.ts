// The window cache: the records around the place on screen, in the order of the
// server. It asks for more on the side to which the view moves, and forgets what
// is far away.
//
// All records in the cache are one stretch without a gap. A jump that lands
// elsewhere starts a new stretch.
//
// Under a filter only the records that match are here. The server may then search
// for long: an answer without records is `pending` until something is found, or
// `end` when every record that way was tested.
import type { Client, RequestError, WindowPart } from './client.ts';
import { keyOf } from './folds.ts';
import { UI_PREFETCH_SCREENS, UI_WINDOW_CACHE_RECORDS } from './limits.ts';
import type {
  ContainerPath,
  Direction,
  DocumentError,
  FileId,
  IndexProgress,
  Limits,
  Outline,
  RecordGetAnswer,
  RecordId,
  ValuePath,
  View,
  ViewRecord,
  WindowFrom,
} from './protocol/index.ts';

/** `pending`: not here yet; `changed` is called when it may be. */
export type Neighbour = ViewRecord | 'pending' | 'end';

/** The text of a record or a value that was opened. */
export type Opened =
  | { state: 'pending' }
  | { state: 'text'; text: string; bytes: number; cut: boolean }
  | { state: 'outline'; outline: Outline; bytes: number }
  | { state: 'failed'; error: RequestError };

/** The place is told to the server when it has not changed for this many milliseconds. */
const HINT_PAUSE = 200;

/** So many bytes beyond the records that are here are read at once, to have a short list as a whole. */
const READ_AT_ONCE = 16 * 1024 * 1024;

/** What is needed to ask by fraction before anything was on screen. */
export interface LastPlace {
  /** Where the place was, from 0 to 1. */
  fraction: number;
  /** The size of the file. It counts as the end of the container until that is known. */
  size: number;
}

/** One side of the stretch: above its first record (-1) or below its last (1). */
interface Edge {
  /** The container has no further record that way. */
  ended: boolean;
  /** The last request failed, and nothing has moved since. */
  blocked: boolean;
  /** Why it failed. */
  failure: RequestError | null;
  /** It had ended before a change that nobody here can place. That is told until a fetch knows more. */
  isUnsure: boolean;
  fetch: Running | null;
}

/** A `view.window` that is not finished. */
interface Running {
  stop(): void;
  checked: number;
  /** The server is searching: its last word had no record, and more are to come. */
  waits: boolean;
  /** How often the file had grown when it was asked for … */
  readonly growth: number;
  /** … and where it ended then. */
  readonly end: number;
  /** The newest change state that was known when it was asked for. */
  readonly rev: number;
}

interface Wish {
  from: WindowFrom;
  dir: Direction;
  found(record: ViewRecord | null): void;
}

interface Search extends Wish, Running {
  /** Nothing was found in the direction that was asked for. */
  isOtherWay: boolean;
  /** The records in the cache are out of date: none of them stays. */
  isFresh: boolean;
}

interface Opening {
  opened: Opened;
  /** Of the newest request. */
  stop: AbortController;
  /** The change state that `opened` shows. */
  rev: number;
  /** The record has changed since. The text stays until there is a new one. */
  isOld: boolean;
}

/** What a window or a search does with what comes. */
interface Reader {
  /** `isOld`: the file has grown since the request. */
  part(part: WindowPart, isOld: boolean): void;
  /** The answer shows an older change state than this tab knows of, so it has to be asked for again. */
  stale(): void;
  failed(error: RequestError): void;
}

const nothing = () => {};
/** The longest line end. It is no part of a record. */
const LINE_END = 2;
const opposite = (dir: Direction): Direction => (dir === 1 ? -1 : 1);
const noEdge = (): Edge => ({ ended: false, blocked: false, failure: null, isUnsure: false, fetch: null });
/** It is not in the file. Such a record never has a number, also when it was marked deleted. */
const isNew = ({ number, estimate, state }: ViewRecord) =>
  state === 'inserted' || (state === 'deleted' && number === null && estimate === undefined);
/** The index had not reached the record yet, or not its end: the number or the size is missing. */
const isIncomplete = (record: ViewRecord) =>
  (record.number === null || record.bytes === null) && !isNew(record);

/** Whether a record may be the last line of a file that ended there. Then its line may go on. */
const reaches = ({ at, bytes }: ViewRecord, end: number) => bytes === null || at + bytes + LINE_END >= end;

export class Windows {
  /** With `records` and `end` filled in as soon as they are known. */
  readonly view: View;
  readonly #client: Client;
  readonly #file: FileId;
  readonly #container: ContainerPath;
  readonly #limits: Limits;
  readonly #size: number;
  readonly #isFiltered: boolean;
  /** The view is closed, or its connection is gone and the view with it. */
  #isOver = false;
  readonly #running = new Set<Running>();
  readonly #unsubscribe: (() => void)[];

  /** The stretch of records, and the position of each in it. */
  #records: ViewRecord[] = [];
  #positions = new Map<RecordId, number>();
  readonly #edges: Record<Direction, Edge> = { 1: noEdge(), [-1]: noEdge() };
  /** How often the file grew, or its end became known, since the view was opened. */
  #growth = 0;
  /** The fetch that reads the end again, and where it begins, until its first records are there. */
  #rereading: { fetch: Running; at: number } | null = null;
  #syntaxError: DocumentError | null = null;

  #search: Search | null = null;
  #nextSearch: Wish | null = null;
  /** Set while the user has stopped the search: the records that it had tested. */
  #stopped: number | null = null;
  /** From where on the file grew while the search was stopped, so that it has to be read again. */
  #missed: number | null = null;
  /** A record outside the cache that `next` has looked for. */
  #lookedFor: RecordId | null = null;

  #screen: { top: RecordId; bottom: RecordId } | null = null;
  /** The record that was asked for last, for when nothing is on screen yet. */
  #cursor: RecordId | null = null;
  #fraction: number;
  #hinted: RecordId | null = null;
  /** What was to be kept then, … */
  #hintedKeep = '';
  /** … and what the server knows. */
  #toldKeep = '';
  /** The record at the top that the server was told last. After a save it says where that is. */
  told: RecordId | null = null;
  /** Gives the records whose new ids are wanted after a save. */
  keeping: () => readonly RecordId[] = () => [];
  #hintTimer: ReturnType<typeof setTimeout> | undefined;

  /** The newest change state that is known here, from an event or from an answer. */
  #rev = 0;
  /** That of the first answer, of the last one, and of the last that brought each record. */
  #first: number | undefined;
  #answered: number | undefined;
  readonly #seen = new Map<RecordId, number>();
  /**
   * The records are of an older one. Those that were touched since, as far as that is known;
   * `null`: any. The part on the screen is asked for again when the view looks at it.
   */
  #outdated: { touched: Set<RecordId> | null } | null = null;
  /** The fetch that brings that part, until its first records are there. */
  #renewal: Running | null = null;
  #whole = false;
  readonly #openings = new Map<RecordId, Map<string, Opening>>();
  /** What opening a record has told about it. A later window does not know it. */
  readonly #checks = new Map<RecordId, Pick<ViewRecord, 'valid' | 'reason'>>();

  readonly #changeListeners = new Set<() => void>();
  readonly #failureListeners = new Set<(error: RequestError) => void>();

  /**
   * @param last        the place where the container was left, if it was open before
   * @param isFiltered  the view has a filter: not every record of the container is in it
   */
  constructor(
    client: Client,
    file: FileId,
    container: ContainerPath,
    view: View,
    limits: Limits,
    last: LastPlace = { fraction: 0, size: 0 },
    isFiltered = false,
  ) {
    this.#client = client;
    this.#file = file;
    this.#container = container;
    this.view = { ...view };
    this.#limits = limits;
    this.#size = last.size;
    this.#fraction = last.fraction;
    this.#isFiltered = isFiltered;
    this.#unsubscribe = [
      client.on('index.progress', (event) => this.#indexed(event)),
      client.onState((state) => {
        if (state !== 'open') this.#end();
      }),
    ];
  }

  /** The error row after the last record. `null` until its place was reached. */
  get syntaxError(): DocumentError | null {
    return this.#syntaxError;
  }

  /** The number of records that were tested for the request that runs now. 0 without a spec. */
  get checked(): number {
    const running = this.#search ?? this.#edges[1].fetch ?? this.#edges[-1].fetch;
    return running?.checked ?? 0;
  }

  /** A search, or a window that waits for more, has found nothing yet. */
  get searching(): boolean {
    return [this.#search, this.#edges[1].fetch, this.#edges[-1].fetch].some((running) => running?.waits);
  }

  /**
   * `null`, or how many records were tested when the user stopped the search. Nothing
   * is asked for beyond the records that are here, until `seek`, `searchOn`, or `moved`.
   */
  get stopped(): number | null {
    return this.#stopped;
  }

  /** Ends the search and every window that waits for more, with `cancel`. */
  stopSearching(): void {
    const running = this.#search ?? this.#edges[1].fetch ?? this.#edges[-1].fetch;
    if (!this.#isFiltered || !running) return;
    this.#stopped = running.checked;
    this.#search?.stop();
    this.#search = null;
    this.#nextSearch = null;
    if (this.#rereading) this.#miss(this.#rereading.at);
    this.#rereading = null;
    for (const edge of Object.values(this.#edges)) this.#stopEdge(edge);
    this.#changed();
  }

  searchOn(): void {
    if (this.#stopped === null) return;
    this.#lookedFor = null;
    this.#unstop();
    this.#changed();
  }

  /** The user has moved: a stopped search is taken up with the next request. */
  moved(): void {
    this.#unstop();
  }

  #miss(from: number): void {
    this.#missed = Math.min(from, this.#missed ?? from);
  }

  #unstop(): void {
    if (this.#stopped === null) return;
    this.#stopped = null;
    this.#unblock();
    const missed = this.#missed;
    this.#missed = null;
    if (missed !== null) this.#readEndAgain(missed);
  }

  // ------------------------------------------------------------------- changes

  /** The newest change state that is known here. */
  get rev(): number {
    return this.#rev;
  }

  /** The records are of an older state, and stay until the new ones are there. */
  get isOutdated(): boolean {
    return this.#outdated !== null;
  }

  /** No record is here, and none is looked for. */
  get isEmpty(): boolean {
    return this.#records.length === 0 && !this.#search;
  }

  /**
   * Records are other ones since `rev`: these, or any. The rows stay until the new ones are
   * there. Answers of an older state are dropped, and what was asked is asked again.
   */
  refresh(rev: number, touched: readonly RecordId[] | null): void {
    // An answer can have told of this state before: then all of it was asked for again.
    if (rev <= this.#rev) return;
    this.#rev = rev;
    if (this.#isOver || touched?.length === 0) return;
    this.#outdate(touched);
  }

  #outdate(touched: readonly RecordId[] | null): void {
    this.#outdateOpenings(touched);
    const isEmpty = this.#records.length === 0;
    const before = this.#outdated;
    if (!isEmpty) {
      // One that is not here can be a new one, and stand anywhere. So these are never more than
      // the records of the cache, however long nobody looks.
      const isAny = before?.touched === null || !touched?.every((id) => this.#positions.has(id));
      const all = before?.touched ?? new Set();
      for (const id of isAny ? [] : (touched ?? [])) all.add(id);
      this.#outdated = { touched: isAny ? null : all };
    }
    this.#rereading = null;
    for (const edge of Object.values(this.#edges)) {
      this.#stopEdge(edge);
      // Where nothing matched, something may now. Otherwise the end is told until more is known.
      if (isEmpty) edge.ended = false;
    }
    this.#unblock();
    this.#changed();
  }

  #outdateOpenings(touched: readonly RecordId[] | null): void {
    for (const id of touched ?? [...this.#openings.keys()]) {
      for (const opening of this.#openings.get(id)?.values() ?? []) {
        if (opening.rev < this.#rev) opening.isOld = true;
      }
    }
    if (touched) for (const id of touched) this.#checks.delete(id);
    else this.#checks.clear();
  }

  /** Where to begin, and whether the records above that are right. */
  #partToRenew(): { from: ViewRecord; keepsAbove: boolean } {
    const touched = this.#outdated?.touched ?? null;
    const [top, bottom] = this.#kept();
    let first = top;
    let keepsAbove = false;
    // A record that is not here can be a new one, and stand anywhere between the others.
    if (touched && [...touched].every((id) => this.#positions.has(id))) {
      const highest = Math.min(top, ...[...touched].map((id) => this.#positions.get(id) ?? 0));
      // The window has to reach the end of the screen.
      if (bottom - highest < this.#limits.windowRecords) {
        first = highest;
        keepsAbove = true;
      }
    }
    // A new record can be gone. One of the file is always known.
    const inFile = this.#records.slice(0, first + 1).findLast((record) => !isNew(record));
    return { from: inFile ?? (this.#records[first] as ViewRecord), keepsAbove };
  }

  /** Asks for the part on the screen again, in one window. What is beside it follows as after a jump. */
  #renew(): void {
    const edge = this.#edges[1];
    if (!this.#outdated || this.#renewal || edge.blocked || this.#isOver || this.#records.length === 0)
      return;
    const { from, keepsAbove } = this.#partToRenew();
    const all = this.#limits.windowRecords;
    // The user has stopped the search: no more than what is here.
    const isStopped = this.#stopped !== null;
    const here = this.#records.length - (this.#positions.get(from.id) ?? 0);
    const fetch = this.#ask({ id: from.id }, 1, isStopped ? Math.min(all, here) : all, true, {
      part: (part) => {
        if (edge.fetch !== fetch) return;
        const isFound = part.records.length > 0 || part.end !== 'pending';
        if (this.#renewal === fetch && isFound) this.#takeRenewed(from.id, keepsAbove, part.records);
        if (isStopped && part.end === 'pending') {
          fetch.stop();
          edge.fetch = null;
          // Nothing at once: the rows stay as they are until the user goes on.
          if (!isFound) edge.blocked = true;
          this.#renewal = null;
          if (isFound) this.#changed();
        } else if (edge.fetch === fetch) {
          this.#extend(1, fetch, part);
        } else {
          this.#changed(); // no record is left
        }
      },
      stale: () => {
        if (edge.fetch !== fetch) return;
        this.#stopEdge(edge);
        this.#renew();
      },
      failed: (error) => this.#fetchFailed(1, fetch, error),
    });
    edge.fetch = fetch;
    this.#renewal = fetch;
  }

  #takeRenewed(from: RecordId, keepsAbove: boolean, read: ViewRecord[]): void {
    const at = this.#positions.get(from) ?? 0;
    this.#outdated = null;
    this.#renewal = null;
    this.#edges[1].ended = false;
    const above = this.#edges[-1];
    if (!keepsAbove) {
      above.ended = above.ended && at === 0;
      above.isUnsure = above.ended;
    }
    this.#setRecords([...(keepsAbove ? this.#records.slice(0, at) : []), ...this.#taken(read)]);
    this.#checkComplete(read);
    if (above.isUnsure) this.#fetch(-1);
  }

  /** What has not changed stays the same object: then nothing is drawn again for it. */
  #taken(read: readonly ViewRecord[]): ViewRecord[] {
    return read.map((one) => {
      const record = this.#withCheck(one);
      const before = this.record(record.id);
      return before && JSON.stringify(before) === JSON.stringify(record) ? before : record;
    });
  }

  #stopEdge(edge: Edge): void {
    edge.fetch?.stop();
    if (edge.fetch === this.#renewal) this.#renewal = null;
    edge.fetch = null;
  }

  /** A record that is in the cache. */
  record(id: RecordId): ViewRecord | null {
    const position = this.#positions.get(id);
    return position === undefined ? null : (this.#records[position] ?? null);
  }

  /**
   * The record beside another one, in the order of the server. Asks for it when it
   * is not here. For a record that the server no longer knows it stays `pending`;
   * `record` then gives `null` for it, and only `seek` leads on.
   */
  next(id: RecordId, dir: Direction): Neighbour {
    const position = this.#positions.get(id);
    if (position === undefined) {
      if (!this.#isOver && this.#stopped === null && !this.#search && this.#lookedFor !== id) {
        this.#start({ from: { id }, dir, found: nothing });
        this.#lookedFor = id;
      }
      return 'pending';
    }
    this.#cursor = id;
    const neighbour = this.#records[position + dir];
    if (neighbour) return neighbour;
    if (this.#edges[dir].ended) return 'end';
    this.#fetch(dir);
    return 'pending';
  }

  // ------------------------------------------------------------------ searches

  /**
   * Looks for a record. Only one search runs. A new one replaces one that waits;
   * one with a fraction that is on its way is finished first, and then only the
   * newest is sent. `found` gets `null` when the container has no records, or none
   * that match; when that is known already, it is called before this returns.
   */
  seek(from: WindowFrom, dir: Direction, found: (record: ViewRecord | null) => void): void {
    if (this.#isOver) return;
    if (this.#hasNoMatch) {
      found(null);
      return;
    }
    this.#unblock();
    this.#unstop();
    const wish = { from, dir, found };
    const search = this.#search;
    // One that waits for the index may wait for minutes.
    if (search && 'fraction' in search.from && !search.waits) {
      this.#nextSearch = wish;
      return;
    }
    search?.stop();
    this.#start(wish);
  }

  /** Every record was tested, and none matches. The container itself may still grow. */
  get #hasNoMatch(): boolean {
    const isAllTested = this.#edges[1].ended && this.#edges[-1].ended;
    return this.#isFiltered && isAllTested && this.#records.length === 0 && !this.#search;
  }

  /** Ends the running search, with `cancel` if it was sent. */
  stopSeek(): void {
    if (!this.#search) return;
    this.#search.stop();
    this.#search = null;
    this.#nextSearch = null;
    this.#changed();
  }

  /**
   * All records of the list, when each of them is here. `null`: some are not. When only a few are
   * missing they are asked for, and `onChange` tells when they are there.
   */
  get all(): readonly ViewRecord[] | null {
    if (this.#edges[1].ended && this.#edges[-1].ended) return this.#records;
    if (this.#records.length > 0) for (const dir of [1, -1] as const) this.#completeShort(dir);
    return null;
  }

  #completeShort(dir: Direction): void {
    if (this.#edges[dir].ended || this.#outdated) return;
    const { records, start } = this.view;
    const { windowRecords } = this.#limits;
    const here = this.#records.length;
    if (this.#isFiltered) {
      // Nobody knows how many there are: only the other end tells that the list is short.
      if (!this.#edges[opposite(dir)].ended || here > windowRecords) return;
    } else if (dir === -1 && this.#edges[1].ended && this.#records[0]?.number === 1) {
      // Only new records can stand above it.
    } else if (records === null || records > 2 * windowRecords) return;
    // One line of each record is small. Whole texts, and what a filter reads, are not.
    const outer = this.#records.at(dir === 1 ? -1 : 0) as ViewRecord;
    const beyond = dir === 1 ? this.#endOfFile - outer.at : outer.at - start;
    if ((this.#isFiltered || this.#whole) && beyond > READ_AT_ONCE) return;
    this.#fetch(dir);
  }

  /** Whether a search runs. */
  get seeking(): boolean {
    return this.#search !== null;
  }

  #start(wish: Wish, options: Partial<Pick<Search, 'isOtherWay' | 'isFresh' | 'growth'>> = {}): void {
    const search: Search = {
      ...wish,
      isOtherWay: false,
      isFresh: false,
      growth: this.#growth,
      rev: this.#rev,
      end: this.#endOfFile,
      ...options,
      waits: false,
      checked: 0,
      stop: nothing,
    };
    this.#search = search;
    let fetch: Running | null = null; // set when a record was found and more are to come
    const sent = this.#ask(wish.from, wish.dir, this.#limits.windowRecords, true, {
      part: (part) => {
        if (fetch) this.#extend(wish.dir, fetch, part);
        else if (this.#search === search) fetch = this.#searched(search, part);
      },
      stale: () => {
        if (fetch) this.#fetchAgain(wish.dir, fetch);
        else if (this.#search !== search) return;
        else if (this.#nextSearch) this.#startNext();
        // What was said of the way that was asked for first is out of date, too.
        else
          this.#start(
            { ...wish, dir: search.isOtherWay ? opposite(wish.dir) : wish.dir },
            { isFresh: search.isFresh },
          );
      },
      failed: (error) => {
        if (fetch) this.#fetchFailed(wish.dir, fetch, error);
        else if (this.#search === search) this.#searchFailed(search, error);
      },
    });
    search.stop = sent.stop;
  }

  /** Reads the answer to a search. Gives what still runs after a record was found. */
  #searched(search: Search, part: WindowPart): Running | null {
    const { dir, isOtherWay, isFresh, growth, rev } = search;
    const { records, end } = part;
    search.checked = part.checked;
    search.waits = end === 'pending' && records.length === 0;
    if (this.#nextSearch) {
      search.stop();
      this.#startNext();
      return null;
    }
    if (search.waits) {
      this.#changed();
      return null;
    }
    if (part.syntaxError) this.#syntaxError = part.syntaxError;
    if (records.length === 0 && !isOtherWay && this.view.records !== 0) {
      this.#start({ ...search, dir: opposite(dir) }, { isOtherWay: true, isFresh, growth });
      return null;
    }

    this.#search = null;
    if (isFresh || this.#outdated || records.length === 0) this.#keepOnly(records);
    /** Since the search began, nothing can have come the way in which nothing was found. */
    const isCertain = growth === this.#growth && rev === this.#rev;
    const found = (dir === 1 ? records[0] : records.at(-1)) ?? null;
    let fetch: Running | null = null;
    if (found) {
      const isAtEdge = this.#merge(records, dir, end === 'end');
      if (end === 'pending' && isAtEdge) {
        fetch = { ...search, checked: part.checked };
        this.#stopEdge(this.#edges[dir]);
        this.#edges[dir].fetch = fetch;
      } else {
        search.stop();
      }
      // Nothing was found the way that was asked for, so there is nothing beyond this one.
      const outermost = dir === 1 ? this.#records[0] : this.#records.at(-1);
      if (isOtherWay && outermost?.id === found.id) {
        // Unless the file has grown since the search began: below there may be something now.
        // And a fraction may lead to another record by now, with some above it.
        const isSure = dir === 1 ? 'id' in search.from && rev === this.#rev : isCertain;
        this.#edges[opposite(dir)].ended = isSure;
      }
      this.#cursor = found.id;
      this.#fraction = this.#fractionOf(found);
      this.#trim();
    } else {
      this.#edges[1].ended = isCertain;
      this.#edges[-1].ended = true;
    }
    search.found(found);
    this.#changed();
    return fetch;
  }

  #searchFailed(search: Search, error: RequestError): void {
    this.#search = null;
    if (error.code === 'bad_id' && 'id' in search.from && !this.#nextSearch) {
      this.#start({ ...search, from: { fraction: this.#fraction } }, { isFresh: true });
      return;
    }
    if (error.code !== 'cancelled' && error.code !== 'bad_id') {
      this.#block(1, error);
      this.#block(-1, error);
      this.#report(error);
    }
    this.#startNext();
    this.#changed(); // `seeking` is another one now
  }

  #startNext(): void {
    const wish = this.#nextSearch;
    this.#nextSearch = null;
    if (wish) this.#start(wish);
  }

  /** The server does not know a record of the cache any more. */
  #askByFraction(): void {
    if (this.#search) return;
    this.#start({ from: { fraction: this.#fraction }, dir: 1, found: nothing }, { isFresh: true });
  }

  // ------------------------------------------------------- what is on screen

  /** Tells what is on screen. Fetches ahead, forgets far records, and sends `view.hint`. */
  look(top: RecordId, bottom: RecordId, dir: Direction): void {
    if (this.#screen?.top !== top || this.#screen.bottom !== bottom) this.#unblock();
    this.#screen = { top, bottom };
    this.#hint(top);
    this.#renew();
    const first = this.#positions.get(top);
    const last = this.#positions.get(bottom);
    if (first === undefined || last === undefined) return;
    this.#fraction = this.#fractionOf(this.#records[first] as ViewRecord);
    const left = dir === 1 ? this.#records.length - 1 - last : first;
    if (left < UI_PREFETCH_SCREENS * (last - first + 1)) this.#fetch(dir);
  }

  /** Asks for whole texts from now on (records start open), or for one-line texts. */
  setWhole(whole: boolean): void {
    this.#whole = whole;
  }

  /** The end of the container, or of the file as long as that is not known. */
  get #endOfFile(): number {
    return this.view.end ?? this.#size;
  }

  /** The place of a record in the bytes of the container, from 0 to 1. */
  #fractionOf({ at }: ViewRecord): number {
    const { start } = this.view;
    const length = this.#endOfFile - start;
    return length > 0 ? Math.min(1, Math.max(0, (at - start) / length)) : 0;
  }

  #hint(top: RecordId): void {
    if (this.#isOver) return;
    const keep = this.#keep().join(' ');
    // The session can have told another record meanwhile: that to which a jump by id was to lead.
    const known = this.#hintTimer === undefined ? this.told : this.#hinted;
    if (top === known && keep === this.#hintedKeep) return;
    this.#hinted = top;
    this.#hintedKeep = keep;
    clearTimeout(this.#hintTimer);
    this.#hintTimer = setTimeout(() => this.#sendHint(), HINT_PAUSE);
  }

  #keep(): readonly RecordId[] {
    return this.keeping().slice(0, this.#limits.keepIds);
  }

  /** Tells the server at once what it does not know yet: a save has begun. */
  hintNow(): void {
    const top = this.#screen?.top ?? this.told;
    if (this.#isOver || (top === this.told && this.#keep().join(' ') === this.#toldKeep)) return;
    this.#hinted = top;
    this.#sendHint();
  }

  #sendHint(): void {
    clearTimeout(this.#hintTimer);
    this.#hintTimer = undefined;
    const anchor = this.#hinted;
    const keep = [...this.#keep()];
    const isNew = keep.join(' ') !== this.#toldKeep;
    this.#hintedKeep = keep.join(' ');
    this.#toldKeep = this.#hintedKeep;
    this.told = anchor;
    const fields = { view: this.view.id, anchor, ...(isNew && { keep }) };
    this.#client.request('view.hint', fields).catch((error: RequestError) => {
      // The view is gone. No window may be asked for soon, so it is told here.
      if (error.code === 'not_open') this.#report(error);
    });
  }

  // ------------------------------------------------------------ opened records

  /**
   * The text to unfold. Asks for it once when the one-line text was cut. `path` opens a stub.
   * When the answer arrives and the record in the cache has `valid: null`, its `valid` is set from
   * the answer, and its `reason` when the answer says `false`; then `onChange` is called. A `valid`
   * that is not `null` is never overwritten: in a schema check `reason` holds the first violation.
   */
  opened(id: RecordId, path: ValuePath = []): Opened {
    const record = this.record(id);
    if (record && !record.cut && path.length === 0) {
      return { state: 'text', text: record.text, bytes: record.bytes ?? record.text.length, cut: false };
    }
    const known = this.#openings.get(id)?.get(keyOf(path));
    if (known) {
      if (known.isOld && !this.#isOver) this.#openAgain(id, path, known);
      return known.opened;
    }
    const opening: Opening = {
      ...{ opened: { state: 'pending' }, stop: new AbortController(), rev: -1, isOld: false },
    };
    if (this.#isOver) return opening.opened;
    let ofRecord = this.#openings.get(id);
    if (!ofRecord) {
      ofRecord = new Map();
      this.#openings.set(id, ofRecord);
    }
    ofRecord.set(keyOf(path), opening);
    this.#open(id, path, opening);
    return opening.opened;
  }

  /** As `opened`, but nothing is asked for. `null`: it was not opened. */
  openedNow(id: RecordId, path: ValuePath = []): Opened | null {
    const record = this.record(id);
    if (record && !record.cut && path.length === 0) return this.opened(id);
    return this.#openings.get(id)?.get(keyOf(path))?.opened ?? null;
  }

  #openAgain(id: RecordId, path: ValuePath, opening: Opening): void {
    opening.stop.abort();
    opening.stop = new AbortController();
    opening.isOld = false;
    this.#open(id, path, opening);
  }

  /** Cancels the reading of a large record. The next `opened` asks again, also after a failure. */
  stopOpening(id: RecordId): void {
    for (const [key, { opened, stop }] of this.#openings.get(id) ?? []) {
      if (opened.state !== 'pending' && opened.state !== 'failed') continue;
      stop.abort();
      this.#openings.get(id)?.delete(key);
    }
  }

  async #open(id: RecordId, path: ValuePath, opening: Opening): Promise<void> {
    const fields = {
      file: this.#file,
      container: this.#container,
      record: id,
      ...(path.length > 0 && { path }),
    };
    const { stop } = opening;
    const isWanted = () => this.#openings.get(id)?.get(keyOf(path)) === opening && opening.stop === stop;
    try {
      const answer = await this.#client.request('record.get', fields, stop.signal);
      if (!isWanted()) return;
      if (opening.isOld && answer.rev < this.#rev) {
        this.#changed(); // who shows it asks again
        return;
      }
      opening.isOld = false;
      opening.rev = answer.rev;
      const { bytes } = answer;
      opening.opened =
        'outline' in answer
          ? { state: 'outline', outline: answer.outline, bytes }
          : { state: 'text', text: answer.text, bytes, cut: answer.cut ?? false };
      this.#noteCheck(id, answer);
    } catch (error) {
      if (!isWanted()) return;
      const { code } = error as RequestError;
      if (code === 'cancelled' || code === 'disconnected') this.#openings.get(id)?.delete(keyOf(path));
      else opening.opened = { state: 'failed', error: error as RequestError };
    }
    this.#changed();
  }

  /** Opening a large record is what checks it. */
  #noteCheck(id: RecordId, { valid, reason }: RecordGetAnswer): void {
    if (valid === null) return;
    this.#checks.set(id, { valid, ...(!valid && reason !== undefined && { reason }) });
    const position = this.#positions.get(id);
    if (position !== undefined) {
      this.#records[position] = this.#withCheck(this.#records[position] as ViewRecord);
    }
  }

  #withCheck(record: ViewRecord): ViewRecord {
    return record.valid === null ? { ...record, ...this.#checks.get(record.id) } : record;
  }

  #forgetOpened(id: RecordId): void {
    for (const { stop } of this.#openings.get(id)?.values() ?? []) stop.abort();
    this.#openings.delete(id);
  }

  // --------------------------------------------------------------- the stretch

  /**
   * The change state of the answer that brought a record, or else of the last answer of this view.
   * A view ends when the file is read again or saved, so all its answers are of one file: this number
   * tells the server which one the user has seen. `rev` does not, as events raise it, too.
   */
  seenRev(id: RecordId): number | undefined {
    return this.#seen.get(id) ?? this.#answered;
  }

  /** Whether a record that was seen in this state is one of the file that this view shows. */
  isOfThis(rev: number): boolean {
    return this.#first !== undefined && rev >= this.#first;
  }

  /**
   * The records above one that is here, from the nearest on, at most so many. `isAll`: there are no
   * others in the list. `null`: it is not here.
   */
  above(id: RecordId, most: number): { ids: RecordId[]; isAll: boolean } | null {
    const at = this.#positions.get(id);
    if (at === undefined) return null;
    const from = Math.max(0, at - most);
    const ids = this.#records.slice(from, at).map((record) => record.id);
    const { ended, isUnsure } = this.#edges[-1];
    // Under a filter there can be others that it hides. Above the first one there is nothing, also
    // when nobody has asked for it yet.
    const isTop = this.#records[0]?.number === 1 || (ended && !isUnsure && !this.#isFiltered);
    return { ids: ids.reverse(), isAll: from === 0 && isTop };
  }

  #setRecords(records: ViewRecord[]): void {
    const before = this.#records;
    this.#records = records;
    this.#positions = new Map(records.map(({ id }, position) => [id, position]));
    for (const { id } of before) {
      if (this.#positions.has(id)) continue;
      this.#forgetOpened(id);
      this.#seen.delete(id);
    }
    if (records.length === 0) {
      this.#resetEdge(1);
      this.#resetEdge(-1);
    }
  }

  /** Before these are the new stretch. What was opened of them stays. */
  #keepOnly(records: readonly ViewRecord[]): void {
    this.#outdated = null;
    this.#resetEdge(1);
    this.#resetEdge(-1);
    const ids = new Set(records.map(({ id }) => id));
    this.#setRecords(this.#records.filter(({ id }) => ids.has(id)));
  }

  /**
   * Puts a window into the stretch. If the two have no record in common, the window
   * is the new stretch. Says whether the window now is the edge towards `dir`.
   */
  #merge(window: ViewRecord[], dir: Direction, isEnd: boolean): boolean {
    const records = this.#taken(window);
    const first = this.#positions.get((records[0] as ViewRecord).id);
    const last = this.#positions.get((records.at(-1) as ViewRecord).id);
    const above = first === undefined ? [] : this.#records.slice(0, first);
    const below = last === undefined ? [] : this.#records.slice(last + 1);
    if (first === undefined) this.#resetEdge(-1);
    if (last === undefined) this.#resetEdge(1);
    this.#setRecords([...above, ...records, ...below]);
    const isAtEdge = (dir === 1 ? below : above).length === 0;
    if (isEnd && isAtEdge) this.#edges[dir].ended = true;
    this.#checkComplete(records);
    return isAtEdge;
  }

  #resetEdge(dir: Direction): void {
    this.#stopEdge(this.#edges[dir]);
    Object.assign(this.#edges[dir], noEdge());
  }

  #block(dir: Direction, error: RequestError): void {
    this.#edges[dir].blocked = true;
    this.#edges[dir].failure = error;
  }

  /**
   * Why the records beyond the last one that is here could not be read that way. `null`: they could,
   * nobody has asked, they are asked for again, or the view has gone and another one will come.
   */
  failure(dir: Direction): RequestError | null {
    const { failure } = this.#edges[dir];
    const hasGone = failure?.code === 'not_open' || failure?.code === 'disconnected';
    return hasGone ? null : failure;
  }

  /** What has failed is asked for again as soon as somebody needs it. */
  retry(): void {
    this.#unblock();
  }

  #unblock(): void {
    for (const edge of Object.values(this.#edges)) {
      edge.blocked = false;
      edge.failure = null;
    }
    this.#lookedFor = null;
  }

  /** Asks for the records beyond an edge, unless that is under way or of no use. */
  #fetch(dir: Direction): void {
    const edge = this.#edges[dir];
    const from = dir === 1 ? this.#records.at(-1) : this.#records[0];
    if (this.#outdated) {
      this.#renew(); // nothing is put beside records of an older state
      return;
    }
    if (this.#isOver || !from || edge.fetch || edge.blocked || this.#stopped !== null) return;
    if (edge.ended && !edge.isUnsure) return;
    const fetch = this.#ask({ id: from.id }, dir, this.#limits.windowRecords, false, {
      part: (part) => this.#extend(dir, fetch, part),
      stale: () => this.#fetchAgain(dir, fetch),
      failed: (error) => this.#fetchFailed(dir, fetch, error),
    });
    edge.fetch = fetch;
  }

  #fetchAgain(dir: Direction, fetch: Running): void {
    const edge = this.#edges[dir];
    if (edge.fetch !== fetch) return;
    this.#stopEdge(edge);
    this.#fetch(dir);
  }

  /** Adds the records of a fetch at its edge. */
  #extend(dir: Direction, fetch: Running, part: WindowPart): void {
    const edge = this.#edges[dir];
    if (edge.fetch !== fetch) return;
    fetch.checked = part.checked;
    fetch.waits = part.end === 'pending' && part.records.length === 0;
    if (part.end !== 'pending') edge.fetch = null;
    if (edge.isUnsure && (part.records.length > 0 || part.end !== 'pending')) {
      edge.isUnsure = false;
      edge.ended = false;
    }
    if (part.end === 'end') edge.ended = true;
    // The server never does this. It would be asked again with every frame.
    if (part.end === null && part.records.length === 0) edge.blocked = true;
    if (part.syntaxError) this.#syntaxError = part.syntaxError;
    const records = part.records
      .filter(({ id }) => !this.#positions.has(id))
      .map((record) => this.#withCheck(record));
    this.#setRecords(dir === 1 ? [...this.#records, ...records] : [...records, ...this.#records]);
    this.#checkComplete(records);
    this.#trim();
    this.#changed();
  }

  #fetchFailed(dir: Direction, fetch: Running, error: RequestError): void {
    const edge = this.#edges[dir];
    if (edge.fetch !== fetch) return;
    this.#stopEdge(edge);
    if (error.code === 'bad_id') {
      this.#askByFraction();
      return;
    }
    if (error.code === 'cancelled') {
      edge.blocked = true;
      return;
    }
    this.#block(dir, error);
    this.#report(error);
  }

  /** The first and last position that must stay: the screen, or the place asked for last. */
  #kept(): [first: number, last: number] {
    const top = this.#positions.get(this.#screen?.top ?? '');
    const bottom = this.#positions.get(this.#screen?.bottom ?? '');
    if (top !== undefined && bottom !== undefined) return [top, bottom];
    const cursor = top ?? bottom ?? this.#positions.get(this.#cursor ?? '') ?? 0;
    return [cursor, cursor];
  }

  /** Forgets the records that are farthest from the screen. */
  #trim(): void {
    const over = this.#records.length - UI_WINDOW_CACHE_RECORDS;
    if (over <= 0) return;
    const [first, last] = this.#kept();
    const above = first;
    const below = this.#records.length - 1 - last;
    const fromTop = above > below ? Math.min(over, above) : Math.max(0, over - below);
    this.#cutTo(fromTop, this.#records.length - Math.min(below, over - fromTop));
  }

  /** Keeps only the records from `start` up to, but not with, `end`. */
  #cutTo(start: number, end: number): void {
    if (start > 0) this.#resetEdge(-1);
    if (end < this.#records.length) this.#resetEdge(1);
    this.#setRecords(this.#records.slice(start, end));
  }

  // ----------------------------------------------------------------- the index

  #indexed({ file, container, bytes, records, done }: IndexProgress): void {
    if (!done || file !== this.#file || keyOf(container) !== keyOf(this.#container)) return;
    const { view } = this;
    const end = view.start + bytes;
    if (view.records === records && view.end === end) return;
    const before = this.#endOfFile;
    view.records = records;
    view.end = end;
    this.#growth += 1;
    this.#completeRecords();
    this.#readEndAgain(before);
    this.#changed();
  }

  /** Asks again for the records on screen that lack a number or a size, and drops the others that do. */
  #completeRecords(): void {
    if (!this.#records.some(isIncomplete)) return;
    let [first, last] = this.#kept();
    if (!this.#screen) last = Math.min(this.#records.length, first + this.#limits.windowRecords) - 1;
    const isComplete = (position: number) => {
      const record = this.#records[position];
      return record !== undefined && !isIncomplete(record);
    };
    while (isComplete(first - 1)) first -= 1;
    while (isComplete(last + 1)) last += 1;
    this.#cutTo(first, last + 1);
    this.#askAgain();
  }

  /** The server may have made a window before it was done with the index. */
  #checkComplete(added: ViewRecord[]): void {
    if (this.view.records !== null && added.some(isIncomplete)) this.#askAgain();
  }

  /** @param before  the first incomplete record when it was asked last */
  #askAgain(before: RecordId | null = null): void {
    if (this.#outdated) return; // what comes in their place is looked at then
    const first = this.#records.find(isIncomplete);
    const last = this.#records.findLastIndex(isIncomplete);
    if (!first || first.id === before) return;
    const count = Math.min(this.#limits.windowRecords, last - (this.#positions.get(first.id) ?? 0) + 1);
    const again = this.#ask({ id: first.id }, 1, count, true, {
      part: ({ records, end }, isOld) => {
        if (isOld) {
          // It may hold an older text of the last record than the cache does.
          again.stop();
          this.#askAgain();
          return;
        }
        for (const record of records) {
          const position = this.#positions.get(record.id);
          if (position !== undefined) this.#records[position] = this.#withCheck(record);
        }
        this.#changed();
        if (end !== 'pending') this.#askAgain(first.id);
      },
      stale: () => this.#askAgain(),
      failed: (error) => this.#rereadFailed(error),
    });
  }

  /**
   * Text was added behind `end`: more records, or a longer last one. So the end that
   * was found is none any more, and what reached it is read again.
   */
  #readEndAgain(end: number): void {
    const edge = this.#edges[1];
    let from = edge.ended ? this.#records.at(-1) : undefined;
    edge.ended = false;
    if (this.#stopped !== null) {
      this.#miss(end);
      return;
    }
    // Not only the last one: an answer can bring records of the new part before the page
    // is told of it, and one from before that can put an older line back above them.
    for (let at = this.#records.length - 1; at >= 0; at--) {
      const record = this.#records[at] as ViewRecord;
      if (!reaches(record, end)) break;
      from = record;
    }
    if (from) this.#readAgainFrom(from);
  }

  /**
   * An answer to a request from before the file grew has come. What it says about the
   * end of the file may be out of date, and it may have put an older text into the cache.
   */
  #checkOldAnswer({ end }: Running, isEnd: boolean): void {
    if (this.#isOver) return;
    const last = this.#records.at(-1);
    if ((isEnd && this.#edges[1].ended) || (last && reaches(last, end))) this.#readEndAgain(end);
  }

  /**
   * Asks from a record on, itself included: its line may have become longer, and under a
   * filter it may then not match any more. The next match can be far away, so the answer
   * may come in parts.
   */
  #readAgainFrom(first: ViewRecord): void {
    if (this.#outdated) return; // all of it is read again
    const edge = this.#edges[1];
    // One that is on its way and begins here or above does this too. If the file has
    // grown since it was asked for, its answer is looked at again. So a file that grows
    // all the time is read all the same.
    if (edge.fetch && edge.fetch === this.#rereading?.fetch && this.#rereading.at <= first.at) return;
    edge.fetch?.stop(); // it would go on behind what is read again
    let isRead = false;
    const fetch = this.#ask({ id: first.id }, 1, this.#limits.windowRecords, true, {
      part: (part) => {
        if (edge.fetch !== fetch) return;
        // Records come in file order. So the first one tells whether `first` still is one.
        if (!isRead && (part.records.length > 0 || part.end !== 'pending')) {
          isRead = true;
          this.#rereading = null;
          this.#takeFrom(first, part.records);
        }
        // Without any record left the search is over, and the next `seek` begins anew.
        if (edge.fetch === fetch) this.#extend(1, fetch, part);
        else this.#changed();
      },
      stale: () => {
        if (edge.fetch !== fetch) return;
        this.#rereading = null;
        this.#stopEdge(edge);
        this.#readAgainFrom(first);
      },
      failed: (error) => {
        if (this.#rereading?.fetch === fetch) this.#rereading = null;
        this.#fetchFailed(1, fetch, error);
      },
    });
    edge.fetch = fetch;
    this.#rereading = { fetch, at: first.at };
  }

  /** A search that ended below may have taken the place of the fetch that reads again. */
  #goOnRereading(): void {
    if (!this.#rereading || this.#edges[1].fetch === this.#rereading.fetch) return;
    const { at } = this.#rereading;
    this.#rereading = null;
    const first = this.#records.find((record) => record.at >= at);
    if (first) this.#readAgainFrom(first);
  }

  /** Puts what was read in the place of a record and all below it. */
  #takeFrom({ id, at }: ViewRecord, read: ViewRecord[]): void {
    this.#forgetOpened(id);
    this.#checks.delete(id);
    // A search may have found the end meanwhile, but what is below goes now.
    this.#edges[1].ended = false;
    const above = this.#records.filter((record) => record.at < at);
    this.#setRecords([...above, ...read.map((record) => this.#withCheck(record))]);
    this.#checkComplete(read);
  }

  #rereadFailed(error: RequestError): void {
    if (error.code === 'bad_id') this.#askByFraction();
    else if (error.code !== 'cancelled') this.#report(error);
  }

  // ------------------------------------------------------ requests and listeners

  #ask(from: WindowFrom, dir: Direction, count: number, inclusive: boolean, on: Reader): Running {
    const running: Running = {
      stop: nothing,
      checked: 0,
      waits: false,
      growth: this.#growth,
      rev: this.#rev,
      end: this.#endOfFile,
    };
    if (this.#isOver) return running;
    const fields = { view: this.view.id, from, dir, count, inclusive, ...(this.#whole && { whole: true }) };
    const cancel = this.#client.window(fields, {
      part: (part) => {
        if (part.end !== 'pending') this.#running.delete(running);
        // An answer that is older than its request was asked for in vain: it would come again.
        if (part.rev < this.#rev && part.rev >= running.rev) {
          running.stop();
          on.stale();
          return;
        }
        const isOld = running.growth !== this.#growth;
        const isNews = part.rev > this.#rev;
        if (isNews) {
          this.#rev = part.rev;
          this.#outdateOpenings(null);
        }
        this.#first ??= part.rev;
        this.#answered = part.rev;
        on.part(part, isOld);
        for (const { id } of part.records) if (this.#positions.has(id)) this.#seen.set(id, part.rev);
        if (isNews) this.#outdateOthers(part.records);
        // First, because it may begin higher up than what this answer has brought.
        if (!this.#isOver) this.#goOnRereading();
        const hasNews = part.records.length > 0 || part.end !== 'pending';
        if (isOld && hasNews) this.#checkOldAnswer(running, dir === 1 && part.end === 'end');
      },
      failed: (error) => {
        this.#running.delete(running);
        on.failed(error);
      },
    });
    running.stop = () => {
      this.#running.delete(running);
      cancel();
    };
    this.#running.add(running);
    return running;
  }

  /**
   * An answer was faster than the event of its change state. All that it did not bring is older.
   * It counts for what stands here now: nobody may have waited for it any more.
   */
  #outdateOthers(read: readonly ViewRecord[]): void {
    if (this.#isOver) return;
    const newest = new Set(this.#taken(read));
    if (this.#records.some((record) => !newest.has(record))) this.#outdate(null);
  }

  /** Called after records, texts, `view` or `syntaxError` changed, and when a search has ended. */
  onChange(listener: () => void): () => void {
    this.#changeListeners.add(listener);
    return () => this.#changeListeners.delete(listener);
  }

  /**
   * Called when a window or a search fails with a code that this class does not handle itself.
   * It handles `bad_id` (it asks again by fraction) and `cancelled` (nothing happens).
   * A failure ends only the search that failed: its `found` is not called. A search that waited
   * behind it is sent then, as after a success: it is the user's newer wish.
   * The failed window is asked for again only after `seek`, or when `look` names another top or
   * bottom record. So a disk that fails does not cause a request with every frame.
   */
  onFailure(listener: (error: RequestError) => void): () => void {
    this.#failureListeners.add(listener);
    return () => this.#failureListeners.delete(listener);
  }

  /** Closes the view on the server and stops all requests. */
  close(): void {
    if (!this.#isOver) {
      this.#end();
      this.#client.request('view.close', { view: this.view.id }).catch(nothing); // gone already
    }
    this.#changeListeners.clear();
    this.#failureListeners.clear();
  }

  /** After this nothing is sent. The records stay, so that they can be shown further. */
  #end(): void {
    if (this.#isOver) return;
    this.#isOver = true;
    clearTimeout(this.#hintTimer);
    for (const stop of this.#unsubscribe) stop();
    for (const { stop } of [...this.#running]) stop();
    for (const ofRecord of this.#openings.values()) for (const { stop } of ofRecord.values()) stop.abort();
    this.#search = null;
    this.#nextSearch = null;
  }

  #changed(): void {
    for (const listener of [...this.#changeListeners]) listener();
  }

  #report(error: RequestError): void {
    for (const listener of [...this.#failureListeners]) listener(error);
  }
}
