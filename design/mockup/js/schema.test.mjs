// Tests of schema inference and of the validator subset.
import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { DATASETS } from './data.js';
import { profileContainer } from './profile.js';
import { makePredicate } from './predicate.js';
import { Rec } from './record.js';
import { infer, recordErrors, validate, violationKind } from './schema.js';

const listOf = (values) => ({ count: values.length, get: (i) => new Rec(values[i]) });
const inferFrom = (values) => infer(profileContainer(listOf(values)));
const repeat = (count, make) => Array.from({ length: count }, (_, i) => make(i));

describe('infer', () => {
  test('types, required, nested objects and arrays', () => {
    const schema = inferFrom(repeat(200, (i) => ({ id: i, name: `n${i}`, at: { x: i / 2 }, list: [{ sku: `s${i}` }], note: i % 2 ? 'a' : null })));
    assert.equal(schema.type, 'object');
    assert.equal(schema.properties.id.type, 'integer');
    assert.equal(schema.properties.at.properties.x.type, 'number');
    assert.equal(schema.properties.list.items.properties.sku.type, 'string');
    assert.deepEqual(schema.properties.note.type.toSorted(), ['null', 'string']);
    assert.deepEqual(schema.required, ['id', 'name', 'at', 'list', 'note']);
  });
  test('a rare type is an outlier, not a rule', () => {
    const schema = inferFrom(repeat(1000, (i) => ({ n: i % 200 === 0 ? 'x' : i })));
    assert.equal(schema.properties.n.type, 'integer');
  });
  test('enum for few values, format when nearly all match, required from 99%', () => {
    const schema = inferFrom(repeat(300, (i) => ({ kind: ['a', 'b'][i % 2], mail: `u${i}@example.com`, on: true, ...(i % 10 ? { rare: i } : {}) })));
    assert.deepEqual(schema.properties.kind.enum.toSorted(), ['a', 'b']);
    assert.equal(schema.properties.mail.format, 'email');
    assert.equal(schema.properties.on.enum, undefined);
    assert.ok(!schema.required.includes('rare'));
  });
  test('the sample events violate their own schema only where they are odd', () => {
    const { root } = DATASETS[0];
    const schema = infer(profileContainer(root));
    const kinds = {};
    for (let i = 0; i < 50_000; i++) for (const error of recordErrors(schema, root.get(i))) kinds[violationKind(error)] = (kinds[violationKind(error)] ?? 0) + 1;
    assert.deepEqual(Object.keys(kinds).toSorted(), ['latency_ms · type', 'not valid JSON', 'user.email · format']);
    assert.ok(kinds['user.email · format'] > 100 && kinds['user.email · format'] < 300);
  });
});

describe('validate', () => {
  const messages = (schema, value) => validate(schema, value).map((error) => `${error.path}: ${error.message}`);

  test('reports type, required, enum, const and format', () => {
    const schema = {
      type: 'object', required: ['id', 'user'],
      properties: { id: { type: 'integer' }, level: { enum: ['a', 'b'] }, v: { const: 3 }, user: { type: 'object', required: ['email'], properties: { email: { format: 'email' } } } },
    };
    assert.deepEqual(messages(schema, { id: 1, level: 'a', v: 3, user: { email: 'a@b.co' } }), []);
    assert.deepEqual(messages(schema, { id: '1', level: 'c', v: 4, user: { email: 'bob@' } }), [
      'id: expected integer, got string', 'level: not one of "a", "b"', 'v: expected 3', 'user.email: not a valid email',
    ]);
    assert.deepEqual(messages(schema, { id: 1, user: {} }), ['user.email: missing "email"']);
    assert.deepEqual(validate(schema, { id: 1, user: {} })[0].at, ['user']);
  });
  test('reports limits and patterns', () => {
    assert.deepEqual(messages({ minimum: 0, maximum: 5 }, -1), ['.: less than 0']);
    assert.deepEqual(messages({ minimum: 0, maximum: 5 }, 6), ['.: more than 5']);
    assert.deepEqual(messages({ minLength: 2, maxLength: 3 }, 'a'), ['.: shorter than 2 characters']);
    assert.deepEqual(messages({ minLength: 2, maxLength: 3 }, 'abcd'), ['.: longer than 3 characters']);
    assert.deepEqual(messages({ pattern: '^a' }, 'b'), ['.: does not match ^a']);
  });
  test('names array elements exactly, and groups them without the position', () => {
    const [error] = validate({ items: { properties: { price: { type: 'number' } } } }, [{ price: 1 }, { price: 'x' }]);
    assert.equal(error.path, '[1].price');
    assert.equal(error.field, '[].price');
    assert.equal(violationKind(error), '[].price · type');
  });
  test('ignores what it does not know, and odd schemas', () => {
    assert.deepEqual(validate({ oneOf: [], type: ['string', 'null'] }, null), []);
    assert.deepEqual(validate(true, 5), []);
    assert.deepEqual(validate({ format: 'date-time' }, 5), []);
  });
});

test('the schema predicate shows violations, matches, or one kind', () => {
  const schema = { properties: { n: { type: 'number' }, s: { type: 'string' } } };
  const pass = (spec, value, extra) => makePredicate({ mode: 'schema', schema, show: 'violations', kind: null, ...spec }).inspect(new Rec(value, extra), 0).pass;
  assert.equal(pass({}, { n: 'x' }), true);
  assert.equal(pass({ show: 'matches' }, { n: 'x' }), false);
  assert.equal(pass({ kind: 's · type' }, { n: 'x' }), false);
  assert.equal(pass({ kind: 'not valid JSON' }, undefined, { valid: false, text: '{' }), true);
});
