// What narrows the list on the screen: search, filter and schema check, joined with `and`. One of
// them for all files in view, and one for each list inside of a file.
import type { ViewSpec } from './protocol/index.ts';

/** What a schema check adds to a spec. `Check` of `schemacheck.ts` gives it. */
export type CheckSpec = Omit<Extract<ViewSpec, { mode: 'schema' }>, 'mode' | 'within'>;

export interface Wanted {
  /** As it was typed. Blanks are looked for too, unless there is nothing else. */
  readonly search: string;
  /** Trimmed. Empty: none. */
  readonly filter: string;
  /** `null`: it is off, or its schema is not known yet. */
  readonly check: CheckSpec | null;
}

export const NOTHING: Wanted = { search: '', filter: '', check: null };

/** The records that pass all of it. `null`: every record. The search comes with its messages. */
export const specOf = ({ filter }: Wanted): ViewSpec | null =>
  filter ? { mode: 'filter', text: filter } : null;

/** By which a count is known: the same key has the same records in a file that is the same. */
export const keyOf = (wanted: Wanted): string => JSON.stringify(specOf(wanted));
