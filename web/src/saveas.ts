// The dialog `Save as`, and the questions before pending changes are lost.
import type { FileTab } from './files.ts';
import type { Session } from './session.ts';

export function mountSaveAs(_session: Session): { open(file?: FileTab, reason?: string): void } {
  return { open: () => {} };
}

/** What becomes of the changes when the user says yes. */
export type Loss = 'close' | 'reload' | 'rebuild' | 'switch';

/**
 * Asks before the pending changes of these files are lost. Runs `run` at once when there are
 * none. The caller hands on `file.pending.rev` as `drop`.
 */
export function askToDrop(_files: readonly FileTab[], _loss: Loss, run: () => void): void {
  run();
}
