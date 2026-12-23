// Tests for the line model, "Filter by this", rendering, and per-file state.
import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { conditionsFor } from './conditions.js';
import { datasetById } from './data.js';
import { OpenFile } from './files.js';
import { formatBytes, formatCount } from './format.js';
import { buildLines, findLine, FoldState } from './lines.js';
import { compile } from './query.js';
import { Meta } from './record.js';
import { makeMarker } from './render.js';

const rec = { valid: true, value: { a: 1, b: { c: [1, 2], d: {} }, e: 'x' } };
const kinds = (lines) => lines.map((line) => line.kind).join(' ');

describe('lines', () => {
  test('a closed record is one line, an open one follows the depth', () => {
    const folds = new FoldState();
    assert.equal(kinds(buildLines(0, rec, folds)), 'compact');
    folds.setAll(true, 1);
    assert.equal(kinds(buildLines(0, rec, folds)), 'open value folded value close');
    folds.setAll(true, Infinity);
    assert.equal(kinds(buildLines(0, rec, folds)), 'open value open open value value close value close value close');
  });

  test('a line folded away is found at its nearest visible owner', () => {
    const folds = new FoldState();
    folds.setAll(true, Infinity);
    const deep = buildLines(0, rec, folds).find((line) => line.path.length === 3);
    folds.setOpen(0, ['b'], false);
    const lines = buildLines(0, rec, folds);
    assert.deepEqual(lines[findLine(lines, deep)].path, ['b']);
  });

  test('broken and missing records have one line', () => {
    assert.equal(kinds(buildLines(0, { valid: false, text: '{' }, new FoldState())), 'raw');
    assert.equal(kinds(buildLines(0, null, new FoldState())), 'gone');
  });
});

test('"Filter by this" only offers conditions that compile, and the first matches', () => {
  const { root } = datasetById('events');
  for (let i = 0; i < 300; i++) {
    const record = root.get(i);
    const paths = record.valid ? [[], ...Object.keys(record.value).map((key) => [key]), ['user', 'email'], ['tags', 0]] : [[]];
    for (const path of paths) {
      if (path[0] === 'tags' && path.length > 1 && !record.value.tags?.length) continue;
      if (path[0] === 'user' && path.length > 1 && record.value.user?.email === undefined) continue;
      const conditions = conditionsFor(record, path);
      for (const text of conditions) assert.equal(compile(text).ok, true, text);
      assert.equal(compile(conditions[0]).test(record.value, new Meta(record, i)), true, `${conditions[0]} on record ${i}`);
    }
  }
});

test('text terms are marked and everything else is escaped', () => {
  const mark = makeMarker(compile('msg icontains "<b"').textTerms);
  assert.equal(mark('a <B> & c'), 'a <mark>&lt;B</mark>&gt; &amp; c');
});

test('a new record can be written while a filter hides it', () => {
  const file = new OpenFile(datasetById('events'));
  const { place } = file;
  place.applied = { text: 'level == "debug"', terms: [] };
  place.editor = { id: 2.5, text: '{}', isNew: true };
  place.rebuild();
  assert.equal(place.view.isVisible(2.5), true);
  assert.equal(place.lines(2.5)[0].kind, 'editor');
  place.editor = null;
  place.rebuild();
  assert.equal(place.view.isVisible(2.5), false);
});

test('counts and sizes are readable', () => {
  assert.equal(formatCount(1200000), '1,200,000');
  assert.match(formatBytes(1.2e9), /GB$/);
});
