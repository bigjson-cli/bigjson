// The places in a list that is here as a whole, counted in lines from its first one. It is made once
// for each state of the list: a frame only looks a place up.
import type { RecordId } from './protocol/index.ts';

/** A line that takes the room of several: the JSON editor. */
export interface TallLine {
  readonly id: RecordId;
  readonly index: number;
  /** In lines. */
  readonly size: number;
}

export interface LinePlace {
  readonly id: RecordId;
  /** The line within its record … */
  readonly index: number;
  /** … how much of it is above the place, from 0 to 1 … */
  readonly part: number;
  /** … and how much of the record is. */
  readonly share: number;
}

export class LineCount {
  readonly #ids: readonly RecordId[];
  readonly #places: ReadonlyMap<RecordId, number>;
  /** The lines above each record, and at the end all of them. */
  readonly #above: readonly number[];
  tall: TallLine | null = null;

  /** @param sizeOf  how many lines a record takes: one at least */
  constructor(ids: readonly RecordId[], sizeOf: (id: RecordId) => number) {
    let sum = 0;
    const above = [0];
    for (const id of ids) {
      sum += sizeOf(id);
      above.push(sum);
    }
    this.#ids = ids;
    this.#places = new Map(ids.map((id, place) => [id, place]));
    this.#above = above;
  }

  /** Which line of the list is the tall one, and the room that it takes beyond one line. */
  #tall(): { line: number; more: number } | null {
    const place = this.tall && this.#places.get(this.tall.id);
    if (!this.tall || place === undefined || place === null) return null;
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
    let [low, high] = [0, this.#ids.length - 1];
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if ((this.#above[middle] as number) <= line) low = middle;
      else high = middle - 1;
    }
    const [start, end] = [this.#above[low] as number, this.#above[low + 1] as number];
    const index = line - start;
    return { id: this.#ids[low] as RecordId, index, part, share: (index + part) / (end - start) };
  }
}
