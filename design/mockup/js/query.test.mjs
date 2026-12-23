// Tests of the Conditions language: evaluation, error messages, completion.
import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { DATASETS } from './data.js';
import { profileContainer } from './profile.js';
import { complete, compile, formatPath, parsePath, tokenize } from './query.js';
import { Meta, Rec } from './record.js';

const EVENT = {
  ts: '2026-12-15T08:30:00.000Z', level: 'error', service: 'api', status: 503, latency_ms: 812, bytes: 1873,
  user: { id: '7c9e6679-7425-40de-944b-e07fc1f90ae7', email: 'mai.tran@example.com', plan: null },
  tags: ['checkout', 'mobile'], items: [{ sku: 'A', qty: 1, price: 20 }, { sku: 'B', qty: 3, price: 149.5 }],
  msg: 'request timed out: connection reset by peer', count: 0, ok: true, off: false, 'user-agent': 'curl',
  created_at: '2026-01-02T00:00:00Z', shipped_at: '2026-01-01T00:00:00Z', day: '2026-12-15',
  empty: { text: '', list: [], object: {} }, twins: [1, 1], ip: '10.0.0.7', url: 'https://example.com/a', json: '{"a":1}', digits: '42', decimal: '4.2',
  padding: 'x'.repeat(400), // makes the record larger than 900 bytes
};

function run(text, rec = new Rec(EVENT), id = 0) {
  const query = compile(text);
  assert.ok(query.ok, `${text}: ${query.error?.message}`);
  return query.test(rec.value, new Meta(rec, id));
}

const PASS = [
  // the examples of the brief
  'level == "error"', 'level == "error" and latency_ms > 500', '.level == "error"', 'user.email endswith "@example.com"',
  'status in [500, 502, 503] and missing(trace_id)', 'msg matches /time(d)? ?out/i', 'any(items, price > 100 and qty >= 2)',
  'items[*].price > 100', 'ts >= 2026-12-15 and ts < 2026-12-16', '"connection reset"', 'user.plan == null', '$bytes > 900',
  '(level == "warn" or level == "error") and service != "auth"',
  // comparison
  'level = "error"', 'status != 200', 'nothing != 1', 'latency_ms >= 812', 'latency_ms <= 812', 'latency_ms < 813',
  'level > "a"', 'shipped_at < created_at', 'items[0].sku == "A"', 'day == 2026-12-15',
  'ts > 2026-12-15T08:00:00Z', 'ts < 2026-12-15T10:00:00+01:00',
  // sets and text
  'service in ["api", "auth"]', 'service not in ["auth"]', 'nothing not in [1]', 'user.plan in [null]', 'tags contains "mobile"',
  'msg contains "timed"', 'msg icontains "TIMED"', 'msg startswith "request"', "service == 'api'", '/reset by/', '/RESET/i',
  // types and formats
  'level is string', 'status is number', 'status is integer', 'ok is boolean', 'user.plan is null', 'tags is array', 'user is object',
  'user.email is email', 'user.id is uuid', 'ts is date-time', 'day is date', 'ip is ipv4', 'url is url', 'json is json', 'digits is int',
  'decimal is numeric', 'empty.text is empty', 'empty.list is empty', 'empty.object is empty', 'tags is unique', 'twins is not unique',
  'nothing is not string', 'status is not string',
  // functions
  'exists(user.id)', 'exists(user.plan)', 'missing(user.name)', 'len(tags) == 2', 'len(level) == 5', 'len(user) == 3', 'type(tags) == "array"',
  'type(nothing) == "missing"', 'lower("ABC") == "abc"', 'upper(level) == "ERROR"', 'all(items, price > 10)', 'count(items, qty > 1) == 1',
  'any(tags, . == "mobile")', 'any(tags, "mob")', 'missing(items[*].colour)',
  // logic, truthiness, paths
  'ok', 'not off', '!nothing', 'count == 0', 'count', 'ok && !off', 'off || ok', 'LEVEL == 1 OR level == "error"', 'NOT off AND ok',
  'not off and ok', 'off and off or ok', '."user-agent" == "curl"', 'items[-1].sku == "B"', 'items[].qty == 3', '$line == 1', '$valid == true', '$raw contains "peer"',
];
const FAIL = [
  'latency_ms is string', 'not (user.email is email)', 'len(tags) == 0', '$valid == false', 'status == "503"', 'level > 5', 'status > "1"',
  'nothing > 1', 'nothing == null', 'nothing is string', 'missing(user.plan)', 'user.plan', 'off', 'nothing', 'service in []',
  'msg contains 5', 'tags contains "mob"', 'status matches /5/', '"Connection Reset"', 'any(level, . == "e")', 'all(items, price > 100)',
  'day == 2026-12-16', 'level == 2026-12-15', 'user.email.name == 1', 'items[7].sku == "A"', 'decimal is int', 'len(nothing) > 0',
];

describe('evaluation', () => {
  for (const text of PASS) test(`passes: ${text}`, () => assert.equal(run(text), true));
  for (const text of FAIL) test(`fails: ${text}`, () => assert.equal(run(text), false));

  test('a broken line has no fields, only $ fields and text', () => {
    const broken = new Rec(undefined, { valid: false, text: '{"level":"err' });
    assert.equal(run('$valid == false', broken), true);
    assert.equal(run('"err"', broken), true);
    assert.equal(run('$bytes == 13', broken), true);
    assert.equal(run('$line == 8', broken, 7), true);
    assert.equal(run('/LEV/i and $raw contains "err"', broken), true);
    assert.equal(run('not "nothing like it"', broken), true);
  });

  describe('field tests on a broken line are unknown', () => {
    const broken = new Rec(undefined, { valid: false, text: '{"level":"err' });
    const matches = [
      '$valid == false or level == "error"', 'level == "error" or $valid == false', 'not (level == "error" and $valid == true)',
      'not $valid', '($valid == false) and not ($valid == true or $line == 5)',
    ];
    const doesNotMatch = [
      'missing(level)', 'exists(level)', 'not exists(level)', 'level != "error"', 'level == "error"', 'not (level == "error")', 'not not level',
      'level', 'not level', 'level is not string', 'level not in ["error"]', 'len(tags) == 0', 'type(level) == "missing"', 'not any(tags, "x")',
      '$valid == false and level != "error"', 'not ($valid == false or level == "a")', 'not ($valid == false and level == "a")',
      'level == "a" or not (level == "a")', '$line == level', '. is not object',
    ];
    for (const text of matches) test(`matches: ${text}`, () => assert.equal(run(text, broken), true));
    for (const text of doesNotMatch) test(`does not match: ${text}`, () => assert.equal(run(text, broken), false));
  });

  test('collects the text to mark', () => {
    assert.deepEqual(compile('"a" and msg icontains "b" and x matches /c/').textTerms, [
      { text: 'a', ignoreCase: false }, { text: 'b', ignoreCase: true }, { regex: /c/ },
    ]);
  });
});

describe('errors', () => {
  const cases = [
    ['latency_ms >', 'Expected a value after ">"', 12], ['lenght(tags) > 1', 'Unknown function "lenght". Did you mean "len"?', 0],
    ['level == "error', 'Missing closing quote', 9], ['(a == 1', 'Missing ")"', 7], ['a == 1)', 'This ")" has no matching "("', 6],
    ['msg contain "x"', 'Unknown operator "contain". Did you mean "contains"?', 4], ['a is strng', 'Unknown type "strng". Did you mean "string"?', 5],
    ['a == 1 b == 2', 'Expected "and" or "or" before "b"', 7], ['a in 5', 'Expected a list such as ["a", "b"] after "in"', 5],
    ['a matches "x"', '"matches" needs a pattern such as /time ?out/i', 10], ['a matches /x', 'Missing closing "/"', 10],
    ['ts > 2026-13-40', '"2026-13-40" is not a real date', 5], ['a # 1', 'Unexpected "#"', 2], ['$size > 1', 'Unknown field "$size". Use $line, $bytes, $valid, $raw', 0],
    ['len(a, b)', '"len" is written len(value)', 0], ['exists("a")', '"exists" needs a field name', 0], ['a and', 'Expected a value after "and"', 5],
    ['', 'Expected a field or a value', 0], ['a in [1, ]', 'Expected a value in the list', 9],
  ];
  for (const [text, message, start] of cases) {
    test(text || '(empty)', () => {
      const { ok, error } = compile(text);
      assert.equal(ok, false);
      assert.equal(error.message, message);
      assert.equal(error.start, start);
      assert.ok(error.end >= error.start && error.end <= text.length);
    });
  }
});

describe('tokens and paths', () => {
  test('classifies tokens by their place', () => {
    assert.deepEqual(tokenize('type == "a" and type(x) is string').map((token) => token.type),
      ['field', 'op', 'string', 'keyword', 'func', 'punct', 'field', 'punct', 'keyword', 'kind']);
    assert.equal(tokenize('a == "open').at(-1).type, 'error');
  });
  test('paths survive a round trip', () => {
    for (const path of ['user.email', 'items[].price', 'a[2].b', '."user-agent".x', '.in']) assert.equal(formatPath(parsePath(path)), path);
    assert.throws(() => parsePath('a =='));
    assert.throws(() => parsePath('"text"'));
  });
});

describe('completion', () => {
  const profile = profileContainer({ count: 4000, get: DATASETS[0].root.get });
  const at = (text, cursor = text.length) => complete(text, cursor, profile);
  const labels = (text) => at(text).items.map((item) => item.label);

  test('fields at the start and after and / ( / ,', () => {
    assert.equal(at('').items[0].kind, 'field');
    assert.deepEqual(labels('em'), ['user.email']);
    assert.deepEqual(at('level == "x" and em'), { from: 17, to: 19, items: at('em').items });
    assert.match(at('em').items[0].detail, /^str · /);
    assert.ok(labels('(lev').includes('level'));
    assert.equal(at('missing(tr').items[0].insert, 'trace_id');
    assert.ok(labels('mis').includes('missing(path)'));
    assert.ok(labels('$b').includes('$bytes'));
  });
  test('paths inside any() are relative to the element', () => {
    assert.deepEqual(labels('any(items, pr'), ['price']);
    assert.ok(labels('any(items, price ').includes('>'));
  });
  test('operators that fit the type', () => {
    assert.ok(labels('latency_ms ').includes('>'));
    assert.ok(labels('level ').includes('startswith'));
    assert.ok(!labels('level ').includes('>'));
    assert.deepEqual(labels('tags '), ['==', '!=', 'contains', 'is', '== null']);
    assert.deepEqual(labels('msg sta'), ['startswith']);
    assert.equal(at('level').items[0].insert, ' == ');
  });
  test('values from the data, quoted, and kinds after is', () => {
    const [first] = at('level == ').items;
    assert.equal(first.label, '"info"');
    assert.match(first.detail, /^≈9\d/);
    assert.deepEqual(at('level == "err'), { from: 9, to: 13, items: [{ label: '"error"', insert: '"error"', kind: 'value', detail: at('level == "err').items[0].detail }] });
    assert.deepEqual(at('level == err').items[0].insert, '"error"');
    assert.deepEqual(at('level in ["warn", "err').items.map((item) => item.insert), ['"error"']);
    assert.equal(at('level in ').items[0].insert, '["info"]');
    assert.deepEqual(at('bytes > ').items.map((item) => item.detail), ['minimum', 'median', 'p95', 'maximum']);
    assert.ok(labels('user.id is u').includes('uuid'));
  });
  test('stays quiet after a finished condition', () => {
    assert.deepEqual(labels('level == "error"'), []);
    assert.deepEqual(labels('missing(trace_id)'), []);
    assert.deepEqual(labels('level == "error" a'), ['and']);
  });
});
