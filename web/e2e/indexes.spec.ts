// Indexes on fields with the real program, on a file that is large enough for them.
import { appendFileSync, copyFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import { applyFilter, count, dialog, expect, matches, openPage, pickSession, saveAs, test } from './page.ts';
import { large, type Program } from './program.ts';

const IN_SESSION = ['--session', 'work'];
/** Two ways to ask the same: the program keeps what it has found for a text. */
const IS_ERROR = 'level == "error"';
const IS_ERROR_TOO = 'level in ["error"]';

const drawer = (page: Page) => page.locator('#drawer');
const state = (page: Page, field: string) =>
  drawer(page).locator('.idx-row').filter({ hasText: field }).locator('.idx-state');
const fromIndex = (page: Page) => page.locator('#st-from-index');

/** The files with the values of indexed fields, in all sessions, and when each was written. */
function indexFiles(program: Program): string[] {
  const sessions = join(program.data, 'sessions');
  const names = readdirSync(sessions, { recursive: true, encoding: 'utf8' });
  const files = names.filter((name) => name.endsWith('.data')).sort();
  return files.map((name) => `${name} ${statSync(join(sessions, name)).mtimeMs}`);
}

/** The records of the file on the screen are all found. */
const indexed = (page: Page) =>
  expect(page.locator('#files .file .info').first()).toHaveText(/^JSONL · [\d,]+ records/);

/** Indexes a field by keyboard, and waits until it is ready. */
async function indexField(page: Page, field: string): Promise<void> {
  await page.locator('#viewport').focus();
  await page.keyboard.press('i');
  await expect(page.getByRole('combobox', { name: 'Field to index' })).toBeFocused();
  await page.keyboard.type(field);
  await page.keyboard.press('Enter');
  await expect(state(page, field)).toHaveText(/^ready · /);
}

test('indexes a field and uses it', async ({ page, run }) => {
  await openPage(page, await run({ args: IN_SESSION, files: [large()] }));
  await indexed(page);
  await applyFilter(page, IS_ERROR);
  const before = await matches(page);
  expect(before).toBeGreaterThan(10_000);
  await expect(fromIndex(page)).toBeHidden();

  await indexField(page, 'level');
  await expect(drawer(page).locator('.idx-usage')).toHaveText(/^[\d.]+ [KM]B of 50 GB used$/);
  await page.keyboard.press('Escape');
  await expect(drawer(page)).toBeHidden();
  await applyFilter(page, IS_ERROR_TOO);
  await expect(fromIndex(page)).toHaveText('· index');
  expect(await matches(page)).toBe(before);
  await expect(fromIndex(page)).toHaveAttribute('title', 'Answered from the index on level');
});

test('keeps an index over a new start', async ({ page, run }) => {
  const first = await run({ args: IN_SESSION, files: [large()] });
  await openPage(page, first);
  await indexed(page);
  await indexField(page, 'level');
  await page.keyboard.press('Escape');
  await applyFilter(page, IS_ERROR);
  await expect(fromIndex(page)).toHaveText('· index');
  const before = await matches(page);
  await first.stop();
  const files = indexFiles(first);
  expect(files.length).toBeGreaterThan(0);

  const second = await run({ args: IN_SESSION });
  await openPage(page, second);
  await applyFilter(page, IS_ERROR_TOO);
  await expect(fromIndex(page)).toHaveText('· index');
  expect(await matches(page)).toBe(before);
  await page.locator('#viewport').focus();
  await page.keyboard.press('i');
  await expect(state(page, 'level')).toHaveText(/^ready · /);
  // This file is small enough to be indexed anew before anybody looks. It was not.
  expect(indexFiles(second)).toEqual(files);
});

test('follows a growing file with an index', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('growing.jsonl');
  copyFileSync(large(), path);
  try {
    await openPage(page, await run({ args: IN_SESSION, files: [path] }));
    await indexed(page);
    await indexField(page, 'level');
    await page.keyboard.press('Escape');
    await applyFilter(page, IS_ERROR);
    await expect(fromIndex(page)).toHaveText('· index');
    let expected = await matches(page);
    for (const lines of [1, 3]) {
      const more = ['{"level":"error"}', '{"level":"info"}', 'not JSON'].join('\n');
      appendFileSync(path, `${more}\n`.repeat(lines));
      expected += lines;
      await expect(count(page)).toContainText(`${expected.toLocaleString('en-US')} match`);
      await expect(fromIndex(page)).toHaveText('· index');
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
