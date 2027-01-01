// Files that are one object together with lists, with the real program: every file has a box, and
// what one does with a row goes by the kind of its file.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Page, TestInfo } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as inView from '../src/texts/files_in_view.ts';
import * as popupTexts from '../src/texts/filter_popup.ts';
import * as records from '../src/texts/records.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  applyFilter,
  expect,
  goTo,
  numbers,
  ONLY_CURRENT,
  record,
  rows,
  savedSessions,
  screen,
  search,
  test,
  wheel,
} from './page.ts';

const title = (page: Page) => page.locator('#file-name');
const row = (page: Page, name: string) => page.locator('#files .file').filter({ hasText: name });
const name = (page: Page, file: string) => row(page, file).locator('.open');
const box = (page: Page, file: string) => page.getByRole('checkbox', { name: inView.inViewName(file) });
const all = (page: Page) => page.locator('.all-files .open');
const field = (page: Page) => page.locator('#search');
const starts = (page: Page) => page.locator('#viewport .flow .row.file-start');
const actions = (page: Page) => page.getByRole('group', { name: records.lineActions });

/** Two keys, of which one is a list with 2,000 items, and a list with 128 records. */
function objectAndList(info: TestInfo): string[] {
  const [object, list] = [info.outputPath('redirects.json'), info.outputPath('exports.json')];
  const moved = Array.from({ length: 2_000 }, (_, n) => ({ from: `/old/${n}`, to: `/new/${n}`, code: 301 }));
  writeFileSync(object, JSON.stringify({ version: 2, moved }));
  const exported = Array.from({ length: 128 }, (_, n) => ({ n, path: `/new/${n}`, ok: n % 2 === 0 }));
  writeFileSync(list, JSON.stringify(exported));
  return [object, list];
}

test('an object with two keys and a list have a box each, and are searched as one list', async ({
  page,
  run,
}, testInfo) => {
  const program = await run({ files: objectAndList(testInfo) });
  await page.goto(program.url);
  await name(page, 'redirects.json').click();
  await expect(page.locator('#place-line')).toContainText('redirects.json');
  await expect(rows(page)).toHaveCount(2);

  await test.step('both boxes', async () => {
    await expect(box(page, 'redirects.json')).toBeChecked();
    await expect(box(page, 'exports.json')).not.toBeChecked();
    await box(page, 'exports.json').click();
    await expect(title(page)).toHaveText(inView.allTitle(2));
    await expect(starts(page)).toHaveCount(1);
    await expect(starts(page).locator('.code')).toContainText('"path":"/new/0"');
    await expect(rows(page).first().locator('.code')).toHaveText('"version": 2');
    expect((await numbers(page)).slice(0, 4)).toEqual(['1', '2', '1', '2']);
    await expect(page.locator('#place-line')).toBeHidden();
    await expect(page.locator('#st-records')).toHaveText('130 records');
    await expect(page.locator('.all-files .info')).toHaveText(/^130 records · /);
    await expect(row(page, 'redirects.json').locator('.info')).toHaveText(/^2 keys · /);
    await expect(field(page)).toHaveAttribute('placeholder', viewBar.search);
    await expect(page.locator('.fields-head h2')).toHaveText(inView.fieldsOf(2));
    // The fields of the records of both: those of the list, for no key has an object.
    await expect(page.locator('#fields .path').filter({ hasText: /^ok$/ })).toBeVisible();
    await rows(page).nth(1).locator('.code').hover();
    await expect(page.locator('#st-position')).toHaveText('redirects.json · key number 2');
    await rows(page).nth(3).locator('.code').hover();
    await expect(page.locator('#st-position')).toHaveText('exports.json · record 2');
  });

  await test.step('a search', async () => {
    // In one key of the object, and in 9 records of the list: 12, and 120 to 127.
    await search(page, '/new/12');
    await expect(rows(page)).toHaveCount(10);
    await expect(page.locator('#search-count')).toHaveText('10 match · 7.7%');
    await expect(row(page, 'redirects.json').locator('.matches')).toHaveText(/^1 match · /);
    await expect(row(page, 'exports.json').locator('.matches')).toHaveText(/^9 match · /);
    await expect(page.locator('.all-files .matches')).toHaveText(/^10 match · /);
    await expect(starts(page)).toHaveCount(1);
    await expect(rows(page).first().locator('.code')).toContainText('"moved": [');
    // What is found stands behind the end of the row that is cut, at its right.
    await expect(rows(page).first().locator('.found-at')).toContainText('[12].to');
    await expect(rows(page).nth(1).locator('mark')).toHaveText(['/new/12']);
    // The first row stays the first one, so the rows above it are a key away.
    await search(page, '');
    await expect(rows(page).filter({ hasText: '{"n":0,' })).toBeVisible();
    await page.keyboard.press('Home');
    await expect(rows(page).first().locator('.code')).toHaveText('"version": 2');
  });

  await test.step('untick, a name, All files twice, and its box', async () => {
    await box(page, 'redirects.json').click();
    await expect(title(page)).toHaveText('exports.json');
    await expect(record(page, '1')).toContainText('"n":0');
    await name(page, 'redirects.json').click();
    await expect(title(page)).toHaveText('redirects.json');
    await expect(rows(page)).toHaveCount(2);
    await expect(page.locator('#st-records')).toHaveText('2 keys');
    await all(page).click();
    await expect(title(page)).toHaveText(inView.allTitle(2));
    await expect(starts(page)).toHaveCount(1);
    await page.locator('#viewport').hover();
    await all(page).focus();
    await page.keyboard.press('Enter');
    await expect(title(page)).toHaveText(inView.allTitle(2));
    await page.getByRole('checkbox', { name: inView.allInView }).click();
    await expect(title(page)).toHaveText('redirects.json');
    await expect(rows(page)).toHaveCount(2);
  });
});

/** A list, an object with one long key, and a list. The numbers in the text tell the file. */
function three(info: TestInfo): string[] {
  const line = (of: string) => (_: unknown, n: number) => ({ of, n, text: 'x'.repeat(60) });
  const paths = ['a.jsonl', 'm.json', 'z.jsonl'].map((file) => info.outputPath(file));
  const [a = '', m = '', z = ''] = paths;
  const lines = (of: string) =>
    Array.from({ length: 1_000 }, line(of))
      .map((one) => `${JSON.stringify(one)}\n`)
      .join('');
  writeFileSync(a, lines('a'));
  writeFileSync(m, JSON.stringify({ first: 1, long: Array.from({ length: 3_000 }, line('m')), last: 3 }));
  writeFileSync(z, lines('z'));
  return paths;
}

test('an object in the middle: scrolled through, dragged into, and gone to', async ({
  page,
  run,
}, testInfo) => {
  test.setTimeout(120_000);
  await page.goto((await run({ files: three(testInfo) })).url);
  await name(page, 'a.jsonl').click();
  await all(page).click();
  await expect(title(page)).toHaveText(inView.allTitle(3));
  const code = (text: string | RegExp) => rows(page).locator('.code').filter({ hasText: text });

  await test.step('through all of it with the wheel, closed', async () => {
    await page.locator('#viewport').focus();
    await page.keyboard.press('End');
    await expect(code('"of":"z","n":999,')).toBeVisible();
    await page.keyboard.press('Home');
    await expect(code('"of":"a","n":0,')).toBeVisible();
    const seen = new Set<string>();
    await expect(async () => {
      await wheel(page, 330);
      for (const text of await screen(page)) seen.add(text);
      expect([...seen].some((text) => text.includes('"of":"z","n":40,'))).toBe(true);
    }).toPass({ timeout: 60_000, intervals: [0] });
    const has = (text: string) => [...seen].some((one) => one.includes(text));
    expect([has('"n":999,'), has('"first": 1'), has('"long": ['), has('"last": 3')]).toEqual(
      Array(4).fill(true),
    );
  });

  await test.step('into the open key with the thumb', async () => {
    await expect(async () => {
      await wheel(page, -330);
      await screen(page);
      await expect(code('"long": [')).toBeVisible({ timeout: 100 });
    }).toPass({ timeout: 60_000, intervals: [0] });
    await rows(page).filter({ hasText: '"long": [' }).locator('.gut .fold').click();
    await expect(code('"of": "m"').or(code('"of":"m"')).first()).toBeVisible();
    const track = await page.locator('#viewport .track').boundingBox();
    const thumb = await page.locator('#viewport .thumb').boundingBox();
    if (!track || !thumb) throw new Error('No scrollbar');
    const x = thumb.x + thumb.width / 2;
    await page.mouse.move(x, thumb.y + thumb.height / 2);
    await page.mouse.down();
    await page.mouse.move(x, track.y + track.height / 2, { steps: 5 });
    await page.mouse.up();
    // The object has more than half of the bytes, and its long key nearly all of them.
    const isInKey = async () => {
      const texts = await screen(page);
      return texts.every((text) => !text.includes('"of":"a"') && !text.includes('"of":"z"'));
    };
    await expect.poll(isInKey).toBe(true);
    await expect(page.locator('#st-position')).toHaveText(/^m\.json · key number 2$/);
  });

  await test.step('collapsed at its vertical line', async () => {
    await page.locator('#viewport').focus();
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Home');
    await expect(code('"of":"a","n":0,')).toBeVisible();
  });

  await test.step('Go to in each file', async () => {
    await goTo(page, '700');
    await expect(code('"of":"a","n":699,')).toBeVisible();
    await expect(page.locator('#viewport .row.current')).toContainText('"of":"a","n":699,');
    for (const [file, number, text] of [
      ['m.json', '3', '"last": 3'],
      ['z.jsonl', '500', '"of":"z","n":499,'],
    ] as const) {
      // A number is one of the file of the first row.
      await expect(async () => {
        await wheel(page, 4_000);
        await screen(page);
        await expect(page.locator('#st-position')).toHaveText(new RegExp(`^${file} · `), { timeout: 100 });
      }).toPass({ timeout: 60_000, intervals: [0] });
      await goTo(page, number);
      await expect(page.locator('#viewport .row.current')).toContainText(text);
    }
  });
});

test('a key is searched in, filtered by, zoomed into and left with the others in view', async ({
  page,
  run,
}, testInfo) => {
  const folder = testInfo.outputPath('.');
  const [list, object] = [join(folder, 'orders.jsonl'), join(folder, 'plans.json')];
  writeFileSync(list, '{"gold":"red","n":1}\n{"gold":"blue","n":2}\n{"n":3,"other":"red"}\n');
  writeFileSync(object, '{"free":{"colour":"red"},"gold":["red","blue"],"n":2}');
  const args = ['--session', 'work'];
  const program = await run({ args, files: [list, object] });
  await page.goto(program.url);
  await name(page, 'orders.jsonl').click();
  await box(page, 'plans.json').click();
  await expect(rows(page)).toHaveCount(6);
  // One is JSON and one JSONL, so no kind is said, and no divider stands before the first fact.
  await expect(page.locator('#st-format')).toHaveText('');
  await expect(page.locator('#st-format + .vr')).toBeHidden();
  await expect(page.locator('#st-records + .vr')).toBeVisible();

  await test.step('zoom in, and Backspace', async () => {
    await rows(page).nth(4).locator('.num').click(ONLY_CURRENT);
    await actions(page).getByRole('button', { name: common.more }).click();
    await page.getByRole('menuitem', { name: suggestions.zoomIn }).click();
    await expect(page.locator('#crumbs button')).toHaveText(['plans.json', 'gold']);
    await expect(title(page)).toHaveText('plans.json');
    await page.locator('#viewport').focus();
    await page.keyboard.press('Backspace');
    await expect(title(page)).toHaveText(inView.allTitle(2));
    await expect(rows(page)).toHaveCount(6);
  });

  await test.step('a filter by the value of a key', async () => {
    await applyFilter(page, '$key == "gold" or n == 3');
    await expect(rows(page)).toHaveCount(2);
    await expect(page.locator('.all-files .matches')).toHaveText(/^2 match · /);
    await page.locator('#filter-remove').click();
    await expect(rows(page)).toHaveCount(6);
  });

  await test.step('a search in the key, which is a field in the list', async () => {
    await rows(page).nth(4).locator('.num').click(ONLY_CURRENT);
    await actions(page)
      .getByRole('button', { name: viewBar.searchIn('gold') })
      .click();
    await page.keyboard.type('red');
    await page.keyboard.press('Enter');
    await expect(rows(page)).toHaveCount(2);
    await expect(rows(page).first().locator('mark')).toHaveText(['red']);
    await expect(rows(page).last().locator('mark')).toHaveText(['red']);
    await expect(row(page, 'orders.jsonl').locator('.matches')).toHaveText(/^1 match · /);
    await expect(row(page, 'plans.json').locator('.matches')).toHaveText(/^1 match · /);
    await expect(page.locator('#search-count')).toHaveText('2 match · 33.3%');
  });

  await test.step('after a restart of the session', async () => {
    await expect
      .poll(() => savedSessions(program).get('work')?.view)
      .toMatchObject({ chosen: [list, object], wanted: { search: 'red', searchIn: { key: 'gold' } } });
    await program.stop();
    await page.goto((await run({ args })).url);
    await expect(title(page)).toHaveText(inView.allTitle(2));
    await expect(box(page, 'plans.json')).toBeChecked();
    await expect(field(page)).toHaveValue('red');
    await expect(rows(page)).toHaveCount(2);
    await expect(page.locator('#search-count')).toHaveText('2 match · 33.3%');
  });
});

test('a field of the items of a key is clicked in the list of fields, and finds the key', async ({
  page,
  run,
}, testInfo) => {
  const folder = testInfo.outputPath('.');
  const [object, list] = [join(folder, 'redirects.json'), join(folder, 'exports.jsonl')];
  writeFileSync(object, '{"version":2,"moved":[{"id":1},{"id":3}],"kept":[{"id":4}]}');
  writeFileSync(list, '{"n":1}\n{"n":2}\n');
  await page.goto((await run({ files: [object, list] })).url);
  await name(page, 'redirects.json').click();
  await box(page, 'exports.jsonl').click();
  await expect(rows(page)).toHaveCount(5);
  await page.locator('#fields .field').filter({ hasText: '[].id' }).click();
  const popup = page.locator('.filter-popup');
  const line = popup.locator('.ft-row').first();
  await expect(line.locator('[data-part="field"]')).toHaveValue('.[].id');
  await line.locator('[data-part="value"]').fill('3');
  await popup.getByRole('button', { name: popupTexts.apply }).click();
  await expect(page.locator('#filter-applied')).toHaveText('.[].id == 3');
  await expect(rows(page).locator('.code')).toHaveText([/^"moved": /]);
  await expect(page.locator('#search-count')).toHaveText('1 match · 20%');
});
