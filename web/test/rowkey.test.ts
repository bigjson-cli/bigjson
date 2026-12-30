import { expect, it } from 'vitest';
import { placeBehind, rowKey, splitKey } from '../src/rowkey.ts';

it('a key has the file and the record', () => {
  expect(rowKey({ key: '7' }, '8421376+2')).toBe('7/8421376+2');
  expect(splitKey('7/8421376+2')).toEqual({ file: '7', id: '8421376+2' });
});

it('a row without a record has a file all the same', () => {
  expect(splitKey(rowKey({ key: '7' }, ''))).toEqual({ file: '7', id: '' });
});

it('an id alone has no file', () => {
  expect(splitKey('12')).toEqual({ file: '', id: '12' });
  expect(splitKey('')).toEqual({ file: '', id: '' });
});

it('the list goes on behind a file that is taken out', () => {
  const before = ['a', 'b', 'c', 'd'];
  expect(placeBehind('b', before, ['a', 'c', 'd'])).toBe(1);
  // The next one has gone too, and the others stand in another order.
  expect(placeBehind('b', before, ['d', 'x', 'a'])).toBe(0);
  expect(placeBehind('d', before, ['a', 'b', 'c'])).toBe(3);
  expect(placeBehind('b', before, ['a'])).toBe(1);
  expect(placeBehind('a', before, [])).toBe(0);
});
