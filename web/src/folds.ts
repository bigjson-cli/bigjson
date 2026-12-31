import type { RecordId, ValuePath } from './protocol/index.ts';

/** The JSON text of a path, to use it as a key. */
export const keyOf = (path: ValuePath): string => JSON.stringify(path);

/** What was opened and closed by hand in one record. */
interface Touched {
  /** Everything is open, apart from `nodes`. */
  all: boolean;
  nodes: Map<string, boolean>;
}

/**
 * How deep records open: a base for all of them, plus what was toggled by hand.
 * As in the preview, `design/mockup/js/lines.js`.
 */
export class FoldState {
  /** How deep a record opens. `Infinity` is "All". */
  depth = 2;
  /** Records start open. */
  expanded = false;
  readonly #touched = new Map<RecordId, Touched>();
  readonly #full = new Set<string>();
  #changes = 0;
  /** The last change of all records … */
  #ofAll = 0;
  /** … and of single ones since. */
  readonly #ofOne = new Map<RecordId, number>();

  /** Another number after each change that can give the record other lines. */
  changeOf(id: RecordId): number {
    return this.#ofOne.get(id) ?? this.#ofAll;
  }

  /** Another number after each change of any record. */
  get changes(): number {
    return this.#changes;
  }

  #note(id: RecordId): void {
    this.#changes += 1;
    this.#ofOne.set(id, this.#changes);
  }

  /** Whether a record is open, as far as the folds know: `false` when all stand on one line. */
  get isAnyOpen(): boolean {
    return this.expanded || [...this.#touched.keys()].some((id) => this.isOpen(id, []));
  }

  isOpen(id: RecordId, path: ValuePath): boolean {
    const own = this.#touched.get(id);
    const choice = own?.nodes.get(keyOf(path));
    if (choice !== undefined) return choice;
    if (own?.all) return true;
    // A record opened by hand unfolds as deep as `depth` says.
    return path.length === 0 ? this.expanded : path.length < this.depth;
  }

  setOpen(id: RecordId, path: ValuePath, open: boolean): void {
    let own = this.#touched.get(id);
    if (!own) {
      own = { all: false, nodes: new Map() };
      this.#touched.set(id, own);
    }
    own.nodes.set(keyOf(path), open);
    this.#note(id);
  }

  /** Opens every level of a record. */
  openFully(id: RecordId): void {
    this.#touched.set(id, { all: true, nodes: new Map([[keyOf([]), true]]) });
    this.#note(id);
  }

  /** Sets the base, and forgets what was toggled by hand. */
  setAll(expanded: boolean, depth: number = this.depth): void {
    this.expanded = expanded;
    this.depth = depth;
    this.#touched.clear();
    this.#ofOne.clear();
    this.#changes += 1;
    this.#ofAll = this.#changes;
  }

  /** Shows a long text without cutting it, from now on. */
  showInFull(id: RecordId, path: ValuePath): void {
    this.#full.add(`${id} ${keyOf(path)}`);
    this.#note(id);
  }

  isFull(id: RecordId, path: ValuePath): boolean {
    return this.#full.has(`${id} ${keyOf(path)}`);
  }
}
