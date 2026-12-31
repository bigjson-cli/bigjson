// The places in a list that is here as a whole, counted in lines.
import { expect, it } from 'vitest';
import { LineCount } from '../src/linecount.ts';

const count = () =>
  new LineCount([
    { id: 'a', lines: 1 },
    { id: 'b', lines: 5 },
    { id: 'c', lines: 1 },
  ]);

it('counts the lines above a place', () => {
  const lines = count();
  expect(lines.all).toBe(7);
  expect(lines.above('a', 0, 0)).toBe(0);
  expect(lines.above('b', 3, 0.5)).toBe(4.5);
  expect(lines.above('c', 0, 0)).toBe(6);
  expect(lines.above('x', 0, 0)).toBeNull();
});

it('finds the line at a place, and at the end the last one', () => {
  const lines = count();
  expect(lines.at(0)).toEqual({ id: 'a', index: 0, part: 0, share: 0 });
  expect(lines.at(4.5)).toEqual({ id: 'b', index: 3, part: 0.5, share: 0.7 });
  expect(lines.at(6)).toEqual({ id: 'c', index: 0, part: 0, share: 0 });
  expect(lines.at(99)).toMatchObject({ id: 'c', index: 0 });
  expect(lines.at(-1)).toMatchObject({ id: 'a', index: 0, part: 0 });
});

it('a tall line takes the room of several', () => {
  const lines = count();
  lines.tall = { id: 'b', index: 1, size: 11 };
  expect(lines.all).toBe(17);
  expect(lines.above('b', 1, 0.5)).toBe(2 + 5.5);
  expect(lines.above('b', 2, 0)).toBe(13);
  expect(lines.above('c', 0, 0)).toBe(16);
  for (const place of [0.5, 2, 7.5, 12.9, 13, 15.25, 16.5]) {
    const { id, index, part } = lines.at(place);
    expect(lines.above(id ?? '', index, part)).toBeCloseTo(place, 9);
  }
  expect(lines.at(7.5)).toMatchObject({ id: 'b', index: 1, part: 0.5 });
  // One of a record that has gone counts for nothing.
  lines.tall = { id: 'x', index: 0, size: 11 };
  expect(lines.all).toBe(7);
});

it('records that are not here have a place, too', () => {
  const lines = new LineCount([
    { id: null, lines: 10 },
    { id: 'a', lines: 3 },
    { id: null, lines: 2 },
  ]);
  expect([lines.all, lines.records]).toEqual([15, 13]);
  expect(lines.above('a', 1, 0)).toBe(11);
  expect(lines.at(4)).toMatchObject({ id: null, index: 4 });
  expect(lines.at(12)).toMatchObject({ id: 'a', index: 2 });
});

it('a list that has grown goes on, and another one does not', () => {
  const of = (...rows: (string | number)[]) =>
    new LineCount(
      rows.map((row) => (typeof row === 'number' ? { id: null, lines: row } : { id: row, lines: 1 })),
    );
  const old = of('a', 'b', 'c', 2);
  expect(of('a', 'b', 'c', 2).after(old)).toBe('same');
  for (const more of [of('a', 'b', 'c', 3), of('a', 'b', 'c', 'd', 'e'), of('a', 'b', 'x', 'c', 2)]) {
    expect(more.after(old)).toBe('more');
  }
  for (const other of [
    of('a', 'c', 2),
    of('x', 'a', 'b', 'c', 2),
    of('a', 'c', 'b', 2),
    of(1, 'a', 'b', 'c'),
  ]) {
    expect(other.after(old)).toBe('other');
  }
});

it('knows the lines that have come to a list, and which of them are above a record', () => {
  const of = (...rows: [string | null, number][]) =>
    new LineCount(rows.map(([id, lines]) => ({ id, lines })));
  const old = of(['a', 1], ['b', 4]);
  expect(of(['a', 1], ['b', 9]).addedTo(old, 'b')).toEqual({ all: 0, above: 0 });
  expect(of(['a', 1], ['b', 4], ['c', 3], [null, 2]).addedTo(old, 'b')).toEqual({ all: 5, above: 0 });
  // The first of two files has grown.
  expect(of(['a', 1], ['x', 3], ['b', 4], ['y', 2]).addedTo(old, 'b')).toEqual({ all: 5, above: 3 });
  // Two were missing, and are records now. One more has come.
  const gap = of(['a', 1], [null, 2]);
  expect(of(['a', 1], ['b', 1], ['c', 1]).addedTo(gap, 'a')).toEqual({ all: 0, above: 0 });
  expect(of(['a', 1], ['b', 1], ['c', 1], ['d', 1]).addedTo(gap, 'a').all).toBeCloseTo(1, 9);
});
