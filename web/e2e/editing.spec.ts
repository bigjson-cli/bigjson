// Editing in the real page on the real program (design spec, section 10): each way by keyboard,
// the four rules in two tabs, lists that are opened on their own, and what `--read-only` leaves.

import { readFileSync, writeFileSync } from 'node:fs';
import type { Locator, Page, TestInfo } from '@playwright/test';
import type { ViewCount } from '../src/protocol/index.ts';
import { data } from '../src/text.ts';
import * as bulkEdit from '../src/texts/bulk_edit.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as helpDialog from '../src/texts/help_dialog.ts';
import * as pending from '../src/texts/pending.ts';
import * as recordEditor from '../src/texts/record_editor.ts';
import * as records from '../src/texts/records.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import * as terminal from '../src/texts/terminal.ts';
import type { Op } from '../src/transport.ts';
import {
  area,
  bar,
  chooseOfLine,
  clickOfLine,
  connect,
  current,
  drawer,
  editValue,
  field,
  pendingIs,
  picked,
  tabTo,
  toast,
  value,
} from './edits.ts';
import { count, dialog, expect, filterBy, matches, openPage, record, rows, test } from './page.ts';

/** A file of the test, one record on each line. */
function fileOf(info: TestInfo, lines: readonly string[], name = 'lines.jsonl'): string {
  const path = info.outputPath(name);
  writeFileSync(path, lines.map((line) => `${line}\n`).join(''));
  return path;
}

/** The same for each number: odd ones are errors. */
const numbered = (amount: number): string[] =>
  Array.from({ length: amount }, (_, at) => {
    const n = at + 1;
    return `{"n":${n},"level":"${n % 2 === 1 ? 'error' : 'info'}","user":{"id":${n * 7},"tags":["a","b"]}}`;
  });

const stray = (line: Locator): Locator => line.locator('.stray');
const added = (page: Page): Locator => rows(page).filter({ has: page.locator('.bar.inserted') });

test('changes, reviews, undoes and redoes by keyboard', async ({ page, run }, testInfo) => {
  const path = fileOf(testInfo, numbered(40));
  await openPage(page, await run({ files: [path] }));
  // Whoever uses the pointer all the same ends the test.
  await page.evaluate(() => {
    for (const name of ['pointerdown', 'mousedown', 'wheel']) {
      document.addEventListener(name, () => Promise.reject(new Error(`the pointer: ${name}`)), true);
    }
  });
  const press = async (...keys: string[]) => {
    for (const key of keys) await page.keyboard.press(key);
  };
  const type = (text: string) => page.keyboard.type(text);
  const onRecords = () => expect(page.locator('#viewport')).toBeFocused();
  await tabTo(page, page.locator('#viewport'));

  await test.step('a value', async () => {
    await press('ArrowDown', '.');
    await expect(picked(page)).toHaveText(['1']);
    await press('Enter');
    await expect(field(page)).toHaveValue('1');
    await type('01');
    await press('Enter');
    await expect(page.locator('.edit-note')).toHaveText(editing.noValue);
    await press('ControlOrMeta+a');
    await type('100');
    await press('Enter');
    await onRecords();
    await expect(record(page, '1')).toContainText('"n":100');
    await expect(record(page, '1').locator('.bar.edited')).toBeVisible();
    await pendingIs(page, 1);
    // `Esc` leaves it as it was.
    await press('Enter');
    await type('5');
    await press('Escape');
    await onRecords();
    await expect(record(page, '1')).toContainText('"n":100');
    await pendingIs(page, 1);
  });

  await test.step('a record', async () => {
    await press('ArrowDown', 'Enter');
    await expect(area(page)).toBeFocused();
    await press('ControlOrMeta+a');
    await type('{"n": 2, "whole": true}');
    await press('ControlOrMeta+Enter');
    await onRecords();
    await expect(record(page, '2')).toContainText('"whole":true');
    await pendingIs(page, 2);
  });

  await test.step('insert', async () => {
    await chooseOfLine(page, editing.insertBelow);
    await expect(area(page)).toBeFocused();
    await type('"fresh": 1');
    await press('ControlOrMeta+Enter');
    await onRecords();
    await expect(current(page)).toContainText('"fresh":1');
    await expect(current(page).locator('.num')).toHaveText(editing.newNumber);
    await pendingIs(page, 3);
  });

  await test.step('duplicate', async () => {
    await chooseOfLine(page, editing.duplicateRecord);
    await expect(toast(page, editing.duplicated)).toBeVisible();
    await expect(added(page)).toHaveCount(2);
    await pendingIs(page, 4);
  });

  await test.step('delete and restore', async () => {
    await press('ArrowDown', 'ArrowDown');
    await expect(current(page)).toContainText('"n":3');
    await chooseOfLine(page, editing.deleteRecord);
    await expect(current(page)).toHaveClass(/deleted/);
    await pendingIs(page, 5);
    await chooseOfLine(page, editing.restoreRecord);
    await expect(current(page)).not.toHaveClass(/deleted/);
    await pendingIs(page, 4);
    await chooseOfLine(page, editing.deleteRecord);
    await pendingIs(page, 5);
  });

  await test.step('rename', async () => {
    await press('ArrowDown', 'ArrowRight', 'ArrowDown');
    await expect(current(page)).toHaveText(/"n": 4/);
    await chooseOfLine(page, editing.renameKey);
    const name = page.getByRole('textbox', { name: recordEditor.newKey });
    await expect(name).toBeFocused();
    await type('number');
    await press('Enter');
    await onRecords();
    await expect(current(page)).toHaveText(/"number": 4/);
    await pendingIs(page, 6);
  });

  await test.step('the drawer', async () => {
    await tabTo(page, bar(page).getByRole('button', { name: pending.changes }));
    await press('Enter');
    await expect(drawer(page).locator('.change-title')).toHaveText([
      pending.whatChanged(pending.record(4), pending.keyRenamed(data('n'))),
      pending.whatChanged(pending.record(3), pending.recordDeleted),
      pending.newRecordAfter(2),
      pending.newRecordAfter(2),
      pending.whatChanged(pending.record(2), pending.wholeRecord),
      pending.whatChanged(pending.record(1), data('n')),
    ]);
    const first = drawer(page).locator('.change').last();
    await expect(first.locator('.before')).toHaveText('1');
    await expect(first.locator('.after')).toHaveText('100');
    await tabTo(page, first.locator('.change-title'));
    await press('Enter');
    await expect(current(page)).toContainText('"n":100');
    await tabTo(page, first.getByRole('button', { name: pending.revertChange }));
    await press('Enter');
    await expect(record(page, '1')).toContainText('"n":1,');
    await pendingIs(page, 5);
    await press('Escape');
    await expect(drawer(page)).toBeHidden();
  });

  await test.step('undo and redo', async () => {
    await tabTo(page, page.locator('#viewport'));
    await press('ControlOrMeta+z');
    await expect(record(page, '1')).toContainText('"n":100');
    // Each step back, that of `Restore` too.
    for (const left of [5, 4, 5, 4, 3, 2, 1, 0]) {
      await press('ControlOrMeta+z');
      await pendingIs(page, left);
    }
    await expect(added(page)).toHaveCount(0);
    await expect(record(page, '1')).toContainText('"n":1,');
    for (const [step, made] of [1, 2, 3, 4, 5, 4, 5, 6].entries()) {
      await press(step % 2 === 0 ? 'ControlOrMeta+y' : 'ControlOrMeta+Shift+z');
      await pendingIs(page, made);
    }
    await expect(record(page, '2')).toContainText('"whole":true');
    await expect(added(page)).toHaveCount(2);
  });

  await test.step('discard all, and undo of that', async () => {
    await tabTo(page, bar(page).getByRole('button', { name: pending.discardAll }));
    await press('Enter');
    await expect(dialog(page, pending.discardTitle)).toContainText(
      pending.discardText(6, data('lines.jsonl')),
    );
    await tabTo(page, dialog(page, pending.discardTitle).getByRole('button', { name: pending.discardAll }));
    await press('Enter');
    await pendingIs(page, 0);
    await expect(record(page, '2')).toContainText('"level":"info"');
    await onRecords();
    await press('ControlOrMeta+z');
    await pendingIs(page, 6);
  });
  expect(readFileSync(path, 'utf8')).toBe(`${numbered(40).join('\n')}\n`);
});

/** The counts that a page is told of, by their views. */
function countsOf(page: Page): Map<number, ViewCount[]> {
  const told = new Map<number, ViewCount[]>();
  page.on('websocket', (socket) =>
    socket.on('framereceived', ({ payload }) => {
      const message = JSON.parse(String(payload)) as { ev?: string } & ViewCount;
      if (message.ev !== 'view.count') return;
      told.set(message.view, [...(told.get(message.view) ?? []), message]);
    }),
  );
  return told;
}

/** No count starts again: what is done stays done, and nothing is taken back. */
function expectNoRestart(told: Map<number, ViewCount[]>): void {
  expect(told.size).toBeGreaterThan(0);
  for (const counts of told.values()) {
    for (const [at, { share, done }] of counts.entries()) {
      const before = counts[at - 1];
      if (!before) continue;
      expect(share, 'the share that is counted').toBeGreaterThanOrEqual(before.share);
      if (before.done) expect(done, 'a count that was done').toBe(true);
    }
  }
}

test('the four rules hold in a second tab', async ({ page, browser, run }, testInfo) => {
  const program = await run({ files: [fileOf(testInfo, numbered(40))] });
  // In a window of its own: a tab behind another one draws a frame now and then only.
  const other = await (await browser.newContext()).newPage();
  const told = [countsOf(page), countsOf(other)];
  await openPage(page, program);
  await openPage(other, program);
  await filterBy(page, 'level == "error"');
  await filterBy(other, 'n <= 10');
  expect(await matches(page)).toBe(20);
  expect(await matches(other)).toBe(10);
  const counts = async (here: number, there: number) => {
    await expect(count(page)).toHaveText(new RegExp(`^${here} match.* counted in `));
    await expect(count(other)).toHaveText(new RegExp(`^${there} match.* counted in `));
  };

  await test.step('an edit: rules 1 and 2', async () => {
    await editValue(page, record(page, '1'), ['level'], '"info"');
    await expect(stray(record(page, '1'))).toHaveText(editing.noLongerMatches);
    await expect(record(other, '1')).toContainText('"level":"info"');
    await expect(record(other, '1').locator('.bar.edited')).toBeVisible();
    await expect(stray(record(other, '1'))).toHaveCount(0);
    await counts(19, 10);
    // The other way round, and a record that both list.
    await editValue(other, record(other, '3'), ['n'], '300');
    await expect(stray(record(other, '3'))).toHaveText(editing.noLongerMatches);
    await expect(record(page, '3')).toContainText('"n":300');
    await expect(stray(record(page, '3'))).toHaveCount(0);
    await counts(19, 9);
    // One that a list did not show comes in.
    await editValue(other, record(other, '2'), ['level'], '"error"');
    await expect(record(page, '2')).toContainText('"level":"error"');
    await counts(20, 9);
  });

  await test.step('a delete: rule 3', async () => {
    await clickOfLine(page, record(page, '5'), editing.deleteRecord);
    for (const tab of [page, other]) {
      await expect(record(tab, '5')).toHaveClass(/deleted/);
      await expect(stray(record(tab, '5'))).toHaveCount(0);
    }
    await counts(19, 8);
    // It cannot be edited, also not from the other tab.
    await value(record(other, '5'), ['n']).dblclick();
    await expect(toast(other, editing.isDeleted)).toBeVisible();
    await expect(field(other)).toHaveCount(0);
    await record(other, '5').locator('.num').click();
    await other.getByRole('button', { name: editing.restore, exact: true }).click();
    await expect(record(page, '5')).not.toHaveClass(/deleted/);
    await counts(20, 9);
  });

  await test.step('a bulk change: rules 1, 2 and 4', async () => {
    await page.getByRole('button', { name: bulkEdit.bulkEdit }).click();
    await page.getByRole('menuitem', { name: bulkEdit.setField }).click();
    const box = dialog(page, bulkEdit.setTitle);
    await expect(box).toContainText(bulkEdit.affected(20));
    await box.getByRole('combobox', { name: bulkEdit.field }).fill('level');
    await box.getByRole('textbox', { name: bulkEdit.valueAsJson }).fill('"warn"');
    await box.getByRole('button', { name: bulkEdit.add }).click();
    await expect(toast(page, bulkEdit.added)).toBeVisible();
    await counts(0, 9);
    await expect(stray(record(page, '5'))).toHaveText(editing.noLongerMatches);
    await expect(record(other, '5')).toContainText('"level":"warn"');
    // The record that no longer matched is not in the set.
    await expect(record(other, '1')).toContainText('"level":"info"');
    // Undone from the other tab.
    await other.locator('#viewport').focus();
    await other.keyboard.press('ControlOrMeta+z');
    await expect(record(page, '5')).toContainText('"level":"error"');
    await counts(20, 9);
  });

  await test.step('a bulk delete', async () => {
    await other.getByRole('button', { name: bulkEdit.bulkEdit }).click();
    await other.getByRole('menuitem', { name: bulkEdit.deleteMatches }).click();
    const box = dialog(other, bulkEdit.deleteTitle);
    await expect(box).toContainText(bulkEdit.affected(9));
    await box.getByRole('button', { name: bulkEdit.add }).click();
    // In the other list 2, 5, 7 and 9; the third is not below 10 any more.
    await counts(16, 0);
    await expect(record(page, '5')).toHaveClass(/deleted/);
    await expect(record(page, '3')).not.toHaveClass(/deleted/);
    await record(page, '5').locator('.num').click();
    await page.getByRole('button', { name: editing.restore, exact: true }).click();
    await expect(toast(page, editing.deletedInBulk)).toBeVisible();
    await bar(page).getByRole('button', { name: pending.changes }).click();
    const newest = drawer(page).locator('.change').first();
    await expect(newest).toContainText(pending.bulkDelete(9));
    await expect(newest).toContainText('n <= 10');
    await newest.getByRole('button', { name: pending.revertChange }).click();
    await counts(20, 9);
    await expect(record(other, '5')).not.toHaveClass(/deleted/);
  });

  await test.step('what stays listed goes when the filter is applied again', async () => {
    await expect(stray(record(page, '1'))).toHaveText(editing.noLongerMatches);
    await expect(stray(record(other, '3'))).toHaveText(editing.noLongerMatches);
    await page.locator('#query').press('Enter');
    await expect(record(page, '1')).toHaveCount(0);
    // It belongs to the tab.
    await expect(stray(record(other, '3'))).toHaveText(editing.noLongerMatches);
    await other.locator('#pending-discard').click();
    await dialog(other, pending.discardTitle).getByRole('button', { name: pending.discardAll }).click();
    await counts(20, 10);
    await expect(record(page, '1')).toContainText('"level":"error"');
    await expect(other.locator('.stray')).toHaveCount(0);
  });
  for (const tab of told) expectNoRestart(tab);
});

test('an edit in a zoomed list', async ({ page, run }, testInfo) => {
  const items = Array.from({ length: 30 }, (_, at) => `{"sku":"s${at}","price":${at}}`);
  const path = fileOf(testInfo, [`{"id":1,"lines":[${items.join(',')}]}`, '{"id":2,"lines":[]}']);
  await openPage(page, await run({ files: [path] }));
  await record(page, '1').locator('.gut .fold').click();
  const list = rows(page).filter({ hasText: /^\s*"lines": \[/ });
  await clickOfLine(page, list.first(), suggestions.zoomIn);
  // The file, the record, and the list in it.
  await expect(page.locator('#crumbs button')).toHaveCount(3);

  await editValue(page, record(page, '1'), ['price'], '999');
  await expect(record(page, '1').locator('.bar.edited')).toBeVisible();
  await clickOfLine(page, record(page, '2'), editing.deleteRecord);
  await expect(record(page, '2')).toHaveClass(/deleted/);
  await pendingIs(page, 2);

  // What is around it has the same edit, and says so: the member, and the record.
  await page.locator('#viewport').focus();
  await page.keyboard.press('Backspace');
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  await expect(rows(page).filter({ hasText: '"lines"' }).first().locator('.bar.edited')).toBeVisible();
  await expect(rows(page).filter({ hasText: '"id"' }).first().locator('.bar.edited')).toHaveCount(0);
  await page.keyboard.press('Backspace');
  await expect(page.locator('#crumbs button')).toHaveCount(1);
  await expect(record(page, '1').locator('.bar.edited')).toBeVisible();
  await expect(record(page, '2').locator('.bar.edited')).toHaveCount(0);
  await record(page, '1').locator('.num').click();
  await page.keyboard.press('Shift+ArrowRight');
  const price = rows(page).filter({ hasText: '"price": 999' });
  await expect(price.locator('.bar.edited')).toBeVisible();
  // An item is gone from the list, so all of the list has changed, and nothing beside it.
  await expect(rows(page).filter({ hasText: '"sku": "s2"' }).locator('.bar.edited')).toBeVisible();
  await expect(rows(page).filter({ hasText: '"sku": "s1"' })).toHaveCount(0);
  await expect(rows(page).filter({ hasText: '"id": 1' }).locator('.bar')).toHaveCount(0);

  // The drawer leads into the list again.
  await bar(page).getByRole('button', { name: pending.changes }).click();
  await drawer(page).locator('.change-title').last().click();
  await expect(page.locator('#crumbs button')).toHaveCount(3);
  await expect(current(page)).toContainText('"price":999');
  await expect(record(page, '2')).toHaveClass(/deleted/);
});

test('names and values are text', async ({ page, run }, testInfo) => {
  const [script, image] = ['<script>window.mark=1</script>', '<img src=x onerror=window.mark=2>'];
  const turned = 'a\u202Eb';
  const line = JSON.stringify({ [script]: image, [turned]: script, level: 'error' });
  const name = process.platform === 'win32' ? 'plain.jsonl' : `${image}.jsonl`;
  await openPage(page, await run({ files: [fileOf(testInfo, [line, line], name)] }));
  const clean = async () => {
    const injected = await page.evaluate(() => ({
      mark: (window as unknown as { mark?: number }).mark ?? null,
      elements: document.querySelectorAll('body img, body script, body [onerror]').length,
      // The rows show the file as it is, each value on its own. What speaks of it is ours.
      isTurned: [...document.querySelectorAll('dialog, #drawer, .popover, .toast')].some((one) =>
        one.textContent.includes('\u202E'),
      ),
    }));
    expect(injected).toEqual({ mark: null, elements: 0, isTurned: false });
  };
  await editValue(page, record(page, '1'), [script], JSON.stringify(`${image}${turned}`));
  await expect(record(page, '1')).toContainText(image);
  await record(page, '1').locator('.gut .fold').click();
  await clickOfLine(page, rows(page).filter({ hasText: 'onerror' }).first(), editing.renameKey);
  const newKey = page.getByRole('textbox', { name: recordEditor.newKey });
  await newKey.fill(`${script}2`);
  await newKey.press('Enter');
  await expect(rows(page).filter({ hasText: '</script>2' }).first()).toBeVisible();
  await clickOfLine(page, record(page, '2'), editing.duplicateRecord);
  await expect(added(page)).toHaveCount(1);
  await clean();

  await bar(page).getByRole('button', { name: pending.changes }).click();
  await expect(drawer(page).locator('.change')).toHaveCount(3);
  await expect(drawer(page)).toContainText(image);
  await clean();
  await drawer(page).getByRole('button', { name: common.close }).click();
  await filterBy(page, `level != ${JSON.stringify(image)}`);
  expect(await matches(page)).toBe(3);
  await page.getByRole('button', { name: bulkEdit.bulkEdit }).click();
  await page.getByRole('menuitem', { name: bulkEdit.setField }).click();
  const box = dialog(page, bulkEdit.setTitle);
  await box.getByRole('combobox', { name: bulkEdit.field }).fill('level');
  await box.getByRole('textbox', { name: bulkEdit.valueAsJson }).fill(JSON.stringify(image + turned));
  await expect(box.locator('.bulk-sample .after').first()).toContainText(image);
  await clean();
  await box.getByRole('button', { name: bulkEdit.add }).click();
  await expect(toast(page, bulkEdit.added)).toBeVisible();
  await bar(page).getByRole('button', { name: pending.changes }).click();
  await expect(drawer(page).locator('.change').first()).toContainText(image);
  await clean();
  await page.locator('#pending-discard').click();
  // The question names the file.
  await expect(dialog(page, pending.discardTitle)).toContainText(name);
  await clean();
});

test('read-only has nothing to edit with', async ({ page, run }, testInfo) => {
  const lines = numbered(2);
  const path = fileOf(testInfo, lines);
  const program = await run({ files: [path], args: ['--read-only'] });
  await openPage(page, program);
  const actions = page.getByRole('group', { name: records.lineActions });
  await record(page, '1').locator('.num').click();
  await expect(actions.getByRole('button', { name: records.copyValue })).toBeVisible();
  await expect(actions.getByRole('button', { name: editing.edit })).toHaveCount(0);
  await actions.getByRole('button', { name: common.more }).click();
  await expect(page.getByRole('menuitem', { name: records.copyRecord })).toBeVisible();
  for (const name of [
    editing.editRecord,
    editing.renameKey,
    editing.insertAbove,
    editing.insertBelow,
    editing.duplicateRecord,
    editing.deleteRecord,
    editing.restoreRecord,
  ]) {
    await expect(page.getByRole('menuitem', { name })).toHaveCount(0);
  }
  await page.keyboard.press('Escape');

  await value(record(page, '1'), ['n']).dblclick();
  await page.locator('#viewport').focus();
  for (const key of [
    ...['ArrowDown', 'Enter', '.', 'Enter'],
    ...['ControlOrMeta+s', 'ControlOrMeta+z', 'ControlOrMeta+Shift+z', 'ControlOrMeta+y'],
  ]) {
    await page.keyboard.press(key);
  }
  // The list of keys opens after them, so they have been seen.
  await page.keyboard.press('?');
  const help = dialog(page, helpDialog.title);
  await expect(help.getByText(helpDialog.openFiles, { exact: true })).toBeVisible();
  await expect(help.getByText(helpDialog.editValue, { exact: true })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(field(page)).toHaveCount(0);
  await expect(area(page)).toHaveCount(0);
  await expect(bar(page)).toHaveCount(0);

  await filterBy(page, 'level == "error"');
  expect(await matches(page)).toBe(1);
  await expect(page.locator('#bulk-menu')).toBeHidden();
  await expect(count(page)).toBeVisible();

  // Each request by hand. All but the option is right: the ids are those of the view.
  const socket = await connect(page, program);
  const { view } = await socket.got('view.open', {
    file: 1,
    container: [],
    spec: { mode: 'filter', text: 'n > 0' },
  });
  const { records: seen } = await socket.got('view.window', {
    view: view.id,
    ...{ from: { fraction: 0 }, dir: 1, count: 10, inclusive: true },
  });
  const id = seen[0]?.id;
  expect(id).toBeDefined();
  const at = { container: [], id };
  const changes: object[] = [
    { kind: 'set', ...at, path: ['n'], text: '5' },
    { kind: 'rename', ...at, path: ['n'], to: 'm' },
    { kind: 'replace', ...at, text: '{}' },
    { kind: 'insert', container: [], after: id, text: '{}' },
    { kind: 'insert', container: [], after: null, text: '{}' },
    { kind: 'duplicate', ...at },
    { kind: 'delete', ...at },
    { kind: 'bulk', view: view.id, action: { op: 'delete' } },
    { kind: 'bulk', view: view.id, action: { op: 'set', path: 'n', text: '5' } },
  ];
  const requests: [Op, object][] = [
    ...changes.map((change): [Op, object] => ['change.add', { change }]),
    ['change.undo', {}],
    ['change.redo', {}],
    ['change.discard', {}],
    ['change.revert', { seq: 1 }],
    ['save', {}],
    ['save', { force: true }],
    ['save.as', { path: testInfo.outputPath('other.jsonl') }],
    ['save.as', { path, overwrite: true }],
  ];
  for (const [op, fields] of requests) {
    const { code, message } = await socket.ask(op, { file: 1, ...fields });
    expect([op, code, message]).toEqual([op, 'read_only', terminal.readOnly]);
  }
  socket.close();
  expect(readFileSync(path, 'utf8')).toBe(`${lines.join('\n')}\n`);
});

test('a list without a record gets a first one, and a save says what it leaves out', async ({
  page,
  run,
}, testInfo) => {
  const path = testInfo.outputPath('empty.jsonl');
  writeFileSync(path, '');
  const program = await run({ files: [path] });
  await page.goto(program.url);
  await page.getByRole('button', { name: editing.insertRecord }).click();
  await expect(area(page)).toBeFocused();
  await page.keyboard.type('"first": 1');
  await page.keyboard.press('ControlOrMeta+Enter');
  await expect(rows(page)).toHaveCount(1);
  await expect(current(page)).toContainText('{"first":1}');

  // An open record that was not applied is no part of the save.
  await chooseOfLine(page, editing.insertBelow);
  await page.keyboard.type('"second": 2');
  await page.keyboard.press('ControlOrMeta+s');
  await expect(toast(page, pending.savedWithoutDraft)).toBeVisible();
  // The file had no line end, so there is none behind its last record.
  expect(readFileSync(path, 'utf8')).toBe('{"first":1}');
  await expect(area(page)).toHaveValue(/"second": 2/);
  await page.keyboard.press('ControlOrMeta+s');
  // Of this key press, and not of the one before, which has saved a record.
  await expect(toast(page, 'Nothing was saved. First apply the record that you are editing.')).toBeVisible();
  await area(page).press('ControlOrMeta+Enter');
  await pendingIs(page, 1);
  await page.keyboard.press('ControlOrMeta+s');
  await expect(page.locator('.toast').getByText(pending.saved, { exact: true })).toBeVisible();
  expect(readFileSync(path, 'utf8')).toBe('{"first":1}\n{"second":2}');
});
