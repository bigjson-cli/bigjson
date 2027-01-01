// Filtering with the real program: typing, the count, the marks, searching, the
// strip and the history, and what the reviews of the server found.

import {
  appendFileSync,
  copyFileSync,
  existsSync,
  readFileSync,
  statSync,
  truncateSync,
  writeFileSync,
} from 'node:fs';
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';
import * as bulkEdit from '../src/texts/bulk_edit.ts';
import * as common from '../src/texts/common.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as filterPopup from '../src/texts/filter_popup.ts';
import * as filters from '../src/texts/filters.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import * as records from '../src/texts/records.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  answered,
  applied,
  applyFilter,
  count,
  dialog,
  expect,
  goTo,
  hasMarks,
  matches,
  menuEntry,
  numbers,
  ONLY_CURRENT,
  openBulkChange,
  openCode,
  openExport,
  openPage,
  record,
  rows,
  savedSessions,
  screen,
  search,
  test,
  toggleLook,
  topNumber,
  zoomIntoOrders,
} from './page.ts';
import { dropFromMemory, generate, withLastLine } from './program.ts';

const twoThousand = () => generate('events.jsonl', { records: 2_000 });
const hundredThousand = () => generate('events.jsonl', { records: 100_000 });
const orders = () => generate('orders.json', { dataset: 'orders', records: 2_000 });
const large = () => generate('events.jsonl', { size: '2GiB' });
/** The large file with one more line, the only one with a field `needle`. */
const needle = () => withLastLine(large(), '2GiB-needle.jsonl', '{"needle":true}');

/** The records of a file of events, with their numbers. A broken line has no values. */
const lines = (path: string) => readFileSync(path, 'utf8').split('\n').filter(Boolean);
const levelOf = (line: string): string | undefined => {
  try {
    return (JSON.parse(line) as { level?: string }).level;
  } catch {
    return undefined;
  }
};

const skipElsewhere = () =>
  test.skip(
    process.platform !== 'linux',
    'Only Linux can drop a file from the page cache. Elsewhere the pass is done before a hand can act.',
  );

/** The note while a search runs; its group is the count. */
const CHECKED = records.searchingChecked(7).replace('7', '([\\d,]+)');

/** Opens the Open dialog of a loaded page and opens a file from the disk, not from the memory. */
async function openFromDisk(page: Page, path: string): Promise<void> {
  await page.locator('#empty-open').click();
  await page.getByRole('combobox', { name: pending.path }).fill(path);
  const open = page.getByRole('button', { name: sidebar.openFile, exact: true });
  await expect(open).toBeEnabled();
  dropFromMemory(path);
  await open.click();
}

test('filters by typing', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const field = await openCode(page);
  await page.keyboard.type('lev');
  await expect(page.getByRole('option', { name: /\blevel\b/ })).toBeVisible();
  await answered(page, 'lev');
  await page.keyboard.press('Tab');
  await expect(field).toHaveValue(/^level ?$/);
  await page.keyboard.type(' == "error"');
  await expect(field).toHaveValue('level == "error"');
  await page.keyboard.press('ControlOrMeta+Enter');

  const expected = lines(twoThousand()).filter((line) => levelOf(line) === 'error').length;
  expect(await matches(page)).toBe(expected);
  await screen(page);
  const shown = await rows(page).allTextContents();
  expect(shown.length).toBeGreaterThan(0);
  for (const row of shown) expect(row).toContain('"error"');
});

test('marks beside the thumb show where the matches of a long list lie', async ({ page, run }) => {
  await openPage(page, await run({ files: [hundredThousand()] }));
  await applyFilter(page, 'level == "error"');
  expect(await matches(page)).toBeGreaterThan(1_000);
  await expect.poll(() => hasMarks(page)).toBe(true);
  // A few matches are all in the page. Their place is counted in lines, and the marks are places in bytes.
  await applyFilter(page, '$line <= 60');
  expect(await matches(page)).toBe(60);
  await expect.poll(() => hasMarks(page)).toBe(false);
});

test('a typed filter is applied by Ctrl Enter, and the focus goes to the button', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await openCode(page);
  await page.keyboard.type('latency_ms > 500');
  // With the answer for the last letter the list has nothing to offer, and is gone.
  await answered(page, '500');
  await expect(page.getByRole('listbox', { name: layout.completions })).toBeHidden();
  await page.keyboard.press('ControlOrMeta+Enter');
  await matches(page);
  await expect(page.locator('#filter-button')).toBeFocused();
  await expect(applied(page)).toHaveText('latency_ms > 500');
});

test('searches in any letter case, beside the filter', async ({ page, run }) => {
  const path = twoThousand();
  await openPage(page, await run({ files: [path] }));
  const having = (text: string) => lines(path).filter((line) => line.toLowerCase().includes(text));
  await search(page, 'CHECKOUT');
  expect(await matches(page)).toBe(having('checkout').length);
  await expect(page.locator('#viewport')).toBeFocused();
  await expect(page.locator('#viewport mark').first()).toHaveText(/checkout/i);
  await expect(page.locator('#search-count')).toHaveText(/^[\d,]+ match · [\d.]+%$/);
  // Each narrows the list further, and each goes alone.
  await applyFilter(page, 'level == "info"');
  const both = having('checkout').filter((line) => levelOf(line) === 'info').length;
  expect(await matches(page)).toBe(both);
  await page.locator('#search-clear').click();
  await expect(page.locator('#search')).toBeFocused();
  await expect.poll(() => matches(page)).toBe(lines(path).filter((line) => levelOf(line) === 'info').length);
  await page.locator('#filter-remove').click();
  await expect(count(page)).toBeHidden();
});

test('every old control has a new place', async ({ page, run }) => {
  test.setTimeout(90_000);
  const [events, document] = [twoThousand(), orders()];
  await openPage(page, await run({ files: [events] }));
  const popup = page.getByRole('dialog', { name: layout.filter });
  const list = (name: string) => popup.getByRole('tab', { name, exact: true }).click();
  const press = (key: string) => page.keyboard.press(key);

  await test.step('the filter input, its suggestions, history, syntax, errors, and clear', async () => {
    await press('f');
    await list(filterPopup.suggested);
    await popup.locator('.lists .use').first().click();
    await list(filterPopup.syntax);
    await expect(popup.locator('.lists code').first()).toBeVisible();
    await popup.getByRole('button', { name: filterPopup.clear, exact: true }).click();
    await popup.getByRole('tab', { name: filterPopup.code }).click();
    await page.keyboard.type('level ==');
    await expect(popup.getByRole('button', { name: filterPopup.apply })).toBeDisabled();
    await page.keyboard.type(' "error"');
    await expect(popup).toContainText(filterPopup.notAppliedYet);
    await press('ControlOrMeta+Enter');
    await expect(applied(page)).toHaveText('level == "error"');
    await press('f');
    await list(filterPopup.recent);
    await expect(popup.locator('.lists .use')).toContainText(['level == "error"']);
    await press('Escape');
    await expect(popup).toHaveCount(0);
  });

  await test.step('the summary, the export, and the four changes', async () => {
    const found = await matches(page);
    await expect(page.locator('#search-count')).toContainText(`${found} match`);
    const box = page.getByRole('dialog');
    await openExport(page);
    await expect(box).toBeVisible();
    await press('Escape');
    for (const name of [
      bulkEdit.setField,
      bulkEdit.removeField,
      bulkEdit.renameField,
      bulkEdit.deleteMatches,
    ]) {
      await openBulkChange(page, name);
      await expect(box).toBeVisible();
      await press('Escape');
      await expect(box).toHaveCount(0);
    }
    await page.locator('#filter-remove').click();
    await expect(applied(page)).toBeHidden();
  });

  await test.step('the levels, collapse all, the colors, and long lines', async () => {
    const view = page.locator('#viewport');
    // A record that is open has its members on rows of their own.
    const first = record(page, '1');
    await view.focus();
    await press('Home');
    await expect(first).toContainText('"level"');
    await page.locator('#view-menu').click();
    await page.getByRole('menuitemradio', { name: '2' }).click();
    await expect(first).not.toContainText('"level"');
    await page.getByRole('menuitem', { name: viewBar.collapseAll }).click();
    await expect(first).toContainText('"level"');
    await press('Escape');
    await toggleLook(page, layout.colours);
    await expect(view).toHaveClass(/plain/);
    await toggleLook(page);
    await expect(view).toHaveClass(/wrap/);
  });

  await test.step('the keys', async () => {
    const field = page.locator('#search');
    await press('/');
    await expect(field).toBeFocused();
    await page.keyboard.type('checkout');
    await press('Enter');
    await expect(page.locator('#viewport')).toBeFocused();
    expect(await matches(page)).toBeGreaterThan(0);
    await press('/');
    await press('Escape');
    await expect(field).toHaveValue('');
    await press('Escape');
    await expect(page.locator('#viewport')).toBeFocused();
  });

  await test.step('the lists of a document, and the way back', async () => {
    await openPage(page, await run({ files: [document] }));
    await page.locator('#zoom-into').click();
    await page.getByRole('menuitem', { name: /^orders/ }).click();
    await expect(page.locator('#crumbs button')).toHaveCount(2);
    await page.locator('#crumbs button').first().click();
    await expect(page.locator('#zoom-into')).toBeVisible();
  });
});

test('a search stays through a lost connection, a file read again, and another file', async ({
  page,
  run,
}, testInfo) => {
  const [first, second] = ['first.jsonl', 'second.jsonl'].map((name) => testInfo.outputPath(name));
  if (!first || !second) throw new Error('No paths');
  const write = (path: string, texts: readonly string[]) =>
    writeFileSync(path, texts.map((text, n) => `${JSON.stringify({ n, text })}\n`).join(''));
  write(first, ['Pay', 'other', 'pay later', 'none']);
  write(second, ['none', 'repay']);
  let isCut = false;
  const sockets = new Set<{ close(): Promise<void> }>();
  await page.routeWebSocket(/\/ws$/, (socket) => {
    if (isCut) return void socket.close();
    socket.connectToServer();
    sockets.add(socket);
  });
  await openPage(page, await run({ files: [first, second] }));
  const field = page.locator('#search');
  const lost = page.locator('.banner.connection');
  await search(page, 'pay');
  expect(await matches(page)).toBe(2);

  // What is typed while there is no connection is looked for when it is back.
  isCut = true;
  for (const socket of sockets) await socket.close();
  await expect(lost).toBeVisible();
  await field.fill('later');
  await page.waitForTimeout(500); // longer than the pause behind the last key
  isCut = false;
  await expect(lost).toBeHidden();
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page)).toContainText('pay later');
  await expect(field).toHaveValue('later');
  expect(await matches(page)).toBe(1);

  await field.fill('pay');
  await expect(page.locator('#search-count')).toHaveText(/^2 match/);
  write(first, ['none', 'pay', 'PAY', 'pay', 'more', 'lines than before']);
  const changed = page.locator('.banner.disk');
  await changed.getByRole('button').first().click();
  await expect(changed).toBeHidden();
  await expect(field).toHaveValue('pay');
  await expect(page.locator('#search-count')).toHaveText(/^3 match/);
  await expect.poll(() => numbers(page)).toEqual(['2', '3', '4']);

  // One search is for all files.
  await page.locator('#files .file .open').filter({ hasText: 'second.jsonl' }).click();
  await expect(field).toHaveValue('pay');
  await expect(page.locator('#search-count')).toHaveText(/^1 match/);
  await expect(rows(page)).toContainText('repay');

  // The search alone narrows this list: the dialog, and the way to all records, say so.
  await openExport(page);
  const box = page.getByRole('dialog');
  await expect(box.locator('.where-line')).toHaveText([viewBar.wasSearched('pay')]);
  await page.keyboard.press('Escape');
  await search(page, 'nowhere');
  await page.getByRole('button', { name: viewBar.showAll }).click();
  await expect(rows(page)).toHaveCount(2);
  await expect(field).toHaveValue('');
});

test('a search that is too long is not sent, and the one before stays', async ({ page, run }) => {
  const sent: string[] = [];
  page.on('websocket', (socket) => {
    socket.on('framesent', ({ payload }) => {
      if (String(payload).includes('view.open')) sent.push(String(payload));
    });
  });
  await openPage(page, await run({ files: [twoThousand()] }));
  await search(page, 'checkout');
  const found = await matches(page);
  const before = sent.length;
  const long = 'x'.repeat(150_000);
  await search(page, long);
  await expect(page.locator('.toast').getByText(viewBar.searchTooLong, { exact: true })).toBeVisible();
  await expect(page.locator('#search')).toHaveValue(long);
  expect(sent).toHaveLength(before);
  await applyFilter(page, 'status >= 0');
  expect(await matches(page)).toBe(found);
  await expect(page.locator('.filter-popup')).toHaveCount(0);
  // The longest that is sent can be read by the program.
  await search(page, 'x'.repeat(50_000));
  await expect(page.locator('#search-count')).toHaveText(/^0 match/);
});

test('undo brings back a search that was emptied', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const field = page.locator('#search');
  await field.click();
  await page.keyboard.type('checkout');
  const found = await matches(page);
  await page.keyboard.press('Escape');
  await expect(field).toHaveValue('');
  await expect(field).toBeFocused();
  await expect(count(page)).toBeHidden();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(field).toHaveValue('checkout');
  expect(await matches(page)).toBe(found);
  // The same after the cross.
  await page.locator('#search-clear').click();
  await expect(field).toHaveValue('');
  await page.keyboard.press('ControlOrMeta+z');
  await expect(field).toHaveValue('checkout');
});

test('a long name, and one that turns the text around, stay in their places', async ({
  page,
  run,
}, testInfo) => {
  const path = testInfo.outputPath('names.json');
  writeFileSync(path, JSON.stringify({ ['long name '.repeat(40)]: [1, 2], short: [3] }));
  await openPage(page, await run({ files: [path] }));
  await page.locator('#zoom-into').click();
  const menu = page.locator('.zoom-lists .menu');
  expect((await menu.boundingBox())?.width).toBeLessThanOrEqual(362);
  const name = menu.locator('.text').first();
  expect(await name.evaluate((it) => it.scrollWidth > it.clientWidth)).toBe(true);
  await expect(name).toHaveCSS('text-overflow', 'ellipsis');
  await page.keyboard.press('Escape');

  await applyFilter(page, '$key == "a\u202eb" or $key == "short"');
  await expect(applied(page)).toBeVisible();
  const words = applied(page).locator('span[class^="t-"]');
  await expect(words.last()).toHaveText('"short"');
  const places = await words.evaluateAll((all) => all.map((it) => it.getBoundingClientRect().left));
  expect(places).toEqual(places.toSorted((a, b) => a - b));
});

/** One object with a user as each value. The names count from `user_0001`. */
function users(path: string, amount = 3_000): string {
  const members = Array.from({ length: amount }, (_, at) => {
    const name = `user_${String(at + 1).padStart(4, '0')}`;
    return [name, { plan: at % 100 === 0 ? 'gold' : 'free', note: at === 6 ? 'met at the pier' : 'none' }];
  });
  writeFileSync(path, JSON.stringify(Object.fromEntries(members)));
  return path;
}

test('an object is searched, and all files have one search', async ({ page, run }, testInfo) => {
  const path = users(testInfo.outputPath('users.json'));
  await openPage(page, await run({ files: [twoThousand(), orders(), path] }));
  const field = page.locator('#search');
  const found = page.locator('#search-count');
  const open = (name: string) => page.locator('#files .file .open').filter({ hasText: name }).click();
  const isObject = async (typed: string) => {
    await expect(field).toHaveValue(typed);
    await expect(field).toHaveAttribute('placeholder', viewBar.searchInObject);
    await expect(field).toHaveAccessibleName(viewBar.searchInObject);
    await expect(field).toBeEditable();
  };
  await open('events.jsonl');
  await expect(field).toHaveAttribute('placeholder', viewBar.search);
  await search(page, 'gold');
  await matches(page);

  await open('users.json');
  await isObject('gold');
  await expect(found).toHaveText(/^30 match · 1%$/);
  // It begins by itself after the last key.
  await search(page, '');
  await expect(page.locator('#search-clear')).toBeHidden();
  await expect(found).toHaveText('');
  await page.locator('#viewport').focus();
  await page.keyboard.press('/');
  await expect(field).toBeFocused();
  await page.keyboard.type('GOLD');
  await expect(found).toHaveText(/^30 match · 1%$/);
  await expect(field).toBeFocused();
  await expect.poll(async () => (await numbers(page)).slice(0, 3)).toEqual(['1', '101', '201']);
  await expect(page.locator('#viewport .flow .row mark').first()).toHaveText('gold');
  await page.keyboard.press('Escape');
  await isObject('');
  await expect(found).toHaveText('');
  await expect(record(page, '2')).toBeVisible();
  // With Enter at once, and together with a filter.
  await page.keyboard.type('gold');
  await page.keyboard.press('Enter');
  await expect(page.locator('#viewport')).toBeFocused();
  await expect(found).toHaveText(/^30 match/);
  await applyFilter(page, '$key startswith "user_10"');
  await expect(found).toHaveText(/^1 match/);
  await page.locator('#filter-remove').click();
  await expect(found).toHaveText(/^30 match/);

  // Nothing is found: what is said, and the way back.
  await search(page, 'nobody has this');
  await expect(page.locator('#viewport')).toContainText(viewBar.noMatchIn('users.json'));
  await page.getByRole('button', { name: viewBar.showAll }).click();
  await isObject('');
  await expect(rows(page).nth(5)).toBeVisible();
  await search(page, 'met at');
  await expect(found).toHaveText(/^1 match/);
  // Out of what was found, to all members around it.
  await rows(page).first().locator('.num').click(ONLY_CURRENT);
  await page
    .getByRole('group', { name: records.lineActions })
    .getByRole('button', { name: common.more })
    .click();
  await expect(page.getByRole('menuitem', { name: records.showInContext })).toContainText(
    records.clearsSearch,
  );
  await page.getByRole('menuitem', { name: records.showInContext }).click();
  await isObject('');
  await expect(record(page, '7')).toBeVisible();
  await expect(record(page, '8')).toBeVisible();
  await search(page, 'gold');

  // Another object has the same, and the lists too. A list in it has its own.
  await open('orders.json');
  await isObject('gold');
  await page.locator('#zoom-into').click();
  await page.getByRole('menuitem', { name: /^orders/ }).click();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  await expect(field).toHaveAttribute('placeholder', viewBar.search);
  await search(page, 'a');
  await matches(page);
  await page.keyboard.press('Backspace');
  await isObject('gold');
  await open('events.jsonl');
  await expect(field).toHaveValue('gold');
  await expect(found).toContainText('match');
  await open('users.json');
  await isObject('gold');
  await expect(found).toHaveText(/^30 match/);
});

test('an object that was zoomed into is searched', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('nested.json');
  const inner = Object.fromEntries(Array.from({ length: 300 }, (_, at) => [`k${at}`, `value ${at}`]));
  writeFileSync(path, JSON.stringify({ version: 1, inner }));
  await openPage(page, await run({ files: [path] }));
  await expect(page.locator('#zoom-into')).toBeVisible();
  await page.locator('#zoom-into').click();
  await page.getByRole('menuitem', { name: /^inner/ }).click();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  await expect(page.locator('#search')).toHaveAttribute('placeholder', viewBar.searchInObject);
  await search(page, 'value 29');
  expect(await matches(page)).toBe(11);
  await expect.poll(async () => (await numbers(page)).slice(0, 2)).toEqual(['30', '291']);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`a member is found by its key and marked in it, ${colorScheme}`, async ({ page, run }, testInfo) => {
    await page.emulateMedia({ colorScheme });
    await openPage(page, await run({ files: [users(testInfo.outputPath('users.json'))] }));
    // By the key alone: no value has it.
    await search(page, 'USER_0042');
    expect(await matches(page)).toBe(1);
    await expect.poll(() => numbers(page)).toEqual(['42']);
    const row = record(page, '42');
    const mark = row.locator('.k mark');
    const isMarked = async () => {
      await expect(row.locator('mark')).toHaveText(['user_0042']);
      await expect(mark).toBeVisible();
      const color = await mark.evaluate((it) => getComputedStyle(it).backgroundColor);
      expect(color).not.toMatch(/^(transparent|rgba\(0, 0, 0, 0\))$/);
      // What was found is seen already.
      await expect(row.locator('.found-at')).toHaveCount(0);
    };
    await isMarked();
    await row.locator('.gut .fold').click();
    await expect(rows(page)).toHaveCount(4);
    await isMarked();
    await toggleLook(page);
    await expect(page.locator('#viewport')).toHaveClass(/wrap/);
    await isMarked();
    await row.locator('.gut .fold').click();
    await expect(rows(page)).toHaveCount(1);
    await isMarked();
  });
}

test('the search of an object is there after a reload and a restart', async ({ page, run }, testInfo) => {
  const path = users(testInfo.outputPath('users.json'));
  const args = ['--session', 'work'];
  const program = await run({ args, files: [path] });
  await openPage(page, program);
  await search(page, 'gold');
  await applyFilter(page, '$key < "user_1000"');
  const isThere = async () => {
    await expect(page.locator('#search')).toHaveValue('gold');
    await expect(applied(page)).toHaveText('$key < "user_1000"');
    await expect(page.locator('#search-count')).toHaveText(/^10 match/);
  };
  await isThere();
  await expect
    .poll(() => savedSessions(program).get('work')?.view)
    .toMatchObject({
      wanted: { search: 'gold', filter: '$key < "user_1000"' },
      places: [{ container: [], filter: '$key < "user_1000"' }],
    });
  await page.reload();
  await isThere();
  await program.stop();
  await page.goto((await run({ args })).url);
  await isThere();
});

test('a bulk change of what a search found in an object changes these members alone', async ({
  page,
  run,
}, testInfo) => {
  const path = users(testInfo.outputPath('users.json'));
  const before = JSON.parse(readFileSync(path, 'utf8'));
  await openPage(page, await run({ files: [path] }));
  await expect(await menuEntry(page, viewBar.bulkEdit)).toContainText(viewBar.narrowFirst);
  await page.keyboard.press('Escape');
  // 100 of them by the key: 1000 to 1099. The gold ones by the value.
  const set = async (text: string, found: number, name: string) => {
    await search(page, text);
    // Empty until it is that of this search. The status bar can still have the one of before.
    await expect(page.locator('#search-count')).toHaveText(new RegExp(`^${found} match`));
    await openBulkChange(page, bulkEdit.setField);
    const box = dialog(page, bulkEdit.setTitle);
    await expect(box.locator('.where-line')).toHaveText([viewBar.wasSearched(text)]);
    await expect(box).toContainText(bulkEdit.affected(found));
    await box.getByLabel(bulkEdit.field).fill(name);
    await box.getByLabel(bulkEdit.valueAsJson).fill('true');
    await box.getByRole('button', { name: bulkEdit.add }).click();
    await expect(box).toHaveCount(0);
  };
  await set('USER_10', 100, 'late');
  await set('gold', 30, 'seen');
  await openExport(page);
  await expect(page.locator('.where-line')).toHaveText([viewBar.wasSearched('gold')]);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+s');
  type Users = Record<string, { plan: string }>;
  const wanted = Object.fromEntries(
    Object.entries(before as Users).map(([key, user]) => [
      key,
      {
        ...user,
        ...(key.startsWith('user_10') && { late: true }),
        ...(user.plan === 'gold' && { seen: true }),
      },
    ]),
  );
  await expect.poll(() => JSON.parse(readFileSync(path, 'utf8'))).toEqual(wanted);
});

test('with nothing on, the records stand right below the bar', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const top = (selector: string) => page.locator(selector).first().boundingBox();
  const bar = await top('.topbar');
  const first = await top('#viewport .flow .row');
  expect((first?.y ?? 0) - ((bar?.y ?? 0) + (bar?.height ?? 0))).toBe(45);
});

test('keeps the record on top', async ({ page, run }) => {
  const path = hundredThousand();
  await openPage(page, await run({ files: [path] }));
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill('50%');
  await page.keyboard.press('Enter');
  await expect(record(page, '1')).toHaveCount(0);
  // Until the index has come so far, the number is an estimate, with a sign before it.
  await expect.poll(() => topNumber(page)).toBeGreaterThan(40_000);
  const before = await topNumber(page);

  // The record on top, or the next one that matches.
  const all = lines(path);
  const expected = all.findIndex((line, at) => at >= before - 1 && levelOf(line) === 'info') + 1;
  expect(expected).toBeGreaterThanOrEqual(before);
  await applyFilter(page, 'level == "info"');
  await matches(page);
  expect(await topNumber(page)).toBe(expected);

  await page.locator('#filter-remove').click();
  await expect(count(page)).toBeHidden();
  expect(await topNumber(page)).toBe(expected);
});

test('finds one match at the end', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = needle();
  const program = await run();
  await page.goto(program.url);
  await openFromDisk(page, path);
  // The first record. While the file is indexed, it has no number yet, or an estimate.
  const first = rows(page).first();
  await expect(first).toContainText('{"ts":"2026-12-01T00:00:00.');
  await expect(first.locator('.num')).toHaveText(/^(≈?1)?$/);
  // What was read while opening is taken out again, so that the search takes long.
  dropFromMemory(path);
  await page.evaluate((note) => {
    const seen = { searched: new Set<string>(), counting: new Set<string>() };
    Object.assign(window, { seen });
    const look = () => {
      const view = document.querySelector('#viewport')?.textContent ?? '';
      const searched = new RegExp(note).exec(view)?.[1];
      if (searched) seen.searched.add(searched);
      const status = document.querySelector('#st-count')?.textContent ?? '';
      if (status.startsWith('Counting…')) seen.counting.add(status);
    };
    new MutationObserver(look).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  }, CHECKED);
  await applyFilter(page, 'needle == true');
  await expect(rows(page).filter({ hasText: '"needle"' })).toBeVisible({ timeout: 300_000 });
  await expect(count(page)).toContainText('1 match', { timeout: 300_000 });
  const seen = await page.evaluate(() => {
    const { searched, counting } = (window as unknown as { seen: Record<string, Set<string>> }).seen;
    return { searched: [...(searched ?? [])], counting: [...(counting ?? [])] };
  });
  const searched = seen.searched.map((text) => Number(text.replaceAll(',', '')));
  expect(searched.length, `searching…: ${searched}`).toBeGreaterThan(1);
  expect(searched).toEqual([...searched].sort((a, b) => a - b));
  expect(seen.counting.length, 'the progress in the status bar').toBeGreaterThan(0);
});

test('stops a search and a count', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = needle();
  let windows = 0;
  page.on('websocket', (socket) => {
    socket.on('framesent', ({ payload }) => {
      if ((JSON.parse(String(payload)) as { op: string }).op === 'view.window') windows += 1;
    });
  });
  await openPage(page, await run({ files: [path] }));
  dropFromMemory(path);
  await applyFilter(page, 'needle == true');
  await page.locator('#st-cancel').click();
  await expect(count(page)).toHaveText(/^Counting stopped at <?\d+%$/);
  await expect(page.locator('#st-cancel')).toBeHidden();
  await expect(page.locator('#count-progress')).toBeHidden();
  // The search too: no note says that it goes on, and nothing is dim.
  const viewport = page.locator('#viewport');
  const searchOn = viewport.getByRole('button', { name: common.goAhead });
  await expect(searchOn).toBeVisible();
  await expect(viewport).toContainText(records.searchStopped);
  await expect(viewport.getByText(records.searching)).toBeHidden();
  await expect(viewport.locator('.flow.waiting')).toHaveCount(0);
  // What has to come after a window that would have been asked for by itself.
  const asked = windows;
  await applyFilter(page, 'level ==');
  await expect(page.locator('.popup-state.error')).toBeVisible();
  expect(windows).toBe(asked);
  await page.keyboard.press('Escape');

  await searchOn.click();
  await expect(rows(page).filter({ hasText: '"needle"' })).toBeVisible({ timeout: 300_000 });
  await expect(searchOn).toBeHidden();
});

test('Continue goes to where a stopped jump was going', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = needle();
  await openPage(page, await run({ files: [path] }));
  await applyFilter(page, '$line < 260 or needle == true');
  await expect(record(page, '1')).toBeVisible();
  dropFromMemory(path);
  // The only match behind 40% is the last line of the file.
  await page.locator('#viewport').focus();
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill('40%');
  await page.keyboard.press('Enter');
  await page.locator('#st-cancel').click();
  const searchOn = page.getByRole('button', { name: common.goAhead });
  await expect(searchOn).toBeFocused();
  await expect(record(page, '1')).toBeVisible();
  await searchOn.click();
  await expect(rows(page).filter({ hasText: '"needle"' })).toBeVisible({ timeout: 300_000 });
  await expect(searchOn).toBeHidden();
});

test('scrolls while it counts', async ({ page, run }, testInfo) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = large();
  const sent = new Map<number, number>();
  const times: number[] = [];
  page.on('websocket', (socket) => {
    socket.on('framesent', ({ payload }) => {
      const message = JSON.parse(String(payload)) as { id: number; op: string };
      if (message.op === 'view.window') sent.set(message.id, performance.now());
    });
    socket.on('framereceived', ({ payload }) => {
      const message = JSON.parse(String(payload)) as { re?: number; ev?: string };
      const start = message.ev === undefined && message.re !== undefined ? sent.get(message.re) : undefined;
      if (start === undefined || message.re === undefined) return;
      times.push(performance.now() - start);
      sent.delete(message.re);
    });
  });
  await openPage(page, await run({ files: [path] }));
  dropFromMemory(path);
  await applyFilter(page, 'latency_ms > 100');
  await expect(count(page)).toContainText('Counting…');
  times.length = 0;
  let during = 0;
  await page.locator('#viewport').hover();
  for (let turn = 0; turn < 200; turn++) {
    await page.mouse.wheel(0, 600);
    if ((await count(page).textContent())?.startsWith('Counting…')) during = turn + 1;
  }
  await screen(page);
  await expect.poll(() => sent.size, { message: 'every window was answered' }).toBe(0);
  const sorted = [...times].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)] ?? 0;
  const note = `${times.length} windows, median ${median.toFixed(1)} ms, largest ${sorted.at(-1)?.toFixed(1)} ms, ${during} of 200 wheel events during the count`;
  testInfo.annotations.push({ type: 'windows', description: note });
  console.log(`${testInfo.project.name}: ${note}`);
  expect(times.length, note).toBeGreaterThan(5);
  expect(during, note).toBeGreaterThanOrEqual(20);
  expect(sorted.at(-1), note).toBeLessThan(1_000);
});

test('uses a suggestion and adds another', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await page.locator('#filter-button').click();
  const suggested = page.locator('.filter-popup .lists .list button');
  await expect(suggested.nth(1)).toBeVisible();
  const first = (await suggested.nth(0).locator('code').textContent()) ?? '';
  const second = (await suggested.nth(1).locator('code').textContent()) ?? '';
  await suggested.nth(0).click();
  await suggested.nth(1).click();
  await page.getByRole('button', { name: filterPopup.apply }).click();
  await matches(page);
  await expect(applied(page)).toHaveText(`${first} and ${second}`);
});

test('filters by a value and shows it in context', async ({ page, run }) => {
  await openPage(page, await run({ files: [hundredThousand()] }));
  // Not near the start: there is no room above to keep a record in its place.
  await goTo(page, '200');
  await record(page, '205').hover();
  const group = page.getByRole('group', { name: records.lineActions });
  await record(page, '205').locator('.gut').click(ONLY_CURRENT);
  await group.getByRole('button', { name: records.filterByThis }).click();
  // Without a picked value the menu says so; a click on a value picks it.
  await page.keyboard.press('Escape');
  await record(page, '205')
    .locator('[data-path]', { hasText: /^"(info|warn|error|debug)"$/ })
    .first()
    .click();
  await group.getByRole('button', { name: records.filterByThis }).click();
  const condition = page.getByRole('menuitem').first();
  const text = (await condition.textContent()) ?? '';
  expect(text).toContain('level');
  await condition.click();
  await expect(applied(page)).toHaveText(text);
  await matches(page);

  const row = record(page, '205');
  await expect(row).toBeVisible();
  // The count can be there before the rows of the new view, which take the place of the old ones once.
  let before = Number.NaN;
  await expect.poll(async () => (before = (await row.boundingBox())?.y ?? Number.NaN)).not.toBeNaN();
  await row.hover();
  await group.getByRole('button', { name: common.more }).click();
  await page.getByRole('menuitem', { name: /Show in context/ }).click();
  await expect(count(page)).toBeHidden();
  await expect(applied(page)).toBeHidden();
  await expect(record(page, '204')).toBeVisible();
  await screen(page);
  const after = (await row.boundingBox())?.y ?? 0;
  expect(Math.abs(after - before), `from ${before} to ${after}`).toBeLessThanOrEqual(1);
});

test('keeps the history', async ({ page, run }) => {
  const files = [twoThousand()];
  const first = await run({ files });
  await openPage(page, first);
  await applyFilter(page, 'level == "error"');
  await matches(page);
  await applyFilter(page, 'status >= 500');
  await matches(page);
  const entries = page.locator('.filter-popup .lists .list code');
  const openRecent = async () => {
    await page.locator('#filter-button').click();
    await page.getByRole('tab', { name: filterPopup.recent }).click();
  };
  await openRecent();
  await expect(entries).toHaveText(['status >= 500', 'level == "error"']);
  await page.locator('.filter-popup').getByRole('button', { name: filterBar.star }).last().click();
  await expect(page.locator('.filter-popup').getByRole('button', { name: filterBar.removeStar })).toHaveCount(
    1,
  );
  await first.stop();

  await openPage(page, await run({ files }));
  await openRecent();
  // The one with a star comes first now: no filter is applied.
  await expect(entries).toHaveText(['level == "error"', 'status >= 500']);
  await page.locator('.filter-popup').getByRole('button', { name: filterBar.clearHistory }).click();
  await expect(entries).toHaveText(['level == "error"']);
});

test('shows an error with its column', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await applyFilter(page, 'level ==');
  await expect(page.locator('.popup-state')).toContainText('column 9');
  await expect(record(page, '1')).toBeVisible();
  await expect(record(page, '2')).toBeVisible();
  await expect(count(page)).toBeHidden();
});

test('filters an object', async ({ page, run }) => {
  const path = orders();
  await openPage(page, await run({ files: [path], cwd: dirname(path) }));
  await applyFilter(page, '$key contains "a"');
  expect(await matches(page)).toBe(2);
  await screen(page);
  await expect(rows(page).filter({ hasText: '"meta"' })).toHaveCount(1);
  await expect(rows(page).filter({ hasText: '"generated_at"' })).toHaveCount(1);
  await expect(rows(page).filter({ hasText: '"orders"' })).toHaveCount(0);
});

test('follows a growing file under a filter', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('grows.jsonl');
  copyFileSync(twoThousand(), path);
  await openPage(page, await run({ files: [path] }));
  await applyFilter(page, 'level == "error"');
  const before = await matches(page);
  const added = [1, 2, 3, 4, 5].map((n) =>
    JSON.stringify({ level: n <= 2 ? 'error' : 'info', msg: `added ${n}` }),
  );
  appendFileSync(path, `${added.join('\n')}\n`);
  await expect.poll(() => matches(page)).toBe(before + 2);
});

test('fits a narrow window', async ({ page, run }) => {
  await page.setViewportSize({ width: 380, height: 720 });
  await openPage(page, await run({ files: [twoThousand()] }));
  await applyFilter(page, 'level == "error"');
  await matches(page);
  const found = await page.evaluate(() => {
    const faults: string[] = [];
    const nameOf = (element: Element) => element.id || element.className || element.tagName;
    const boxOf = (selector: string) => (document.querySelector(selector) as Element).getBoundingClientRect();
    // The top bar, the bar and the line with the filter: nothing lies over anything else.
    for (const bar of ['header', '.search-bar', '.filter-line']) {
      const controls = [
        ...document.querySelectorAll(`${bar} :is(button, input, nav, .search-count, #file-name)`),
      ]
        // The breadcrumb cuts its own buttons off: only its box is seen.
        .filter((element) => !element.matches('nav button'))
        .map((element) => ({ element, box: element.getBoundingClientRect() }))
        .filter(({ box }) => box.width > 0 && box.height > 0);
      if (controls.length < 2) faults.push(`${bar}: only ${controls.length} controls`);
      const outer = boxOf(bar);
      for (const [at, a] of controls.entries()) {
        const { top, bottom, right } = a.box;
        if (top < outer.top - 1 || bottom > outer.bottom + 1 || right > outer.right + 1) {
          faults.push(`${nameOf(a.element)} is cut by ${bar}`);
        }
        for (const b of controls.slice(at + 1)) {
          if (a.element.contains(b.element) || b.element.contains(a.element)) continue;
          const x = Math.min(a.box.right, b.box.right) - Math.max(a.box.left, b.box.left);
          const y = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
          if (x > 1 && y > 1) faults.push(`${nameOf(a.element)} over ${nameOf(b.element)}`);
        }
      }
    }
    // The count takes no room from what is typed.
    const input = boxOf('#search');
    if (input.width < 80) faults.push(`the search has ${input.width} pixels`);
    return faults;
  });
  expect(found).toEqual([]);
});

// ------------------------------------------ what the reviews of the server found

test('leaves counting when the file is cut', async ({ page, run }, testInfo) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = testInfo.outputPath('cut.jsonl');
  copyFileSync(large(), path);
  try {
    await openPage(page, await run({ files: [path] }));
    dropFromMemory(path);
    await applyFilter(page, 'needle == true');
    await expect(count(page)).toContainText('Counting…');
    truncateSync(path, Math.floor(statSync(path).size / 100));
    await expect(count(page)).not.toContainText('Counting…', { timeout: 60_000 });
    await expect(page.locator('#st-cancel')).toBeHidden();
    await expect(page.locator('#count-progress')).toBeHidden();
    await expect(page.locator('.banner').first()).toBeVisible();
  } finally {
    // It is large, and the next browser makes its own.
    if (existsSync(path)) truncateSync(path, 0);
  }
});

/** Holds back every `view.open` with a filter until `release` is called. */
async function holdFilteredViews(page: Page): Promise<() => void> {
  const held: (() => void)[] = [];
  let isReleased = false;
  await page.routeWebSocket(/\/ws$/, (socket) => {
    const server = socket.connectToServer();
    socket.onMessage((message) => {
      const { op, spec } = JSON.parse(String(message)) as { op: string; spec?: unknown };
      if (op === 'view.open' && spec && !isReleased) held.push(() => server.send(message));
      else server.send(message);
    });
  });
  return () => {
    isReleased = true;
    for (const send of held.splice(0)) send();
  };
}

test('shows no count of the view before while a filter is being applied', async ({ page, run }) => {
  const release = await holdFilteredViews(page);
  await openPage(page, await run({ files: [twoThousand()] }));
  await applyFilter(page, 'level == "error"');
  await expect(page.locator('.filter-popup')).toBeVisible();
  await expect(page.locator('#search-count')).toHaveText('');
  release();
  await matches(page);
  await expect(page.locator('#search-count')).toContainText('match');
});

for (const before of ['', 'level == "warn"']) {
  test(`Esc calls back a filter that is being applied${before && ', and keeps the earlier one'}`, async ({
    page,
    run,
  }) => {
    const sent: string[] = [];
    page.on('websocket', (socket) => {
      socket.on('framesent', ({ payload }) => sent.push((JSON.parse(String(payload)) as { op: string }).op));
    });
    let release = () => {};
    let isHolding = false;
    await page.routeWebSocket(/\/ws$/, (socket) => {
      const server = socket.connectToServer();
      socket.onMessage((message) => {
        const { op, spec } = JSON.parse(String(message)) as { op: string; spec?: unknown };
        const held = () => server.send(message);
        if (isHolding && op === 'view.open' && spec) release = held;
        else server.send(message);
      });
    });
    await openPage(page, await run({ files: [twoThousand()] }));
    if (before) {
      await applyFilter(page, before);
      await matches(page);
    }
    const isApplied = async () => {
      if (before) await expect(applied(page)).toHaveText(before);
      else await expect(applied(page)).toBeHidden();
    };
    const shown = await screen(page);
    const counted = (await count(page).textContent()) ?? '';

    isHolding = true;
    await applyFilter(page, 'level == "error"');
    await expect.poll(() => release.name).toBe('held');
    await page.keyboard.press('Escape');
    await expect(page.locator('.filter-popup')).toHaveCount(0);
    await isApplied();
    const closed = sent.filter((op) => op === 'view.close').length;
    release();
    // The view comes, and is closed at once: nobody wants it.
    await expect.poll(() => sent.filter((op) => op === 'view.close').length).toBeGreaterThan(closed);
    await isApplied();
    // The line that says so takes the room of a record or two.
    const now = await screen(page);
    expect(now.length).toBeGreaterThan(10);
    expect(now).toEqual(shown.slice(0, now.length));
    expect((await count(page).textContent()) ?? '').toBe(counted);
    // The draft stays, and the history has nothing of it.
    await expect(page.locator('#filter-differs')).toBeVisible();
    await page.locator('#filter-button').click();
    await page.getByRole('tab', { name: filterPopup.recent }).click();
    await expect(page.locator('.filter-popup .lists .list code')).toHaveText(before ? [before] : []);
  });
}

test('tells why a filter is refused without a place', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  // WebKit cuts the text of a field at 524,288 characters, so the text is long in
  // bytes and not in characters: each of these takes three.
  await applyFilter(page, `msg contains "${'€'.repeat(400_000)}"`);
  await expect(page.locator('.popup-state')).toHaveText(filters.tooLong);
  await expect(record(page, '1')).toBeVisible();
});

/** A message of the program, as far as this test changes it. */
interface Told {
  ev?: string;
  records?: unknown;
  view?: { records: number | null; end: number | null };
  file?: { records: number | null };
  files?: { id: number; size: number; records: number | null }[];
}

/**
 * The page is told that the file is not indexed yet: no number of records, an estimate
 * for each record, and no `index.progress`, until `release` is called. The release
 * program has nothing that holds its index back, and an index that is raced against
 * is sometimes done first. So it is what the page is told that is held.
 */
async function holdTheIndex(page: Page, total: number): Promise<() => void> {
  let isHeld = true;
  let finish = () => {};
  await page.routeWebSocket(/\/ws$/, (socket) => {
    const server = socket.connectToServer();
    server.onMessage((data) => {
      const message = JSON.parse(String(data)) as Told;
      for (const { id, size } of message.files ?? []) {
        finish = () => {
          const facts = { file: id, container: [], bytes: size, records: total, done: true };
          socket.send(JSON.stringify({ ev: 'index.progress', ...facts }));
        };
      }
      if (!isHeld) socket.send(data);
      else if (message.ev !== 'index.progress') {
        if (Array.isArray(message.records)) {
          message.records = (message.records as { number: number }[]).map((record) => {
            return { ...record, number: null, estimate: record.number };
          });
        }
        if (message.view) Object.assign(message.view, { records: null, end: null });
        for (const file of [message.file, ...(message.files ?? [])])
          if (file instanceof Object) file.records = null;
        socket.send(JSON.stringify(message));
      }
    });
  });
  return () => {
    isHeld = false;
    finish();
  };
}

test('shows an estimated number and then the exact one', async ({ page, run }) => {
  const release = await holdTheIndex(page, 2_000);
  await page.goto((await run({ files: [twoThousand()] })).url);
  // Not `openPage`: it waits for a record with the number 1, which none has yet.
  await expect(rows(page).first()).toBeVisible();
  await applyFilter(page, 'level == "error"');
  await matches(page);
  await screen(page);
  await expect(page.locator('#st-index')).toHaveText(/^indexing/);
  const estimates = await numbers(page);
  expect(estimates.length).toBeGreaterThan(5);
  for (const number of estimates) expect(number).toMatch(/^≈[\d,]+$/);

  release();
  await expect(page.locator('#st-index')).toHaveText('indexed');
  await expect.poll(() => numbers(page)).toEqual(estimates.map((number) => number.slice(1)));
});

/** The numbers of the rows, as they were seen at any moment, that are estimates. */
const watchForEstimates = (page: Page) =>
  page.evaluate(() => {
    const seen = new Set<string>();
    Object.assign(window, { seen });
    const look = () => {
      for (const number of document.querySelectorAll('#viewport .flow .num')) {
        if (number.textContent?.startsWith('≈')) seen.add(number.textContent);
      }
    };
    new MutationObserver(look).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  });

// The test above holds what the page is told. This one takes what the program says,
// and so races its index: it has three tries.
test('shows an estimate of the program before the index is done', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = large();
  let estimates = 0;
  for (let attempt = 1; attempt <= 3 && estimates === 0; attempt++) {
    const program = await run();
    await page.goto(program.url);
    await openFromDisk(page, path);
    await expect(page.locator('#viewport .thumb')).toBeVisible();
    await watchForEstimates(page);
    await page.locator('#viewport').focus();
    await page.keyboard.press('End');
    await expect(page.locator('#st-index')).toHaveText('indexed', { timeout: 300_000 });
    estimates = await page.evaluate(() => (window as unknown as { seen: Set<string> }).seen.size);
    await program.stop();
  }
  expect(estimates, 'estimated numbers seen in three tries').toBeGreaterThan(0);
});

test('filters in a zoomed list', async ({ page, run }) => {
  const path = orders();
  await openPage(page, await run({ files: [path], cwd: dirname(path) }));
  await zoomIntoOrders(page);
  await applyFilter(page, 'status == "paid"');
  expect(await matches(page)).toBeGreaterThan(0);
  await screen(page);
  for (const row of await rows(page).allTextContents()) expect(row).toContain('"paid"');
});
