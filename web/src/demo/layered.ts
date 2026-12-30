// A list as it is once its changes are in the file: the records that nobody has touched, moved,
// and between them those that are new or have another text. Nothing is written out, so a list
// of a billion records costs what was changed in it.
import type { RecordId, ViewKind } from '../protocol/index.ts';
import {
  type Container,
  type DemoRecord,
  FORMS,
  type Form,
  listRecordOf,
  memberName,
  recordOf,
} from './containers.ts';
import type { Key, Unit } from './overlay.ts';
import { utf8Length } from './text.ts';

/** So many records are kept: whoever asks for one asks for it several times. */
const RECORDS_KEPT = 1_000;

/** So many changed records are worked out in one go. */
const RECORDS_IN_ONE_GO = 1_000;

/** The place of the last number that is not above `wanted`, or -1. The numbers never fall. */
function lastUpTo(numbers: readonly number[], wanted: number): number {
  let [low, high] = [0, numbers.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if ((numbers[middle] as number) <= wanted) low = middle + 1;
    else high = middle;
  }
  return low - 1;
}

/** Records that follow each other in the old list and in the new one. A new record is a part alone. */
class Parts {
  /** The position of the first record in the new list. */
  readonly positions: number[] = [];
  /** That in the old list; of a new record, the one that it follows. */
  readonly indexes: number[] = [];
  readonly starts: number[] = [];
  readonly ids = new Map<number, RecordId>();
  /** The long lists that are members of a document. */
  readonly lists = new Map<number, Container>();

  add(position: number, index: number, start: number, more: { id?: RecordId; list?: Container | null } = {}) {
    if (more.id !== undefined) this.ids.set(this.positions.length, more.id);
    if (more.list) this.lists.set(this.positions.length, more.list);
    this.positions.push(position);
    this.indexes.push(index);
    this.starts.push(start);
  }
}

export class Layered implements Container {
  readonly kind: ViewKind;
  readonly form: Form;
  readonly start: number;
  readonly end: number;
  readonly count: number;
  readonly #rows: Unit;
  readonly #parts: Parts;
  /** A list that was saved often lies over all that it was before, and each looks into the one below. */
  readonly #known = new Map<number, DemoRecord>();

  constructor(rows: Unit, form: Form, parts: Parts, place: { start: number; end: number; count: number }) {
    this.#rows = rows;
    this.kind = rows.container.kind;
    this.form = form;
    this.#parts = parts;
    this.start = place.start;
    this.end = place.end;
    this.count = place.count;
  }

  record = (position: number): DemoRecord => {
    const known = this.#known.get(position);
    if (known) return known;
    const record = this.#recordAt(position);
    if (this.#known.size >= RECORDS_KEPT) this.#known.clear();
    this.#known.set(position, record);
    return record;
  };

  #recordAt(position: number): DemoRecord {
    const { positions, indexes, starts, ids, lists } = this.#parts;
    const part = lastUpTo(positions, position);
    const start = starts[part] ?? 0;
    const id = ids.get(part);
    if (id !== undefined) {
      const row = this.#rows.newRow(id);
      return recordOf({ text: row?.record.text ?? '', at: start });
    }
    const first = indexes[part] ?? 0;
    const { container } = this.#rows;
    const index = first + position - (positions[part] ?? 0);
    const old = container.record(index);
    const at = start + old.at - container.record(first).at;
    const list = lists.get(part);
    if (list) return listRecordOf(list, at, this.#rows.now(index)?.key ?? old.key);
    const { record, state } = this.#rows.at(index);
    if (!state && at === old.at) return old;
    if (record.valid === false) return { ...record, id: String(at), at };
    return recordOf({ text: record.text, at, key: record.key });
  }

  indexFrom = (offset: number): number => {
    const { positions, indexes, starts, ids } = this.#parts;
    const part = lastUpTo(starts, offset);
    if (part < 0) return 0;
    const position = positions[part] as number;
    const start = starts[part] as number;
    if (offset === start) return position;
    const length = (positions[part + 1] ?? this.count) - position;
    if (ids.has(part)) return position + 1;
    const { container } = this.#rows;
    const first = indexes[part] as number;
    const found = container.indexFrom(offset - start + container.record(first).at) - first;
    return position + Math.min(length, Math.max(1, found));
  };

  /** Where a record of the old list, or a new one, stands. `null`: it was deleted. */
  positionOf(key: Key): number | null {
    const { positions, indexes, ids } = this.#parts;
    if (typeof key === 'string') {
      for (const [part, id] of ids) if (id === key) return positions[part] ?? null;
      return null;
    }
    let part = lastUpTo(indexes, key);
    while (ids.has(part)) part -= 1;
    if (part < 0) return null;
    const position = (positions[part] as number) + key - (indexes[part] as number);
    return position < (positions[part + 1] ?? this.count) ? position : null;
  }

  /** What stands at a position. */
  keyAt(position: number): Key | null {
    if (position < 0 || position >= this.count) return null;
    const { positions, indexes, ids } = this.#parts;
    const part = lastUpTo(positions, position);
    return ids.get(part) ?? (indexes[part] as number) + position - (positions[part] as number);
  }
}

/** Works out the places, some records at a time. The list begins at `start`. */
export function* layered(rows: Unit, start: number): Generator<void, Layered> {
  const { container } = rows;
  const { count, form = 'lines' } = container;
  const { first, gap } = FORMS[form];
  // With all records goes all that stands between the brackets, unless there are new ones.
  const isAllGone = form !== 'lines' && rows.deleted === count && (count === 0 || rows.added === 0);
  const parts = new Parts();
  let position = 0;
  let at = start + (isAllGone ? 1 : first);
  /** Behind the last record so far. */
  let end = at;
  const nameBytes = (key: string | undefined) => (form === 'object' ? utf8Length(memberName(key)) : 0);
  const endOf = (record: DemoRecord) => record.at + nameBytes(record.key) + record.bytes;

  /** Records that stay as they are. */
  let next = 0;
  const stayUpTo = (index: number) => {
    if (next >= index) return;
    const shift = at - container.record(next).at;
    parts.add(position, next, at);
    position += index - next;
    end = endOf(container.record(index - 1)) + shift;
    at = index < count ? container.record(index).at + shift : end + gap;
  };
  const addNews = (index: number) => {
    for (const id of rows.newsAfter(index)) {
      const row = rows.newRow(id);
      if (!row) continue;
      parts.add(position, index, at, { id });
      position += 1;
      end = at + row.record.bytes;
      at = end + gap;
    }
  };

  let worked = 0;
  addNews(-1);
  // The members of a document are few, and their long lists move with them.
  for (const index of form === 'object' ? Array.from({ length: count }, (_, at) => at) : rows.touched()) {
    stayUpTo(index);
    next = index + 1;
    const now = rows.now(index);
    if (!now?.isDeleted) {
      const old = container.record(index);
      const unit = rows.listNow(index);
      const valueAt = at + nameBytes(now ? now.key : old.key);
      const isAsBefore = unit?.isEmpty && unit.container.start === valueAt;
      const list = unit && (isAsBefore ? unit.container : yield* layered(unit, valueAt));
      parts.add(position, index, at, { list });
      position += 1;
      end = valueAt + (list ? list.end - list.start : rows.at(index).record.bytes);
      at = end + (next < count ? container.record(next).at - endOf(old) : gap);
    }
    addNews(index);
    worked += 1;
    if (worked % RECORDS_IN_ONE_GO === 0) yield;
  }
  stayUpTo(count);
  const isNothing = form === 'lines' && position === 0;
  // A file without a line end at its end stays that way, and an empty one has none.
  const { tail } = form === 'lines' ? { tail: 0 } : FORMS[form];
  const behind = isAllGone ? 1 : count > 0 ? container.end - endOf(container.record(count - 1)) : tail;
  return new Layered(rows, form, parts, { start, end: isNothing ? start : end + behind, count: position });
}

/** All of it at once. */
export function drained(work: Generator<void, Layered>): Layered {
  for (;;) {
    const step = work.next();
    if (step.done) return step.value;
  }
}
