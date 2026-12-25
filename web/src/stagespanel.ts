// The stages of the container on the screen, as a tree in the sidebar.
import type { Session } from './session.ts';

/** The tree in the sidebar. */
export function mountStagesPanel(_session: Session): { focus(): void } {
  return { focus() {} };
}
