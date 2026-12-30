// The lists at the right of the filter popup: `Suggested`, `Recent` and `Syntax`.
import { formatCount, formatPercent } from './format.ts';
import type { HistoryEntry, ProfileGetAnswer, Suggestion, SuggestionGroup } from './protocol/index.ts';
import type { Text } from './text.ts';
import * as suggested from './texts/suggestions.ts';

/** So many conditions are listed. A wide file can have far more. */
const LISTED = 1_000;

/** The headings, in the order in which the groups are offered. */
const GROUPS: [SuggestionGroup, Text][] = [
  ['values', suggested.values],
  ['missing', suggested.missingFields],
  ['types', suggested.typeOutliers],
  ['formats', suggested.formatOutliers],
  ['numbers', suggested.numbers],
  ['empties', suggested.nullsAndEmpties],
  ['broken', suggested.brokenLines],
  ['large', suggested.largeRecords],
];

/**
 * How many records a condition matches, for reading: a percentage, or a count when the share
 * is tiny. `≈` unless the sample holds every record and the condition does not rest on an
 * estimated number.
 */
export function shareWriter(profile: ProfileGetAnswer, total: number): (suggestion: Suggestion) => string {
  const estimated = new Set(profile.fields.filter((f) => f.numbers?.estimated).map((f) => f.path));
  return ({ group, text, share, field }) => {
    // `path > p95`: the sample is whole, but its p95 is not.
    const rests = group === 'numbers' && field !== null && estimated.has(field);
    const exact = profile.whole && !(rests && text.startsWith(`${field} > `));
    const written =
      share < 0.001 ? formatCount(Math.max(1, Math.round(share * total))) : formatPercent(share);
    return exact ? written : `≈${written}`;
  };
}

/**
 * The conditions of each group that are listed. When there are too many, the small groups
 * stay whole and the large ones share the rest.
 */
export function byGroup(all: readonly Suggestion[]): [Text, Suggestion[]][] {
  const groups = GROUPS.map(([group, title]) => ({
    title,
    items: all.filter((suggestion) => suggestion.group === group),
  })).filter(({ items }) => items.length > 0);
  let room = LISTED;
  let left = groups.length;
  const takes = new Map<string, number>();
  for (const { title, items } of [...groups].sort((a, b) => a.items.length - b.items.length)) {
    const take = Math.min(items.length, Math.floor(room / left));
    takes.set(title, take);
    room -= take;
    left -= 1;
  }
  return groups.map(({ title, items }) => [title, items.slice(0, takes.get(title))]);
}

/** `starred`: `null` for a filter that is not in the history, which has no star. */
export interface Recent {
  readonly text: string;
  readonly starred: boolean | null;
}

/** The applied filter first, then those with a star, then the others: each half newest first. */
export function recentEntries(history: readonly HistoryEntry[], applied: string): Recent[] {
  const sorted: Recent[] = [...history].sort((a, b) => Number(b.starred) - Number(a.starred));
  if (!applied) return sorted;
  const at = sorted.findIndex(({ text }) => text === applied);
  const [first] = at < 0 ? [{ text: applied, starred: null }] : sorted.splice(at, 1);
  return [first as Recent, ...sorted];
}
