import { describe, expect, it } from 'vitest';
import * as preview from '../../design/mockup/js/format.js';
import * as ours from '../src/format.ts';

describe('numbers from the file keep their digits', () => {
  it.each([
    ['9007199254740993', '9,007,199,254,740,993'],
    ['-1234567', '-1,234,567'],
    ['1234.5678', '1,234.5678'],
    ['12', '12'],
    ['0.0001234', '0.0001234'],
    ['1e400', '1e400'],
    ['1234E+5', '1,234E+5'],
  ])('%s', (text, shown) => {
    expect(ours.formatNumber(text)).toBe(shown);
  });
});

it('the other texts are those of the preview', () => {
  for (const share of [0, 0.00001, 0.0312, 0.5, 0.99999, 1]) {
    expect(ours.formatPercent(share)).toBe(preview.formatPercent(share));
    expect(ours.formatPercent(share, 2)).toBe(preview.formatPercent(share, 2));
    expect(ours.formatShare(share)).toBe(preview.formatShare(share));
    expect(ours.formatEstimate(share, 12_345)).toBe(preview.formatEstimate(share, 12_345));
  }
  for (const value of [0, 1, 999, 1000, 99_950, 1_234_567, 412e9, 5e16]) {
    expect(ours.formatCount(value)).toBe(preview.formatCount(value));
    // Without a decimal that is 0: package l6b.
    expect(ours.formatBytes(value)).toBe(preview.formatBytes(value).replace('.0 ', ' '));
    expect(ours.formatSeconds(value)).toBe(preview.formatSeconds(value));
    expect(ours.plural(value, 'key')).toBe(preview.plural(value, 'key'));
  }
  expect(ours.plural(2, 'entry', 'entries')).toBe('2 entries');
});

it('a percentage is written one way, without zeros at its end', () => {
  // "up to 2 decimals" (UI reference, section 5)
  expect([0.001, 0.031, 0.0312, 0.1, 0.5].map((share) => ours.formatPercent(share, 2))).toEqual([
    '0.1%',
    '3.1%',
    '3.12%',
    '10%',
    '50%',
  ]);
  expect(ours.formatPercent(0.1, 0)).toBe('10%');
});
