// Editing in the rows: a value in place, a record as JSON, and what the row actions do with
// whole records.
import type { LineRef } from './files.ts';
import type { ValuePath } from './protocol/index.ts';
import type { RecordEditor } from './recordeditor.ts';
import type { Session } from './session.ts';

export interface Editing {
  /**
   * Ends an edit that is open in a row, as `Enter` does. Resolves when the server has the
   * change. `false`: the text is not valid, or was refused, so nothing may be saved now.
   */
  commit(): Promise<boolean>;
  /** `Enter`, a double-click, or `Edit`: a scalar in place, everything else as JSON. */
  edit(line: LineRef, path: ValuePath): void;
  editRecord(line: LineRef): void;
  insertBelow(line: LineRef): void;
  insertAbove(line: LineRef): void;
  duplicate(line: LineRef): void;
  rename(line: LineRef, path: ValuePath): void;
  remove(line: LineRef): void;
  restore(line: LineRef): void;
}

/** What the data view and the row actions ask `Session.editors` for. */
export interface Editors {
  readonly editing: Editing;
  readonly editor: RecordEditor;
}

export function mountEditing(_session: Session, _editor: RecordEditor): Editing {
  const nothing = () => {};
  return {
    commit: () => Promise.resolve(true),
    ...{ edit: nothing, editRecord: nothing, insertBelow: nothing, insertAbove: nothing },
    ...{ duplicate: nothing, rename: nothing, remove: nothing, restore: nothing },
  };
}
