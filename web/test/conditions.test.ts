// Conditions that the page writes itself: joined with "and", and for "Filter by this".
import { describe, expect, it } from 'vitest';
import { combine, conditionsFor, type Picked } from '../src/conditions.ts';
import { compile } from '../src/demo/evaluate.ts';
import type { ValuePath } from '../src/protocol/index.ts';

describe('combine', () => {
  it.each([
    ['a == 1', 'b == 2', 'a == 1 and b == 2'],
    ['a == 1 or b == 2', 'c', '(a == 1 or b == 2) and c'],
    ['a == 1 || b == 2', 'c', '(a == 1 || b == 2) and c'],
    ['c', 'a OR b', 'c and (a OR b)'],
    ['a==1or b==2', 'c', '(a==1or b==2) and c'],
    // Inside quotes it is a text, also after an escaped quote.
    ['a == "this or that"', 'c', 'a == "this or that" and c'],
    ['a == "x\\" or y"', "b == 'x or || y'", 'a == "x\\" or y" and b == \'x or || y\''],
    ['"a"or"b"', 'c', '("a"or"b") and c'],
    // The words around it do not count.
    ['order == 1 and color == 2', 'floor', 'order == 1 and color == 2 and floor'],
    // One pair more does no harm.
    ['(a or b)', 'c', '((a or b)) and c'],
    // A quote in a pattern opens no text.
    ['m matches /"/ or b == "x"', 'c', '(m matches /"/ or b == "x") and c'],
    ['m matches /"/', 'c', 'm matches /"/ and c'],
    // Not a condition, so nobody can tell: the parentheses do no harm.
    ['a == "x or y', 'c', '(a == "x or y) and c'],
    ['a / 2 == "x" or b', 'c', '(a / 2 == "x" or b) and c'],
    ['', 'a or b', 'a or b'],
    ['a or b', ' ', 'a or b'],
    [' a ', ' b ', 'a and b'],
  ])('%s and %s', (applied, text, both) => {
    expect(combine(applied, text)).toBe(both);
  });
});

it('combine takes no longer for quotes that never close', () => {
  // A pattern of quotes, a text of them, and a text that is not closed. Going back to
  // each quote takes seconds for the first size already, and a minute for the second.
  for (const size of [128 * 1024, 1024 * 1024]) {
    const quotes = '\\"'.repeat(size / 2);
    for (const applied of [`m matches /"${quotes}/`, `m == "${quotes}"`, `m == "${quotes}`, `'${quotes}`]) {
      const start = performance.now();
      expect(combine(applied, 'a or b')).toBe(`${applied} and (a or b)`);
      expect(performance.now() - start).toBeLessThan(500);
    }
  }
});

const text = (json: string): Picked => ({ is: 'text', text: json });

describe('conditionsFor', () => {
  it.each<[string, Picked, ValuePath, string[]]>([
    [
      'a text',
      text('"a\\"b"'),
      ['user', 'name'],
      [
        'user.name == "a\\"b"',
        'user.name != "a\\"b"',
        'user.name contains "a\\"b"',
        'exists(user.name)',
        'missing(user.name)',
      ],
    ],
    ['an empty text', text('""'), ['a'], ['a == ""', 'a != ""', 'exists(a)', 'missing(a)']],
    [
      'a text above 60 characters',
      text(`"${'x'.repeat(59)}\\n${'y'.repeat(9)}"`),
      ['a'],
      [`a startswith "${'x'.repeat(59)}\\n"`, 'exists(a)', 'missing(a)'],
    ],
    [
      'a long text that would be cut inside a character',
      text(`"${'x'.repeat(59)}😀${'y'.repeat(9)}"`),
      ['a'],
      [`a startswith "${'x'.repeat(59)}"`, 'exists(a)', 'missing(a)'],
    ],
    [
      'a number above 2^53',
      text('9007199254740993'),
      ['n'],
      [
        'n == 9007199254740993',
        'n != 9007199254740993',
        'n > 9007199254740993',
        'n < 9007199254740993',
        'exists(n)',
        'missing(n)',
      ],
    ],
    ['true', text('true'), ['ok'], ['ok == true', 'ok != true', 'exists(ok)', 'missing(ok)']],
    ['null', text('null'), ['and'], ['.and == null', '.and != null', 'exists(.and)', 'missing(.and)']],
    [
      'an array',
      text('[1, [2, 3], {"a": [4]}, "x"]'),
      ['a-b', 'c'],
      ['len(."a-b".c) == 4', 'len(."a-b".c) > 4', 'exists(."a-b".c)', 'missing(."a-b".c)'],
    ],
    ['an empty array', text('[ ]'), ['a'], ['len(a) == 0', 'len(a) > 0', 'exists(a)', 'missing(a)']],
    ['an object', text('{"b": 1}'), ['a'], ['exists(a)', 'missing(a)']],
    [
      'a value in a list',
      text('"x"'),
      ['tags', 3],
      ['tags contains "x"', 'not (tags contains "x")', 'exists(tags)', 'missing(tags)'],
    ],
    [
      'a member of an item',
      text('5'),
      ['items', 2, 'qty'],
      [
        ...['items[].qty == 5', 'items[].qty != 5', 'items[].qty > 5', 'items[].qty < 5'],
        ...['exists(items[].qty)', 'missing(items[].qty)'],
      ],
    ],
    [
      'a list in a list',
      text('[1]'),
      ['a', 0],
      ['len(a[]) == 1', 'len(a[]) > 1', 'exists(a[])', 'missing(a[])'],
    ],
    [
      'a part that is an array',
      { is: 'part', kind: 'array', children: 250_000 },
      ['orders'],
      ['len(orders) == 250000', 'len(orders) > 250000', 'exists(orders)', 'missing(orders)'],
    ],
    [
      'a part whose size is not known',
      { is: 'part', kind: 'array', children: null },
      ['orders'],
      ['exists(orders)', 'missing(orders)'],
    ],
    ['a part of a text', { is: 'part', kind: 'string', children: null }, ['a'], ['exists(a)', 'missing(a)']],
    [
      'a long text in a list',
      { is: 'part', kind: 'string', children: null },
      ['a', 1],
      ['exists(a)', 'missing(a)'],
    ],
    ['a broken record', { is: 'broken' }, [], ['$valid == false']],
    [
      'a whole record',
      text(
        `{"n": 9007199254740993, "o": {}, "long": "${'x'.repeat(61)}", "s": "a", "z": null, "l": [1], "n": 1.50,
          "b": false, "c": 3, "d": 4, "e-f": 5, "g": 6, "h": 7}`,
      ),
      [],
      ['n == 1.50', 's == "a"', 'z == null', 'b == false', 'c == 3', 'd == 4', '."e-f" == 5', 'g == 6'],
    ],
    ['a record that is a number', text(' 5 '), [], ['. == 5', '. != 5', '. > 5', '. < 5']],
    ['a record that is a list', text('[1, 2]'), [], ['len(.) == 2', 'len(.) > 2']],
    ['an item of such a record', text('5'), [3], ['. contains 5', 'not (. contains 5)']],
    [
      'a member of an item of such a record',
      text('true'),
      [0, 'a'],
      ['any(., a == true)', 'any(., a != true)', 'any(., exists(a))', 'any(., missing(a))'],
    ],
    ['a whole record that is not here', { is: 'part', kind: 'object', children: 5 }, [], []],
  ])('%s', (_, picked, path, conditions) => {
    expect(conditionsFor(picked, path)).toEqual(conditions);
  });

  it('what it offers is true for the value, or says the opposite', () => {
    const record = {
      ...{ n: 5, s: 'a\n"b"', long: 'x'.repeat(70), l: ['a', 2, [1, 2], { q: null }], z: null, 'a b': true },
      ...{ o: { deep: [{ p: 1 }] }, not: 'e' },
    };
    const paths: ValuePath[] = [
      ...[['n'], ['s'], ['long'], ['l'], ['l', 0], ['l', 1], ['l', 2], ['z']],
      ...[['a b'], ['o'], ['o', 'deep', 0, 'p'], ['not'], []],
    ];
    const raw = JSON.stringify(record);
    let count = 0;
    for (const path of paths) {
      const value = path.reduce<unknown>((around, step) => (around as Record<string, unknown>)[step], record);
      for (const condition of conditionsFor(text(JSON.stringify(value)), path)) {
        const isOpposite = /^(missing|not )| (!=|>|<) /.test(condition);
        const result = compile(condition).test({ state: 'valid', value: record, line: 1, bytes: 1, raw });
        expect([condition, result]).toEqual([condition, !isOpposite]);
        count += 1;
      }
    }
    expect(count).toBeGreaterThan(50);
  });
});
