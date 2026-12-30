import { expect, it } from 'vitest';
import values from '../../crates/bigjson-text/tests/values.json' with { type: 'json' };
import { bytesApart, formatBytes, formatCount, formatPercent, formatSeconds, plural } from '../src/format.ts';

const FORMATS: Record<string, (value: number) => string> = {
  number: formatCount,
  bytes: formatBytes,
  seconds: formatSeconds,
  record: (value) => plural(value, 'record'),
  percent: (value) => formatPercent(value),
  percent0: (value) => formatPercent(value, 0),
  percent2: (value) => formatPercent(value, 2),
};

it('numbers are written as in the program', () => {
  for (const { format, value, text } of values) expect(FORMATS[format]?.(value), format).toBe(text);
});

// `a_unit_can_have_a_kept_name` in crates/bigjson-text-tools holds that `{n:match}` is this call.
it('a unit can have a name that a language keeps', () => {
  expect(plural(1, 'match', 'matches')).toBe('1 match');
  expect(plural(62, 'match', 'matches')).toBe('62 matches');
});

// The program has the same rows.
it('two sizes never read the same', () => {
  for (const [one, other, texts] of [
    [3_000_000, 1_048_576, ['3 MB', '1 MB']],
    [1_048_577, 1_048_576, ['1,048,577 B', '1,048,576 B']],
    [1_000, 999, ['1 KB', '999 B']],
    [1_048_576, 1_048_576, ['1 MB', '1 MB']],
  ] as const) {
    expect(bytesApart(one, other)).toEqual(texts);
  }
});
