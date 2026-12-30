// A file is not to be trusted: whatever it holds is shown as text.

import { rmSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as filterPopup from '../src/texts/filter_popup.ts';
import * as queries from '../src/texts/queries.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  applied,
  applyFilter,
  dialog,
  expect,
  matches,
  openExport,
  openPage,
  pickSession,
  record,
  rows,
  sessionButton,
  test,
} from './page.ts';
import { generate, type Program, type StartOptions } from './program.ts';

type Run = (options?: Partial<StartOptions>) => Promise<Program>;

const SCRIPT = '<script>window.mark=1</script>';
const IMAGE = '<img src=x onerror=window.mark=2>';
// Windows allows none of `<>"` in a name.
const NAME = process.platform === 'win32' ? 'plain.jsonl' : '<img src=x onerror=window.mark=3>.jsonl';

test('shows HTML as text', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath(NAME);
  const nested = { [SCRIPT]: IMAGE, list: [IMAGE, SCRIPT] };
  writeFileSync(path, `${JSON.stringify(nested)}\n{"${IMAGE}": ${SCRIPT}\n`);
  await openPage(page, await run({ files: [path] }));

  await expect(record(page, '1')).toContainText(SCRIPT);
  await expect(record(page, '2')).toContainText(IMAGE); // the broken line
  await expect(page.locator('#file-name')).toHaveText(NAME);
  // Unfolded.
  await record(page, '1').locator('.gut .fold').click();
  await expect(rows(page).filter({ hasText: IMAGE }).first()).toBeVisible();
  // The field list, and the card of a field.
  const field = page.locator('#fields .field').filter({ hasText: 'script' }).first();
  await field.focus();
  await expect(page.locator('.field-card')).toContainText(IMAGE);
  await page.keyboard.press('Escape');
  // The menu of a row, which shows the path of its value.
  await rows(page).filter({ hasText: SCRIPT }).first().click();
  await page.getByRole('button', { name: 'More' }).last().click();
  await expect(page.locator('.menu')).toBeVisible();

  const injected = await page.evaluate(() => ({
    mark: (window as unknown as { mark?: number }).mark ?? null,
    elements: document.querySelectorAll('body img, body script, body [onerror]').length,
  }));
  expect(injected).toEqual({ mark: null, elements: 0 });
});

test('the policy holds', async ({ page, run, said }) => {
  const path = generate('orders.json', { dataset: 'orders', records: 2_000 });
  const program = await run({ files: [path], cwd: dirname(path) });
  const response = await page.goto(program.url);
  expect(response?.headers()['content-security-policy']).toContain("default-src 'none'");
  await expect(record(page, '1')).toBeVisible();
  await page.keyboard.press('?');
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+o');
  await expect(page.locator('.browser-list').getByRole('option').first()).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press('g');
  await page.keyboard.press('Escape');
  await page.locator('#view-menu').click();
  await page.getByRole('menuitemcheckbox', { name: viewBar.wrapLines }).click();
  await page.keyboard.press('Escape');
  await page.locator('#toggle-theme').click();
  await expect(record(page, '1')).toBeVisible();
  // The fixture of `page.ts` checks the events of the policy, in every test.
  expect(said.filter((line) => /Content.Security.Policy/i.test(line))).toEqual([]);
});

test('the texts of a filter are text', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('html.jsonl');
  const lines = Array.from({ length: 40 }, (_, at) =>
    JSON.stringify({ [SCRIPT]: at % 4 === 0 ? SCRIPT : IMAGE, level: IMAGE }),
  );
  writeFileSync(path, `${lines.join('\n')}\n`);
  await openPage(page, await run({ files: [path] }));
  const condition = `level contains ${JSON.stringify(IMAGE)}`;
  await applyFilter(page, condition);
  expect(await matches(page)).toBe(40);
  await expect(page.locator('#viewport mark').first()).toHaveText(/onerror/);
  await expect(applied(page)).toHaveText(condition);
  // The card of a field.
  await page.locator('#fields .field').filter({ hasText: 'level' }).first().focus();
  await expect(page.locator('.field-card')).toContainText(IMAGE);
  await page.keyboard.press('Escape');
  // What the popup suggests, the history, and the filter as rows.
  await page.locator('#filter-button').click();
  const lists = page.locator('.filter-popup .lists .list');
  await expect(lists).toContainText('<img');
  await page.getByRole('tab', { name: filterPopup.recent }).click();
  await expect(lists).toContainText(condition);
  await page.getByRole('tab', { name: filterPopup.tree }).click();
  await expect(page.locator('.filter-popup .popup-edit input').first()).toBeVisible();
  await page.keyboard.press('Escape');
  // A refusal that quotes the text.
  await applyFilter(page, `level == ${IMAGE}`);
  await expect(page.locator('.popup-state.error')).toBeVisible();

  const injected = await page.evaluate(() => ({
    mark: (window as unknown as { mark?: number }).mark ?? null,
    elements: document.querySelectorAll('body img, body script, body [onerror]').length,
  }));
  expect(injected).toEqual({ mark: null, elements: 0 });
});

test('names from a session are text', async ({ page, run, said }, testInfo) => {
  const path = testInfo.outputPath(NAME);
  // Large enough for indexes on fields: with spaces after the values.
  const line = `${JSON.stringify({ [IMAGE]: IMAGE, level: 'info' })}${' '.repeat(1_000_000)}\n`;
  writeFileSync(path, line.repeat(270));
  try {
    const first = await run({ args: ['--session', IMAGE], files: [path] });
    await openPage(page, first);
    await expect(sessionButton(page)).toContainText(IMAGE);
    await expect(page.locator('#files .file .info')).toContainText('270 records');
    await page.locator('#viewport').focus();
    await page.keyboard.press('i');
    const drawer = page.locator('#drawer');
    // The name as a path, as the drawer offers it.
    const offered = drawer.locator('#idx-names option[value*="onerror"]');
    await expect(offered).toHaveCount(1);
    await page.keyboard.type((await offered.getAttribute('value')) ?? '');
    await page.keyboard.press('Enter');
    await expect(drawer.locator('.idx-row')).toContainText('onerror');
    await expect(drawer.locator('.idx-state').last()).toHaveText(/^ready/);
    await page.keyboard.press('Escape');
    await sessionButton(page).click();
    await expect(page.getByRole('menuitem', { name: 'Rename…' })).toBeVisible();
    await page.keyboard.press('Escape');
    await pickSession(page, 'Storage…');
    await expect(dialog(page, 'Storage')).toContainText(IMAGE);
    await page.keyboard.press('Escape');
    await pickSession(page, 'Leave the session');
    // The empty screen, the list, the question and the toast name it.
    await expect(page.locator('#go-on')).toContainText(IMAGE);
    await expect(page.locator('.toast').filter({ hasText: IMAGE })).toBeVisible();
    await page.keyboard.press('Shift+S');
    const list = dialog(page, 'Sessions');
    await expect(list.getByRole('option')).toContainText(IMAGE);
    await expect(list.getByRole('option')).toContainText(NAME);
    await list.getByRole('button', { name: 'More' }).click();
    await page.getByRole('menuitem', { name: 'Delete…' }).click();
    await expect(dialog(page, /^Delete /)).toContainText(IMAGE);
    await first.stop();
  } finally {
    rmSync(path, { force: true });
  }
  // A file that is not there.
  await page.goto((await run({ args: ['--session', IMAGE] })).url);
  await expect(page.locator('#files .file.missing')).toContainText(NAME);
  await expect(page.locator('#files .file.missing')).toContainText('Not found');

  const injected = await page.evaluate(() => ({
    mark: (window as unknown as { mark?: number }).mark ?? null,
    elements: document.querySelectorAll('body img, body script, body [onerror]').length,
  }));
  expect(injected).toEqual({ mark: null, elements: 0 });
  expect(said.filter((line) => /Content.Security.Policy/i.test(line))).toEqual([]);
});

test('names in a preview are text', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('html.jsonl');
  const line = JSON.stringify({ [IMAGE]: SCRIPT, plain: IMAGE, [SCRIPT]: [IMAGE] });
  writeFileSync(path, `${line}\n`.repeat(3));
  await openPage(page, await run({ files: [path] }));
  await openExport(page);
  const box = dialog(page, 'Export records');
  const preview = box.getByRole('region', { name: 'Preview' });
  // The records as they are, and a table whose columns are the names of the file.
  await expect(preview).toContainText(line);
  await box.getByRole('combobox', { name: exportTexts.formatLabel }).selectOption('tsv');
  await expect(preview).toContainText(`${IMAGE}\tplain\t${SCRIPT}\n${SCRIPT}\t${IMAGE}\t`);
  // In the query: its coloured copy, the completion list, an error, and the history.
  await box.getByRole('button', { name: queries.startFromFields }).click();
  const field = box.getByRole('combobox', { name: 'Query' });
  await expect(field).toHaveValue(/onerror/);
  await expect(box.locator('.query-copy')).toContainText(IMAGE);
  const query = `$.map(r => ({${JSON.stringify(SCRIPT)}: r[${JSON.stringify(IMAGE)}]}))`;
  await field.fill(query);
  await expect(preview).toContainText(`${SCRIPT}\n${SCRIPT}\n`);
  await field.fill('$.map(r => r["');
  await field.press('Control+Space');
  await expect(box.getByRole('listbox').getByRole('option').filter({ hasText: IMAGE })).toHaveCount(1);
  await field.press('Escape');
  await field.fill(`$.map(r => is(r, ${JSON.stringify(IMAGE)}))`);
  await expect(box.locator('.query-error')).toContainText(IMAGE);
  await field.fill(query);
  await expect(box.getByRole('button', { name: 'Export', exact: true })).toBeEnabled();
  await box.getByRole('textbox', { name: 'Write to' }).fill(testInfo.outputPath('out.tsv'));
  await box.getByRole('button', { name: 'Export', exact: true }).click();
  await expect(page.getByText(/^Exported 3 records/)).toBeVisible();
  await openExport(page);
  await box.getByRole('button', { name: 'Recent queries' }).click();
  await expect(box.getByRole('dialog', { name: 'Recent queries' })).toContainText(IMAGE);

  const injected = await page.evaluate(() => ({
    mark: (window as unknown as { mark?: number }).mark ?? null,
    elements: document.querySelectorAll('body img, body script, body [onerror]').length,
  }));
  // The fixture of `page.ts` looks for violations of the policy.
  expect(injected).toEqual({ mark: null, elements: 0 });
});

/** One record with a long text, open, so that its whole text is on the screen. */
async function openLongText(page: Page, run: Run, path: string): Promise<void> {
  writeFileSync(path, `${JSON.stringify({ msg: 'a'.repeat(4_000) })}\n`);
  await openPage(page, await run({ files: [path] }));
  await record(page, '1').locator('.gut .fold').click();
  await expect(rows(page).filter({ hasText: /^\s*"msg": "a{100}/ })).toBeVisible();
}

test('a hostile pattern does not hold the page', async ({ page, run, browserName }, testInfo) => {
  await openLongText(page, run, testInfo.outputPath('long.jsonl'));
  await applyFilter(page, 'msg contains "a" or msg matches /.*.*.*.*x/');
  await matches(page);
  // The plain text is marked.
  await expect(page.locator('#viewport mark').first()).toBeVisible();
  await page.locator('#viewport').focus();
  await page.keyboard.press('/');
  // Before the key: a page that is held does not even take it.
  const pressed = Date.now();
  await page.keyboard.press('z');
  await expect(page.locator('#search')).toHaveValue('z');
  expect(Date.now() - pressed, 'milliseconds until the letter is in the input').toBeLessThan(2_000);
  // WebKit may give up such a pattern by itself, and then nothing tells.
  if (browserName !== 'webkit') {
    await expect(page.getByText('Some matches are not marked')).toBeVisible();
  }
});

test('marks what a pattern finds', async ({ page, run }, testInfo) => {
  await openLongText(page, run, testInfo.outputPath('long.jsonl'));
  await applyFilter(page, 'msg matches /a+/');
  await matches(page);
  await expect(page.locator('#viewport mark').first()).toBeVisible();
  await expect(page.getByText('Some matches are not marked')).toBeHidden();
});
