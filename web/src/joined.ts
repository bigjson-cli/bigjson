// The records of several files as one list: a source for the scroller, made of one source for
// each file. Of its records nothing is kept here but which one is at which border.

import { ROOT } from './jsontext.ts';
import { UI_FILES_AHEAD, UI_VIEWS_KEPT } from './limits.ts';
import { Line } from './lines.ts';
import type { Direction, RecordId, ViewRecord, WindowFrom } from './protocol/index.ts';
import { type RowKey, rowKey, splitKey } from './rowkey.ts';
import type { Source } from './scroller.ts';
import type { Text } from './text.ts';
import * as records from './texts/records.ts';

/** A file of the list. */
export interface Part {
  /** Names the file in the keys of its rows. It has no `/`. */
  readonly key: string;
  /** Of the file: they are its share of the scrollbar. */
  readonly bytes: number;
  /** It is known that nothing of it is listed. It is passed over, and no view is opened. */
  readonly isEmpty: boolean;
  /** Its count is on its way and has found nothing yet, so `isEmpty` can still come. */
  readonly isCounting: boolean;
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
  /** Something can be drawn that was not there before, or a search has ended. */
  changed(): void;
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
  /** Who was asked. */
  asked: Source | null;
}

/** The outermost record of a file, once it is known. Before that, who was asked for it. */
type Edge = { readonly asked: Source } | { readonly id: RecordId };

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
    const line = new Line(rowKey(part, ''), ROOT, 'waiting');
    line.reason = why;
    this.why = why;
    this.#lines = [line];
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
  fraction = (_id: RecordId, share: number): number => share;
  seek = (_from: WindowFrom, _dir: Direction, found: (id: RecordId | null) => void): void => found('');
  stopSeek(): void {}
  moved(): void {}
  look(): void {}
  isFirstRecord = (): boolean => true;
  digits = (): number => 0;
}

/** Asks a source. Gives its answer when it comes at once; otherwise `later` gets it. */
function ask(
  source: Source,
  from: WindowFrom,
  dir: Direction,
  later: (id: RecordId | null) => void,
): RecordId | null | 'later' {
  let isNow = true;
  let answer: { id: RecordId | null } | undefined;
  source.seek(from, dir, (id) => {
    if (isNow) answer = { id };
    else later(id);
  });
  isNow = false;
  return answer ? answer.id : 'later';
}

/** When one of these is another one, there can be something where nothing was. */
const factsOf = ({ bytes, isCounting }: Part) => `${bytes} ${isCounting}`;

export class Joined implements Source {
  readonly #parts: readonly Part[];
  /** Where each file begins, and the end of the last one. */
  #starts: readonly number[] = [0];
  readonly #places: ReadonlyMap<string, number>;
  /** By the way one goes, and the place of the file: the record at which one comes in. */
  readonly #edges: Record<Direction, Map<number, Edge>> = { 1: new Map(), [-1]: new Map() };
  /** Files in which a search has failed. They are passed over. `isOld`: the user has moved since. */
  readonly #failed = new Map<Part, { isOld: boolean }>();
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
  #digits = 3;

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
    return { at, id, source: this.#source(this.#parts[at]) };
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
    return this.#needed.has(part) || this.#asked.has(part) || this.#parts[this.#wish?.at ?? -1] === part;
  }

  has(key: RowKey): boolean {
    const { source, id } = this.#of(key);
    return source?.has(id) ?? false;
  }
  record(key: RowKey): ViewRecord | null {
    const { source, id } = this.#of(key);
    return source?.record(id) ?? null;
  }
  lines(key: RowKey): readonly Line[] {
    const { source, id } = this.#of(key);
    return source?.lines(id) ?? [];
  }
  draw(line: Line): HTMLElement {
    return (this.#of(line.id).source as Source).draw(line);
  }

  next(key: RowKey, dir: Direction): RowKey | 'pending' | 'end' {
    const { at, source, id } = this.#of(key);
    const next = source?.next(id, dir) ?? 'pending';
    if (next === 'pending') return next;
    if (next !== 'end') return rowKey(this.#parts[at] as Part, next);
    // Whoever turns round here comes in at this record. It need not be looked for.
    this.#edges[opposite(dir)].set(at, { id });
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
    const failure = this.#failed.get(part);
    if (failure && !failure.isOld) return 'none';
    this.#asked.add(part);
    // A source has one search at a time, and that of the user goes first.
    if (this.#wish?.at === at) return 'pending';
    const source = this.#source(part);
    if (!source) {
      if (!this.stopped) part.open();
      return 'pending';
    }
    if (failure) {
      // It is tried again, and passed over meanwhile. The rows behind it would go away with each move.
      failure.isOld = false;
      const again = this.#look(at, source, dir);
      return again === 'pending' ? 'none' : again;
    }
    const known = this.#edges[dir].get(at);
    if (!known || ('asked' in known && known.asked !== source)) return this.#look(at, source, dir);
    if ('asked' in known) return 'pending';
    if (!source.has(known.id)) return this.#look(at, source, dir);
    const beyond = source.next(known.id, opposite(dir));
    if (beyond === 'end') return rowKey(part, known.id);
    // The server has not said yet that nothing stands before it. Or something does: the file has grown.
    return beyond === 'pending' ? beyond : this.#look(at, source, dir);
  }

  #look(at: number, source: Source, dir: Direction): RowKey | 'pending' | 'none' {
    if (this.stopped) return 'pending'; // the user has said so
    this.#forgetAsked(at);
    const edges = this.#edges[dir];
    const edge = { asked: source };
    edges.set(at, edge);
    const id = ask(source, startOf(dir), dir, (later) => {
      if (edges.get(at) === edge) this.#setEdge(at, dir, later);
    });
    if (id === 'later') return 'pending';
    this.#setEdge(at, dir, id);
    if (id === null) return 'none';
    return source.next(id, opposite(dir)) === 'end' ? rowKey(this.#parts[at] as Part, id) : 'pending';
  }

  #setEdge(at: number, dir: Direction, id: RecordId | null): void {
    this.#failed.delete(this.#parts[at] as Part);
    if (id === null) {
      this.#edges[dir].delete(at);
      this.#noteNothing(this.#parts[at] as Part);
      return;
    }
    this.#edges[dir].set(at, { id });
    this.#nothing.delete(this.#parts[at] as Part);
  }

  #noteNothing(part: Part): void {
    this.#nothing.set(part, { facts: factsOf(part), isOld: false });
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
   * It has to be called after each of these: only then the host hears of it.
   */
  changed(): void {
    this.#measure();
    // An empty source is not asked again: its answer would lead here again.
    for (const [part, known] of this.#nothing) {
      const source = this.#source(part);
      if (source && !source.isEmpty) known.isOld = true;
    }
    for (const dir of WAYS) {
      for (const [at, edge] of this.#edges[dir]) this.#checkEdge(at, dir, edge);
    }
    this.#checkWish();
    this.#host.changed();
  }

  #checkEdge(at: number, dir: Direction, edge: Edge): void {
    const part = this.#parts[at] as Part;
    const source = this.#source(part);
    if ('id' in edge || edge.asked !== source) return; // `#edge` looks at these
    if (source.stopped) this.#edges[dir].delete(at);
    else if (!source.seeking) {
      // It has ended without calling anybody.
      this.#edges[dir].delete(at);
      this.#failed.set(part, { isOld: false });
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
      this.#failed.set(part, { isOld: false });
      this.#goOn(wish);
    }
  }

  // ------------------------------------------------------------------ places

  fraction(key: RowKey, share: number): number {
    const { at, source, id } = this.#of(key);
    if (!source) return 0;
    const [start = 0, end = 1] = this.#starts.slice(at, at + 2);
    return (start + source.fraction(id, share) * (end - start)) / (this.#starts.at(-1) as number);
  }

  /** The file of an id has to be in the list: see `placeBehind`. */
  seek(from: WindowFrom, dir: Direction, found: (key: RowKey | null) => void): void {
    if ('number' in from) throw new Error('A number belongs to one file.');
    if ('id' in from) {
      const { at, id } = this.#of(from.id);
      if (at < 0) throw new Error('The file of this row is not in the list.');
      this.#begin(at, { id }, dir, found);
      return;
    }
    const offset = from.fraction * (this.#starts.at(-1) as number);
    const after = this.#starts.findIndex((start) => start > offset);
    const at = after < 0 ? this.#parts.length - 1 : after - 1;
    const [start = 0, end = 1] = this.#starts.slice(at, at + 2);
    this.#begin(at, { fraction: (offset - start) / (end - start) }, dir, found);
  }

  /** The first record from the start of a file on; behind the last file, the last record. */
  seekFile(at: number, found: (key: RowKey | null) => void): void {
    this.#begin(at, startOf(1), 1, found);
  }

  #begin(at: number, from: WindowFrom, dir: Direction, found: (key: RowKey | null) => void): void {
    const before = this.#wish?.asked;
    this.#failed.clear();
    // As with one file, a search takes up what was stopped.
    for (const source of this.#open) if (source.stopped) source.moved();
    this.#go({ at, from, dir, isBack: false, first: at, found, asked: null });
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
        this.#noteNothing(part);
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
    if (this.#failed.size === 0) wish.found(null);
  }

  #ask(wish: Wish, source: Source): RecordId | null | 'later' {
    this.#forgetAsked(wish.at);
    wish.asked = source;
    return ask(source, wish.from, wish.dir, (later) => {
      if (this.#wish !== wish) return;
      if (later !== null) {
        this.#end(wish, later);
        return;
      }
      this.#noteNothing(this.#parts[wish.at] as Part);
      this.#goOn(wish);
    });
  }

  #end(wish: Wish, id: RecordId): void {
    this.#wish = null;
    this.#nothing.delete(this.#parts[wish.at] as Part);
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
    for (const failure of this.#failed.values()) failure.isOld = true;
    for (const source of this.#open) source.moved();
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
    let shown = 0;
    for (let at = first.at; at <= last.at; at++) {
      const part = this.#parts[at];
      const source = this.#source(part);
      if (!part || !source || part.isEmpty || this.#wasEmpty(part)) continue;
      this.#asked.add(part);
      shown += 1;
      const from = at === first.at ? first.id : this.#edgeOf(at, 1);
      const to = at === last.at ? last.id : this.#edgeOf(at, -1);
      const [one, other] = [from ?? to, to ?? from];
      if (one && other && source.has(one) && source.has(other)) source.look(one, other, dir);
    }
    this.#fetchAhead(dir === 1 ? last.at : first.at, dir, shown);
    this.#needed = this.#asked;
    this.#asked = new Set();
  }
  #edgeOf(at: number, dir: Direction): RecordId | null {
    const edge = this.#edges[dir].get(at);
    return edge && 'id' in edge ? edge.id : null;
  }
  /**
   * Opens the files that come next and looks for their first records, so that nobody waits at a
   * border. While they are counted only the next one: most of them may have nothing. With many
   * files on the screen there are fewer, as only so many views are kept.
   */
  #fetchAhead(at: number, dir: Direction, shown: number): void {
    let left = Math.max(1, Math.min(UI_FILES_AHEAD, UI_VIEWS_KEPT - shown));
    for (let next = at + dir; this.#parts[next] && left > 0; next += dir) {
      if (next !== at + dir && this.#waitsForCount(next)) return;
      if (this.#edge(next, dir) !== 'none') left -= 1;
    }
  }

  get note(): Source['note'] {
    if (this.stopped) return '';
    const open = this.#open;
    const waited = this.#wish?.asked ?? open.find(({ seeking }) => seeking);
    return waited?.note || open.find(({ note }) => note !== '')?.note || records.searching;
  }
  get isPartly(): boolean {
    return this.#open.some(({ isPartly }) => isPartly);
  }
  /** Never fewer than before, or the text would move at each border. */
  digits(keys: ReadonlySet<RowKey>): number {
    const byPart = new Map<Source, Set<RecordId>>();
    for (const key of keys) {
      const { source, id } = this.#of(key);
      if (source) byPart.set(source, (byPart.get(source) ?? new Set()).add(id));
    }
    for (const [source, ids] of byPart) this.#digits = Math.max(this.#digits, source.digits(ids));
    return this.#digits;
  }
}
