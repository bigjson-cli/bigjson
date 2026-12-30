// The popup of the filter with the real program (design of the filter popup, section 13): the
// filter of the design built by keyboard, every line of the help, and names from a file that hold
// markup.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { SYNTAX } from '../src/filterhelp.ts';
import * as popupTexts from '../src/texts/filter_popup.ts';
import * as layout from '../src/texts/layout.ts';
import {
  applied,
  applyFilter,
  expect,
  matches,
  numbers,
  openPage,
  record,
  rows,
  screen,
  search,
  test,
} from './page.ts';
import { runExport } from './program.ts';

const popup = (page: Page): Locator => page.locator('.filter-popup');
const entries = (page: Page): Locator => page.locator('.ft-list').getByRole('option');

/** Section 4 of the design, letter by letter. */
const DESIGN = `level == "error"
and latency_ms > timeout_ms
and (
  service == "api"
  or path startswith "/v1/orders"
)`;

test('builds the filter of the design by keyboard', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('requests.jsonl');
  const of = <T>(all: readonly T[], n: number) => all[n % all.length] as T;
  const lines = Array.from({ length: 5_000 }, (_, n) =>
    JSON.stringify({
      ...{ level: of(['error', 'info', 'warn'], n), latency_ms: (n * 7) % 100, timeout_ms: (n * 3) % 80 },
      ...{
        service: of(['api', 'web', 'auth', 'mail'], n),
        path: `${of(['/v1/orders', '/v1/users'], n >> 2)}/${n}`,
      },
    }),
  );
  writeFileSync(path, `${lines.join('\n')}\n`);
  await openPage(page, await run({ files: [path] }));
  await page.evaluate(() => {
    const counted = Object.assign(window, { pointed: 0 });
    window.addEventListener('pointerdown', () => counted.pointed++, true);
  });
  const press = async (...keys: string[]) => {
    for (const key of keys) await page.keyboard.press(key);
  };
  const has = (it: Locator) => it.evaluateAll((all) => all.includes(document.activeElement as HTMLElement));
  const tabTo = async (it: Locator, key = 'Tab') => {
    for (let stop = 0; stop < 40; stop++) {
      if (await has(it)) return;
      await press(key);
    }
    throw new Error(`${key} does not lead to ${it}`);
  };
  const box = (part: string, row: number) =>
    popup(page).locator('.ft-row').nth(row).locator(`[data-part="${part}"]`);
  const choose = async (label: string) => {
    const wanted = entries(page).filter({ has: page.getByText(label, { exact: true }) });
    await expect(wanted).toHaveCount(1);
    for (let step = 0; step < 40; step++) {
      if ((await wanted.getAttribute('aria-selected')) === 'true') return press('Enter');
      await press('ArrowDown');
    }
    throw new Error(`↓ does not lead to ${label}`);
  };
  /** Writes the row that has the focus in its field. */
  const fill = async (row: number, field: string, comparison: string, value: string, isField = false) => {
    await expect(box('field', row)).toBeFocused();
    await page.keyboard.type(field);
    if (comparison !== '==') {
      await tabTo(box('op', row));
      await press('ArrowDown');
      await choose(comparison);
      await expect(box('op', row)).toHaveText(comparison);
    }
    if (isField) {
      await tabTo(popup(page).locator('.ft-row').nth(row).locator('.ft-switch'));
      await press('Enter');
    } else await tabTo(box('value', row));
    await expect(box('value', row)).toBeFocused();
    await page.keyboard.type(value);
  };
  const add = async (name: string, level = 0) => {
    await tabTo(popup(page).locator('.ft-add').nth(level).getByRole('button', { name, exact: true }));
    await press('Enter');
  };

  await page.locator('#viewport').focus();
  await press('f');
  await expect(popup(page).getByRole('tab', { name: popupTexts.tree })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await fill(0, 'level', '==', 'error');
  await add(popupTexts.addFilter);
  await fill(1, 'latency_ms', '>', 'timeout_ms', true);
  await add(popupTexts.addLevel);
  await fill(2, 'service', '==', 'api');
  await tabTo(box('field', 3));
  await fill(3, 'path', 'startswith', '/v1/orders');
  await expect(popup(page).locator('.popup-state')).toHaveText(popupTexts.notAppliedYet);

  // Code reads as it is printed in the design, and the way back changes nothing.
  await tabTo(popup(page).getByRole('tab', { name: popupTexts.tree }), 'Shift+Tab');
  await press('ArrowLeft');
  const code = popup(page).getByRole('textbox', { name: popupTexts.asCode });
  await expect(code).toHaveValue(DESIGN);
  await press('ArrowRight');
  await expect(popup(page).locator('.ft-row')).toHaveCount(4);
  await press('ArrowLeft');
  await expect(code).toHaveValue(DESIGN);
  await tabTo(code);
  await press('ControlOrMeta+Enter');

  const { code: ended, out } = await runExport(testInfo.outputPath('export'), [path, '--filter', DESIGN]);
  expect(ended).toBe(0);
  const expected = out.toString().split('\n').filter(Boolean);
  expect(expected.length).toBeGreaterThan(50);
  expect(await matches(page)).toBe(expected.length);
  await expect(page.locator('#filter-button')).toBeFocused();
  await expect(applied(page)).toHaveText(
    'level == "error" and latency_ms > timeout_ms and (service == "api" or path startswith "/v1/orders")',
  );
  await screen(page);
  const listed = expected.map((line) => (lines.indexOf(line) + 1).toLocaleString('en-US'));
  const shown = await numbers(page);
  expect(shown).toEqual(listed.slice(0, shown.length));
  expect(await page.evaluate(() => (window as unknown as { pointed: number }).pointed)).toBe(0);
});

test('the help is right in the program', async ({ page, run }, testInfo) => {
  test.setTimeout(240_000);
  const lines = SYNTAX.flatMap((group) => group.lines);
  expect(lines).toHaveLength(45);
  expect(lines.flatMap(({ yes, no }) => [...yes, ...no])).toHaveLength(93);
  // Each line of the help has a file with its records: first those that match.
  const folder = testInfo.outputPath('help');
  mkdirSync(folder, { recursive: true });
  const files = lines.map(({ yes, no }, at) => {
    const path = join(folder, `help-${String(at + 1).padStart(2, '0')}.jsonl`);
    const all = [...yes, ...no];
    writeFileSync(path, `${(all.length > 0 ? all : ['{}']).join('\n')}\n`);
    return path;
  });
  await page.goto((await run({ files })).url);
  await expect(page.locator('#files .file')).toHaveCount(45);

  for (const [at, { op, usage, yes, no }] of lines.entries()) {
    await test.step(`${op}: ${usage}`, async () => {
      const name = `help-${String(at + 1).padStart(2, '0')}.jsonl`;
      await page.locator('#files .file .open').filter({ hasText: name }).click();
      await expect(page.locator('#file-name')).toHaveText(name);
      // A click on the line puts its filter into the empty draft.
      if (await applied(page).isVisible()) await page.locator('#filter-remove').click();
      await expect(rows(page).locator('.num')).toHaveCount(yes.length + no.length || 1);
      await page.locator('#filter-button').click();
      await popup(page).getByRole('tab', { name: popupTexts.syntax }).click();
      await popup(page).locator('.lists .oper').nth(at).click();
      await expect(popup(page).locator('.popup-state')).toHaveText(popupTexts.notAppliedYet);
      await popup(page).getByRole('button', { name: popupTexts.apply }).click();
      expect(await matches(page)).toBe(yes.length);
      await expect(applied(page)).toHaveText(usage);
      // The count can be there before the rows of the new view.
      await expect.poll(() => numbers(page)).toEqual(yes.map((_, n) => String(n + 1)));
    });
  }
});

const IMAGE = '<img src=x onerror="window.mark=1">';
const SCRIPT = '<script>window.mark=2</script>';

test('is safe with names from a file', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('markup.jsonl');
  const line = (n: number) =>
    JSON.stringify({
      n,
      pad: 'x'.repeat(400),
      [IMAGE]: n % 4 ? SCRIPT : IMAGE,
      [SCRIPT]: [IMAGE],
      other: SCRIPT,
    });
  writeFileSync(path, `${Array.from({ length: 40 }, (_, n) => line(n)).join('\n')}\n`);
  await openPage(page, await run({ files: [path] }));
  // What is on the page for a moment only counts too.
  await page.evaluate(() => {
    const made: string[] = [];
    Object.assign(window, { made });
    new MutationObserver((changes) => {
      for (const node of changes.flatMap(({ addedNodes }) => [...addedNodes])) {
        if (!(node instanceof Element)) continue;
        for (const one of [node, ...node.querySelectorAll('*')]) {
          if (one.matches('img, script, [onerror]')) made.push(one.outerHTML);
        }
      }
    }).observe(document, { childList: true, subtree: true });
  });

  // The search finds it, and says at the right of a row that is cut where it stands.
  await search(page, '<IMG SRC=X');
  expect(await matches(page)).toBe(40);
  await expect(record(page, '1').locator('.found-at')).toContainText('<img src=x');
  await page.locator('#search-clear').click();

  // A click on a field makes a row of it. Then the lists of its boxes.
  await page.locator('#fields .field').filter({ hasText: '<img src=x' }).first().click();
  const boxes = popup(page).locator('.ft-row').first();
  const value = boxes.locator('[data-part="value"]');
  await expect(value).toBeFocused();
  await expect(boxes.locator('[data-part="field"]')).toHaveValue(/onerror/);
  await page.keyboard.press('ArrowDown');
  await expect(entries(page).filter({ hasText: SCRIPT }).first()).toBeVisible();
  await expect(entries(page).filter({ hasText: IMAGE }).first()).toBeVisible();
  await entries(page).filter({ hasText: SCRIPT }).first().click();
  await expect(value).toHaveValue(new RegExp(SCRIPT.replaceAll(/[.*+?^${}()|[\]\\/]/g, '\\$&')));
  await boxes.locator('[data-part="field"]').click();
  await expect(entries(page).filter({ hasText: '<img src=x' }).first()).toBeVisible();
  await page.keyboard.press('Escape');
  await popup(page).getByRole('button', { name: popupTexts.apply }).click();
  expect(await matches(page)).toBe(30);
  await expect(applied(page)).toContainText('<script>');

  // The same as code, with its completion, and what is wrong with a name.
  await page.locator('#filter-button').click();
  await popup(page).getByRole('tab', { name: popupTexts.code }).click();
  const code = popup(page).getByRole('textbox', { name: popupTexts.asCode });
  await expect(popup(page).locator('.code-copy')).toContainText(SCRIPT);
  await code.fill('other == ');
  await code.press('Control+Space');
  const completions = page.getByRole('listbox', { name: layout.completions });
  await expect(completions).toContainText(SCRIPT);
  await page.keyboard.press('Escape');
  await popup(page).getByRole('button', { name: popupTexts.clear, exact: true }).click();
  await popup(page).getByRole('tab', { name: popupTexts.tree }).click();
  await boxes.locator('[data-part="field"]').fill(IMAGE);
  await page.keyboard.press('Tab');
  await popup(page).locator('.ft-row').first().locator('[data-part="value"]').fill('1');
  await expect(popup(page).locator('.popup-state.error')).toBeVisible();
  await page.keyboard.press('Escape');
  await applyFilter(page, '');

  const injected = await page.evaluate(() => ({
    mark: (window as unknown as { mark?: number }).mark ?? null,
    made: (window as unknown as { made: string[] }).made,
  }));
  // The fixture of `page.ts` looks for violations of the policy.
  expect(injected).toEqual({ mark: null, made: [] });
});

for (const [width, height] of [
  ...[
    [1280, 720],
    [720, 720],
    [700, 1_000],
    [390, 844],
  ],
] as [number, number][]) {
  test(`keeps its size with each list, ${width} by ${height}px`, async ({ page, run }, testInfo) => {
    const path = testInfo.outputPath('few.jsonl');
    writeFileSync(path, '{"a":1}\n{"a":2}\n');
    await page.setViewportSize({ width, height });
    await openPage(page, await run({ files: [path] }));
    await page.locator('#filter-button').click();
    const sizes = [];
    for (const name of [popupTexts.suggested, popupTexts.recent, popupTexts.syntax, popupTexts.suggested]) {
      await popup(page).getByRole('tab', { name, exact: true }).click();
      sizes.push(await popup(page).boundingBox());
    }
    const [first] = sizes;
    expect(first?.height).toBeGreaterThan(200);
    expect(sizes).toEqual(sizes.map(() => first));
  });
}
