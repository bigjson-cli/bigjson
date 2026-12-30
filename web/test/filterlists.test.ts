import { describe, expect, it } from 'vitest';
import { cardPlace } from '../src/filterhelp.ts';
import { byGroup, recentEntries, shareWriter } from '../src/filterlists.ts';
import type { ProfileGetAnswer, Suggestion, SuggestionGroup } from '../src/protocol/index.ts';

const suggestion = (group: SuggestionGroup, text: string, share = 0.5): Suggestion => ({
  group,
  text,
  share,
  field: 'a',
});

describe('recent replaces', () => {
  const entries = [
    { text: 'c', starred: false },
    { text: 'b', starred: true },
    { text: 'a', starred: false },
  ];

  it('the applied filter is first, then the starred ones, then the rest', () => {
    expect(recentEntries(entries, 'a').map(({ text }) => text)).toEqual(['a', 'b', 'c']);
  });

  it('an applied filter that is not in the history is first and has no star', () => {
    const [first] = recentEntries(entries, 'x == 1');
    expect(first).toEqual({ text: 'x == 1', starred: null });
  });

  it('without an applied filter nothing is added', () => {
    expect(recentEntries(entries, '')).toHaveLength(3);
  });
});

describe('a thousand suggestions', () => {
  it('lists 1,000 and keeps small groups whole', () => {
    const many = [
      ...Array.from({ length: 1500 }, (_, i) => suggestion('values', `a == ${i}`)),
      suggestion('broken', '$valid == false'),
    ];
    const groups = byGroup(many);
    expect(groups.map(([, items]) => items.length)).toEqual([999, 1]);
  });
});

describe('the share', () => {
  const profile: ProfileGetAnswer = { fields: [], suggestions: [], sampled: 10, whole: false };

  it('is a percentage, estimated unless the sample holds all', () => {
    const write = shareWriter(profile, 100);
    expect(write(suggestion('values', 'a', 0.5))).toBe('≈50%');
    expect(shareWriter({ ...profile, whole: true }, 100)(suggestion('values', 'a', 0.5))).toBe('50%');
  });
});

describe('the card', () => {
  const size = { width: 360, height: 300 };
  const inside = (window: { width: number; height: number }, place: { left: number; top: number }) => {
    expect(place.left).toBeGreaterThanOrEqual(8);
    expect(place.left + Math.min(size.width, window.width - 16)).toBeLessThanOrEqual(window.width - 8);
    expect(place.top).toBeGreaterThanOrEqual(8);
    expect(place.top + size.height).toBeLessThanOrEqual(window.height - 8);
  };

  it('stands left of the list in a wide window', () => {
    const window = { width: 1280, height: 800 };
    const list = { left: 952, right: 1272, top: 120, bottom: 560, width: 320 };
    const place = cardPlace({ ...list, top: 400, bottom: 426 }, list, size, window);
    expect(place.left).toBe(list.left - size.width - 8);
    expect(place.top).toBe(392);
    inside(window, place);
  });

  it('stands at the right end of the line when the list is wide', () => {
    const window = { width: 700, height: 800 };
    const list = { left: 8, right: 692, top: 400, bottom: 800, width: 684 };
    const place = cardPlace({ ...list, top: 700, bottom: 726 }, list, size, window);
    expect(place.left).toBe(list.right - size.width - 24);
    inside(window, place);
  });

  it.each([100, 700])('stands below or above the line in a very narrow window (top %i)', (top) => {
    const window = { width: 390, height: 800 };
    const list = { left: 8, right: 382, top: 60, bottom: 790, width: 374 };
    const place = cardPlace({ ...list, top, bottom: top + 40 }, list, size, window);
    expect(place.top).toBe(top === 100 ? top + 44 : top - size.height - 4);
    inside(window, place);
  });

  it('does not leave the window when the line is at its edge', () => {
    const window = { width: 390, height: 800 };
    const list = { left: 8, right: 382, top: 60, bottom: 790, width: 374 };
    const place = cardPlace({ ...list, left: 300, top: 100, bottom: 140 }, list, size, window);
    expect(place.left).toBe(window.width - size.width - 8);
  });

  it('does not stand left of the list in a window of 700, also when there is room', () => {
    const window = { width: 700, height: 800 };
    const list = { left: 380, right: 692, top: 60, bottom: 790, width: 312 };
    const place = cardPlace({ ...list, top: 100, bottom: 126 }, list, size, window);
    expect(place.top).toBe(130);
    inside(window, place);
  });
});
