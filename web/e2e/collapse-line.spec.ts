// The vertical line of an expanded record, list or object: under the pointer it has an arrow that
// collapses it, also when its first line is far above the screen.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { data } from '../src/text.ts';
import * as inView from '../src/texts/files_in_view.ts';
import * as records from '../src/texts/records.ts';
import { bar, field } from './edits.ts';
import { expect, openPage, record, rows, screen, test, toggleLook, wheel } from './page.ts';

const LINE = 22;

/** Three records with a long list of texts and an object, and behind them so many short ones. */
const write = (folder: string, name = 'notes.jsonl', count = 300, short = 0): string => {
  const path = join(folder, name);
  const texts = Array.from(
    { length: count },
    (_, at) => `${name} note ${at} ${'of a made-up text '.repeat(9)}`,
  );
  const line = (id: number) => `${JSON.stringify({ id, tags: texts, more: { deep: [1, 2], last: true } })}\n`;
  writeFileSync(path, [1, 2, 3].map(line).join('') + '{"short":true}\n'.repeat(short));
  return path;
};

const arrow = (page: Page): Locator => page.locator('#viewport .collapse');
const strong = (page: Page): Locator => page.locator('#viewport .flow .guide.strong');
/** A row of an expanded record. The closed ones have the same texts. */
const row = (page: Page, text: string): Locator =>
  page.locator('#viewport .flow .row:not(.k-compact)').filter({ hasText: text });
const current = (page: Page): Locator => page.locator('#viewport .flow .row.current');

/** The box of what is there. A row that is drawn anew just then has none: it is asked again. */
async function boxOf(of: Locator): Promise<{ x: number; y: number; height: number }> {
  let box: Awaited<ReturnType<Locator['boundingBox']>> = null;
  await expect(async () => {
    box = await of.boundingBox();
    expect(box).not.toBeNull();
  }).toPass();
  return box as unknown as { x: number; y: number; height: number };
}

/** Where a vertical line of a row is, in the middle of its height. */
async function lineOf(of: Locator, level: number): Promise<{ x: number; y: number }> {
  const guide = await boxOf(of.locator('.guide').nth(level));
  const box = await boxOf(of);
  return { x: guide.x, y: box.y + Math.min(box.height, LINE) / 2 };
}

async function hoverLine(page: Page, of: Locator, level: number): Promise<{ x: number; y: number }> {
  await screen(page);
  const at = await lineOf(of, level);
  await page.mouse.move(at.x, at.y);
  return at;
}

const topOf = async (of: Locator): Promise<number> => (await boxOf(of)).y;

/**
 * Expands a closed record, and waits for its rows: the program is asked for them, and until its
 * answer is there the closed row stays.
 */
async function expand(page: Page, number: string): Promise<void> {
  await record(page, number).locator('.gut .fold').click();
  await expect(record(page, number)).toHaveClass(/k-open/);
}

/** Expands the first record, and scrolls until the first line of its list is far above. */
async function openFar(page: Page): Promise<void> {
  await record(page, '1').locator('.gut .fold').click();
  await expect(row(page, '"tags"')).toBeVisible();
  await wheel(page, 100 * LINE);
  await screen(page);
  await expect(row(page, '"tags"')).toHaveCount(0);
}

test('the line under the pointer gets stronger, and has an arrow with a name', async ({
  page,
  run,
}, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await expand(page, '1');
  const before = await screen(page);
  const of = row(page, 'note 5 ');
  const left = (await of.locator('.s').boundingBox())?.x;
  const at = await hoverLine(page, of, 1);
  await expect(arrow(page)).toHaveAttribute('title', records.collapse(data('tags')));
  await expect(of.locator('.collapse')).toBeVisible();
  // Every row of the list, and no other one: `{`, `id` and `tags` stand above it.
  const count = await rows(page).count();
  await expect(strong(page)).toHaveCount(count - 3);
  await expect(row(page, '"tags"').locator('.strong')).toHaveCount(0);
  // Nothing has moved.
  expect(await screen(page)).toEqual(before);
  expect((await of.locator('.s').boundingBox())?.x).toBe(left);
  expect((await of.boundingBox())?.height).toBe(LINE);

  // One letter to each side, and not over the text.
  const letter = (at.x - (await lineOf(of, 0)).x) / 2;
  for (const beside of [-0.9, 0.9]) {
    await page.mouse.move(at.x + beside * letter, at.y - 10);
    await expect(arrow(page)).toHaveAttribute('title', records.collapse(data('tags')));
  }
  await page.mouse.move(at.x - 1.2 * letter, at.y);
  await expect(arrow(page)).toHaveAttribute('title', records.collapseRecord(1));
  await expect(strong(page)).toHaveCount(count - 1);
  await page.mouse.move((left ?? 0) + 2, at.y);
  await expect(arrow(page)).toHaveCount(0);
  await expect(strong(page)).toHaveCount(0);

  // The row that opens the list has an arrow of its own at that place.
  await hoverLine(page, row(page, '"tags"'), 0);
  await expect(arrow(page)).toHaveCount(0);
  await hoverLine(page, of, 1);
  await expect(arrow(page)).toBeVisible();
  await page.locator('#search').hover();
  await expect(arrow(page)).toHaveCount(0);
});

test('a first line on the screen keeps its place', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await record(page, '1').locator('.gut .fold').click();
  const top = await topOf(row(page, '"tags"'));
  const { x, y } = await hoverLine(page, row(page, 'note 5 '), 1);
  await page.keyboard.down('Alt'); // which means nothing here
  await page.mouse.click(x, y);
  await page.keyboard.up('Alt');
  await expect(row(page, '"tags"')).toContainText('[…]');
  expect(await topOf(row(page, '"tags"'))).toBe(top);
  await expect(current(page)).toContainText('"tags"');
  await expect(page.locator('#viewport')).toBeFocused();
  await expect(row(page, '"more"')).toContainText('{'); // the record itself is still expanded

  // The line of the record, from a row of an object in it.
  await hoverLine(page, row(page, '"last"'), 0);
  await arrow(page).click();
  await expect(record(page, '1')).toHaveClass(/k-compact/);
  await expect(record(page, '1')).toHaveClass(/current/);
});

for (const wraps of [false, true]) {
  test(`a first line far above comes to the pointer${wraps ? ', with Wrap' : ''}`, async ({
    page,
    run,
  }, testInfo) => {
    const path = write(testInfo.outputPath('.'), 'notes.jsonl', 300, 60);
    await openPage(page, await run({ files: [path] }));
    if (wraps) await toggleLook(page);
    await expand(page, '1');
    // Two pages of rows, so that enough of the list is above.
    await wheel(page, wraps ? 100 * LINE : 60 * LINE);
    await screen(page);
    await expect(row(page, '"tags"')).toHaveCount(0);
    // The second row of text of a wrapped line has the arrow, too.
    const of = rows(page).nth(1);
    const at = await lineOf(of, 1);
    const y = at.y + (wraps ? LINE : 0);
    await page.mouse.move(at.x, y);
    const stands = await topOf(arrow(page));
    expect(Math.abs(stands + LINE / 2 - y)).toBeLessThan(1);
    await page.mouse.click(at.x, y);
    const collapsed = row(page, '"tags"');
    await expect(collapsed).toContainText('[…]');
    await expect(current(page)).toContainText('"tags"');
    expect(Math.abs((await topOf(collapsed)) - stands)).toBeLessThan(1);
    await expect(page.locator('#viewport')).toBeFocused();
    await expect(arrow(page)).toHaveCount(0);
  });
}

test('a double click collapses one parent, and not what comes under the pointer', async ({
  page,
  run,
}, testInfo) => {
  const path = join(testInfo.outputPath('.'), 'two.jsonl');
  const two = { tags: ['one', 'two', 'three'], more: { a: 1, b: 2, c: 3, d: 4 } };
  writeFileSync(path, `${JSON.stringify(two)}\n`);
  await openPage(page, await run({ files: [path] }));
  await record(page, '1').locator('.gut .fold').click();
  const { x, y } = await hoverLine(page, row(page, '"three"'), 1);
  await page.mouse.dblclick(x, y);
  await expect(row(page, '"tags"')).toContainText('[…]');
  // Its line has come under the pointer.
  await expect(arrow(page)).toHaveAttribute('title', records.collapse(data('more')));
  await expect(row(page, '"d"')).toBeVisible();
  await expect(current(page)).toContainText('"tags"');
});

test.describe('a double click on the arrow does no more than one click', () => {
  /** Expands the first record fully, and clicks twice, or more, on a line of a row. */
  async function clicks(page: Page, of: Locator, level: number, times = 2): Promise<void> {
    await record(page, '1')
      .locator('.gut .fold')
      .click({ modifiers: ['Alt'] });
    const { x, y } = await hoverLine(page, of, level);
    await expect(arrow(page)).toBeVisible();
    await page.mouse.click(x, y, { clickCount: times });
    await screen(page);
  }
  /** Nothing is edited, changed or selected. */
  async function isQuiet(page: Page): Promise<void> {
    await expect(field(page)).toHaveCount(0);
    await expect(bar(page)).toHaveCount(0);
    await expect(page.locator('#viewport .picked')).toHaveCount(0);
    expect(await page.evaluate(() => getSelection()?.toString() ?? '')).toBe('');
    await expect(page.locator('#viewport')).toBeFocused();
  }
  const five = '{"a":1,"b":2,"c":3}\n"made up text"\n12345678\n"other text"\n"more text"\n';

  for (const times of [2, 3]) {
    test(`when another record comes under the pointer, ${times} clicks`, async ({ page, run }, testInfo) => {
      const path = join(testInfo.outputPath('.'), 'five.jsonl');
      writeFileSync(path, five);
      await openPage(page, await run({ files: [path] }));
      await clicks(page, row(page, '"c"'), 0, times);
      await expect(record(page, '1')).toHaveClass(/k-compact.*current/);
      await isQuiet(page);
      // The next double click is a new one, and edits as ever, also at this very place.
      await record(page, '4').locator('.s').dblclick();
      await expect(field(page)).toBeFocused();
    });
  }

  test('when another item comes under the pointer', async ({ page, run }, testInfo) => {
    const path = join(testInfo.outputPath('.'), 'items.jsonl');
    writeFileSync(path, '{"l":[[1,2,3,4],"one","two","three","four","five"]}\n');
    await openPage(page, await run({ files: [path] }));
    await clicks(page, rows(page).nth(6), 2);
    await expect(current(page)).toContainText('[…]');
    await expect(rows(page).nth(6)).toContainText('"four"');
    await isQuiet(page);
  });

  test('when the arrow of a row comes under the pointer', async ({ page, run }, testInfo) => {
    const path = join(testInfo.outputPath('.'), 'arrows.jsonl');
    const inner = { x: 1 };
    writeFileSync(path, `${JSON.stringify({ tags: [1, 2, 3], more: { a: inner, b: inner, c: inner } })}\n`);
    await openPage(page, await run({ files: [path] }));
    // Two levels, so that the objects in `more` are collapsed.
    await record(page, '1').locator('.gut .fold').click();
    const { x, y } = await hoverLine(page, rows(page).nth(4), 1);
    await page.mouse.dblclick(x, y);
    await screen(page);
    await expect(current(page)).toContainText('"tags"');
    await expect(rows(page).nth(4)).toContainText('"b"');
    await expect(rows(page).nth(4)).toHaveClass(/k-folded/);
    await isQuiet(page);
  });
});

test('a record with enough above it stands under the pointer', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const path = join(folder, 'late.jsonl');
  const long = JSON.stringify({ list: Array.from({ length: 400 }, (_, at) => at) });
  writeFileSync(path, `${'{"short":1}\n'.repeat(40)}${long}\n${'{"short":2}\n'.repeat(40)}`);
  await openPage(page, await run({ files: [path] }));
  await wheel(page, 38 * LINE);
  await screen(page);
  await expand(page, '41');
  await wheel(page, 150 * LINE);
  await screen(page);
  await expect(record(page, '41')).toHaveCount(0);
  const { x, y } = await hoverLine(page, rows(page).nth(12), 0);
  await expect(arrow(page)).toHaveAttribute('title', records.collapseRecord(41));
  const stands = await topOf(arrow(page));
  await page.mouse.click(x, y);
  await expect(record(page, '41')).toHaveClass(/k-compact.*current/);
  expect(Math.abs((await topOf(record(page, '41'))) - stands)).toBeLessThan(1);

  // The same when the edge of the view cuts its first line.
  await expand(page, '41');
  const view = (await page.locator('#viewport').boundingBox())?.y ?? 0;
  await wheel(page, (await topOf(record(page, '41'))) - view + LINE / 2);
  await screen(page);
  expect(await topOf(record(page, '41'))).toBeCloseTo(view - LINE / 2, 0);
  await hoverLine(page, rows(page).nth(12), 0);
  const next = await topOf(arrow(page));
  await arrow(page).click();
  await expect(record(page, '41')).toHaveClass(/k-compact.*current/);
  expect(Math.abs((await topOf(record(page, '41'))) - next)).toBeLessThan(1);
});

test('the arrow follows the rows under a pointer that stands still', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await openFar(page);
  const at = await hoverLine(page, rows(page).nth(10), 1);
  const under = () =>
    page.evaluate(({ x, y }) => {
      const found = document.elementFromPoint(x, y)?.closest('.row');
      return found?.querySelector('.collapse') ? found.textContent : null;
    }, at);
  const first = await under();
  expect(first).toContain('note');
  await page.mouse.wheel(0, 7 * LINE);
  await screen(page);
  await expect(arrow(page)).toHaveCount(1);
  const next = await under();
  expect(next).toContain('note');
  expect(next).not.toBe(first);
  // At the start the pointer is beside another part of the record, or over a text.
  await page.locator('#viewport').focus();
  await page.keyboard.press('Home');
  await expect(record(page, '1')).toBeVisible();
  await screen(page);
  const strongRows = await rows(page)
    .filter({ has: page.locator('.guide.strong') })
    .count();
  await expect(arrow(page)).toHaveCount(strongRows > 0 ? 1 : 0);
  // All of it is collapsed by a key: no row there has a line any more.
  await page.keyboard.press('ArrowLeft');
  await expect(record(page, '1')).toHaveClass(/k-compact/);
  await expect(arrow(page)).toHaveCount(0);
  await expect(strong(page)).toHaveCount(0);
});

test('works with several files in view', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const program = await run({ files: [write(folder, 'a.jsonl', 8), write(folder, 'b.jsonl', 300)] });
  await openPage(page, program);
  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(2));
  await expect(rows(page)).toHaveCount(6);
  const second = rows(page).nth(3);
  await second.locator('.gut .fold').click();
  // The records of both files have the same ids.
  await record(page, '1').first().locator('.gut .fold').click();
  await hoverLine(page, row(page, 'a.jsonl note 3 '), 1);
  await expect(strong(page)).toHaveCount(8);
  await hoverLine(page, row(page, 'b.jsonl note 1 '), 0);
  await wheel(page, 100 * LINE);
  await screen(page);
  await hoverLine(page, rows(page).nth(5), 1);
  await arrow(page).click();
  await expect(current(page)).toContainText('"tags": […]');
  await wheel(page, -200 * LINE);
  await screen(page);
  await expect(row(page, 'a.jsonl note 3 ')).toBeVisible();
  await expect(row(page, 'b.jsonl note 3 ')).toHaveCount(0);
});

test('a dragged selection goes over a line, and can begin on it', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await record(page, '1').locator('.gut .fold').click();
  await screen(page);
  const selected = () => page.evaluate(() => getSelection()?.toString() ?? '');
  const from = await row(page, 'note 3 ').locator('.s').boundingBox();
  const to = await lineOf(row(page, 'note 6 '), 1);
  if (!from) throw new Error('No text');
  await page.mouse.move(from.x + 60, from.y + 5);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 5 });
  await expect(arrow(page)).toHaveCount(0);
  await page.mouse.up();
  expect(await selected()).toContain('note 4 ');
  await expect(row(page, 'note 6 ')).toBeVisible();

  await page.mouse.click(from.x + 60, from.y + 5);
  const begin = await hoverLine(page, row(page, 'note 3 '), 1);
  await expect(arrow(page)).toBeVisible();
  // The first move leaves the arrow already.
  const end = await row(page, 'note 5 ').locator('.s').boundingBox();
  await page.mouse.move(begin.x, begin.y);
  await page.mouse.down();
  await page.mouse.move((end?.x ?? 0) + 100, (end?.y ?? 0) + 5, { steps: 5 });
  await expect(arrow(page)).toHaveCSS('opacity', '0');
  await page.mouse.up();
  const text = await selected();
  expect(text).toContain('note 3 ');
  expect(text).toContain('note 4 ');
  await expect(row(page, 'note 5 ')).toBeVisible();
});

test('a value beside a line is still edited, and its record still collapsed', async ({
  page,
  run,
}, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'), 'notes.jsonl', 3)] }));
  await record(page, '1').locator('.gut .fold').click();
  await hoverLine(page, row(page, '"last"'), 1);
  await expect(arrow(page)).toHaveAttribute('title', records.collapse(data('more')));
  await row(page, '"last"').locator('.b').dblclick();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('false');
  await page.keyboard.press('Enter');
  await expect(bar(page)).toBeVisible();
  await hoverLine(page, row(page, '"last"'), 1);
  await expect(strong(page)).toHaveCount(2);
  await arrow(page).click();
  await expect(current(page)).toContainText('"more": {…}');
});

test('is for the pointer alone', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await record(page, '1').locator('.gut .fold').click();
  await hoverLine(page, row(page, 'note 5 '), 1);
  await expect(arrow(page)).toHaveAttribute('aria-hidden', 'true');
  expect(await arrow(page).evaluate((element: HTMLElement) => element.tabIndex)).toBe(-1);
});

test.describe('with a finger', () => {
  test.use({ hasTouch: true, isMobile: true });
  test.skip(({ browserName }) => browserName === 'firefox', 'Firefox has no `isMobile`');

  test('a tap on a line makes its row the current one', async ({ page, run }, testInfo) => {
    await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
    await record(page, '1').locator('.gut .fold').tap();
    await expect(row(page, 'note 5 ')).toBeVisible();
    await screen(page);
    const { x, y } = await lineOf(row(page, 'note 5 '), 1);
    await page.touchscreen.tap(x, y);
    await expect(current(page)).toContainText('note 5 ');
    await expect(arrow(page)).toHaveCount(0);
    await expect(row(page, '"tags"')).toBeVisible();
  });
});
