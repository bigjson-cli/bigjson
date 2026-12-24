// The drawer `Indexes`, for the container on the screen. Package 2x-g fills it.
import type { FileTab } from './files.ts';
import type { Session } from './session.ts';

/** `add` opens the drawer and indexes fields. Without a session it asks for one first. */
export function mountIndexes(
  _session: Session,
  _to: { openStorage(): void; saveAs(): void },
): { open(): void; add(fields: readonly string[]): void } {
  return { open: () => {}, add: () => {} };
}

/** `Index this field`, `Indexed` or `Indexing 40%` for the field card. `null`: nothing. */
export function indexEntry(_session: Session, _path: string): HTMLElement | null {
  return null;
}

/** `indexing level 40%` for the row of a file. `null` when nothing is being built. */
export function buildingText(_session: Session, _file: FileTab): string | null {
  return null;
}
