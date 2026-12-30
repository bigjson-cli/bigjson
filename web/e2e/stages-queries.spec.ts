// Exports with a query from a stage, with the real program (design spec, sections 8b and 11a): `$` is
// the stage on the screen, in the preview, in each format, and from the command line.

import { readFileSync, writeFileSync } from 'node:fs';
import type { Locator, Page, TestInfo } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as layout from '../src/texts/layout.ts';
import * as stageTexts from '../src/texts/stages.ts';
import { expect, query as filter, filterBy, matches, openPage, test, zoomIntoOrders } from './page.ts';
import { generate, runExport } from './program.ts';

// ------------------------------------------------------------- the file and what must come out of it

interface Event {
  n: number;
  service: string;
  level: string;
  msg: string;
}

const RECORDS = 3_000;
/** A preview looks at the first 1,000 records of its view. Behind them stand all of `pay`. */
const FIRST_PAY = 1_201;
/** The outputs of a preview. */
const SHOWN = 20;

/** Line `n` of the file. Each 40th is broken, and each third of those has the word `timeout`. */
function lineOf(n: number): string {
  if (n % 120 === 40) return `{"n":${n},"service":"pay","level":"error","msg":"cut o`;
  if (n % 120 === 80) return `no JSON at all, but a timeout in line ${n}`;
  if (n % 120 === 0) return `{"n":${n},"service":"pay","level":}`;
  const service = n >= FIRST_PAY && n % 3 === 0 ? 'pay' : (['api', 'auth', 'mail'][n % 3] as string);
  const level = ['error', 'info', 'warn', 'info', 'debug'][n % 5] as string;
  const event: Event = { n, service, level, msg: n % 7 === 0 ? 'timeout after 30 s' : 'done, "well"' };
  return JSON.stringify(event);
}

const LINES = Array.from({ length: RECORDS }, (_, at) => lineOf(at + 1));

/** `null`: the line is broken. */
function eventOf(line: string): Event | null {
  try {
    return JSON.parse(line) as Event;
  } catch {
    return null;
  }
}

/** A filter, and what it says of a line: `null` is unknown, which no path of a broken line gets past. */
interface Filter {
  text: string;
  test: (line: string) => boolean | null;
}
const member = (name: 'service' | 'level', value: string): Filter => ({
  text: `${name} == "${value}"`,
  test: (line) => {
    const event = eventOf(line);
    return event && event[name] === value;
  },
});
const ERRORS = member('level', 'error');
const INFOS = member('level', 'info');
const PAY = member('service', 'pay');
const MAIL = member('service', 'mail');
/** A bare text is looked for in the line as it is, so broken lines have it, too. */
const TIMEOUT: Filter = { text: '"timeout"', test: (line) => line.includes('timeout') };

interface Link {
  filter: Filter;
  isRest?: boolean;
}

/** The lines of a stage: each is tested against the links of its chain one by one. */
const linesIn = (...chain: Link[]): string[] =>
  LINES.filter((line) =>
    chain.every(({ filter, isRest }) => (filter.test(line) === true) !== Boolean(isRest)),
  );

/** What the query `$.map(…)` with this function writes of these lines, and how many are left out. */
function outputsOf(lines: readonly string[], map: (event: Event) => unknown) {
  const events = lines.map(eventOf).filter((event) => event !== null);
  return { outputs: events.map((event) => JSON.stringify(map(event))), broken: lines.length - events.length };
}

const NUMBERED = '$.map(r => ({n: r.n, service: r.service, level: r.level}))';
const numbered = ({ n, service, level }: Event) => ({ n, service, level });

const textOf = (outputs: readonly string[]) => outputs.map((output) => `${output}\n`).join('');

const grouped = (count: number) => count.toLocaleString('en-US');

function writeEvents(testInfo: TestInfo): string {
  const path = testInfo.outputPath('events.jsonl');
  writeFileSync(path, textOf(LINES));
  return path;
}

// ------------------------------------------------------------------------------------------ the page

const tree = (page: Page): Locator => page.getByRole('tree', { name: layout.stages });
/** The row of the stage on the screen. */
const current = (page: Page): Locator => tree(page).locator('[role="treeitem"][aria-current="true"]');
const shown = (page: Page): Locator => current(page).locator('.label');

/** The number of records of the stage on the screen, once it is counted. */
async function countOfStage(page: Page): Promise<number> {
  const known = /, ([\d,]+) records?$/;
  await expect(current(page)).toHaveAttribute('aria-label', known);
  return Number(known.exec((await current(page).getAttribute('aria-label')) ?? '')?.[1]?.replaceAll(',', ''));
}

/** Makes a filter the next stage, and waits until that is on the screen. */
async function narrow(page: Page, text: string): Promise<number> {
  await filter(page).fill(text);
  await page.getByRole('button', { name: layout.nextStage }).click();
  await expect(shown(page)).toHaveText(text);
  await expect(filter(page)).toHaveValue('');
  return countOfStage(page);
}

/** An entry of the menu of the stage on the screen. */
async function choose(page: Page, entry: string): Promise<void> {
  await current(page).hover();
  await current(page).getByRole('button', { name: 'More' }).click();
  await page.getByRole('menuitem', { name: entry }).click();
}

/** Shows a stage of the tree again, by its text. */
async function backTo(page: Page, text: string): Promise<void> {
  await tree(page).getByRole('treeitem').getByText(text, { exact: true }).click();
  await expect(shown(page)).toHaveText(text);
  await expect(filter(page)).toHaveValue('');
}

/** Goes from the stage on the screen to its rest. */
async function toTheRest(page: Page): Promise<number> {
  await choose(page, stageTexts.showRest);
  await expect(shown(page)).toHaveText(stageTexts.theRest);
  return countOfStage(page);
}

/** Replaces the clipboard with one that keeps what it is given: WebKit lets no test read it. */
async function keepCopies(page: Page): Promise<() => Promise<string[]>> {
  await page.addInitScript(() => {
    const copies: string[] = [];
    Object.assign(window, { copies });
    navigator.clipboard.write = async (items) => {
      for (const item of items) copies.push(await (await item.getType('text/plain')).text());
    };
    navigator.clipboard.writeText = async (text) => {
      copies.push(text);
    };
  });
  return () => page.evaluate(() => (window as unknown as { copies: string[] }).copies);
}

/** The chain of the stage on the screen as the page copies it. */
async function copyAsFilter(page: Page, copies: () => Promise<string[]>): Promise<string> {
  const before = (await copies()).length;
  await choose(page, stageTexts.copyAsFilter);
  await expect.poll(async () => (await copies()).length).toBe(before + 1);
  return (await copies()).at(-1) ?? '';
}

const dialog = (page: Page): Locator => page.getByRole('dialog', { name: exportTexts.titleMatching });
const field = (page: Page): Locator => dialog(page).getByRole('combobox', { name: 'Query' });
const format = (page: Page): Locator => dialog(page).getByRole('combobox', { name: exportTexts.formatLabel });
const below = (page: Page): Locator => dialog(page).locator('.preview-status');

async function openExport(page: Page): Promise<void> {
  await page.getByRole('button', { name: layout.exportButton }).click();
  await expect(dialog(page)).toBeVisible();
}

/** Waits until the preview is this text, to the last line break. */
async function previews(page: Page, text: string): Promise<void> {
  const preview = dialog(page).getByRole('region', { name: exportTexts.preview });
  await expect.poll(() => preview.textContent()).toBe(text);
}

/** Ends the dialog with `Export`. Gives what was written, and what the page says of it. */
async function exportTo(page: Page, path: string): Promise<{ text: string; said: string }> {
  await dialog(page).getByRole('textbox', { name: exportTexts.writeTo }).fill(path);
  await dialog(page).getByRole('button', { name: exportTexts.doExport, exact: true }).click();
  const told = page
    .getByText(new RegExp(`^${exportTexts.exported(0).split('0')[0]}\\d`))
    .filter({ hasText: path });
  await expect(told).toBeVisible();
  const said = (await told.textContent()) ?? '';
  return { text: readFileSync(path, 'utf8'), said };
}

// ----------------------------------------------------------------------------------------- the tests

test('a query starts from the stage', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [writeEvents(testInfo)] }));
  await narrow(page, ERRORS.text);
  const found = await narrow(page, PAY.text);
  const { outputs } = outputsOf(linesIn({ filter: ERRORS }, { filter: PAY }), ({ service, level }) => ({
    service,
    level,
  }));
  expect(found).toBe(outputs.length);
  await openExport(page);
  await field(page).fill('$.map(r => ({service: r.service, level: r.level}))');
  const { text, said } = await exportTo(page, testInfo.outputPath('stage.jsonl'));
  expect(text).toBe('{"service":"pay","level":"error"}\n'.repeat(found));
  expect(text).toBe(textOf(outputs));
  // No broken line is in the stage, so none is left out.
  expect(said).toBe(exportTexts.exported(found) + exportTexts.exportedTo(testInfo.outputPath('stage.jsonl')));
});

test('the preview is that of the stage', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [writeEvents(testInfo)] }));
  await narrow(page, ERRORS.text);
  await narrow(page, PAY.text);
  const { outputs } = outputsOf(linesIn({ filter: ERRORS }, { filter: PAY }), numbered);
  // So a preview that looks at another view shows nothing, or other records.
  expect(eventOf(outputs[0] ?? '')?.n).toBeGreaterThan(1_000);
  expect(outputs.length).toBeGreaterThan(SHOWN);
  await openExport(page);
  await field(page).fill(NUMBERED);
  const first = textOf(outputs.slice(0, SHOWN));
  await previews(page, first);
  await expect(below(page)).toHaveText(/^The first 20 outputs of [\d,]+ records$/);
  const { text } = await exportTo(page, testInfo.outputPath('stage.jsonl'));
  expect(text.slice(0, first.length)).toBe(first);
  expect(text).toBe(textOf(outputs));
});

test('a rest has broken records that a query leaves out', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [writeEvents(testInfo)] }));
  const infos = await narrow(page, INFOS.text);
  const rest = await toTheRest(page);
  expect(infos + rest).toBe(RECORDS);

  /** Exports what is on the screen, as it is and with a query. Gives the number of its broken records. */
  const check = async (name: string, lines: string[]): Promise<number> => {
    expect(await countOfStage(page), name).toBe(lines.length);
    const { outputs, broken } = outputsOf(lines, numbered);
    await openExport(page);
    await field(page).fill('');
    const plain = await exportTo(page, testInfo.outputPath(`${name}-plain.jsonl`));
    expect(plain.text).toBe(textOf(lines));
    expect(plain.said).not.toContain('left out');

    await openExport(page);
    await field(page).fill(NUMBERED);
    await expect(dialog(page)).toContainText(exportTexts.brokenLeftOut(broken));
    await previews(page, textOf(outputs.slice(0, SHOWN)));
    const path = testInfo.outputPath(`${name}.jsonl`);
    const { text, said } = await exportTo(page, path);
    expect(text).toBe(textOf(outputs));
    expect(said).toBe(
      exportTexts.exported(outputs.length) +
        exportTexts.exportedTo(path) +
        exportTexts.exportedBroken(broken),
    );
    return broken;
  };

  const notInfo: Link = { filter: INFOS, isRest: true };
  const all = await check('rest', linesIn(notInfo));
  expect(all).toBe(LINES.filter((line) => eventOf(line) === null).length);
  // A text is found in a broken line, too: so that one is in the stage, and not in its rest.
  await narrow(page, TIMEOUT.text);
  const withText = await check('timeout', linesIn(notInfo, { filter: TIMEOUT }));
  await toTheRest(page);
  const without = await check('no-timeout', linesIn(notInfo, { filter: TIMEOUT, isRest: true }));
  expect(withText).toBeGreaterThan(0);
  expect(without).toBeGreaterThan(0);
  expect(withText + without).toBe(all);
});

test('the copied chain gives the same from the command line', async ({ page, run }, testInfo) => {
  const file = writeEvents(testInfo);
  const copies = await keepCopies(page);
  await openPage(page, await run({ files: [file] }));
  await narrow(page, INFOS.text);
  await toTheRest(page);
  await narrow(page, TIMEOUT.text);
  const found = await toTheRest(page);
  const lines = linesIn({ filter: INFOS, isRest: true }, { filter: TIMEOUT, isRest: true });
  expect(found).toBe(lines.length);
  const copy = await copyAsFilter(page, copies);
  const { outputs, broken } = outputsOf(lines, numbered);

  for (const kind of ['jsonl', 'csv']) {
    await openExport(page);
    await field(page).fill(NUMBERED);
    await format(page).selectOption(kind);
    const text = await field(page).inputValue();
    const written = await exportTo(page, testInfo.outputPath(`stage.${kind}`));
    const args = ['--filter', copy, '--query', text, '--format', kind, file];
    const { code, out, said } = await runExport(testInfo.outputPath('command'), args);
    expect({ code, said }).toEqual({
      code: 0,
      said: `Exported ${grouped(outputs.length)} records. Left out ${broken} broken records.`,
    });
    expect(out.toString()).toBe(written.text);
    // Not that both have written nothing, or everything.
    if (kind === 'jsonl') expect(written.text).toBe(textOf(outputs));
    else expect(written.text.split('\r\n')).toHaveLength(outputs.length + 2);
  }
});

test('every format starts from the stage', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [writeEvents(testInfo)] }));
  await narrow(page, ERRORS.text);
  const found = await narrow(page, PAY.text);
  // Away and back, so that the view is one of the chain alone, without a filter in the bar.
  await backTo(page, ERRORS.text);
  await backTo(page, PAY.text);
  expect(await countOfStage(page)).toBe(found);
  const { outputs } = outputsOf(linesIn({ filter: ERRORS }, { filter: PAY }), numbered);
  const events = outputs.map((output) => JSON.parse(output) as Event);
  const table = (between: string, end: string) =>
    [['n', 'service', 'level'], ...events.map(({ n, service, level }) => [n, service, level])]
      .map((cells) => `${cells.join(between)}${end}`)
      .join('');
  const exported = async (kind: string) => {
    await openExport(page);
    await field(page).fill(NUMBERED);
    await format(page).selectOption(kind);
    return (await exportTo(page, testInfo.outputPath(`stage.${kind}`))).text;
  };
  expect(JSON.parse(await exported('json'))).toEqual(events);
  expect(await exported('csv')).toBe(table(',', '\r\n'));
  expect(await exported('tsv')).toBe(table('\t', '\n'));

  await openExport(page);
  await field(page).fill(NUMBERED);
  const download = page.waitForEvent('download');
  await dialog(page).getByRole('button', { name: common.download }).click();
  const path = testInfo.outputPath('download.jsonl');
  await (await download).saveAs(path);
  expect(readFileSync(path, 'utf8')).toBe(textOf(outputs));
});

test('a query goes from stage to stage', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [writeEvents(testInfo)] }));
  await narrow(page, ERRORS.text);
  await narrow(page, PAY.text);
  /** The dialog has the query already, but for the first time. */
  const check = async (name: string, chain: Link[], isFirst = false) => {
    const { outputs } = outputsOf(linesIn(...chain), numbered);
    await openExport(page);
    if (isFirst) await field(page).fill(NUMBERED);
    await expect(field(page)).toHaveValue(NUMBERED);
    await previews(page, textOf(outputs.slice(0, SHOWN)));
    const { text } = await exportTo(page, testInfo.outputPath(`${name}.jsonl`));
    expect(text, name).toBe(textOf(outputs));
    return outputs.length;
  };
  const pay = await check('pay', [{ filter: ERRORS }, { filter: PAY }], true);

  await page
    .getByRole('navigation', { name: layout.stages })
    .getByRole('button', { name: /^level == "error"/ })
    .click();
  await expect(shown(page)).toHaveText(ERRORS.text);
  await countOfStage(page);
  const errors = await check('errors', [{ filter: ERRORS }]);
  expect(errors).toBeGreaterThan(pay);

  // A filter in the bar is no stage, and the query starts from what it leaves of the stage.
  await filterBy(page, MAIL.text);
  const found = await matches(page);
  expect(await check('mail', [{ filter: ERRORS }, { filter: MAIL }])).toBe(found);
  expect(found).toBeLessThan(errors);

  // `Next stage` keeps the view of the bar. Whoever comes back gets one of the chain alone.
  await backTo(page, PAY.text);
  expect(await countOfStage(page)).toBe(pay);
  expect(await check('pay-again', [{ filter: ERRORS }, { filter: PAY }])).toBe(pay);
});

test('a query starts from the stage of a list inside a file', async ({ page, run }, testInfo) => {
  interface Order {
    id: unknown;
    status: string;
    total: number;
  }
  const file = generate('orders.json', { dataset: 'orders', records: 2_000 });
  const copies = await keepCopies(page);
  await openPage(page, await run({ files: [file] }));
  await zoomIntoOrders(page);
  await narrow(page, 'status == "paid"');
  await narrow(page, 'total > 100');
  const found = await toTheRest(page);
  const copy = await copyAsFilter(page, copies);

  const { orders } = JSON.parse(readFileSync(file, 'utf8')) as { orders: Order[] };
  const outputs = orders
    .filter(({ status, total }) => status === 'paid' && !(total > 100))
    .map(({ id, status, total }) => JSON.stringify({ id, status, total }));
  expect(outputs.length).toBeGreaterThan(0);
  expect(found).toBe(outputs.length);

  const text = '$.map(r => ({id: r.id, status: r.status, total: r.total}))';
  await openExport(page);
  await field(page).fill(text);
  await previews(page, textOf(outputs.slice(0, SHOWN)));
  const written = await exportTo(page, testInfo.outputPath('orders.jsonl'));
  expect(
    written.text
      .split('\n')
      .slice(0, -1)
      .map((line) => JSON.parse(line)),
  ).toEqual(outputs.map((output) => JSON.parse(output)));
  const args = ['--in', 'orders', '--filter', copy, '--query', text, file];
  const { code, out } = await runExport(testInfo.outputPath('command'), args);
  expect(code).toBe(0);
  expect(out.toString()).toBe(written.text);
});
