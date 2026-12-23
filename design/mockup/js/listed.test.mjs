// Tests of what stays listed after an edit although it no longer counts:
// changed records that stopped matching, and records marked deleted.
import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { ChangeLog } from './changes.js';
import { datasetById } from './data.js';
import { OpenFile } from './files.js';
import { makePredicate } from './predicate.js';
import { Rec } from './record.js';
import { adjustCount } from './recount.js';
import { RecordView } from './view.js';

const base = { count: 2000, get: (i) => new Rec({ n: i, level: i % 10 ? 'info' : 'debug' }) };
const DEBUG = { mode: 'filter', text: 'level == "debug"' };
const SCHEMA = { mode: 'schema', schema: { properties: { n: { type: 'string' } } }, show: 'violations', kind: null };
const set = (id, path, value) => ({ type: 'set', scope: '', id, path, value, before: '' });
const remove = (id) => ({ type: 'delete', scope: '', id });
const bulk = (action, where, more = {}) => ({ type: 'bulk', scope: '', action, where, count: 1, ...more });

/** A log, and a view of it with the filter applied before the given changes. */
function setup(spec = DEBUG, earlier = []) {
  const log = new ChangeLog();
  for (const change of earlier) log.add(change);
  const settled = log.overlay('');
  return { log, view: () => new RecordView(base, log.overlay(''), makePredicate(spec), settled) };
}

function listed(view, count) {
  const out = [];
  let found = view.seek(0, 1, Infinity);
  while (!found.wait && out.length < count) {
    out.push(found.id);
    found = view.next(found.id, 1, Infinity);
  }
  return out;
}
const counted = (view) => Array.from({ length: base.count }, (_, id) => id).filter((id) => view.inspect(id)?.pass).length;

describe('a changed record stays listed', () => {
  test('after a single edit, until undo or a newly applied filter', () => {
    const { log, view } = setup();
    log.add(set(10, ['level'], 'warn'));
    assert.deepEqual(listed(view(), 3), [0, 10, 20]);
    assert.equal(view().isStray(10), true);
    assert.equal(view().isStray(20), false);
    assert.equal(view().isStray(11), false);
    assert.equal(counted(view()), 199);
    const applied = new RecordView(base, log.overlay(''), makePredicate(DEBUG), log.overlay(''));
    assert.deepEqual(listed(applied, 3), [0, 20, 30]);
    log.undo();
    assert.equal(view().isStray(10), false);
    assert.equal(view().mayListMore, false);
    assert.equal(counted(view()), 200);
  });
  test('after a raw edit and an insert', () => {
    const { log, view } = setup();
    log.add(set(10, [], { other: true }));
    log.add({ type: 'insert', scope: '', id: 10.5, value: {} });
    assert.deepEqual(listed(view(), 4), [0, 10, 10.5, 20]);
    assert.equal(view().isStray(10.5), true);
  });
  test('but not for a change from before the filter was applied', () => {
    const { log, view } = setup(DEBUG, [set(10, ['level'], 'warn')]);
    log.add(set(30, ['level'], 'warn'));
    assert.deepEqual(listed(view(), 3), [0, 20, 30]);
  });
  test('also when undo takes back a change from before the filter', () => {
    const { log, view } = setup(DEBUG, [set(11, ['level'], 'debug')]);
    log.undo();
    assert.deepEqual(listed(view(), 3), [0, 10, 11]);
    assert.equal(view().isStray(11), true);
  });
  test('after a bulk change, judged by the record before that change', () => {
    const { log, view } = setup();
    log.add(set(10, ['level'], 'warn'));
    log.add(bulk('set', 'level == "debug"', { path: 'level', value: 'trace' }));
    assert.deepEqual(listed(view(), 4), [0, 10, 20, 30]);
    assert.equal(view().record(10).value.level, 'warn');
    assert.equal(view().isStray(20), true);
    assert.equal(view().isVisible(21), false);
    assert.equal(counted(view()), 0);
    assert.equal(view().mayListMore, true);
  });
  test('in schema check mode', () => {
    const { log, view } = setup(SCHEMA);
    log.add(set(3, ['n'], 'text'));
    assert.equal(view().isStray(3), true);
    assert.deepEqual(listed(view(), 5), [0, 1, 2, 3, 4]);
    assert.equal(view().inspect(3).pass, false);
  });
});

describe('a record marked deleted', () => {
  test('is listed but not counted, until it is saved', () => {
    const { log, view } = setup();
    log.add(remove(10));
    assert.deepEqual(listed(view(), 3), [0, 10, 20]);
    assert.equal(view().isStray(10), false);
    assert.equal(view().inspect(10), null);
    assert.equal(counted(view()), 199);
    log.markSaved();
    assert.deepEqual(listed(view(), 3), [0, 20, 30]);
  });
  test('is taken out of the count, its ticks and kinds, and put back by a restore', () => {
    for (const [spec, kinds] of [[DEBUG, {}], [SCHEMA, { 'n · type': 2000 }]]) {
      const { log, view } = setup(spec);
      const basis = view();
      const matched = counted(basis);
      const raw = { matched, visited: 2000, target: 2000, ticks: [matched / 2, matched / 2], kinds };
      log.add(remove(10));
      const after = adjustCount(raw, basis, view(), new Set([10]));
      assert.equal(after.matched, matched - 1);
      assert.deepEqual(after.ticks, [matched / 2 - 1, matched / 2]);
      if (spec === SCHEMA) assert.deepEqual(after.kinds, { 'n · type': 1999 });
      log.revert(log.pending[0]);
      assert.deepEqual(adjustCount(raw, basis, view(), new Set([10])), raw);
    }
  });
  test('is skipped by bulk changes', () => {
    const { log, view } = setup();
    log.add(remove(10));
    log.add(bulk('set', 'level == "debug"', { path: 'level', value: 'trace' }));
    assert.equal(view().record(10).value.level, 'debug');
    assert.equal(view().record(10).state, 'deleted');
    assert.equal(view().record(20).value.level, 'trace');
  });
});

test('a place lets changed records go when it settles', () => {
  const file = new OpenFile(datasetById('events'));
  const { place } = file;
  place.applied = { text: '$line == 1', terms: [] };
  place.settle();
  file.changes.add(set(0, [], {}));
  place.applied = { text: 'level == "purple"', terms: [] };
  place.rebuild();
  assert.equal(place.view.isVisible(0), true);
  place.settle();
  place.rebuild();
  assert.equal(place.view.isVisible(0), false);
});

test('a place is empty once all records are counted and none can be listed', () => {
  const file = new OpenFile(datasetById('events'));
  const { place } = file;
  const { total } = place.view;
  const raw = { matched: 0, visited: total, target: total, ticks: [0, 0], kinds: {}, done: true };
  assert.equal(place.isEmpty, false);
  place.beginCount({ ...raw, visited: 10, done: false });
  assert.equal(place.isEmpty, false);
  place.takeCount(raw);
  assert.equal(place.isEmpty, true);
  place.takeCount({ ...raw, visited: total - 1 }); // stopped at the preview limit
  assert.equal(place.isEmpty, false);
  place.takeCount(raw);
  file.changes.add(remove(3));
  place.rebuild();
  assert.equal(place.isEmpty, false);
});

test('a search tells how many records it went over', () => {
  const view = new RecordView(base, null, makePredicate({ mode: 'filter', text: 'n == 1999' }));
  view.seek(0, 1, Infinity);
  assert.equal(view.passed, 1536);
});
