// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// Exports with a query (design spec, section 11a), in the page of the real program: the field for
// the query, its preview, tables, and the history of queries.

import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import type { Locator, Page, TestInfo } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as layout from '../src/texts/layout.ts';
import * as queries from '../src/texts/queries.ts';
import {
  expect,
  filterBy,
  matches,
  openPage,
  saveAs,
  savedSessions,
  sessionButton,
  test,
  zoomIntoOrders,
} from './page.ts';
import { dropFromMemory, generate, type Program, type StartOptions } from './program.ts';

type Run = (options?: Partial<StartOptions>) => Promise<Program>;

const twoThousand = () => generate('events.jsonl', { records: 2_000 });
const large = () => generate('events.jsonl', { size: '2GiB' });

const START = queries.startFromFields;

const dialog = (page: Page): Locator =>
  page.getByRole('dialog', { name: new RegExp(`^(${exportTexts.title}|${exportTexts.titleMatching})$`) });
const field = (page: Page): Locator => dialog(page).getByRole('combobox', { name: 'Query' });
const error = (page: Page): Locator => dialog(page).locator('.query-error');
const preview = (page: Page): Locator => dialog(page).getByRole('region', { name: exportTexts.preview });
const below = (page: Page): Locator => dialog(page).locator('.preview-status');
const format = (page: Page): Locator => dialog(page).getByRole('combobox', { name: exportTexts.formatLabel });
const button = (page: Page, name: string): Locator => dialog(page).getByRole('button', { name, exact: true });
const completions = (page: Page): Locator => dialog(page).getByRole('listbox').getByRole('option');
const told = (page: Page): Locator =>
  page.getByText(new RegExp(`^${exportTexts.exported(0).split('0')[0]}\\d`));

async function openExport(page: Page): Promise<void> {
  await page.getByRole('button', { name: layout.exportButton }).click();
  await expect(dialog(page)).toBeVisible();
}

const writeTo = (page: Page, path: string): Promise<void> =>
  dialog(page).getByRole('textbox', { name: exportTexts.writeTo }).fill(path);

/** Waits until the server has said of this very text what its last word is. */
async function coloured(page: Page, lastWord: string): Promise<void> {
  await expect(dialog(page).locator('.query-copy [class^="t-"]').last()).toHaveText(lastWord);
}

const linesOf = (path: string): string[] => readFileSync(path, 'utf8').split('\n').slice(0, -1);
const eventsOf = (path: string) =>
  linesOf(path).flatMap((line) => {
    try {
      return [JSON.parse(line) as { ts: string; level: string; user: { id: string }; msg: string }];
    } catch {
      return [];
    }
  });

test('writes a query with completion', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await openExport(page);
  await expect(dialog(page)).toContainText(filterBar.allRecords);
  // Without a query the records are as they are.
  await expect(preview(page)).toContainText('"service":');
  await field(page).focus();
  await page.keyboard.type('$.map(r => ({id: r.use');
  await coloured(page, 'use');
  await expect(completions(page).first()).toContainText('user');
  await page.keyboard.press('Tab');
  await expect(field(page)).toHaveValue('$.map(r => ({id: r.user');
  await page.keyboard.type('.i');
  await coloured(page, 'i');
  await expect(completions(page).first()).toContainText('id');
  await page.keyboard.press('Enter');
  await expect(field(page)).toHaveValue('$.map(r => ({id: r.user.id');
  await page.keyboard.type('}))');
  const events = eventsOf(twoThousand());
  const outputs = events.map(({ user }) => JSON.stringify({ id: user.id }));
  await expect(preview(page)).toHaveText(`${outputs.slice(0, 20).join('\n')}\n`);
  await expect(below(page)).toContainText(/^The first 20 outputs of 2\d records/);
  const path = testInfo.outputPath('ids.jsonl');
  await writeTo(page, path);
  await page.keyboard.press('ControlOrMeta+Enter');
  const broken = 2_000 - events.length;
  await expect(told(page)).toContainText(
    exportTexts.exported(events.length) + exportTexts.exportedTo(path) + exportTexts.exportedBroken(broken),
  );
  expect(linesOf(path)).toEqual(outputs);
});

test('exports a table for a spreadsheet', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await filterBy(page, 'level == "error"');
  const found = await matches(page);
  await openExport(page);
  await button(page, START).click();
  await expect(field(page)).toHaveValue(/^\$\.map\(r => \(\{\n {2}ts: r\.ts,/);
  await expect(field(page)).toBeFocused();
  // The text can be taken back, whatever line breaks the browser puts into a field.
  const written = await field(page).inputValue();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(field(page)).toHaveValue('');
  await button(page, START).click();
  await expect(field(page)).toHaveValue(written);

  await format(page).selectOption('csv');
  await expect(dialog(page).getByRole('textbox', { name: exportTexts.writeTo })).toHaveValue(
    /events\.filtered\.csv$/,
  );
  await expect(preview(page)).toContainText(/^ts,level,service,/);
  await dialog(page).getByRole('checkbox', { name: exportTexts.forExcel }).check();
  const path = testInfo.outputPath('errors.csv');
  await writeTo(page, path);
  await button(page, exportTexts.doExport).click();
  await expect(told(page)).toContainText(exportTexts.exported(found) + exportTexts.exportedTo(path));
  const bytes = readFileSync(path);
  expect([...bytes.subarray(0, 3)]).toEqual([0xef, 0xbb, 0xbf]);
  const rows = bytes.subarray(3).toString().split('\r\n');
  const names = [...written.matchAll(/^ {2}(\w+):/gm)].map(([, name]) => name);
  expect(names.length).toBeGreaterThan(10);
  expect(rows[0]).toBe(names.join(','));
  expect(rows).toHaveLength(found + 2);
  expect(rows[1]).toMatch(/^2026-12-\d\dT[^,]*,error,/);
});

test('shows where a query is wrong', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await openExport(page);
  const query = (name: string) => `$.map(r => ({\n  level: ${name}.level\n}))`;
  await field(page).fill(query('r'));
  await expect(preview(page)).toContainText('{"level":"info"}');
  await expect(button(page, exportTexts.doExport)).toBeEnabled();
  await field(page).fill(query('x'));
  await expect(error(page)).toHaveText('Unknown name "x". (line 2, column 10)');
  await expect(dialog(page).locator('.query-copy .wrong')).toHaveText('x');
  await expect(button(page, exportTexts.doExport)).toBeDisabled();
  await expect(button(page, common.download)).toBeDisabled();
  // The last good preview stays, dimmed.
  await expect(preview(page)).toHaveClass(/stale/);
  await expect(preview(page)).toContainText('{"level":"info"}');
  await field(page).fill(query('r'));
  await expect(error(page)).toBeHidden();
  await expect(button(page, exportTexts.doExport)).toBeEnabled();
  // A table needs columns.
  await field(page).fill('$.map(r => r.level)');
  await format(page).selectOption('tsv');
  await expect(error(page)).toHaveText(
    'A table needs a query that ends in {…} with fixed names. (line 1, column 3)',
  );
  await expect(button(page, exportTexts.doExport)).toBeDisabled();
});

test('keeps queries in a session', async ({ page, run }, testInfo) => {
  const query = '$.filter(level == "error")\n .map(r => ({time: r.ts}))';
  const files = [twoThousand()];
  const first = await run({ files });
  await openPage(page, first);
  await saveAs(page, 'work');
  await openExport(page);
  await field(page).fill(query);
  await writeTo(page, testInfo.outputPath('times.jsonl'));
  await button(page, exportTexts.doExport).click();
  await expect(told(page)).toBeVisible();
  // Written, before the program ends.
  await expect
    .poll(() => JSON.stringify(savedSessions(first).get('work')?.view.places ?? []))
    .toContain('$.filter(level');
  await first.stop();

  const second = await run({ args: ['--session', 'work'] });
  await openPage(page, second);
  await expect(sessionButton(page)).toContainText('work');
  await openExport(page);
  await expect(field(page)).toHaveValue(query);
  await field(page).fill('');
  await button(page, exportTexts.recentQueries).click();
  const recent = dialog(page).getByRole('dialog', { name: exportTexts.recentQueries });
  await recent.getByRole('button', { name: /^\$\.filter/ }).click();
  await expect(field(page)).toHaveValue(query);
  await expect(preview(page)).toContainText('{"time":"2026-');
});

test('stops an export with a query', async ({ page, run }, testInfo) => {
  test.setTimeout(600_000);
  const input = large();
  await openPage(page, await run({ files: [input] }));
  await openExport(page);
  // Each record is work, so that this takes long on any machine.
  await field(page).fill(
    '$.map(r => ({...r, n: " ".padStart(3000).split("").reduce((n, x) => n + r.latency_ms, 0)}))',
  );
  await expect(preview(page)).toContainText('"n":');
  const path = testInfo.outputPath('stopped.jsonl');
  await writeTo(page, path);
  if (process.platform === 'linux') dropFromMemory(input);
  await button(page, exportTexts.doExport).click();
  await expect(dialog(page)).toContainText(exportTexts.exporting);
  // It has begun to write.
  const inFolder = () => readdirSync(testInfo.outputPath('.')).filter((name) => name.includes('stopped'));
  await expect.poll(inFolder).toHaveLength(1);
  await button(page, common.cancel).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect.poll(inFolder).toEqual([]);
  expect(existsSync(path)).toBe(false);
  await expect(told(page)).toHaveCount(0);
});

test('is used by keyboard alone', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const press = (key: string) => page.keyboard.press(key);
  await page.getByRole('button', { name: layout.exportButton }).focus();
  await press('Enter');
  await expect(dialog(page).getByRole('textbox', { name: exportTexts.writeTo })).toBeFocused();
  await format(page).focus();
  // The first letter chooses in a list of any browser and system.
  await page.keyboard.type('CSV');
  await expect(format(page)).toHaveValue('csv');
  await dialog(page).getByRole('combobox', { name: 'Values that are not there' }).focus();
  await page.keyboard.type('Write this');
  const value = dialog(page).getByRole('textbox', { name: exportTexts.valueToWrite });
  await value.focus();
  await page.keyboard.type('"-"');
  await expect(button(page, exportTexts.doExport)).toBeEnabled();

  // From the top each control is reached, in the order of the dialog, and nothing holds the focus.
  await dialog(page).getByRole('button', { name: 'Close' }).focus();
  const order = [
    button(page, START),
    button(page, exportTexts.recentQueries),
    field(page),
    format(page),
    dialog(page).getByRole('combobox', { name: 'Values that are not there' }),
    value,
    dialog(page).getByRole('checkbox', { name: exportTexts.asTheyAre }),
    dialog(page).getByRole('checkbox', { name: exportTexts.forExcel }),
    preview(page),
    dialog(page).getByRole('textbox', { name: exportTexts.writeTo }),
    button(page, common.cancel),
    button(page, common.download),
    button(page, exportTexts.doExport),
  ];
  // Safari leaves buttons out unless the user asks for them, with this key.
  const next = testInfo.project.name === 'webkit' ? 'Alt+Tab' : 'Tab';
  for (const control of order) {
    await press(next);
    await expect(control).toBeFocused();
  }

  await button(page, START).focus();
  await press('Enter');
  await expect(field(page)).toHaveValue(/^\$\.map/);
  await expect(field(page)).toBeFocused();
  // `Enter` is a new line, and `Esc` closes the list and not the dialog.
  await press('ControlOrMeta+a');
  await page.keyboard.type('$.map(r => ({level: r.level,');
  await press('Enter');
  await page.keyboard.type('late: r.la');
  await coloured(page, 'la');
  await expect(completions(page).first()).toContainText('latency_ms');
  await press('Escape');
  await expect(completions(page)).toHaveCount(0);
  await expect(dialog(page)).toBeVisible();
  await press('Control+Space');
  await expect(completions(page).first()).toContainText('latency_ms');
  await press('Enter');
  await page.keyboard.type('}))');
  await expect(field(page)).toHaveValue('$.map(r => ({level: r.level,\nlate: r.latency_ms}))');
  await press(next);
  await expect(format(page)).toBeFocused();
  await dialog(page).getByRole('checkbox', { name: exportTexts.asTheyAre }).focus();
  await press('Space');
  await expect(preview(page)).toContainText(/^level,late\r?\n/);
  const path = testInfo.outputPath('keys.csv');
  await dialog(page).getByRole('textbox', { name: exportTexts.writeTo }).focus();
  await press('ControlOrMeta+a');
  await page.keyboard.type(path);
  await press('ControlOrMeta+Enter');
  await expect(told(page)).toContainText(path);
  expect(linesOf(path)[0]).toBe('level,late\r');

  // What was exported last is in the field again. The clock and its star, by keyboard.
  await page.getByRole('button', { name: layout.exportButton }).focus();
  await press('Enter');
  await expect(field(page)).toHaveValue(/latency_ms/);
  await button(page, exportTexts.recentQueries).focus();
  await press('Enter');
  const recent = dialog(page).getByRole('dialog', { name: exportTexts.recentQueries });
  const star = recent.getByRole('button', { name: 'Star' });
  await star.focus();
  await press('Enter');
  await expect(recent.getByRole('button', { name: 'Remove star' })).toBeFocused();
  await press('Escape');
  await expect(recent).toHaveCount(0);
  await press('Escape');
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByRole('button', { name: layout.exportButton })).toBeFocused();
});

test('fits a narrow window', async ({ page, run }) => {
  await page.setViewportSize({ width: 380, height: 720 });
  await openPage(page, await run({ files: [twoThousand()] }));
  await filterBy(page, `level == "error" or msg contains "${'long '.repeat(20)}"`);
  await matches(page);
  await openExport(page);
  await button(page, START).click();
  await expect(field(page)).toHaveValue(/^\$\.map/);
  await format(page).selectOption('csv');
  await dialog(page).getByRole('combobox', { name: 'Values that are not there' }).selectOption('value');
  await dialog(page).getByRole('textbox', { name: exportTexts.valueToWrite }).fill('a text without quotes');
  await expect(dialog(page)).toContainText(exportTexts.notJson);
  await field(page).fill(`$.map(r => ({a: ${'nothing_of_that_name'.repeat(6)}}))`);
  await expect(error(page)).toContainText('Unknown name');

  const faults = await dialog(page).evaluate((box) => {
    const faults: string[] = [];
    const nameOf = (element: Element) =>
      element.getAttribute('aria-label') || element.textContent?.slice(0, 40) || element.className;
    if (box.scrollWidth > box.clientWidth + 1) faults.push('the dialog scrolls sideways');
    const outer = box.getBoundingClientRect();
    if (outer.left < 0 || outer.right > window.innerWidth) faults.push('the dialog is cut');
    const those = 'button, input, select, textarea, pre.preview, p, .query-head label, .query-head span';
    const controls = [...box.querySelectorAll(those)]
      .map((element) => ({ element, box: element.getBoundingClientRect() }))
      .filter(({ box }) => box.width > 0 && box.height > 0);
    if (controls.length < 18) faults.push(`only ${controls.length} controls`);
    // What scrolls has its foot over the content, so each is looked at where it lies in its form.
    const isFixed = (element: Element) => element.closest('footer') !== null;
    for (const [at, a] of controls.entries()) {
      if (a.box.left < outer.left - 1 || a.box.right > outer.right + 1)
        faults.push(`${nameOf(a.element)} is cut`);
      for (const b of controls.slice(at + 1)) {
        if (a.element.contains(b.element) || b.element.contains(a.element)) continue;
        if (isFixed(a.element) !== isFixed(b.element)) continue;
        const x = Math.min(a.box.right, b.box.right) - Math.max(a.box.left, b.box.left);
        const y = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
        if (x > 1 && y > 1) faults.push(`${nameOf(a.element)} over ${nameOf(b.element)}`);
      }
    }
    // Text that does not fit is cut, but for what scrolls or is written on.
    for (const { element } of controls) {
      if (element.matches('textarea, input, select, pre')) continue;
      if (element.scrollWidth > element.clientWidth + 1) faults.push(`${nameOf(element)} is too wide`);
    }
    // The two choices stand below their labels.
    for (const select of box.querySelectorAll('select')) {
      const label = select.closest('label')?.querySelector('span')?.getBoundingClientRect();
      if (!label || label.bottom > select.getBoundingClientRect().top + 1)
        faults.push('a label stands beside');
    }
    return faults;
  });
  expect(faults).toEqual([]);
  // Whatever is wrong with the query, the buttons at the foot can be reached.
  await button(page, common.cancel).click();
  await expect(dialog(page)).toHaveCount(0);
});

/** What an export of the list on screen writes: with `query`, or of the records as they are filtered. */
async function exported(page: Page, query: string, path: string): Promise<unknown[]> {
  await openExport(page);
  await field(page).fill(query);
  await writeTo(page, path);
  await expect(button(page, exportTexts.doExport)).toBeEnabled();
  await button(page, exportTexts.doExport).click();
  await expect(dialog(page)).toHaveCount(0);
  return linesOf(path).map((line) => JSON.parse(line) as unknown);
}

const orders = () => generate('orders.json', { dataset: 'orders', records: 200 });

for (const { name, open, filter } of [
  {
    name: 'a file of lines',
    open: async (page: Page, run: Run) => openPage(page, await run({ files: [twoThousand()] })),
    filter:
      '(level == "error" or status >= 500) and any(items, price * qty > 20) or number(latency_ms) > 4000',
  },
  {
    name: 'a list inside of a document',
    open: async (page: Page, run: Run) => {
      await openPage(page, await run({ files: [orders()] }));
      await zoomIntoOrders(page);
    },
    filter: 'sum(lines, qty * unit_price) > 200 and status != "cancelled"',
  },
  {
    name: 'an object',
    open: async (page: Page, run: Run, testInfo: TestInfo) => {
      const path = testInfo.outputPath('users.json');
      writeFileSync(path, '{"user_1":{"n":5},"other":{"n":7},"user_2":{"n":1},"user_3":{"n":9}}\n');
      await openPage(page, await run({ files: [path] }));
    },
    filter: '$key startswith "user_" and n > 2',
  },
]) {
  test(`one filter in the bar and in the query writes the same records of ${name}`, async ({
    page,
    run,
  }, testInfo) => {
    await open(page, run, testInfo);
    const inQuery = await exported(page, `$.filter(${filter})`, testInfo.outputPath('query.jsonl'));
    await filterBy(page, filter);
    const found = await matches(page);
    const inBar = await exported(page, '', testInfo.outputPath('bar.jsonl'));
    expect(found).toBeGreaterThan(0);
    expect(inBar).toHaveLength(found);
    expect(inQuery).toEqual(inBar);
  });
}

test('tells how to write a filter in place of a function', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await openExport(page);
  const marked = () =>
    dialog(page)
      .locator('.query-copy .wrong')
      .allTextContents()
      .then((parts) => parts.join(''));
  await field(page).fill('$.filter(r => r.level == "error")');
  await expect(error(page)).toHaveText(
    `${queries.writeOnlyConditionWithout('filter', 'r')} (line 1, column 10)`,
  );
  expect(await marked()).toBe('r =>');
  await expect(button(page, exportTexts.doExport)).toBeDisabled();
  await field(page).fill('$.map(r => ({big: r.items.some((x, i) => x.qty > i)}))');
  await expect(error(page)).toHaveText(`${queries.writeOnlyCondition('some')} (line 1, column 32)`);
  expect(await marked()).toBe('(x, i) =>');
  // A long filter over several lines: the place is counted in the line.
  await field(page).fill(
    '$.filter(\n  level == "error"\n  and latency_ms > 500\n  and any(items, price >)\n)',
  );
  await expect(error(page)).toContainText('(line 4, column 25)');
  await field(page).fill(
    '$.filter(\n  level == "error"\n  and latency_ms > 500\n  and any(items, price > 1)\n)',
  );
  await expect(error(page)).toBeHidden();
  await expect(button(page, exportTexts.doExport)).toBeEnabled();
  await expect(preview(page)).toContainText('"level":"error"');
});

test('completes a field, an operator and a value inside of a filter', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await openExport(page);
  await field(page).focus();
  await page.keyboard.type('$.filter(lev');
  await coloured(page, 'lev');
  await expect(completions(page).first()).toContainText('level');
  await page.keyboard.press('Tab');
  await expect(field(page)).toHaveValue('$.filter(level ');
  await expect(completions(page).filter({ hasText: '==' }).first()).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(field(page)).toHaveValue('$.filter(level == ');
  // By the pointer.
  await completions(page).filter({ hasText: '"error"' }).click();
  await expect(field(page)).toHaveValue('$.filter(level == "error"');
  await page.keyboard.type(')');
  await expect(preview(page)).toContainText('"level":"error"');
  // The colours are those of the filter bar.
  const colours = () =>
    dialog(page)
      .locator('.query-copy [class^="t-"]')
      .evaluateAll((spans) => spans.map((span) => `${span.className.slice(2)} ${span.textContent}`));
  await expect.poll(colours).toEqual(expect.arrayContaining(['field level', 'op ==', 'string "error"']));
  // Inside of a method the fields of the item are offered, and before them the name of the function.
  await field(page).fill('');
  await field(page).focus();
  await page.keyboard.type('$.map(r => r.items.filter(pri');
  await coloured(page, 'pri');
  await expect(completions(page).first()).toContainText('price');
});
