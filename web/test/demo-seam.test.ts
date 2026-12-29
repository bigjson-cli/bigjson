// What conditions in the demo server learn for one filter syntax: arithmetic, and the
// seam that the query language uses: cut, read and test.
import { describe, expect, it } from 'vitest';
import { compile, Kept, type Look, testOf } from '../src/demo/evaluate.ts';
import { Budget, Stop } from '../src/demo/queries/values.ts';
import { cut, QueryError, readCondition } from '../src/demo/query.ts';
import { utf8Length } from '../src/demo/text.ts';
import * as filters from '../src/texts/filters.ts';

const tested = (raw: string) => {
  const facts = { line: 1, bytes: utf8Length(raw), raw };
  try {
    return { ...facts, state: 'valid' as const, value: JSON.parse(raw) as unknown };
  } catch {
    return { ...facts, state: 'broken' as const };
  }
};
const holds = (condition: string, record: string) => compile(condition).test(tested(record));

const errorOf = (read: () => unknown) => {
  try {
    read();
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    const { message, start, end } = error;
    return { message, start, end };
  }
  throw new Error('no error');
};

describe('arithmetic', () => {
  it.each<[string, string, boolean]>([
    ['a * b == 6', '{"a":2,"b":3}', true],
    ['a + b * 2 == 8', '{"a":2,"b":3}', true],
    ['(a + b) * 2 == 10', '{"a":2,"b":3}', true],
    ['a - b - 1 == 0', '{"a":4,"b":3}', true],
    ['a / 4 == 2.5', '{"a":10}', true],
    ['a % 5 == -2', '{"a":-7}', true],
    ['-a == -2', '{"a":2}', true],
    ['a -1 == 1', '{"a":2}', true],
    ['(a) == 5', '{"a":5}', true],
    ['(a == 1) != (b == 1)', '{"a":1,"b":2}', true],
    ['("x") and a', '{"a":1,"s":"x"}', true],
    ['a / 0 == 1', '{"a":1}', false],
    ['a / 0 != 1', '{"a":1}', false],
    ['not (a / 0 == 1)', '{"a":1}', true],
    ['a + 1 != 2', '{}', false],
    ['a + 1 not in [2]', '{}', false],
    ['(a + 1) is not string', '{}', false],
    ['type(a + 1) == "missing"', '{}', false],
    ['a + 1', '{"a":-1}', true],
    ['a + 1', '{"a":"1"}', false],
    ['items[*] * 2 > 3', '{"items":[1,2]}', true],
    ['items[*] + items[*] == 4', '{"items":[1,3]}', true],
    ['n[-1] == 2', '{"n":[1,2]}', true],
    ['a in [-1]', '{"a":-1}', true],
    ['"😀" < a', '{"a":"\\uffff"}', false],
    ['"\\uffff" < a', '{"a":"😀"}', true],
    ['s matches /a/ and a / 2 == 1', '{"s":"a","a":2}', true],
  ])('%s on %s', (condition, record, expected) => {
    expect(holds(condition, record)).toBe(expected);
  });

  it.each<[string, string, number, number]>([
    ['user-agent == 1', filters.hyphenInName('user-agent'), 0, 10],
    ['$line-1 == 0', filters.hyphenInName('$line-1'), 0, 7],
    ['ts > 2026-12-1', filters.notADateOrNumber('2026-12-1'), 5, 14],
    ['10-3 == 7', filters.notADateOrNumber('10-3'), 0, 4],
    ['a + ', filters.expectedValueAfter('+'), 3, 3],
    ['+5', filters.expectedFieldOrValue, 0, 1],
    ['a == [', filters.expectedValueAfter('=='), 5, 6],
  ])('the error of %s', (condition, message, start, end) => {
    expect(errorOf(() => compile(condition))).toEqual({ message, start, end });
  });

  it('counts a unary minus as a level', () => {
    expect(() => compile(`${'- '.repeat(200)}1 == 1`)).not.toThrow();
    expect(errorOf(() => compile(`${'- '.repeat(201)}1 == 1`)).message).toBe(filters.nestedTooDeeply);
  });
});

describe('the cut', () => {
  const at = (text: string) => text.indexOf('(') + 1;
  const of = (text: string) => cut(text, at(text));

  it('ends at the parenthesis that closes the call', () => {
    const text = '$.filter(a == ")" and (b or len(c) > 1) and d matches /[)]/).map(r => r)';
    const found = of(text);
    expect(found.close).toBe(text.indexOf(').map'));
    expect(found.problem).toBeNull();
    expect(found.tokens.map(({ start }) => start)[0]).toBe(9);
    expect(found.tokens.at(-1)?.end).toBe(found.close);
  });

  it('asks the caller about each pattern, in turn, in the place of the limit of a condition', () => {
    const asked: string[] = [];
    const text = '$.filter(a matches /x/ and b matches /yy/g)';
    const found = cut(text, 9, (body) => {
      asked.push(body);
      return body === 'yy' ? filters.patternTooLarge : null;
    });
    expect(asked).toEqual(['x', 'yy']);
    expect(found.problem).toMatchObject({
      message: filters.patternTooLarge,
      start: 37,
      end: 42,
      code: 'regex',
    });
    const long = `$.filter(a matches /${'a.'.repeat(5_000)}/)`;
    expect(cut(long, 9).problem?.message).toBe(filters.patternTooLarge);
    expect(cut(long, 9, () => null).problem?.message).not.toBe(filters.patternTooLarge);
  });

  it('has no close when the call is not closed', () => {
    expect(of('$.filter(a and (b)').close).toBeNull();
  });

  it('gives the first token that cannot be read, at its place in the whole text', () => {
    expect(of('$.filter(a # 1 and b ? 2)').problem).toMatchObject({ start: 11, end: 12 });
  });

  it('gives a text that is not closed to the end', () => {
    const found = of('$.filter(a == "x)');
    expect([found.close, found.problem?.start, found.problem?.end]).toEqual([null, 14, 17]);
  });

  it.each<[string, number, number]>([
    ['$.filter(r => r.a)', 9, 13],
    ['$.filter( (r, i) => i)', 10, 19],
    ['$.filter(count => 1)', 9, 17],
  ])('knows the old form %s', (text, start, end) => {
    expect(of(text).arrow).toEqual({ start, end });
  });

  it.each([
    '$.filter($x => 1)',
    '$.filter(() => 1)',
    '$.filter(a >= 1)',
    '$.filter((a) == 1)',
    '$.filter("r => 1")',
    '$.filter()',
  ])('sees no old form in %s', (text) => expect(of(text).arrow).toBeNull());
});

describe('the reader', () => {
  const read = (text: string, names: string[] = [], place: 'step' | 'method' = 'step') => {
    const from = text.indexOf('(') + 1;
    return readCondition(text, cut(text, from), { names, place });
  };

  it('counts places from the start of the query', () => {
    expect(errorOf(() => read('$.filter(a >)'))).toEqual({
      message: filters.expectedValueAfter('>'),
      start: 12,
      end: 13,
    });
    expect(errorOf(() => read('$.filter()'))).toEqual({
      message: filters.expectedFieldOrValue,
      start: 9,
      end: 10,
    });
  });

  it('knows a day that does not exist, and a sign alone, inside of a query too', () => {
    expect(errorOf(() => read('$.filter(ts == 2026-02-30)'))).toEqual({
      message: filters.notARealDate('2026-02-30'),
      start: 15,
      end: 25,
    });
    expect(errorOf(() => read('$.filter(a[-] == 1)'))).toEqual({
      message: filters.expectedPosition,
      start: 11,
      end: 12,
    });
  });

  it('wants the parenthesis, at the end', () => {
    expect(errorOf(() => read('$.filter(a == 1'))).toEqual({
      message: filters.missing(')'),
      start: 15,
      end: 15,
    });
    expect(errorOf(() => read('$.filter(a > ')).message).toBe(filters.expectedValueAfter('>'));
  });

  it('says what it uses of the record and the names', () => {
    expect(read('$.filter($line > 1 and r.a > x)', ['r', 'x'], 'method').uses).toEqual({
      line: true,
      names: new Set(['r', 'x']),
      alone: new Set(['x']),
    });
    expect(read('$.filter(.r == 1)', ['r'], 'method').uses.names).toEqual(new Set());
  });

  it('keeps a keyword a keyword, and a function a function', () => {
    expect(read('$.filter(a in [1])', ['in'], 'method').uses.names).toEqual(new Set());
    expect(read('$.filter(len(len) == 1)', ['len'], 'method').uses.names).toEqual(new Set(['len']));
  });
});

describe('the test', () => {
  const RECORD = '{"limit":5,"items":[{"price":7},{"price":1}],"sku":"a"}';
  const record = { line: 1, bytes: utf8Length(RECORD), raw: RECORD };
  const run = (condition: string, look: Partial<Look>, names: string[] = []) => {
    const text = `$.filter(${condition})`;
    const reading = readCondition(text, cut(text, 9), { names, place: 'method' });
    return testOf(reading)({ value: RECORD, search: 'record', record, ...look });
  };

  it('looks at the value', () => {
    expect(run('price > 5', { value: '{"price":7}', search: 'item' })).toBe(true);
    expect(run('price > 5', { value: '{"price":1}', search: 'item' })).toBe(false);
    expect(run('exists(.)', { value: undefined, search: 'item' })).toBe(false);
  });

  it('finds the names at their values', () => {
    const values: Record<string, string> = { r: RECORD };
    const look = { value: '{"price":7}', search: 'item' as const, name: (name: string) => values[name] };
    expect(run('price > r.limit', look, ['r'])).toBe(true);
    expect(run('price > r.none', look, ['r'])).toBe(false);
    expect(run('any(r.items, price == 7) and price == 7', look, ['r'])).toBe(true);
  });

  it('searches the record, or the item', () => {
    expect(run('"limit"', {})).toBe(true);
    expect(run('"limit"', { value: '{"price":7}', search: 'item' })).toBe(false);
    expect(run('"price"', { value: '{"price":7}', search: 'item' })).toBe(true);
    expect(run('"x"', { value: undefined, search: 'item' })).toBe(false);
  });

  it('has the position, and the facts of the record', () => {
    expect(run('$index == 3', { index: 3 })).toBe(true);
    expect(run('$line == 1 and $bytes > 10 and $valid and $raw contains "sku"', {})).toBe(true);
  });

  it('parses a value that looks share once', () => {
    const [value, kept] = [new Kept('{"price":7}'), new Kept(RECORD)];
    const budget = new Budget();
    const reads: number[] = [];
    const counting = {
      spend: (steps: number) => budget.spend(steps),
      make: (bytes: number) => budget.make(bytes),
      read: (bytes: number) => reads.push(bytes),
    };
    const look = { value, search: 'item' as const, budget: counting, record: { ...record, value: kept } };
    for (let at = 0; at < 3; at++) {
      expect(run('price > 5 and $record.limit == 5', look)).toBe(true);
    }
    expect(reads.filter((bytes) => bytes === RECORD.length)).toHaveLength(1);
    expect(reads.filter((bytes) => bytes === value.json.length)).toHaveLength(1);
    // A condition that needs the order of names reads it once more, and only once.
    const names = new Kept('{"o":{"b":0,"1":0}}');
    reads.length = 0;
    const second = () => run('any(o, $name == "1" and $index == 1)', { ...look, value: names });
    expect([run('any(o, $name == "1")', { ...look, value: names }), second(), second()]).toEqual([
      true,
      true,
      true,
    ]);
    expect(reads.filter((bytes) => bytes === names.json.length)).toHaveLength(2);
  });

  it('takes the values of names as they are kept', () => {
    const r = new Kept(RECORD);
    expect(run('. < r.limit', { value: '4', search: 'item', name: () => r }, ['r'])).toBe(true);
  });

  it('throws for a value that is too deep for the browser, and does not answer false', () => {
    const deep = `${'['.repeat(100_000)}${']'.repeat(100_000)}`;
    const value = `{"a":${deep},"b":${deep}}`;
    expect(() => run('a == b', { value, search: 'item' })).toThrow(RangeError);
  });

  it('answers a condition of two hundred levels', () => {
    const condition = `${'any(., '.repeat(199)}. == 1${')'.repeat(199)}`;
    const value = `${'['.repeat(199)}1${']'.repeat(199)}`;
    expect(run(condition, { value, search: 'item' })).toBe(true);
    const calls = `${'len('.repeat(199)}a${')'.repeat(199)} == 1`;
    expect(run(calls, { value: '{"a":"x"}', search: 'item' })).toBe(false);
  });

  it('spends the steps of the caller, and its limit is not a false', () => {
    const budget = new Budget();
    run('any(items, price > 1)', { budget });
    expect(budget.used).toBeGreaterThan(5);
    const spent = new Budget();
    spent.spend(9_999_999);
    expect(() => run('any(items, price > 1)', { budget: spent })).toThrow(Stop);
  });
});
