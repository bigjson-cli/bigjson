import type {
  ContainerPath,
  ViewCount,
  ViewRecord,
  ViewSpec,
  ViewWindowAnswer,
  WindowEnd,
  WindowFrom,
} from '../../protocol/index.ts';
import type { Fields } from '../../transport.ts';
import { type Container, type DemoRecord, textToSend } from '../containers.ts';
import { type Condition, compile } from '../evaluate.ts';
import { type Handlers, Refusal } from '../handler.ts';
import type { Index } from '../indexing.ts';
import { DRAW_CHECK_BYTES, FILTER_BYTES, LIMITS, WINDOW_TEXT_BYTES } from '../limits.ts';
import { Count, matches, type Pace } from '../passes.ts';
import { QueryError } from '../query.ts';
import type { DemoView } from '../server.ts';
import { isBlank, utf8Length } from '../text.ts';

export default {
  'view.open': ({ file: fileId, container: path, spec }, { id: openedBy, server, tab, afterAnswer }) => {
    const filter = filterOf(spec);
    const file = server.file(fileId);
    const container = follow(file.root, path);
    const index = server.index(file, path, container);
    const view: DemoView = {
      ...{ id: server.nextViewId(), file, path, container, openedBy, filter, count: null },
    };
    const { id } = view;
    const { unindexed, fromIndex } =
      filter && spec?.mode === 'filter'
        ? server.fields.forFilter(spec.text, file, path, container)
        : { unindexed: [], fromIndex: 0 };
    tab.views.set(id, view);
    if (filter) {
      const isOpen = () => tab.views.has(id) && server.tabs.has(tab);
      const tell = (count: Omit<ViewCount, 'view'>) =>
        tab.send({ ev: 'view.count', view: id, ...count, ...(fromIndex > 0 && { fromIndex }) });
      const count = new Count(container, filter, index, server.pace, isOpen, tell);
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
    const search = new Search(view, server.index(view.file, view.path, view.container), server.pace, fields);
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

/** Reads what a view shows. `null`: all records. */
function filterOf(spec: ViewSpec | null): Condition | null {
  if (spec === null) return null;
  if (spec.mode !== 'filter') throw new Refusal('internal', 'This version of bigjson cannot do this yet.');
  if (utf8Length(spec.text) > FILTER_BYTES) throw new Refusal('filter', 'This filter is too long');
  if (isBlank(spec.text)) return null;
  try {
    return compile(spec.text);
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    const { code, message, start, end } = error;
    throw new Refusal(code, message, { start, end });
  }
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
  /** The position of the next record. `null` until the index has reached it. */
  #at: number | null = null;

  constructor(view: DemoView, index: Index, pace: Pace, fields: Fields<'view.window'>) {
    const { from, dir, count } = fields;
    if (dir !== 1 && dir !== -1) throw new Refusal('bad_request', '`dir` must be 1 or -1.');
    if (!Number.isInteger(count) || count < 0) {
      throw new Refusal('bad_request', '`count` must be a whole number.');
    }
    if ('fraction' in from && typeof from.fraction !== 'number') {
      throw new Refusal('bad_request', '`fraction` must be a number.');
    }
    if ('number' in from && !Number.isInteger(from.number)) {
      throw new Refusal('bad_request', '`number` must be a whole number.');
    }
    this.#view = view;
    this.index = index;
    this.#pace = pace;
    this.#fields = fields;
    this.#isDocument = view.file.info.kind === 'json' || view.path.length > 0;
    this.#wanted = Math.min(count, LIMITS.windowRecords);
  }

  /** The records that can be sent now. */
  next(): ViewWindowAnswer {
    const { container, file, filter } = this.#view;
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
      this.#at = placeOf(container, from) + (inclusive ? 0 : dir);
    }
    const records: ViewRecord[] = [];
    let end: WindowEnd | null = null;
    let textBytes = 0;
    for (; ; this.#at += dir) {
      if (this.#at < 0 || this.#at >= container.count) {
        // Whether more follow in a document is known when its end was seen.
        this.waitsForIndex = dir > 0 && this.#isDocument && !this.index.done;
        end = this.waitsForIndex ? 'pending' : 'end';
        break;
      }
      if (this.#wanted === 0) break;
      const record = container.record(this.#at);
      if (this.#isDocument && !this.index.done && record.at >= this.index.reached) {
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
        if (!matches(filter, record, this.#at)) continue;
      }
      const sent = this.#toSend(record, this.#at, whole);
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

  #toSend(record: DemoRecord, position: number, whole: boolean): ViewRecord {
    const { index } = this;
    const { id, at, key, reason } = record;
    const { text, cut } = textToSend(record, whole);
    const hasEnd = index.done || !this.#isDocument || at + record.bytes <= index.reached;
    const hasNumber = index.done || position < index.records;
    return {
      id,
      at,
      number: hasNumber ? position + 1 : null,
      ...(!hasNumber && { estimate: this.#estimate(record) }),
      ...(key !== undefined && { key }),
      bytes: hasEnd ? record.bytes : null,
      ...(hasEnd && record.bytes <= DRAW_CHECK_BYTES
        ? { valid: record.valid, ...(reason !== undefined && { reason }) }
        : { valid: null }),
      text,
      ...(cut && { cut }),
    };
  }

  /** The offset divided by the average size of a record so far. */
  #estimate({ at, bytes }: DemoRecord): number {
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
    if (!inside) throw new Refusal('container_gone', 'This list or object is no longer there.');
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

/** The position of the record that `from` names. */
function placeOf(container: Container, from: WindowFrom): number {
  const last = Math.max(0, container.count - 1);
  if ('id' in from) {
    const index = indexOfId(container, from.id);
    if (index === null) throw new Refusal('bad_id', 'This record is no longer there.');
    return index;
  }
  if ('fraction' in from) return Math.min(last, container.indexFrom(offsetOf(container, from.fraction)));
  return Math.min(last, Math.max(0, from.number - 1));
}

/**
 * The offset at a fraction, as `Extent::at` in the core. Rounded down: a fraction
 * worked out from the `at` of a record can come out a little too low or too high,
 * and must still lead back to that record.
 */
function offsetOf({ start, end }: Container, fraction: number): number {
  return start + Math.floor(Math.min(1, Math.max(0, fraction)) * (end - start));
}
