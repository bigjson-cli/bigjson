// The program as a user starts it offers no editing: its page has none of it, and the keys of
// editing do nothing. `BIGJSON_EDITING=yes` switches it on.

import { readFileSync, writeFileSync } from 'node:fs';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as helpDialog from '../src/texts/help_dialog.ts';
import * as layout from '../src/texts/layout.ts';
import { expect, filterBy, openPage, record, rows, test } from './page.ts';

const LINES = '{"level":"error","n":1}\n{"level":"info","n":2}\n';

test('the row menu, the keys and the help have nothing of editing', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('two.jsonl');
  writeFileSync(path, LINES);
  // Empty, so that the one of a contributor's shell does not count.
  await openPage(page, await run({ files: [path], env: { BIGJSON_EDITING: '' } }));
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

  // An export to a path still works.
  await filterBy(page, 'level == "error"');
  await expect(page.locator('#bulk-menu')).toBeHidden();
  await page.getByRole('button', { name: layout.exportButton }).click();
  const box = page.getByRole('dialog', { name: exportTexts.title });
  const out = testInfo.outputPath('errors.jsonl');
  await box.getByRole('textbox', { name: exportTexts.writeTo }).fill(out);
  await box.getByRole('button', { name: exportTexts.doExport, exact: true }).click();
  await expect(box).toHaveCount(0);
  expect(readFileSync(out, 'utf8')).toBe('{"level":"error","n":1}\n');
});

test('the variable switches it on', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('two.jsonl');
  writeFileSync(path, LINES);
  await openPage(page, await run({ files: [path], env: { BIGJSON_EDITING: 'yes' } }));
  await record(page, '1').locator('[data-path=\'["n"]\']').dblclick();
  await expect(page.locator('.value-input')).toHaveValue('1');
});
