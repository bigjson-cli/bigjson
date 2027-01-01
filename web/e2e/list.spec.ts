// Several files in view as one list, with the real program: the records one file after the other,
// what the page says of them, and what happens when one of the files is replaced.
import { renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import * as banners from '../src/texts/banners.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as inViewTexts from '../src/texts/files_in_view.ts';
import * as records from '../src/texts/records.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { applyFilter, count, expect, ONLY_CURRENT, test, wheel } from './page.ts';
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
  // The record is expanded all the same.
  await expect(borders.first().locator('.code')).toHaveText('{');
  await borders.first().click();
  await expect(rows).toHaveCount(21);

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

test('unfolds the records of all files in view', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const files = NAMES.map((name) => {
    const path = join(folder, name);
    writeFileSync(path, textOf(name, name === 'c.jsonl' ? 500 : 3));
    return path;
  });
  await page.goto((await run({ files })).url);
  await page.locator('.all-files .open').click();
  const rows = page.locator('#viewport .flow .row');
  await expect(rows.filter({ hasText: 'c.jsonl' }).first()).toBeVisible();
  const level = page.locator('.view-menu').getByRole('menuitemradio', { name: '2' });
  const collapse = page.locator('.view-menu').getByRole('menuitem', { name: viewBar.collapseAll });
  await page.locator('#view-menu').click();
  await expect(collapse).toHaveAttribute('aria-disabled', 'true');
  await level.click();
  await expect(level).toHaveAttribute('aria-checked', 'true');
  for (const name of NAMES) await expect(rows.filter({ hasText: `"of": "${name}"` }).first()).toBeVisible();
  // Also what is read later, and `Collapse all` is there wherever one stands.
  await page.keyboard.press('Escape');
  await page.locator('#viewport').focus();
  await page.keyboard.press('End');
  await expect(rows.filter({ hasText: /"n":\s*499/ })).toBeVisible();
  await expect(rows.last()).toHaveText(/\}$/);
  await page.locator('#view-menu').click();
  await collapse.click();
  await expect(rows.last()).toContainText('{"n":499,"of":"c.jsonl"}');
  await expect(collapse).toHaveAttribute('aria-disabled', 'true');
});

test('Try again reads a file anew that was replaced after the count', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const counts = [30, 40_000, 30];
  const files = NAMES.map((name, at) => {
    const path = join(folder, name);
    writeFileSync(path, textOf(name, counts[at] as number));
    return path;
  });
  await page.goto((await run({ files })).url);
  await page.locator('.all-files .open').click();
  await applyFilter(page, 'n >= 0');
  await expect(page.locator('#search-count')).toHaveText(viewBar.matched(40_060, 1));
  const next = join(folder, 'next');
  writeFileSync(next, textOf('new', 40_000));
  renameSync(next, files[1] as string);
  await expect(page.locator('.banner.disk')).toBeVisible();
  // From the last file up to the end of the second one, which nobody has read yet.
  const viewport = page.locator('#viewport');
  await viewport.focus();
  await page.keyboard.press('End');
  await expect(viewport.locator('.row').last()).toContainText('{"n":29,"of":"c.jsonl"}');
  const again = viewport.getByRole('button', { name: common.tryAgain });
  await expect(async () => {
    await page.keyboard.press('PageUp');
    await expect(again).toBeVisible({ timeout: 500 });
  }).toPass();
  // The first records of the file are here, and the row stands behind the last of them.
  const texts = () => viewport.locator('.flow .row .code').allTextContents();
  const reasonAt = async () => (await texts()).findIndex((text) => text.startsWith('b.jsonl'));
  // It can be the first row of the screen, or the last one.
  await expect(async () => {
    const at = await reasonAt();
    if (at < 1) await wheel(page, -66);
    else if (at + 1 >= (await texts()).length) await wheel(page, 66);
    expect(at).toBeGreaterThan(0);
    expect((await texts())[at + 1]).toContain('{"n":0,"of":"c.jsonl"}');
  }).toPass();
  const last = JSON.parse((await texts())[(await reasonAt()) - 1] as string) as { n: number; of: string };
  expect(last.of).toBe('b.jsonl');
  await again.click();
  await expect(again).toHaveCount(0);
  await expect.poll(texts).toContain(`{"n":${last.n + 1},"of":"b.jsonl"}`);
  // To its end nothing is missing any more.
  await page.keyboard.press('End');
  await page.keyboard.press('PageUp');
  await expect.poll(texts).toContain('{"n":39999,"of":"b.jsonl"}');
});

test('expands and closes the records of every file', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const files = NAMES.map((name) => {
    const path = join(folder, name);
    const line = (n: number) =>
      `${JSON.stringify({ n, of: name, a: { b: { c: { d: `deep ${name}` } } } })}\n`;
    writeFileSync(path, line(1) + line(2));
    return path;
  });
  await page.goto((await run({ files })).url);
  await page.locator('.all-files .open').click();
  const viewport = page.locator('#viewport');
  const rows = viewport.locator('.flow .row');
  await expect(rows).toHaveCount(6);
  const all = await rows.locator('.code').allTextContents();
  const deep = (name: string) => rows.filter({ hasText: new RegExp(`^\\D*"d": "deep ${name}"`) });
  for (const [at, name] of [
    [2, 'b.jsonl'],
    [5, 'c.jsonl'],
  ] as const) {
    const record = rows.nth(at);
    // By mouse: open, closed, and to the last level.
    await record.locator('.fold').click();
    await expect(rows.nth(at + 1)).toContainText(/"n": \d/);
    await expect(rows.nth(at + 2)).toContainText(`"of": "${name}"`);
    await expect(rows.nth(at + 3)).toContainText('"a": {');
    await expect(deep(name)).toHaveCount(0);
    // A value inside of it opens on its own.
    await rows.filter({ hasText: '"b": {' }).locator('.fold').click();
    await rows.filter({ hasText: '"c": {' }).locator('.fold').click();
    await expect(deep(name)).toHaveCount(1);
    await record.locator('.fold').click();
    await expect(rows).toHaveCount(6);
    await record.locator('.fold').click({ modifiers: ['Alt'] });
    await expect(deep(name)).toHaveCount(1);
    await record.locator('.fold').click();
    // By key.
    await record.locator('.num').click(ONLY_CURRENT);
    await page.keyboard.press('ArrowRight');
    await expect(rows.nth(at + 2)).toContainText(`"of": "${name}"`);
    await page.keyboard.press('ArrowLeft');
    await expect(rows).toHaveCount(6);
    await page.keyboard.press('Shift+ArrowRight');
    await expect(deep(name)).toHaveCount(1);
    await page.keyboard.press('ArrowLeft');
    await expect(rows).toHaveCount(6);
    expect(await rows.locator('.code').allTextContents()).toEqual(all);
  }
});
