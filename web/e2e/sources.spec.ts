// The ways to give many files on the command line, and data that is piped in.

import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as layout from '../src/texts/layout.ts';
import { expect, openPage, record, screen, test } from './page.ts';

/** Writes files with one line each, which holds the name. */
function write(folder: string, names: string[]): void {
  for (const name of names) {
    const path = join(folder, name);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, `{"file":"${name}"}\n`);
  }
}

const names = (page: Page) => page.locator('#files .file .name');

test('opens the files of a manifest', async ({ page, run }, testInfo) => {
  const cwd = testInfo.outputPath('files');
  write(cwd, ['list/a.jsonl', 'b.log', 'list/c.jsonl']);
  const entries = ['a.jsonl', { path: '../b.log', as: 'jsonl' }, 'missing.jsonl', 'c.jsonl'];
  writeFileSync(join(cwd, 'list', 'manifest.json'), JSON.stringify(entries));
  const program = await run({ cwd, files: ['--from-file', join('list', 'manifest.json')] });
  await openPage(page, program);
  await expect(names(page)).toHaveText(['a.jsonl', 'b.log', 'c.jsonl']);
  await expect(page.locator('.toast')).toContainText('missing.jsonl');
  await page.getByRole('button', { name: /^b\.log/ }).click();
  await expect(record(page, '1')).toContainText('"b.log"');
});

test('opens the files of a folder', async ({ page, run }, testInfo) => {
  const cwd = testInfo.outputPath('files');
  write(cwd, ['logs/b.jsonl', 'logs/a.jsonl', 'logs/notes.txt', 'logs/old/c.jsonl', 'logs/.git/d.jsonl']);
  const top = await run({ cwd, files: ['--from-dir', 'logs'] });
  await openPage(page, top);
  await expect(names(page)).toHaveText(['a.jsonl', 'b.jsonl']);
  const all = await run({ cwd, files: ['--from-dir', 'logs', '--recursive'] });
  await openPage(page, all);
  await expect(names(page)).toHaveText(['a.jsonl', 'b.jsonl', 'c.jsonl']);
});

test('opens the files of a list', async ({ page, run }, testInfo) => {
  const cwd = testInfo.outputPath('files');
  write(cwd, ['one.jsonl', 'two words.jsonl']);
  // The list has to end before there is a link.
  const started = run({
    cwd,
    files: ['--from-pipe=paths'],
    piped: true,
    text: 'two words.jsonl\r\none.jsonl\n',
  });
  await openPage(page, await started);
  await expect(names(page)).toHaveText(['two words.jsonl', 'one.jsonl']);
  await expect(record(page, '1')).toContainText('"two words.jsonl"');
});

test('shows what is piped in while it arrives', async ({ page, run }) => {
  const program = await run({ files: ['--from-pipe'], piped: true });
  const line = (n: number) => `{"line":${n},"text":"number ${n}"}\n`;
  // Nothing came before the page was there. The file appears by itself.
  await page.goto(program.url);
  await expect(page.locator('#empty')).toBeVisible();
  program.input?.write(line(1) + line(2));
  await expect(record(page, '2')).toContainText('number 2');
  await expect(page.locator('#file-name')).toHaveText('stdin');
  const info = page.locator('#files .file .info');
  await expect(info).toContainText('JSONL · 2 records');
  const before = await screen(page);
  program.input?.write(line(3) + line(4).slice(0, 9));
  await expect(record(page, '3')).toContainText('number 3');
  program.input?.write(line(4).slice(9));
  await expect(record(page, '4')).toContainText('number 4');
  // What was there has not moved.
  expect((await screen(page)).slice(0, before.length)).toEqual(before);
  program.input?.end(line(5));
  await expect(info).toContainText('5 records');
  await expect(page.locator('.banner.disk')).toBeHidden();
});

test('500 files can be used', async ({ page, run }, testInfo) => {
  const cwd = testInfo.outputPath('files');
  const all = Array.from({ length: 500 }, (_, n) => `f${String(n).padStart(3, '0')}.jsonl`);
  write(cwd, all);
  const program = await run({ cwd, files: ['--from-dir', '.', '--yes'] });
  await openPage(page, program);
  await expect(page.locator('#file-count')).toHaveText('500');
  await expect(page.locator('#files .file .info', { hasText: '· 1 record ·' })).toHaveCount(500);
  // The last one is far below, and the fields under the list keep their place.
  await expect(page.locator('#field-search')).toBeInViewport();
  await page.getByRole('button', { name: /^f499\.jsonl/ }).click();
  await expect(record(page, '1')).toContainText('"f499.jsonl"');
  await page.getByRole('button', { name: 'Close f498.jsonl' }).click();
  await expect(names(page)).toHaveCount(499);
  await expect(page.locator('#file-name')).toHaveText('f499.jsonl');
  await program.stop();
  const banner = page.locator('.banner.connection');
  await expect(banner).toContainText('bigjson has stopped', { timeout: 7_000 });
  // It names all the files, and does not cover the records.
  expect((await banner.boundingBox())?.height).toBeLessThan(720 / 2);
});

test('files of a folder are closed and joined by others', async ({ page, run }, testInfo) => {
  const cwd = testInfo.outputPath('files');
  const all = Array.from({ length: 100 }, (_, n) => `f${String(n).padStart(2, '0')}.jsonl`);
  write(join(cwd, 'logs'), all);
  write(cwd, ['more.jsonl']);
  const program = await run({ cwd, files: ['--from-dir', 'logs'] });
  await openPage(page, program);
  await expect(names(page)).toHaveCount(100);

  // One by its button, with the keyboard, and two that are found by name.
  await page.locator('#files .file .close').nth(4).focus();
  await page.keyboard.press('Enter');
  await expect(names(page)).toHaveCount(99);
  const search = page.getByRole('searchbox', { name: layout.findFile });
  await search.fill('F7');
  await expect(names(page).filter({ visible: true })).toHaveCount(10);
  await search.fill('f77');
  await page.getByRole('button', { name: 'Close 1 file', exact: true }).click();
  await search.fill('f78');
  await page.getByRole('button', { name: 'Close 1 file', exact: true }).click();
  await search.fill('');
  await expect(names(page)).toHaveCount(97);

  // One more through the dialog. It becomes active and can be seen in the list.
  await page.locator('#add-file').click();
  await page.getByRole('option', { name: /more\.jsonl/ }).dblclick();
  await expect(record(page, '1')).toContainText('"more.jsonl"');
  await expect(names(page).filter({ hasText: 'more.jsonl' })).toBeInViewport();

  const left = all.filter((name) => !['f04.jsonl', 'f77.jsonl', 'f78.jsonl'].includes(name));
  await expect(names(page)).toHaveText([...left, 'more.jsonl']);
  await page.reload();
  await expect(record(page, '1')).toBeVisible();
  await expect(names(page)).toHaveText([...left, 'more.jsonl']);
});

test('what is piped in can be closed, and a file be dropped beside it', async ({ page, run }, testInfo) => {
  const cwd = testInfo.outputPath('files');
  write(cwd, ['dropped.jsonl']);
  const program = await run({ cwd, files: ['--from-pipe'], piped: true });
  await page.goto(program.url);
  program.input?.write('ready\n');
  await expect(record(page, '1')).toContainText('ready');
  const path = join(cwd, 'dropped.jsonl');
  const file = { content: readFileSync(path, 'utf8'), modified: statSync(path).mtimeMs };
  await page.evaluate(({ content, modified }) => {
    const data = new DataTransfer();
    data.items.add(new File([content], 'dropped.jsonl', { lastModified: modified }));
    for (const type of ['dragenter', 'dragover', 'drop']) {
      window.dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true }));
    }
  }, file);
  await expect(names(page)).toHaveText(['stdin', 'dropped.jsonl']);

  const copies = () => readdirSync(join(testInfo.outputPath('run'), 'data', 'cache', 'copies'));
  // The copy, its name and its lock.
  expect(copies()).toHaveLength(3);
  const close = page.locator('#files .file .close').first();
  await close.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Close stdin?' });
  await expect(dialog).toContainText('bigjson stops reading the piped data');
  await dialog.getByRole('button', { name: common.cancel }).click();
  await expect(names(page)).toHaveCount(2);
  await close.focus();
  await page.keyboard.press('Enter');
  await dialog.getByRole('button', { name: 'Close and delete' }).click();
  await expect(names(page)).toHaveText(['dropped.jsonl']);
  await expect.poll(copies).toEqual([]);
});
