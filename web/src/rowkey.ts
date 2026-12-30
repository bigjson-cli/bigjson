// The name of a row in a list of several files: the file, and the id of the record in it.
import type { RecordId } from './protocol/index.ts';

/** `7/8421376+2`. In a list of one file it is the id alone. An id has no `/`. */
export type RowKey = string;

export const rowKey = ({ key }: { key: string }, id: RecordId): RowKey => `${key}/${id}`;

export function splitKey(key: RowKey): { file: string; id: RecordId } {
  const at = key.indexOf('/');
  return { file: key.slice(0, Math.max(0, at)), id: key.slice(at + 1) };
}

/**
 * Where to go on when the file of a row is taken out of the list: the place in `now` of the first
 * file that stood behind it. After the last one it is the end of `now`.
 */
export function placeBehind(file: string, before: readonly string[], now: readonly string[]): number {
  const places = new Map(now.map((key, at) => [key, at]));
  const behind = before.slice(before.indexOf(file) + 1).find((key) => places.has(key));
  return behind === undefined ? now.length : (places.get(behind) as number);
}
