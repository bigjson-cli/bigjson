// Which files are in view, and what a click on the list of files makes of it (design of the
// simple view, section 7). No DOM, no requests.
import type { FileId } from './protocol/index.ts';

export interface Chosen {
  /** Never empty while a file is open; in the order of the list. */
  readonly files: readonly FileId[];
  /** What was in view before one file, or all of them, were chosen: the same click leads back. */
  readonly before: readonly FileId[] | null;
  /** From here a click with Shift counts. */
  readonly last: FileId | null;
}

/** The open files in the order of the list. One that is an object is looked at on its own. */
export interface Listed {
  readonly id: FileId;
  readonly isList: boolean;
}

export const NONE: Chosen = { files: [], before: null, last: null };

const joinable = (listed: readonly Listed[]) => listed.filter(({ isList }) => isList).map(({ id }) => id);
const inOrder = (listed: readonly Listed[], files: ReadonlySet<FileId>) =>
  joinable(listed).filter((id) => files.has(id));
const areSame = (some: readonly FileId[], others: readonly FileId[]) =>
  some.length === others.length && some.every((id, at) => id === others[at]);

/** A click that changes nothing is the last one, too. */
export const touched = (now: Chosen, id: FileId): Chosen => (now.last === id ? now : { ...now, last: id });

/** Whether there is a choice: at least two files can be in view together. */
export const canJoin = (listed: readonly Listed[]) => joinable(listed).length > 1;

/** What the box of `All files` shows; `mixed` with several files that are not all. */
export function allInView({ files }: Chosen, listed: readonly Listed[]): boolean | 'mixed' {
  const all = joinable(listed);
  if (all.length > 0 && areSame(all, files)) return true;
  return files.length > 1 && 'mixed';
}

/** A click on the name of a file. */
export function viewOnly(now: Chosen, id: FileId): Chosen {
  const isAlone = now.files.length === 1 && now.files[0] === id;
  if (isAlone) return now.before ? { files: now.before, before: null, last: id } : touched(now, id);
  return { files: [id], before: now.files.length > 0 ? now.files : null, last: id };
}

/** The box of a file. `null`: it is the last one in view, or it is no list. */
export function toggle(now: Chosen, id: FileId, listed: readonly Listed[]): Chosen | null {
  if (!joinable(listed).includes(id)) return null;
  const files = new Set(now.files);
  if (!files.delete(id)) files.add(id);
  const next = inOrder(listed, files);
  return next.length === 0 ? null : { files: next, before: null, last: id };
}

/** `All files`. Without a way back it leads to the file that was clicked last. */
export function viewAll(now: Chosen, listed: readonly Listed[]): Chosen {
  const all = joinable(listed);
  if (all.length === 0) return now;
  if (!areSame(all, now.files))
    return { ...now, files: all, before: now.files.length > 0 ? now.files : null };
  const one = now.last !== null && all.includes(now.last) ? now.last : (all[0] as FileId);
  const files = now.before ?? [one];
  return areSame(files, all) ? now : { ...now, files, before: null };
}

/** A click with Shift. The start of the range stays where it is. */
export function viewRange(now: Chosen, id: FileId, listed: readonly Listed[]): Chosen {
  const last = now.last ?? id;
  const at = (one: FileId) => listed.findIndex((file) => file.id === one);
  const [from, to] = [at(last), at(id)].toSorted((a, b) => a - b) as [number, number];
  const range = listed.slice(Math.max(0, from), to + 1).map((file) => file.id);
  const files = inOrder(listed, new Set([...now.files, ...range]));
  return files.length === 0 || areSame(files, now.files) ? now : { files, before: null, last };
}

/** Files were opened or closed. What is left in view stays; when nothing is, `next` comes. */
export function listChanged(now: Chosen, listed: readonly Listed[], next: FileId | null): Chosen {
  // A file can have become one object, which stands beside no other.
  const left = (ids: readonly FileId[]): readonly FileId[] => {
    const known = listed.filter(({ id }) => ids.includes(id));
    const lists = joinable(known);
    return lists.length > 0 ? lists : known.slice(0, 1).map(({ id }) => id);
  };
  const files = left(now.files);
  if (files.length === 0) return next === null ? NONE : { files: [next], before: null, last: next };
  const before = left(now.before ?? []);
  const last = listed.some(({ id }) => id === now.last) ? now.last : null;
  return { files, before: before.length === 0 || areSame(before, files) ? null : before, last };
}
