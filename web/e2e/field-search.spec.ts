// A search that looks in one field, with the real program: from the button of a row to the matches,
// their marks, and the way back to everything.
import { writeFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import * as records from '../src/texts/records.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { findings } from './axe.ts';
import { tabTo, value } from './edits.ts';
import {
  applyFilter,
  count,
  expect,
  matches,
  numbers,
  ONLY_CURRENT,
  openBulkChange,
  openExport,
  openPage,
  record,
  rows,
  savedSessions,
  search,
  test,
  toggleLook,
} from './page.ts';

const COLOURS = ['red', 'blue', 'green'];
/** Of 300 records 100 have the colour red, and all of them the word `red` somewhere. */
const things = (path: string): string => {
  const lines = Array.from({ length: 300 }, (_, at) =>
    JSON.stringify({
      n: at + 1,
      note: 'red paint',
      colour: COLOURS[at % 3],
      'user-agent': `robot ${at % 10}`,
      stock: { berlin: at, rome: { red: at % 50 === 0 } },
      items: [{ title: `cup ${at}`, colour: 'red' }, { title: at % 100 === 5 ? 'Red cup' : 'mug' }],
      tags: at % 4 === 0 ? ['new', 'red'] : ['old'],
    }),
  );
  writeFileSync(path, `${lines.join('\n')}\n`);
  return path;
};

const chip = (page: Page) => page.locator('#search-in');
const field = (page: Page) => page.locator('#search');
const marks = (page: Page) => page.locator('#viewport .flow .row mark');
const button = (page: Page, name: string) =>
  page.getByRole('group', { name: records.lineActions }).getByRole('button', { name, exact: true });

/** The first record on top: a search keeps the one that was there. */
async function toStart(page: Page): Promise<void> {
  await expect(count(page)).toBeHidden(); // all records are here
  await page.locator('#viewport').focus();
  await page.keyboard.press('Home');
  await expect(record(page, '1')).toBeVisible();
}

/** Picks a value of a record and presses the button that searches its field. */
async function searchIn(page: Page, number: string, path: (string | number)[], name: string): Promise<void> {
  await value(record(page, number), path)
    .first()
    .click({ ...ONLY_CURRENT, position: { x: 5, y: 5 } });
  await button(page, viewBar.searchIn(name)).click();
  await expect(field(page)).toBeFocused();
  await expect(chip(page)).toHaveText(name);
}

for (const colorScheme of ['light', 'dark'] as const) {
  test(`the button of a row searches the field of the value, ${colorScheme}`, async ({
    page,
    run,
  }, testInfo) => {
    await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
    await openPage(page, await run({ files: [things(testInfo.outputPath('things.jsonl'))] }));
    await searchIn(page, '1', ['colour'], 'colour');
    await expect(field(page)).toHaveAttribute('placeholder', 'Search in colour');
    await expect(field(page)).toHaveAccessibleDescription('Search in colour');
    await expect(page.locator('#search-count')).toHaveText('');
    expect(await findings(page)).toEqual([]);

    await page.keyboard.type('RED');
    await expect(page.locator('#search-count')).toHaveText(/^100 match · 33\.3%$/);
    await expect.poll(async () => (await numbers(page)).slice(0, 3)).toEqual(['1', '4', '7']);
    // One mark in each row: the other places of the word are not in the field.
    await expect(record(page, '1').locator('mark')).toHaveText(['red']);
    await expect(record(page, '1').locator('[data-path=\'["colour"]\'] mark')).toHaveText('red');
    expect(await findings(page)).toEqual([]);

    // Open, and with long lines wrapped, it is the same.
    await record(page, '1').locator('.gut .fold').click();
    await expect(record(page, '1').locator('mark')).toHaveCount(0);
    await expect(marks(page).first()).toHaveText('red');
    await toggleLook(page);
    await expect(page.locator('#viewport')).toHaveClass(/wrap/);
    await expect(rows(page).filter({ hasText: '"note"' }).first().locator('mark')).toHaveCount(0);
  });
}

test('a field of the items, a list, a name with a sign, and a filter beside it', async ({
  page,
  run,
}, testInfo) => {
  await openPage(page, await run({ files: [things(testInfo.outputPath('things.jsonl'))] }));
  await toggleLook(page);
  await searchIn(page, '1', ['items', 1, 'title'], 'items[*].title');
  await search(page, 'red');
  expect(await matches(page)).toBe(3);
  await expect.poll(() => numbers(page)).toEqual(['6', '106', '206']);
  await expect(marks(page)).toHaveText(['Red', 'Red', 'Red']);

  // The text stays, is selected, and is looked for in the next field at once.
  await searchIn(page, '106', ['tags', 0], 'tags');
  await expect(page.locator('#search-count')).toHaveText(/^75 match/);
  await page.keyboard.type('robot 3');
  await expect(page.locator('#search-count')).toHaveText(/^0 match/);
  await page.keyboard.press('Escape');
  await expect(chip(page)).toHaveText('tags');
  await toStart(page);
  await searchIn(page, '2', ['user-agent'], '"user-agent"');
  await page.keyboard.type('robot 3');
  await expect(page.locator('#search-count')).toHaveText(/^30 match/);
  await applyFilter(page, 'colour == "red"');
  expect(await matches(page)).toBe(10);
  await openExport(page);
  await expect(page.getByRole('dialog').locator('.where-line').first()).toHaveText(
    viewBar.wasSearchedIn('"user-agent"', 'robot 3'),
  );
  await page.keyboard.press('Escape');
  await openBulkChange(page, 'Remove a field');
  await expect(page.getByRole('dialog')).toContainText(viewBar.wasSearchedIn('"user-agent"', 'robot 3'));
});

test('the ways back to everything', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [things(testInfo.outputPath('things.jsonl'))] }));
  await searchIn(page, '1', ['colour'], 'colour');
  await page.keyboard.type('red');
  expect(await matches(page)).toBe(100);
  // The text stays, and is looked for everywhere.
  await page.getByRole('button', { name: viewBar.searchEverywhere }).click();
  await expect(chip(page)).toBeHidden();
  await expect(field(page)).toBeFocused();
  await expect(field(page)).toHaveValue('red');
  await expect(page.locator('#search-count')).toHaveText(/^300 match/);
  await page.keyboard.press('Escape');

  for (const key of ['Escape', 'Backspace']) {
    await searchIn(page, '1', ['colour'], 'colour');
    await page.keyboard.type('b');
    await page.keyboard.press(key);
    await expect(field(page)).toHaveValue('');
    await expect(chip(page)).toBeVisible();
    await page.keyboard.press(key);
    await expect(chip(page)).toBeHidden();
    await expect(field(page)).toBeFocused();
    await expect(field(page)).toHaveAttribute('placeholder', viewBar.search);
  }

  // Nothing is found in the field: the way to all records takes it away too.
  await searchIn(page, '1', ['colour'], 'colour');
  await page.keyboard.type('paint');
  await page.getByRole('button', { name: viewBar.showAll }).click();
  await expect(chip(page)).toBeHidden();
  await expect(record(page, '2')).toBeVisible();
});

test('the keyboard reaches the button of a row', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [things(testInfo.outputPath('things.jsonl'))] }));
  await page.locator('#viewport').focus();
  await page.keyboard.press('ArrowDown');
  for (let at = 0; at < 3; at++) await page.keyboard.press('.');
  await tabTo(page, button(page, viewBar.searchIn('colour')));
  await page.keyboard.press('Enter');
  await expect(field(page)).toBeFocused();
  await page.keyboard.type('blue');
  await page.keyboard.press('Enter');
  expect(await matches(page)).toBe(100);
  await field(page).focus();
  await page.keyboard.press('Shift+Tab');
  await expect(page.getByRole('button', { name: viewBar.searchEverywhere })).toBeFocused();
  await page.keyboard.press('Space');
  await expect(chip(page)).toBeHidden();
  await expect(field(page)).toBeFocused();
});

test('in an object it is the key of a line, or a field of the values', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('by-name.json');
  const users = Object.fromEntries(
    Array.from({ length: 40 }, (_, at) => [`user.${at}`, { plan: at % 2 ? 'gold' : 'free', of: 'gold' }]),
  );
  writeFileSync(path, JSON.stringify(users));
  await openPage(page, await run({ files: [path] }));
  await record(page, '3').locator('.num').click(ONLY_CURRENT);
  await button(page, viewBar.searchIn('"user.2"')).click();
  await expect(chip(page)).toHaveText('"user.2"');
  await page.keyboard.type('gold');
  expect(await matches(page)).toBe(1);
  await expect.poll(() => numbers(page)).toEqual(['3']);
  await page.keyboard.press('Escape');
  await toStart(page);
  await searchIn(page, '1', ['plan'], 'plan');
  await page.keyboard.type('gold');
  expect(await matches(page)).toBe(20);
  await expect(record(page, '2').locator('mark')).toHaveText(['gold']);
});

test('the field is there after a reload and a restart', async ({ page, run }, testInfo) => {
  const args = ['--session', 'work'];
  const program = await run({ args, files: [things(testInfo.outputPath('things.jsonl'))] });
  await openPage(page, program);
  await searchIn(page, '1', ['colour'], 'colour');
  await page.keyboard.type('red');
  const isThere = async () => {
    await expect(field(page)).toHaveValue('red');
    await expect(chip(page)).toHaveText('colour');
    await expect(page.locator('#search-count')).toHaveText(/^100 match/);
  };
  await isThere();
  await expect
    .poll(() => savedSessions(program).get('work')?.view)
    .toMatchObject({ wanted: { search: 'red', searchIn: { path: 'colour' } } });
  await page.reload();
  await isThere();
  await program.stop();
  await page.goto((await run({ args })).url);
  await isThere();
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 360, height: 700 }, hasTouch: true, isMobile: true });

  test('the field fits beside the text, and a finger can take it away', async ({ page, run }, testInfo) => {
    await openPage(page, await run({ files: [things(testInfo.outputPath('things.jsonl'))] }));
    await toggleLook(page);
    await searchIn(page, '1', ['items', 1, 'title'], 'items[*].title');
    await page.keyboard.type('red');
    await expect(page.locator('#search-clear')).toBeVisible();
    const box = async (selector: string) => {
      const found = await page.locator(selector).boundingBox();
      if (!found) throw new Error(`${selector} is not seen`);
      return { ...found, right: found.x + found.width };
    };
    const [all, name, text, clear] = await Promise.all(
      ['.search-field', '#search-in', '#search', '#search-clear'].map(box),
    );
    if (!all || !name || !text || !clear) throw new Error('four parts');
    expect(name.width).toBeLessThanOrEqual(all.width * 0.45 + 1);
    expect(text.width).toBeGreaterThanOrEqual(56);
    expect(text.x).toBeGreaterThanOrEqual(name.right);
    expect(clear.right).toBeLessThanOrEqual(all.right);
    const away = page.locator('#search-everywhere');
    expect((await box('#search-everywhere')).width).toBeGreaterThanOrEqual(30);
    await away.tap();
    await expect(chip(page)).toBeHidden();
    await expect(field(page)).toHaveValue('red');
  });
});
