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
  ONLY_CURRENT,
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
  await expect(matches('one.json')).toHaveText('0 match');
  await expect(all.locator('.matches')).toHaveText(/^300 match · /);

  await box('b.jsonl').click();
  await expect(page.locator('#file-name')).toHaveText(inView.filesTitle(2));
  await all.locator('.open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(4));
  await all.getByRole('checkbox').click();
  await expect(page.locator('#file-name')).toHaveText(inView.filesTitle(2));
  // By keys: from box to box, and all of them are chosen at once.
  await page.keyboard.press('ArrowDown');
  await expect(box('a.jsonl')).toBeFocused();
  await page.keyboard.press('Space');
  await expect(box('a.jsonl')).not.toBeChecked();
  await expect(record(page, '1')).toContainText('"n":900');
  await page.keyboard.press('ControlOrMeta+a');
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(4));
  await box('c.jsonl').click();
  await box('one.json').click();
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
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(4));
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
    await record(page, '1').locator('.num').click(ONLY_CURRENT);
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
  // Both files stay in view, and one of them is a list.
  await expect(rows(page).locator('.code')).toHaveText(['"x": "red"']);
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(2));
  await expect(field).toHaveAttribute('placeholder', viewBar.search);
  await expect(field).toHaveValue('red');
  writeFileSync(path, '[{"t":"red"},{"t":"blue"},{"t":"red"}]');
  await page.locator('.banner.disk').getByRole('button', { name: banners.reload }).click();
  await expect(rows(page)).toHaveCount(2);
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(2));
  await expect(field).toHaveValue('red');
});

test('a file that is read as one object stays with the others, here and in another tab', async ({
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
  for (const tab of [page, other]) {
    // The row is that of a key now: its name stands before the value.
    await expect(rows(tab).last().locator('.code')).toHaveText('"x": 1');
    await expect(rows(tab)).toHaveCount(7);
    await expect(title(tab)).toHaveText(inView.allTitle(3));
    await expect(tab.locator('#viewport')).not.toContainText(records.searching);
  }
  await expect(box('one.jsonl')).toBeChecked();
  await expect(row('one.jsonl').locator('.info')).toContainText('1 key');

  await reopen(sidebar.reopenJsonl);
  for (const tab of [page, other]) {
    await expect(rows(tab).last().locator('.code')).toHaveText('{"x":1}');
    await expect(rows(tab)).toHaveCount(7);
    await expect(title(tab)).toHaveText(inView.allTitle(3));
  }
});

test('two files that are one object each have All files and a box each', async ({ page, run }, testInfo) => {
  const object = (name: string, key: string) => {
    const path = join(testInfo.outputPath('.'), name);
    writeFileSync(path, `{"${key}": 1}`);
    return path;
  };
  const program = await run({ files: [object('left.json', 'west'), object('right.json', 'east')] });
  await page.goto(program.url);
  const names = page.locator('#files .file .open');
  await expect(names).toHaveCount(2);
  await expect(page.locator('#files').getByRole('checkbox')).toHaveCount(3);
  // The rows that scroll below the head do not touch it.
  await expect(page.locator('#files .file-head')).toHaveCSS('border-bottom-width', '1px');

  for (const [name, key] of [
    ['right.json', 'east'],
    ['left.json', 'west'],
  ] as const) {
    await names.filter({ hasText: name }).click();
    await expect(page.locator('#file-name')).toHaveText(name);
    await expect(page.locator('#place-line')).toContainText(name);
    await expect(page.locator('#viewport')).toContainText(key);
  }

  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(2));
  await expect(rows(page).locator('.code')).toHaveText(['"west": 1', '"east": 1']);
  // Nothing in view is a list, so all of it is keys.
  await expect(page.locator('.all-files .info')).toContainText('2 keys');
  await expect(page.locator('#st-records')).toHaveText('2 keys');
  await expect(page.locator('#search')).toHaveAttribute('placeholder', viewBar.searchInObject);
  await expect(page.locator('#place-line')).toBeHidden();
});

test('Space on the name of an object shows it alone, and on its box adds it', async ({
  page,
  run,
}, testInfo) => {
  const folder = testInfo.outputPath('.');
  const object = join(folder, 'single.json');
  writeFileSync(object, '{"west": 1}');
  const program = await run({ files: [object, write(folder, 'many.jsonl', 0, 3)] });
  await page.goto(program.url);
  const names = page.locator('#files .file .open');
  const box = (name: string) => page.getByRole('checkbox', { name: inView.inViewName(name) });
  await names.filter({ hasText: 'many.jsonl' }).click();
  await names.filter({ hasText: 'single.json' }).focus();
  await page.keyboard.press('Space');
  await expect(page.locator('#file-name')).toHaveText('single.json');
  await expect(rows(page)).toHaveCount(1);
  await box('many.jsonl').focus();
  await page.keyboard.press('Space');
  await expect(box('single.json')).toBeChecked();
  await expect(box('many.jsonl')).toBeChecked();
  await expect(rows(page)).toHaveCount(4);
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Space');
  await expect(page.locator('#file-name')).toHaveText('many.jsonl');
});

test('a name chooses that file alone, and a box adds or takes out', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const items = join(folder, 'items.jsonl');
  const item = (_: unknown, n: number) => `${JSON.stringify({ n, plan: n % 3 ? 'free' : 'gold' })}\n`;
  writeFileSync(items, Array.from({ length: 30 }, item).join(''));
  await openPage(page, await run({ files: [...objectAndList(folder), items] }));

  // What the search and the filter leave of each file, so that the rows say which files are in view.
  const matches = { 'users.json': 3, 'orders.jsonl': 9, 'items.jsonl': 3 };
  type Name = keyof typeof matches;
  const names = Object.keys(matches) as Name[];
  const name = (file: Name) => page.locator('#files .file').filter({ hasText: file }).locator('.open');
  const box = (file: Name) => page.getByRole('checkbox', { name: inView.inViewName(file) });
  const allName = page.locator('.all-files .open');
  const allBox = page.getByRole('checkbox', { name: inView.allInView });
  const shows = async (...files: Name[]) => {
    const [only, ...others] = files;
    const title =
      others.length === 0
        ? (only as string)
        : files.length === names.length
          ? inView.allTitle(files.length)
          : inView.filesTitle(files.length);
    await expect(page.locator('#file-name')).toHaveText(title);
    for (const file of names) await expect(box(file)).toBeChecked({ checked: files.includes(file) });
    await expect(allBox).toHaveAttribute(
      'aria-checked',
      files.length === names.length ? 'true' : others.length > 0 ? 'mixed' : 'false',
    );
    await expect(rows(page)).toHaveCount(files.reduce((sum, file) => sum + matches[file], 0));
    await expect(page.locator('#search')).toHaveValue('gold');
    await expect(applied(page)).toHaveText('n < 9');
  };

  await name('users.json').click();
  await search(page, 'gold');
  await applyFilter(page, 'n < 9');
  await shows('users.json');

  await test.step('the name of each file, twice', async () => {
    for (const file of names) {
      for (let time = 0; time < 2; time++) {
        await name(file).click();
        await shows(file);
        await expect(name(file)).toHaveAttribute('title', inView.isInView);
      }
      await name(file).dblclick();
      await shows(file);
    }
  });

  await test.step('the name after two boxes', async () => {
    await box('users.json').click();
    await box('orders.jsonl').click();
    await shows('users.json', 'orders.jsonl', 'items.jsonl');
    await box('orders.jsonl').click();
    await shows('users.json', 'items.jsonl');
    await expect(name('users.json')).toHaveAttribute('title', inView.viewOnly);
    for (let time = 0; time < 2; time++) {
      await name('items.jsonl').click();
      await shows('items.jsonl');
    }
  });

  await test.step('Shift, Ctrl and ⌘ make no difference on a name, nor do Space and Enter', async () => {
    for (const modifier of ['Shift', 'Control', 'Meta'] as const) {
      await box('orders.jsonl').click();
      await shows('orders.jsonl', 'items.jsonl');
      await name('users.json').click({ modifiers: [modifier] });
      await shows('users.json');
      await name('items.jsonl').click({ modifiers: [modifier] });
      await shows('items.jsonl');
    }
    for (const key of ['Space', 'Enter']) {
      await box('users.json').click();
      await shows('users.json', 'items.jsonl');
      for (let time = 0; time < 2; time++) {
        await name('orders.jsonl').press(key);
        await shows('orders.jsonl');
      }
      await name('items.jsonl').press(key);
      await shows('items.jsonl');
    }
  });

  await test.step('`All files`: its name shows all, its box shows all and leads back', async () => {
    await box('users.json').click();
    await shows('users.json', 'items.jsonl');
    await expect(allName).toHaveAttribute('title', inView.viewAll);
    for (let time = 0; time < 2; time++) {
      await allName.click();
      await shows(...names);
      await expect(allName).toHaveAttribute('title', inView.isInView);
      await expect(allBox).toHaveAttribute('title', inView.back);
    }
    await allBox.click();
    await shows('users.json', 'items.jsonl');
    await expect(allBox).toHaveAttribute('title', inView.viewAll);
    await allBox.click();
    await shows(...names);
    // A name forgets what was in view: the box then leads to that file.
    await name('orders.jsonl').click();
    await shows('orders.jsonl');
    await allBox.click();
    await shows(...names);
    await allBox.click();
    await shows('orders.jsonl');
  });
});
