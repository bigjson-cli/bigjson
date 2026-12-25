// What earlier end-to-end runs have left in the temporary folder.
import { existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, it } from 'vitest';
import { LEFTOVER, LEFTOVER_AGE, removeLeftovers } from '../e2e/leftovers.ts';

it('only old folders of end-to-end runs are deleted', () => {
  const top = mkdtempSync(join(tmpdir(), 'bigjson-leftovers-'));
  try {
    const now = Date.now();
    const make = (name: string, age: number) => {
      const path = join(top, name);
      mkdirSync(path);
      writeFileSync(join(path, 'large.jsonl'), '1\n');
      const time = (now - age) / 1_000;
      utimesSync(path, time, time);
      return path;
    };
    const old = make(`${LEFTOVER}old`, LEFTOVER_AGE + 10_000);
    const young = make(`${LEFTOVER}young`, LEFTOVER_AGE - 10_000);
    const other = make('other', 2 * LEFTOVER_AGE);
    const link = join(top, `${LEFTOVER}link`);
    symlinkSync(other, link, 'junction');
    removeLeftovers(top, now);
    expect([old, young, other].map(existsSync)).toEqual([false, true, true]);
    // Two hours later the link is old, too.
    removeLeftovers(top, now + 2 * LEFTOVER_AGE);
    expect([young, link, join(other, 'large.jsonl')].map(existsSync)).toEqual([false, true, true]);
  } finally {
    rmSync(top, { recursive: true, force: true });
  }
});
