// The session button with its menu, and the dialogs of sessions. Package 2x-f fills it.
import type { Session } from './session.ts';

/** `open` shows all sessions, `saveAs` asks for a name and makes one from the open files. */
export function mountSessions(
  _session: Session,
  _to: { openStorage(): void },
  _signal: AbortSignal,
): { open(): void; saveAs(): void } {
  return { open: () => {}, saveAs: () => {} };
}
