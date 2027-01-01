// The records on screen: joins the window cache, the folds and the scroller, and
// handles the keys and clicks of the rows.

import type { Editor } from './changes.ts';
import { allInView, viewAll } from './chosen.ts';
import { h, say } from './dom.ts';
import { type AppliedFilter, inFile, type LineRef, type Place } from './files.ts';
import { keyOf } from './folds.ts';
import { formatCount, formatPercent } from './format.ts';
import { mountGuides } from './guides.ts';
import {
  arrowAction,
  buildLines,
  editorLine,
  errorLine,
  findLine,
  type Line,
  occurrenceOf,
  valueLine,
} from './lines.ts';
import { Marks } from './marks.ts';
import { OneList } from './onelist.ts';
import { mountPresses } from './presses.ts';
import type {
  Direction,
  FileId,
  IndexProgress,
  RecordId,
  ValuePath,
  ViewRecord,
  WindowFrom,
} from './protocol/index.ts';
import { nthOf, numberText, renderLine, showFound } from './render.ts';
import { splitKey } from './rowkey.ts';
import { reloadFile } from './saveas.ts';
import { isWaiting, type Listed, Scroller, type Source } from './scroller.ts';
// biome-ignore lint/suspicious/noShadowRestrictedNames: the plan of phase 1 fixes this name.
import type { DataView, GoTarget, Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as files from './texts/files.ts';
import { fileFailed } from './texts/files_in_view.ts';
import * as reader from './texts/reader.ts';
import * as records from './texts/records.ts';
import * as viewBar from './texts/view_bar.ts';
import { shortLength } from './unit.ts';
import type { Opened, Windows } from './windows.ts';

/** Stands for a record in a container that has none, only an error row. */
const NO_RECORD: RecordId = '';
/** So many characters of expanded records are read for one count of all lines. The rest is estimated. */
const COUNTED_AT_ONCE = 256 * 1024;
/** Lines are kept for this many records … */
const KEPT_RECORDS = 1_000;
/** … or, when the records are long, for so many that together they have this many lines. */
const KEPT_LINES = 200_000;
/** So many records are kept in any case. It is more than fit on a screen. */
const KEPT_ALWAYS = 100;

/** How far a container is indexed. */
type Reached = Pick<IndexProgress, 'bytes' | 'records'>;

/** The JSON editor stands in place of a record, or as a new one above or below it. */
type Beside = 'instead' | 'above' | 'below';

/** The lines of a record, and what they were made from. */
interface Entry {
  lines: Line[];
  record: ViewRecord | null;
  error: Windows['syntaxError'];
  children: number | null;
  editor: Beside | null;
  opened: { path: LineRef['path']; opened: Opened }[];
  /** The change after which this was last found to be right. */
  checked: number;
}

/** Another text for each filter and search, and for each field that a search looks in. */
const nameOf = (filter: AppliedFilter | null): string =>
  filter ? JSON.stringify([filter.text, filter.search, filter.searchIn]) : '';

/** So many records has a short list at most: two windows bring them. */
const mostInLines = ({ client }: Session): number => 2 * (client.hello?.limits.windowRecords ?? 0);

/** The records of a place, as the scroller reads them. */
class Rows implements Source {
  readonly #session: Session;
  readonly #place: Place;
  readonly windows: Windows;
  readonly #marks: Marks | null;
  /** The oldest first. */
  readonly #entries = new Map<RecordId, Entry>();
  #lineCount = 0;
  /** How many lines expanded records take, and from what that was found. */
  readonly #sizes = new WeakMap<ViewRecord, Size>();
  /**
   * The bytes and the lines of the expanded records whose text was read, also of those that the page
   * has forgotten since. From them comes the estimate for the others: see `#rate`.
   */
  readonly #known = new Map<RecordId, { bytes: number; lines: number; change: string }>();
  /** The lines of a byte in `#known`; before one is known, in the starts that were read for this count. */
  #rate = { bytes: 0, lines: 0, isKnown: false };
  /** The characters that may still be read for the count that is being made. */
  #left = 0;
  hasMore = false;
  #changes = 0;
  #digits = 3;
  /** The id that its lines have. With several files in view it names the file, too. */
  readonly #name: (id: RecordId) => string;

  constructor(session: Session, place: Place, windows: Windows, name = (id: RecordId): string => id) {
    this.#name = name;
    this.#session = session;
    this.#place = place;
    this.windows = windows;
    // The status bar tells that a pattern was given up. It looks with every frame.
    const tell = () => session.emit('frame');
    this.#marks = place.filter && new Marks(place.filter, undefined, tell, windows.view.kind);
  }

  /** Its rows are in these elements, or are these elements. */
  drawn(...own: readonly HTMLElement[]): void {
    this.#marks?.look(...own);
  }

  get hasSearch(): boolean {
    return Boolean(this.#marks?.search);
  }

  /** Other rows are shown instead of these. */
  stop(): void {
    this.#marks?.stop();
  }

  /** Something in the cache is new: every entry is looked at again before it is used. */
  changed(): void {
    this.#changes += 1;
    for (const id of this.#entries.keys()) if (!this.has(id)) this.#drop(id);
  }

  /** The folds are new: no entry is right any more. */
  forget(): void {
    this.#entries.clear();
    this.#lineCount = 0;
  }

  #drop(id: RecordId): void {
    this.#lineCount -= this.#entries.get(id)?.lines.length ?? 0;
    this.#entries.delete(id);
  }

  #keep(id: RecordId, entry: Entry): void {
    this.#drop(id);
    this.#entries.set(id, entry);
    this.#lineCount += entry.lines.length;
    for (const oldest of this.#entries.keys()) {
      const { size } = this.#entries;
      if (size <= KEPT_ALWAYS || (size <= KEPT_RECORDS && this.#lineCount <= KEPT_LINES)) break;
      this.#drop(oldest);
    }
  }

  has(id: RecordId): boolean {
    if (id !== NO_RECORD) return this.windows.record(id) !== null;
    return this.windows.syntaxError !== null || this.#editorAt(id) !== null;
  }

  record(id: RecordId): ViewRecord | null {
    return this.windows.record(id);
  }

  lines(id: RecordId): readonly Line[] {
    const known = this.#entries.get(id);
    if (known?.checked === this.#changes) return known.lines;
    const facts = {
      record: this.windows.record(id),
      error: this.#errorAfter(id),
      children: this.#children(id),
      editor: this.#editorAt(id),
    };
    if (known && isRight(known, facts, (path) => this.windows.opened(id, path))) {
      known.checked = this.#changes;
      return known.lines;
    }
    const entry: Entry = { ...facts, opened: [], lines: [], checked: this.#changes };
    entry.lines = this.#build(id, entry);
    this.#keep(id, entry);
    return entry.lines;
  }

  #build(id: RecordId, { record, error, children, opened, editor }: Entry): Line[] {
    const { windows } = this;
    const { folds, file } = this.#place;
    const last = error ? [errorLine(this.#name(id), error, file.info.kind === 'json')] : [];
    const edited = editor ? [editorLine(this.#name(id), editor !== 'instead')] : [];
    if (id === NO_RECORD || editor === 'instead') return [...edited, ...last];
    const lines = buildLines({
      ...{ id, name: this.#name(id), record, folds, children },
      isMember: windows.view.kind === 'object',
      openWhole: this.#openWhole,
      opened: (path) => {
        const answer = windows.opened(id, path);
        // A record that was not cut is its own text, and not asked for.
        if (record?.cut || path.length > 0) opened.push({ path, opened: answer });
        return answer;
      },
    });
    const [first] = lines;
    // Closed again: nobody waits for its text any more.
    if (first && !first.isOpen && (first.kind === 'compact' || first.kind === 'raw')) windows.stopOpening(id);
    return editor === 'above' ? [...edited, ...lines, ...last] : [...lines, ...edited, ...last];
  }

  #editorAt(id: RecordId): Beside | null {
    const { editor } = this.#place;
    if (!editor) return null;
    if (editor.id !== null) {
      if (editor.id !== id) return null;
      return editor.isNew ? 'below' : 'instead';
    }
    const isFirst =
      id === NO_RECORD
        ? this.windows.isEmpty
        : this.windows.record(id) !== null && this.windows.next(id, -1) === 'end';
    return isFirst ? 'above' : null;
  }

  /** The line of the editor, when its record is here. `near`: a record on the screen. */
  editorLine(near: RecordId): Line | null {
    const { editor } = this.#place;
    let id = editor?.id ?? near;
    if (editor?.id === null) {
      for (let above = this.windows.next(id, -1); typeof above === 'object'; ) {
        id = above.id;
        above = this.windows.next(id, -1);
      }
    }
    if (!editor || !this.has(id)) return null;
    return this.lines(id).find(({ kind }) => kind === 'editor') ?? null;
  }

  /** The error row belongs to the last record. */
  #errorAfter(id: RecordId): Windows['syntaxError'] {
    const { syntaxError } = this.windows;
    if (!syntaxError || id === NO_RECORD) return syntaxError;
    return this.windows.record(id) && this.windows.next(id, 1) === 'end' ? syntaxError : null;
  }

  #children(id: RecordId): number | null {
    return this.#place.profile?.members?.find((member) => member.id === id)?.children ?? null;
  }

  /** What could not be read is asked for again only when that is wanted. */
  forgetFailure(id: RecordId, { at }: Line): void {
    const hasFailed = this.lines(id).some(
      (line) => line.at === at && line.kind === 'waiting' && line.reason !== undefined,
    );
    if (hasFailed) this.windows.stopOpening(id);
  }

  draw(line: Line): HTMLElement {
    if (line.kind === 'editor') return editorRow(this.#session.editors?.editor.element() ?? null);
    return renderLine(line, this.windows.record(recordOf(line)), this.#session.look.wrap, this.#marks);
  }

  next(id: RecordId, dir: Direction): RecordId | 'pending' | 'end' {
    if (id === NO_RECORD) return 'end';
    if (!this.windows.record(id)) return 'pending'; // `changed` finds that out
    const next = this.windows.next(id, dir);
    return typeof next === 'string' ? next : next.id;
  }

  failure(dir: Direction): Text | null {
    const message = this.windows.failure(dir)?.message;
    if (message === undefined) return null;
    const { name } = this.#place.file.info;
    // Between the rows of two other files nobody knows whose records are missing.
    return this.#name(NO_RECORD) === NO_RECORD ? message : fileFailed(name, message);
  }

  retry(): void {
    this.windows.retry();
  }

  /** The bytes of the container, or of the file from its start on while its end is not known. */
  get length(): number {
    const { start, end } = this.windows.view;
    return (end ?? this.#place.file.info.size) - start;
  }

  fraction(id: RecordId, share: number): number {
    const record = this.windows.record(id);
    if (!record || this.length <= 0) return 0;
    const offset = record.at - this.windows.view.start + share * (record.bytes ?? 0);
    return Math.min(1, Math.max(0, offset / this.length));
  }

  inLines(): Listed | null {
    const { filter, count } = this.#place;
    // A filter or a search leaves as many as match, once they are counted.
    const matched = count?.done && !count.cancelled ? count.matched : null;
    const total = filter ? matched : this.windows.view.records;
    const of = nameOf(filter);
    const length = shortLength(this.#place, of, total, mostInLines(this.#session));
    return length === null ? null : this.listed(length);
  }

  listed(total: number): Listed {
    const { windows } = this;
    if (windows.isEmpty && this.has(NO_RECORD)) return { rows: [NO_RECORD], isWhole: true, isComing: false };
    windows.complete();
    this.#learn();
    const { records, isComing } = windows;
    const [first, last] = [records[0], records.at(-1)];
    if (!first || !last) return { rows: total > 0 ? [total] : [], isWhole: false, isComing };
    const ids = records.map(({ id }) => id);
    if (windows.all) return { rows: ids, isWhole: true, isComing: false };
    // New records are in no number, and none of them is far from here.
    const missing = Math.max(0, total - records.filter(({ number }) => number !== null).length);
    const above = Math.min(missing, this.#missingAbove(first, last, missing));
    const rows = [above, ...ids, missing - above].filter((row) => row !== 0);
    return { rows, isWhole: false, isComing };
  }

  /** How many of the records that are not here stand above the first one that is. */
  #missingAbove(first: ViewRecord, last: ViewRecord, missing: number): number {
    const { windows } = this;
    if (windows.hasEnded(-1)) return 0;
    if (windows.hasEnded(1)) return missing;
    if (!this.#place.filter && first.number !== null) return first.number - 1;
    // Under a filter nobody knows it. They are as dense above as below.
    const [above, below] = [this.fraction(first.id, 0), 1 - this.fraction(last.id, 1)];
    return above + below > 0 ? Math.round((missing * above) / (above + below)) : 0;
  }

  size(id: RecordId): number {
    const editor = this.#editorAt(id);
    const beside = (editor ? 1 : 0) + (this.#errorAfter(id) ? 1 : 0);
    if (id === NO_RECORD || editor === 'instead') return Math.max(1, beside);
    const record = this.windows.record(id);
    if (!record || !this.#place.folds.isOpen(id, [])) return 1 + beside;
    return (this.#sizeRead(id, record, beside) ?? this.#sizeAbout(id, record)) + beside;
  }

  #changeOf(id: RecordId): string {
    const { folds } = this.#place;
    return `${folds.changeOf(id)} ${folds.depth}`;
  }

  /** The lines of an expanded record whose text is here. `null`: it is not, or the next count has to read it. */
  #sizeRead(id: RecordId, record: ViewRecord, beside: number): number | null {
    const opened = this.windows.openedNow(id);
    if (opened === null || opened.state === 'pending') return null;
    const entry = this.#entries.get(id);
    const change = this.#changeOf(id);
    let lines = entry?.checked === this.#changes ? entry.lines.length - beside : null;
    // The text of a record that was not cut is its own.
    const from = record.cut ? opened : null;
    lines ??= this.#sizeKept(id, record, from, change);
    if (lines === null) {
      if (this.#left <= 0) {
        this.hasMore = true;
        return null;
      }
      this.#left -= opened.state === 'text' ? opened.text.length : record.text.length;
      lines = this.#sizeOf(id, record, opened, from, change);
    }
    // One of which only a part is shown says nothing of the others.
    if (opened.state === 'text' && !opened.cut) this.#known.set(id, { bytes: opened.bytes, lines, change });
    return lines;
  }

  /** An estimate for an expanded record that was not read. */
  #sizeAbout(id: RecordId, record: ViewRecord): number {
    const bytes = record.bytes ?? record.text.length;
    const { isKnown } = this.#rate;
    const isWhole = record.bytes === null || record.bytes <= this.#openWhole;
    const byRate = () => Math.max(2, Math.round((bytes * this.#rate.lines) / Math.max(1, this.#rate.bytes)));
    if (isKnown && isWhole) return byRate();
    const change = this.#changeOf(id);
    const start = { state: 'text' as const, ...startOf(record), cut: true };
    let lines = this.#sizeKept(id, record, 'start', change);
    if (lines === null) {
      if (this.#left <= 0 && this.#rate.bytes > 0) return byRate();
      this.#left -= record.text.length;
      lines = this.#sizeOf(id, record, start, 'start', change);
    }
    const size = Math.max(2, Math.round(lines * partsOf(record, this.#openWhole)));
    if (!isKnown && isWhole) {
      this.#rate.bytes += bytes;
      this.#rate.lines += size;
    }
    return size;
  }

  #sizeKept(id: RecordId, record: ViewRecord, from: Size['from'], change: string): number | null {
    const kept = this.#sizes.get(record);
    if (kept?.from !== from || kept.change !== change) return null;
    return kept.inside.every(({ path, opened }) => this.windows.openedNow(id, path) === opened)
      ? kept.lines
      : null;
  }

  #sizeOf(id: RecordId, record: ViewRecord, root: Opened, from: Size['from'], change: string): number {
    const inside: { path: LineRef['path']; opened: Opened | null }[] = [];
    const { length } = buildLines({
      ...{ id, record, folds: this.#place.folds, children: null },
      isMember: this.windows.view.kind === 'object',
      openWhole: this.#openWhole,
      opened: (path) => {
        if (path.length === 0) return root;
        const opened = this.windows.openedNow(id, path);
        inside.push({ path, opened });
        return opened ?? { state: 'pending' };
      },
    });
    this.#sizes.set(record, { from, change, inside, lines: length });
    return length;
  }

  /** Reads what is new for the count, and finds the rate for the rest. */
  #learn(): void {
    this.#left = COUNTED_AT_ONCE;
    this.hasMore = false;
    const { folds } = this.#place;
    for (const record of this.windows.records) if (folds.isOpen(record.id, [])) this.size(record.id);
    const rate = { bytes: 0, lines: 0, isKnown: false };
    for (const [id, { bytes, lines, change }] of this.#known) {
      if (change !== this.#changeOf(id) || !folds.isOpen(id, [])) {
        this.#known.delete(id);
        continue;
      }
      rate.bytes += bytes;
      rate.lines += lines;
      rate.isKnown = true;
    }
    this.#rate = rate;
  }

  get state(): string {
    const { folds } = this.#place;
    const { rev, isOutdated } = this.windows;
    return `${folds.changes} ${folds.depth} ${rev} ${isOutdated}`;
  }

  get #openWhole(): number {
    return this.#session.client.hello?.limits.openWhole ?? 0;
  }

  get isAnyOpen(): boolean {
    return this.#place.folds.isAnyOpen;
  }

  seek(from: WindowFrom, dir: Direction, found: (id: RecordId | null) => void): void {
    const none = () => (this.has(NO_RECORD) ? NO_RECORD : null);
    if (this.hasNoMatch) {
      found(none());
      return;
    }
    this.windows.seek(from, dir, (record) => {
      this.changed(); // the cache is new, and `found` reads it before `onChange` comes
      found(record?.id ?? none());
    });
  }

  stopSeek(): void {
    this.windows.stopSeek();
  }

  get seeking(): boolean {
    return this.windows.seeking;
  }

  /** `view.records` counts those of the file. A new one, or a changed one, can be here all the same. */
  get isEmpty(): boolean {
    if (this.has(NO_RECORD) || !this.windows.isEmpty) return false;
    return !this.windows.view.records || this.hasNoMatch;
  }

  /** Every record was counted, and none matches. */
  get isCountedEmpty(): boolean {
    const { count } = this.#place;
    return count?.done === true && count.matched === 0;
  }

  /**
   * Nothing is listed, so nobody has to look. After a change only the server knows that: a record
   * that is deleted, or was changed, stays listed and is not counted, also when it is changed back.
   */
  get hasNoMatch(): boolean {
    const { count, rev } = this.#place.file.pending;
    return this.isCountedEmpty && count === 0 && rev === 0;
  }

  look(top: RecordId, bottom: RecordId, dir: Direction): void {
    if (top !== NO_RECORD) this.windows.look(top, bottom, dir);
  }

  /** Records behind the indexed part cannot be read yet: that is so in a document, not in lines. */
  get isPartly(): boolean {
    const { file, path } = this.#place;
    return this.windows.view.records === null && (file.info.kind === 'json' || path.length > 0);
  }

  get isNarrowed(): boolean {
    return this.#place.filter !== null;
  }

  hasEnded(dir: Direction): boolean {
    return this.windows.hasEnded(dir);
  }

  get stopped(): boolean {
    return this.windows.stopped !== null;
  }

  moved(): void {
    this.windows.moved();
  }

  isFirstRecord(id: RecordId): boolean {
    return this.windows.record(id)?.number === 1;
  }

  get note(): Text | '' {
    if (this.stopped) return ''; // the line with the button `common.goAhead` tells it
    const { checked } = this.windows;
    if (checked > 0) return records.searchingChecked(checked);
    return this.isPartly ? records.readingFile : records.searching;
  }

  digits(ids: ReadonlySet<RecordId>): number {
    const { records } = this.windows.view;
    if (records !== null) return Math.max(3, formatCount(records).length);
    for (const id of ids) {
      const record = this.windows.record(id);
      if (record) this.#digits = Math.max(this.#digits, numberText(record).length);
    }
    return this.#digits;
  }
}

/** What was found to be the size of an expanded record. */
interface Size {
  readonly lines: number;
  /** The text that was asked for; `null`: the record has all of its own; `start`: only of its start. */
  readonly from: Opened | null | 'start';
  /** The folds then. */
  readonly change: string;
  /** What was opened in it. */
  readonly inside: readonly { path: LineRef['path']; opened: Opened | null }[];
}

const startOf = ({ text, bytes }: ViewRecord) => ({ text, bytes: bytes ?? text.length });

/**
 * How often the start of a record, of which the lines are known, goes into all of it. Of one that is
 * not sent whole only the first items will be shown.
 */
function partsOf({ text, bytes }: ViewRecord, openWhole: number): number {
  return bytes === null || bytes > openWhole ? 1 : Math.max(1, bytes / Math.max(1, text.length));
}

function isRight(
  entry: Entry,
  now: Pick<Entry, 'record' | 'error' | 'children' | 'editor'>,
  openedNow: (path: LineRef['path']) => Opened,
): boolean {
  return (
    entry.record === now.record &&
    entry.error === now.error &&
    entry.children === now.children &&
    entry.editor === now.editor &&
    entry.opened.every(({ path, opened }) => openedNow(path) === opened)
  );
}

/** The id of its record, also when that of the line names the file. */
const recordOf = ({ id }: Line): RecordId => splitKey(id).id;

/** The rows around the elements of the JSON editor. */
const editorRows = new WeakMap<HTMLElement, HTMLElement>();

/** Always the same one for an element: one that is moved in the page loses the focus. */
function editorRow(element: HTMLElement | null): HTMLElement {
  const known = element && editorRows.get(element);
  if (known?.contains(element)) return known;
  const row = h('div.row.k-editor', { role: 'listitem' }, element);
  if (element) editorRows.set(element, row);
  return row;
}

/** A share, and neither the start nor the end as such: these lead to a record. */
const isInside = (target: GoTarget): boolean =>
  typeof target === 'object' && 'fraction' in target && target.fraction < 1;

/** A place in a file of the list. Without an anchor it is the first record. */
type Start = Pick<Place, 'anchor' | 'fraction' | 'current'> & { file: FileId };

const pick = ({ anchor, fraction, current }: Place) => ({ anchor, fraction, current });

/** The host is the element `#viewport`. */
export function mountDataView(host: HTMLElement, session: Session): DataView {
  let place: Place | null = null;
  let rows: Rows | null = null;
  /** Several files in view as one list. `rows` and `place` are those of the first row then. */
  let list: OneList<Rows> | null = null;
  /**
   * Where the list was put, until that is on the screen: before then `Session.place` can be another
   * file, and the list can be made again. `by` and `seen`: another anchor there is a newer wish.
   */
  let put: { start: Start; by: Place; seen: Place['anchor'] } | null = null;
  let stopListening = () => {};
  /**
   * The last "Go to", or the record of several files that was gone to, until its rows are on the screen and no other view is on its way: one that takes
   * the place of these rows has to go there, too. `among`: the list in which it was asked for, see
   * `listOf`; `null`: its view was not open yet. `seen`: another anchor there is a newer wish.
   */
  let wish: {
    place: Place;
    target: GoTarget | { line: LineRef };
    among: Place | string | null;
    seen: Place['anchor'];
  } | null = null;
  const reached = new WeakMap<Place, Reached>();
  /** The thumb is being dragged, and this is the last indexed record to which it has led. It is not asked for with every move. */
  let drag: { to: number | null } | null = null;

  /** The JSON editor for which the rows were made. */
  let edited: Editor | null = null;
  /** It was opened, and nobody has seen it yet. */
  let isHidden = false;

  const scroller = new Scroller(host, {
    frame() {
      if (list) standAtTop(list);
      const { anchor } = scroller;
      const id = anchor && (list ? splitKey(anchor.id).id : anchor.id);
      if (place && rows && id && rows.has(id) && (!list || list.partOf(anchor.id)?.place === place)) {
        const isSeen = wish?.place === place && wish.seen === place.anchor;
        place.anchor = { ...anchor, id };
        place.fraction = rows.fraction(id, 0);
        if (wish && isSeen) wish.seen = place.anchor;
      }
      endWish();
      const flow = host.querySelector<HTMLElement>('.flow');
      if (flow) drawn(flow);
      guides.refresh();
      session.emit('frame');
    },
    current() {
      const { current } = scroller;
      const own = current && list ? (list.partOf(current.id)?.place ?? null) : place;
      if (own) own.current = current && refOf(current);
      session.emit('current');
    },
    left() {
      wish = null;
    },
    drag(fraction) {
      drag ??= { to: null };
      session.goTo(fraction >= 1 ? 'last' : { fraction });
    },
    release() {
      drag = null;
    },
    tip(fraction) {
      const record = topRecord();
      const number = record ? numberText(record) : '';
      const share = formatPercent(fraction);
      return number ? records.scrollTip(number, share) : data(share); // not a text: a percentage
    },
    isOff: () => isOff(),
    told: (line, said) => (list ? toldInList(list, line, said) : said),
  });

  const guides = mountGuides(host, {
    lineAt: (row) => scroller.lineAt(row),
    linesOf: (line) => rowsOf(line)?.lines(recordOf(line)) ?? [],
    recordOf: (line) => rowsOf(line)?.record(recordOf(line)) ?? null,
    isOff: () => isOff(),
  });

  /** The file of the line that a reader has heard last. */
  let heard: string | null = null;
  /** The number of a record says nothing when that of the line before is one of another file. */
  function toldInList(of: OneList<Rows>, line: Line, said: Text): Text {
    const part = of.partOf(line.id);
    if (!part) return said;
    const isAlready = heard === part.key;
    heard = part.key;
    // The reason why something is missing names the file.
    if (!of.joined.record(line.id)) return said;
    const above = line.path.length === 0 ? of.joined.next(line.id, -1) : line.id;
    const isFirst = above === 'end' || (above !== 'pending' && of.partOf(above) !== part);
    return isAlready && !isFirst ? said : reader.inFile(part.file.info.name, said);
  }

  const topRecord = () => (scroller.anchor && source()?.record(scroller.anchor.id)) ?? null;

  /** What the scroller reads. */
  const source = (): Source | null => list?.joined ?? rows;
  /** What others get of a line: the id of its record, and with several files in view its file. */
  function refOf({ id, key, path, kind }: LineRef): LineRef {
    const part = list?.partOf(id);
    return part ? { id: splitKey(id).id, file: part.file.info.id, key, path, kind } : { id, key, path, kind };
  }
  /** The same line for the scroller. */
  const lineOf = (line: LineRef): LineRef => (list ? { ...line, id: list.keyOf(line, place) } : line);
  const placeOf = (line: Line): Place | null => (list ? (list.partOf(line.id)?.place ?? null) : place);
  const rowsOf = (line: Line): Rows | null => (list ? (list.partOf(line.id)?.rows ?? null) : rows);

  /** Rows are on the screen: they get their marks, and the first row of each other file its line. */
  function drawn(flow: HTMLElement): void {
    if (!list) {
      rows?.drawn(flow);
      if (rows?.hasSearch) showFound(flow);
      return;
    }
    // With few matches in each, many files are on the screen: each looks at its own rows only.
    const files = new Map<Rows, HTMLElement[]>();
    let above: string | null = null;
    for (const row of flow.querySelectorAll<HTMLElement>('.row')) {
      const line = scroller.lineAt(row);
      if (!line) continue;
      const { file } = splitKey(line.id);
      row.classList.toggle('file-start', above !== null && above !== file);
      above = file;
      const own = rowsOf(line);
      if (own) files.set(own, [...(files.get(own) ?? []), row]);
    }
    for (const [own, drawnRows] of files) own.drawn(...drawnRows);
    if ([...files.keys()].some(({ hasSearch }) => hasSearch)) showFound(flow);
  }

  /** `Session.place` is that of the first row. */
  function standAtTop(of: OneList<Rows>): void {
    const part = scroller.anchor && of.partOf(scroller.anchor.id);
    if (part) {
      put = null;
      session.standAt(part.file);
    }
    follow(of);
  }
  function follow(of: OneList<Rows>): void {
    const part = of.parts.find((one) => one.place === session.place);
    if (!part || part.place === place) return;
    ({ place, rows } = part);
  }

  // ------------------------------------------------- in place of the records

  const said = h('span');
  const remedy = h('button.btn', { type: 'button' });
  /** Other files have matches. It is in the message only then. */
  const elsewhere = h('button.btn', {
    type: 'button',
    onclick: () => {
      session.choose(viewAll(session.chosen, session.listed)); // as `All files` at the side
      host.focus(); // the button goes
    },
  });
  const message = h('div.nothing', { role: 'status', hidden: true }, said, remedy);

  /** The container has records, but none of them matches. That it has none at all, `banner.ts` says. */
  const hasNoMatch = () =>
    scroller.nothing === 'empty' &&
    Boolean(place?.filter) &&
    // All of them can be new ones.
    (list !== null || rows?.windows.view.records !== 0 || Boolean(place?.count?.total));

  /** Below the records that were found, when the user has stopped the search. */
  const stoppedText = h('span');
  const searchOn = h('button.btn', { type: 'button', onclick: () => resume() }, common.goAhead);
  const stoppedLine = h('div.search-stopped', { role: 'status', hidden: true }, stoppedText, searchOn);

  function resume(): void {
    // First the search for a place, which the stopped one may have been.
    scroller.resume();
    if (list) for (const part of list.parts) part.rows?.windows.searchOn();
    else rows?.windows.searchOn();
    host.focus();
  }

  /** What the line below the records says, also in their place. */
  let stoppedSaid: Text | '' = '';

  function tellStopped(): void {
    const stopped = list
      ? list.parts.map((part) => part.rows?.windows.stopped ?? null)
      : [rows?.windows.stopped ?? null];
    const numbers = stopped.filter((one) => one !== null);
    const isStopped = place === session.place && numbers.length > 0;
    const checked = isStopped ? numbers.reduce((sum, one) => sum + one, 0) : null;
    stoppedSaid =
      checked === null || checked === 0 ? records.searchStopped : records.searchStoppedChecked(checked);
    say(stoppedText, stoppedSaid);
    const hadFocus = stoppedLine.contains(document.activeElement);
    // Without any record on screen, the message in their place tells it.
    stoppedLine.hidden = checked === null || scroller.nothing === 'stopped';
    // Moving on takes the line away, and the focus must not go with it.
    if (stoppedLine.hidden && hadFocus) host.focus();
    // Not in the view: it would lie over the last rows.
    if (!stoppedLine.hidden && !stoppedLine.isConnected) host.after(stoppedLine);
  }

  const isFocusLost = () => document.activeElement === null || document.activeElement === document.body;

  /** There is no file, and the records of the next one are not on the screen yet. */
  let isBetweenFiles = false;
  // A page that begins without one: the button that opens one is hidden with its screen. What
  // it looks like is told once the server has said what is open.
  session.on('look', () => {
    if (session.client.hello && session.files.length === 0) isBetweenFiles = true;
  });

  /**
   * Without a file the records are hidden, and what is hidden cannot have the focus: it is
   * lost when somebody gives it to them then, as the drawer does on a switch of the session.
   */
  function takeFocusBack(): void {
    if (!isBetweenFiles || !place || host.closest('[hidden]')) return;
    isBetweenFiles = false;
    if (isFocusLost()) host.focus();
  }

  /** Whether the button `common.goAhead` showed when it was last looked at. */
  let isOffered = false;

  /** `Cancel` goes away when it is pressed. The focus goes on to what takes it back. */
  function handFocusOn(): void {
    const button = !stoppedLine.hidden
      ? searchOn
      : !message.hidden && scroller.nothing === 'stopped'
        ? remedy
        : null;
    if (button && !isOffered && (isFocusLost() || document.activeElement?.id === 'st-cancel')) button.focus();
    isOffered = button !== null;
  }

  function tellState(): void {
    tellStopped();
    tellNothing();
    handFocusOn();
    takeFocusBack();
  }

  function tellNothing(): void {
    // In a list the rows of the file say so, and those of the others are to be seen.
    if (!list && session.place?.isBroken) {
      tellInstead(files.fault, common.tryAgain, () => session.tryAgain());
    } else if (place === session.place && scroller.nothing === 'stopped') {
      tellInstead(stoppedSaid, common.goAhead, resume);
    } else if (place && place === session.place && hasNoMatch()) {
      const { inView } = session;
      const text = list ? viewBar.noMatchInFiles(inView.length) : viewBar.noMatchIn(place.file.info.name);
      // Those of a list inside of a file are not in the count of the files.
      const all = place.path.length === 0 ? session.tallies.all : null;
      const isAll = allInView(session.chosen, session.listed) === true;
      const hasOthers = all !== null && all.is !== 'failed' && !isAll;
      const showAll = () => {
        void session.setSearch('', { isNow: true, searchIn: null });
        void session.setFilter('');
      };
      tellInstead(text, viewBar.showAll, showAll, hasOthers ? all.matched : 0);
    } else {
      hideMessage();
    }
  }

  function hideMessage(): void {
    if (message.hidden) return;
    const hadFocus = message.contains(document.activeElement);
    message.hidden = true;
    if (hadFocus) host.focus();
  }

  /** @param others  so many matches are in files that are not in view */
  function tellInstead(text: Text | '', action: Text, run: () => void, others = 0): void {
    say(said, text);
    if (others === 0) {
      if (elsewhere === document.activeElement) host.focus();
      elsewhere.remove();
    } else {
      say(elsewhere, viewBar.lookInAll(others));
      if (elsewhere.nextElementSibling !== remedy) remedy.before(elsewhere);
    }
    say(remedy, action);
    remedy.onclick = run;
    message.hidden = false;
    if (!message.isConnected) host.append(message);
  }

  /** The rows are out of date, or something stands over them. */
  const isOff = () => scroller.waiting || !message.hidden;

  // ---------------------------------------------------------------- showing

  function show(next: Place): void {
    const isSame = next === place;
    const was = place;
    stopListening();
    place = next;
    drag = null;
    wanted = null;
    edited = next.editor;
    isHidden = false;
    const { windows } = next;
    if (session.inView.length > 1 && next.path.length === 0) {
      showList(next, was);
      return;
    }
    leaveList();
    rows?.stop();
    const shown = windows && new Rows(session, next, windows);
    rows = shown;
    const listening = windows && [
      windows.onChange(() => {
        shown?.changed();
        scroller.changed();
        reveal();
        findWanted();
      }),
      // What the thumb waits for does not come any more.
      windows.onFailure(() => scroller.recount(true)),
    ];
    stopListening = () =>
      listening?.forEach((stop) => {
        stop();
      });
    applyLook();
    // Without rows it waits for them, unless it was for another list.
    if (!rows && wish?.among !== null && wish?.among !== next) wish = null;
    scroller.show(rows, next, isSame, rows ? takeWish(next) : undefined);
    if (!windows && next.failed) scroller.fail();
    session.emit('frame');
  }

  function leaveList(): void {
    list?.stop();
    list = null;
    put = null;
    heard = null;
  }

  /** The first record on the screen, or where it was, in the files that are in view now. */
  function showList(next: Place, was: Place | null): void {
    const before = list;
    if (!before) rows?.stop();
    const made: OneList<Rows> = new OneList<Rows>(
      session,
      (place, windows, name) => new Rows(session, place, windows, name),
      {
        changed: (hold) => changedList(made, hold),
        failed: (why) => session.tell(why),
        length(total) {
          const files = made.parts.map(({ key }) => key).join(' ');
          const of = `${files} ${nameOf(session.place?.filter ?? null)}`;
          return shortLength(session, of, total, mostInLines(session));
        },
        draw: (line) => renderLine(line, null, session.look.wrap, null),
      },
      before,
    );
    // Another place is shown when files are chosen, and then the first row stays where it is.
    const isIn =
      was !== null &&
      was.path.length === 0 &&
      (before !== null || made.parts.some((part) => part.place === was));
    const isPut = put !== null && !(put.by === next && put.seen !== next.anchor);
    const from = isIn ? was : next;
    const start = put && isPut ? put.start : { ...pick(from), file: from.file.info.id };
    const { file: own, anchor, current, fraction } = start;
    const key = made.placeFor(`${own}/${anchor?.id ?? 'unread'}`, before?.keys ?? [`${own}`]); // not a text: an id
    list = made;
    edited = session.changes.edited?.editor ?? null;
    rows = made.parts.find((part) => part.place === next)?.rows ?? null;
    applyLook();
    const isThere = anchor !== null && key === `${own}/${anchor.id}`;
    const first = key === null ? null : isThere ? { ...anchor, id: key } : { id: key, line: 0, px: 0 };
    const file = key === null ? undefined : made.partOf(key)?.file.info.id;
    if (file === undefined) put = null;
    else {
      const begun = { file, anchor: null, fraction: 0, current: null };
      put = { start: file === own ? start : begun, by: next, seen: next.anchor };
    }
    scroller.setTicks(null);
    scroller.show(
      made.joined,
      {
        anchor: first,
        fraction: key === null ? 1 : fraction,
        current: current && lineOf({ ...current, file: own }),
      },
      was === next || before !== null,
      rows ? takeWish(next) : undefined,
    );
    session.emit('frame');
  }

  function changedList(of: OneList<Rows>, hold: string | undefined): void {
    if (list !== of) return;
    const part = place && of.parts.find((one) => one.place === place);
    if (part) rows = part.rows;
    scroller.changed(hold);
    reveal();
    findWanted();
  }

  function applyLook(): void {
    const { wrap, colours } = session.look;
    host.classList.toggle('wrap', wrap);
    host.classList.toggle('plain', !colours);
    scroller.setWrap(wrap);
  }

  session.on('look', () => {
    applyLook();
    scroller.recolour(); // the theme may be another one
  });
  session.on('count place', () => {
    if (list) return;
    scroller.setTicks(session.place?.count?.ticks ?? null);
    scroller.recount(); // how many match can be known now
    if (!rows || place !== session.place || place?.windows !== rows.windows) return;
    if (rows.hasNoMatch) {
      if (scroller.nothing === null) scroller.none();
    } else if (scroller.nothing === 'empty' && place.count?.matched) {
      scroller.changed(); // the file grew, and now there is a match
    }
  });
  session.on('frame filter count place', tellState);
  // Only the message: `tellState` gives the focus back, once.
  session.on('counts', tellNothing);
  // Files can come into view, or go, while the place stays.
  session.on('files', () => {
    if (!place || place !== session.place || place.path.length > 0) return;
    const { inView } = session;
    if (list ? !list.isOf(inView) : inView.length > 1) show(place);
  });
  // A count tells the list which files it need not open.
  session.on('counts files changes index', () => list?.joined.changed());
  session.on('place', () => {
    if (list) follow(list);
  });
  session.on('filter place', () => host.classList.toggle('stale', Boolean(session.place?.refused)));
  session.on('place', () => {
    if (session.place) return;
    stopListening(); // the last file was closed
    place = null;
    isBetweenFiles = true;
    leaveList();
    rows?.stop();
    rows = null;
    scroller.show(null, { anchor: null, fraction: 0, current: null }, false);
  });
  session.on('profile', () => {
    if (list) for (const part of list.parts) part.rows?.changed();
    else rows?.changed();
    scroller.changed();
  });

  session.on('changes', () => {
    if (list) {
      lookForEditor(list);
      return;
    }
    if (!place || place !== session.place || edited === place.editor) return;
    edited = place.editor;
    // Without a view there are no rows. They come with the next one.
    if (!rows) return;
    rows.changed();
    scroller.changed();
    isHidden = edited !== null;
    reveal();
  });

  function lookForEditor({ parts, joined }: OneList<Rows>): void {
    const now = session.changes.edited?.editor ?? null;
    if (now === edited) return;
    edited = now;
    for (const part of parts) part.rows?.changed();
    joined.changed();
    isHidden = now !== null;
    reveal();
  }

  /** Brings the JSON editor into sight that was just opened, as soon as its record is here. */
  function reveal(): void {
    if (!isHidden) return;
    // In a list it can stand in another file than the first row.
    const own = list ? session.changes.edited : place;
    const ownRows = list ? (list.parts.find((part) => part.place === own)?.rows ?? null) : rows;
    const near = (list && own?.current?.id) || own?.anchor?.id || NO_RECORD;
    const line = ownRows?.editorLine(near);
    if (!line) return;
    isHidden = false;
    scroller.select(line);
  }

  function update(change: () => void, pin?: LineRef, lower?: number, isNews?: boolean): void {
    scroller.update(
      () => {
        change();
        if (list) for (const part of list.parts) part.rows?.forget();
        else rows?.forget();
        applyLook();
      },
      pin && lineOf(pin),
      lower,
      isNews,
    );
  }

  // ----------------------------------------------------------------- places

  session.client.on('index.progress', ({ file, container, bytes, records }) => {
    const tab = session.files.find(({ info }) => info.id === file);
    for (const known of [tab?.place, place]) {
      if (known?.file.info.id !== file || JSON.stringify(known.path) !== JSON.stringify(container)) continue;
      reached.set(known, { bytes, records });
    }
  });

  function reachedOf(of: Place): Reached {
    const { file, path } = of;
    const known = reached.get(of);
    if (known) return known;
    return path.length > 0
      ? { bytes: 0, records: 0 }
      : { bytes: file.indexed * file.info.size, records: file.found };
  }

  /** What tells one list from another: the files in view, or the place that is shown alone. */
  const listOf = (shown: Place) => (list ? list.keys.join(' ') : shown);

  /** How the last "Go to" goes on in the rows that are shown now, when they are of the same list. */
  function takeWish(next: Place): (() => void) | undefined {
    const asked = wish;
    wish = null;
    if (!asked) return;
    const { place: of, target, among, seen } = asked;
    const isStill = among === null ? of === next : among === listOf(next) && of.anchor === seen;
    if (!isStill) return;
    return () => (typeof target === 'object' && 'line' in target ? showLine(target.line) : goTo(target));
  }
  function endWish(): void {
    if (wish?.among != null && !scroller.isOnItsWay && !session.isViewComing) wish = null;
  }
  // A filter that is refused, or called back, brings no other view.
  session.on('filter', endWish);

  function goTo(target: GoTarget): void {
    if (!place) return;
    wish = { place, target, among: rows && listOf(place), seen: place.anchor };
    if (!rows) return;
    if (list) {
      goInList(list, target);
      return;
    }
    if (typeof target === 'object' && 'number' in target) {
      scroller.jump({ number: target.number }, 1, 'select');
      return;
    }
    const fraction = target === 'first' ? 0 : target === 'last' ? 1 : target.fraction;
    if (isInside(target) && scroller.goToShare(fraction)) return;
    const { bytes, records } = reachedOf(place);
    if (rows.isPartly && fraction > 0 && fraction * rows.length >= bytes) {
      if (drag?.to === records) return;
      if (drag) drag.to = records;
      if (records > 0) scroller.jump({ number: records }, -1, 'above-note');
      else scroller.jump({ fraction: 0 }, 1, 'top');
      return;
    }
    if (drag) drag.to = null;
    if (fraction >= 1) scroller.jump({ fraction: 1 }, -1, 'bottom');
    else scroller.jump({ fraction }, 1, target === 'first' ? 'select' : 'top');
  }

  /** In a list of several files the rows that take the place of these go to the line, too. */
  function showLine(line: LineRef): void {
    scroller.showLine(lineOf(line)); // which ends the jump before it
    if (place && list) wish = { place, target: { line }, among: listOf(place), seen: place.anchor };
    endWish();
  }

  /** A number is one of the file of the first row, the rest are places in the whole list. */
  function goInList(of: OneList<Rows>, target: GoTarget): void {
    if (typeof target === 'object' && 'number' in target) {
      const part = of.parts.find((one) => one.place === place);
      if (!part) return;
      of.joined.countIn(part);
      scroller.jump({ number: target.number }, 1, 'select');
      return;
    }
    const fraction = target === 'first' ? 0 : target === 'last' ? 1 : target.fraction;
    if (isInside(target) && scroller.goToShare(fraction)) return;
    if (fraction >= 1) scroller.jump({ fraction: 1 }, -1, 'bottom');
    else scroller.jump({ fraction }, 1, target === 'first' ? 'select' : 'top');
  }

  // ------------------------------------------------------ what a line can do

  function fold(line: Line, fully = false): void {
    if (line.kind !== 'raw') session.toggleFold(refOf(line), fully);
    else update(() => placeOf(line)?.folds.setOpen(recordOf(line), [], !line.isOpen), refOf(line));
  }

  /**
   * Collapses an open line whose vertical line was clicked, `y` pixels below the top of the view. When
   * all of it is on the screen, it keeps its place. Else it takes the place that was clicked.
   */
  function collapse(line: Line, y: number): void {
    const top = host.getBoundingClientRect().top;
    const above = scroller.elementOf(line)?.getBoundingClientRect().top;
    // One that is not drawn stands at the top then, as what is left of the lines there.
    const from = above === undefined ? 0 : above - top;
    act(line, 'fold', false);
    if (above === undefined || from <= -1) scroller.moveBy(from - y);
    const lines = source()?.lines(line.id) ?? [];
    const collapsed = lines[findLine(lines, line)];
    if (collapsed) scroller.select(collapsed);
  }

  function act(line: Line, action: string | undefined, fully: boolean): void {
    const ref = refOf(line);
    const own = placeOf(line);
    rowsOf(line)?.forgetFailure(ref.id, line);
    switch (action) {
      case 'fold':
        fold(line, fully);
        break;
      case 'zoom':
        // The last line of an outline stands for the value around it.
        session.zoomIn(line.kind === 'more' ? { ...ref, kind: 'open' } : ref);
        break;
      case 'more':
        session.showInFull(ref);
        break;
      case 'open':
        update(() => {
          own?.folds.showInFull(ref.id, line.path);
          own?.folds.setOpen(ref.id, line.path, true);
        }, ref);
        break;
      case 'copy':
        void session.copyValue(ref.id, line.path, 'value', ...inFile(ref));
        break;
      case 'reopen':
        if (own) reloadFile(session, own.file, 'jsonl');
        break;
      case 'again':
        session.tryAgain();
        // Those whose view is there ask for what they could not read.
        list?.joined.retry();
        list?.joined.moved();
        list?.joined.changed();
    }
  }

  // ----------------------------------------------------------------- clicks

  /** A value under the pointer: the `nth` of those with its path in its record. */
  interface Clicked {
    id: RecordId;
    path: ValuePath;
    nth: number;
  }
  const presses = mountPresses(host, {
    lineAt: (element) => scroller.lineAt(element),
    elementOf: (line) => scroller.elementOf(line),
  });
  /**
   * The clicks that come fast one after the other, from the first one on. `value`: what a double click
   * edits, as it was under the pointer at the first one: other rows can be there since. `isDone`: what
   * comes now has no meaning any more. A new series begins with `detail` 1.
   */
  let series: { value: Clicked | null; isDone: boolean } | null = null;
  /** A value whose line is looked for. The text of its record can be on its way. */
  let wanted: (Clicked & { isEdited: boolean; focus: Element | null }) | null = null;

  /** With its brackets a list or an object is a value, too. */
  function valueAt(line: Line, target: Element): Clicked | null {
    const part = target.closest<HTMLElement>('[data-path]');
    if (!part) return null;
    const nth = line.kind === 'compact' ? nthOf(part) : occurrenceOf(line);
    return { id: line.id, path: JSON.parse(part.dataset.path ?? '[]'), nth };
  }
  /** What a double click edits. A bracket is no value there. */
  const editedAt = (line: Line, target: Element): Clicked | null =>
    target.closest('[data-path]')?.classList.contains('p') ? null : valueAt(line, target);

  /** Expands the next thing around a value that hides its line. `false`: nothing can be expanded. */
  function openAround({ id, path }: Clicked, head: Line): boolean {
    const lines = source()?.lines(id) ?? [];
    const around = lines[findLine(lines, { ...refOf(head), key: keyOf(path), path })];
    if (!around || around.isOpen) return false;
    if (around.kind === 'stub' && around.action === 'open') {
      act(around, 'open', false);
      return true;
    }
    if (around.kind !== 'compact' && around.kind !== 'folded') return false;
    update(() => {
      const folds = placeOf(around)?.folds;
      for (let depth = around.at.depth; depth < path.length; depth++)
        folds?.setOpen(recordOf(around), path.slice(0, depth), true);
    }, refOf(head));
    return true;
  }

  /** Goes to the line of the value that was clicked, as soon as it is here. */
  function findWanted(): void {
    const own = wanted;
    if (!own) return;
    const linesNow = () => (source()?.has(own.id) ? (source()?.lines(own.id) ?? []) : []);
    let line = valueLine(linesNow(), own.path, own.nth);
    // What is around it is expanded level by level.
    for (let level = 0; own.isEdited && level <= own.path.length; level++) {
      const [head] = linesNow();
      if (line || !head || !openAround(own, head)) break;
      line = valueLine(linesNow(), own.path, own.nth);
    }
    if (!line && linesNow().some(isWaiting)) return;
    wanted = null;
    if (!own.isEdited) {
      if (line) scroller.mark(line);
      return;
    }
    const [head] = linesNow();
    if (!head || document.activeElement !== own.focus) return; // the user is elsewhere by now
    scroller.select(line ?? head);
    // It is too large to be expanded here, or cannot be read: what the closed record has shown counts.
    if (line) session.editors?.editing.edit(refOf(line), line.path);
    else session.editors?.editing.edit({ ...refOf(head), kind: 'compact' }, own.path);
  }

  function editClicked(value: Clicked): void {
    series = { value: null, isDone: true };
    getSelection()?.removeAllRanges();
    wanted = { ...value, isEdited: true, focus: document.activeElement };
    findWanted();
  }

  // Other rows can be under the pointer after the first click. The rest of a double click was not
  // meant for them.
  for (const type of ['mousedown', 'click', 'dblclick'] as const) {
    host.addEventListener(
      type,
      (event) => {
        if (event.detail <= 1) {
          series = null;
          wanted = null;
        }
        if (!series?.isDone) return;
        event.preventDefault(); // it would select a word
        event.stopImmediatePropagation(); // `rowactions.ts` listens, too
        if (type === 'dblclick' && series.value) editClicked(series.value);
      },
      true,
    );
  }
  // The user goes on without it.
  for (const type of ['keydown', 'wheel'] as const) {
    host.addEventListener(
      type,
      () => {
        wanted = null;
      },
      { capture: true, passive: true },
    );
  }

  /** A click on a line, beside all that acts on its own: it does what the arrow of the line does. */
  function clickOn(line: Line, target: Element, event: MouseEvent): void {
    const press = presses.of(event);
    if (press === 'drag') return;
    const action = arrowAction(line);
    const isFirst = event.detail <= 1;
    if (!isFirst && series) return;
    series = { value: isFirst ? editedAt(line, target) : null, isDone: false };
    if (!isFirst || press !== 'click' || event.altKey || !action) {
      scroller.select(line);
      return;
    }
    series.isDone = true;
    const clicked = valueAt(line, target);
    // The row is drawn anew, and what has the focus in it would take it along.
    if (host.contains(document.activeElement)) host.focus();
    if (action === 'zoom') scroller.mark(line);
    act(line, action, false);
    if (action === 'zoom') return;
    const lines = source()?.lines(line.id) ?? [];
    const now = lines[findLine(lines, line)];
    if (now) scroller.mark(now);
    if (!clicked || line.kind !== 'compact') return;
    wanted = { ...clicked, isEdited: false, focus: null };
    findWanted();
  }

  host.addEventListener('click', (event) => {
    const target = event.target as Element;
    const line = isOff() ? null : scroller.lineAt(target);
    if (!line || line.kind === 'editor') return;
    const action = target.closest<HTMLElement>('[data-act]')?.dataset.act;
    if (!action) {
      clickOn(line, target, event);
      return;
    }
    series ??= { value: null, isDone: false };
    // The row is drawn anew, and a button in it would take the focus along.
    if (host.contains(document.activeElement)) host.focus();
    const hit = guides.hit(target);
    if (!hit) act(line, action, event.altKey);
    // The first click of two can have expanded what stands here now.
    else if (event.detail <= 1) {
      collapse(hit.parent, hit.y);
      series.isDone = true;
    }
  });

  host.addEventListener('dblclick', (event) => {
    const target = event.target as Element;
    const line = isOff() ? null : scroller.lineAt(target);
    if (!line) return;
    const value = series ? series.value : editedAt(line, target);
    if (value) editClicked(value);
  });

  // --------------------------------------------------------------- the keys

  function right(line: Line, isHeld = false): void {
    if (line.kind === 'stub' || line.kind === 'lazy' || line.kind === 'more' || line.action === 'again')
      act(line, line.action ?? '', false);
    // The text of a value that was cut comes before what is folded.
    else if (line.action === 'more') act(line, 'more', false);
    else if (line.action === 'reopen') {
      if (!isHeld) act(line, 'reopen', false); // each time would read the whole file
    } else if (line.foldable && !line.isOpen) fold(line);
  }

  /** As a click with `Alt` on the arrow of the record, from each of its lines. It never folds. */
  function unfoldFully(line: Line): void {
    const own = rowsOf(line);
    if (!own || line.kind === 'syntax-error' || line.kind === 'editor') return;
    const id = recordOf(line);
    const [first] = own.lines(id);
    if (!first) return;
    own.forgetFailure(id, first);
    if (first.kind === 'lazy')
      right(first); // which zooms in
    else update(() => placeOf(line)?.folds.openFully(id), refOf(line));
  }

  /** Edits the value of a line; of a closed record the one that was picked, if there is one. */
  function enter(line: Line): void {
    const row = scroller.elementOf(line);
    if (line.kind === 'editor') {
      row?.querySelector('textarea')?.focus();
      return;
    }
    const picked = line.kind === 'compact' ? row?.querySelector<HTMLElement>('.picked') : null;
    const path = picked ? JSON.parse(picked.dataset.path ?? '[]') : line.path;
    session.editors?.editing.edit(refOf(line), path);
  }

  /** Folds an open line; from any other it goes to the line that holds it. */
  function left(line: Line): void {
    const holder = scroller.holderOf(line);
    if (line.isOpen) act(line, 'fold', false);
    else if (holder) scroller.select(holder);
  }

  /** For the current line, unless the rows are out of date. */
  const ofCurrent = (run: (line: Line, event: KeyboardEvent) => void) => (event: KeyboardEvent) => {
    if (!scroller.current || isOff()) return;
    run(scroller.current, event);
    scroller.sayCurrent();
  };
  const toNeighbour = (dir: Direction) => () => {
    if (isOff()) return;
    scroller.selectNeighbour(dir);
    scroller.sayCurrent();
  };
  const keys: Record<string, (event: KeyboardEvent) => void> = {
    ArrowDown: toNeighbour(1),
    ArrowUp: toNeighbour(-1),
    ArrowRight: ofCurrent((line, { shiftKey, repeat }) =>
      shiftKey ? unfoldFully(line) : right(line, repeat),
    ),
    ArrowLeft: ofCurrent(left),
    // Nothing is said: the field, or the editor, gets the focus and tells itself.
    Enter: ({ repeat }) => {
      if (scroller.current && !isOff() && !repeat) enter(scroller.current);
    },
    PageDown: () => scroller.page(1),
    PageUp: () => scroller.page(-1),
    ' ': ({ shiftKey }) => scroller.page(shiftKey ? -1 : 1),
    Home: () => session.goTo('first'),
    End: () => session.goTo('last'),
  };

  /** Shows the picked value, and says it. */
  function tellPicked(): void {
    const value = host.querySelector<HTMLElement>('.picked');
    if (!value) return;
    scroller.showElement(value);
    // An empty list or object is two brackets, and behind a value that is cut comes `…`.
    const next = value.nextElementSibling?.textContent ?? '';
    const hasMore = value.classList.contains('p') || next === '…';
    const text = `${value.textContent}${hasMore ? next : ''}`;
    scroller.sayValue(JSON.parse(value.dataset.path ?? '[]'), text);
  }

  /** What stands in a row has keys of its own, and so has the page with `Ctrl`, `Alt` or `⌘`. */
  const isForRecords = ({ target, metaKey, ctrlKey, altKey }: KeyboardEvent): boolean =>
    target === host && !metaKey && !ctrlKey && !altKey;

  /** These lead to a place of their own, whatever was looked for before. */
  const JUMPS = ['Home', 'End'];
  /** `rowactions.ts` knows these: they pick a value, and open the menu of the line. */
  const isOfRow = ({ key, shiftKey }: KeyboardEvent): boolean =>
    key === '.' || key === ',' || key === 'ContextMenu' || (key === 'F10' && shiftKey);
  /** A key for the menu waits, and the browser may tell of it once more to open one of its own. */
  let isMenuHeld = false;
  host.addEventListener(
    'keydown',
    (event) => {
      const { key, shiftKey, repeat } = event;
      if (!isForRecords(event)) return;
      if (JUMPS.includes(key) || !(Object.hasOwn(keys, key) || isOfRow(event))) return;
      const again = () => {
        if (document.activeElement !== host) return;
        const init = { key, shiftKey, repeat, bubbles: true, cancelable: true };
        host.dispatchEvent(new KeyboardEvent('keydown', init));
      };
      if (!scroller.hold(again)) return;
      isMenuHeld = key === 'ContextMenu' || key === 'F10';
      event.preventDefault();
      event.stopImmediatePropagation(); // `rowactions.ts` hears of it when it comes again
    },
    true,
  );

  host.addEventListener('contextmenu', (event) => {
    if (isMenuHeld) event.preventDefault();
    isMenuHeld = false;
  });
  host.addEventListener('pointerdown', () => {
    isMenuHeld = false;
  });

  host.addEventListener('keydown', (event) => {
    if (!isForRecords(event)) return;
    // `rowactions.ts` picks the value, and gets the key after this.
    if ((event.key === '.' || event.key === ',') && !isOff()) requestAnimationFrame(tellPicked);
    const run = Object.hasOwn(keys, event.key) ? keys[event.key] : undefined;
    if (!run) return;
    event.preventDefault();
    run(event);
  });

  return {
    show,
    part: (changed) => list?.look(changed),
    update,
    goTo,
    focus: () => host.focus(),
    get top() {
      const record = topRecord();
      return record && { record, fraction: scroller.fraction };
    },
    get waiting() {
      return isOff();
    },
    get nothing() {
      // A stopped search is told in the view itself.
      return hasNoMatch() || scroller.nothing === 'stopped' ? null : scroller.nothing;
    },
    get current() {
      return list ? scroller.current && refOf(scroller.current) : null;
    },
    lineAt(element) {
      const line = scroller.lineAt(element);
      return line && refOf(line);
    },
    elementOf: (line) => scroller.elementOf(lineOf(line)),
    flash(id, file) {
      // not a text: a media query
      const isCalm = matchMedia('(prefers-reduced-motion: reduce)').matches;
      scroller.flash(
        list ? list.keyOf({ id, ...(file !== undefined && { file }) }, place) : id,
        isCalm ? 'found' : 'flash',
      );
    },
    showLine,
    select(line) {
      const { id } = lineOf(line);
      const records = source();
      if (!records?.has(id)) return;
      const lines = records.lines(id);
      scroller.select(lines[findLine(lines, line)] as Line);
    },
    sayCurrent: () => scroller.sayAfterKey(),
  };
}
