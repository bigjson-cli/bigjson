// The records of one container as the current filter shows them. Answers one
// question: which visible record comes next to this one? With a filter it
// evaluates whole blocks around that place and remembers them, within a time
// limit, so the caller can go on in the next frame.

const BLOCK = 512;
const MAX_BLOCKS = 40_000;
export const SEARCH_LIMIT = 2_000_000; // records a single search may pass

const sameChanges = (a, b) => a === b || (a.changes.size === b.changes.size && [...a.changes].every((change) => b.changes.has(change)));

export class RecordView {
  /**
   * @param container  { count, get(i) }
   * @param overlay    pending changes: { resolve(id, rec), inserted, canHide } or null
   * @param predicate  { inspect(rec, id) } or null to show everything
   * @param settled    the overlay when the filter was last applied; records changed
   *                   since then stay listed even when they no longer match
   */
  constructor(container, overlay = null, predicate = null, settled = null) {
    this.total = container.count;
    this.container = container;
    this.overlay = overlay;
    this.predicate = predicate;
    this.settled = settled && !sameChanges(settled, overlay) ? settled : null;
    /** Records the latest search went over, for a progress note. */
    this.passed = 0;
    this.inserted = overlay?.inserted ?? [];
    this.keep = null;
    this.sifts = Boolean(predicate || overlay?.canHide);
    this.blocks = new Map();
  }

  /** A record by id. Whole ids are file positions, fractions are inserted records. */
  record(id) {
    const base = this.#base(id);
    return this.overlay ? this.overlay.resolve(id, base) : base;
  }

  /**
   * What counts: { pass, kinds } as the filter sees the record, or null when it
   * is gone or marked deleted. The list shows more than this, see `isVisible`.
   */
  inspect(id) {
    const rec = this.record(id);
    if (!rec || rec.hidden || rec.state === 'deleted') return null;
    return this.predicate ? this.predicate.inspect(rec, id) : { pass: true, kinds: [] };
  }

  /** `keep` is shown whatever the filter says: a new record being written. */
  isVisible(id) {
    if (id === this.keep) return true;
    const rec = this.record(id);
    if (!rec || rec.hidden) return false;
    return !this.predicate || this.predicate.inspect(rec, id).pass || this.#isChanged(id);
  }

  /** True for a record that is only listed because it was changed. */
  isStray(id) {
    const rec = this.record(id);
    return Boolean(rec && !rec.hidden && this.predicate && !this.predicate.inspect(rec, id).pass && this.#isChanged(id));
  }

  /** True when the list may hold records that the count leaves out. */
  get mayListMore() {
    return Boolean(this.settled || this.overlay?.marksDeleted || this.keep !== null);
  }

  /** Changed since the filter was applied, or changed back by an undo. */
  #isChanged(id) {
    if (!this.settled) return false;
    const base = this.#base(id);
    return this.overlay.touches(id, base, this.settled) || this.settled.touches(id, base, this.overlay);
  }

  #base(id) {
    return Number.isInteger(id) ? this.container.get(id) : null;
  }

  /** The visible record after (dir 1) or before (dir -1) `id`. See `seek`. */
  next(id, dir, deadline) {
    return this.#find(id, dir, false, deadline);
  }

  /**
   * The visible record at `id`, or the nearest one in direction `dir`.
   * @returns {{ id: number } | { wait: 'pending' | 'end' | 'limit' }} 'pending'
   *          means the deadline passed: ask again, the work done so far is kept
   */
  seek(id, dir, deadline) {
    return this.#find(id, dir, true, deadline);
  }

  #find(id, dir, inclusive, deadline) {
    if (!this.sifts) return this.#neighbour(id, dir, inclusive);
    const accepts = (other) => (inclusive && other === id) || (dir > 0 ? other > id : other < id);
    const last = Math.floor((this.total - 1) / BLOCK);
    const start = Math.min(last, Math.max(0, Math.floor(id / BLOCK)));
    for (let b = start; b >= 0 && b <= last; b += dir) {
      this.passed = Math.abs(b - start) * BLOCK;
      if (this.passed > SEARCH_LIMIT) return { wait: 'limit' };
      if (!this.blocks.has(b) && performance.now() > deadline) return { wait: 'pending' };
      const ids = this.#block(b);
      const found = dir > 0 ? ids.find(accepts) : ids.findLast(accepts);
      if (found !== undefined) return { id: found };
    }
    return { wait: 'end' };
  }

  /** Ids of the visible records of a block, in file order. */
  #block(b) {
    let ids = this.blocks.get(b);
    if (ids) return ids;
    const from = b * BLOCK;
    const to = Math.min(this.total, from + BLOCK);
    ids = this.inserted.filter((id) => id >= from && id < to);
    for (let id = from; id < to; id++) ids.push(id);
    ids = ids.filter((id) => this.isVisible(id)).sort((a, b) => a - b);
    if (this.blocks.size > MAX_BLOCKS) this.blocks.clear();
    this.blocks.set(b, ids);
    return ids;
  }

  /** Without a filter the answer is arithmetic, plus the few inserted records. */
  #neighbour(id, dir, inclusive) {
    const step = inclusive ? 0 : 1;
    if (dir > 0) {
      const whole = Math.max(0, inclusive ? Math.ceil(id) : Math.floor(id) + step);
      const extra = this.inserted.find((other) => other > id || (inclusive && other === id));
      if (extra !== undefined && (extra < whole || whole >= this.total)) return { id: extra };
      return whole < this.total ? { id: whole } : { wait: 'end' };
    }
    const whole = Math.min(this.total - 1, inclusive ? Math.floor(id) : Math.ceil(id) - step);
    const extra = this.inserted.findLast((other) => other < id || (inclusive && other === id));
    if (extra !== undefined && extra > whole) return { id: extra };
    return whole >= 0 ? { id: whole } : { wait: 'end' };
  }
}
