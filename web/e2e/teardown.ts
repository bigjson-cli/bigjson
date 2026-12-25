// After the last test of the last browser.
import { rmSync } from 'node:fs';
import { LARGE_FOLDER } from './program.ts';

export default function removeLargeFile(): void {
  const folder = process.env[LARGE_FOLDER];
  if (folder) rmSync(folder, { recursive: true, force: true });
}
