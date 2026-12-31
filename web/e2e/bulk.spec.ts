// Bulk changes in the real page on the real program: a million records, the four dialogs, and an
// edit in one tab while the other one counts.

import { copyFileSync, createReadStream, truncateSync, writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import type { Locator, Page } from '@playwright/test';
import type { ViewCount } from '../src/protocol/index.ts';
import type { Text } from '../src/text.ts';
import * as bulkEdit from '../src/texts/bulk_edit.ts';
import * as pending from '../src/texts/pending.ts';
import { bar, connect, pendingIs, toast } from './edits.ts';
import {
  applyFilter,
  count,
  dialog,
  expect,
  matches,
  openBulkChange,
  openPage,
  record,
  rows,
  slowCondition,
  test,
} from './page.ts';
import { generate } from './program.ts';

/** Only this file reads it, so no test that runs beside these waits for it. */
const million = () => generate('million.jsonl', { records: 1_000_000 });

const grouped = (amount: number): string => amount.toLocaleString('en-US');
/** The number that the status bar shows once the count is done. */
const counted = (page: Page, amount: number): Promise<void> =>
  expect(count(page)).toHaveText(new RegExp(`^${grouped(amount)} match.* counted in `));

/** Opens one of the four dialogs. */
async function openBulk(page: Page, entry: Text, title: Text): Promise<Locator> {
  await openBulkChange(page, entry);
  const box = dialog(page, title);
  await expect(box).toBeVisible();
  return box;
}

const fill = (box: Locator, field: Text, text: string): Promise<void> => box.getByLabel(field).fill(text);

async function add(box: Locator): Promise<void> {
  await box.getByRole('button', { name: bulkEdit.add }).click();
  await expect(box).toHaveCount(0);
}

test('a million records', async ({ page, run }, testInfo) => {
  test.setTimeout(180_000);
  const original = million();
  const path = testInfo.outputPath('million.jsonl');
  copyFileSync(original, path);
  try {
    await openPage(page, await run({ files: [path] }));
    await applyFilter(page, 'level == "error"');
    const found = await matches(page);
    expect(found).toBeGreaterThan(10_000);
    const box = await openBulk(page, bulkEdit.setField, bulkEdit.setTitle);
    await expect(box).toContainText(bulkEdit.affected(found));
    await fill(box, bulkEdit.field, 'level');
    await fill(box, bulkEdit.valueAsJson, '"fatal"');
    await add(box);
    await pendingIs(page, 1);
    await counted(page, 0);
    await expect(rows(page).first()).toContainText('"level":"fatal"');
    // They stay listed, and the page goes on scrolling through them.
    await page.locator('#viewport').focus();
    await page.keyboard.press('End');
    await expect(rows(page).last()).toContainText('"level":"fatal"');

    await page.keyboard.press('ControlOrMeta+z');
    await pendingIs(page, 0);
    await counted(page, found);
    await expect(rows(page).last()).toContainText('"level":"error"');
    await page.keyboard.press('ControlOrMeta+y');
    await pendingIs(page, 1);
    await counted(page, 0);
    await applyFilter(page, 'level == "fatal"');
    await counted(page, found);

    await page.keyboard.press('ControlOrMeta+s');
    await expect(toast(page, pending.saved)).toBeVisible({ timeout: 60_000 });
    await pendingIs(page, 0);
    await counted(page, found);

    // Read by Node alone: only these records are others, and in them only this value.
    const lines = (of: string) => createInterface({ input: createReadStream(of) })[Symbol.asyncIterator]();
    const [before, after] = [lines(original), lines(path)];
    let changed = 0;
    let read = 0;
    for (;;) {
      const [was, is] = [await before.next(), await after.next()];
      // One is longer than the other: the numbers below tell it.
      if (was.done || is.done) {
        if (!was.done || !is.done) read = -1;
        break;
      }
      read += 1;
      if (is.value === was.value) continue;
      changed += 1;
      // Its member is on the top level, so no other value has this name behind these signs.
      if (is.value !== was.value.replace('"level":"error"', '"level":"fatal"')) {
        throw new Error(`record ${read} is ${is.value}`);
      }
    }
    expect([read, changed]).toEqual([1_000_000, found]);
  } finally {
    truncateSync(path, 0); // it is large
  }
});

test('an edit while another tab counts', async ({ page, browser, run }) => {
  test.setTimeout(180_000);
  const program = await run({ files: [million()] });
  const other = await (await browser.newContext()).newPage();
  /** What the page was told, in its order: its counts, and the changes of the file. */
  let told: (ViewCount | 'change')[] = [];
  let whenCounting = () => {};
  page.on('websocket', (socket) =>
    socket.on('framereceived', ({ payload }) => {
      const message = JSON.parse(String(payload)) as { ev?: string } & ViewCount;
      if (message.ev === 'changes.updated') told.push('change');
      if (message.ev !== 'view.count') return;
      told.push(message);
      if (!message.done && message.share > 0) whenCounting();
    }),
  );
  await openPage(page, program);
  await openPage(other, program);
  await applyFilter(other, 'level == "error"');
  const errors = await matches(other);
  // The count can be there before the rows of the filter.
  await expect(rows(other).first()).toContainText('"level":"error"');
  const first = (await rows(other).first().locator('.num').textContent()) ?? '';
  const socket = await connect(other, program);
  const { view } = await socket.got('view.open', {
    ...{ file: 1, container: [], spec: { mode: 'filter', text: 'level == "error"' } },
  });
  const { records } = await socket.got('view.window', {
    ...{ view: view.id, from: { fraction: 0 }, dir: 1, count: 50, inclusive: true },
  });
  const ids = records.map(({ id }) => id);

  // Each time another record is edited, until one edit has come before the count was done.
  let round = 0;
  await expect(async () => {
    const id = ids[round];
    round += 1;
    await applyFilter(page, '');
    await expect(count(page)).toBeHidden();
    told = [];
    const isMade = new Promise<unknown>((resolve) => {
      whenCounting = () => {
        whenCounting = () => {};
        const change = { kind: 'set', container: [], id, path: ['level'], text: '"info"' };
        resolve(socket.got('change.add', { file: 1, change }));
      };
    });
    await applyFilter(page, `${slowCondition(20 + round)} or level == "error"`);
    await isMade;
    await counted(page, errors - round);
    await counted(other, errors - round);
    const at = told.indexOf('change');
    const [before, after] = [told.slice(0, at), told.slice(at + 1)] as ViewCount[][];
    // The count was not done, and goes on from where it was.
    const share = before?.at(-1)?.share ?? 1;
    expect(share).toBeLessThan(1);
    expect(after?.[0]?.share).toBeGreaterThanOrEqual(share);
  }).toPass({ timeout: 60_000 });
  await expect(record(other, first)).toBeVisible();
  socket.close();
});

test('the preview is what happens', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('small.jsonl');
  const lines = [
    '{"id":1,"level":"error","user":{"plan":"free","email":"a@example.com"},"tags":[1,2]}',
    '{"id":2,"level":"info","user":{"plan":"free"}}',
    '{"id":3,"level":"error","user":{},"tier":"old"}',
    '{"id":4,"level":"error","user":{"plan":"pro"},"note":"x","tier":"t"}',
    '{"id":5,"level":"error"}',
  ];
  writeFileSync(path, `${lines.join('\n')}\n`);
  await openPage(page, await run({ files: [path] }));
  await applyFilter(page, 'level == "error"');
  expect(await matches(page)).toBe(4);
  const samples = (box: Locator) => box.locator('.bulk-sample');
  const parts = (box: Locator, at: number) => samples(box).nth(at).locator('code').allTextContents();
  const undo = async () => {
    await bar(page).getByRole('button', { name: pending.undo }).click();
    await pendingIs(page, 0);
  };
  const missing = bulkEdit.missing;

  await test.step('set', async () => {
    const box = await openBulk(page, bulkEdit.setField, bulkEdit.setTitle);
    await expect(box).toContainText(bulkEdit.firstSamples(3));
    await fill(box, bulkEdit.field, 'user.plan');
    await fill(box, bulkEdit.valueAsJson, '"team"');
    await expect(samples(box).first().locator('.after')).toHaveText('"team"');
    expect([await parts(box, 0), await parts(box, 1), await parts(box, 2)]).toEqual([
      ['"free"', '"team"'],
      [missing, '"team"'],
      ['"pro"', '"team"'],
    ]);
    await add(box);
    await expect(record(page, '1')).toContainText('"user":{"plan":"team","email":"a@example.com"}');
    await expect(record(page, '3')).toContainText('"user":{"plan":"team"}');
    await expect(record(page, '4')).toContainText('"user":{"plan":"team"}');
    // There is no object for it.
    await expect(record(page, '5')).toContainText('{"id":5,"level":"error"}');
    await undo();
  });

  await test.step('remove', async () => {
    const box = await openBulk(page, bulkEdit.removeField, bulkEdit.removeTitle);
    await fill(box, bulkEdit.field, 'user.plan');
    await expect(samples(box).first().locator('.before')).toHaveText('user.plan: "free"');
    expect([await parts(box, 1), await parts(box, 2)]).toEqual([[missing], ['user.plan: "pro"']]);
    await add(box);
    await expect(record(page, '1')).toContainText('"user":{"email":"a@example.com"}');
    await expect(record(page, '3')).toContainText(lines[2] ?? '');
    await expect(record(page, '4')).toContainText('"user":{}');
    await undo();
  });

  await test.step('rename', async () => {
    const box = await openBulk(page, bulkEdit.renameField, bulkEdit.renameTitle);
    await fill(box, bulkEdit.field, 'level');
    await fill(box, bulkEdit.newName, 'severity');
    await expect(samples(box).first().locator('.after')).toHaveText('severity: "error"');
    await add(box);
    await expect(record(page, '1')).toContainText('{"id":1,"severity":"error",');
    await counted(page, 0);
    await undo();
    await counted(page, 4);
    // Of two fields the one that had the new name goes. Where there is nothing to rename, it stays.
    const both = await openBulk(page, bulkEdit.renameField, bulkEdit.renameTitle);
    await expect(both).toContainText(bulkEdit.sameNameGoes);
    await fill(both, bulkEdit.field, 'note');
    await fill(both, bulkEdit.newName, 'tier');
    await add(both);
    await expect(record(page, '4')).toContainText('"user":{"plan":"pro"},"tier":"x"}');
    await expect(record(page, '3')).toContainText('"tier":"old"}');
    await undo();
  });

  await test.step('delete', async () => {
    const box = await openBulk(page, bulkEdit.deleteMatches, bulkEdit.deleteTitle);
    await expect(samples(box).first().locator('.before')).toHaveText(lines[0] ?? '');
    await expect(samples(box)).toHaveCount(3);
    await add(box);
    for (const number of ['1', '3', '4', '5']) await expect(record(page, number)).toHaveClass(/deleted/);
    await counted(page, 0);
    await undo();
    await expect(record(page, '1')).not.toHaveClass(/deleted/);
  });
});
