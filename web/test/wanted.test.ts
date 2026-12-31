// What narrows a list, as the spec of a view and as the key of a count.
import { expect, it } from 'vitest';
import { isSameSearch, keyOf, NOTHING, specOf, type Wanted } from '../src/wanted.ts';

const check = { schema: '{}', show: 'violations' } as const;
const wanted = (some: Partial<Wanted>): Wanted => ({ ...NOTHING, ...some });
const search = { text: ' Über ', search: true };

it('search, filter and check narrow the list together', () => {
  expect(specOf(NOTHING)).toBeNull();
  expect(specOf(wanted({ filter: 'a == 1' }))).toEqual({ mode: 'filter', text: 'a == 1' });
  expect(specOf(wanted({ search: ' Über ' }))).toEqual({ mode: 'filter', text: '', within: [search] });
  expect(specOf(wanted({ search: ' Über ', filter: 'a' }))).toEqual({
    ...{ mode: 'filter', text: 'a', within: [search] },
  });
  expect(specOf(wanted({ check }))).toEqual({ mode: 'schema', ...check });
  expect(specOf(wanted({ check, filter: 'a', search: ' Über ' }))).toEqual({
    ...{ mode: 'schema', ...check, within: [search, { text: 'a' }] },
  });
  expect(specOf(wanted({ check, search: ' Über ' }))).toMatchObject({ within: [search] });
});

it('blanks alone are no search', () => {
  expect(specOf(wanted({ search: ' \t ' }))).toBeNull();
  expect(specOf(wanted({ search: '  ', check }))).toEqual({ mode: 'schema', ...check });
});

it('the same records have the same key', () => {
  expect(keyOf(wanted({ search: '  ' }))).toBe(keyOf(NOTHING));
  const keys: Partial<Wanted>[] = [
    NOTHING,
    { filter: 'a' },
    { search: 'a' },
    { search: 'a ' },
    { check },
    { check, filter: 'a' },
  ];
  expect(new Set(keys.map((one) => keyOf(wanted(one)))).size).toBe(keys.length);
});

it('a search in one field is another one', () => {
  const searchIn = { path: 'colour' };
  expect(specOf(wanted({ search: 'red', searchIn }))).toEqual({
    ...{ mode: 'filter', text: '', within: [{ text: 'red', search: true, in: searchIn }] },
  });
  // Without a text nothing is looked for in it.
  expect(keyOf(wanted({ search: ' ', searchIn }))).toBe(keyOf(NOTHING));
  const keys = [null, searchIn, { path: 'size' }, { key: 'colour' }];
  expect(new Set(keys.map((one) => keyOf(wanted({ search: 'red', searchIn: one })))).size).toBe(4);
  const isSame = (one: Partial<Wanted>, other: Partial<Wanted>) => isSameSearch(wanted(one), wanted(other));
  expect(isSame({ search: 'red', searchIn }, { search: 'red', searchIn: { path: 'colour' } })).toBe(true);
  expect(isSame({ search: 'red', searchIn }, { search: 'red' })).toBe(false);
  expect(isSame({ search: ' ', searchIn }, {})).toBe(true);
});
