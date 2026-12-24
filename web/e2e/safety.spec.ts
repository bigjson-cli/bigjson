// A file is not to be trusted: whatever it holds is shown as text.
import { writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';
import { expect, filterBy, matches, openPage, query, record, rows, test } from './page.ts';
import { generate, type Program, type StartOptions } from './program.ts';

type Run = (options?: Omit<StartOptions, 'data'>) => Promise<Program>;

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
  await field.click();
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
  await page.locator('#toggle-wrap').click();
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
  await filterBy(page, condition);
  expect(await matches(page)).toBe(40);
  await expect(page.locator('#viewport mark').first()).toHaveText(/onerror/);
  // The strip.
  await expect(page.locator('#chips .chip').filter({ hasText: '<img' }).first()).toBeVisible();
  // The card of a field.
  await page.locator('#fields .field').filter({ hasText: 'level' }).first().click();
  await expect(page.locator('.field-card')).toContainText(IMAGE);
  await page.keyboard.press('Escape');
  // The history.
  await page.locator('#filter-history').click();
  await expect(page.getByRole('dialog', { name: 'Recent filters' })).toContainText(condition);
  await page.keyboard.press('Escape');
  // A refusal that quotes the text.
  await filterBy(page, `level == ${IMAGE}`);
  await expect(page.locator('#filter-error')).toBeVisible();

  const injected = await page.evaluate(() => ({
    mark: (window as unknown as { mark?: number }).mark ?? null,
    elements: document.querySelectorAll('body img, body script, body [onerror]').length,
  }));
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
  await filterBy(page, 'msg contains "a" or msg matches /.*.*.*.*x/');
  await matches(page);
  // The plain text is marked.
  await expect(page.locator('#viewport mark').first()).toBeVisible();
  await page.locator('#viewport').focus();
  await page.keyboard.press('/');
  // Before the key: a page that is held does not even take it.
  const pressed = Date.now();
  await page.keyboard.press('z');
  await expect(query(page)).toHaveValue(/z/);
  expect(Date.now() - pressed, 'milliseconds until the letter is in the input').toBeLessThan(2_000);
  // WebKit may give up such a pattern by itself, and then nothing tells.
  if (browserName !== 'webkit') {
    await expect(page.getByText('Matches of the pattern are not marked')).toBeVisible();
  }
});

test('marks what a pattern finds', async ({ page, run }, testInfo) => {
  await openLongText(page, run, testInfo.outputPath('long.jsonl'));
  await filterBy(page, 'msg matches /a+/');
  await matches(page);
  await expect(page.locator('#viewport mark').first()).toBeVisible();
  await expect(page.getByText('Matches of the pattern are not marked')).toBeHidden();
});
