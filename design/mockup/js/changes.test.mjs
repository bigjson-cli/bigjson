// Tests of the pending-changes model and of the record view on top of it.
import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { applyBulkEdit, ChangeLog, describeChange } from './changes.js';
import { makePredicate } from './predicate.js';
import { Rec } from './record.js';
import { RecordView } from './view.js';

const base = { count: 2000, get: (i) => new Rec({ n: i, level: i % 10 ? 'info' : 'debug', user: { plan: 'free' }, items: [{ p: 1 }, { p: 2 }] }) };
const viewOf = (log, filter) => new RecordView(base, log.overlay(''), filter ? makePredicate({ mode: 'filter', text: filter }) : null);
const set = (id, path, value) => ({ type: 'set', scope: '', id, path, value, before: '' });
const bulk = (action, where, more = {}) => ({ type: 'bulk', scope: '', action, where, count: 1, ...more });

/** Ids of the visible records from `id` on. */
function ids(view, id, count, dir = 1) {
  const out = [];
  let found = view.seek(id, dir, Infinity);
  while (!found.wait && out.length < count) {
    out.push(found.id);
    found = view.next(found.id, dir, Infinity);
  }
  return out;
}

describe('single changes', () => {
  test('a value changes in place, and the sample data does not', () => {
    const log = new ChangeLog();
    log.add(set(3, ['user', 'plan'], 'pro'));
    const rec = viewOf(log).record(3);
    assert.equal(rec.value.user.plan, 'pro');
    assert.equal(rec.state, 'modified');
    assert.deepEqual(rec.changedPaths, [['user', 'plan']]);
    assert.equal(base.get(3).value.user.plan, 'free');
    assert.equal(viewOf(log).record(4).state, null);
  });
  test('delete keeps the record until it is saved', () => {
    const log = new ChangeLog();
    log.add({ type: 'delete', scope: '', id: 1 });
    assert.equal(viewOf(log).record(1).state, 'deleted');
    assert.deepEqual(ids(viewOf(log), 0, 3), [0, 1, 2]);
    log.markSaved();
    assert.deepEqual(ids(viewOf(log), 0, 3), [0, 2, 3]);
    assert.equal(log.pending.length, 0);
  });
  test('inserted records sit between their neighbours, in both directions', () => {
    const log = new ChangeLog();
    const first = log.slotAfter('', 5);
    log.add({ type: 'insert', scope: '', id: first, value: { n: 'new' } });
    const second = log.slotAfter('', 5);
    log.add({ type: 'insert', scope: '', id: second, value: { n: 'newer' } });
    assert.ok(5 < second && second < first && first < 6);
    assert.deepEqual(ids(viewOf(log), 5, 4), [5, second, first, 6]);
    assert.deepEqual(ids(viewOf(log), 6, 4, -1), [6, first, second, 5]);
    assert.deepEqual(ids(viewOf(log, 'n is string'), 0, 9), [second, first]);
    const last = log.slotAfter('', 1999);
    log.add({ type: 'insert', scope: '', id: last, value: {} });
    assert.deepEqual(ids(viewOf(log), 1999, 9), [1999, last]);
    log.add(set(first, ['n'], 'x'));
    assert.equal(viewOf(log).record(first).state, 'added');
    log.revert(log.pending[0]);
    assert.equal(viewOf(log).record(first), null);
    assert.equal(log.pending.length, 2);
  });
  test('changes stay in their own container', () => {
    const log = new ChangeLog();
    log.add({ ...set(3, ['n'], 0), scope: 'orders' });
    assert.equal(viewOf(log).record(3).state, null);
  });
});

describe('undo and redo', () => {
  test('step through adds, reverts and discards', () => {
    const log = new ChangeLog();
    log.add(set(0, ['n'], 'a'));
    log.add(set(0, ['n'], 'b'));
    const now = () => viewOf(log).record(0).value.n;
    assert.equal(now(), 'b');
    assert.ok(log.undo());
    assert.equal(now(), 'a');
    assert.ok(log.redo());
    assert.equal(now(), 'b');
    log.revert(log.pending[1]);
    assert.equal(now(), 'a');
    log.discardAll();
    assert.equal(now(), 0);
    log.undo();
    log.undo();
    assert.equal(now(), 'b');
    log.undo();
    log.undo();
    assert.equal(log.undo(), false);
    log.add(set(0, ['n'], 'c'));
    assert.equal(log.redo(), false);
  });
});

describe('bulk changes', () => {
  test('apply to matching records only, in order, and filters see the result', () => {
    const log = new ChangeLog();
    log.add(set(10, ['level'], 'info')); // no longer matches the bulk edit below
    log.add(bulk('set', 'level == "debug"', { path: 'level', value: 'trace' }));
    assert.deepEqual(ids(viewOf(log, 'level == "trace"'), 0, 3), [0, 20, 30]);
    assert.deepEqual(ids(viewOf(log, 'level == "debug"'), 0, 3), []);
    log.add(bulk('delete', 'level == "trace"'));
    assert.equal(viewOf(log).record(20).state, 'deleted');
    assert.equal(viewOf(log).record(10).state, 'modified');
    log.markSaved();
    assert.deepEqual(ids(viewOf(log), 18, 4), [18, 19, 21, 22]);
  });
  test('set, remove and rename', () => {
    const value = base.get(0).value;
    assert.equal(applyBulkEdit({ action: 'set', path: 'user.plan', value: null }, value).user.plan, null);
    assert.equal(applyBulkEdit({ action: 'set', path: 'user.extra', value: 1 }, value).user.extra, 1);
    assert.deepEqual(applyBulkEdit({ action: 'set', path: 'items[].p', value: 0 }, value).items, [{ p: 0 }, { p: 0 }]);
    assert.ok(!('level' in applyBulkEdit({ action: 'remove', path: 'level' }, value)));
    assert.deepEqual(Object.keys(applyBulkEdit({ action: 'rename', path: 'level', to: 'severity' }, value)), ['n', 'severity', 'user', 'items']);
    assert.equal(applyBulkEdit({ action: 'remove', path: 'nothing.here' }, value), value);
    assert.equal(value.user.plan, 'free');
  });
  test('survive the trip to the worker', () => {
    const log = new ChangeLog();
    log.add(bulk('remove', 'n < 5', { path: 'user' }));
    const copy = new ChangeLog(structuredClone(log.toJSON()));
    assert.ok(!('user' in viewOf(copy).record(4).value));
    assert.ok('user' in viewOf(copy).record(5).value);
  });
});

test('changes are described in plain words', () => {
  assert.deepEqual(describeChange({ ...set(1203, ['user', 'plan'], 'pro'), before: '"free"' }), { title: 'Record 1,204 · user.plan', before: '"free"', after: '"pro"' });
  assert.deepEqual(describeChange(bulk('delete', 'level == "debug"', { count: 31204 })), { title: 'Delete 31,204 records where', where: 'level == "debug"' });
  assert.equal(describeChange(bulk('set', 'a', { path: 'x', value: 1, count: 2, approximate: true })).title, 'Set x to 1 in ≈2 records where');
});

test('a sparse search reports pending, then its limit', () => {
  const huge = { count: 1e9, get: (i) => new Rec({ n: i }) };
  const view = new RecordView(huge, null, makePredicate({ mode: 'filter', text: 'n == 0.5' }));
  assert.deepEqual(view.seek(5e8, 1, 0), { wait: 'pending' });
  assert.deepEqual(view.seek(5e8, 1, Infinity), { wait: 'limit' });
  assert.deepEqual(view.seek(100, -1, Infinity), { wait: 'end' });
});
