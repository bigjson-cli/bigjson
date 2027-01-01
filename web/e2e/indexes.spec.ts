// What the page does with indexes, with the real program, on a file that is large enough for those on
// fields. The page makes none and tells of none: these sessions have them from before.
import { appendFileSync, copyFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import { indexField } from './edits.ts';
import { applyFilter, count, dialog, expect, matches, openPage, pickSession, saveAs, test } from './page.ts';
import { large, type Program } from './program.ts';

const IN_SESSION = ['--session', 'work'];
/** Two ways to ask the same: the program keeps what it has found for a text. */
const IS_ERROR = 'level == "error"';
const IS_ERROR_TOO = 'level in ["error"]';

/** The files with the values of indexed fields, in all sessions, and when each was written. */
function indexFiles(program: Program): string[] {
  const sessions = join(program.data, 'sessions');
  const names = readdirSync(sessions, { recursive: true, encoding: 'utf8' });
  const files = names.filter((name) => name.endsWith('.data')).sort();
  return files.map((name) => `${name} ${statSync(join(sessions, name)).mtimeMs}`);
}

/** The records of the file on the screen are all found. */
const indexed = (page: Page) =>
  expect(page.locator('#files .file .info').first()).toHaveText(/^[\d,]+ records/);

/** What indexes have answered of the newest count that is done. */
function watchCounts(page: Page): { fromIndex: number | null } {
  const seen: { fromIndex: number | null } = { fromIndex: null };
  page.on('websocket', (socket) => {
    socket.on('framereceived', ({ payload }) => {
      if (typeof payload !== 'string') return;
      const message = JSON.parse(payload) as { ev?: string; done?: boolean; fromIndex?: number };
      if (message.ev === 'view.count' && message.done) seen.fromIndex = message.fromIndex ?? 0;
    });
  });
  return seen;
}

/** The page shows what it shows without an index on a field. */
async function tellsNothing(page: Page): Promise<void> {
  await expect(page.locator('#st-index')).toHaveText('indexed');
  await expect(page.locator('#st-filter')).not.toContainText(/index/i);
  await expect(page.locator('#st-filter').getByRole('button')).toHaveCount(0);
  await expect(page.locator('#files')).not.toContainText(/index/i);
  await page.locator('#viewport').focus();
  await page.keyboard.press('i');
  await expect(page.locator('#drawer')).toBeHidden();
}

test('an index on a field from before is used over a new start', async ({ page, run }) => {
  const counts = watchCounts(page);
  const first = await run({ args: IN_SESSION, files: [large()] });
  await openPage(page, first);
  await indexed(page);
  await applyFilter(page, IS_ERROR);
  const before = await matches(page);
  expect(before).toBeGreaterThan(10_000);
  expect(counts.fromIndex).toBe(0);
  await indexField(page, first, 'level');
  await applyFilter(page, IS_ERROR_TOO);
  expect(await matches(page)).toBe(before);
  expect(counts.fromIndex).toBeGreaterThan(0.5);
  await tellsNothing(page);
  await first.stop();
  const files = indexFiles(first);
  expect(files.length).toBeGreaterThan(0);

  counts.fromIndex = null;
  const second = await run({ args: IN_SESSION });
  await openPage(page, second);
  await applyFilter(page, IS_ERROR);
  expect(await matches(page)).toBe(before);
  expect(counts.fromIndex).toBeGreaterThan(0.5);
  await tellsNothing(page);
  // This file is small enough to be indexed anew before anybody looks. It was not.
  expect(indexFiles(second)).toEqual(files);
  // It goes with its file, and the question says so.
  await page.locator('#files .file').first().hover();
  await page.locator('#files .file .close').first().click();
  await expect(dialog(page, /^Remove .* from the session\?$/)).toContainText(
    /^.*Its index \([\d.]+ [KM]B\)/s,
  );
});

test('follows a growing file with an index', async ({ page, run }, testInfo) => {
  const counts = watchCounts(page);
  const path = testInfo.outputPath('growing.jsonl');
  copyFileSync(large(), path);
  try {
    const program = await run({ args: IN_SESSION, files: [path] });
    await openPage(page, program);
    await indexed(page);
    await indexField(page, program, 'level');
    await applyFilter(page, IS_ERROR);
    let expected = await matches(page);
    for (const lines of [1, 3]) {
      const more = ['{"level":"error"}', '{"level":"info"}', 'not JSON'].join('\n');
      appendFileSync(path, `${more}\n`.repeat(lines));
      expected += lines;
      await expect(count(page)).toContainText(`${expected.toLocaleString('en-US')} match`);
      expect(counts.fromIndex).toBeGreaterThan(0.5);
    }
  } finally {
    rmSync(path, { force: true });
  }
});

test('clears storage', async ({ page, run }) => {
  // Without a session the index of the records goes into the cache.
  const program = await run({ files: [large()] });
  await openPage(page, program);
  await indexed(page);
  await saveAs(page, 'work');
  await pickSession(page, 'Storage…');
  const storage = dialog(page, 'Storage');
  await expect(storage).toContainText('work');
  const label = storage.locator('.outside .label').filter({ hasText: 'Index cache of files' });
  const cache = label.locator('xpath=following-sibling::span[1]');
  const clear = label.locator('xpath=following-sibling::button[1]');
  await expect(cache).toHaveText(/^[1-9][\d.]* [KM]B$/);
  await clear.click();
  await expect(page.locator('.toast').filter({ hasText: /^Freed [\d.]+ [KM]B$/ })).toBeVisible();
  await expect(cache).toHaveText('0 B');
  await expect(clear).toBeDisabled();
  // The one of the session is no part of the cache.
  await expect(storage.locator('.stored').filter({ hasText: 'work' })).toContainText(/Indexes [\d.]+ [KM]B/);
});
