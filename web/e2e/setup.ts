// Before the first test, and after the last one of the last browser.
import { rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { removeLeftovers } from './leftovers.ts';
import { LARGE_FOLDER } from './program.ts';

export default function setup(): () => void {
  // A run that was killed could not delete its file.
  removeLeftovers(tmpdir());
  return () => {
    const folder = process.env[LARGE_FOLDER];
    if (folder) rmSync(folder, { recursive: true, force: true });
  };
}
