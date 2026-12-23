// Pending changes: an ordered list of edits laid over the sample data when a
// record is produced. The data itself is never touched. A saved change stops
// being "pending" but keeps applying, which is all that Save does here.
import { formatCount } from './format.js';
import { deepEqual, isObject } from './formats.js';
import { EACH, formatPath, parsePath } from './query-parse.js';
import { compile } from './query.js';
import { Meta, Rec } from './record.js';

/*
 * A change is plain data, because it is also posted to the worker. `scope` is
 * the path of the container it belongs to, `id` a record id within it.
 *   { type: 'set',    scope, id, path, value, before }   path [] is the whole record
 *   { type: 'insert', scope, id, value }                 id is a fraction, see slotAfter
 *   { type: 'delete', scope, id }
 *   { type: 'bulk',   scope, action, where, count, approximate, path?, value?, to? }
 *                      action: 'delete' | 'set' | 'remove' | 'rename'
 * `before` is JSON text, kept for the Changes drawer only.
 */

// ------------------------------------------------------ editing plain values

/** Copy of `value` with the member at `steps` replaced. */
export function setAt(value, steps, next) {
  if (!steps.length) return next;
  const [step, ...rest] = steps;
  const copy = Array.isArray(value) ? [...value] : { ...value };
  copy[step] = setAt(copy[step], rest, next);
  return copy;
}

const shallowCopy = (value) => (Array.isArray(value) ? [...value] : { ...value });

/** Copy with `edit(copied owner, last step)` run on every owner the path leads to. */
function editOwners(value, steps, edit) {
  const [step, ...rest] = steps;
  if (step === EACH) {
    if (!Array.isArray(value)) return value;
    return rest.length ? value.map((item) => editOwners(item, rest, edit)) : value.reduce((copy, _, i) => edit(copy, i), [...value]);
  }
  const fits = typeof step === 'number' ? Array.isArray(value) && step in value : isObject(value);
  if (!fits) return value;
  if (!rest.length) return edit(shallowCopy(value), step);
  if (!(step in value)) return value;
  const copy = shallowCopy(value);
  copy[step] = editOwners(copy[step], rest, edit);
  return copy;
}

const BULK_EDITS = {
  set: ({ value }) => (owner, name) => {
    owner[name] = value;
    return owner;
  },
  remove: () => (owner, name) => {
    if (isObject(owner)) delete owner[name]; // removing by position would shift the others
    return owner;
  },
  rename: ({ to }) => (owner, name) => {
    if (!isObject(owner) || !Object.hasOwn(owner, name)) return owner;
    const others = Object.entries(owner).filter(([key]) => key !== to);
    return Object.fromEntries(others.map(([key, value]) => [key === name ? to : key, value]));
  },
};

/** What a bulk edit makes of one value; the dialogs use it for their preview. */
export const applyBulkEdit = (change, value) => editOwners(value, parsePath(change.path), BULK_EDITS[change.action](change));

// -------------------------------------------------------------- the overlay

/** The changes of one container, ready to be applied to its records. */
class Overlay {
  constructor(changes, savedCount) {
    this.changes = new Set(changes);
    this.byId = new Map();
    this.bulk = [];
    this.inserted = [];
    changes.forEach((change, order) => {
      const entry = { change, order, saved: order < savedCount };
      if (change.type === 'bulk') {
        this.bulk.push({ ...entry, test: compile(change.where).test });
        return;
      }
      if (change.type === 'insert') this.inserted.push(change.id);
      if (!this.byId.has(change.id)) this.byId.set(change.id, []);
      this.byId.get(change.id).push(entry);
    });
    this.inserted.sort((a, b) => a - b);
    const deletes = (change) => change.type === 'delete' || change.action === 'delete';
    /** False when no record can be hidden, which lets the view skip a check. */
    this.canHide = changes.slice(0, savedCount).some(deletes);
    /** True when records are marked deleted: listed, but not counted. */
    this.marksDeleted = changes.slice(savedCount).some(deletes);
  }

  /**
   * Whether a change that `other` does not have applies to this record. A bulk
   * change applies when it matches the record as the changes before it left it.
   */
  touches(id, base, other) {
    const isOwn = ({ change }) => !other.changes.has(change);
    if (this.byId.get(id)?.some(isOwn)) return true;
    if (!this.bulk.some(isOwn)) return false;
    let rec = base;
    for (const entry of this.#entriesFor(id)) {
      if (entry.test && isOwn(entry) && bulkApplies(entry, rec, id)) return true;
      rec = applyEntry(entry, rec, id);
    }
    return false;
  }

  /** The changes that may apply to a record, in the order they were made. */
  #entriesFor(id) {
    const own = this.byId.get(id);
    return own ? [...own, ...this.bulk].sort((a, b) => a.order - b.order) : this.bulk;
  }

  /** The record as edited; `base` itself when nothing applies to it. */
  resolve(id, base) {
    if (!this.byId.has(id) && !this.bulk.length) return base;
    return this.#entriesFor(id).reduce((rec, entry) => applyEntry(entry, rec, id), base);
  }
}

const isGone = (rec) => !rec || rec.state === 'deleted' || rec.hidden;

/** Bulk changes skip records that are marked deleted. */
const bulkApplies = (entry, rec, id) => !isGone(rec) && entry.test(rec.value, new Meta(rec, id));

function applyEntry(entry, rec, id) {
  const { change, saved } = entry;
  if (change.type === 'insert') return withState(new Rec(change.value), saved ? null : 'added', [[]]);
  if (isGone(rec)) return rec;
  if (change.type === 'delete') return markDeleted(rec, saved);
  if (change.type === 'set') return replaceValue(rec, setAt(rec.value, change.path, change.value), change.path, saved);
  if (!bulkApplies(entry, rec, id)) return rec;
  return change.action === 'delete' ? markDeleted(rec, saved) : applyBulk(change, rec, saved);
}

function applyBulk(change, rec, saved) {
  if (!rec.valid) return rec;
  const value = applyBulkEdit(change, rec.value);
  if (deepEqual(value, rec.value)) return rec;
  const path = parsePath(change.path);
  if (change.action !== 'set') path.pop(); // the member itself is gone: mark its owner
  if (change.action === 'rename') path.push(change.to);
  const each = path.indexOf(EACH);
  return replaceValue(rec, value, each < 0 ? path : path.slice(0, each), saved);
}

function replaceValue(rec, value, path, saved) {
  const next = new Rec(value, { key: rec.key });
  if (saved) return withState(next, rec.state, rec.changedPaths);
  return withState(next, rec.state ?? 'modified', [...(rec.changedPaths ?? []), path]);
}

function markDeleted(rec, saved) {
  const next = new Rec(rec.value, { key: rec.key, valid: rec.valid, text: rec.text });
  next.hidden = saved;
  return withState(next, saved ? null : 'deleted', rec.changedPaths);
}

function withState(rec, state, changedPaths) {
  rec.state = state;
  rec.changedPaths = state ? changedPaths : null;
  return rec;
}

// ------------------------------------------------------------------ the log

export class ChangeLog {
  /** @param data  what toJSON returned, to rebuild the log in the worker */
  constructor(data = {}) {
    this.pending = data.pending ?? [];
    this.saved = data.saved ?? [];
    this.undoStack = [];
    this.redoStack = [];
    this.overlays = new Map();
  }

  toJSON() {
    return { pending: this.pending, saved: this.saved };
  }

  /** The overlay of one container, rebuilt after every change. */
  overlay(scope) {
    if (!this.overlays.has(scope)) {
      const inScope = (change) => change.scope === scope;
      const saved = this.saved.filter(inScope);
      this.overlays.set(scope, new Overlay([...saved, ...this.pending.filter(inScope)], saved.length));
    }
    return this.overlays.get(scope);
  }

  // Undo keeps snapshots of the short pending list, so that undoing a revert
  // or a "Discard all" needs no special case.
  #commit(pending) {
    this.undoStack.push(this.pending);
    this.redoStack = [];
    this.#show(pending);
  }

  #show(pending) {
    this.pending = pending;
    this.overlays.clear();
  }

  add(change) {
    this.#commit([...this.pending, change]);
  }

  /** Drops one change; reverting an insert also drops later edits to that record. */
  revert(change) {
    const goes = (other) => other === change || (change.type === 'insert' && other.id === change.id && other.scope === change.scope);
    this.#commit(this.pending.filter((other) => !goes(other)));
  }

  discardAll() {
    if (this.pending.length) this.#commit([]);
  }

  undo() {
    if (!this.undoStack.length) return false;
    this.redoStack.push(this.pending);
    this.#show(this.undoStack.pop());
    return true;
  }

  redo() {
    if (!this.redoStack.length) return false;
    this.undoStack.push(this.pending);
    this.#show(this.redoStack.pop());
    return true;
  }

  markSaved() {
    this.saved = [...this.saved, ...this.pending];
    this.undoStack = [];
    this.redoStack = [];
    this.#show([]);
  }

  /** Id for a record inserted below `id`: halfway to whatever follows it. */
  slotAfter(scope, id) {
    const following = this.overlay(scope).inserted.find((other) => other > id) ?? Infinity;
    return (id + Math.min(following, Math.floor(id) + 1)) / 2;
  }
}

// -------------------------------------------------------------- description

const BULK_TITLES = {
  delete: () => ['Delete', ''],
  set: ({ path, value }) => [`Set ${path} to ${JSON.stringify(value)}`, ' in'],
  remove: ({ path }) => [`Remove ${path}`, ' from'],
  rename: ({ path, to }) => [`Rename ${path} to ${to}`, ' in'],
};

/** How the Changes drawer words a change: { title, where?, before?, after? }. */
export function describeChange(change) {
  if (change.type === 'bulk') {
    const [what, link] = BULK_TITLES[change.action](change);
    const count = `${change.approximate ? '≈' : ''}${formatCount(change.count)} ${change.count === 1 ? 'record' : 'records'}`;
    return { title: `${what}${link} ${count} where`, where: change.where };
  }
  const line = formatCount(Math.floor(change.id) + 1);
  const record = Number.isInteger(change.id) ? `Record ${line}` : `New record after ${line}`;
  if (change.type === 'delete') return { title: `${record} · deleted` };
  if (change.type === 'insert') return { title: record, after: JSON.stringify(change.value) };
  const place = change.path.length ? formatPath(change.path) : 'whole record';
  return { title: `${record} · ${place}`, before: change.before, after: JSON.stringify(change.value) };
}
