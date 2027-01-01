// A click on a row does what its arrow does, and a double click edits the value that was clicked.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import * as editing from '../src/texts/editing.ts';
import * as inView from '../src/texts/files_in_view.ts';
import { bar, current, field, pendingIs, toast, value } from './edits.ts';
import { expect, goTo, matches, openPage, record, rows, screen, search, test, toggleLook } from './page.ts';

const LINE = 22;
const RECORD = { id: 7, name: 'made up', user: { city: 'Nowhere', at: { x: { y: 5 } } }, tags: ['a', 'b'] };

/** Records with an object and a list in each, and a number of their own. */
function write(folder: string, name = 'rows.jsonl', count = 100, more: object = {}): string {
  const path = join(folder, name);
  const line = (_: unknown, n: number) => `${JSON.stringify({ n: n + 1, ...RECORD, ...more })}\n`;
  writeFileSync(path, Array.from({ length: count }, line).join(''));
  return path;
}

const topOf = async (of: Locator): Promise<number> => (await of.boundingBox())?.y ?? Number.NaN;
const selected = (page: Page) => page.evaluate(() => getSelection()?.toString() ?? '');
/** The field stands on the value of the current line, and all of it is on the screen. */
async function isOnItsLine(page: Page, line: string, text: string): Promise<void> {
  await expect(field(page)).toBeFocused();
  await expect(field(page)).toHaveValue(text);
  await expect(current(page)).toContainText(line);
  await expect(current(page).locator('.covered')).toHaveCount(1);
  await expect(field(page)).toBeInViewport({ ratio: 1 });
  // A row that is drawn anew just then has no box: it is asked again.
  await expect(async () => {
    const [own, row] = await Promise.all([field(page).boundingBox(), current(page).boundingBox()]);
    if (!own || !row) throw new Error('not on the page');
    expect(Math.abs(own.y - row.y)).toBeLessThan(LINE);
  }).toPass();
}

test('a click expands a row and collapses it, and the row stays where it is', async ({
  page,
  run,
}, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  const closed = await screen(page);
  const top = await topOf(record(page, '5'));
  await record(page, '5').locator('.num').click();
  await expect(record(page, '5')).toHaveClass(/k-open.*current/);
  expect(await topOf(record(page, '5'))).toBe(top);
  // An object inside of it, at its name. Its value is a line without an arrow.
  const at = rows(page).filter({ hasText: '"at"' }).locator('visible=true').filter({ hasText: '…' });
  const row = at.filter({ hasNotText: '"n"' });
  await row.locator('.k').click();
  const city = rows(page).filter({ hasText: /^"city"/ });
  await expect(current(page)).toHaveText('"at": {');
  const open = await screen(page);
  await city.locator('.code').click();
  await expect(current(page)).toContainText('"city"');
  expect(await screen(page)).toEqual(open);
  await record(page, '5').locator('.code').click();
  await expect(record(page, '5')).toHaveClass(/k-compact.*current/);
  expect(await screen(page)).toEqual(closed);
  expect(await topOf(record(page, '5'))).toBe(top);
});

test('a click on a value leads to its line, and Enter edits it there', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await value(record(page, '3'), ['user', 'city']).click();
  await expect(current(page)).toHaveText('"city": "Nowhere",');
  await page.keyboard.press('Enter');
  await isOnItsLine(page, '"city"', '"Nowhere"');
  await page.keyboard.press('Escape');
  // `.` and `,` pick in a closed record as ever.
  await record(page, '4').locator('.gut .fold').click();
  await record(page, '4').locator('.gut .fold').click();
  await record(page, '5').locator('.num').click();
  await page.keyboard.press('ArrowLeft');
  await expect(record(page, '5')).toHaveClass(/k-compact/);
  await page.keyboard.press('.');
  await expect(record(page, '5').locator('.picked')).toHaveText('5');
});

for (const wraps of [false, true]) {
  test.describe(wraps ? 'a double click, with Wrap' : 'a double click', () => {
    test('edits the value that was clicked first', async ({ page, run }, testInfo) => {
      // With Wrap a closed record is many rows of text high, and its first line then only one.
      const long = { text: 'word '.repeat(60) };
      const path = write(testInfo.outputPath('.'), 'rows.jsonl', 60, long);
      await openPage(page, await run({ files: [path] }));
      if (wraps) await toggleLook(page);
      await value(record(page, '2'), ['user', 'city']).dblclick();
      await isOnItsLine(page, '"city"', '"Nowhere"');
      expect(await selected(page)).not.toContain('made up');
      await page.keyboard.type('"Somewhere"');
      await page.keyboard.press('Enter');
      await expect(rows(page).filter({ hasText: '"city": "Somewhere"' })).toHaveCount(1);
      await pendingIs(page, 1);
    });

    test('opens what is around the value, and brings it on the screen', async ({ page, run }, testInfo) => {
      const many = Object.fromEntries(Array.from({ length: 8 }, (_, at) => [`k${at}`, at]));
      const path = join(testInfo.outputPath('.'), 'deep.jsonl');
      const deep = JSON.stringify({ a: many, b: { c: { d: { last: 77 } } } });
      writeFileSync(path, `${deep}\n`.repeat(60));
      await openPage(page, await run({ files: [path] }));
      if (wraps) await toggleLook(page);
      await screen(page);
      const onScreen = await rows(page).count();
      const low = rows(page).nth(onScreen - (wraps ? 6 : 8));
      await value(low, ['b', 'c', 'd', 'last']).dblclick();
      await isOnItsLine(page, '"last": 77', '77');
    });

    test('in a list that a search has narrowed', async ({ page, run }, testInfo) => {
      await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
      if (wraps) await toggleLook(page);
      await search(page, '"n":9');
      expect(await matches(page)).toBe(11);
      await value(record(page, '92'), ['n']).dblclick();
      await isOnItsLine(page, '"n": 92', '92');
      await page.keyboard.press('Escape');
      await record(page, '92').click();
      await expect(record(page, '92')).toHaveClass(/k-compact/);
    });

    test('beside a value is one click, and so are three', async ({ page, run }, testInfo) => {
      await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
      if (wraps) await toggleLook(page);
      for (const [number, times] of [
        ['2', 2],
        ['3', 3],
        ['4', 4],
      ] as const) {
        const places = [
          record(page, number).locator('.num'),
          record(page, number).locator('.code > .p').first(),
        ];
        for (const at of places) {
          await expect(record(page, number)).toHaveClass(/k-compact/);
          await at.click({ clickCount: times });
          await screen(page);
          await expect(record(page, number)).toHaveClass(/k-open.*current/);
          await expect(field(page)).toHaveCount(0);
          expect(await selected(page)).toBe('');
          await record(page, number).locator('.num').click({ clickCount: times });
          await screen(page);
          await expect(record(page, number)).toHaveClass(/k-compact.*current/);
        }
      }
    });
  });
}

test('three clicks on a value leave its field open', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await value(record(page, '2'), ['name']).click({ clickCount: 3 });
  await isOnItsLine(page, '"name"', '"made up"');
  await expect(record(page, '2')).toHaveClass(/k-open/);
  await page.keyboard.type('"new"');
  await expect(field(page)).toHaveValue('"new"');
});

test('a double click in an open record draws no row anew', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await record(page, '1').locator('.num').click();
  await screen(page);
  await page.evaluate(() => {
    const seen = { count: 0 };
    Object.assign(window, { seen });
    const flow = document.querySelector('#viewport .flow') as Element;
    const rowsOf = (nodes: NodeList) => [...nodes].filter((one) => (one as Element).matches?.('.row')).length;
    new MutationObserver((all) => {
      for (const { addedNodes, removedNodes } of all) seen.count += rowsOf(addedNodes) + rowsOf(removedNodes);
    }).observe(flow, { childList: true, subtree: true });
  });
  await rows(page)
    .filter({ hasText: /^"city"/ })
    .locator('.s')
    .dblclick();
  await isOnItsLine(page, '"city"', '"Nowhere"');
  expect(await page.evaluate(() => (window as unknown as { seen: { count: number } }).seen.count)).toBe(0);
});

test('a record whose text is still to come', async ({ page, run }, testInfo) => {
  const path = join(testInfo.outputPath('.'), 'cut.jsonl');
  const long = { first: 1, text: 'word '.repeat(3_000), last: 2 };
  writeFileSync(path, `${JSON.stringify(long)}\n`.repeat(50));
  await openPage(page, await run({ files: [path] }));
  await value(record(page, '2'), ['first']).dblclick();
  await isOnItsLine(page, '"first": 1', '1');
  await page.keyboard.press('Escape');
  await value(record(page, '4'), ['first']).click();
  await expect(current(page)).toContainText('"first": 1');
  await expect(record(page, '4')).toHaveClass(/k-open/);
});

test('a selection toggles nothing, neither when it is made nor when it ends', async ({
  page,
  run,
}, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  const before = await screen(page);
  const drag = async (from: Locator, to: Locator) => {
    const [a, b] = [await from.boundingBox(), await to.boundingBox()];
    if (!a || !b) throw new Error('not on the page');
    await page.mouse.move(a.x + 2, a.y + 8);
    await page.mouse.down();
    await page.mouse.move(b.x + b.width - 2, b.y + 8, { steps: 6 });
    await page.mouse.up();
  };
  const name = value(record(page, '3'), ['name']);
  await drag(name, name);
  expect(await selected(page)).toContain('made u');
  expect(await screen(page)).toEqual(before);
  // The click that ends it, on the text of another row, and on a number, where nothing is selected.
  for (const end of [value(record(page, '5'), ['name']), record(page, '6').locator('.num')]) {
    await drag(name, name);
    expect(await selected(page)).toContain('made u');
    await end.click();
    expect(await selected(page)).toBe('');
    expect(await screen(page)).toEqual(before);
  }
  await expect(record(page, '6')).toHaveClass(/current/);
  await drag(name, value(record(page, '4'), ['name']));
  expect(await selected(page)).toContain('Nowhere');
  expect(await screen(page)).toEqual(before);
  await page.mouse.click(5, 5); // beside the records
  await record(page, '6').locator('.num').click();
  await record(page, '6').locator('.num').click();
  await record(page, '6').locator('.num').click();
  await expect(record(page, '6')).toHaveClass(/k-open/);
});

test('what is typed is kept when another row is clicked', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await value(record(page, '2'), ['name']).dblclick();
  await expect(field(page)).toBeFocused(); // with all of its text selected
  await record(page, '1').locator('.num').click();
  await expect(record(page, '1')).toHaveClass(/k-open.*current/);
  await expect(field(page)).toHaveCount(0);
  await record(page, '1').locator('.num').click();
  await rows(page)
    .filter({ hasText: /^"name"/ })
    .locator('.s')
    .dblclick();
  await page.keyboard.type('"typed"');
  await value(record(page, '3'), ['n']).dblclick();
  await isOnItsLine(page, '"n": 3', '3');
  await expect(rows(page).filter({ hasText: '"name": "typed"' })).toHaveCount(1);
  await pendingIs(page, 1);
});

test.describe('a row that is drawn anew while the button is down', () => {
  /** Presses on an element, and lets go when it has left the page. */
  async function pressUntilGone(page: Page, on: Locator, clickCount = 1): Promise<void> {
    const box = await on.boundingBox();
    const element = await on.elementHandle();
    if (!box || !element) throw new Error('not on the page');
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down({ clickCount });
    await page.waitForFunction((one) => !one.isConnected, element);
    await page.mouse.up({ clickCount });
  }

  for (const wraps of [false, true]) {
    test(`is clicked all the same${wraps ? ', with Wrap' : ''}`, async ({ page, run }, testInfo) => {
      await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
      if (wraps) await toggleLook(page);
      await value(record(page, '2'), ['name']).dblclick();
      await expect(field(page)).toBeFocused();
      await page.keyboard.type('"typed"');
      await pressUntilGone(page, record(page, '1').locator('.num'));
      await expect(record(page, '1')).toHaveClass(/k-open.*current/);
      await expect(rows(page).filter({ hasText: '"name": "typed"' })).toHaveCount(1);
      await pendingIs(page, 1);
      await screen(page);
      await expect(record(page, '1')).toHaveClass(/k-open/);
    });
  }

  test('is clicked twice all the same', async ({ page, run }, testInfo) => {
    const path = join(testInfo.outputPath('.'), 'cut.jsonl');
    writeFileSync(path, `${JSON.stringify({ first: 1, text: 'word '.repeat(3_000) })}\n`.repeat(50));
    let isHeld = false;
    const held: (() => void)[] = [];
    await page.routeWebSocket(/\/ws/, (socket) => {
      const server = socket.connectToServer();
      server.onMessage((message) => {
        if (isHeld) held.push(() => socket.send(message));
        else socket.send(message);
      });
    });
    await openPage(page, await run({ files: [path] }));
    await screen(page);
    isHeld = true;
    const at = await value(record(page, '2'), ['first']).boundingBox();
    if (!at) throw new Error('not on the page');
    const [x, y] = [at.x + at.width / 2, at.y + at.height / 2];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.up();
    await expect(record(page, '2')).toHaveClass(/k-open/);
    await expect(rows(page).filter({ hasText: '"first": 1' })).toHaveCount(0);
    await expect.poll(() => held.length).toBeGreaterThan(0);
    await page.mouse.down({ clickCount: 2 });
    isHeld = false;
    for (const send of held.splice(0)) send();
    await expect(rows(page).filter({ hasText: '"first": 1' })).toHaveCount(1);
    await screen(page);
    await page.mouse.up({ clickCount: 2 });
    await isOnItsLine(page, '"first": 1', '1');
  });
});

test('in an object, and in a list that is too large to expand', async ({ page, run }, testInfo) => {
  const path = join(testInfo.outputPath('.'), 'one.json');
  const big = Array.from({ length: 40_000 }, (_, at) => `made up item number ${at}`);
  writeFileSync(path, JSON.stringify({ small: { a: 1, b: [2] }, text: 'x', big }));
  await openPage(page, await run({ files: [path] }));
  await value(record(page, '1'), ['b', 0]).dblclick();
  await isOnItsLine(page, '2', '2');
  await page.keyboard.press('Escape');
  await value(record(page, '2'), []).click();
  await expect(record(page, '2')).toHaveClass(/k-value.*current/);
  // Its arrow zooms, and so does a click on the line. The second click is about nothing that comes then.
  await record(page, '3').locator('.num').dblclick();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  await expect(record(page, '1')).toContainText('number 0');
  await screen(page);
  await expect(field(page)).toHaveCount(0);
});

test('with several files in view', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const files = ['a.jsonl', 'b.jsonl'].map((name) => write(folder, name, 3));
  await openPage(page, await run({ files }));
  await page.locator('.all-files .open').click();
  await expect(page.locator('#file-name')).toHaveText(inView.allTitle(2));
  await expect(rows(page)).toHaveCount(6);
  await value(rows(page).nth(4), ['name']).dblclick();
  await expect(toast(page, editing.oneFileToEdit)).toBeVisible();
  await expect(field(page)).toHaveCount(0);
  await expect(bar(page)).toHaveCount(0);
  await expect(rows(page).nth(4)).toHaveClass(/k-open/);
  await expect(rows(page).nth(1)).toHaveClass(/k-compact/);
  await expect(current(page)).toContainText('"name": "made up"');
  await rows(page).nth(4).click();
  await expect(rows(page)).toHaveCount(6);
});

test('at the end of the list, where nothing can keep its place', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [write(testInfo.outputPath('.'))] }));
  await goTo(page, '100');
  await screen(page);
  await value(record(page, '100'), ['user', 'city']).dblclick();
  await isOnItsLine(page, '"city"', '"Nowhere"');
  await page.keyboard.press('Escape');
  await record(page, '100').locator('.num').click({ clickCount: 2 });
  await screen(page);
  await expect(record(page, '100')).toHaveClass(/k-compact.*current/);
});
