// Zooming into a list of a document and back, and the actions of a row.
import { readFileSync, writeFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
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
  for (const number of [second, second + 1]) {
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

test('row actions', async ({ page, run }) => {
  const path = generate('orders.json', { dataset: 'orders', records: 2_000 });
  const text = lineOfOrder(path, 2);
  const order = JSON.parse(text) as { customer: { name: string } };
  const copies = await keepCopies(page);
  await openPage(page, await run({ files: [path] }));
  await zoomIntoOrders(page);
  const second = record(page, '2');
  const actions = page.getByRole('group', { name: 'Actions for this line' });
  const menu = async (item: string) => {
    await actions.getByRole('button', { name: 'More' }).click();
    await page.getByRole('menuitem', { name: item }).click();
  };

  await second.locator('[data-path=\'["customer","name"]\']').click();
  await actions.getByRole('button', { name: 'Copy value' }).click();
  await expect.poll(copies).toEqual([order.customer.name]);
  await menu('Copy path');
  await expect.poll(copies).toEqual([order.customer.name, 'customer.name']);
  await menu('Copy record as JSON');
  await expect.poll(copies).toEqual([order.customer.name, 'customer.name', text]);
  await expect(page.locator('.toast')).toHaveText('Copied');

  // By keyboard: from the records to the actions of the current line.
  await page.locator('#viewport').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Tab');
  await expect(actions.getByRole('button', { name: 'Copy value' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await copies()).length).toBe(4);

  await second.locator('[data-path=\'["lines"]\']').first().click();
  await menu('Zoom in');
  await expect(page.locator('#crumbs button')).toHaveText([/orders\.json/, 'orders', 'record 2', 'lines']);
  await expect(record(page, '1')).toContainText('"sku"');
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
  await expect(stub).toContainText('200,000 items');
  // A large list is opened on its own.
  await stub.locator('.stub').click();
  await expect(page.locator('#crumbs button')).toHaveText(['large.jsonl', 'record 1', 'list']);
  await expect(page.locator('#st-records')).toHaveText('200,000 records');
});

test('shows where a document breaks, and reopens it as lines', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('broken.json');
  writeFileSync(path, '[\n{"first":1},\n{"second":2},\nnonsense\n]\n');
  await openPage(page, await run({ files: [path] }));
  await expect(record(page, '2')).toContainText('"second":2');
  await expect(rows(page).locator('.fault')).toContainText(/offset|unexpected/i);
  await page.getByRole('button', { name: 'Reopen as JSONL' }).click();
  await expect(page.locator('#st-records')).toHaveText('5 records');
  await expect(record(page, '4')).toContainText('nonsense');
});
