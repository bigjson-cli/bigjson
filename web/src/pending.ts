// The pending bar below the records, and the drawer `Changes`.
import type { Drawers } from './drawers.ts';
import type { FileTab } from './files.ts';
import type { Session } from './session.ts';

export interface PendingActions {
  /**
   * Opens the dialog `Save as`, with the reason why Save cannot do it, if there is one. Without
   * `file` it is for the one on the screen; a save can fail when that is another one.
   */
  saveAs(reason?: string, file?: FileTab): void;
  /** The drawer `Changes` is one of its panels. */
  readonly drawers: Drawers;
  /** Before a save: `Editing.commit`. With `false` nothing is saved. */
  commit(): Promise<boolean>;
}

/** `save`: the key, the button of the bar and that of the drawer. */
export function mountPending(_session: Session, _actions: PendingActions): { save(): void } {
  return { save: () => {} };
}
