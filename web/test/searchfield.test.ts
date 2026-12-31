// The field that a search looks in: which one a line stands for, its name, and its places in a text.
import { describe, expect, it } from 'vitest';
import type { At } from '../src/jsontext.ts';
import { tokensOf } from '../src/jsontext.ts';
import type { ValuePath } from '../src/protocol/index.ts';
import { Field, fieldIn, fieldOf, isSameField, nameOf } from '../src/searchfield.ts';

describe('the field of a line', () => {
  const cases: [ValuePath, string | null][] = [
    [['colour'], 'colour'],
    [['stock', 'berlin'], 'stock.berlin'],
    [['tags', 3], 'tags'],
    [['grid', 0, 1], 'grid'],
    [['items', 2, 'title'], 'items[*].title'],
    [['items', 2, 'tags', 0], 'items[*].tags'],
    [['user-agent'], '."user-agent"'],
    [['a', 'b c'], 'a."b c"'],
    [['in'], '.in'],
    [[0, 'title'], '.[*].title'],
    [[0, 1, 'x y'], '.[*][*]."x y"'],
    [[], null],
    [[4], null],
  ];
  it.each(cases)('%j in a list', (path, text) => {
    expect(fieldOf('list', path)).toEqual(text === null ? null : { path: text });
  });

  it('in an object the line of a key is that key alone', () => {
    expect(fieldOf('object', [], 'archive')).toEqual({ key: 'archive' });
    expect(fieldOf('object', [], '')).toEqual({ key: '' });
    // The record is the value of the key, so a path begins inside it.
    expect(fieldOf('object', [3, 'title'], 'archive')).toEqual({ path: '.[*].title' });
    // Its value can be a list, whose items are no field.
    expect(fieldOf('object', [3], 'archive')).toEqual({ key: 'archive' });
    expect(fieldOf('object', [])).toBeNull();
  });
});

it('the name of a field', () => {
  const names = ['colour', 'stock.berlin', 'items[*].title', '."user-agent"', '.in', '."a.b"', 'a."b c"'];
  expect(names.map((path) => nameOf({ path }))).toEqual([
    ...['colour', 'stock.berlin', 'items[*].title', '"user-agent"', 'in', '"a.b"', 'a."b c"'],
  ]);
  expect([nameOf({ key: 'archive' }), nameOf({ key: 'in' })]).toEqual(['archive', 'in']);
  expect(nameOf({ key: 'a.b "c"' })).toBe('"a.b \\"c\\""');
  // Two fields never look the same: one name with a dot, and a name in another.
  expect(nameOf({ path: '."a.b"' })).not.toBe(nameOf({ path: 'a.b' }));
  // Not one that the page writes: as it is.
  expect(nameOf({ path: 'a[' })).toBe('a[');
});

it('a name that cannot be seen is written with its quotes', () => {
  expect(nameOf({ path: '.""' })).toBe('""');
  expect(nameOf({ key: ' ' })).toBe('" "');
});

it('the same field', () => {
  expect(isSameField(null, null)).toBe(true);
  expect(isSameField({ path: 'a' }, { path: 'a' })).toBe(true);
  expect(isSameField({ path: 'a' }, { key: 'a' })).toBe(false);
  expect(isSameField({ path: 'a' }, { path: 'b' })).toBe(false);
  expect(isSameField({ path: 'a' }, null)).toBe(false);
});

const TEXT =
  '{"colour":"red", "items":[{"title":"red","colour":"blue"},{"title":{"colour":1}}],"tags":["a",["b"]]}';
const partsOf = (path: string, text = TEXT) =>
  new Field({ path }).partsOf(text).map(({ start, end }) => text.slice(start, end));

describe('its places in the text of a record', () => {
  const cases: [string, string[]][] = [
    ['colour', ['"red"']],
    ['items[*].title', ['"red"', '{"colour":1}']],
    ['items[1].title', ['{"colour":1}']],
    ['items[]."title".colour', ['1']],
    ['tags', ['["a",["b"]]']],
    ['tags[*]', ['"a"', '["b"]']],
    ['title', []],
    ['colour.red', []],
    // Nobody but the page writes a session, but anybody can.
    ['a[', []],
    ['', []],
  ];
  it.each(cases)('%s', (path, parts) => expect(partsOf(path)).toEqual(parts));

  it('goes to the end of a text that is cut in it', () => {
    expect(partsOf('a', '{"b":1,"a":{"c":[1,"x')).toEqual(['{"c":[1,"x']);
    expect(partsOf('a', '{"b":1,"a":')).toEqual([]);
  });

  it('a step into a list is no name, and a name is no step', () => {
    expect(partsOf('a[*]', '{"a":{"0":1}}')).toEqual([]);
    expect(partsOf('a."0"', '{"a":[1]}')).toEqual([]);
  });

  it('of a name that stands there twice the last value counts, as for the program', () => {
    expect(partsOf('a', '{"a":"old","b":1,"a":"new"}')).toEqual(['"new"']);
    expect(partsOf('a.b', '{"a":{"b":1},"a":{"c":2}}')).toEqual([]);
    expect(partsOf('a[*].b', '{"a":[{"b":1},{"b":2,"b":3}]}')).toEqual(['1', '3']);
    expect(partsOf('a', '{"a":"old","b":{"a":1}}')).toEqual(['"old"']);
  });

  it('a key is the whole value of its record, and nothing in the others', () => {
    const field = new Field({ key: 'archive' });
    expect(field.partsOf('[1, 2]', 'archive')).toEqual([{ start: 0, end: 6 }]);
    expect(field.partsOf('[1, 2]', 'other')).toEqual([]);
    expect(field.partsOf('[1, 2]')).toEqual([]);
  });
});

it('what of an open record is inside', () => {
  const field = new Field({ path: 'items[*].title' });
  const inside = (kind: string) =>
    [...tokensOf(TEXT)]
      .filter((token) => token.kind === kind)
      .filter(({ at }: { at: At }) => field.has(at, kind === 'name'))
      .map(({ text }) => text);
  // Its own name is not in it, and the keys in its value are.
  expect(inside('name')).toEqual(['"colour"']);
  expect(inside('string')).toEqual(['"red"']);
  expect(inside('number')).toEqual(['1']);

  const [root] = [...tokensOf('1')];
  const key = new Field({ key: 'archive' });
  expect([
    key.has((root as { at: At }).at, false, 'archive'),
    key.has((root as { at: At }).at, false, 'b'),
  ]).toEqual([true, false]);
});

it('the key of an object is in a list the field with its name, and says the same on the page', () => {
  for (const [key, path] of [
    ['plan', 'plan'],
    ['a.b', '."a.b"'],
    ['is', '.is'],
    ['', '.""'],
  ] as const) {
    expect(fieldIn('list', { key })).toEqual({ path });
    expect(fieldIn('object', { key })).toEqual({ key });
    expect(nameOf({ path })).toBe(nameOf({ key }));
  }
  const field = { path: 'items[*].title' };
  expect([fieldIn('list', field), fieldIn('object', field)]).toEqual([field, field]);
});
