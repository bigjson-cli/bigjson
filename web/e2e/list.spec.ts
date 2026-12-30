// Several files in view as one list, with the real program: the records one file after the other,
// what the page says of them, and what happens when one of the files is replaced.
import { renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import * as banners from '../src/texts/banners.ts';
import * as editing from '../src/texts/editing.ts';
import * as inViewTexts from '../src/texts/files_in_view.ts';
import * as records from '../src/texts/records.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { applyFilter, count, expect, test } from './page.ts';
import { runExport } from './program.ts';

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
  await expect(page.locator('#file-name')).toHaveText(inViewTexts.allTitle(3));
  const viewport = page.locator('#viewport');
  const rows = viewport.locator('.flow .row');
  const position = page.locator('#st-position');
  await expect(rows.first()).toContainText('"of":"a.jsonl"');
  await expect(position).toHaveText(inViewTexts.recordOf('a.jsonl', 1));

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
  await expect(position).toHaveText(inViewTexts.recordOf('b.jsonl', 1_994));

  // Nothing is changed here yet, and the page says why.
  await borders.first().locator('[data-path=\'["n"]\']').last().dblclick();
  await expect(page.getByText(editing.oneFileToEdit)).toBeVisible();
  await expect(viewport.locator('.value-input')).toHaveCount(0);

  // Another file takes the place of the second one.
  const next = join(folder, 'next');
  writeFileSync(next, textOf('new', 5, 5_000));
  renameSync(next, files[1] as string);
  const banner = page.locator('.banner.disk');
  await expect(banner).toContainText(banners.changed('b.jsonl'));
  await banner.getByRole('button', { name: banners.reload }).click();
  await expect(rows).toHaveCount(19);
  await expect(borders.first()).toContainText('{"n":5000,"of":"new"}');
  await expect(banner).toBeHidden();

  await applyFilter(page, 'n < 0');
  await expect(viewport).toContainText(viewBar.noMatchInFiles(3));
  await expect(viewport.getByText(records.searching)).toHaveCount(0);
});

test('a file that is read again in one page has no old news in another one', async ({
  page,
  run,
}, testInfo) => {
  const folder = testInfo.outputPath('.');
  // The view of a small second file is there at once; the last one is far away and has none.
  for (const [counts, at] of [
    [[3, 5, 3], 1],
    [[3, 5_000, 40], 2],
  ] as const) {
    const files = NAMES.map((name, index) => {
      const path = join(folder, `${at}-${name}`);
      writeFileSync(path, textOf(name, counts[index] as number));
      return path;
    });
    const program = await run({ files });
    const other = await page.context().newPage();
    for (const one of [page, other]) {
      await one.goto(program.url);
      await one.locator('.all-files .open').click();
      await expect(one.locator('#file-name')).toHaveText(inViewTexts.allTitle(3));
      await expect(one.locator('#viewport .flow .row').first()).toContainText('"of":"a.jsonl"');
    }
    writeFileSync(files[at] as string, textOf('new', 2));
    // The page looks for changes when somebody comes back to it, too: both are told of this one.
    for (const one of [page, other]) await expect(one.locator('.banner.disk')).toBeVisible();
    await page.locator('.banner.disk').getByRole('button', { name: banners.reload }).click();
    const left = counts.reduce((sum, count) => sum + count, 2) - (counts[at] as number);
    for (const one of [page, other]) {
      await expect(one.locator('.banner.disk')).toBeHidden();
      await expect(one.locator('.statusbar')).toContainText(statusBar.records(left));
    }
    await other.close();
    await program.stop();
  }
});

test('counts the matches of the files in view, as the command line does', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const files = [900, 1_500, 40].map((count, at) => {
    const path = join(folder, NAMES[at] as string);
    writeFileSync(path, textOf(NAMES[at] as string, count));
    return path;
  });
  const FILTER = 'n >= 30 and n < 1200';
  const written = await Promise.all(
    files.map((path) => runExport(testInfo.outputPath('export'), ['--filter', FILTER, path])),
  );
  const found = written.map(({ out }) => out.toString().trimEnd().split('\n').length);
  expect(found).toEqual([870, 1_170, 10]);
  await page.goto((await run({ files })).url);
  await page.locator('.all-files .open').click();
  await applyFilter(page, FILTER);

  const row = (name: string) => page.locator('#files .file').filter({ hasText: name });
  const says = async (inView: number[], records: number) => {
    const sum = inView.reduce((all, at) => all + (found[at] ?? 0), 0);
    await expect(page.locator('#search-count')).toHaveText(viewBar.matched(sum, sum / records));
    await expect(count(page)).toHaveText(new RegExp(`^${statusBar.matches(sum)} · `));
    await expect(page.locator('#st-records')).toHaveText(statusBar.records(records));
    for (const at of inView) {
      const own = inViewTexts.matched(found[at] ?? 0);
      await expect(row(NAMES[at] as string).locator('.matches')).toHaveText(new RegExp(`^${own} · `));
    }
  };
  await says([0, 1, 2], 2_440);
  await page.getByRole('checkbox', { name: inViewTexts.inViewName('b.jsonl') }).click();
  await says([0, 2], 940);
});
