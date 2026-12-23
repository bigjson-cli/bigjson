// The line model: a record -> the display lines it takes with the current
// folding. No DOM. A collapsed record is one line; an expanded one is its
// pretty-printed JSON, one member per line.
import { isObject } from './formats.js';

export const keyOf = (path) => JSON.stringify(path);
const isContainer = (value) => Array.isArray(value) || isObject(value);
const sizeOf = (value) => (Array.isArray(value) ? value.length : Object.keys(value).length);

/**
 * How deep records open: a base for all of them, plus what was toggled by hand.
 * `depth` is the stepper value; `expanded` says whether records start open.
 */
export class FoldState {
  constructor() {
    this.depth = 2;
    this.expanded = false;
    this.touched = new Map(); // record id -> { all: boolean, nodes: Map<path key, open> }
    this.full = new Set(); // long strings shown in full: "id path"
  }

  isOpen(id, path) {
    const own = this.touched.get(id);
    const choice = own?.nodes.get(keyOf(path));
    if (choice !== undefined) return choice;
    if (own?.all) return true;
    // A record opened by hand unfolds as deep as the stepper says.
    return path.length === 0 ? this.expanded : path.length < this.depth;
  }

  setOpen(id, path, open) {
    if (!this.touched.has(id)) this.touched.set(id, { all: false, nodes: new Map() });
    this.touched.get(id).nodes.set(keyOf(path), open);
  }

  openFully(id) {
    this.touched.set(id, { all: true, nodes: new Map([[keyOf([]), true]]) });
  }

  setAll(expanded, depth = this.depth) {
    this.expanded = expanded;
    this.depth = depth;
    this.touched.clear();
  }

  showInFull(id, path) {
    this.full.add(`${id} ${keyOf(path)}`);
  }

  isFull(id, path) {
    return this.full.has(`${id} ${keyOf(path)}`);
  }
}

/**
 * @returns lines: { key, path, depth, kind, name?, value?, comma, foldable, size? }
 *   kind: 'compact' a whole record on one line     'raw'   a broken line
 *         'open' / 'close' brackets on their own   'folded' a closed container
 *         'value' a scalar or empty container      'lazy'  a member to zoom into
 *   (files.js adds one more kind, 'editor', for a record being edited as text)
 */
export function buildLines(id, rec, folds) {
  const top = { key: keyOf([]), path: [], depth: 0, name: rec?.key, comma: false, foldable: false };
  if (!rec) return [{ ...top, kind: 'gone' }]; // a reverted insert, until the view moves on
  if (!rec.valid) return [{ ...top, kind: 'raw' }];
  if (rec.lazy) return [{ ...top, kind: 'lazy', size: rec.lazy.count, foldable: true }];
  if (!isContainer(rec.value) || !sizeOf(rec.value)) return [{ ...top, kind: 'value', value: rec.value }];
  if (!folds.isOpen(id, [])) return [{ ...top, kind: 'compact', value: rec.value, foldable: true }];
  const lines = [];
  addNode(lines, id, folds, { path: [], name: rec.key, value: rec.value, comma: false });
  return lines;
}

function addNode(lines, id, folds, { path, name, value, comma }) {
  const line = { key: keyOf(path), path, depth: path.length, name, value, comma, foldable: false, kind: 'value' };
  lines.push(line);
  if (!isContainer(value) || !sizeOf(value)) return;
  line.foldable = true;
  if (!folds.isOpen(id, path)) {
    line.kind = 'folded';
    line.size = sizeOf(value);
    return;
  }
  line.kind = 'open';
  const members = Array.isArray(value) ? value.map((item, i) => [i, item]) : Object.entries(value);
  members.forEach(([step, member], i) => {
    const label = Array.isArray(value) ? undefined : step;
    addNode(lines, id, folds, { path: [...path, step], name: label, value: member, comma: i < members.length - 1 });
  });
  lines.push({ key: `${keyOf(path)}/`, path, depth: path.length, value, comma, foldable: false, kind: 'close' });
}

/** Index of the line with this key, or of its nearest still visible ancestor. */
export function findLine(lines, line) {
  const exact = lines.findIndex((other) => other.key === line.key);
  if (exact >= 0) return exact;
  for (let depth = line.path.length; depth > 0; depth--) {
    const at = lines.findIndex((other) => other.key === keyOf(line.path.slice(0, depth)));
    if (at >= 0) return at;
  }
  return 0;
}
