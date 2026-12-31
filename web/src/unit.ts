// In what the place in a list is counted: lines in a short one, bytes in every other. It is decided
// by the length of the list alone, and not by what the page has read of it, or where the user was.

interface Decided {
  /** Another list of the same owner has another name, such as under another filter. */
  readonly of: string;
  readonly isShort: boolean;
  /** The records that it had when that was known last. */
  readonly total: number;
}

const decided = new WeakMap<object, Decided>();

/**
 * The records of a list that is short, else `null`. While its length is not known, as after an edit
 * under a filter or while the file is read again, what was decided last holds.
 *
 * @param owner  who has the list: what was decided goes with it
 * @param total  how many records it has; `null`: nobody knows now
 * @param most   so many a short one has at most. One that was longer has to lose half of that before it
 *               is short again, so that nothing goes back and forth around the limit
 */
export function shortLength(owner: object, of: string, total: number | null, most: number): number | null {
  const known = decided.get(owner);
  let last = known?.of === of ? known : undefined;
  if (total !== null) {
    const isShort = total <= (last?.isShort === false ? most / 2 : most);
    last = { of, isShort, total };
    decided.set(owner, last);
  }
  return last?.isShort ? last.total : null;
}
