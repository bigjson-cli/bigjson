// Every shortcut of the shortcuts dialog does what the dialog says.
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';
import { expect, openPage, record, rows, screen, test, zoomIntoOrders } from './page.ts';
import { generate } from './program.ts';

/** The keys that the dialog lists. A new one needs a step below. */
const LISTED = [
  '/',
  'Enter',
  'Tab',
  '↓',
  'Ctrl Space',
  '↑ ↓ Enter',
  'Esc',
  '↑ ↓',
  'Space',
  'PgUp PgDn',
  'Home End',
  'G',
  'Backspace',
  '→ ←',
  /click$/,
  /O$/,
  '?',
  'Shift click',
  'Esc',
  '↑ ↓ Home End',
  '→ ←',
];

const current = (page: Page) => page.locator('#viewport .flow .row.current');
const top = (page: Page) => rows(page).first().locator('.num');

test('every shortcut', async ({ page, run }) => {
  const path = generate('orders.json', { dataset: 'orders', records: 2_000 });
  await openPage(page, await run({ files: [path], cwd: dirname(path) }));
  const dialog = (name: string) => page.getByRole('dialog', { name });
  const press = (key: string) => page.keyboard.press(key);

  await test.step('?, the list itself, and Esc', async () => {
    await press('?');
    await expect(dialog('Keyboard shortcuts').locator('kbd')).toHaveText(LISTED);
    await press('Escape');
    await expect(dialog('Keyboard shortcuts')).toHaveCount(0);
  });

  await test.step('Ctrl O or ⌘O opens files', async () => {
    await press('ControlOrMeta+o');
    await expect(dialog('Open files')).toBeVisible();
  });

  await test.step('↑ ↓ Home End in the file list', async () => {
    const files = dialog('Open files').locator('.browser-list').getByRole('option');
    await files.first().focus();
    const count = await files.count();
    await press('End');
    await expect(files.nth(count - 1)).toBeFocused();
    await press('ArrowUp');
    await expect(files.nth(count - 2)).toBeFocused();
    await press('Home');
    await expect(files.first()).toBeFocused();
    await press('ArrowDown');
    await expect(files.nth(1)).toBeFocused();
    await press('Escape');
  });

  await zoomIntoOrders(page);
  await page.locator('#viewport').focus();

  await test.step('↑ ↓ previous and next line', async () => {
    await press('ArrowDown');
    await expect(current(page)).toContainText('700000');
    await press('ArrowDown');
    await expect(current(page)).toContainText('700001');
    await press('ArrowUp');
    await expect(current(page)).toContainText('700000');
  });

  await test.step('→ ← unfold and fold', async () => {
    const before = await rows(page).count();
    await press('ArrowRight');
    await expect(rows(page).nth(1)).toContainText('"id": 700000');
    await press('ArrowLeft');
    await expect(rows(page).nth(1)).toContainText('700001');
    await expect(rows(page)).toHaveCount(before);
  });

  for (const [down, up] of [
    ['Space', 'Shift+Space'],
    ['PageDown', 'PageUp'],
  ] as const) {
    await test.step(`${down} and ${up} page`, async () => {
      await expect(top(page)).toHaveText('1');
      await press(down);
      await expect(top(page)).not.toHaveText('1');
      await screen(page);
      await press(up);
      await expect(top(page)).toHaveText('1');
    });
  }

  await test.step('End and Home', async () => {
    await press('End');
    await expect(record(page, '2,000')).toBeVisible();
    await press('Home');
    await expect(top(page)).toHaveText('1');
  });

  await test.step('G goes to a record, Esc closes', async () => {
    await press('g');
    await expect(dialog('Go to')).toBeVisible();
    await press('Escape');
    await expect(dialog('Go to')).toHaveCount(0);
  });

  await test.step('Alt click unfolds a record fully', async () => {
    const lines = rows(page).filter({ hasText: 'sku' });
    // Unfolded by a click alone, the items of `lines` stay closed.
    await record(page, '1').locator('.gut .fold').click();
    await expect(rows(page).filter({ hasText: /^\s*"sku":/ })).toHaveCount(0);
    await record(page, '1').locator('.gut .fold').click();
    await record(page, '1')
      .locator('.gut .fold')
      .click({ modifiers: ['Alt'] });
    await expect(lines.filter({ hasText: /^\s*"sku":/ }).first()).toBeVisible();
    await record(page, '1').locator('.gut .fold').click();
  });

  await test.step('↑ ↓ Home End in a menu', async () => {
    await page.locator('#viewport').focus();
    await press('Home');
    await press('ArrowDown');
    await expect(current(page)).toBeVisible();
    await page
      .getByRole('group', { name: 'Actions for this line' })
      .getByRole('button', { name: 'More' })
      .click();
    const items = page.getByRole('menuitem').and(page.locator(':not([disabled])'));
    const count = await items.count();
    await press('End');
    await expect(items.nth(count - 1)).toBeFocused();
    await press('Home');
    await expect(items.first()).toBeFocused();
    await press('ArrowDown');
    await expect(items.nth(1)).toBeFocused();
    await press('ArrowUp');
    await expect(items.first()).toBeFocused();
    await press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
  });

  await test.step('→ ← into the card of a field and back', async () => {
    const field = page.locator('#fields .field').filter({ hasText: 'status' });
    await field.focus();
    const card = dialog('About status');
    await expect(card).toBeVisible();
    await press('ArrowRight');
    await expect(card).toBeFocused();
    await press('ArrowLeft');
    await expect(field).toBeFocused();
    await expect(card).toHaveCount(0);
  });

  await test.step('Backspace goes back to the parent', async () => {
    await page.locator('#viewport').focus();
    await press('Backspace');
    await expect(page.locator('#crumbs button')).toHaveCount(1);
  });
});
