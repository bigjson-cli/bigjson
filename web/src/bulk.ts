import type { Session } from './session.ts';

/** The dialog "Export matching records", and its button `#bulk-edit`. Package 2e. */
export function mountExport(_session: Session): { open(): void } {
  return { open() {} };
}
