// The dialog `Storage`: what sessions, indexes and copies take. Package 2x-f fills it.
import type { Session } from './session.ts';

export function mountStorage(_session: Session): { open(): void } {
  return { open: () => {} };
}
