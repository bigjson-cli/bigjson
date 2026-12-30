// The forms of one filter syntax (design, section 2) in the demo server.
import { describe, expect, it } from 'vitest';
import { compile, type Tested } from '../src/demo/evaluate.ts';
import { QueryError } from '../src/demo/query.ts';
import { utf8Length } from '../src/demo/text.ts';
import * as filters from '../src/texts/filters.ts';

const tested = (raw: string, state: 'read' | 'large' = 'read'): Tested => {
  const facts = { line: 1, bytes: utf8Length(raw), raw };
  if (state === 'large') return { ...facts, state: 'large' };
  try {
    return { ...facts, state: 'valid', value: JSON.parse(raw) as unknown };
  } catch {
    return { ...facts, state: 'broken' };
  }
};
const holds = (condition: string, record: string) => compile(condition).test(tested(record));

const errorOf = (condition: string) => {
  try {
    compile(condition);
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    const { message, start, end } = error;
    return { message, start, end };
  }
  throw new Error(`no error: ${condition}`);
};

const ITEMS = '{"user":"u","items":[{"owner":"u","price":2,"qty":3},{"owner":"v","price":5,"qty":1}]}';
const PRICES = '{"prices":{"b":1,"a":200}}';

describe('$record', () => {
  it.each<[string, string, boolean]>([
    ['$record.user == "u"', ITEMS, true],
    ['any(items, owner == $record.user)', ITEMS, true],
    ['all(items, owner == $record.user)', ITEMS, false],
    ['count(items, $record.user == "u") == 2', ITEMS, true],
    ['exists($record.user)', ITEMS, true],
    ['missing($record.items[0].none)', ITEMS, true],
    ['len($record.items[*].owner) == 1', ITEMS, true],
    ['any(items, $record.items[0].price == 2)', ITEMS, true],
    ['$record."user" == user', ITEMS, true],
    ['$record[0] == 4', '[4]', true],
    ['$record == user', ITEMS, false],
    ['any(., . == $record[1])', '[1,1]', true],
  ])('%s', (condition, record, expected) => {
    expect(holds(condition, record)).toBe(expected);
  });

  it('is a path: unknown on a broken record, and on one that is too large', () => {
    for (const state of ['read', 'large'] as const) {
      expect(compile('not exists($record.user)').test(tested('{"a":', state))).toBeNull();
    }
    expect(compile('$record == 1 or $valid == false').test(tested('{'))).toBe(true);
  });

  it('has steps only where they touch', () => {
    expect(errorOf('$record .user').message).toBe(filters.expectedAndOrBeforeQuoted('.'));
    expect(errorOf('$raw.x == 1').message).toBe(filters.expectedAndOrBeforeQuoted('.'));
  });

  it('is named with the others for an unknown one', () => {
    const all = '$line, $bytes, $valid, $raw, $key, $record, $index, $name';
    expect(errorOf('$recrd == 1')).toEqual({
      message: filters.unknownField(all, '$recrd'),
      start: 0,
      end: 6,
    });
  });
});

describe('$index and $name', () => {
  it.each<[string, string, boolean]>([
    ['any(items, $index == 1 and price == 5)', ITEMS, true],
    ['any(items, $index == 0 and price == 5)', ITEMS, false],
    ['any(items[*].price, $index == 1 and . == 5)', ITEMS, true],
    ['any(items, $name == "a")', ITEMS, false],
    ['any(items, $line == 1 and $name != "a")', ITEMS, true],
    ['any(prices, $name == "a" and . == 200 and $index == 1)', PRICES, true],
    ['any(prices, any(., $index == 0))', '{"prices":{"a":[1]}}', true],
    // In the order of the text, also for names that are digits.
    ['any(o, $name == "1" and $index == 1)', '{"o":{"b":0,"1":0}}', true],
    ['any(o, $name == "1" and $index == 1)', '{"o":{"b":0,"\\u0031":0}}', true],
    ['any(o, $name == "1" and $index == 0)', '{"o":{"1":0,"b":0,"1":1}}', true],
    ['any(o.x, $name == "2" and $index == 2)', '{"o":{"x":{"z":{"9":1},"y":[{"3":0}],"2":0}}}', true],
    ['any(json(s), $name == "1" and $index == 1)', '{"s":"{\\"b\\":0,\\"1\\":0}"}', true],
  ])('%s on %s', (condition, record, expected) => {
    expect(holds(condition, record)).toBe(expected);
  });

  it.each(['index', 'name'])('$%s stands only inside', (name) => {
    for (const [condition, start] of [
      [`$${name} == 1`, 0],
      [`any($${name}, a)`, 4],
      [`len($${name}) == 1`, 4],
      [`any(a, b) and $${name}`, 14],
    ] as const) {
      expect([condition, errorOf(condition).start]).toEqual([condition, start]);
    }
    expect(errorOf(`$${name}`).message).toBe(filters.onlyInItems('any, all, count', 'sum', `$${name}`));
    expect(() => compile(`all(a, len($${name}) == 1)`)).not.toThrow();
    expect(() => compile(`sum(a, $${name}) == 1`)).not.toThrow();
    expect(errorOf(`exists($${name})`)).toBeDefined();
  });
});

describe('any, all and count over an object', () => {
  it.each<[string, string, boolean]>([
    ['any(prices, . > 100)', PRICES, true],
    ['all(prices, . > 100)', PRICES, false],
    ['count(prices, . > 0) == 2', PRICES, true],
    ['all(o, false)', '{"o":{}}', true],
    ['any(o, true)', '{"o":{}}', false],
    ['count(o, true) == 0', '{"o":{}}', true],
    ['count(o, . == 2) == 1 and count(o, true) == 1', '{"o":{"a":1,"a":2}}', true],
    ['any(o, true)', '{"o":1}', false],
    ['count(o, true) == 0', '{"o":"x"}', false],
    ['any(2026-12-15, true)', '{}', false],
    ['exists(o[*])', '{"o":{"a":1}}', false],
  ])('%s on %s', (condition, record, expected) => {
    expect(holds(condition, record)).toBe(expected);
  });
});

describe('sum', () => {
  it.each<[string, string, boolean]>([
    ['sum(items, price * qty) == 11', ITEMS, true],
    ['sum(items, price) == 7', ITEMS, true],
    ['sum(items[*].price, .) == 7', ITEMS, true],
    ['sum(items, $index) == 1', ITEMS, true],
    ['sum(prices, .) == 201', PRICES, true],
    ['sum(e, .) == 0', '{"e":[]}', true],
    ['sum(e, .) == 0', '{"e":{}}', true],
    ['sum(a, .) == 1', '{"a":[1,"2"]}', false],
    ['sum(a, .) != 1', '{"a":[1,"2"]}', false],
    ['sum(a, x) == 1', '{"a":[{"x":1},{}]}', false],
    ['sum(a, x > 0) == 1', '{"a":[{"x":1}]}', false],
    ['sum(a, x[*]) == 6', '{"a":[{"x":[1,2]},{"x":[3]}]}', true],
    ['sum(a, .) == 0', '{}', false],
    ['missing(a) and type(sum(a, .)) == "missing"', '{"a":1}', false],
    ['type(sum(a, .)) == "missing"', '{"a":1}', true],
    ['type(sum(a, .)) == "missing"', '{"a":["x"]}', false],
    ['sum(a + 1, .) == 0', '{}', false],
    ['count(a + 1, true) == 0', '{}', false],
    ['any(a + 1, true) == false', '{}', false],
    ['all(a + 1, true) != true', '{}', false],
    // From left to right, and the order of the text.
    ['sum(o, .) == 0.6000000000000001', '{"o":{"b":0.1,"c":0.2,"1":0.3}}', true],
  ])('%s on %s', (condition, record, expected) => {
    expect(holds(condition, record)).toBe(expected);
  });

  it('has a signature', () => {
    expect(errorOf('sum(a)').message).toBe(filters.functionSignature('sum', 'sum(array, value)'));
  });
});

describe('number, text and json', () => {
  it.each<[string, string, boolean]>([
    ['number(a) == 12.5', '{"a":" 12.5 "}', true],
    ['number(a) == 3', '{"a":3}', true],
    ['number(a) + number(b) == 1', '{"a":true,"b":false}', true],
    ['exists(a) and number(a) == 0', '{"a":null}', false],
    ['number(a) != 0', '{"a":""}', true],
    ['number(a) != 0', '{"a":"0x10"}', true],
    ['number(a) > 0', '{"a":"1e400"}', false],
    ['number(a[*]) == 2', '{"a":["x","2"]}', true],
    ['text(a) == "x"', '{"a":"x"}', true],
    ['text(a) == "1.5"', '{"a":1.5}', true],
    ['text(a) == "true" and text(b) == "null"', '{"a":true,"b":null}', true],
    ['text(a) == "{\\"b\\":[1]}"', '{"a":{"b":[1]}}', true],
    ['type(text(none)) == "missing"', '{}', true],
    ['text(1e400) == "Infinity"', '{}', false],
    ['type(text(1e400)) == "missing" and type(text(-1e400)) == "missing"', '{}', true],
    ['-1e400 < a', '{"a":0}', true],
    ['type(number(2026-12-15)) == "missing" and type(text(/x/)) == "missing"', '{}', true],
    ['type(number(a + 1)) == "missing"', '{}', false],
    ['json(p).status == 500', '{"p":"{\\"status\\":500}"}', true],
    ['json(p)[0] == 1', '{"p":"[1]"}', true],
    ['any(json(p).items, qty > 1)', '{"p":"{\\"items\\":[{\\"qty\\":2}]}"}', true],
    ['type(json(p)) == "object"', '{"p":"{}"}', true],
    ['type(json(p)) == "missing"', '{"p":"{"}', true],
    ['type(json(p)) == "missing"', '{"p":5}', true],
    ['missing(json(p).status)', '{}', true],
    ['missing(json(p).status)', '{"p":"no"}', true],
    ['missing(json(p).status)', '{"p":"{}"}', true],
    ['exists(json(p).status)', '{"p":"{\\"status\\":null}"}', true],
    ['json(p[*]).a == 2', '{"p":["{\\"a\\":1}","{\\"a\\":2}"]}', true],
    ['json(p[*]).a[*] == 2', '{"p":["{\\"a\\":[2]}"]}', true],
    ['json(json(p).q).r == 1', '{"p":"{\\"q\\":\\"{\\\\\\"r\\\\\\":1}\\"}"}', true],
  ])('%s on %s', (condition, record, expected) => {
    expect(holds(condition, record)).toBe(expected);
  });

  it('json alone is a path: whether the text is JSON', () => {
    expect(holds('exists(json(p))', '{"p":"null"}')).toBe(true);
    expect(holds('exists(json(p))', '{"p":"{a:1}"}')).toBe(false);
    expect(holds('missing(json(p))', '{}')).toBe(true);
  });

  it('has no steps behind the other functions, and none that do not touch', () => {
    const leftover = filters.expectedAndOrBeforeQuoted('.');
    expect(errorOf('len(a).b == 1').message).toBe(leftover);
    expect(errorOf('number(a).b == 1').message).toBe(leftover);
    expect(errorOf('json(a) .b == 1').message).toBe(leftover);
    expect(errorOf('json(a). == 1').message).toBe(filters.expectedFieldName);
  });

  it('names the functions in their order', () => {
    expect(errorOf('su(a) == 1').message).toBe(filters.unknownFunctionMeant('sum', 'su'));
    expect(errorOf('jsn(a) == 1').message).toBe(filters.unknownFunctionMeant('json', 'jsn'));
  });
});

describe('a date literal', () => {
  it.each(['2026-02-30', '2026-02-29', '2100-02-29', '2026-04-31', '2026-06-31T10:00Z'])(
    '%s does not exist',
    (date) => {
      expect(errorOf(`ts == ${date}`)).toEqual({
        message: filters.notARealDate(date),
        start: 6,
        end: 6 + date.length,
      });
    },
  );

  it.each(['2028-02-29', '2000-02-29', '2026-04-30', '2026-12-31T24:00'])('%s exists', (date) => {
    expect(() => compile(`ts == ${date}`)).not.toThrow();
  });
});

describe('a `-` without a position', () => {
  it.each<[string, number, number]>([
    ['a[-] == 1', 2, 3],
    ['a[-x] == 1', 2, 3],
    ['a[-1.5] == 1', 2, 6],
    ['a[1.5] == 1', 2, 5],
    ['a[x] == 1', 2, 3],
  ])('%s marks what the program marks', (condition, start, end) => {
    expect(errorOf(condition)).toEqual({ message: filters.expectedPosition, start, end });
  });

  it.each<[string, number, number]>([
    ['a in [-]', 6, 7],
    ['a in [-b]', 6, 7],
  ])('%s marks the sign in a list', (condition, start, end) => {
    expect(errorOf(condition)).toEqual({ message: filters.expectedValueInList, start, end });
  });
});

describe('steps behind the dot', () => {
  it.each<[string, string, boolean]>([
    ['.[0] == 1', '[1,2]', true],
    ['.[-1] == 2', '[1,2]', true],
    ['.[*] == 2', '[1,2]', true],
    ['.[] == 2', '[1,2]', true],
    ['.[0].a == 1', '[{"a":1}]', true],
    ['any(., .[0] == 1)', '[[1]]', true],
    ['.[ 0 ] == 1', '[1]', true],
  ])('%s', (condition, record, expected) => {
    expect(holds(condition, record)).toBe(expected);
  });

  it('wants them to touch, and none at the start', () => {
    expect(errorOf('. [0] == 1').message).toBe(filters.expectedAndOrBeforeQuoted('['));
    expect(errorOf('[0] == 1').message).toBe(filters.expectedFieldOrValue);
  });
});

it('a pattern is no text, also when something is calculated with it', () => {
  for (const op of ['contains', 'icontains', 'startswith', 'endswith']) {
    const [start, end] = [3 + op.length, 6 + op.length];
    const error = { message: filters.needsTextNotPattern(op), start, end };
    expect(errorOf(`a ${op} /x/`)).toEqual(error);
    expect(errorOf(`a ${op} /x/ / 2`)).toEqual(error);
    expect(errorOf(`a ${op} /x/ - `)).toEqual(error);
  }
  expect(errorOf('a matches x').message).toBe(filters.matchesNeedsPattern);
});
