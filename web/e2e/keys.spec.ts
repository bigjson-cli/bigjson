// Every shortcut of the shortcuts dialog does what the dialog says.

import { readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as helpDialog from '../src/texts/help_dialog.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import * as records from '../src/texts/records.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import { area, field, pendingIs, toast, value } from './edits.ts';
import {
  answered,
  applyTyped,
  count,
  expect,
  filterBy,
  goTo,
  matches,
  openPage,
  query,
  record,
  rows,
  screen,
  test,
  wheel,
  zoomIntoOrders,
} from './page.ts';
import { generate, type Program } from './program.ts';

/**
 * The keys that the dialog lists. A new one needs a step below; those of stages have theirs in
 * `stages.spec.ts`, and those of the group `Edit` in the test after this one.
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
  helpDialog.doubleClick,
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
  helpDialog.shiftClick,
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
  const box = page.getByRole('dialog', { name: exportTexts.title });
  const field = box.getByRole('combobox', { name: 'Query' });
  const main = box.getByRole('button', { name: exportTexts.doExport, exact: true });
  await page.getByRole('button', { name: layout.exportButton }).click();
  // Nothing while the button is off.
  await field.fill('$.map(r => x)');
  await expect(main).toBeDisabled();
  await field.press('ControlOrMeta+Enter');
  await expect(field).toHaveValue('$.map(r => x)');
  await field.fill('$.map(r => r.level)');
  await expect(main).toBeEnabled();
  const path = testInfo.outputPath('levels.jsonl');
  await box.getByRole('textbox', { name: exportTexts.writeTo }).fill(path);
  // From the field, where `Enter` alone is a new line.
  await field.press('ControlOrMeta+Enter');
  await expect(
    page.getByText(new RegExp(`^${exportTexts.exported(0).split('0')[0]}[\\d,]+ records`)),
  ).toContainText(path);
  await expect(box).toHaveCount(0);
  expect(readFileSync(path, 'utf8')).toMatch(/^("\w+"\n)+$/);

  // With `--read-only` it is the download.
  const program = await run({ files, args: ['--read-only'], data: testInfo.outputPath('read-only') });
  await openPage(page, program);
  await page.getByRole('button', { name: layout.exportButton }).click();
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
    await expect(dialog(helpDialog.title).locator('kbd')).toHaveText(LISTED);
    await press('Escape');
    await expect(dialog(helpDialog.title)).toHaveCount(0);
  });

  await test.step('Ctrl O or ⌘O opens files', async () => {
    await press('ControlOrMeta+o');
    await expect(dialog(sidebar.openTitle)).toBeVisible();
  });

  await test.step('↑ ↓ Home End in the file list', async () => {
    const files = dialog(sidebar.openTitle).locator('.browser-list').getByRole('option');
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

  await test.step('a key right after Home is not lost', async () => {
    await press('End');
    await expect(record(page, '2,000')).toBeVisible();
    // Both before the program can have answered.
    await page.locator('#viewport').evaluate((view) => {
      for (const key of ['Home', 'ArrowDown']) {
        view.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
      }
    });
    await expect(current(page)).toContainText('700001');
    await press('Home');
    await expect(current(page)).toContainText('700000');
  });

  await test.step('G goes to a record, Esc closes', async () => {
    await press('g');
    await expect(dialog('Go to')).toBeVisible();
    await press('Escape');
    await expect(dialog('Go to')).toHaveCount(0);
  });

  await test.step('Shift → unfolds a record fully', async () => {
    const inside = rows(page).filter({ hasText: /^\s*"sku":/ });
    // Not the first record: what was once unfolded fully is so again after the next click.
    await press('ArrowDown');
    await expect(current(page)).toContainText('700001');
    await press('ArrowRight');
    await expect(rows(page).nth(2)).toContainText('"id": 700001');
    await expect(inside).toHaveCount(0);
    await press('Shift+ArrowRight');
    await expect(inside.first()).toBeVisible();
    await press('ArrowLeft');
    await expect(rows(page).nth(2)).toContainText('700002');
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
      .getByRole('group', { name: records.lineActions })
      .getByRole('button', { name: common.more })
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
    await press('ArrowUp');
    await expect(card.getByRole('button').last()).toBeFocused();
    await press('ArrowLeft');
    await expect(field).toBeFocused();
    await expect(card).toHaveCount(0);
  });

  const input = query(page);
  const list = page.getByRole('listbox', { name: layout.completions });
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
      .locator('#chips button.chip', { has: page.locator('.est', { hasNotText: suggestions.zoomIn }) })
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
    await matches(page); // only what is applied is added to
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

test('every shortcut of the group Edit', async ({ page, run }, testInfo) => {
  const path = linesOf(testInfo.outputPath('edit.jsonl'), ['{"n":1,"text":"a"}', '{"n":2}']);
  await openPage(page, await run({ files: [path] }));
  const press = (key: string) => page.keyboard.press(key);
  const first = record(page, '1');

  await test.step('Enter edits the current value, and takes the new one', async () => {
    await page.locator('#viewport').focus();
    await press('ArrowDown');
    await press('.');
    await press('Enter');
    await expect(field(page)).toHaveValue('1');
    await page.keyboard.type('11');
    await press('Enter');
    await expect(first).toContainText('"n":11');
  });

  await test.step('a double-click edits a value, and Esc leaves it as it was', async () => {
    await value(first, ['text']).dblclick();
    await expect(field(page)).toHaveValue('"a"');
    await page.keyboard.type('"b"');
    await press('Escape');
    await expect(field(page)).toHaveCount(0);
    await expect(first).toContainText('"text":"a"');
    await pendingIs(page, 1);
  });

  await test.step('Ctrl Enter takes a record, and Esc leaves it as it was', async () => {
    for (const [key, shown] of [
      ['Escape', '{"n":2}'],
      ['ControlOrMeta+Enter', '{"n":22}'],
    ] as const) {
      await record(page, '2').locator('.num').click();
      await press('Enter');
      await expect(area(page)).toBeFocused();
      await area(page).fill('{"n":22}');
      await press(key);
      await expect(area(page)).toHaveCount(0);
      await expect(record(page, '2')).toContainText(shown);
    }
    await pendingIs(page, 2);
  });

  await test.step('Ctrl Z takes back, Ctrl Shift Z and Ctrl Y bring back', async () => {
    for (const key of ['ControlOrMeta+Shift+z', 'ControlOrMeta+y']) {
      await press('ControlOrMeta+z');
      await pendingIs(page, 1);
      await expect(record(page, '2')).toContainText('{"n":2}');
      await press(key);
      await pendingIs(page, 2);
      await expect(record(page, '2')).toContainText('{"n":22}');
    }
  });

  await test.step('Ctrl S saves, also while a value is typed', async () => {
    await value(first, ['text']).dblclick();
    await page.keyboard.type('"c"');
    await press('ControlOrMeta+s');
    await expect(toast(page, pending.saved)).toBeVisible();
    await pendingIs(page, 0);
    expect(readFileSync(path, 'utf8')).toBe('{"n":11,"text":"c"}\n{"n":22}\n');
  });
});

/** A file of these lines. */
function linesOf(path: string, lines: string[]): string {
  writeFileSync(path, lines.map((line) => `${line}\n`).join(''));
  return path;
}

/** Whether an element, or of one with several lines the first, can be seen from its start to its end. */
function isPainted(element: Element): boolean {
  const [line] = element.getClientRects();
  if (!line) return false;
  const isThere = (x: number) => element.contains(document.elementFromPoint(x, line.top + line.height / 2));
  return isThere(line.left + 2) && (line.width > 500 || isThere(line.right - 2));
}

test('a picked value beyond the edge is seen', async ({ page, run }, testInfo) => {
  const long = `{"first":1,"text":"${'x'.repeat(300)}","second":2,"last":3}`;
  await openPage(page, await run({ files: [linesOf(testInfo.outputPath('wide.jsonl'), [long, '{"a":1}'])] }));
  await page.locator('#viewport').focus();
  await page.keyboard.press('ArrowDown');
  const box = async (at: Locator) => {
    const found = await at.boundingBox();
    if (!found) throw new Error('it is not on the page');
    return { from: found.x, to: found.x + found.width };
  };
  const code = record(page, '1').locator('.code');
  const name = record(page, '1').locator('.k').first();
  const start = await box(name);
  // Before the keys the last value is beyond the edge.
  const last = record(page, '1').locator('.n').last();
  expect((await box(last)).from).toBeGreaterThan((await box(code)).to);
  for (const value of ['1', /^"x/, '2', '3']) {
    await page.keyboard.press('.');
    await expect(picked(page)).toHaveText([value]);
    // What is cut off, or under the actions of the row, is not found at its place.
    await expect.poll(() => picked(page).evaluate(isPainted)).toBe(true);
  }
  // A click is on what can be seen, so it moves nothing: neither back …
  const moved = await box(name);
  await record(page, '1').locator('.n').nth(1).click();
  await expect(picked(page)).toHaveText(['2']);
  expect(await box(name)).toEqual(moved);
  // … nor on, when the value goes on behind the edge.
  await page.keyboard.press('ArrowDown');
  await record(page, '1')
    .locator('.s')
    .click({ position: { x: 5, y: 5 } });
  await expect(picked(page)).toHaveText([/^"x/]);
  expect(await box(name)).toEqual(start);
  await page.keyboard.press('.');
  expect(await box(name)).not.toEqual(start);
  // With `Wrap` everything is on the screen anyway.
  await page.getByRole('button', { name: layout.wrap }).click();
  await expect(picked(page)).toHaveText(['2']);
  await expect(code).not.toHaveAttribute('style', /text-indent/);
  await page.locator('#viewport').focus();
  await page.keyboard.press(',');
  await expect(picked(page)).toHaveText([/^"x/]);
  await expect(code).not.toHaveAttribute('style', /text-indent/);
  await page.keyboard.press('.');
  await page.getByRole('button', { name: layout.wrap }).click();
  await expect(code).toHaveAttribute('style', /text-indent: -/);
  await expect.poll(() => picked(page).evaluate(isPainted)).toBe(true);
  // The start of the line is there again when the pick is gone.
  await page.locator('#viewport').focus();
  await page.keyboard.press('ArrowDown');
  await expect(picked(page)).toHaveCount(0);
  expect(await box(name)).toEqual(start);
});

/** Whether the picked value lies inside of the view, and is not covered. */
async function isSeen(page: Page): Promise<void> {
  await expect(picked(page)).toHaveCount(1);
  await expect.poll(() => picked(page).evaluate(isPainted)).toBe(true);
}

test.describe('a picked value is brought into the view', () => {
  /** Opens a file of these lines with the focus on the records. */
  const open = async (page: Page, program: Promise<Program>) => {
    await openPage(page, await program);
    await page.locator('#viewport').focus();
  };
  const toggle = async (page: Page, name: string) => {
    await page.getByRole('button', { name }).click();
    await page.locator('#viewport').focus();
  };

  test('in a record that is higher than the view', async ({ page, run }, testInfo) => {
    const vals = Array.from({ length: 10_000 }, (_, n) => n);
    const path = linesOf(testInfo.outputPath('tall.jsonl'), [JSON.stringify({ vals, end: 1 })]);
    await open(page, run({ files: [path] }));
    await toggle(page, layout.wrap);
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press(',');
    await isSeen(page);
    const last = await picked(page).getAttribute('data-path');
    // There is no next value, but the last one is out of sight.
    await screen(page);
    await wheel(page, -1_000);
    await expect.poll(() => picked(page).evaluate(isPainted)).toBe(false);
    await page.keyboard.press('.');
    await isSeen(page);
    await expect(picked(page)).toHaveAttribute('data-path', last ?? '');
  });

  test('clear of the actions with Wrap', async ({ page, run }, testInfo) => {
    const many = JSON.stringify(Object.fromEntries(Array.from({ length: 80 }, (_, n) => [`k${n}`, n])));
    const lines = Array.from({ length: 60 }, () => many);
    await open(page, run({ files: [linesOf(testInfo.outputPath('many.jsonl'), lines)] }));
    await toggle(page, layout.wrap);
    for (const width of [1_280, 1_000, 700]) {
      await page.setViewportSize({ width, height: 720 });
      await page.keyboard.press('Home');
      await expect(current(page)).toBeVisible();
      await screen(page);
      for (let n = 0; n < 80; n++) {
        await page.keyboard.press('.');
        await expect(picked(page)).toHaveText([String(n)]);
        await isSeen(page);
      }
      // For the next width from the start again.
      await page.keyboard.press('ArrowDown');
      await expect(picked(page)).toHaveCount(0);
    }
  });

  test('clear of the actions on the last line of the view', async ({ page, run }, testInfo) => {
    const many = JSON.stringify(Object.fromEntries(Array.from({ length: 80 }, (_, n) => [`k${n}`, n])));
    const lines = Array.from({ length: 60 }, () => many);
    await open(page, run({ files: [linesOf(testInfo.outputPath('many.jsonl'), lines)] }));
    await toggle(page, layout.wrap);
    await goTo(page, '30');
    await expect(current(page).locator('.num')).toHaveText('30');
    await screen(page);
    const view = await page.locator('#viewport').boundingBox();
    if (!view) throw new Error('no view');
    await wheel(page, 22 - Math.floor(view.height));
    await screen(page);
    const actions = page.getByRole('group', { name: records.lineActions });
    // Up to the last value of the first line, which alone is in the view.
    const y = (await current(page).boundingBox())?.y ?? 0;
    for (let n = 0; n < 15; n++) {
      await page.keyboard.press('.');
      await expect(picked(page)).toHaveText([String(n)]);
      await isSeen(page);
      const box = await actions.boundingBox();
      if (!box) throw new Error('no actions');
      // They are a little higher than a line.
      expect(box.y + box.height).toBeLessThanOrEqual(view.y + view.height + 3);
      if (n < 13) expect((await current(page).boundingBox())?.y).toBeCloseTo(y, 0);
    }
  });

  test('without moving a record that stands at the edge', async ({ page, run }, testInfo) => {
    const lines = Array.from({ length: 60 }, (_, n) => `{"n":${n}}`);
    await open(page, run({ files: [linesOf(testInfo.outputPath('top.jsonl'), lines)] }));
    // Not the first record: nothing is above that one.
    await goTo(page, '20');
    await expect(current(page)).toHaveText('20{"n":19}');
    const flow = page.locator('#viewport .flow');
    const look = async () => {
      const texts = await screen(page); // when they have stopped moving
      return [await flow.getAttribute('style'), ...texts];
    };
    const stays = async () => {
      const before = await look();
      await page.keyboard.press('.');
      await isSeen(page);
      expect(await look()).toEqual(before);
    };
    await stays();
    // The key brings the next line just into the view, so it stands at the lower edge.
    const height = (await page.locator('#viewport').boundingBox())?.height ?? 0;
    for (let i = 0; i < Math.floor(height / 22); i++) await page.keyboard.press('ArrowDown');
    await stays();
  });

  test('in a row beside the view', async ({ page, run }, testInfo) => {
    const lines = Array.from({ length: 200 }, (_, n) => `{"n":${n},"text":"${'x'.repeat(400)}"}`);
    await open(page, run({ files: [linesOf(testInfo.outputPath('rows.jsonl'), lines)] }));
    // Below the view.
    await goTo(page, '100');
    await expect(current(page)).toContainText('{"n":99,');
    const height = (await page.locator('#viewport').boundingBox())?.height ?? 0;
    const onScreen = Math.floor(height / 22);
    for (let i = 1; i < onScreen; i++) await page.keyboard.press('ArrowDown');
    await expect(current(page)).toContainText(`{"n":${98 + onScreen},`);
    await screen(page);
    await wheel(page, -44);
    await screen(page);
    await page.keyboard.press('.');
    await expect(picked(page)).toHaveText([String(98 + onScreen)]);
    await isSeen(page);
    // Above it: the row has several lines, and the first has gone.
    await toggle(page, layout.wrap);
    await goTo(page, '50');
    await expect(current(page)).toContainText('{"n":49,');
    await screen(page);
    await wheel(page, 30);
    await screen(page);
    await page.keyboard.press('.');
    await expect(picked(page)).toHaveText(['49']);
    await isSeen(page);
  });

  test('after a click on it, and when the width changes', async ({ page, run }, testInfo) => {
    const wide = `{"first":1,"text":"${'x'.repeat(300)}","last":2}`;
    await open(page, run({ files: [linesOf(testInfo.outputPath('wide.jsonl'), [wide])] }));
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press(',');
    await isSeen(page);
    await picked(page).click();
    // The row is drawn anew.
    await toggle(page, 'Colours');
    await isSeen(page);
    for (const width of [700, 560, 1280]) {
      await page.setViewportSize({ width, height: 720 });
      await isSeen(page);
    }
  });

  test('by the key alone after a click', async ({ page, run }, testInfo) => {
    const text = `{"text":"${'x'.repeat(60)}","last":2}`;
    await open(page, run({ files: [linesOf(testInfo.outputPath('click.jsonl'), [text])] }));
    const code = record(page, '1').locator('.code');
    await code.locator('.n').click();
    await isSeen(page);
    // A click is not followed when the page gets narrow.
    await page.setViewportSize({ width: 560, height: 720 });
    await expect.poll(() => picked(page).evaluate(isPainted)).toBe(false);
    await screen(page);
    await expect(code).not.toHaveAttribute('style', /text-indent/);
    // It is the last value, and the key shows it.
    await page.keyboard.press('.');
    await expect(picked(page)).toHaveText(['2']);
    await isSeen(page);
  });

  test('with its name when it is wider than the line', async ({ page, run }, testInfo) => {
    // Wider than the line, and together below the 700 characters that a line has.
    const long = 'x'.repeat(120);
    const name = 'n'.repeat(110);
    const text = `{"first":"${long}","second":"${long}","${name}":"${long}","list":["${long}"]}`;
    await open(page, run({ files: [linesOf(testInfo.outputPath('names.jsonl'), [text])] }));
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('.');
    await page.keyboard.press('.');
    await isSeen(page);
    const names = record(page, '1').locator('.k');
    await expect(names.nth(1)).toHaveText('"second"');
    expect(await names.nth(1).evaluate(isPainted)).toBe(true);
    // The value goes on under the actions, which stay with their row.
    const actions = page.getByRole('group', { name: records.lineActions });
    const [box, row] = [await actions.boundingBox(), await current(page).boundingBox()];
    expect(Math.abs((box?.y ?? 0) - (row?.y ?? 1_000))).toBeLessThan(4);
    // A name that leaves no room for its value has to go.
    await page.keyboard.press('.');
    await isSeen(page);
    await page.keyboard.press('.');
    await expect(picked(page)).toHaveAttribute('data-path', '["list",0]');
    await isSeen(page);
  });
});

test('a star keeps the focus', async ({ page, run }) => {
  await openPage(page, await run({ files: [generate('events.jsonl', { records: 2_000 })] }));
  const oldest = 'level == "error"';
  for (const text of [oldest, 'level == "warn"', 'level == "info"']) {
    await filterBy(page, text);
    await matches(page);
  }
  await page.locator('#filter-history').focus();
  await page.keyboard.press('Enter');
  const history = page.getByRole('dialog', { name: 'Recent filters' });
  // With a star it goes to the top.
  const row = history.locator('.item-row').filter({ hasText: oldest });
  const star = row.locator('.star');
  await expect(history.locator('.item-row').last()).toContainText(oldest);
  await star.focus();
  for (const [isOn, place] of [
    [true, 0],
    [false, 2],
  ] as const) {
    await page.keyboard.press('Space');
    await expect(star).toHaveAttribute('aria-pressed', String(isOn));
    await expect(history.locator('.item-row').nth(place)).toContainText(oldest);
    await expect(star).toBeFocused();
  }
});

test('Shift Enter adds with and', async ({ page, run }) => {
  await openPage(page, await run({ files: [generate('events.jsonl', { records: 2_000 })] }));
  const input = query(page);
  const first = 'level == "error"';
  await filterBy(page, 'level == "info"'); // for the history
  await matches(page);
  /** From the same filter each time: the button is pressed, and then an entry of what it opens. */
  const add = async (opener: Locator, entry: Locator, text: string) => {
    await filterBy(page, first);
    await matches(page);
    await opener.focus();
    await page.keyboard.press('Enter');
    await entry.focus();
    await page.keyboard.press('Shift+Enter');
    await expect(input).toHaveValue(`${first} and ${text}`);
    await expect(page.locator('.popover')).toHaveCount(0);
    await expect(page.locator('#filter-summary')).not.toHaveText(/applying…|Enter to apply/);
  };

  await test.step('in the history', async () => {
    const entry = page.getByRole('dialog', { name: 'Recent filters' }).locator('button.item');
    const text = 'level == "info"';
    await add(page.locator('#filter-history'), entry.filter({ hasText: text }), text);
  });

  await test.step('in the cheat sheet', async () => {
    const entry = page.locator('.popover .cheat button.example');
    const text = 'status != 200';
    await add(page.locator('#filter-help'), entry.filter({ hasText: text }), text);
  });

  await test.step('in all suggestions', async () => {
    const entry = page.locator('.popover .all-suggestions button.example').first();
    await expect(page.locator('#chips .more')).toBeVisible();
    await page.locator('#chips .more').click();
    const text = (await entry.locator('code').textContent()) ?? '';
    await page.keyboard.press('Escape');
    await add(page.locator('#chips .more'), entry, text);
  });

  await test.step('in "Filter by this"', async () => {
    await filterBy(page, first);
    await matches(page);
    await page.locator('#viewport').focus();
    await screen(page); // the count can be there before the rows
    await page.keyboard.press('Home');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('.');
    await expect(picked(page)).toHaveCount(1);
    const entry = page.locator('.popover.conditions').getByRole('menuitem').first();
    await page.getByRole('button', { name: records.filterByThis }).click();
    const text = (await entry.textContent()) ?? '';
    await page.keyboard.press('Shift+Enter');
    await expect(input).toHaveValue(`${first} and ${text}`);
    await expect(page.locator('#viewport')).toBeFocused();
  });
});

test('the drawer keeps the focus on a switch', async ({ page, run }, testInfo) => {
  for (const name of ['first', 'second']) {
    const files = [linesOf(testInfo.outputPath(`${name}.jsonl`), [`{"name":"${name}"}`])];
    await (await run({ args: ['--session', name], files })).stop();
  }
  await openPage(page, await run({ args: ['--session', 'first'] }));
  const drawer = page.locator('#drawer');
  const list = page.getByRole('dialog', { name: 'Sessions' });
  await page.locator('#viewport').focus();
  await page.keyboard.press('i');
  // The file is small, so there is no field to type into.
  await expect(drawer.getByRole('button', { name: 'Close' })).toBeFocused();
  await page.keyboard.press('Shift+S');
  await expect(list.getByRole('option', { name: /^first/ })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(list.getByRole('option', { name: /^second/ })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(record(page, '1')).toContainText('"second"');
  await expect(list).toHaveCount(0);
  await expect(drawer).toBeHidden();
  await expect(page.locator('#viewport')).toBeFocused();
  // The keys of the records work at once.
  await page.keyboard.press('ArrowDown');
  await expect(current(page)).toContainText('"second"');
});
