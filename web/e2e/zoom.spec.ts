// Zooming into a list of a document and back, and the actions of a row.
import { readFileSync, writeFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as records from '../src/texts/records.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import { expect, openPage, record, rows, screen, test, wheel, zoomIntoOrders } from './page.ts';
import { generate } from './program.ts';

test('zooms in and back', async ({ page, run }) => {
  const path = generate('orders.json', { dataset: 'orders', records: 250_000 });
  await openPage(page, await run({ files: [path] }));
  await zoomIntoOrders(page);
  await wheel(page, 300, 20);
  await screen(page);
  // Two records below the top are opened, so that there is something to keep.
  const closed = await screen(page);
  const second = Number((await rows(page).nth(2).locator('.num').textContent())?.replaceAll(',', ''));
  // The lower one first: opening the other pushes it out of the view, and only the page scrolls there.
  for (const number of [second + 1, second]) {
    await record(page, number.toLocaleString('en-US')).locator('.gut .fold').click();
  }
  const before = await screen(page);
  expect(before).not.toEqual(closed);
  expect(before[0]).not.toContain('700000');

  await page.locator('#viewport').focus();
  await page.keyboard.press('Backspace');
  await expect(page.locator('#crumbs button')).toHaveCount(1);
  await expect(rows(page).filter({ hasText: '"orders"' })).toBeVisible();
  // As the first time, but the list comes back where it was, not at its first record.
  await rows(page).filter({ hasText: '"orders"' }).locator('.stub').click();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  expect(await screen(page)).toEqual(before);
});

/** Replaces the clipboard with one that keeps what it is given. */
async function keepCopies(page: Page): Promise<() => Promise<string[]>> {
  await page.addInitScript(() => {
    const copies: string[] = [];
    Object.assign(window, { copies });
    navigator.clipboard.write = async (items) => {
      for (const item of items) copies.push(await (await item.getType('text/plain')).text());
    };
    navigator.clipboard.writeText = async (text) => {
      copies.push(text);
    };
  });
  return () => page.evaluate(() => (window as unknown as { copies: string[] }).copies);
}

/** An order as it is in the file: a line of its own, with a comma after it. */
function lineOfOrder(path: string, number: number): string {
  const lines = readFileSync(path, 'utf8').split('\n');
  const first = lines.indexOf('"orders":[') + 1;
  return (lines[first + number - 1] ?? '').replace(/,$/, '');
}

test('row actions', async ({ page, run, browserName }) => {
  const path = generate('orders.json', { dataset: 'orders', records: 2_000 });
  const text = lineOfOrder(path, 2);
  const order = JSON.parse(text) as { customer: { name: string } };
  // WebKit lets no test read the clipboard, and it is the browser that refuses a
  // write outside a click. So the page writes to the real one there, and what it
  // shows says whether it was allowed to.
  const copies = browserName === 'webkit' ? null : await keepCopies(page);
  const expected: string[] = [];
  const toast = page.locator('.toast');
  const copied = async (what: string) => {
    expected.push(what);
    if (copies) await expect.poll(copies).toEqual(expected);
    await expect(toast).toHaveText(statusBar.copied);
    // A toast that is there swallows the next one with the same words.
    await expect(toast).toHaveCount(0);
  };
  const second = record(page, '2');
  const actions = page.getByRole('group', { name: records.lineActions });
  const menu = async (item: string) => {
    await actions.getByRole('button', { name: common.more }).click();
    await page.getByRole('menuitem', { name: item }).click();
  };

  await test.step('open the list of orders', async () => {
    await openPage(page, await run({ files: [path] }));
    await zoomIntoOrders(page);
  });
  await test.step(records.copyValue, async () => {
    await second.locator('[data-path=\'["customer","name"]\']').click();
    await actions.getByRole('button', { name: records.copyValue }).click();
    await copied(order.customer.name);
  });
  await test.step(records.copyPath, async () => {
    await menu(records.copyPath);
    await copied('customer.name');
  });
  await test.step(records.copyRecord, async () => {
    await menu(records.copyRecord);
    await copied(text);
  });
  await test.step('copy by keyboard: from the records to the actions of the current line', async () => {
    await page.locator('#viewport').focus();
    await page.keyboard.press('ArrowDown');
    // Safari on a Mac goes to a button with Option and Tab only.
    const next = browserName === 'webkit' && process.platform === 'darwin' ? 'Alt+Tab' : 'Tab';
    await page.keyboard.press(next); // "Filter by this"
    await page.keyboard.press(next);
    await expect(actions.getByRole('button', { name: records.copyValue })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(toast).toHaveText(statusBar.copied);
    if (copies) await expect.poll(async () => (await copies()).length).toBe(4);
  });
  await test.step(suggestions.zoomIn, async () => {
    // At the right of its one line the list is out of sight, so the record is opened.
    await second.locator('.gut .fold').click();
    await rows(page)
      .filter({ hasText: /^\s*"lines": / })
      .first()
      .locator('.code > .k')
      .click();
    await menu(suggestions.zoomIn);
    await expect(page.locator('#crumbs button')).toHaveText([/orders\.json/, 'orders', 'Record 2', 'lines']);
    await expect(record(page, '1')).toContainText('"sku"');
  });
});

test('opens a large record in parts', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('large.jsonl');
  // Above 1 MiB a record is sent as an outline, and a member above 256 KiB as a stub.
  const list = Array.from({ length: 200_000 }, (_, i) => i);
  writeFileSync(path, `${JSON.stringify({ long: 'x'.repeat(600_000), list, last: true })}\n{"next":1}\n`);
  await openPage(page, await run({ files: [path] }));
  await record(page, '1').locator('.gut .fold').click();
  await expect(rows(page).filter({ hasText: '"last": true' })).toBeVisible();
  const stub = rows(page).filter({ hasText: '"list":' });
  await expect(stub).toContainText(records.itemCount(200_000));
  // A large list is opened on its own.
  await stub.locator('.stub').click();
  await expect(page.locator('#crumbs button')).toHaveText(['large.jsonl', 'Record 1', 'list']);
  await expect(page.locator('#st-records')).toHaveText('200,000 records');
});

test('shows where a document breaks, and reopens it as lines', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('broken.json');
  writeFileSync(path, '[\n{"first":1},\n{"second":2},\nnonsense\n]\n');
  await openPage(page, await run({ files: [path] }));
  await expect(record(page, '2')).toContainText('"second":2');
  await expect(rows(page).locator('.fault')).toContainText(/offset|unexpected/i);
  await page.getByRole('button', { name: sidebar.reopenJsonl }).click();
  await expect(page.locator('#st-records')).toHaveText('5 records');
  await expect(record(page, '4')).toContainText('nonsense');
});

test('the button behind a long text is seen and clicked without Wrap', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('long.jsonl');
  // Behind `Copy value` stands the start of a text above 1 MiB.
  const long = { id: 1, text: 'word '.repeat(300), last: true };
  writeFileSync(path, `${JSON.stringify(long)}\n${JSON.stringify({ id: 2, body: 'x'.repeat(1_200_000) })}\n`);
  await openPage(page, await run({ files: [path] }));
  await record(page, '2').locator('.gut .fold').click();
  await rows(page).filter({ hasText: '"body":' }).locator('.stub').click();
  await record(page, '1').locator('.gut .fold').click();
  const row = rows(page).filter({ hasText: '"text":' });
  const body = rows(page).filter({ hasText: '"body":' });
  const more = row.getByRole('button', { name: records.showMore });
  const copy = body.getByRole('button', { name: records.copyValue });
  for (const width of [1280, 700, 390]) {
    await page.setViewportSize({ width, height: 720 });
    for (const [line, button] of [
      [row, more],
      [body, copy],
    ] as const) {
      await expect(button).toBeInViewport({ ratio: 1 });
      expect((await line.boundingBox())?.height, `one line per row at ${width}`).toBe(22);
      // Nothing lies over it, also not the actions of the line under the pointer.
      await line.locator('.k').hover();
      await button.click({ trial: true });
    }
  }
  await more.click();
  await expect(more).toHaveCount(0);
  await expect(row).toContainText('word word');
});
