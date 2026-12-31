// The file that two workers of the end-to-end tests make at the same time.
import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { putFirst } from '../e2e/first.ts';

let top: string;
beforeEach(() => {
  top = mkdtempSync(join(tmpdir(), 'bigjson-first-'));
});
afterEach(() => rmSync(top, { recursive: true, force: true }));

it('the first file gets the name', () => {
  const [half, path] = [join(top, 'a.jsonl.1'), join(top, 'a.jsonl')];
  writeFileSync(half, 'first\n');
  putFirst(half, path);
  expect(readFileSync(path, 'utf8')).toBe('first\n');
  expect(readdirSync(top)).toEqual(['a.jsonl']);
});

it('a file that is there already stays the same one', () => {
  const [half, path] = [join(top, 'a.jsonl.2'), join(top, 'a.jsonl')];
  writeFileSync(path, 'first\n');
  const before = statSync(path, { bigint: true });
  writeFileSync(half, 'second\n');
  putFirst(half, path);
  const after = statSync(path, { bigint: true });
  expect([after.ino, after.mtimeNs]).toEqual([before.ino, before.mtimeNs]);
  expect(readFileSync(path, 'utf8')).toBe('first\n');
  expect(readdirSync(top)).toEqual(['a.jsonl']);
});

it('any other fault is told', () => {
  const half = join(top, 'a.jsonl.3');
  writeFileSync(half, 'third\n');
  expect(() => putFirst(half, join(top, 'nowhere', 'a.jsonl'))).toThrow('ENOENT');
  expect(readdirSync(top)).toEqual([]);
});
