// A file is not to be trusted: whatever it holds is shown as text.
import { writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { expect, openPage, record, rows, test } from './page.ts';
import { generate } from './program.ts';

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
