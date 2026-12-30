// Editing in the real page on the real program.

import { readFileSync, writeFileSync } from 'node:fs';
import * as helpDialog from '../src/texts/help_dialog.ts';
import { expect, filterBy, openPage, record, rows, test } from './page.ts';

const LINES = '{"level":"error","n":1}\n{"level":"info","n":2}\n';

test('read-only has nothing to edit with', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('two.jsonl');
  writeFileSync(path, LINES);
  await openPage(page, await run({ files: [path], args: ['--read-only'] }));
  const actions = page.getByRole('group', { name: 'Actions for this line' });
  await record(page, '1').locator('.num').click();
  await expect(actions.getByRole('button', { name: 'Copy value' })).toBeVisible();
  await expect(actions.getByRole('button', { name: 'Edit' })).toHaveCount(0);
  await actions.getByRole('button', { name: 'More' }).click();
  await expect(page.getByRole('menuitem').first()).toBeVisible();
  await expect(
    page.getByRole('menuitem', { name: /Edit|Rename|Insert|Duplicate|Delete|Restore/ }),
  ).toHaveCount(0);
  await page.keyboard.press('Escape');

  await record(page, '1').locator('[data-path=\'["n"]\']').dblclick();
  await page.locator('#viewport').focus();
  for (const key of ['ArrowDown', 'Enter', 'ControlOrMeta+s', 'ControlOrMeta+z', 'ControlOrMeta+Shift+z']) {
    await page.keyboard.press(key);
  }
  // The list of keys opens after them, so they have been seen.
  await page.keyboard.press('?');
  const help = page.getByRole('dialog', { name: helpDialog.title });
  await expect(help.getByText(helpDialog.openFiles, { exact: true })).toBeVisible();
  await expect(help.getByText(helpDialog.editValue, { exact: true })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.locator('.value-input, .k-editor')).toHaveCount(0);
  await expect(page.getByRole('group', { name: 'Pending changes' })).toHaveCount(0);
  await expect(rows(page).first()).toContainText('"error"');
  expect(readFileSync(path, 'utf8')).toBe(LINES);

  await filterBy(page, 'level == "error"');
  await expect(rows(page)).toHaveCount(1);
  await expect(page.locator('#bulk-menu')).toBeHidden();
});
