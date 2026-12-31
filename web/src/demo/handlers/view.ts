import type {
  ContainerPath,
  StageFilter,
  ViewCount,
  ViewRecord,
  ViewSpec,
  ViewWindowAnswer,
  WindowEnd,
  WindowFrom,
} from '../../protocol/index.ts';
import * as files from '../../texts/files.ts';
import * as terminal from '../../texts/terminal.ts';
import type { Fields } from '../../transport.ts';
import { type Container, textToSend } from '../containers.ts';
import type { Condition } from '../evaluate.ts';
import { type Handlers, Refusal } from '../handler.ts';
import type { Index } from '../indexing.ts';
import { DRAW_CHECK_BYTES, LIMITS, WINDOW_TEXT_BYTES } from '../limits.ts';
import type { Cursor, DemoRow, DemoRows } from '../overlay.ts';
import { Count, Kept, matches, type Pace } from '../passes.ts';
import type { DemoServer, DemoView } from '../server.ts';
import { conditionOf } from '../stages.ts';
import { utf8Length } from '../text.ts';

export default {
  'view.open': ({ file: fileId, container: path, spec }, { id: openedBy, server, tab, afterAnswer }) => {
    const filter = filterOf(spec);
    const file = server.file(fileId);
    const { container } = server.pending.rowsThere(file, path);
    const index = server.index(file, path, container);
    const view: DemoView = {
      ...{ id: server.nextViewId(), file, path, container, openedBy, filter, spec, count: null },
      kept: filter && new Kept(filter),
      hint: { anchor: null, keep: [] },
    };
    const { id } = view;
    const { filters, isSearched } = linksOf(spec);
    const ofFilters = filters.length > 0 ? server.fields.forFilter(filters, file, path, container) : null;
    const unindexed = ofFilters?.unindexed ?? [];
    // A search in whole records reads every one.
    const fromIndex = isSearched ? 0 : (ofFilters?.fromIndex ?? 0);
    tab.views.set(id, view);
    if (filter) {
      const isOpen = () => tab.views.has(id) && server.tabs.has(tab);
      const tell = (count: Omit<ViewCount, 'view'>) =>
        tab.send({ ev: 'view.count', view: id, ...count, ...(fromIndex > 0 && { fromIndex }) });
      const count = new Count(
        () => server.pending.rowsOf(file, path),
        filter,
        index,
        server.pace,
        isOpen,
        tell,
      );
      view.count = count;
      // Not waited for: the request ends with its answer.
      afterAnswer(() => void count.run());
    }
    const { kind, start, end, count: records } = container;
    return {
      view: {
        ...{ id, kind, records: index.done ? records : null, start, end: index.done ? end : null },
        ...(filter && filter.highlights.length > 0 && { highlights: filter.highlights }),
        ...(unindexed.length > 0 && { unindexed }),
      },
    };
  },

  'view.window': (fields, { id: re, server, tab, signal, send, afterAnswer }) => {
    const view = tab.view(fields.view);
    const search = new Search(server, view, fields);
    const answer = search.next();
    if (answer.end === 'pending') {
      afterAnswer(async () => {
        let part: ViewWindowAnswer = answer;
        let toldAt = performance.now();
        while (part.end === 'pending') {
          await (search.waitsForIndex ? search.index.next(signal) : server.pace.next());
          if (signal.aborted) return;
          tab.view(view.id); // it may be closed by now
          part = search.next();
          // Without a filter there is no progress to tell.
          const isProgress = view.filter !== null && server.pace.mayTell(toldAt);
          if (part.records.length > 0 || part.end !== 'pending' || isProgress) {
            toldAt = performance.now();
            send({ ev: 'view.records', view: view.id, re, ...part });
          }
        }
      });
    }
    return answer;
  },

  'view.close': ({ view }, { tab }) => {
    tab.view(view);
    tab.views.delete(view);
    return {};
  },
} satisfies Handlers;

/**
 * The filters of a view, and whether a search looks in whole records. One in a field reads that
 * field, as a filter does. Blanks alone are neither.
 */
function linksOf(spec: ViewSpec | null): { filters: string[]; isSearched: boolean } {
  if (spec?.mode !== 'filter') return { filters: [], isSearched: false };
  const links: StageFilter[] = [...(spec.within ?? []), { text: spec.text }];
  const said = links.filter(({ text }) => text.trim() !== '');
  return {
    filters: said.flatMap((link) => {
      if (!link.search) return [link.text];
      return link.in && 'path' in link.in ? [link.in.path] : [];
    }),
    isSearched: said.some((link) => link.search && !(link.in && 'path' in link.in)),
  };
}

/** Reads what a view shows. `null`: all records. */
function filterOf(spec: ViewSpec | null): Condition | null {
  if (spec === null) return null;
  if (spec.mode !== 'filter') throw new Refusal('internal', terminal.notYet);
  return conditionOf(spec.text, spec.within ?? []);
}

/** One `view.window`, with the records that come later. */
class Search {
  readonly index: Index;
  readonly #view: DemoView;
  readonly #fields: Fields<'view.window'>;
  /** Records of lines can be read before the index is there; those of a document cannot. */
  readonly #isDocument: boolean;
  /** How many records are still wanted. */
  #wanted: number;
  readonly #pace: Pace;
  /** The records that were tested. */
  #checked = 0;
  #isFirst = true;
  /** The rest is not read from the file yet. Otherwise a `pending` search goes on with the next records. */
  waitsForIndex = false;
  /** The place of the next record. `null` until the index has reached it. */
  #at: Cursor | null = null;
  readonly #server: DemoServer;

  constructor(server: DemoServer, view: DemoView, fields: Fields<'view.window'>) {
    this.#server = server;
    this.#view = view;
    this.index = server.index(view.file, view.path, view.container);
    this.#pace = server.pace;
    this.#fields = fields;
    this.#isDocument = view.file.info.kind === 'json' || view.path.length > 0;
    this.#wanted = Math.min(fields.count, LIMITS.windowRecords);
  }

  /** The records that can be sent now. */
  next(): ViewWindowAnswer {
    const { container, file, filter, kept, path } = this.#view;
    // As they look at this moment: an answer never has records of two states.
    const rows = this.#server.pending.rowsThere(file, path);
    const { from, dir, inclusive, whole = false } = this.#fields;
    // Without a filter no record is tested.
    let budget = this.#isFirst ? this.#pace.recordsAtOnce : this.#pace.records;
    this.#isFirst = false;
    this.waitsForIndex = false;
    const answer = (records: ViewRecord[], end: WindowEnd | null) => ({
      rev: file.rev,
      records,
      end,
      checked: this.#checked,
    });
    if (this.#at === null) {
      if (!this.#isReached(from)) {
        this.waitsForIndex = true;
        return answer([], 'pending');
      }
      this.#at = 'id' in from ? placeOfGone(rows, from.id, dir) : null;
      if (!this.#at) {
        this.#at = placeOf(rows, from);
        if (!inclusive) this.#at = rows.beside(this.#at, dir);
      }
    }
    const records: ViewRecord[] = [];
    let end: WindowEnd | null = null;
    let textBytes = 0;
    for (; ; this.#at = rows.beside(this.#at, dir)) {
      const { index } = this.#at;
      const row = rows.rowAt(this.#at);
      if (!row && index >= 0 && index < container.count) continue; // it was taken back meanwhile
      if (!row) {
        // Behind the start stands the first record.
        if (dir > 0 && index < 0) continue;
        // Whether more follow in a document is known when its end was seen.
        this.waitsForIndex = dir > 0 && this.#isDocument && !this.index.done;
        end = this.waitsForIndex ? 'pending' : 'end';
        break;
      }
      if (this.#wanted === 0) break;
      if (this.#isDocument && !this.index.done && row.record.at >= this.index.reached) {
        this.waitsForIndex = true;
        end = 'pending';
        break;
      }
      if (filter) {
        if (budget === 0) {
          end = 'pending';
          break;
        }
        budget -= 1;
        this.#checked += 1;
      }
      const isMatch = !filter || matches(filter, row);
      // One that was marked deleted is never kept: it is listed when it matches.
      if (!isMatch && (row.state === 'deleted' || !kept?.has(row.key))) continue;
      const sent = this.#toSend(row, whole);
      if (!isMatch) sent.kept = true;
      textBytes += utf8Length(sent.text);
      if (textBytes > WINDOW_TEXT_BYTES && records.length > 0) break;
      records.push(sent);
      this.#wanted -= 1;
    }
    if (dir < 0) records.reverse();
    return answer(records, end);
  }

  #isReached(from: WindowFrom): boolean {
    if (this.index.done || 'id' in from) return true;
    if ('number' in from) return Math.max(1, from.number) <= this.index.records;
    return !this.#isDocument || offsetOf(this.#view.container, from.fraction) < this.index.reached;
  }

  #toSend({ id, key: place, record, state, changed }: DemoRow, whole: boolean): ViewRecord {
    const { index } = this;
    const { at, key, reason } = record;
    const { text, cut } = textToSend(record, whole);
    const isNew = typeof place === 'string';
    const hasEnd = isNew || index.done || !this.#isDocument || at + record.bytes <= index.reached;
    const hasNumber = !isNew && (index.done || place < index.records);
    return {
      id,
      at,
      number: hasNumber ? place + 1 : null,
      ...(!hasNumber && !isNew && { estimate: this.#estimate(at, record.bytes) }),
      ...(key !== undefined && { key }),
      bytes: hasEnd ? record.bytes : null,
      ...(hasEnd && record.bytes <= DRAW_CHECK_BYTES
        ? { valid: record.valid, ...(reason !== undefined && { reason }) }
        : { valid: null }),
      text,
      ...(cut && { cut }),
      ...(state && { state }),
      ...(changed.length > 0 && { changed: changed.map((path) => [...path]) }),
    };
  }

  /** The offset divided by the average size of a record so far. */
  #estimate(at: number, bytes: number): number {
    const { records, bytes: indexed } = this.index;
    const average = records > 0 ? indexed / records : bytes + 1;
    return Math.round((at - this.#view.container.start) / average) + 1;
  }
}

/** The container that a path leads to. */
export function follow(root: Container, path: ContainerPath): Container {
  let container = root;
  path.forEach((step, depth) => {
    const index = depth === 0 ? indexOfId(container, step) : indexOfStep(container, step);
    const inside = index === null ? null : container.record(index).inside();
    if (!inside) throw new Refusal('container_gone', files.listGone);
    container = inside;
  });
  return container;
}

/** The position of the record with an id, or `null`. */
export function indexOfId(container: Container, id: string | number): number | null {
  if (typeof id !== 'string' || !/^\d+$/.test(id)) return null;
  const index = container.indexFrom(Number(id));
  return index < container.count && container.record(index).id === id ? index : null;
}

/** The position of an item, or of the last member with a name, or `null`. */
export function indexOfStep(container: Container, step: string | number): number | null {
  if (container.kind === 'list') {
    return typeof step === 'number' && Number.isInteger(step) && step >= 0 && step < container.count
      ? step
      : null;
  }
  for (let index = container.count - 1; index >= 0; index--) {
    if (container.record(index).key === step) return index;
  }
  return null;
}

/**
 * Where a window starts that names a new record which is not there any more: beside the record that
 * the id names, or at the start of the container. `null`: it names another one.
 */
function placeOfGone(rows: DemoRows, id: string, dir: 1 | -1): Cursor | null {
  const [, before] = /^(\d+|start)\+\d+$/.exec(id) ?? [];
  if (before === undefined || rows.find(id)) return null;
  const { container } = rows;
  // Nothing stands before the start but what is new, too.
  if (before === 'start') return dir > 0 ? rows.end(1) : { index: -1, id: null };
  const index = indexOfId(container, before);
  if (index === null) throw new Refusal('bad_id', files.badId);
  return dir > 0 ? { index: index + 1, id: null } : { index, id: null };
}

/** The place of the record that `from` names. */
function placeOf(rows: DemoRows, from: WindowFrom): Cursor {
  const { container } = rows;
  const last = Math.max(0, container.count - 1);
  if ('id' in from) {
    const place = rows.find(from.id);
    if (!place) throw new Refusal('bad_id', files.badId);
    return place;
  }
  if ('number' in from) return { index: Math.min(last, Math.max(0, from.number - 1)), id: null };
  const offset = offsetOf(container, from.fraction);
  // New records at either end belong to it.
  const isEmpty = container.start === container.end;
  if (isEmpty ? from.fraction <= 0 : offset <= container.start) return rows.end(1);
  const index = container.indexFrom(offset);
  return index >= container.count ? rows.end(-1) : { index, id: null };
}

/**
 * The offset at a fraction, as `Extent::at` in the core. Rounded down: a fraction
 * worked out from the `at` of a record can come out a little too low or too high,
 * and must still lead back to that record.
 */
function offsetOf({ start, end }: Container, fraction: number): number {
  return start + Math.floor(Math.min(1, Math.max(0, fraction)) * (end - start));
}
