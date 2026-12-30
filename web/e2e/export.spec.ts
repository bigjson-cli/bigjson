// "Export matching records" with the real program: to a path, as a download, and
// what the reviews of the server found.

import { copyFileSync, existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import { expect, filterBy, matches, openPage, test } from './page.ts';
import { dropFromMemory, generate } from './program.ts';

const twoThousand = () => generate('events.jsonl', { records: 2_000 });
const large = () => generate('events.jsonl', { size: '2GiB' });

/** Errors and the two broken lines. */
const CONDITION = '$valid == false or level == "error"';

const nonEmpty = (text: string) => text.split('\n').filter(Boolean);

const dialog = (page: Page) => page.getByRole('dialog', { name: 'Export matching records' });

async function openExport(page: Page): Promise<void> {
  await page.getByRole('button', { name: layout.exportButton }).click();
  await expect(dialog(page)).toBeVisible();
}

/** Filters a small file and opens the dialog of the export. Gives the number of matches. */
async function filtered(page: Page, condition = CONDITION): Promise<number> {
  await filterBy(page, condition);
  const found = await matches(page);
  expect(found).toBeGreaterThan(2);
  await openExport(page);
  return found;
}

const writeTo = (page: Page, path: string) =>
  dialog(page).getByRole('textbox', { name: 'Write to' }).fill(path);
const exportButton = (page: Page) => dialog(page).getByRole('button', { name: 'Export', exact: true });

/** The message after the dialog, or the program's refusal inside it. */
const told = (page: Page) => page.getByText(new RegExp(`^${exportTexts.exported(0).split('0')[0]}\\d`));

test('exports lines', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const found = await filtered(page);
  await expect(dialog(page).locator('.affected')).toHaveText(exportTexts.toExport(found));
  const path = testInfo.outputPath('matches.jsonl');
  await writeTo(page, path);
  await exportButton(page).click();
  await expect(told(page)).toContainText(path);
  expect(nonEmpty(readFileSync(path, 'utf8'))).toHaveLength(found);
});

test('exports an array', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const found = await filtered(page);
  const path = testInfo.outputPath('matches.json');
  await writeTo(page, path);
  await dialog(page).getByRole('combobox', { name: exportTexts.formatLabel }).selectOption('json');
  await expect(dialog(page)).toContainText('broken records are left out');
  await exportButton(page).click();
  const message = (await told(page).textContent()) ?? '';
  const leftOut = Number(/(\d+) broken records? left out/.exec(message)?.[1] ?? 0);
  expect(leftOut).toBeGreaterThan(0);
  const items = JSON.parse(readFileSync(path, 'utf8')) as unknown[];
  expect(items.length + leftOut).toBe(found);
});

test('downloads the matches', async ({ page, run }, testInfo) => {
  const files = [twoThousand()];
  for (const args of [[], ['--read-only']]) {
    const program = await run({ files, args });
    await openPage(page, program);
    const found = await filtered(page);
    const readOnly = args.length > 0;
    await expect(exportButton(page)).toHaveCount(readOnly ? 0 : 1);
    await expect(dialog(page).getByRole('textbox', { name: exportTexts.writeTo })).toHaveCount(
      readOnly ? 0 : 1,
    );
    const download = page.waitForEvent('download');
    await dialog(page).getByRole('button', { name: 'Download' }).click();
    const file = testInfo.outputPath(`download-${readOnly}.jsonl`);
    await (await download).saveAs(file);
    expect(nonEmpty(readFileSync(file, 'utf8'))).toHaveLength(found);
    await expect(dialog(page)).toHaveCount(0);
    await program.stop();
  }
});

test('asks before it replaces', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const path = testInfo.outputPath('again.jsonl');
  writeFileSync(path, 'old\n');
  const found = await filtered(page);
  await writeTo(page, path);
  await exportButton(page).click();
  const question = page.getByRole('dialog', { name: exportTexts.replaceTitle('again.jsonl') });
  await expect(question).toContainText(exportTexts.exists('again.jsonl'));
  expect(readFileSync(path, 'utf8')).toBe('old\n');
  await question.getByRole('button', { name: pending.replace }).click();
  await expect(told(page)).toContainText(path);
  expect(nonEmpty(readFileSync(path, 'utf8'))).toHaveLength(found);
});

// ------------------------------------------ what the reviews of the server found

test('a question with a long name keeps its buttons in sight', async ({ page, run }, testInfo) => {
  await page.setViewportSize({ width: 390, height: 720 });
  await openPage(page, await run({ files: [twoThousand()] }));
  await filtered(page);
  const name = `${'a'.repeat(234)}.jsonl`;
  // The path of a test is long already, and a system has a limit for a whole path too.
  const path = testInfo.outputPath(name);
  writeFileSync(path, 'mine');
  await writeTo(page, path);
  await exportButton(page).click();
  const question = page.getByRole('dialog', { name: exportTexts.replaceTitle(name) });
  await expect(question).toBeVisible();
  const [scrolled, shown] = await question.evaluate((element) => [element.scrollWidth, element.clientWidth]);
  expect(scrolled).toBe(shown);
  for (const button of await question.getByRole('button').all()) {
    await expect(button).toBeInViewport({ ratio: 1 });
  }
});

test('a download has the name that the page suggests', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('events.log');
  copyFileSync(twoThousand(), path);
  await openPage(page, await run({ files: [path] }));
  await filtered(page);
  await expect(dialog(page).getByRole('textbox', { name: exportTexts.writeTo })).toHaveValue(
    /[\\/]events\.filtered\.jsonl$/,
  );
  const download = page.waitForEvent('download');
  await dialog(page).getByRole('button', { name: 'Download' }).click();
  expect((await download).suggestedFilename()).toBe('events.filtered.jsonl');
});

test('tells why a ninth download is refused', async ({ page, run }) => {
  // The page does not fetch: so every download waits in the program.
  await page.addInitScript(() => {
    HTMLAnchorElement.prototype.click = () => {};
  });
  await openPage(page, await run({ files: [twoThousand()] }));
  await filtered(page);
  for (let turn = 1; turn <= 9; turn++) {
    if (turn > 1) await openExport(page);
    await dialog(page).getByRole('button', { name: 'Download' }).click();
    if (turn < 9) await expect(dialog(page)).toHaveCount(0);
  }
  await expect(dialog(page).getByRole('alert')).toHaveText(
    '8 downloads are waiting already. Try again in a minute.',
  );
});

test('stops a waiting export', async ({ page, run, context }, testInfo) => {
  test.skip(process.platform !== 'linux', 'Only Linux can drop a file from the page cache.');
  test.setTimeout(600_000);
  const path = large();
  const program = await run({ files: [path] });
  const output = testInfo.outputPath('.');
  const open = async (on: Page, name: string, words: number) => {
    await openPage(on, program);
    // A filter of its own, and a slow one: its export waits for its pass, so the two
    // that run take long. The first record matches at once, so that one can click.
    await filterBy(on, `$line == 1 or $raw matches /(\\w+\\W+){${words}}\\d{9}/`);
    await expect(on.locator('#filter-summary')).not.toHaveText(/Applying…/);
    await openExport(on);
    await writeTo(on, testInfo.outputPath(name));
  };
  // Two exports run at once, so these two hold the third back.
  const others = [await context.newPage(), await context.newPage()];
  for (const [at, other] of others.entries()) await open(other, `running-${at}.jsonl`, 40 + at);
  await open(page, 'waiting.jsonl', 42);
  dropFromMemory(path);
  for (const other of others) await exportButton(other).click();
  await exportButton(page).click();
  await expect(dialog(page)).toContainText('Exporting…');
  await dialog(page).getByRole('button', { name: common.cancel }).click();
  await expect(dialog(page)).toHaveCount(0);
  // It was stopped while it waited: the two still run.
  for (const other of others) await expect(dialog(other)).toContainText('Exporting…');
  // The two go on: the third was waiting and did not stop them.
  for (const other of others) await expect(told(other)).toBeVisible({ timeout: 300_000 });
  expect(existsSync(testInfo.outputPath('waiting.jsonl'))).toBe(false);
  const left = readdirSync(output).filter((name) => name.includes('.tmp'));
  expect(left).toEqual([]);
  for (const name of ['running-0.jsonl', 'running-1.jsonl']) rmSync(testInfo.outputPath(name));
});
