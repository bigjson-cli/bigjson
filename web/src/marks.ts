import type { Highlight } from './protocol/index.ts';

/**
 * The parts of a text to mark for the plain texts, in order, without overlap.
 * Patterns are left out: they are never run on the page's own thread. Package 2e.
 */
export function marksIn(_text: string, _highlights: readonly Highlight[]): { start: number; end: number }[] {
  return [];
}
