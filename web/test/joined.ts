// Files for the joined list whose sources are models of a few lines, so that thousands of orders
// can be tried. A model does what `Windows` does: it has a stretch of its records, asks for more
// beside it, and says nothing to anybody when a search fails or is replaced.
import { Joined, type Part } from '../src/joined.ts';
import { ROOT } from '../src/jsontext.ts';
import { Line } from '../src/lines.ts';
import type { Direction, RecordId, ViewRecord, WindowFrom } from '../src/protocol/index.ts';
import type { RowKey } from '../src/rowkey.ts';
import type { Listed, Source } from '../src/scroller.ts';
import { data, type Text } from '../src/text.ts';

/** The same numbers for the same seed, below a limit. */
export function randomFrom(seed: number): (below: number) => number {
  let state = seed * 2654435761;
  return (below) => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), state | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) % below;
  };
}

/** What the server would do next. Nothing happens by itself. */
export class World {
  readonly tasks: (() => void)[] = [];
  /** Which task comes next. */
  pick: (below: number) => number = () => 0;

  later(task: () => void): void {
    this.tasks.push(task);
  }
  step(): boolean {
    const [task] = this.tasks.splice(this.pick(this.tasks.length || 1), 1);
    task?.();
    return task !== undefined;
  }
  run(): void {
    for (let steps = 0; this.step(); steps++) if (steps > 100_000) throw new Error('It never ends.');
  }
}

export const BROKEN = data('The disk is broken.');

/** So many records come with one answer. */
const WINDOW = 3;

interface FakeSearch {
  from: WindowFrom;
  dir: Direction;
  found: (id: RecordId | null) => void;
}

export class FakeSource implements Source {
  readonly file: FakeFile;
  /** The part of the records that is here: from the first up to, but not with, the second. */
  here: [number, number] = [0, 0];
  /** It is known that nothing stands above, or below. */
  ended: Record<Direction, boolean> = { 1: false, [-1]: false };
  #fetching: Record<Direction, boolean> = { 1: false, [-1]: false };
  /** Which windows beside have failed. */
  #blocked: Record<Direction, boolean> = { 1: false, [-1]: false };
  #search: FakeSearch | null = null;
  stopped = false;
  isPartly = false;
  note: Text | '' = '';
  seeks = 0;
  moves = 0;
  looks: [RecordId, RecordId, Direction][] = [];

  constructor(file: FakeFile) {
    this.file = file;
  }
  get ids(): readonly RecordId[] {
    return this.file.ids;
  }
  get seeking(): boolean {
    return this.#search !== null;
  }
  /** Nobody has counted: that nothing was found is all that is known. */
  get isEmpty(): boolean {
    return this.file.isKnownEmpty;
  }
  has(id: RecordId): boolean {
    const at = this.ids.indexOf(id);
    return at >= this.here[0] && at < this.here[1];
  }
  record = (id: RecordId): ViewRecord | null => (this.has(id) ? ({ id } as ViewRecord) : null);
  lines(id: RecordId): readonly Line[] {
    return [new Line(`${this.file.key}/${id}`, ROOT, 'compact')];
  }
  draw(): HTMLElement {
    throw new Error('not drawn');
  }

  next(id: RecordId, dir: Direction): RecordId | 'pending' | 'end' {
    if (!this.has(id)) return 'pending';
    const at = this.ids.indexOf(id) + dir;
    if (at >= this.here[0] && at < this.here[1]) return this.ids[at] as RecordId;
    if (this.ended[dir]) return 'end';
    this.#fetch(dir);
    return 'pending';
  }
  #fetch(dir: Direction): void {
    if (this.#fetching[dir] || this.#blocked[dir] || this.stopped) return;
    this.#fetching[dir] = true;
    this.file.world.later(() => {
      if (this.file.source !== this || !this.#fetching[dir]) return;
      this.#fetching[dir] = false;
      const [first, end] = this.here;
      if (this.file.failsBeside > 0 || this.file.isUnreadable || !this.file.canRead(first - 1, end, dir)) {
        this.file.failsBeside -= 1;
        this.#blocked[dir] = true;
        this.file.tell();
        return;
      }
      this.ended[dir] = dir === 1 ? end + WINDOW >= this.ids.length : first - WINDOW <= 0;
      this.here =
        dir === 1 ? [first, Math.min(this.ids.length, end + WINDOW)] : [Math.max(0, first - WINDOW), end];
      this.file.tell();
    });
  }

  failure = (dir: Direction): Text | null => (this.#blocked[dir] ? this.file.why : null);
  retry(): void {
    this.#blocked = { 1: false, [-1]: false };
  }

  fraction(id: RecordId, share: number): number {
    return (this.ids.indexOf(id) + share) / this.ids.length;
  }

  inLines = (): null => null;
  listed = (): Listed => ({
    rows: this.ids.slice(...this.here),
    isWhole: this.ended[1] && this.ended[-1],
    isComing: false,
  });
  size = (): number => 1;
  readonly isAnyOpen = false;
  readonly hasMore = false;
  readonly state = '';

  seek(from: WindowFrom, dir: Direction, found: (id: RecordId | null) => void): void {
    this.seeks += 1;
    this.file.seeks += 1;
    this.stopped = false;
    this.retry();
    if (this.ids.length === 0 && this.ended[1] && this.ended[-1]) {
      found(null);
      return;
    }
    const search = { from, dir, found };
    this.#search = search;
    this.file.world.later(() => {
      if (this.#search !== search || this.file.source !== this) return;
      this.#search = null;
      if (this.file.isUnreadable || !this.file.canLand(search)) this.#blocked = { 1: true, [-1]: true };
      else found(this.#land(search));
      this.file.tell();
    });
  }
  /** The window of a search takes the place of what was here, unless they touch. */
  #land({ from, dir }: FakeSearch): RecordId | null {
    const count = this.ids.length;
    if (count === 0) {
      this.ended = { 1: true, [-1]: true };
      return null;
    }
    const wanted = 'id' in from ? this.ids.indexOf(from.id) : 'fraction' in from ? from.fraction * count : 0;
    const at = Math.min(count - 1, Math.max(0, Math.floor(wanted)));
    const window: [number, number] =
      dir === 1 ? [at, Math.min(count, at + WINDOW)] : [Math.max(0, at + 1 - WINDOW), at + 1];
    const [first, end] = this.here;
    if (end > first && window[0] <= end && window[1] >= first) {
      this.here = [Math.min(first, window[0]), Math.max(end, window[1])];
    } else {
      this.here = window;
      this.ended = { 1: false, [-1]: false };
      this.#fetching = { 1: false, [-1]: false };
    }
    return this.ids[at] as RecordId;
  }
  /** As `Windows` does, it tells everybody at once. */
  stopSeek(): void {
    if (!this.#search) return;
    this.#search = null;
    this.file.tell();
  }
  /** The user presses `Cancel`. */
  stopSearching(): void {
    this.#search = null;
    this.stopped = true;
    this.file.tell();
  }
  moved(): void {
    this.moves += 1;
    this.stopped = false;
  }
  /** The records are other ones: what was here is read again. */
  refresh(): void {
    this.here = [0, 0];
    this.ended = { 1: false, [-1]: false };
    this.#fetching = { 1: false, [-1]: false };
    this.retry();
    const search = this.#search;
    this.#search = null;
    if (search) this.seek(search.from, search.dir, search.found);
    this.file.tell();
  }
  /** Records were added at the end. */
  grown(): void {
    this.ended[1] = false;
    if (this.ids.length > 0 && this.here[1] === 0) this.ended[-1] = false;
    this.file.tell();
  }
  hasEnded = (dir: Direction): boolean => this.ended[dir];
  look(top: RecordId, bottom: RecordId, dir: Direction): void {
    this.looks.push([top, bottom, dir]);
  }
  isFirstRecord = (id: RecordId): boolean => id === this.ids[0];
  digits = (ids: ReadonlySet<RecordId>): number => Math.max(...[...ids].map((id) => id.length));
}

export class FakeFile implements Part {
  readonly key: string;
  readonly world: World;
  ids: RecordId[];
  bytes: number;
  isEmpty = false;
  isCounting = false;
  get records(): number {
    return this.ids.length;
  }
  reading = '';
  source: FakeSource | null = null;
  failed: Text | null = null;
  /** Every window of it fails. */
  isUnreadable = false;
  /** What is told of a window that fails. */
  why: Text | null = BROKEN;
  /** From this record on nothing can be read. */
  brokenFrom = Number.POSITIVE_INFINITY;
  /** `view.open` is refused. */
  isRefused = false;
  /** So many windows beside the records that are here fail. */
  failsBeside = 0;
  /** Its source knows by itself that it has nothing. */
  isKnownEmpty = false;
  opened = 0;
  seeks = 0;
  #isOpening = false;
  tell: () => void = () => {};

  constructor(world: World, key: string, count: number, bytes = 100) {
    this.world = world;
    this.key = key;
    this.bytes = bytes;
    this.ids = Array.from({ length: count }, (_, at) => `${at}`);
  }
  /** Whether the window above or below can be read. */
  canRead(above: number, below: number, dir: Direction): boolean {
    const last = dir === 1 ? Math.min(this.ids.length, below + WINDOW) - 1 : above;
    return last < this.brokenFrom;
  }
  canLand({ from, dir }: FakeSearch): boolean {
    const count = this.ids.length;
    const at = 'fraction' in from ? Math.min(count - 1, Math.floor(from.fraction * count)) : 0;
    return (dir === 1 ? Math.min(count, at + WINDOW) - 1 : at) < this.brokenFrom;
  }
  /** Its records are other ones, by an edit or because it was read again. */
  become(count: number): void {
    this.ids = Array.from({ length: count }, (_, at) => `${at}`);
    this.reading += '.';
    this.source?.refresh();
    this.tell();
  }
  open(): void {
    if (this.#isOpening) return;
    this.#isOpening = true;
    this.world.later(() => {
      this.#isOpening = false;
      this.opened += 1;
      if (this.isRefused) this.failed = data('gone');
      else this.source = new FakeSource(this);
      this.tell();
    });
  }
  close(): void {
    this.source = null;
    this.tell();
  }
  get keys(): RowKey[] {
    if (this.isRefused) return [`${this.key}/`];
    if (this.isUnreadable) return [`${this.key}/unread`];
    return this.ids.map((id) => `${this.key}/${id}`);
  }
}

export interface List {
  world: World;
  files: FakeFile[];
  joined: Joined;
  /** How often the host was called. */
  calls: () => number;
  /** The rows that were to keep their place. */
  held: RowKey[];
  /** What was told of searches that have failed. */
  told: Text[];
  /** Where a search has ended. `undefined`: it was not called. */
  find(from: WindowFrom, dir?: Direction): RowKey | null | undefined;
  /** The keys from one on. It throws when the list waits and nothing is on its way. */
  walk(from: RowKey, dir: Direction): RowKey[];
}

/** Files with so many records each. */
export function listOf(counts: readonly number[], prepare: (files: FakeFile[]) => void = () => {}): List {
  const world = new World();
  const files = counts.map((count, at) => new FakeFile(world, `f${at}`, count));
  prepare(files);
  let calls = 0;
  const held: RowKey[] = [];
  const told: Text[] = [];
  const joined = new Joined(files, {
    changed: (hold) => {
      calls += 1;
      if (hold !== undefined) held.push(hold);
    },
    failed: (why) => told.push(why),
    length: (total) => total,
    draw: () => {
      throw new Error('for the host');
    },
  });
  for (const file of files) file.tell = () => joined.changed();
  const find: List['find'] = (from, dir = 1) => {
    let found: RowKey | null | undefined;
    joined.seek(from, dir, (key) => {
      found = key;
    });
    world.run();
    return found;
  };
  const walk: List['walk'] = (from, dir) => {
    const keys = [from];
    for (let at = from; ; ) {
      joined.look(at, at, dir); // a screen of one row
      // As the scroller walks: it draws what stands behind a row, but does not always go there.
      const go = () => (joined.waits(at, dir) ? 'pending' : joined.next(at, dir));
      let next = go();
      while (next === 'pending') {
        if (!world.step()) throw new Error(`The list waits for ever behind ${at}.`);
        next = go();
      }
      if (next === 'end') return keys;
      keys.push(next);
      at = next;
    }
  };
  return { world, files, joined, calls: () => calls, held, told, find, walk };
}

export const keysOf = (files: readonly FakeFile[]): RowKey[] => files.flatMap(({ keys }) => keys);
