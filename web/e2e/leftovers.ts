// The folders of large files that earlier runs have left behind. No Playwright here, so
// that `test/e2e-leftovers.test.ts` can test it.
import { lstatSync, readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';

/** What the names of these folders start with. */
export const LEFTOVER = 'bigjson-e2e-';
/** One that is younger can belong to a run that is still going on. */
export const LEFTOVER_AGE = 60 * 60 * 1_000;

/** Deletes those that lie directly in `folder`. A link of that name stays, and so does its target. */
export function removeLeftovers(folder: string, now = Date.now()): void {
  for (const name of readdirSync(folder)) {
    if (!name.startsWith(LEFTOVER)) continue;
    const path = join(folder, name);
    try {
      const facts = lstatSync(path);
      if (facts.isDirectory() && now - facts.mtimeMs > LEFTOVER_AGE) rmSync(path, { recursive: true });
    } catch {
      // Another run was faster, or it is somebody else's.
    }
  }
}
