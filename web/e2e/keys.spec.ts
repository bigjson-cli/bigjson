// Every shortcut of the shortcuts dialog does what the dialog says.
import { readFileSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';
import {
  answered,
  applyTyped,
  count,
  expect,
  matches,
  openPage,
  query,
  record,
  rows,
  screen,
  test,
  zoomIntoOrders,
} from './page.ts';
import { generate } from './program.ts';

/**
 * The keys that the dialog lists. A new one needs a step below; those of stages have theirs in
 * `stages.spec.ts`, and those of the group `Edit` get theirs when phase 3 is joined.
 */
const LISTED = [
  '/',
  'Enter',
  'Tab',
  '↓',
  'Ctrl Space',
  '↑ ↓ Enter',
  'Esc',
  'N',
  /Enter$/,
  '↑ ↓',
  '. ,',
  'Space',
  'PgUp PgDn',
  'Home End',
  'G',
  'Backspace',
  'T',
  '→ ←',
  'Shift →',
  /click$/,
  'Enter',
  'Double-click',
  'Enter',
  'Esc',
  /Enter$/,
  'Esc',
  /^(?:Ctrl |⌘)Z$/,
  /Z$/,
  /Y$/,
  /S$/,
  /O$/,
  /Enter$/,
  'Shift S',
  'I',
  '?',
  'Shift click',
  'Shift Enter',
  'Esc',
  '↑ ↓ Home End',
  '→ ←',
];

const current = (page: Page) => page.locator('#viewport .flow .row.current');
const picked = (page: Page) => page.locator('#viewport .flow .picked');
const top = (page: Page) => rows(page).first().locator('.num');

test('Ctrl Enter exports', async ({ page, run }, testInfo) => {
  const files = [generate('events.jsonl', { records: 2_000 })];
  await openPage(page, await run({ files }));
  const box = page.getByRole('dialog', { name: 'Export records' });
  const field = box.getByRole('combobox', { name: 'Query' });
  const main = box.getByRole('button', { name: 'Export', exact: true });
  await page.getByRole('button', { name: 'Export…' }).click();
  // Nothing while the button is off.
  await field.fill('$.map(r => x)');
  await expect(main).toBeDisabled();
  await field.press('ControlOrMeta+Enter');
  await expect(field).toHaveValue('$.map(r => x)');
  await field.fill('$.map(r => r.level)');
  await expect(main).toBeEnabled();
  const path = testInfo.outputPath('levels.jsonl');
  await box.getByRole('textbox', { name: 'Write to' }).fill(path);
  // From the field, where `Enter` alone is a new line.
  await field.press('ControlOrMeta+Enter');
  await expect(page.getByText(/^Exported [\d,]+ records/)).toContainText(path);
  await expect(box).toHaveCount(0);
  expect(readFileSync(path, 'utf8')).toMatch(/^("\w+"\n)+$/);

  // With `--read-only` it is the download.
  const program = await run({ files, args: ['--read-only'], data: testInfo.outputPath('read-only') });
  await openPage(page, program);
  await page.getByRole('button', { name: 'Export…' }).click();
  const download = page.waitForEvent('download');
  await field.press('ControlOrMeta+Enter');
  expect((await download).suggestedFilename()).toMatch(/events\.export\.jsonl$/);
});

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

  await test.step('Shift S shows all sessions, Esc closes', async () => {
    await press('Shift+S');
    await expect(dialog('Sessions')).toBeVisible();
    await press('Escape');
    await expect(dialog('Sessions')).toHaveCount(0);
  });

  await test.step('I opens the indexes, and closes them', async () => {
    await press('i');
    await expect(page.locator('#drawer')).toBeVisible();
    await press('i');
    await expect(page.locator('#drawer')).toBeHidden();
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

  await test.step('. , go through the values of a record', async () => {
    await press('.');
    await expect(picked(page)).toHaveText(['700000']);
    await press('.');
    await expect(picked(page)).not.toHaveText(['700000']);
    await press(',');
    await expect(picked(page)).toHaveText(['700000']);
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

  await test.step('Shift → unfolds a record fully', async () => {
    const inside = rows(page).filter({ hasText: /^\s*"sku":/ });
    await press('ArrowDown');
    await press('ArrowRight');
    await expect(rows(page).nth(1)).toContainText('"id": 700000');
    await expect(inside).toHaveCount(0);
    await press('Shift+ArrowRight');
    await expect(inside.first()).toBeVisible();
    await press('ArrowLeft');
    await expect(rows(page).nth(1)).toContainText('700001');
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

  const input = query(page);
  const list = page.getByRole('listbox', { name: 'Completions' });
  const applied = 'status == "paid"';

  await test.step('/ focuses the filter', async () => {
    await page.locator('#viewport').focus();
    await press('/');
    await expect(input).toBeFocused();
  });

  await test.step('Tab accepts a completion, Enter applies the filter', async () => {
    await page.keyboard.type('stat');
    await answered(page, 'stat');
    await expect(list.getByRole('option').first()).toContainText('status');
    await press('Tab');
    await expect(input).toHaveValue(/^status ?$/);
    await page.keyboard.type(' == "paid"');
    await expect(input).toHaveValue(applied);
    await applyTyped(page);
    await matches(page);
  });

  for (const open of ['ArrowDown', 'Control+Space']) {
    await test.step(`${open} opens completion`, async () => {
      await input.fill('');
      await expect(list).toBeHidden();
      await press(open);
      await expect(list).toBeVisible();
      await press('Escape');
      await expect(list).toBeHidden();
    });
  }

  await test.step('↑ ↓ Enter move in the list and accept', async () => {
    await press('ArrowDown');
    const options = list.getByRole('option');
    await expect(options.first()).toHaveAttribute('aria-selected', 'true');
    await press('ArrowDown');
    await expect(options.nth(1)).toHaveAttribute('aria-selected', 'true');
    await press('ArrowDown');
    await press('ArrowUp');
    await expect(options.nth(1)).toHaveAttribute('aria-selected', 'true');
    const label = (await options.nth(1).locator('.text').textContent()) ?? '';
    expect(label).not.toBe('');
    await press('Enter');
    // The list of what may come next can open at once, so it is not looked at.
    await expect(input).toHaveValue(new RegExp(`^${label.replaceAll('.', '\\.')} ?$`));
    await input.blur();
    await page.locator('#viewport').focus();
  });

  await test.step('Esc goes back to the applied filter', async () => {
    await input.fill('total > 1');
    // With the list closed; with it open, `Esc` only closes it.
    await input.blur();
    await input.focus();
    await press('Escape');
    await expect(input).toHaveValue(applied);
  });

  await test.step('Shift click adds a condition with "and"', async () => {
    const chip = page
      .locator('#chips button.chip', { has: page.locator('.est', { hasNotText: 'Zoom in' }) })
      .first();
    const text = (await chip.locator('.text').textContent()) ?? '';
    await chip.click({ modifiers: ['Shift'] });
    await expect(input).toHaveValue(`${applied} and ${text}`);
    await page.locator('#filter-clear').click();
    await expect(count(page)).toBeHidden();
  });

  await test.step('Shift Enter adds a condition with "and"', async () => {
    const chips = page.locator('#chips button.chip', { has: page.locator('.text') });
    const [first, second] = [chips.nth(0), chips.nth(1)];
    const texts = [await first.locator('.text').textContent(), await second.locator('.text').textContent()];
    await first.focus();
    await press('Enter');
    await expect(input).toHaveValue(texts[0] ?? '');
    await second.focus();
    await press('Shift+Enter');
    await expect(input).toHaveValue(texts.join(' and '));
    await page.locator('#filter-clear').click();
    await expect(count(page)).toBeHidden();
  });

  await test.step('Backspace goes back to the parent', async () => {
    await page.locator('#viewport').focus();
    await press('Backspace');
    await expect(page.locator('#crumbs button')).toHaveCount(1);
  });
});
