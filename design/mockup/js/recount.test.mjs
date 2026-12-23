// Tests that adjusting a count gives what counting again would.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ChangeLog } from './changes.js';
import { datasetById } from './data.js';
import { OpenFile } from './files.js';
import { makePredicate } from './predicate.js';
import { Rec } from './record.js';
import { adjustCount, touchedRecords } from './recount.js';
import { RecordView } from './view.js';

const TOTAL = 1000;
const base = { count: TOTAL, get: (i) => new Rec({ n: i, level: i % 10 ? 'info' : 'debug' }) };
const FILTER = { mode: 'filter', text: 'level == "debug"' };
const SCHEMA = { mode: 'schema', schema: { properties: { n: { type: 'number' } } }, show: 'violations', kind: null };
const viewOf = (log, spec) => new RecordView(base, log.overlay(''), makePredicate(spec));
const set = (id, path, value) => ({ type: 'set', scope: '', id, path, value, before: '' });

/** A count the way worker.js makes it, up to `visited`. */
function countAll(view, visited = TOTAL, target = TOTAL) {
  const count = { matched: 0, visited, target, ticks: new Array(10).fill(0), kinds: {} };
  const ids = [...view.inserted.filter((id) => id < target), ...Array.from({ length: visited }, (_, i) => i)];
  for (const id of ids) {
    const found = view.inspect(id);
    for (const kind of found?.kinds ?? []) count.kinds[kind] = (count.kinds[kind] ?? 0) + 1;
    if (!found?.pass) continue;
    count.matched++;
    count.ticks[Math.floor((id / view.total) * 10)]++;
  }
  return count;
}

for (const [name, spec] of [['filter', FILTER], ['schema', SCHEMA]]) {
  for (const [visited, target] of [[TOTAL, TOTAL], [500, TOTAL], [600, 600]]) {
    test(`${name}: adjusted equals recounted, ${visited} of ${target} visited`, () => {
      const log = new ChangeLog();
      log.add(set(20, ['level'], 'info')); // already there when the count starts
      const basis = viewOf(log, spec);
      const raw = countAll(basis, visited, target);
      const touched = new Set();
      const step = (change) => {
        const before = log.pending;
        change();
        for (const id of touchedRecords(before, log.pending, '')) touched.add(id);
        const view = viewOf(log, spec);
        assert.deepEqual(adjustCount(raw, basis, view, touched), countAll(view, visited, target));
      };
      step(() => log.add(set(3, ['level'], 'debug')));
      step(() => log.add(set(3, ['n'], 'x')));
      step(() => log.add(set(700, ['level'], 'debug')));
      step(() => log.add({ type: 'insert', scope: '', id: 5.5, value: { n: 'x', level: 'debug' } }));
      step(() => log.add({ type: 'insert', scope: '', id: 999.5, value: { n: 'x', level: 'debug' } }));
      step(() => log.add({ type: 'delete', scope: '', id: 10 }));
      step(() => log.undo());
      step(() => log.redo());
      step(() => log.revert(log.pending[0]));
      step(() => log.discardAll());
      step(() => log.undo());
      step(() => log.markSaved()); // the deleted record is gone from here on
    });
  }
}

test('a bulk change asks for a new count, other containers are left alone', () => {
  const bulk = { type: 'bulk', scope: '', action: 'delete', where: 'n > 1' };
  const one = set(1, ['n'], 2);
  assert.equal(touchedRecords([one], [one, bulk], ''), null);
  assert.equal(touchedRecords([one, bulk], [one], ''), null);
  assert.deepEqual(touchedRecords([bulk], [bulk, one], ''), [1]);
  assert.deepEqual(touchedRecords([], [one, bulk], 'orders'), []);
});

test('nothing changes before the first report', () => {
  const raw = { matched: 0, visited: 0, target: 10, ticks: null, kinds: {} };
  assert.equal(adjustCount(raw, null, null, new Set([1])), raw);
});

test('a place keeps its count through an edit and drops it on a bulk change', () => {
  const file = new OpenFile(datasetById('events'));
  const { place } = file;
  place.applied = { text: 'level == "purple"', terms: [] };
  place.rebuild();
  place.beginCount({ matched: 0, visited: 0, target: 1000, ticks: null, kinds: {} });
  const edit = (change) => {
    const before = file.changes.pending;
    file.changes.add({ scope: '', ...change });
    place.noteChanges(before, file.changes.pending);
    place.rebuild();
    place.refreshCount();
  };
  edit({ type: 'set', id: 0, path: [], value: { level: 'purple' } });
  place.takeCount({ matched: 0, visited: 1000, target: 1000, ticks: [0, 0], kinds: {}, done: true });
  assert.equal(place.count.matched, 1);
  edit({ type: 'bulk', action: 'delete', where: 'level == "info"' });
  assert.equal(place.count, null);
});
