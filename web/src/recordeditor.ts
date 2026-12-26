// The JSON editor in place of a record, or as a new one, and the field for a new name.
import type { LineRef } from './files.ts';
import type { ValuePath } from './protocol/index.ts';
import type { Session } from './session.ts';

export interface RecordEditor {
  /** Asks for the text of the record, then opens on it. */
  open(line: LineRef): void;
  /** Opens a new record. With `before` it goes in front of the first one. */
  insert(line: LineRef | null, before: boolean): void;
  /** The element for a line of the kind `editor`. The same one as long as the editor is open. */
  element(): HTMLElement;
  /** Asks for the new name of a member, beside its line. */
  rename(line: LineRef, path: ValuePath): void;
}

export function mountRecordEditor(_session: Session): RecordEditor {
  const element = document.createElement('div');
  return { open: () => {}, insert: () => {}, element: () => element, rename: () => {} };
}
