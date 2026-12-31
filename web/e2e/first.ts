// Puts a file that several workers can make at the same time in its place. No Playwright here,
// so that `test/e2e-first.test.ts` can test it.
import { linkSync, rmSync } from 'node:fs';

/**
 * Gives the finished file `half` the name `path`, and takes away the name `half`. When another
 * worker was faster, its file stays: a program can have it open already, and would say that the
 * file has changed.
 */
export function putFirst(half: string, path: string): void {
  try {
    linkSync(half, path);
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error;
  } finally {
    rmSync(half);
  }
}
