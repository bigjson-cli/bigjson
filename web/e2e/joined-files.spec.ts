// Several files as one list with the real program (design of the simple view, section 7): the same
// search and filter over three files give what the command line gives for each of them, one file
// after the other, and what leads to a record or a file leads there.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Page, TestInfo } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as inView from '../src/texts/files_in_view.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  applyFilter,
  expect,
  goTo,
  menuEntry,
  openExport,
  record,
  rows,
  screen,
  search,
  test,
  wheel,
} from './page.ts';
import { runExport } from './program.ts';

const NAMES = ['one.jsonl', 'two.jsonl', 'three.jsonl'] as const;
type Name = (typeof NAMES)[number];
const AMOUNTS: Record<Name, number> = { 'one.jsonl': 1_500, 'two.jsonl': 40_000, 'three.jsonl': 300 };

/** Search and filter, and the same as one filter for the command line. */
const COMBINATIONS: [search: string, filter: string, together: string][] = [
  ['', 'n % 200 == 7', 'n % 200 == 7'],
  ['LAST-NEEDLE', '', '$raw icontains "LAST-NEEDLE"'],
  ['needle', 'level == "error" or n < 40', '(level == "error" or n < 40) and $raw icontains "needle"'],
  // Nothing of the file in the middle, and nothing of the first.
  ['', 'of != "two.jsonl" and n < 30', 'of != "two.jsonl" and n < 30'],
  [
    '"of":"three',
    'n > 250 or $valid == false',
    '(n > 250 or $valid == false) and $raw icontains "\\"of\\":\\"three"',
  ],
];

function write(info: TestInfo): Record<Name, string> {
  const folder = info.outputPath('files');
  mkdirSync(folder, { recursive: true });
  const entries = NAMES.map((name) => {
    const lines = Array.from({ length: AMOUNTS[name] }, (_, n) => {
      const text = n % 97 === 5 ? 'a Needle' : n % 1_000 === 299 ? 'the last-needle' : 'hay';
      return JSON.stringify({ of: name, n, level: n % 3 ? 'info' : 'error', text });
    });
    lines[20] = `{"of":"${name}","n":`; // a broken one
    const path = join(folder, name);
    writeFileSync(path, `${lines.join('\n')}\n`);
    return [name, path] as const;
  });
  return Object.fromEntries(entries) as Record<Name, string>;
}

const fileRow = (page: Page, name: string) => page.locator('#files .file').filter({ hasText: name });
const openAlone = async (page: Page, name: string) => {
  await fileRow(page, name).locator('.open').click();
  await expect(page.locator('#file-name')).toHaveText(name);
};

/** The records on the screen, as they stand in the file: without the number, and why one is broken. */
const shown = (page: Page): Promise<string[]> =>
  rows(page).evaluateAll((all) =>
    all.map((row) => {
      const copy = row.cloneNode(true) as Element;
      for (const beside of copy.querySelectorAll('.gut, .why, .row-actions')) beside.remove();
      return (copy.textContent ?? '').trim();
    }),
  );

/** Every record of the list, from the first to the last one, by the wheel. */
async function walk(page: Page, amount: number): Promise<string[]> {
  await page.locator('#viewport').focus();
  await page.keyboard.press('Home');
  await screen(page);
  const found = new Set<string>();
  const all: string[] = [];
  const take = async () => {
    for (const text of await shown(page)) {
      if (found.has(text)) continue;
      found.add(text);
      all.push(text);
    }
  };
  await take();
  await expect(async () => {
    await wheel(page, 300);
    await screen(page);
    await take();
    expect(all.length).toBeGreaterThanOrEqual(amount);
  }).toPass({ timeout: 60_000, intervals: [0] });
  // Nothing comes behind the last one.
  await page.keyboard.press('End');
  await screen(page);
  await take();
  return all;
}

test('search and filter over three files equal the command line', async ({ page, run }, testInfo) => {
  test.setTimeout(300_000);
  const files = write(testInfo);
  await page.goto((await run({ files: NAMES.map((name) => files[name]) })).url);
  await openAlone(page, 'one.jsonl');
  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));

  for (const [at, [text, filter, together]] of COMBINATIONS.entries()) {
    await test.step(`${text || '-'} | ${filter || '-'}`, async () => {
      const expected: Record<string, string[]> = {};
      for (const name of NAMES) {
        const { code, out } = await runExport(testInfo.outputPath(`export-${at}`), [
          ...[files[name], '--filter', together, '--no-cache'],
        ]);
        expect(code).toBe(0);
        expected[name] = out.toString().split('\n').filter(Boolean);
      }
      const all = NAMES.flatMap((name) => expected[name] ?? []);
      expect(all.length).toBeGreaterThan(0);

      await applyFilter(page, filter);
      await search(page, text);
      // Beside each file, and their sums: in the row of all files and in the field of the search.
      // A record goes to the start of the next one, and the last one of a file to its own end.
      const last = new Set(NAMES.map((name) => readFileSync(files[name], 'utf8').split('\n').at(-2)));
      const sizeOf = (lines: readonly string[]) =>
        lines.reduce((sum, line) => sum + Buffer.byteLength(line) + (last.has(line) ? 0 : 1), 0);
      const says = (lines: readonly string[]) =>
        lines.length > 0 ? inView.matchesWithSize(lines.length, sizeOf(lines)) : inView.matched(0);
      for (const name of NAMES) {
        await expect(fileRow(page, name).locator('.matches')).toHaveText(says(expected[name] ?? []));
      }
      await expect(page.locator('.all-files .matches')).toHaveText(says(all));
      const total = NAMES.reduce((sum, name) => sum + AMOUNTS[name], 0);
      await expect(page.locator('#search-count')).toHaveText(viewBar.matched(all.length, all.length / total));

      // Each record once, the files one after the other, each in its order.
      expect(await walk(page, all.length)).toEqual(all);
    });
  }
});

test('Go to record and a click on a file lead where they say', async ({ page, run }, testInfo) => {
  const files = write(testInfo);
  await page.goto((await run({ files: NAMES.map((name) => files[name]) })).url);
  await openAlone(page, 'one.jsonl');
  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  await expect(record(page, '1')).toContainText('"of":"one.jsonl"');
  const position = page.locator('#st-position');
  const top = async () => {
    await screen(page);
    return (await shown(page)).find((text) => text !== '');
  };
  const lineOf = (name: Name, number: number) => readFileSync(files[name], 'utf8').split('\n')[number - 1];
  // The mouse says which record is under it: here it is on none.
  await page.mouse.move(1, 1);

  await expect(position).toHaveText(inView.recordOf('one.jsonl', 1));
  await goTo(page, '1200');
  await expect(position).toHaveText(inView.recordOf('one.jsonl', 1_200));
  expect(await top()).toBe(lineOf('one.jsonl', 1_200));

  // Into the next file by the wheel: from there `Go to record` is about that one.
  await goTo(page, '1490');
  await expect(position).toHaveText(inView.recordOf('one.jsonl', 1_490));
  await wheel(page, 22 * 15);
  await page.mouse.move(1, 1);
  await expect(position).toHaveText(/^two\.jsonl · record \d+$/);
  await page.locator('#viewport').focus();
  await page.keyboard.press('g');
  await expect(page.locator('form.goto')).toContainText('two.jsonl');
  await page.keyboard.press('Escape');
  await goTo(page, '30000');
  await expect(position).toHaveText(inView.recordOf('two.jsonl', 30_000));
  expect(await top()).toBe(lineOf('two.jsonl', 30_000));

  // With a filter: the record, or the next one that matches.
  await applyFilter(page, 'n % 200 == 7');
  await expect(page.locator('.filter-popup')).toHaveCount(0);
  await expect(page.locator('.all-files .matches')).toHaveText(/^210 match · /);
  await goTo(page, '10000');
  await expect(position).toHaveText(inView.recordOf('two.jsonl', 10_008));
  expect(await top()).toBe(lineOf('two.jsonl', 10_008));

  // A click on a file shows it alone, with the same filter, and once more leads back.
  await openAlone(page, 'three.jsonl');
  await expect(rows(page)).toHaveCount(2);
  expect(await shown(page)).toEqual([lineOf('three.jsonl', 8), lineOf('three.jsonl', 208)]);
  await expect(page.locator('#search-count')).toHaveText(/^2 match/);
  await fileRow(page, 'three.jsonl').locator('.open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  await expect(page.locator('#search-count')).toHaveText(/^210 match/);
  await openAlone(page, 'two.jsonl');
  await expect(page.locator('#search-count')).toHaveText(/^200 match/);
  expect(await top()).toContain('"of":"two.jsonl"');
});

test('an export writes one file, and says so while several are in view', async ({ page, run }, testInfo) => {
  const files = write(testInfo);
  await page.goto((await run({ files: NAMES.map((name) => files[name]) })).url);
  await openAlone(page, 'one.jsonl');
  await page.locator('.all-files .open').click();
  await applyFilter(page, 'n < 40');
  await expect(page.locator('.all-files .matches')).toHaveText(/^117 match · /);
  const entry = await menuEntry(page, new RegExp(`^${viewBar.exportDialog}`));
  await expect(entry).toHaveAttribute('aria-disabled', 'true');
  await expect(entry).toContainText(editing.oneFileFirst);
  await entry.click({ force: true });
  await expect(page.getByRole('dialog', { name: /^Export/ })).toHaveCount(0);
  await page.keyboard.press('Escape');

  await openAlone(page, 'three.jsonl');
  await expect(page.locator('#search-count')).toHaveText(/^39 match/);
  await openExport(page);
  const box = page.getByRole('dialog', { name: /^Export/ });
  const download = page.waitForEvent('download');
  await box.getByRole('button', { name: common.download }).click();
  const path = testInfo.outputPath('page.jsonl');
  await (await download).saveAs(path);
  const { out } = await runExport(testInfo.outputPath('export'), [
    files['three.jsonl'],
    '--filter',
    'n < 40',
  ]);
  expect(readFileSync(path, 'utf8')).toBe(out.toString());
});
