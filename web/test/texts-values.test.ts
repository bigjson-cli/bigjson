import { expect, it } from 'vitest';
import values from '../../crates/bigjson-text/tests/values.json' with { type: 'json' };
import { formatBytes, formatCount, formatPercent, formatSeconds, plural } from '../src/format.ts';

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
