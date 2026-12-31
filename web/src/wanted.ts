// What narrows the list on the screen: search, filter and schema check, joined with `and`. One of
// them for all files in view, and one for each list inside of a file.
import type { SearchIn, StageFilter, ViewSpec } from './protocol/index.ts';
import { isSameField } from './searchfield.ts';

/** What a schema check adds to a spec. `Check` of `schemacheck.ts` gives it. */
export type CheckSpec = Omit<Extract<ViewSpec, { mode: 'schema' }>, 'mode' | 'within'>;

/** What is looked for, and where. */
export interface Search {
  /** As it was typed. Blanks are looked for too, unless there is nothing else. */
  readonly search: string;
  /** The one field that it looks in. Absent or `null`: everywhere. */
  readonly searchIn?: SearchIn | null;
}

export interface Wanted extends Search {
  /** Trimmed. Empty: none. */
  readonly filter: string;
  /** `null`: it is off, or its schema is not known yet. */
  readonly check: CheckSpec | null;
}

export const NOTHING: Wanted = { search: '', filter: '', check: null };

/** Blanks alone are no search, whatever field they are for. */
export const isSameSearch = (one: Search, other: Search): boolean =>
  one.search.trim() === '' && other.search.trim() === ''
    ? true
    : one.search === other.search && isSameField(one.searchIn ?? null, other.searchIn ?? null);

/** The records that pass all of it. `null`: every record. */
export function specOf({ search, searchIn, filter, check }: Wanted): ViewSpec | null {
  const link = { text: search, search: true, ...(searchIn && { in: searchIn }) };
  const found: StageFilter[] = search.trim() ? [link] : [];
  if (check) {
    const within = filter ? [...found, { text: filter }] : found;
    return { mode: 'schema', ...check, ...(within.length > 0 && { within }) };
  }
  if (!filter && found.length === 0) return null;
  return { mode: 'filter', text: filter, ...(found.length > 0 && { within: found }) };
}

/** By which a count is known: the same key has the same records in a file that is the same. */
export const keyOf = (wanted: Wanted): string => JSON.stringify(specOf(wanted));
