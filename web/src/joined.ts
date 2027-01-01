// The records of several files as one list: a source for the scroller, made of one source for
// each file. Of its records nothing is kept here but which one is at which border.

import { ROOT } from './jsontext.ts';
import { UI_FILES_AHEAD, UI_VIEWS_KEPT } from './limits.ts';
import { Line } from './lines.ts';
import type { Direction, RecordId, ViewRecord, WindowFrom } from './protocol/index.ts';
import { type RowKey, rowKey, splitKey } from './rowkey.ts';
import type { Listed, Source } from './scroller.ts';
import type { Text } from './text.ts';
import * as records from './texts/records.ts';

/** A file of the list. */
export interface Part {
  /** How many records of it are listed. `null`: that is not known now. */
  readonly records: number | null;
  /** Names the file in the keys of its rows. It has no `/`. */
  readonly key: string;
  /** Of the file: they are its share of the scrollbar. */
  readonly bytes: number;
  /** It is known that nothing of it is listed. It is passed over, and no view is opened. */
  readonly isEmpty: boolean;
  /** Its count is on its way and has found nothing yet, so `isEmpty` can still come. */
  readonly isCounting: boolean;
  /** Another text whenever its records can be other ones: after a change, and when it was read again. */
  readonly reading: string;
  /** `null` until its view is open. */
  readonly source: Source | null;
  /** Why its view could not be opened. The list has one row for it, which says so. */
  readonly failed: Text | null;
  /**
   * Asks for its view. It is called again and again until `source` or `failed` is there.
   * `Joined.changed` is called when one of these fields is another one.
   */
  open(): void;
}

export interface JoinedHost {
  /**
   * Something can be drawn that was not there before, or a search has ended. `hold`: a row that keeps
   * its place on the screen, when it is there. Without one it is the first row that does.
   */
  changed(hold?: RowKey): void;
  /**
   * What the user has gone to cannot be read, and the place is at the row that says so. That row can
   * go at once, when the records beside it are read.
   */
  failed?(why: Text): void;
  /** That of the whole list, when it is short: see `shortLength`. `total`: `null` when nobody knows it. */
  length(total: number | null): number | null;
  /** Draws the row of a file that has failed: a line without a record, with a reason. */
  draw(line: Line): HTMLElement;
}

/** A search that goes on in the next file when one has nothing. */
interface Wish {
  at: number;
  from: WindowFrom;
  readonly dir: Direction;
  /** Nothing was found the other way. */
  readonly isBack: boolean;
  /** Files are passed over while they are counted, but not this one: the user goes there. */
  readonly first: number;
  readonly found: (id: RowKey | null) => void;
  /** Who was asked, and what was known of the file then. */
  asked: Source | null;
  facts: string;
  /** Some file could not be searched. */
  hasFailed: boolean;
}

/** The outermost record of a file, once it is known. Before that, who was asked for it, and of which state. */
type Edge = { readonly asked: Source; readonly facts: string } | { readonly id: RecordId };

/** A place in a file beyond which nothing can be read. A row stands there and says why. */
interface Gap {
  readonly source: Source;
  /** That of the file then. */
  readonly reading: string;
  /** The last record before it. */
  readonly id: RecordId;
  readonly why: Text;
  readonly lines: readonly Line[];
  /** The way in which one has met its row, as for a file that is not read at all. */
  side: Direction | null;
  /** What is beyond has been read since. */
  isRead: boolean;
}

/** The ids of the rows of gaps, by the way one goes when one meets them. No record has such a one. */
// not a text: ids
const GAPS: Readonly<Record<Direction, RecordId>> = { 1: 'below', [-1]: 'above' };
/** The id of the row of a file of which a search found nothing out: it stands for the whole file. */
const UNREAD: RecordId = 'unread'; // not a text: an id
const gapOf = (id: RecordId): Direction | null => (id === GAPS[1] ? 1 : id === GAPS[-1] ? -1 : null);

/** A file in which a search has failed. */
interface Unread {
  readonly source: Source;
  /** That of the file then. */
  readonly reading: string;
  /** `null`: only its view has gone, and nobody is told. */
  readonly why: Text | null;
  readonly lines: readonly Line[];
  /** The ways in which its first record was looked for since the user has moved. */
  readonly tried: Set<Direction>;
  /**
   * The way in which one has met its row. What is found takes the place of the row for that way: the
   * first records from above, the last ones from below. `null`: the row is not on the screen.
   */
  side: Direction | null;
  /** Something was found in it since. */
  isRead: boolean;
}

/** A line without a record that says why. */
function reasonLine(part: Part, id: RecordId, why: Text): readonly Line[] {
  const line = new Line(rowKey(part, id), ROOT, 'waiting');
  line.reason = why;
  line.action = 'again';
  return [line];
}

const WAYS: readonly Direction[] = [1, -1];
const opposite = (dir: Direction): Direction => (dir === 1 ? -1 : 1);
/** Where one comes in when one goes this way. */
const startOf = (dir: Direction): WindowFrom => ({ fraction: dir === 1 ? 0 : 1 });

/** The one row of a file that cannot be shown. Its id is empty, as that of every row without a record. */
class FailedRow implements Source {
  readonly why: Text;
  readonly #lines: readonly Line[];
  readonly draw: (line: Line) => HTMLElement;

  constructor(part: Part, why: Text, draw: (line: Line) => HTMLElement) {
    this.why = why;
    this.#lines = reasonLine(part, '', why);
    this.draw = draw;
  }

  readonly seeking = false;
  readonly stopped = false;
  readonly isEmpty = false;
  readonly isPartly = false;
  readonly note = '';
  has = (id: RecordId): boolean => id === '';
  record = (): null => null;
  lines = (): readonly Line[] => this.#lines;
  next = (): 'end' => 'end';
  failure = (): null => null;
  retry(): void {}
  fraction = (_id: RecordId, share: number): number => share;
  inLines = (): Listed => this.listed();
  listed = (): Listed => ({ rows: [''], isWhole: true, isComing: false });
  size = (): number => this.#lines.length;
  readonly isAnyOpen = false;
  readonly hasMore = false;
  readonly state = '';
  seek = (_from: WindowFrom, _dir: Direction, found: (id: RecordId | null) => void): void => found('');
  stopSeek(): void {}
  moved(): void {}
  look(): void {}
  isFirstRecord = (): boolean => true;
  digits = (): number => 0;
}

/**
 * Asks a source. Gives its answer when it comes at once; otherwise `later` gets it. Only the first
 * one counts: a second one would be taken for that of the next file.
 */
function ask(
  source: Source,
  from: WindowFrom,
  dir: Direction,
  later: (id: RecordId | null) => void,
): RecordId | null | 'later' {
  let isNow = true;
  let answer: { id: RecordId | null } | undefined;
  source.seek(from, dir, (id) => {
    if (answer) return;
    answer = { id };
    if (!isNow) later(id);
  });
  isNow = false;
  return answer ? answer.id : 'later';
}

/** When one of these is another one, there can be something where nothing was. */
const factsOf = ({ bytes, isEmpty, isCounting, reading }: Part) =>
  `${bytes} ${isEmpty} ${isCounting} ${reading}`;

export class Joined implements Source {
  readonly #parts: readonly Part[];
  /** Where each file begins, and the end of the last one. */
  #starts: readonly number[] = [0];
  readonly #places: ReadonlyMap<string, number>;
  /** By the way one goes, and the place of the file: the record at which one comes in. */
  readonly #edges: Record<Direction, Map<number, Edge>> = { 1: new Map(), [-1]: new Map() };
  /** By the place of the file. One row stands for all of it, until something is found there. */
  readonly #unread = new Map<number, Unread>();
  /** By the way one goes when one meets them, and the place of the file. */
  readonly #gaps: Record<Direction, Map<number, Gap>> = { 1: new Map(), [-1]: new Map() };
  /** The first row of the last frame. */
  #top: RowKey | null = null;
  /** See `JoinedHost.changed`. */
  #hold: RowKey | undefined;
  /**
   * Files in which a search has found nothing, with what was known of them then. `isOld`: whoever
   * has its view open asks again. When the view was closed since, it is not opened for that.
   */
  readonly #nothing = new Map<Part, { readonly facts: string; isOld: boolean }>();
  readonly #rows = new Map<Part, FailedRow>();
  /** The files of the last frame, and those that were asked for since. */
  #needed: ReadonlySet<Part> = new Set();
  #asked = new Set<Part>();
  readonly #host: JoinedHost;
  #wish: Wish | null = null;
  /** The file to which the last search has led, until its rows are on the screen. */
  #goal: Part | null = null;
  #digits = 3;
  /** See `countIn`. */
  #numbered: number | null = null;

  constructor(parts: readonly Part[], host: JoinedHost) {
    this.#parts = parts;
    this.#host = host;
    this.#places = new Map(parts.map(({ key }, at) => [key, at]));
    this.#measure();
  }

  #measure(): void {
    let sum = 0;
    const ends = this.#parts.map(({ bytes }) => {
      sum += Math.max(1, bytes);
      return sum;
    });
    this.#starts = [0, ...ends];
  }

  #source(part: Part | undefined): Source | null {
    if (!part) return null;
    if (part.source || !part.failed) return part.source;
    const known = this.#rows.get(part);
    if (known?.why === part.failed) return known;
    const row = new FailedRow(part, part.failed, (line) => this.#host.draw(line));
    this.#rows.set(part, row);
    return row;
  }

  /** The file of a row, and its id there. */
  #of(key: RowKey): { at: number; source: Source | null; id: RecordId } {
    const { file, id } = splitKey(key);
    const at = this.#places.get(file) ?? -1;
    // The row for the whole file has become one behind the records that are here: see `#noteGap`.
    const way = id === UNREAD && !this.#unread.has(at) && WAYS.find((one) => this.#gap(at, one));
    return { at, id: way ? GAPS[way] : id, source: this.#source(this.#parts[at]) };
  }

  /** The place of a file in the list; -1: it is not in it. */
  placeOf(key: RowKey): number {
    return this.#of(key).at;
  }

  /**
   * Something of the file is on the screen or about to be. Whoever keeps only some of the views must
   * not close this one: it would be opened again at once, and another one closed for it, for ever.
   */
  needs(part: Part): boolean {
    const isGoal = part === this.#goal || part === this.#parts[this.#wish?.at ?? -1];
    return isGoal || this.#needed.has(part) || this.#asked.has(part);
  }

  /** The gap that a row stands for, while its file is as it was then. */
  #gap(at: number, dir: Direction | null): Gap | null {
    const part = this.#parts[at];
    const gap = dir && this.#gaps[dir].get(at);
    if (!part || !gap || gap.source !== this.#source(part) || gap.reading !== part.reading) return null;
    // What is read can take the place of the records before it.
    return gap.isRead || gap.source.has(gap.id) ? gap : null;
  }

  #unreadAt(at: number): Unread | null {
    const part = this.#parts[at];
    const unread = this.#unread.get(at);
    if (!part || !unread) return null;
    return unread.source === this.#source(part) && unread.reading === part.reading ? unread : null;
  }

  #noteUnread(at: number, source: Source, dir: Direction): Unread {
    const part = this.#parts[at] as Part;
    const why = source.failure(dir);
    const before = this.#unreadAt(at);
    const lines = before?.why === why ? before.lines : why ? reasonLine(part, UNREAD, why) : [];
    const tried = before?.tried ?? new Set();
    const side = before?.side ?? null;
    const unread = { source, reading: part.reading, why, lines, tried, side, isRead: false };
    this.#unread.set(at, unread);
    this.#nothing.delete(part); // or nobody would ask again
    return unread;
  }

  /**
   * A search has failed, but the records at one end of the file are here. They stay, and the row with
   * the reason stands behind the last of them: were it to stand for the whole file, whoever goes past
   * it would come to these records from the other side, and miss all between unseen.
   * @param way  from the end at which the records are here
   */
  #noteGap(at: number, source: Source, way: Direction, side: Direction | null): boolean {
    const part = this.#parts[at] as Part;
    const near = this.#edges[way].get(at);
    const why = source.failure(way);
    if (!why || !near || !('id' in near) || !source.has(near.id)) return false;
    let { id } = near;
    for (let next = source.next(id, way); next !== 'pending'; next = source.next(id, way)) {
      if (next === 'end') return false;
      id = next;
    }
    const lines = reasonLine(part, GAPS[way], why);
    this.#gaps[way].set(at, { source, reading: part.reading, id, why, lines, side, isRead: false });
    this.#unread.delete(at);
    this.#nothing.delete(part);
    return true;
  }

  has(key: RowKey): boolean {
    const { at, source, id } = this.#of(key);
    if (id === UNREAD) return Boolean(this.#unreadAt(at)?.why);
    const gap = gapOf(id);
    return gap ? this.#gap(at, gap) !== null : (source?.has(id) ?? false);
  }
  record(key: RowKey): ViewRecord | null {
    const { source, id } = this.#of(key);
    return source?.record(id) ?? null;
  }
  lines(key: RowKey): readonly Line[] {
    const { at, source, id } = this.#of(key);
    if (id === UNREAD) return this.#unreadAt(at)?.lines ?? [];
    const gap = gapOf(id);
    return (gap ? this.#gap(at, gap)?.lines : source?.lines(id)) ?? [];
  }
  draw(line: Line): HTMLElement {
    const { source, id } = this.#of(line.id);
    return gapOf(id) || id === UNREAD ? this.#host.draw(line) : (source as Source).draw(line);
  }

  next(key: RowKey, dir: Direction): RowKey | 'pending' | 'end' {
    const { at, source, id } = this.#of(key);
    if (!source) return 'pending';
    const part = this.#parts[at] as Part;
    if (id === UNREAD) {
      if (!this.has(key)) return 'pending';
      const unread = this.#unreadAt(at) as Unread;
      if (unread.side !== dir) return this.#nextFile(at, dir); // back to where one came from
      // It is asked again here, too. What was found stands behind the row until that is left.
      const found = this.#edge(at, dir);
      return found === 'none' || found === key ? this.#nextFile(at, dir) : found;
    }
    const way = gapOf(id);
    if (way) {
      const gap = this.#gap(at, way);
      if (!gap) return 'pending';
      const isBack = gap.side === opposite(way);
      if (isBack && dir === way) return this.#nextFile(at, dir); // where one came from
      if (isBack && gap.isRead) {
        const found = this.#entry(at, source, dir);
        if (found === 'pending' && source.has(gap.id)) return rowKey(part, gap.id);
        return found === 'none' ? this.#nextFile(at, dir) : found;
      }
      if (dir !== way) return rowKey(part, gap.id);
      // It may have been read since. Then the row stands between two records until it is left.
      const beyond = this.#beyond(at, source, gap.id, dir);
      return gapOf(beyond) || beyond === 'end' ? this.#nextFile(at, dir) : rowKey(part, beyond);
    }
    const next = this.#beyond(at, source, id, dir);
    if (next === 'pending') return next;
    if (next !== 'end') {
      const met = this.#gap(at, gapOf(next));
      if (met) met.side ??= dir;
      return rowKey(part, next);
    }
    // Whoever turns round here comes in at this record. It need not be looked for.
    this.#edges[opposite(dir)].set(at, { id });
    return this.#nextFile(at, dir);
  }

  /**
   * What is missing at this row is asked for again, and the answer is not here. Whoever goes on
   * would pass it unseen.
   */
  waits(key: RowKey, dir: Direction): boolean {
    const { at, source, id } = this.#of(key);
    if (!source) return false;
    if (id === UNREAD) return this.#unreadAt(at)?.side === dir && this.#isOnItsWay(at, source, dir);
    const way = gapOf(id);
    const gap = this.#gap(at, way);
    if (!way || !gap || gap.side !== dir) return false;
    if (gap.isRead) return dir !== way && this.#isOnItsWay(at, source, dir);
    return source.failure(way) === null && source.next(gap.id, way) === 'pending';
  }
  /** The first record of a file for this way, or whether it is the first. */
  #isOnItsWay(at: number, source: Source, dir: Direction): boolean {
    const edge = this.#edges[dir].get(at);
    if (!edge) return false;
    return 'asked' in edge || this.#enter(at, source, edge.id, dir) === 'pending';
  }

  /** What stands beside a record of a file: another one, or the row of a gap. */
  #beyond(at: number, source: Source, id: RecordId, dir: Direction): RecordId | 'pending' | 'end' {
    const next = source.next(id, dir);
    if (next !== 'pending') return next;
    const known = this.#gap(at, dir);
    const why = source.failure(dir);
    if (why && (known?.id !== id || known.why !== why)) {
      const part = this.#parts[at] as Part;
      const { reading } = part;
      const lines = reasonLine(part, GAPS[dir], why);
      this.#gaps[dir].set(at, { source, reading, id, why, lines, side: known?.side ?? null, isRead: false });
    }
    // While it is asked for again, its row stays.
    return why || known?.id === id ? GAPS[dir] : 'pending';
  }

  /** What cannot be read has a row in the list. */
  failure(): null {
    return null;
  }
  retry(): void {
    for (const source of this.#open) source.retry();
  }

  #nextFile(at: number, dir: Direction): RowKey | 'pending' | 'end' {
    for (let other = at + dir; this.#parts[other]; other += dir) {
      // Most files may have nothing. So only the next one is opened before that is known.
      if (other !== at + dir && this.#waitsForCount(other)) return 'pending';
      const edge = this.#edge(other, dir);
      if (edge !== 'none') return edge;
    }
    return 'end';
  }

  #waitsForCount(at: number): boolean {
    const part = this.#parts[at] as Part;
    return part.isCounting && !this.#source(part);
  }

  /** The record of a file at which one comes in when one goes this way. */
  #edge(at: number, dir: Direction): RowKey | 'pending' | 'none' {
    const part = this.#parts[at] as Part;
    if (part.isEmpty || this.#isPassed(part)) return 'none';
    this.#asked.add(part);
    // A source has one search at a time, and that of the user goes first.
    if (this.#wish?.at === at) return 'pending';
    const source = this.#source(part);
    if (!source) {
      if (!this.stopped) part.open();
      return 'pending';
    }
    const gap = this.#gap(at, opposite(dir));
    const unread = this.#unreadAt(at);
    const entry = this.#entry(at, source, dir);
    if (entry !== 'pending') return entry;
    // The row stays until all is known, or the rows behind it would go away for a moment.
    if (gap) return rowKey(part, GAPS[opposite(dir)]);
    return unread?.why ? rowKey(part, UNREAD) : entry;
  }

  #entry(at: number, source: Source, dir: Direction): RowKey | 'pending' | 'none' {
    const part = this.#parts[at] as Part;
    // One comes in at the row of a gap, when the records before it are still here.
    const gap = this.#gap(at, opposite(dir));
    if (gap) {
      gap.side ??= dir;
      if (!gap.isRead && gapOf(this.#beyond(at, source, gap.id, opposite(dir)))) {
        return rowKey(part, GAPS[opposite(dir)]);
      }
      gap.isRead = true;
    }
    const known = this.#edges[dir].get(at);
    const isKnown = known && 'id' in known && source.has(known.id);
    const unread = this.#unreadAt(at);
    if (unread && !unread.isRead && !isKnown) {
      unread.side ??= dir;
      const found = this.#tryAgain(at, source, unread.side, unread);
      // An answer for the other way is not where one comes in here.
      return this.#edges[unread.side].has(at) && unread.side !== dir ? 'pending' : found;
    }
    if (known && 'asked' in known && known.asked === source) return 'pending';
    if (!isKnown) return this.#look(at, source, dir);
    return this.#enter(at, source, known.id, dir) ?? this.#look(at, source, dir);
  }

  /** Its row stays while it is asked again, or the rows behind it would go away with each move. */
  #tryAgain(at: number, source: Source, dir: Direction, { why, tried }: Unread): RowKey | 'pending' | 'none' {
    if (!tried.has(dir)) {
      tried.add(dir);
      const found = this.#look(at, source, dir);
      if (found !== 'pending') return found;
    }
    return why ? rowKey(this.#parts[at] as Part, UNREAD) : 'none';
  }

  /** The row at which one comes in when this is the outermost record. `null`: it is not. */
  #enter(at: number, source: Source, id: RecordId, dir: Direction): RowKey | 'pending' | null {
    const beyond = this.#beyond(at, source, id, opposite(dir));
    // The server has not said yet that nothing stands before it. Or something does: the file has grown.
    if (beyond === 'pending') return beyond;
    if (beyond !== 'end' && !gapOf(beyond)) return null;
    return rowKey(this.#parts[at] as Part, beyond === 'end' ? id : beyond);
  }

  #look(at: number, source: Source, dir: Direction): RowKey | 'pending' | 'none' {
    if (this.stopped) return 'pending'; // the user has said so
    this.#forgetAsked(at);
    const edges = this.#edges[dir];
    const facts = factsOf(this.#parts[at] as Part);
    const edge = { asked: source, facts };
    edges.set(at, edge);
    const id = ask(source, startOf(dir), dir, (later) => {
      if (edges.get(at) === edge) this.#setEdge(at, dir, later, facts);
    });
    if (id === 'later') return 'pending';
    this.#setEdge(at, dir, id, facts);
    return id === null ? 'none' : (this.#enter(at, source, id, dir) ?? 'pending');
  }

  #setEdge(at: number, dir: Direction, id: RecordId | null, facts: string): void {
    if (id === null) {
      this.#edges[dir].delete(at);
      this.#noteNothing(this.#parts[at] as Part, facts);
      return;
    }
    this.#edges[dir].set(at, { id });
    this.#nothing.delete(this.#parts[at] as Part);
  }

  /**
   * Something was found in a file. Its row goes, but not when it is the first one on the screen: the
   * place hangs on it, and `look` takes it away.
   */
  #found(at: number): void {
    const unread = this.#unread.get(at);
    if (!unread) return;
    unread.isRead = true;
    if (this.#top === rowKey(this.#parts[at] as Part, UNREAD)) return;
    this.#unread.delete(at);
    // Whoever came from below keeps the rows below.
    if (unread.side === -1) this.#hold = this.#nextFile(at, 1);
  }

  /** The rows of files that are read now, and of gaps that have closed, go. */
  #checkRows(): void {
    for (const [at, { side, source, isRead }] of this.#unread) {
      const edge = side && this.#edges[side].get(at);
      if (isRead || !edge || !('id' in edge) || this.#unreadAt(at) === null) continue;
      if (this.#enter(at, source, edge.id, side) !== 'pending') this.#found(at);
    }
    for (const way of WAYS) {
      for (const at of this.#gaps[way].keys()) {
        const gap = this.#gap(at, way);
        if (!gap || (!gap.isRead && gap.source.next(gap.id, way) === 'pending')) continue;
        gap.isRead = true;
        // For whoever came from the other side it is the other end of the file that counts.
        if (gap.side === opposite(way) && this.#entry(at, gap.source, gap.side) === 'pending') continue;
        if (this.#top === rowKey(this.#parts[at] as Part, GAPS[way])) continue;
        this.#gaps[way].delete(at);
        // Whoever came from below keeps the rows below.
        if (gap.side !== -1) continue;
        this.#hold = way === 1 ? this.#nextFile(at, 1) : rowKey(this.#parts[at] as Part, gap.id);
      }
    }
  }

  #noteNothing(part: Part, facts: string): void {
    this.#unread.delete(this.#places.get(part.key) as number); // there is nothing to tell of it
    this.#nothing.set(part, { facts, isOld: false });
  }
  /** Nothing was found in it the last time, and what is known of it is the same. */
  #wasEmpty(part: Part): boolean {
    return this.#nothing.get(part)?.facts === factsOf(part);
  }
  /** Nor has anybody to look again. */
  #isPassed(part: Part): boolean {
    return this.#wasEmpty(part) && !(this.#nothing.get(part)?.isOld && this.#source(part));
  }

  /** Another search takes the place of the one for an edge, which then never ends. */
  #forgetAsked(at: number): void {
    for (const dir of WAYS) {
      const edge = this.#edges[dir].get(at);
      if (edge && 'asked' in edge) this.#edges[dir].delete(at);
    }
  }

  /**
   * One of the fields of a part is another one, or a source has other records or has ended a search.
   * It has to be called after each of these, and when a window has failed: only then the host hears of it.
   */
  changed(): void {
    this.#measure();
    // An empty source is not asked again: its answer would lead here again.
    for (const [part, known] of this.#nothing) {
      const source = this.#source(part);
      if (source && !source.isEmpty) known.isOld = true;
      // It can be another one now and the same again later, with something in it.
      if (known.facts !== factsOf(part)) this.#nothing.delete(part);
    }
    for (const dir of WAYS) {
      for (const [at, edge] of this.#edges[dir]) this.#checkEdge(at, dir, edge);
    }
    this.#checkWish();
    this.#checkRows();
    const hold = this.#hold;
    this.#hold = undefined;
    this.#host.changed(hold);
  }

  #checkEdge(at: number, dir: Direction, edge: Edge): void {
    const part = this.#parts[at] as Part;
    const source = this.#source(part);
    if ('id' in edge || edge.asked !== source) return; // `#edge` looks at these
    if (source.stopped) this.#edges[dir].delete(at);
    else if (!source.seeking) {
      // It has ended without calling anybody.
      this.#edges[dir].delete(at);
      if (!this.#noteGap(at, source, opposite(dir), dir)) this.#noteUnread(at, source, dir).tried.add(dir);
    }
  }

  #checkWish(): void {
    const wish = this.#wish;
    const part = this.#parts[wish?.at ?? -1];
    if (!wish || !part) return;
    const { asked } = wish;
    if (!asked || asked !== this.#source(part)) this.#go({ ...wish, asked: null });
    else if (asked.stopped) this.#wish = null;
    else if (!asked.seeking) {
      this.#fail(wish, asked);
    }
  }

  /** The search of the user ends at the row that says why. */
  #fail(wish: Wish, asked: Source): void {
    const { at, dir } = wish;
    const known = WAYS.find((one) => this.#gap(at, one));
    const way = known ?? WAYS.find((one) => this.#noteGap(at, asked, one, null));
    const unread = way ? null : this.#noteUnread(at, asked, dir);
    if (unread) unread.side = dir;
    if (way || unread?.why) {
      this.#wish = null;
      // The place hangs on it from now on, and not only from the next frame.
      this.#top = rowKey(this.#parts[at] as Part, way ? GAPS[way] : UNREAD);
      wish.found(this.#top);
      const why = unread?.why ?? asked.failure(dir) ?? asked.failure(opposite(dir));
      if (why) this.#host.failed?.(why);
      return;
    }
    wish.hasFailed = true;
    this.#goOn(wish);
  }

  // ------------------------------------------------------------------ places

  fraction(key: RowKey, share: number): number {
    const { at, source, id } = this.#of(key);
    if (!source) return 0;
    const [start = 0, end = 1] = this.#starts.slice(at, at + 2);
    return (start + this.#share(at, source, id, share) * (end - start)) / (this.#starts.at(-1) as number);
  }

  #share(at: number, source: Source, id: RecordId, share: number): number {
    if (id === UNREAD) return share;
    const way = gapOf(id);
    if (!way) return source.fraction(id, share);
    // Its row stands for all that is missing.
    const gap = this.#gap(at, way);
    if (!gap) return way === 1 ? 1 : 0;
    const from = way === 1 ? source.fraction(gap.id, 1) : 0;
    const to = way === 1 ? 1 : source.fraction(gap.id, 0);
    return from + share * (to - from);
  }

  /** Its length is that of all files, and they are few enough to be open at the same time. */
  inLines(): Listed | null {
    const lengths = this.#parts.map(({ isEmpty, records }) => (isEmpty ? 0 : records));
    const isKnown = lengths.every((records) => records !== null);
    const sum = lengths.reduce<number>((all, records) => all + (records ?? 0), 0);
    const total = this.#parts.length > UI_VIEWS_KEPT ? Number.POSITIVE_INFINITY : isKnown ? sum : null;
    return this.#host.length(total) === null ? null : this.listed();
  }
  listed(): Listed {
    const rows: (RowKey | number)[] = [];
    let isWhole = true;
    let isComing = false;
    for (const [at, part] of this.#parts.entries()) {
      if (part.isEmpty || this.#isPassed(part)) continue;
      const own = this.#listedOf(at, part);
      rows.push(...own.rows);
      isWhole &&= own.isWhole;
      isComing ||= own.isComing;
    }
    return { rows, isWhole, isComing };
  }
  #listedOf(at: number, part: Part): Listed {
    const total = part.records ?? 0;
    const source = this.#source(part);
    const first = this.#edges[1].get(at) ?? this.#edges[-1].get(at);
    // Nobody has come to it yet. All of a short list is read at once.
    if (!source || !first) this.#edge(at, 1);
    if (this.#unreadAt(at)?.why) return { rows: [rowKey(part, UNREAD)], isWhole: false, isComing: false };
    // Its view is being opened, unless the user has stopped all.
    if (!source) return { rows: total > 0 ? [total] : [], isWhole: false, isComing: !this.stopped };
    const { rows, isWhole, isComing } = source.listed(total);
    const keys = rows.map((row) => (typeof row === 'number' ? row : rowKey(part, row)));
    // The row of a gap stands beside the last record before it.
    for (const way of WAYS) {
      const gap = this.#gap(at, way);
      const place = gap ? keys.indexOf(rowKey(part, gap.id)) : -1;
      if (place >= 0) keys.splice(way === 1 ? place + 1 : place, 0, rowKey(part, GAPS[way]));
    }
    return { rows: keys, isWhole, isComing };
  }
  size(key: RowKey): number {
    const { source, id } = this.#of(key);
    return gapOf(id) || id === UNREAD ? 1 : (source?.size(id) ?? 1);
  }
  get hasMore(): boolean {
    return this.#open.some(({ hasMore }) => hasMore);
  }
  get state(): string {
    return this.#open.map(({ state }) => state).join();
  }
  get isAnyOpen(): boolean {
    return this.#open.some(({ isAnyOpen }) => isAnyOpen);
  }

  /** The file of an id has to be in the list: see `placeBehind`. */
  seek(from: WindowFrom, dir: Direction, found: (key: RowKey | null) => void): void {
    if ('number' in from) {
      if (this.#numbered === null) throw new Error('A number belongs to one file.');
      this.#begin(this.#numbered, from, dir, found);
      return;
    }
    if ('id' in from) {
      const { at, id } = this.#of(from.id);
      if (at < 0) throw new Error('The file of this row is not in the list.');
      if (id === UNREAD) {
        this.#begin(at, startOf(1), dir, found);
        return;
      }
      const way = gapOf(id);
      const near = way && this.#gap(at, way)?.id;
      this.#begin(at, !way ? { id } : near ? { id: near } : startOf(opposite(way)), dir, found);
      return;
    }
    const offset = from.fraction * (this.#starts.at(-1) as number);
    const after = this.#starts.findIndex((start) => start > offset);
    const at = after < 0 ? this.#parts.length - 1 : after - 1;
    const [start = 0, end = 1] = this.#starts.slice(at, at + 2);
    this.#begin(at, { fraction: (offset - start) / (end - start) }, dir, found);
  }

  /** A number that is looked for from now on is one of the records of this file. */
  countIn(part: Part): void {
    this.#numbered = this.#places.get(part.key) ?? null;
  }

  /** The first record from the start of a file on; behind the last file, the last record. */
  seekFile(at: number, found: (key: RowKey | null) => void): void {
    this.#begin(at, startOf(1), 1, found);
  }

  #begin(at: number, from: WindowFrom, dir: Direction, found: (key: RowKey | null) => void): void {
    const before = this.#wish?.asked;
    for (const { tried } of this.#unread.values()) tried.clear();
    // As with one file, a search takes up what was stopped.
    for (const source of this.#open) if (source.stopped) source.moved();
    this.#go({ at, from, dir, isBack: false, first: at, found, asked: null, facts: '', hasFailed: false });
    // Not earlier: it tells everybody that it has ended, and they look whether another one runs.
    if (before && before !== this.#wish?.asked) before.stopSeek();
  }

  /** Looks in the file of the wish, and in the next one when nothing is there; at last the other way. */
  #go(wish: Wish): void {
    this.#wish = wish;
    for (let part = this.#parts[wish.at]; part; part = this.#parts[wish.at]) {
      if (!part.isEmpty) {
        const source = this.#source(part);
        const isFirst = wish.at === wish.first;
        if (!source && (isFirst || !this.#wasEmpty(part))) {
          if (isFirst || !part.isCounting) part.open();
          return; // `changed` goes on
        }
        const id = source && this.#ask(wish, source);
        if (id === 'later') return;
        if (id !== null) {
          this.#end(wish, id);
          return;
        }
        this.#noteNothing(part, factsOf(part));
      }
      wish.at += wish.dir;
      wish.from = startOf(wish.dir);
    }
    if (!wish.isBack) {
      // A source looks both ways, so those that were asked have nothing at all.
      const dir = opposite(wish.dir);
      const at = wish.first + dir;
      this.#go({ ...wish, at, dir, isBack: true, from: startOf(dir), asked: null });
      return;
    }
    this.#wish = null;
    // As in a list of one file: nobody is called when a search has failed. `seeking` tells it.
    if (!wish.hasFailed) wish.found(null);
  }

  #ask(wish: Wish, source: Source): RecordId | null | 'later' {
    this.#forgetAsked(wish.at);
    wish.asked = source;
    wish.facts = factsOf(this.#parts[wish.at] as Part);
    return ask(source, wish.from, wish.dir, (later) => {
      if (this.#wish !== wish) return;
      if (later !== null) {
        this.#end(wish, later);
        return;
      }
      this.#noteNothing(this.#parts[wish.at] as Part, wish.facts);
      this.#goOn(wish);
    });
  }

  #end(wish: Wish, id: RecordId): void {
    this.#wish = null;
    this.#nothing.delete(this.#parts[wish.at] as Part);
    this.#found(wish.at);
    this.#goal = this.#parts[wish.at] as Part;
    wish.found(rowKey(this.#parts[wish.at] as Part, id));
  }

  #goOn(wish: Wish): void {
    this.#go({ ...wish, at: wish.at + wish.dir, from: startOf(wish.dir), asked: null });
  }

  stopSeek(): void {
    const asked = this.#wish?.asked;
    this.#wish = null;
    asked?.stopSeek();
  }
  get seeking(): boolean {
    return this.#wish !== null;
  }

  // ------------------------------------------------------------ all together

  get #open(): Source[] {
    return this.#parts.flatMap((part) => this.#source(part) ?? []);
  }
  get stopped(): boolean {
    return this.#open.some(({ stopped }) => stopped);
  }
  moved(): void {
    for (const { tried } of this.#unread.values()) tried.clear();
    for (const source of this.#open) {
      source.moved();
      // Also where the rows are here: they can be old, and what brings the new ones has failed.
      if (WAYS.some((dir) => source.failure(dir))) source.retry();
    }
    for (const dir of WAYS) {
      for (const [at, edge] of this.#edges[dir]) {
        if ('id' in edge && !this.#isSure(at, dir, edge.id)) this.#edges[dir].delete(at);
      }
    }
  }
  /** Whether it is known that this record is the outermost one. What asks for it may have failed. */
  #isSure(at: number, dir: Direction, id: RecordId): boolean {
    const source = this.#source(this.#parts[at]);
    return source?.has(id) === true && source.next(id, opposite(dir)) === 'end';
  }

  isFirstRecord(key: RowKey): boolean {
    const { at, source, id } = this.#of(key);
    return (
      (source?.isFirstRecord(id) ?? false) &&
      this.#parts.slice(0, at).every((part) => this.#hasNothing(part) || this.#wasEmpty(part))
    );
  }
  get isEmpty(): boolean {
    return this.#parts.every(this.#hasNothing);
  }
  readonly #hasNothing = (part: Part): boolean =>
    part.isEmpty || (this.#source(part)?.isEmpty ?? this.#wasEmpty(part));

  look(top: RowKey, bottom: RowKey, dir: Direction): void {
    const [first, last] = [this.#of(top), this.#of(bottom)];
    for (let at = first.at; at <= last.at; at++) {
      const part = this.#parts[at];
      const source = this.#source(part);
      if (!part || !source || part.isEmpty || this.#wasEmpty(part)) continue;
      this.#asked.add(part);
      if (part === this.#goal) this.#goal = null;
      const from = at === first.at ? this.#recordAt(at, first.id) : this.#edgeOf(at, 1);
      const to = at === last.at ? this.#recordAt(at, last.id) : this.#edgeOf(at, -1);
      const [one, other] = [from ?? to, to ?? from];
      if (one && other && source.has(one) && source.has(other)) source.look(one, other, dir);
    }
    this.#fetchAhead(first.at, last.at, dir);
    const above = this.#parts[first.at];
    this.#top = above ? rowKey(above, first.id) : top;
    for (const rows of [this.#unread, this.#gaps[1], this.#gaps[-1]]) {
      for (const [at, row] of rows) if (at < first.at || at > last.at) row.side = null;
    }
    this.#closeGaps(top);
    this.#needed = this.#asked;
    this.#asked = new Set();
  }
  /** The row of a gap stands for the record before it. */
  #recordAt(at: number, id: RecordId): RecordId | null {
    if (id === UNREAD) return null;
    const way = gapOf(id);
    return way ? (this.#gap(at, way)?.id ?? null) : id;
  }
  #edgeOf(at: number, dir: Direction): RecordId | null {
    const gap = this.#gap(at, opposite(dir));
    if (gap) return gap.id;
    const edge = this.#edges[dir].get(at);
    return edge && 'id' in edge ? edge.id : null;
  }
  /** Forgets the gaps that have been read since, but not one at the top: the place hangs on it. */
  #closeGaps(top: RowKey): void {
    for (const [at, { isRead }] of this.#unread) {
      if (isRead && top !== rowKey(this.#parts[at] as Part, UNREAD)) this.#unread.delete(at);
    }
    for (const dir of WAYS) {
      for (const at of this.#gaps[dir].keys()) {
        const gap = this.#gap(at, dir);
        const isOver = gap?.isRead && !(gap.side && this.#isOnItsWay(at, gap.source, gap.side));
        if ((!gap || isOver) && top !== rowKey(this.#parts[at] as Part, GAPS[dir]))
          this.#gaps[dir].delete(at);
      }
    }
  }

  /**
   * Opens the files that come next and looks for their first records, so that nobody waits at a
   * border. While they are counted only the next one: most of them may have nothing. At an end of
   * the list those on the other side come next, but not while anything here is looked for: that
   * would have to share the cores with them. As many also when more files are on the screen than
   * views are kept: one after the other, the rows of a list with few matches would come one by one.
   */
  #fetchAhead(first: number, last: number, dir: Direction): void {
    let left = UI_FILES_AHEAD;
    let isComing = !this.#hasEnded(first, -1) || !this.#hasEnded(last, 1);
    for (const way of [dir, opposite(dir)]) {
      if (way !== dir && isComing) return;
      const at = way === 1 ? last : first;
      for (let next = at + way; this.#parts[next] && left > 0; next += way) {
        if (next !== at + way && this.#waitsForCount(next)) return;
        const edge = this.#edge(next, way);
        if (edge === 'none') continue;
        left -= 1;
        isComing ||= edge === 'pending' || !this.#hasEnded(next, way);
      }
    }
  }

  #hasEnded(at: number, dir: Direction): boolean {
    return this.#source(this.#parts[at])?.hasEnded?.(dir) ?? true;
  }

  get note(): Source['note'] {
    if (this.stopped) return '';
    const open = this.#open;
    const waited = this.#wish?.asked ?? open.find(({ seeking }) => seeking);
    return waited?.note || open.find(({ note }) => note !== '')?.note || records.searching;
  }
  get isNarrowed(): boolean {
    return this.#open.some(({ isNarrowed }) => isNarrowed);
  }
  get isPartly(): boolean {
    return this.#open.some(({ isPartly }) => isPartly);
  }
  /** Never fewer than before, or the text would move at each border. */
  digits(keys: ReadonlySet<RowKey>): number {
    const byPart = new Map<Source, Set<RecordId>>();
    for (const key of keys) {
      const { source, id } = this.#of(key);
      if (source && !gapOf(id) && id !== UNREAD)
        byPart.set(source, (byPart.get(source) ?? new Set()).add(id));
    }
    for (const [source, ids] of byPart) this.#digits = Math.max(this.#digits, source.digits(ids));
    return this.#digits;
  }
}
