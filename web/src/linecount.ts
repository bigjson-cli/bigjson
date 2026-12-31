// The places in a short list, counted in lines from its first one. It is made once for each state of
// the list: a frame only looks a place up.
import type { RecordId } from './protocol/index.ts';

/** Some lines of the list one after the other. `id`: of a record; `null`: of records that are not here. */
export interface Stretch {
  readonly id: RecordId | null;
  readonly lines: number;
}

/** A line that takes the room of several: the JSON editor. */
export interface TallLine {
  readonly id: RecordId;
  readonly index: number;
  /** In lines. */
  readonly size: number;
}

export interface LinePlace {
  /** `null`: the record there is not here. */
  readonly id: RecordId | null;
  /** The line within its record … */
  readonly index: number;
  /** … how much of it is above the place, from 0 to 1 … */
  readonly part: number;
  /** … and how much of the record is. */
  readonly share: number;
}

export class LineCount {
  readonly stretches: readonly Stretch[];
  readonly #places = new Map<RecordId, number>();
  /** The lines above each stretch, and at the end all of them. */
  readonly #above: readonly number[];
  tall: TallLine | null = null;

  /** @param stretches  one at least, each with a line at least */
  constructor(stretches: readonly Stretch[]) {
    let sum = 0;
    const above = [0];
    stretches.forEach(({ id, lines }, place) => {
      if (id !== null) this.#places.set(id, place);
      sum += lines;
      above.push(sum);
    });
    this.stretches = stretches;
    this.records = stretches.reduce((all, { id, lines }) => all + (id === null ? lines : 1), 0);
    this.#above = above;
  }

  /** How many records it has. Those that are not here have a line each. */
  readonly records: number;

  /**
   * How this list goes on from an older count of it, however many lines the records have. `same`: it
   * has the same records. `more`: none of them is gone, and others have come below the first one, as
   * when a file grows. `other`: it is another list.
   */
  after({ stretches: old }: LineCount): 'same' | 'more' | 'other' {
    const own = this.stretches;
    const isSame = ({ id, lines }: Stretch, at: number) =>
      id === old[at]?.id && (id !== null || lines === old[at]?.lines);
    if (own.length === old.length && own.every(isSame)) return 'same';
    if (!own[0] || !isSame(own[0], 0)) return 'other';
    // What was missing can have become records, so only those count that were here.
    const ids = old.flatMap(({ id }) => id ?? []);
    let next = 0;
    for (const { id } of own) if (id !== null && id === ids[next]) next += 1;
    return next === ids.length ? 'more' : 'other';
  }

  /**
   * The lines of the records that an older count of the list did not have, and those of them above a
   * record. One that was only missing then has not come to the list.
   */
  addedTo(old: LineCount, id: RecordId): { all: number; above: number } {
    const place = this.#places.get(id) ?? 0;
    let [records, all, above] = [0, 0, 0];
    this.stretches.forEach((stretch, at) => {
      if (stretch.id !== null && old.has(stretch.id)) return;
      records += stretch.id === null ? stretch.lines : 1;
      all += stretch.lines;
      if (at < place) above += stretch.lines;
    });
    const missing = old.records - old.#places.size;
    const share = records > missing ? (records - missing) / records : 0;
    return { all: all * share, above: above * share };
  }

  has(id: RecordId): boolean {
    return this.#places.has(id);
  }

  /** Which line of the list is the tall one, and the room that it takes beyond one line. */
  #tall(): { line: number; more: number } | null {
    const place = this.tall ? this.#places.get(this.tall.id) : undefined;
    if (!this.tall || place === undefined) return null;
    return { line: (this.#above[place] as number) + this.tall.index, more: this.tall.size - 1 };
  }

  get all(): number {
    return (this.#above.at(-1) as number) + (this.#tall()?.more ?? 0);
  }

  /** The lines above a place. `null`: its record is not in the list. */
  above(id: RecordId, index: number, part: number): number | null {
    const place = this.#places.get(id);
    if (place === undefined) return null;
    const line = (this.#above[place] as number) + index;
    const tall = this.#tall();
    if (!tall || line < tall.line) return line + part;
    return line === tall.line ? line + part * (1 + tall.more) : line + part + tall.more;
  }

  /** The place with so many lines above it, or the nearest one in the list. */
  at(lines: number): LinePlace {
    const last = (this.#above.at(-1) as number) - 1;
    const tall = this.#tall();
    let wanted = Math.max(0, lines);
    if (tall && wanted > tall.line) {
      const size = 1 + tall.more;
      wanted = wanted < tall.line + size ? tall.line + (wanted - tall.line) / size : wanted - tall.more;
    }
    const line = Math.min(last, Math.floor(wanted));
    const part = Math.min(1, wanted - line);
    let [low, high] = [0, this.stretches.length - 1];
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if ((this.#above[middle] as number) <= line) low = middle;
      else high = middle - 1;
    }
    const [start, end] = [this.#above[low] as number, this.#above[low + 1] as number];
    const index = line - start;
    const { id } = this.stretches[low] as Stretch;
    return { id, index, part, share: (index + part) / (end - start) };
  }
}
