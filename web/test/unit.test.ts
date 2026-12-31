// The unit of the place in a list: only its length decides.
import { expect, it } from 'vitest';
import { shortLength } from '../src/unit.ts';

it('a list that grows past the limit goes over to bytes once', () => {
  const list = {};
  const short = (total: number | null) => shortLength(list, '', total, 400);
  expect(short(null)).toBeNull(); // nobody knows it yet
  expect([399, null, 400].map(short)).toEqual([399, 399, 400]);
  expect([401, 405, null, 398, 401, 201].map(short)).toEqual(Array(6).fill(null));
  // It is another list by now.
  expect([200, 390, null].map(short)).toEqual([200, 390, 390]);
});

it('under another filter it is another list', () => {
  const list = {};
  expect(shortLength(list, 'a', 1_000, 400)).toBeNull();
  expect(shortLength(list, 'b', null, 400)).toBeNull();
  expect(shortLength(list, 'b', 350, 400)).toBe(350);
  expect(shortLength(list, 'c', null, 400)).toBeNull();
  expect(shortLength({}, 'b', null, 400)).toBeNull();
});
