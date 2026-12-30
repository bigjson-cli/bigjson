// Several files in view as one list, with the real program: the records one file after the other,
// what the page says of them, and what happens when one of the files is replaced.
import { renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import * as banners from '../src/texts/banners.ts';
import * as editing from '../src/texts/editing.ts';
import * as inView from '../src/texts/files_in_view.ts';
import * as records from '../src/texts/records.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { applyFilter, expect, test } from './page.ts';

const NAMES = ['a.jsonl', 'b.jsonl', 'c.jsonl'];
const textOf = (name: string, count: number, from = 0): string =>
  Array.from({ length: count }, (_, at) => `${JSON.stringify({ n: from + at, of: name })}\n`).join('');

test('shows the records of all files as one list', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const files = NAMES.map((name) => {
    const path = join(folder, name);
    writeFileSync(path, textOf(name, 2_000));
    return path;
  });
  const program = await run({ files });
  await page.goto(program.url);
  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  const viewport = page.locator('#viewport');
  const rows = viewport.locator('.flow .row');
  const position = page.locator('#st-position');
  await expect(rows.first()).toContainText('"of":"a.jsonl"');
  await expect(position).toHaveText(inView.recordOf('a.jsonl', 1));

  // To the end of the last file, and over the border between two files.
  await viewport.focus();
  await page.keyboard.press('End');
  await expect(rows.last()).toContainText('{"n":1999,"of":"c.jsonl"}');
  await applyFilter(page, 'n >= 1993');
  await expect(page.locator('#search-count')).toHaveText(viewBar.matched(21, 21 / 6_000));
  await page.keyboard.press('Home');
  await expect(rows).toHaveCount(21);
  const borders = viewport.locator('.row.file-start');
  await expect(borders).toHaveCount(2);
  await expect(borders.first()).toContainText('{"n":1993,"of":"b.jsonl"}');
  await borders.first().hover();
  await expect(position).toHaveText(inView.recordOf('b.jsonl', 1_994));

  // Nothing is changed here yet, and the page says why.
  await borders.first().locator('[data-path=\'["n"]\']').last().dblclick();
  await expect(page.getByText(editing.oneFileToEdit)).toBeVisible();
  await expect(viewport.locator('.value-input')).toHaveCount(0);

  // Another file takes the place of the second one.
  const next = join(folder, 'next');
  writeFileSync(next, textOf('new', 5, 5_000));
  renameSync(next, files[1] as string);
  const banner = page.locator('.banner.disk');
  await expect(banner).toContainText('b.jsonl');
  await expect(banner).toContainText(banners.changed);
  await banner.getByRole('button', { name: banners.reload }).click();
  await expect(rows).toHaveCount(19);
  await expect(borders.first()).toContainText('{"n":5000,"of":"new"}');
  await expect(banner).toBeHidden();

  await applyFilter(page, 'n < 0');
  await expect(viewport).toContainText(viewBar.noMatchInFiles(3));
  await expect(viewport.getByText(records.searching)).toHaveCount(0);
});
