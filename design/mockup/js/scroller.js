/*
 * The virtual scroller.
 *
 * There is no tall scrolling element: a billion records would need a page far
 * higher than any browser allows. Instead one small fact says where we are,
 *
 *     anchor = { id, line, px }
 *
 * the record at the top of the viewport, the line within that record, and how
 * many pixels of that line are already scrolled past. Everything else follows:
 * a frame starts at the anchor and asks for lines downwards until the viewport
 * is full. Scrolling walks the anchor over line heights.
 *
 * Because the anchor names a record, and not a pixel offset or a rank among
 * matches, it stays right when anything around it changes: folding, wrapping,
 * resizing, filtering, editing, switching files.
 *
 * Finding a neighbour can take long under a sparse filter, so the source may
 * answer "pending". The frame then draws what it has, shows a quiet note, and
 * carries on in the next frame.
 *
 * Source: {
 *   view    { total, next(id, dir, deadline), seek(id, dir, deadline), passed }  see view.js
 *   lines   (id) -> display lines of a record                          see lines.js
 *   draw    (id, line) -> element
 *   wrap    whether heights vary and must be measured
 *   isEmpty true when it is known that no record is visible: no need to search
 * }
 */
import { findLine } from './lines.js';
import { formatCount, formatPercent } from './format.js';
import { Scrollbar } from './scrollbar.js';

export const LINE = 22; // height of an unwrapped line, as in app.css
const OVERSCAN = 3 * LINE;
const SLICE = 12; // ms one frame may spend looking for records
const POOL = 400; // elements kept for reuse

const PATIENCE = 150; // ms a search may take before the rows on screen count as stale

const NOTES = {
  pending: (passed) => (passed ? `searching… ${formatCount(passed)} records checked` : 'searching…'),
  limit: () => 'no match in the next 2,000,000 records (preview limit)',
};

const NO_ROWS = { rows: [], tail: null, passed: 0, bottom: 0 };

export class Scroller {
  /** @param on  { frame(), current() } optional callbacks: after a frame, after the current line moved */
  constructor(host, on = {}) {
    this.host = host;
    this.on = on;
    this.source = null;
    this.anchor = { id: 0, line: 0, px: 0 };
    this.current = null; // { id, line } the highlighted line, line as in lines.js
    this.pool = new Map(); // "id key" -> { el, height }
    this.layout = NO_ROWS;
    this.wheel = 0; // pixels asked for since the last frame
    this.seeking = null; // while a jump looks for its record, see #seek
    this.waiting = false; // true when that takes long: the rows on screen are stale
    this.nothing = null; // 'end' or 'limit' when no visible record was found at all
    this.flashing = null; // id of a record being pointed out
    this.scheduled = false;
    this.#buildDom();
    this.#listen();
  }

  #buildDom() {
    const add = (parent, cls) => {
      const el = parent.appendChild(document.createElement('div'));
      el.className = cls;
      return el;
    };
    this.flow = add(this.host, 'flow');
    this.rowsEl = add(this.flow, 'rows');
    this.rowsEl.setAttribute('role', 'list');
    this.tailEl = add(this.flow, 'edge-note');
    this.headEl = add(this.host, 'edge-note head');
    this.measureEl = add(this.host, 'rows measure');
    this.measureEl.setAttribute('aria-hidden', 'true');
    this.bar = new Scrollbar(add(this.host, 'track'), {
      onSeek: (fraction) => this.seekFraction(fraction),
      onPage: (dir) => this.page(dir),
      onRelease: () => this.schedule(),
      label: (fraction) => `record ${formatCount(this.#idAt(fraction) + 1)} · ${formatPercent(fraction)}`,
    });
  }

  #listen() {
    this.host.addEventListener('wheel', (event) => {
      if (event.ctrlKey || !event.deltaY) return; // pinch zoom, sideways swipe
      if (event.target.closest('textarea, .popover')) return; // these scroll on their own
      event.preventDefault();
      const unit = event.deltaMode === 1 ? LINE : event.deltaMode === 2 ? this.height : 1;
      this.moveBy(event.deltaY * unit);
    }, { passive: false });
    // Typing in an editor can make the browser scroll the clipped content.
    this.host.addEventListener('scroll', () => this.host.scrollTo(0, 0));
    this.host.addEventListener('keydown', (event) => {
      if (event.target === this.host) this.#key(event);
    });
    new ResizeObserver(() => {
      if (this.host.clientWidth !== this.width) this.#forgetHeights();
      this.bar.drawDensity();
      this.schedule();
    }).observe(this.host);
  }

  get height() {
    return this.host.clientHeight;
  }

  // -------------------------------------------------------------- changing

  /** Shows another source at the given place; the anchor record is looked up if needed. */
  show(source, { anchor, current = null }) {
    this.source = source;
    this.anchor = { ...anchor };
    this.current = current;
    this.wheel = 0;
    this.seeking = null;
    this.#seek({ id: anchor.id, dir: 1 });
    this.#forgetElements();
    this.#clear();
    this.schedule();
  }

  /** The rows of one source must never be seen under the name of another. */
  #clear() {
    this.layout = NO_ROWS;
    this.nothing = null;
    this.headNote = null;
    this.rowsEl.replaceChildren();
    this.#note(this.tailEl, null);
    this.#note(this.headEl, null);
    this.#setWaiting(false);
    this.on.frame?.();
  }

  /**
   * Runs `change`, which alters lines or their look, and keeps the place: the
   * line at the top stays there, or its nearest ancestor if it was folded away.
   * With `pin` ({ id, line }) that line keeps its position on screen instead.
   */
  update(change, pin = null) {
    const { anchor } = this;
    const top = this.source.lines(anchor.id)[anchor.line];
    const pinned = pin && this.#rowOf(pin.id, pin.line);
    change();
    this.#forgetElements();
    if (pinned) {
      this.#place(pin.id, findLine(this.source.lines(pin.id), pin.line), pinned.y);
    } else if (top) {
      const line = findLine(this.source.lines(anchor.id), top);
      if (this.source.lines(anchor.id)[line].key !== top.key) anchor.px = 0;
      anchor.line = line;
    }
    if (this.current) {
      const lines = this.source.lines(this.current.id);
      this.current.line = lines[findLine(lines, this.current.line)];
      if (this.current.line.kind === 'gone') this.current = null;
    }
    // The record at the top may just have been filtered out; then the next
    // match takes its place. When it is still there this changes nothing.
    this.wheel = 0;
    this.#seek({ id: this.anchor.id, dir: 1 });
    this.schedule();
  }

  /** Briefly highlights a record, once the coming frame has drawn it. */
  flash(id) {
    this.flashing = id;
    this.schedule();
    setTimeout(() => {
      this.flashing = null;
      this.schedule();
    }, 900);
  }

  /** Puts a line `y` pixels below the top of the viewport. */
  #place(id, line, y) {
    this.anchor = { id, line, px: 0 };
    this.#walk(-y, performance.now() + SLICE);
  }

  #rowOf(id, line) {
    return this.layout.rows.find((row) => row.id === id && row.line.key === line.key);
  }

  /** The { id, line } a row element shows. */
  rowAt(el) {
    return this.layout.rows[[...this.rowsEl.children].indexOf(el)];
  }

  /** The element that shows a line, if it is on screen. */
  elementOf(id, line) {
    return this.rowsEl.children[this.layout.rows.indexOf(this.#rowOf(id, line))];
  }

  #forgetElements() {
    this.pool.clear();
  }

  #forgetHeights() {
    this.width = this.host.clientWidth;
    for (const entry of this.pool.values()) entry.height = null;
  }

  // ---------------------------------------------------------------- moving

  moveBy(pixels) {
    // Scrolling cancels a jump. It must wait for a refilter, though: until that
    // has found its record, the anchor may be one the filter hides.
    if (this.seeking?.then) this.seeking = null;
    this.wheel += pixels;
    this.schedule();
  }

  page(dir) {
    this.moveBy(dir * (this.height - LINE));
  }

  #idAt(fraction) {
    return Math.min(this.source.view.total - 1, Math.floor(fraction * this.source.view.total));
  }

  /**
   * Starts looking for a record; the coming frames do the work.
   * @param target  { id, dir, then } `then(found id)` places the anchor
   */
  #seek(target) {
    // A new target during a search does not make the rows any fresher.
    const since = this.seeking?.since ?? performance.now();
    this.seeking = { ...target, since, passed: 0 };
  }

  seekFraction(fraction) {
    if (fraction >= 1) this.goToEnd();
    else this.goTo(this.#idAt(fraction));
  }

  /** Jumps to the first visible record at or after `id` and puts it `y` pixels down. */
  goTo(id, { y = 0, select = false } = {}) {
    this.#seek({ id, dir: 1, then: (found) => {
      this.#place(found, 0, y);
      if (select) this.#setCurrent(found, this.source.lines(found)[0]);
    } });
    this.wheel = 0;
    this.schedule();
  }

  goToEnd() {
    this.#seek({ id: this.source.view.total, dir: -1, then: (found) => {
      const last = this.source.lines(found).length - 1;
      this.#place(found, last, this.height - this.#heightOf(found, last));
    } });
    this.wheel = 0;
    this.schedule();
  }

  /** The line after or before a line, across records. */
  #step(id, line, dir, deadline) {
    const to = line + dir;
    if (to >= 0 && to < this.source.lines(id).length) return { id, line: to };
    const next = this.source.view.next(id, dir, deadline);
    if (next.wait) return next;
    return { id: next.id, line: dir > 0 ? 0 : this.source.lines(next.id).length - 1 };
  }

  /** Moves the anchor by pixels. What cannot be walked yet goes back into `wheel`. */
  #walk(pixels, deadline) {
    const { anchor } = this;
    this.headNote = null;
    anchor.px += pixels;
    while (anchor.px < 0) {
      const previous = this.#step(anchor.id, anchor.line, -1, deadline);
      if (previous.wait) {
        if (previous.wait === 'pending') this.wheel += anchor.px;
        if (previous.wait !== 'end') this.headNote = { wait: previous.wait, passed: this.source.view.passed };
        anchor.px = 0;
        return;
      }
      Object.assign(anchor, previous);
      anchor.px += this.#heightOf(anchor.id, anchor.line);
    }
    for (;;) {
      const height = this.#heightOf(anchor.id, anchor.line);
      if (anchor.px < height) return;
      const next = this.#step(anchor.id, anchor.line, 1, deadline);
      if (next.wait) {
        if (next.wait === 'pending') this.wheel += anchor.px - height;
        anchor.px = height - 1;
        return;
      }
      anchor.px -= height;
      Object.assign(anchor, next);
    }
  }

  // --------------------------------------------------------------- drawing

  schedule() {
    if (this.scheduled) return;
    this.scheduled = true;
    requestAnimationFrame(() => {
      this.scheduled = false;
      this.frame();
    });
  }

  frame() {
    if (!this.source || !this.height) return;
    const deadline = performance.now() + SLICE;
    if (this.seeking && !this.#continueSeek(deadline)) {
      if (!this.waiting && performance.now() - this.seeking.since >= PATIENCE) {
        this.nothing = null;
        this.#note(this.tailEl, null);
        this.#setWaiting(true);
        this.on.frame?.();
      }
      this.schedule();
      return;
    }
    this.#setWaiting(false);
    this.#normalise();
    if (this.wheel) {
      const pixels = this.wheel;
      this.wheel = 0;
      this.#walk(pixels, deadline);
    }
    this.layout = this.#fill(deadline);
    const gap = this.height - this.layout.bottom;
    if (this.layout.tail === 'end' && gap > 0) {
      this.#walk(-gap, deadline); // never scroll past the last line
      this.layout = this.#fill(deadline);
    }
    this.#paint();
    if (this.wheel || this.layout.tail === 'pending') this.schedule();
  }

  #setWaiting(waiting) {
    this.waiting = waiting;
    this.flow.classList.toggle('waiting', waiting);
  }

  /** One slice of a jump. Returns false while it still has to look further. */
  #continueSeek(deadline) {
    const { id, dir, then } = this.seeking;
    const { view, isEmpty } = this.source;
    const found = isEmpty ? { wait: 'end' } : view.seek(id, dir, deadline);
    const passed = this.seeking.passed + view.passed;
    this.#note(this.headEl, found.wait === 'pending' ? { wait: 'pending', passed } : null);
    if (found.wait === 'pending') return false;
    if (found.wait && !this.seeking.turned) {
      this.seeking = { ...this.seeking, dir: -dir, turned: true, passed }; // nothing this way: try the other
      return this.#continueSeek(deadline);
    }
    this.seeking = null;
    this.nothing = found.wait ?? null;
    if (this.nothing) return true;
    if (then) then(found.id);
    else if (found.id !== this.anchor.id) this.anchor = { id: found.id, line: 0, px: 0 };
    return true;
  }

  /** Lines may have become fewer or lower since the anchor was set. */
  #normalise() {
    const { anchor } = this;
    if (this.nothing) return;
    anchor.line = Math.min(anchor.line, this.source.lines(anchor.id).length - 1);
    if (anchor.px >= this.#heightOf(anchor.id, anchor.line)) anchor.px = 0;
  }

  /** Lines from the anchor down until the viewport, plus some overscan, is full. */
  #fill(deadline) {
    const rows = [];
    let { id, line, px } = this.anchor;
    let y = -px;
    let tail = null;
    while (!this.nothing && y < this.height + OVERSCAN) {
      const height = this.#heightOf(id, line);
      rows.push({ id, line: this.source.lines(id)[line], y, height });
      y += height;
      const next = this.#step(id, line, 1, deadline);
      if (next.wait) {
        tail = next.wait;
        break;
      }
      ({ id, line } = next);
    }
    return { rows, tail, passed: this.source.view.passed, bottom: y };
  }

  #entry(id, line) {
    const key = `${id} ${line.key}`;
    let entry = this.pool.get(key);
    if (!entry) this.pool.set(key, (entry = { el: this.source.draw(id, line), height: null }));
    return entry;
  }

  /** Wrapped lines are measured once, in a hidden copy of the row container. */
  #heightOf(id, index) {
    const line = this.source.lines(id)[index];
    if (line.height) return line.height;
    if (!this.source.wrap) return LINE;
    const entry = this.#entry(id, line);
    if (!entry.height) {
      if (!entry.el.isConnected) this.measureEl.append(entry.el);
      entry.height = entry.el.getBoundingClientRect().height;
    }
    return entry.height;
  }

  #paint() {
    const { rows, tail, passed } = this.layout;
    const shown = rows.map((row) => this.#entry(row.id, row.line).el);
    const keep = new Set(shown);
    // Drop the rows that left first, so the ones that stay are never moved.
    for (const el of [...this.rowsEl.children]) if (!keep.has(el)) el.remove();
    let cursor = this.rowsEl.firstChild;
    shown.forEach((el, i) => {
      const { id, line } = rows[i];
      el.classList.toggle('current', this.current?.id === id && this.current.line.key === line.key);
      el.classList.toggle('flash', this.flashing === id);
      if (el === cursor) cursor = cursor.nextSibling;
      else this.rowsEl.insertBefore(el, cursor);
    });
    this.measureEl.replaceChildren();
    if (this.pool.size > POOL) {
      for (const [key, entry] of this.pool) if (!keep.has(entry.el)) this.pool.delete(key);
    }
    const ratio = window.devicePixelRatio || 1;
    this.flow.style.transform = `translateY(${-Math.round(this.anchor.px * ratio) / ratio}px)`;
    this.#note(this.tailEl, tail && tail !== 'end' ? { wait: tail, passed } : null);
    this.#note(this.headEl, this.headNote);
    this.#updateBar();
    this.on.frame?.();
  }

  /** @param note  { wait, passed } or null */
  #note(el, note) {
    el.textContent = note ? NOTES[note.wait](note.passed) : '';
    el.hidden = !note;
  }

  /** The thumb shows the place in the file, so a filter never moves it. */
  #updateBar() {
    const { rows, tail } = this.layout;
    const { total } = this.source.view;
    const { id, line } = this.anchor;
    const lastId = rows.length ? rows.at(-1).id : 0;
    const atFileEnd = tail === 'end' && lastId >= total - 1;
    const fits = id === 0 && line === 0 && !this.anchor.px && atFileEnd;
    const within = line / this.source.lines(id).length;
    const fraction = atFileEnd && !fits ? 1 : (id + within) / total;
    const visible = rows.filter((row, i) => row.y < this.height && row.id !== rows[i - 1]?.id).length;
    this.bar.update(fraction, visible / total, fits);
  }

  // ------------------------------------------------------------ the keyboard

  #setCurrent(id, line) {
    this.current = { id, line };
    this.on.current?.();
  }

  /** Highlights a line and scrolls just enough to show all of it. */
  select(id, line) {
    this.#setCurrent(id, line);
    const row = this.#rowOf(id, line);
    if (!row) this.goTo(id, { y: this.height / 3 });
    else if (row.y < 0) this.moveBy(row.y);
    else if (row.y + row.height > this.height) this.moveBy(row.y + row.height - this.height);
    this.schedule();
  }

  #selectNeighbour(dir) {
    const { current, layout } = this;
    if (this.waiting) return;
    if (!current || !this.#rowOf(current.id, current.line)) {
      const first = layout.rows.find((row) => row.y >= 0);
      if (first) this.select(first.id, first.line);
      return;
    }
    const lines = this.source.lines(current.id);
    const next = this.#step(current.id, findLine(lines, current.line), dir, performance.now() + SLICE);
    if (next.wait) return;
    const line = this.source.lines(next.id)[next.line];
    const from = this.#rowOf(current.id, current.line);
    this.#setCurrent(next.id, line);
    const height = this.#heightOf(next.id, next.line);
    const y = dir > 0 ? from.y + from.height : from.y - height;
    if (y < 0) this.moveBy(y);
    else if (y + height > this.height) this.moveBy(y + height - this.height);
    this.schedule();
  }

  #key(event) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const actions = {
      ArrowDown: () => this.#selectNeighbour(1),
      ArrowUp: () => this.#selectNeighbour(-1),
      PageDown: () => this.page(1),
      PageUp: () => this.page(-1),
      ' ': () => this.page(event.shiftKey ? -1 : 1),
      Home: () => this.goTo(0),
      End: () => this.goToEnd(),
    };
    if (!actions[event.key]) return;
    event.preventDefault();
    actions[event.key]();
  }
}
