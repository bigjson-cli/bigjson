// Tests of the sample data: deterministic, and as odd as it is meant to be.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { containerAt, DATASETS, datasetById } from './data.js';
import { FORMATS } from './formats.js';
import { profileContainer, suggest } from './profile.js';

const events = datasetById('events').root;

test('the same index always gives the same record', () => {
  for (const dataset of DATASETS) {
    const { root } = dataset;
    for (const i of [0, 1, Math.floor(root.count / 2), root.count - 1]) {
      const text = root.get(i).text;
      root.get((i * 7) % root.count); // another record in between must not matter
      assert.equal(root.get(i).text, text);
    }
  }
});

test('the counts are the advertised ones', () => {
  assert.deepEqual(DATASETS.map((dataset) => dataset.records), [1_000_000, 250_000, 48_210, 1_200_000_000]);
  assert.equal(containerAt(datasetById('orders'), 'orders').count, 250_000);
  assert.equal(datasetById('orders').root.isObject, true);
  assert.equal(events.isObject, false);
});

test('oddities of the first 200,000 events are within tolerance', () => {
  const total = 200_000;
  const seen = {};
  const add = (name, hit) => (seen[name] = (seen[name] ?? 0) + (hit ? 1 : 0));
  let lastTs = '';
  for (let i = 0; i < total; i++) {
    const { value, valid, text } = events.get(i);
    add('broken', !valid);
    if (!valid) {
      assert.throws(() => JSON.parse(text));
      continue;
    }
    assert.ok(value.ts > lastTs, `ts goes back at ${i}`);
    lastTs = value.ts;
    for (const level of ['info', 'warn', 'error', 'debug']) add(level, value.level === level);
    add('latency text', typeof value.latency_ms === 'string');
    add('no user.id', !('id' in value.user));
    add('bad email', !FORMATS.email(value.user.email));
    add('plan null', value.user.plan === null);
    add('no trace_id', !('trace_id' in value));
    add('items', Boolean(value.items));
    assert.equal(Boolean(value.items), value.path.startsWith('/v1/orders'));
    assert.equal(value.level === 'error', value.status >= 500);
    assert.equal(value.level === 'error', 'error' in value);
    assert.ok(value.tags.length <= 4 && new Set(value.tags).size === value.tags.length);
  }
  const expected = {
    info: 0.914, warn: 0.054, error: 0.031, debug: 0.001, broken: 0.0005, 'latency text': 0.003,
    'no user.id': 0.012, 'bad email': 0.004, 'plan null': 0.08, 'no trace_id': 0.17, items: 0.1,
  };
  for (const [name, share] of Object.entries(expected)) {
    const got = seen[name] / total;
    // Five standard errors, plus 5% for values shared by the records of one user.
    const tolerance = 5 * Math.sqrt((share * (1 - share)) / total) + 0.05 * share;
    assert.ok(Math.abs(got - share) <= tolerance, `${name}: expected about ${share}, got ${got}`);
  }
});

test('the profile finds what is odd, and suggests it', () => {
  const texts = suggest(profileContainer(events)).map((item) => item.text);
  for (const wanted of ['level == "error"', 'missing(trace_id)', 'latency_ms is string', 'not (user.email is email)', 'user.plan == null', 'len(tags) == 0', '$valid == false']) {
    assert.ok(texts.includes(wanted), wanted);
  }
  assert.ok(texts.some((text) => /^latency_ms > \d+$/.test(text)));
  assert.ok(texts.some((text) => /^\$bytes > \d+$/.test(text)));
});
