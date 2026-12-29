// Completion for the forms of one filter syntax, in the filter bar and inside of a
// query (Conditions reference, 13; Queries reference, 15.3).
import { describe, expect, it } from 'vitest';
import { complete, type Inside, type Known } from '../src/demo/query.ts';
import type { Field, ValueType } from '../src/protocol/index.ts';
import type { Text } from '../src/text.ts';

const field = (path: string, ...types: ValueType[]): Field => ({
  path,
  types: types.map((type) => ({ type, share: 1 })),
  presence: 1,
  inArray: false,
  top: [],
});

const known: Known = {
  kind: 'list',
  whole: true,
  fields: [
    field('user', 'string'),
    field('items', 'array'),
    field('items[].price', 'number'),
    field('items[].tags', 'array'),
    field('prices', 'object'),
    field('prices.a', 'object'),
    field('prices.a.net', 'number'),
    field('prices.b', 'object'),
    field('prices.b.net', 'number'),
    field('payload', 'string'),
  ],
};

/** The labels at the end of the text. */
const at = (text: string, inQuery?: Inside) =>
  complete(text, text.length, known, inQuery).map(({ label }) => label);
const metas = (text: string, inQuery?: Inside) => at(text, inQuery).filter((label) => label.startsWith('$'));

const OUTSIDE = ['$line', '$bytes', '$valid', '$raw'];

describe('the `$` fields', () => {
  it('begin inside of the four functions with those of an item', () => {
    expect(metas('')).toEqual(OUTSIDE);
    expect(metas('len(')).toEqual(OUTSIDE);
    expect(metas('any(')).toEqual(OUTSIDE);
    for (const open of ['any(items, ', 'all(items, ', 'count(items, ', 'sum(items, ']) {
      expect([open, metas(open)]).toEqual([open, ['$record.', '$index', ...OUTSIDE]]);
    }
    expect(metas('any(prices, ')).toEqual(['$record.', '$index', '$name', ...OUTSIDE]);
    expect(metas('any(items, x) and ')).toEqual(OUTSIDE);
  });

  it('put `$record.` in without a space, and `$index` with one', () => {
    const offers = complete('any(items, ', 11, known);
    const of = (label: string) => offers.find((offer) => offer.label === label);
    expect(of('$record.')).toMatchObject({ insert: '$record.', kind: 'record' });
    expect(of('$index')).toMatchObject({ insert: '$index ', kind: 'record' });
    expect(metas('any(items, rec')).toEqual(['$record.']);
    expect(metas('any(prices, $na')).toEqual(['$name']);
  });

  it('have the operators of their type', () => {
    expect(at('any(items, $index ')).toEqual(['>', '>=', '<', '<=', '==', '!=', 'in']);
    expect(at('any(prices, $name ')).toEqual([
      ...['==', '!=', 'contains', 'startswith', 'endswith', 'matches', 'in'],
    ]);
  });
});

describe('behind `$record.`', () => {
  it('come the fields of the record', () => {
    expect(at('any(items, $record.us')).toEqual(['$record.user']);
    expect(at('any(items, price == $record.pay')).toEqual(['$record.payload']);
    const [offer] = complete('any(items, $record.us', 21, known);
    expect(offer).toMatchObject({ from: 11, to: 21, insert: '$record.user ', kind: 'field' });
    expect(at('any(items, $record.')).toContain('$record.items');
    expect(at('any(items, $record.')).not.toContain('price');
  });

  it('go on as that field', () => {
    expect(at('any(items, $record.user ')).toContain('startswith');
    expect(at('any(items, $record.user ')).not.toContain('>');
  });
});

describe('the fields', () => {
  it('are those of the items, also in `sum`', () => {
    expect(at('sum(items, pr')).toEqual(['price']);
    expect(at('sum(items, price * ta')).toEqual(['tags']);
  });

  it('are those of the members, over an object', () => {
    expect(at('any(prices, n')).toEqual(['net', 'number(value)', '$name']);
    expect(at('any(prices, net ')).toContain('>');
  });

  it('are none behind `json(…).`', () => {
    expect(at('json(payload).')).toEqual([]);
    expect(at('json(payload).us')).toEqual([]);
    expect(at('any(json(payload).items, ')).toEqual(expect.not.arrayContaining(['price', 'user']));
    expect(at('json(payload).status ')).toEqual(expect.arrayContaining(['==', '>', 'contains']));
    expect(at('json(payload).status == ')).toEqual([]);
  });
});

describe('the functions and the places', () => {
  it('are offered in their order', () => {
    expect(at('').filter((label) => label.includes('('))).toEqual([
      ...['exists(path)', 'missing(path)', 'len(value)', 'type(value)', 'lower(value)', 'upper(value)'],
      ...['any(array, condition)', 'all(array, condition)', 'count(array, condition)'],
      ...['sum(array, value)', 'number(value)', 'text(value)', 'json(value)'],
    ]);
  });

  it('have operators behind `sum`, `number`, `text` and `json`', () => {
    for (const call of ['sum(items, price)', 'number(user)', 'text(user)', 'json(payload)', 'len(user)']) {
      expect(at(`${call} `)).toContain('==');
    }
    expect(at('any(items, x) ')).toEqual([]);
  });

  it('want an operand behind a calculation', () => {
    for (const sign of ['+', '-', '*', '/', '%']) expect(at(`items ${sign} `)).toContain('user');
    expect(at('1 + items ')).toContain('==');
    expect(at('a == 1 + items ')).toEqual([]);
    // Brackets that hold no step end no path.
    for (const text of ['a[.] ', 'user in [.5] ', 'a[1.*] ']) expect([text, at(text)]).toEqual([text, []]);
  });
});

describe('inside of a query', () => {
  const names = (detail: string) => detail as Text;
  const query = (from: number, more: Partial<Inside> = {}): Inside => ({
    from,
    names: [],
    place: 'step' as const,
    isRecord: true,
    record: known.fields,
    ...more,
  });

  it('completes the condition alone, at its places in the query', () => {
    const text = '$.filter(us';
    expect(complete(text, text.length, known, query(9))[0]).toMatchObject({ label: 'user', from: 9, to: 11 });
    expect(at('$.filter(', query(9))).toEqual(at(''));
    expect(at('$.filter(user == "a" ', query(9))).toEqual([]);
  });

  it('has the names before the fields, and their members', () => {
    const r = { name: 'r', detail: names('record'), fields: known.fields };
    const inside = query('$.map(r => r.items.filter('.length, {
      names: [r],
      place: 'method',
      isRecord: false,
    });
    const offers = at('$.map(r => r.items.filter(', inside);
    expect(offers[0]).toBe('r');
    expect(metas('$.map(r => r.items.filter(', inside)).toEqual(['$record.', '$index', ...OUTSIDE]);
    expect(at('$.map(r => r.items.filter(price > r.us', inside)).toEqual(['r.user']);
    expect(at('$.map(r => r.items.filter(price > r.user ', inside)).toEqual([]);
    expect(at('$.map(r => r.items.filter(r.user ', inside)).toContain('startswith');
    expect(at('$.map(r => r.items.filter(any(r.items, pr', inside)).toEqual(['price']);
  });

  it('offers `$record.` behind a step that gives something else', () => {
    expect(metas('$.filter(', query(9))).toEqual(OUTSIDE);
    expect(metas('$.filter(', query(9, { isRecord: false }))).toEqual(['$record.', ...OUTSIDE]);
  });

  it('knows `.` and a name alone, and offers neither as a field', () => {
    const value = (path: string, text: string) => ({
      ...field(path, 'string'),
      top: [{ value: JSON.stringify(text), share: 1 }],
    });
    const x = { name: 'x', detail: names('item'), fields: [], value: value('x', 'of x') };
    const inside = query(9, { value: value('.', 'of the dot'), names: [x], place: 'method' });
    expect(at('$.filter(. == ', inside)).toEqual(['"of the dot"']);
    expect(at('$.filter(x == ', inside)).toEqual(['"of x"']);
    expect(at('$.filter(x ', inside)).toContain('startswith');
    expect(at('$.filter(x ', inside)).not.toContain('>');
    expect(at('$.filter(', inside).filter((label) => label === '.' || label === 'x')).toEqual(['x']);
  });

  it('puts the detail of the caller in the place of type and share', () => {
    const told = { ...field('a', 'string'), detail: 'a text of the query' };
    const offers = complete('$.filter(', 9, { ...known, fields: [told] }, query(9));
    expect(offers[0]).toMatchObject({ label: 'a', detail: 'a text of the query' });
  });
});
