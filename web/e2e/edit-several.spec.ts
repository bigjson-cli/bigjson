// Editing with several files in view, in the real page on the real program. What is in a file
// afterwards is read by this process, never by bigjson. The records of all files have equal ids.
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import type { Locator, Page, TestInfo } from '@playwright/test';
import * as banners from '../src/texts/banners.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as inView from '../src/texts/files_in_view.ts';
import * as pending from '../src/texts/pending.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  area,
  bar,
  clickOfLine,
  current,
  drawer,
  editValue,
  field,
  hold,
  LINUX_ONLY,
  toast,
  value,
} from './edits.ts';
import { dialog, expect, ONLY_CURRENT, openPage, rows, test } from './page.ts';

const NAMES = ['a', 'b', 'c'] as const;
type Name = (typeof NAMES)[number];

/** Three files with the same bytes but for one letter: their records begin at the same places. */
function make(info: TestInfo, records = 3) {
  const text = (name: Name) =>
    Array.from({ length: records }, (_, n) => `{"of": "${name}",  "n": ${n}}\n`).join('');
  const path = (name: Name) => info.outputPath(`${name}.jsonl`);
  for (const name of NAMES) writeFileSync(path(name), text(name));
  return { paths: NAMES.map(path), path, text, now: (name: Name) => readFileSync(path(name), 'utf8') };
}

const box = (page: Page, name: Name): Locator =>
  page.getByRole('checkbox', { name: inView.inViewName(`${name}.jsonl`) });
async function viewAll(page: Page): Promise<void> {
  await page.locator('.all-files .open').click();
  await expect(rows(page).filter({ hasText: '"of":"c"' })).not.toHaveCount(0);
}
/** The record `n` of a file, by what is in it: all three have one with this number and this id. */
const line = (page: Page, name: Name, n: number): Locator =>
  rows(page)
    .filter({ hasText: `"of":"${name}"` })
    .nth(n);
const said = (page: Page): Locator => page.locator('#pending-text');
const press = async (page: Page, key: string) => {
  await page.locator('#viewport').focus();
  await page.keyboard.press(key);
};

test('edits by turns, undo and redo over both, and the bytes after Save', async ({ page, run }, info) => {
  const files = make(info);
  await openPage(page, await run({ files: files.paths }));
  await viewAll(page);
  await editValue(page, line(page, 'a', 0), ['n'], '10');
  await expect(said(page)).toHaveText(pending.changesInFile(1, 'a.jsonl'));
  await editValue(page, line(page, 'b', 0), ['n'], '20');
  await editValue(page, line(page, 'a', 1), ['n'], '11');
  await clickOfLine(page, line(page, 'b', 1), editing.deleteRecord);
  await editValue(page, line(page, 'c', 2), ['n'], '32');
  await expect(said(page)).toHaveText(pending.changesInFiles(5, 3));
  // Each went to its own file, where the same id is in all of them.
  await expect(line(page, 'a', 0)).toContainText('"n":10');
  await expect(line(page, 'b', 0)).toContainText('"n":20');
  await expect(line(page, 'c', 0)).toContainText('"n":0');
  await expect(line(page, 'b', 1)).toHaveClass(/deleted/);

  // The third file goes out of view with its change.
  await box(page, 'c').click();
  await expect(said(page)).toHaveText(inView.andOutOfView(1, pending.changesInFiles(4, 2)));
  await press(page, 'ControlOrMeta+z');
  await expect(line(page, 'b', 1)).not.toHaveClass(/deleted/);
  await press(page, 'ControlOrMeta+z');
  await expect(line(page, 'a', 1)).toContainText('"n":1');
  await press(page, 'ControlOrMeta+z');
  await expect(line(page, 'b', 0)).toContainText('"n":0');
  await expect(line(page, 'a', 0)).toContainText('"n":10');
  await expect(said(page)).toHaveText(inView.andOutOfView(1, pending.changesInFile(1, 'a.jsonl')));
  // Held down: no step is left out, and none is made twice.
  for (let left = 0; left < 4; left++) await page.keyboard.press('ControlOrMeta+y');
  await expect(said(page)).toHaveText(inView.andOutOfView(1, pending.changesInFiles(4, 2)));
  await expect(line(page, 'b', 1)).toHaveClass(/deleted/);

  await press(page, 'ControlOrMeta+s');
  await expect(toast(page, pending.savedFiles(2))).toBeVisible();
  await expect(said(page)).toHaveText(inView.outOfView(1));
  expect(files.now('a')).toBe(files.text('a').replace('"n": 0', '"n": 10').replace('"n": 1}', '"n": 11}'));
  expect(files.now('b')).toBe(
    files
      .text('b')
      .replace('"n": 0', '"n": 20')
      .replace(/.*"n": 1\}\n/, ''),
  );
  expect(files.now('c')).toBe(files.text('c'));
  await box(page, 'c').click();
  await expect(line(page, 'c', 2)).toContainText('"n":32');
  await expect(said(page)).toHaveText(pending.changesInFile(1, 'c.jsonl'));
});

test('by the keys, and as JSON, in the file of the record', async ({ page, run }, info) => {
  const files = make(info);
  await openPage(page, await run({ files: files.paths }));
  await viewAll(page);
  await line(page, 'b', 1).locator('.num').click(ONLY_CURRENT);
  await page.locator('#viewport').focus();
  await page.keyboard.press('.');
  await page.keyboard.press('.');
  await page.keyboard.press('Enter');
  await field(page).fill('21');
  await field(page).press('Enter');
  await expect(line(page, 'b', 1)).toContainText('"n":21');
  await expect(line(page, 'a', 1)).toContainText('"n":1');
  await clickOfLine(page, line(page, 'c', 0), editing.editRecord);
  await expect(area(page)).toHaveValue('{\n  "of": "c",\n  "n": 0\n}');
  await area(page).fill('{"of": "c", "n": 30}');
  // News of another file leave the editor as it is.
  await expect(area(page)).toBeFocused();
  await area(page).press('ControlOrMeta+Enter');
  await expect(line(page, 'c', 0)).toContainText('"n":30');
  await expect(said(page)).toHaveText(pending.changesInFiles(2, 2));
});

test('the drawer has each file under its name, and leads to the record', async ({ page, run }, info) => {
  const files = make(info, 400);
  await openPage(page, await run({ files: files.paths }));
  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  await page.locator('#viewport').focus();
  await editValue(page, line(page, 'a', 0), ['n'], '7');
  await page.keyboard.press('End');
  await expect(line(page, 'c', 0)).toBeVisible();
  await editValue(page, rows(page).filter({ hasText: '"n":399' }), ['n'], '8');
  await page.locator('#pending-review').click();
  const sections = drawer(page).locator('.changes-file');
  await expect(sections.getByRole('heading')).toHaveText([/a\.jsonl/, /c\.jsonl/]);
  await expect(sections.locator('.changes-count')).toHaveText(['1', '1']);
  await expect(drawer(page).getByRole('list', { name: 'a.jsonl' }).getByRole('listitem')).toHaveCount(1);
  await expect(sections.getByRole('heading').first()).toHaveAttribute('title', files.path('a'));
  await expect(rows(page).filter({ hasText: '"of":"a"' })).toHaveCount(0);
  await sections.first().locator('button.change-title').click();
  await expect(line(page, 'a', 0)).toHaveClass(/current/);
  await expect(line(page, 'a', 0)).toContainText('"n":7');
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  // Nothing of the bar lies over another part, however narrow it is.
  for (const width of [1280, 1000, 700]) {
    await page.setViewportSize({ width, height: 720 });
    const boxes = await bar(page)
      .locator('#pending-text, .btn:not([hidden])')
      .evaluateAll((all) =>
        all.map((one) => one.getBoundingClientRect()).map(({ left, right }) => [left, right]),
      );
    for (const [at, [left = 0]] of boxes.entries()) {
      if (at > 0) expect(left).toBeGreaterThanOrEqual(boxes[at - 1]?.[1] as number);
    }
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await sections.last().getByRole('button', { name: pending.revertChange }).click();
  await expect(sections).toHaveCount(1);
  await expect(said(page)).toHaveText(pending.changesInFile(1, 'a.jsonl'));
});

test('a file that changed on the disk is asked about, and the others are written', async ({
  page,
  run,
}, info) => {
  const files = make(info);
  await openPage(page, await run({ files: files.paths }));
  await viewAll(page);
  for (const name of NAMES) await editValue(page, line(page, name, 0), ['n'], '5');
  const other = `${files.text('a')}`.replaceAll('"n"', '"m"');
  writeFileSync(files.path('a'), other);
  appendFileSync(files.path('b'), '{"of": "b",  "n": 3}\n');
  await expect(page.locator('.banner.disk')).toContainText(pending.cannotBeApplied);
  await press(page, 'ControlOrMeta+s');
  const first = dialog(page, pending.notSaved('a.jsonl'));
  await expect(first).toBeVisible();
  // The one that is asked about later waits, and the one that can be written is.
  expect(await page.locator('dialog[open]').count()).toBe(1);
  await expect.poll(() => files.now('c')).toBe(files.text('c').replace('"n": 0', '"n": 5'));
  expect(files.now('a')).toBe(other);
  await first.getByRole('button', { name: common.cancel }).click();
  const second = dialog(page, pending.saveAnywayTitle('b.jsonl'));
  await second.getByRole('button', { name: pending.saveAnyway }).click();
  await expect(toast(page, banners.ofFile('b.jsonl', pending.saved).replace(/^[^:]*/, ''))).toBeVisible();
  expect(files.now('b')).toBe(`${files.text('b')}{"of": "b",  "n": 3}\n`.replace('"n": 0', '"n": 5'));
  await expect(said(page)).toHaveText(pending.changesInFile(1, 'a.jsonl'));
  expect(files.now('a')).toBe(other);
});

test('Stop in the middle leaves what is done, and the rest as it was', async ({ page, run }, info) => {
  test.skip(process.platform !== 'linux', LINUX_ONLY);
  const files = make(info);
  await openPage(page, await run({ files: files.paths }));
  await viewAll(page);
  for (const name of NAMES) await editValue(page, line(page, name, 0), ['n'], '5');
  const held = await hold(files.path('b'));
  await press(page, 'ControlOrMeta+s');
  await expect.poll(() => files.now('a')).toBe(files.text('a').replace('"n": 0', '"n": 5'));
  await bar(page).getByRole('button', { name: common.stop }).click();
  await held.release();
  await expect(toast(page, pending.saved)).toContainText('a.jsonl');
  await expect(said(page)).toHaveText(pending.changesInFiles(2, 2));
  expect([files.now('b'), files.now('c')]).toEqual([files.text('b'), files.text('c')]);
});

test('nothing that is typed while several files are saved is lost', async ({ page, run }, info) => {
  test.skip(process.platform !== 'linux', LINUX_ONLY);
  const files = make(info);
  await openPage(page, await run({ files: files.paths }));
  await viewAll(page);
  for (const name of NAMES) await editValue(page, line(page, name, 0), ['n'], '5');
  await clickOfLine(page, line(page, 'c', 2), editing.editRecord);
  await area(page).fill('{"of": "c", "n": 424242}');
  const held = await hold(files.path('b'));
  await area(page).press('ControlOrMeta+s');
  await expect.poll(() => files.now('a')).toBe(files.text('a').replace('"n": 0', '"n": 5'));
  // The save will still come to this one.
  await value(line(page, 'c', 1), ['n']).click(ONLY_CURRENT);
  await page.keyboard.press('Enter');
  await expect(toast(page, editing.waitForSave)).toBeVisible();
  await expect(field(page)).toHaveCount(0);
  await held.release();
  await expect(toast(page, pending.savedFilesWithoutDraft(3))).toBeVisible();
  await expect(area(page)).toHaveValue('{"of": "c", "n": 424242}');
  await area(page).press('ControlOrMeta+Enter');
  await expect(line(page, 'c', 2)).toContainText('"n":424242');
});

test('another tab, and the page loaded again, have every change where it was', async ({
  page,
  run,
}, info) => {
  const files = make(info);
  const program = await run({ files: files.paths });
  await openPage(page, program);
  await viewAll(page);
  await editValue(page, line(page, 'a', 0), ['n'], '5');
  await editValue(page, line(page, 'c', 1), ['n'], '6');
  const other = await page.context().newPage();
  await other.goto(page.url());
  await viewAll(other);
  await editValue(other, line(other, 'b', 0), ['n'], '50');
  await expect(line(page, 'b', 0)).toContainText('"n":50');
  await expect(said(page)).toHaveText(pending.changesInFiles(3, 3));
  // The steps of this tab go first, and then that of the other one.
  for (const [name, n, before] of [
    ['c', 1, 1],
    ['a', 0, 0],
    ['b', 0, 0],
  ] as const) {
    await press(page, 'ControlOrMeta+z');
    await expect(line(page, name, n)).toContainText(`"n":${before}`);
  }
  await expect(bar(page)).toHaveCount(0);
  for (let left = 0; left < 3; left++) await page.keyboard.press('ControlOrMeta+y');
  await expect(said(page)).toHaveText(pending.changesInFiles(3, 3));
  await other.close({ runBeforeUnload: false });
  page.on('dialog', (question) => void question.accept());
  await page.reload();
  await viewAll(page);
  await expect(said(page)).toHaveText(pending.changesInFiles(3, 3));
  await page.locator('#pending-discard').click();
  const question = dialog(page, pending.discardTitle);
  await expect(question).toContainText(pending.discardInFiles(3, 3));
  await question.getByRole('button', { name: pending.discardAll }).click();
  await expect(bar(page)).toHaveCount(0);
  await expect(line(page, 'b', 0)).toContainText('"n":0');
});

test('the menu has nothing that is not there for several files', async ({ page, run }, info) => {
  const files = make(info);
  await openPage(page, await run({ files: files.paths }));
  const entries = page.locator('.view-menu').getByRole('menuitem');
  await page.locator('#view-menu').click();
  await expect(entries).toHaveText([viewBar.exportDialog, /^Bulk edit/, viewBar.collapseAll]);
  await page.keyboard.press('Escape');
  await viewAll(page);
  await page.locator('#view-menu').click();
  await expect(entries).toHaveText([viewBar.collapseAll]);
  const menu = await page.locator('.view-menu').boundingBox();
  const first = await page.locator('.view-menu .levels').boundingBox();
  // No gap is left where they were.
  expect((first?.y ?? 0) - (menu?.y ?? 0)).toBeLessThan(8);
});

test('a double click expands the record and edits the value, in the file of that row', async ({
  page,
  run,
}, info) => {
  const files = make(info);
  await openPage(page, await run({ files: files.paths }));
  await viewAll(page);
  const closed = (name: Name) =>
    page.locator('#viewport .flow .row.k-compact').filter({ hasText: `"of":"${name}"` });
  await value(line(page, 'b', 1), ['n']).dblclick();
  await expect(field(page)).toBeFocused();
  await expect(field(page)).toHaveValue('1');
  await expect(current(page)).toHaveText(/^"n":/);
  // Only that one is expanded: the others have records with the same id.
  for (const [name, count] of [
    ['a', 3],
    ['b', 2],
    ['c', 3],
  ] as const)
    await expect(closed(name)).toHaveCount(count);
  await field(page).fill('21');
  // A double click on a row of another file takes the value, and edits there.
  await value(closed('c').nth(1), ['of']).dblclick();
  await expect(field(page)).toHaveValue('"c"');
  await expect(closed('c')).toHaveCount(2);
  await expect(said(page)).toHaveText(pending.changesInFile(1, 'b.jsonl'));
  await field(page).fill('"d"');
  // And so does one click.
  await closed('a').nth(1).locator('.num').click();
  await expect(field(page)).toHaveCount(0);
  await expect(closed('a')).toHaveCount(2);
  await expect(said(page)).toHaveText(pending.changesInFiles(2, 2));
  await press(page, 'ControlOrMeta+s');
  await expect(toast(page, pending.savedFiles(2))).toBeVisible();
  expect(NAMES.map(files.now)).toEqual([
    files.text('a'),
    files.text('b').replace('"n": 1}', '"n": 21}'),
    files.text('c').replace('"of": "c",  "n": 1}', '"of": "d",  "n": 1}'),
  ]);
});
