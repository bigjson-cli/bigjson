// The ways to open a file, what is kept between runs, and the end of the program.

import { existsSync, readdirSync, readFileSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import * as pending from '../src/texts/pending.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { expect, openPage, record, rows, test } from './page.ts';
import { generate } from './program.ts';

const LINES = '{"from":"a file of the test"}\n{"second":2}\n';

/** A folder of the test with one file in it, in which the program is started. */
async function folder(path: string, name: string): Promise<{ cwd: string; file: string }> {
  await mkdir(path, { recursive: true });
  const file = join(path, name);
  writeFileSync(file, LINES);
  // A whole second, so that the page and the file system name the same time.
  utimesSync(file, new Date('2026-05-04T10:00:00Z'), new Date('2026-05-04T10:00:00Z'));
  return { cwd: path, file };
}

/** Drops a file on the page, as a browser does: its name, size, time and bytes, and no path. */
async function drop(page: Page, name: string, content: string, modified: number): Promise<void> {
  await page.evaluate(
    ({ name, content, modified }) => {
      const data = new DataTransfer();
      data.items.add(new File([content], name, { lastModified: modified }));
      for (const type of ['dragenter', 'dragover', 'drop']) {
        window.dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true }));
      }
    },
    { name, content, modified },
  );
}

const copiesIn = (data: string): string[] => {
  const copies = join(data, 'data', 'cache', 'copies');
  return existsSync(copies) ? readdirSync(copies) : [];
};

test('opens by double click', async ({ page, run }, testInfo) => {
  const { cwd } = await folder(testInfo.outputPath('files'), 'chosen.jsonl');
  const program = await run({ cwd });
  await page.goto(program.url);
  await page.locator('#empty-open').click();
  await page.getByRole('option', { name: /chosen\.jsonl/ }).dblclick();
  await expect(record(page, '1')).toContainText('a file of the test');
  await expect(page.locator('#file-name')).toHaveText('chosen.jsonl');
  await expect(page.getByRole('dialog', { name: sidebar.openTitle })).toHaveCount(0);
});

test('opens a dropped file', async ({ page, run }, testInfo) => {
  const { cwd, file } = await folder(testInfo.outputPath('files'), 'dropped.jsonl');
  const program = await run({ cwd });
  await page.goto(program.url);
  await expect(page.locator('#empty')).toBeVisible();
  await drop(page, 'dropped.jsonl', LINES, statSync(file).mtimeMs);
  await expect(record(page, '1')).toContainText('a file of the test');
  await expect(page.locator('.top-path')).toContainText(join('files', 'dropped.jsonl'));
  expect(copiesIn(testInfo.outputPath('run'))).toEqual([]);
});

test('offers a copy', async ({ page, run }, testInfo) => {
  const program = await run();
  await page.goto(program.url);
  await expect(page.locator('#empty')).toBeVisible();
  await drop(page, 'nowhere.jsonl', '{"only":"in the browser"}\n', Date.UTC(2026, 0, 2));
  await page.getByRole('button', { name: /Open a copy/ }).click();
  await expect(record(page, '1')).toContainText('in the browser');
  await expect(page.locator('#file-name')).toHaveText('nowhere.jsonl');
  // The copy, the file with its name, and its lock as long as it is open.
  expect(copiesIn(testInfo.outputPath('run'))).toHaveLength(3);
});

test('keeps the settings', async ({ page, run }, testInfo) => {
  const path = generate('events.jsonl', { records: 2_000 });
  const first = await run({ files: [path] });
  await openPage(page, first);
  const theme = await page.locator('html').getAttribute('data-theme');
  const other = theme === 'dark' ? 'light' : 'dark';
  const wrap = page.getByRole('menuitemcheckbox', { name: viewBar.wrapLines });
  const depth = page.getByRole('menuitemradio', { name: '3' });
  await page.locator('#toggle-theme').click();
  await page.locator('#view-menu').click();
  await wrap.click();
  await depth.click();
  await expect(wrap).toHaveAttribute('aria-checked', 'true');
  await expect(depth).toHaveAttribute('aria-checked', 'true');

  const stored = join(testInfo.outputPath('run'), 'data', 'config', 'bigjson.json');
  await expect
    .poll(() => (existsSync(stored) ? JSON.parse(readFileSync(stored, 'utf8')) : null))
    .toMatchObject({ theme: other, wrap: true, depth: 3 });
  await first.stop();

  const second = await run({ files: [path] });
  // The theme is in the page before any script runs: nothing flashes.
  const response = await page.goto(second.url);
  expect(await response?.text()).toContain(`<html lang="en" data-theme="${other}">`);
  await expect(record(page, '1')).toBeVisible();
  await page.locator('#view-menu').click();
  await expect(wrap).toHaveAttribute('aria-checked', 'true');
  // Records open to that depth when they are opened. At the start none is.
  await expect(depth).toHaveAttribute('aria-checked', 'false');
  await page.keyboard.press('Escape');
  await record(page, '1').locator('.gut .fold').click();
  await expect(
    rows(page)
      .filter({ hasText: /^\s*"plan":/ })
      .first(),
  ).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-theme', other);
});

test('says that it stopped', async ({ page, run }) => {
  const program = await run({ files: [generate('events.jsonl', { records: 2_000 })] });
  await openPage(page, program);
  await program.stop();
  const banner = page.locator('.banner.connection');
  await expect(banner).toContainText('bigjson has stopped', { timeout: 7_000 });
  await expect(banner).toContainText('npx @bigjson/cli ');
});

test('the default link opens', async ({ page, run }) => {
  // The other tests take a port from the system. A user gets the first free one of the
  // range, and some ports are refused by browsers.
  const program = await run({ files: [generate('events.jsonl', { records: 2_000 })], port: null });
  await openPage(page, program);
});

test('a click beside a dialog gives the focus back', async ({ page, run }) => {
  const program = await run({ files: [generate('events.jsonl', { records: 2_000 })] });
  await openPage(page, program);
  const button = page.locator('#open-files');
  const dialog = page.getByRole('dialog', { name: sidebar.openTitle });
  await button.click();
  await expect(dialog).toBeVisible();
  // Beside it stand the records: the click is none on them.
  await page.mouse.click(1270, 400);
  await expect(dialog).toHaveCount(0);
  await expect(button).toBeFocused();
  await expect(page.locator('#viewport .row.current')).toHaveCount(0);
  // Text that is marked can end beside it.
  await button.click();
  const field = await dialog.getByRole('combobox', { name: pending.path }).boundingBox();
  if (!field) throw new Error('no field');
  await page.mouse.move(field.x + 20, field.y + field.height / 2);
  await page.mouse.down();
  await page.mouse.move(1270, 400);
  await page.mouse.up();
  await expect(dialog).toBeVisible();
});

test('a narrow window shows the names of the files, and the folder in which they are', async ({
  page,
  run,
}, testInfo) => {
  await page.setViewportSize({ width: 390, height: 800 });
  const { cwd } = await folder(
    testInfo.outputPath('files', 'a-folder-with-a-long-name', 'here'),
    'chosen.jsonl',
  );
  const program = await run({ cwd });
  await page.goto(program.url);
  await page.locator('#empty-open').click();
  const name = page.getByRole('option', { name: /chosen\.jsonl/ }).locator('.text');
  await expect(name).toBeVisible();
  // Not cut: its own text needs no more room than it has.
  expect(await name.evaluate((el) => [el.clientWidth > 60, el.scrollWidth - el.clientWidth])).toEqual([
    true,
    0,
  ]);
  // A folder has neither size nor date, and stands in one line, too.
  await page.locator('.browser-bar .crumbs button').nth(-2).click();
  const row = page.getByRole('option', { name: 'here' });
  const cells = await row.evaluate((el) =>
    [...el.children]
      .filter((one) => one.getClientRects().length > 0)
      .map((one) => one.getBoundingClientRect().top),
  );
  expect(cells).toHaveLength(3);
  expect(Math.max(...cells) - Math.min(...cells)).toBeLessThan(26);
  await row.click();
  const crumbs = page.locator('.browser-bar .crumbs');
  const last = crumbs.getByRole('button').last();
  await expect(last).toHaveText('here');
  await expect(last).toBeInViewport({ ratio: 0.95 });
  // The steps before it are still reached.
  await crumbs.getByRole('button').first().focus();
  await expect(crumbs.getByRole('button').first()).toBeInViewport({ ratio: 0.95 });
});
