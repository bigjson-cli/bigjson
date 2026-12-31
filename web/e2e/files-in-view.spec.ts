// The files in view (design of the simple view, section 7) with the real program: the choice, the
// matches of every file, and what a session keeps of both.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import * as banners from '../src/texts/banners.ts';
import * as common from '../src/texts/common.ts';
import * as inView from '../src/texts/files_in_view.ts';
import * as records from '../src/texts/records.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  applied,
  applyFilter,
  expect,
  numbers,
  openPage,
  record,
  rows,
  savedSessions,
  search,
  test,
} from './page.ts';

const write = (folder: string, name: string, from: number, count: number): string => {
  const path = join(folder, name);
  const line = (n: number) => `${JSON.stringify({ n, of: name })}\n`;
  writeFileSync(path, Array.from({ length: count }, (_, at) => line(from + at)).join(''));
  return path;
};

test('chooses files, says the matches of each, and comes back', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const files = [
    write(folder, 'a.jsonl', 0, 1_000),
    write(folder, 'b.jsonl', 900, 200),
    write(folder, 'c.jsonl', 0, 10),
  ];
  const one = join(folder, 'one.json');
  writeFileSync(one, '{"n": 950}');
  const args = ['--session', 'work'];
  const program = await run({ args, files: [...files, one] });
  await page.goto(program.url);
  const row = (name: string) => page.locator('#files .file').filter({ hasText: name });
  const box = (name: string) => page.getByRole('checkbox', { name: inView.inViewName(name) });
  const matches = (name: string) => row(name).locator('.matches');
  const all = page.locator('.all-files');

  await row('a.jsonl').locator('.open').click();
  await expect(record(page, '1')).toBeVisible();
  await applyFilter(page, 'n >= 900');
  // Every one of them is counted, whatever is in view.
  await expect(matches('a.jsonl')).toHaveText(/^100 match · /);
  await expect(matches('b.jsonl')).toHaveText(/^200 match · /);
  await expect(matches('c.jsonl')).toHaveText('0 match');
  await expect(matches('one.json')).toHaveCount(0);
  await expect(all.locator('.matches')).toHaveText(/^300 match · /);

  await box('b.jsonl').click();
  await expect(page.locator('#file-name')).toHaveText(inView.filesTitle(2));
  await expect(box('one.json')).toHaveAttribute('aria-disabled', 'true');
  await all.locator('.open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  await page.keyboard.press('Enter');
  await expect(page.locator('#file-name')).toHaveText(inView.filesTitle(2));
  // By keys: Space is the box, and all of them are chosen at once.
  await page.keyboard.press('ArrowDown');
  await expect(row('a.jsonl').locator('.open')).toBeFocused();
  await page.keyboard.press('Space');
  await expect(box('a.jsonl')).not.toBeChecked();
  await expect(record(page, '1')).toContainText('"n":900');
  await page.keyboard.press('ControlOrMeta+a');
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  await box('c.jsonl').click();
  await expect(page.locator('#file-name')).toHaveText(inView.filesTitle(2));

  // The page tells the session some seconds later.
  await expect
    .poll(() => savedSessions(program).get('work')?.view)
    .toMatchObject({
      chosen: files.slice(0, 2),
      wanted: { filter: 'n >= 900' },
    });
  await program.stop();
  const next = await run({ args });
  await page.goto(next.url);
  await expect(page.locator('#file-name')).toHaveText(inView.filesTitle(2));
  await expect(applied(page)).toHaveText('n >= 900');
  await expect(box('a.jsonl')).toBeChecked();
  await expect(box('b.jsonl')).toBeChecked();
  await expect(box('c.jsonl')).not.toBeChecked();
  await expect(all.locator('.matches')).toHaveText(/^300 match · /);

  // One object has the same filter, also after the next start. No key of it matches.
  await row('one.json').locator('.open').click();
  const isObject = async () => {
    await expect(page.locator('#file-name')).toHaveText('one.json');
    await expect(applied(page)).toHaveText('n >= 900');
    await expect(page.locator('#viewport')).toContainText(viewBar.noMatchIn('one.json'));
    await expect(page.getByRole('button', { name: viewBar.lookInAll(300) })).toBeVisible();
    await expect(all.locator('.matches')).toHaveText(/^300 match · /);
  };
  await isObject();
  await expect
    .poll(() => savedSessions(next).get('work')?.view)
    .toMatchObject({ chosen: [one], wanted: { filter: 'n >= 900' } });
  await next.stop();
  await page.goto((await run({ args })).url);
  await isObject();
  await row('b.jsonl').locator('.open').click();
  await expect(applied(page)).toHaveText('n >= 900');
  await expect(rows(page).first()).toBeVisible();
  await row('one.json').locator('.open').click();
  await page.getByRole('button', { name: viewBar.lookInAll(300) }).click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(3));
  await expect(applied(page)).toHaveText('n >= 900');
});

/** An object with 300 keys, and a list of 30 records. Every third value in both is `gold`. */
function objectAndList(folder: string): string[] {
  const plan = (n: number) => ['gold', 'free', 'free'][n % 3];
  const [object, list] = [join(folder, 'users.json'), join(folder, 'orders.jsonl')];
  const users = Array.from({ length: 300 }, (_, n) => [`user${n}`, { plan: plan(n), n }]);
  writeFileSync(object, JSON.stringify(Object.fromEntries(users)));
  const orders = Array.from(
    { length: 30 },
    (_, n) => `${JSON.stringify({ n, plan: plan(n), user0: 'gold' })}\n`,
  );
  writeFileSync(list, orders.join(''));
  return [object, list];
}

test('a click on another file keeps the search and the filter, also with one object', async ({
  page,
  run,
}, testInfo) => {
  const args = ['--session', 'work'];
  const program = await run({ args, files: objectAndList(testInfo.outputPath('.')) });
  await openPage(page, program);
  const field = page.locator('#search');
  const chip = page.locator('#search-in');
  const found = page.locator('#search-count');
  const open = (name: string) => page.locator('#files .file .open').filter({ hasText: name }).click();
  const shows = async (name: string, typed: string, count: RegExp, first: string[]) => {
    await expect(page.locator('#file-name')).toHaveText(name);
    await expect(field).toHaveValue(typed);
    await expect(found).toHaveText(count);
    // Each file has kept its place.
    await page.locator('#viewport').focus();
    await page.keyboard.press('Home');
    await expect.poll(async () => (await numbers(page)).slice(0, first.length)).toEqual(first);
  };

  await test.step('a search', async () => {
    await open('users.json');
    await search(page, 'gold');
    await shows('users.json', 'gold', /^100 match/, ['1', '4', '7']);
    await search(page, '"free"');
    await shows('users.json', '"free"', /^200 match/, ['2', '3', '5']);
    await open('orders.jsonl');
    await shows('orders.jsonl', '"free"', /^20 match/, ['2', '3', '5']);
    await open('users.json');
    await shows('users.json', '"free"', /^200 match/, ['2', '3', '5']);
  });

  await test.step('a filter beside it', async () => {
    await applyFilter(page, 'n < 9');
    await shows('users.json', '"free"', /^6 match/, ['2', '3', '5']);
    await open('orders.jsonl');
    await expect(applied(page)).toHaveText('n < 9');
    await shows('orders.jsonl', '"free"', /^6 match/, ['2', '3', '5']);
    await page.locator('#filter-remove').click();
    await open('users.json');
    await expect(applied(page)).toBeHidden();
    await shows('users.json', '"free"', /^200 match/, ['2', '3', '5']);
  });

  await test.step('a field, the key of a line and then a field of the values', async () => {
    await search(page, '');
    await expect(found).toHaveText('');
    await page.locator('#viewport').focus();
    await page.keyboard.press('Home');
    await record(page, '1').locator('.num').click();
    await page.getByRole('button', { name: viewBar.searchIn('user0') }).click();
    await page.keyboard.type('gold');
    await shows('users.json', 'gold', /^1 match/, ['1']);
    await open('orders.jsonl');
    await expect(chip).toHaveText('user0');
    await shows('orders.jsonl', 'gold', /^30 match/, ['1', '2', '3']);
    await expect(record(page, '2').locator('mark')).toHaveText(['gold']);
    await open('users.json');
    await expect(chip).toHaveText('user0');
    await shows('users.json', 'gold', /^1 match/, ['1']);
  });

  await test.step('after a reload and a new start, with the object on the screen', async () => {
    await applyFilter(page, '$key != "x"');
    await expect
      .poll(() => savedSessions(program).get('work')?.view)
      .toMatchObject({
        chosen: [expect.stringContaining('users.json')],
        wanted: { search: 'gold', searchIn: { key: 'user0' }, filter: '$key != "x"' },
      });
    const isThere = async () => {
      await expect(applied(page)).toHaveText('$key != "x"');
      await expect(chip).toHaveText('user0');
      await shows('users.json', 'gold', /^1 match/, ['1']);
    };
    await page.reload();
    await isThere();
    await program.stop();
    await page.goto((await run({ args })).url);
    await isThere();
    await open('orders.jsonl');
    await shows('orders.jsonl', 'gold', /^30 match/, ['1', '2', '3']);
  });
});

test('a list that another program makes one object keeps the search, and so does the list again', async ({
  page,
  run,
}, testInfo) => {
  const folder = testInfo.outputPath('.');
  const path = join(folder, 'c.json');
  writeFileSync(path, '[{"t":"red"},{"t":"blue"}]');
  await openPage(page, await run({ files: [path, write(folder, 'a.jsonl', 0, 3)] }));
  const field = page.locator('#search');
  const open = (name: string) => page.locator('#files .file .open').filter({ hasText: name }).click();
  await open('c.json');
  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(2));
  await search(page, 'red');
  await expect(rows(page)).toHaveCount(1);

  writeFileSync(path, '{"x":"red","b":"blue","c":3}');
  await page.locator('.banner.disk').getByRole('button', { name: banners.reload }).click();
  await expect(field).toHaveAttribute('placeholder', viewBar.searchInObject);
  await expect(field).toHaveValue('red');
  await expect(rows(page)).toHaveCount(1);
  await expect(page.locator('#viewport')).toContainText('"x"');
  writeFileSync(path, '[{"t":"red"},{"t":"blue"},{"t":"red"}]');
  await page.locator('.banner.disk').getByRole('button', { name: banners.reload }).click();
  await expect(field).toHaveAttribute('placeholder', viewBar.search);
  await expect(field).toHaveValue('red');
  await expect(rows(page)).toHaveCount(2);
});

test('a file that is read as one object leaves the list of records, and comes back', async ({
  page,
  run,
  context,
}, testInfo) => {
  const folder = testInfo.outputPath('.');
  const one = join(folder, 'one.jsonl');
  writeFileSync(one, '{"x": 1}\n');
  const files = [write(folder, 'a.jsonl', 0, 3), write(folder, 'b.jsonl', 10, 3), one];
  const program = await run({ files });
  const other = await context.newPage();
  const title = (tab: Page) => tab.locator('#file-name');
  const row = (name: string) => page.locator('#files .file').filter({ hasText: name });
  const box = (name: string) => page.getByRole('checkbox', { name: inView.inViewName(name) });
  const reopen = async (entry: string) => {
    await row('one.json').hover();
    await row('one.json').getByRole('button', { name: common.more }).click();
    await page.getByRole('menuitem', { name: entry }).click();
  };
  for (const tab of [page, other]) {
    await tab.goto(program.url);
    await tab.locator('.all-files .open').click();
    await expect(title(tab)).toHaveText(inView.allTitle(3));
  }

  // A page behind another one draws slowly.
  await page.bringToFront();
  await reopen(sidebar.reopenJson);
  // Where it was asked for, it is shown alone; the other tab goes on with those that are left.
  await expect(title(page)).toHaveText('one.jsonl');
  await expect(rows(page)).toHaveCount(1);
  await expect(page.locator('#viewport')).toContainText('"x"');
  await expect(title(other)).toHaveText(inView.allTitle(2));
  await expect(rows(other)).toHaveCount(6);
  await expect(other.locator('#viewport')).not.toContainText(records.searching);
  await expect(box('one.jsonl')).toHaveAttribute('aria-disabled', 'true');
  // A click on its name leads back to the others.
  await row('one.jsonl').locator('.open').click();
  await expect(title(page)).toHaveText(inView.allTitle(2));
  await expect(page).toHaveTitle(new RegExp(inView.allTitle(2)));
  await expect(rows(page)).toHaveCount(6);

  await reopen(sidebar.reopenJsonl);
  await box('one.jsonl').click();
  await expect(title(page)).toHaveText(inView.allTitle(3));
  await expect(rows(page)).toHaveCount(7);

  await test.step('only one other file is in view', async () => {
    await box('a.jsonl').click();
    await expect(title(page)).toHaveText(inView.filesTitle(2));
    await reopen(sidebar.reopenJson);
    await expect(title(page)).toHaveText('one.jsonl');
    await row('one.jsonl').locator('.open').click();
    await expect(title(page)).toHaveText('b.jsonl');
    await expect(rows(page)).toHaveCount(3);
    await reopen(sidebar.reopenJsonl);
    await page.locator('.all-files .open').click();
    await expect(title(page)).toHaveText(inView.allTitle(3));
    await expect(rows(page)).toHaveCount(7);
  });
});

test('has no All files for two files that are one object', async ({ page, run }, testInfo) => {
  const object = (name: string, key: string) => {
    const path = join(testInfo.outputPath('.'), name);
    writeFileSync(path, `{"${key}": 1}`);
    return path;
  };
  const program = await run({ files: [object('left.json', 'west'), object('right.json', 'east')] });
  await page.goto(program.url);
  const names = page.locator('#files .file .open');
  await expect(names).toHaveCount(2);
  await expect(page.locator('#files h2')).toHaveText(sidebar.files);
  await expect(page.locator('.all-files')).toBeHidden();
  await expect(page.locator('#files').getByRole('checkbox')).toHaveCount(0);
  // The rows that scroll below the head do not touch it.
  await expect(page.locator('#files .file-head')).toHaveCSS('border-bottom-width', '1px');

  for (const [name, key] of [
    ['right.json', 'east'],
    ['left.json', 'west'],
  ] as const) {
    await names.filter({ hasText: name }).click();
    await expect(page.locator('#file-name')).toHaveText(name);
    await expect(page.locator('#viewport')).toContainText(key);
  }
});

test('shows a file by Space where one list and one object leave no choice', async ({
  page,
  run,
}, testInfo) => {
  const folder = testInfo.outputPath('.');
  const object = join(folder, 'single.json');
  writeFileSync(object, '{"west": 1}');
  const program = await run({ files: [object, write(folder, 'many.jsonl', 0, 3)] });
  await page.goto(program.url);
  const names = page.locator('#files .file .open');
  await expect(names).toHaveCount(2);
  await expect(page.locator('.all-files')).toBeHidden();

  for (const name of ['many.jsonl', 'single.json']) {
    await names.filter({ hasText: name }).focus();
    await page.keyboard.press('Space');
    await expect(page.locator('#file-name')).toHaveText(name);
    // Once more: it stays, and nothing leads back.
    await page.keyboard.press('Space');
    await expect(names.filter({ hasText: name })).toHaveAttribute('aria-current', 'true');
    await expect(page.locator('#file-name')).toHaveText(name);
  }
});
