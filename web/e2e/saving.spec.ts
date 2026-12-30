// Save, Save as and what is asked before changes are lost, in the real page on the real
// program. What is in a file afterwards is read by Python or by this process, never by bigjson.

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import {
  appendFileSync,
  closeSync,
  copyFileSync,
  existsSync,
  linkSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
  writeSync,
} from 'node:fs';
import { dirname, join } from 'node:path';
import type { Page } from '@playwright/test';
import * as bulkEdit from '../src/texts/bulk_edit.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import * as recordEditor from '../src/texts/record_editor.ts';
import * as records from '../src/texts/records.ts';
import * as saving from '../src/texts/saving.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import {
  dialog,
  exactTop,
  expect,
  filterBy,
  goTo,
  matches,
  openPage,
  pickSession,
  query,
  record,
  rows,
  savedSessions,
  screen,
  sessionButton,
  test,
  zoomIntoOrders,
} from './page.ts';
import { generate, large } from './program.ts';

const bar = (page: Page) => page.getByRole('group', { name: pending.bar });
const toast = (page: Page, text: string) => page.locator('.toast').filter({ hasText: text });
const actions = (page: Page) => page.getByRole('group', { name: records.lineActions });
const file = (page: Page, name: string) => page.locator('#files .file .open').filter({ hasText: name });

/** Writes another value into a field of a record on the screen, by keyboard and pointer as a user does. */
async function setValue(page: Page, number: string, field: string, text: string): Promise<void> {
  await record(page, number)
    .locator(`[data-path='${JSON.stringify([field])}']`)
    .first()
    .dblclick();
  const input = page.getByRole('textbox', { name: editing.newValue });
  await input.fill(text);
  await input.press('Enter');
  await expect(input).toHaveCount(0);
}

/** An entry of the menu `More` of a record. */
async function pick(page: Page, number: string, label: string): Promise<void> {
  await record(page, number).locator('.num').click();
  await actions(page).getByRole('button', { name: common.more }).click();
  await page.getByRole('menuitem', { name: label }).click();
}

async function isPending(page: Page, count: number): Promise<void> {
  if (count === 0) await expect(bar(page)).toBeHidden();
  else await expect(bar(page)).toContainText(pending.barCount(count));
}

/** `Ctrl S`, and the word that the file is written. */
async function save(page: Page): Promise<void> {
  await page.locator('#viewport').focus();
  await page.keyboard.press('ControlOrMeta+s');
}

async function saved(page: Page): Promise<void> {
  await save(page);
  await expect(toast(page, pending.saved)).toBeVisible();
  await isPending(page, 0);
}

const saveAsDialog = (page: Page) => dialog(page, pending.saveAsTitle);
const pathField = (page: Page) => saveAsDialog(page).getByRole('textbox', { name: pending.path });

/** Types a path into the dialog that is open. */
async function writeAs(page: Page, path: string): Promise<void> {
  await pathField(page).fill(path);
  await saveAsDialog(page).getByRole('button', { name: pending.save, exact: true }).click();
}

/** What bigjson leaves beside a file while it writes, and after a crash. */
const unfinished = (path: string) => readdirSync(dirname(path)).filter((name) => name.endsWith('.tmp'));

/** Runs a few lines of Python with these arguments. It fails when they fail. */
const python = (lines: string, ...args: string[]): string =>
  execFileSync('python3', ['-c', lines, ...args], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });

test('one value, one difference', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('events.jsonl');
  copyFileSync(generate('events.jsonl', { records: 2_000 }), path);
  const before = readFileSync(path);
  await openPage(page, await run({ files: [path] }));
  await setValue(page, '3', 'level', '"changed here"');
  await isPending(page, 1);
  // Nothing is written before Save.
  expect(readFileSync(path).equals(before)).toBe(true);
  await saved(page);

  const after = readFileSync(path);
  const lines = before.toString('latin1').split('\n');
  const line = lines[2] as string;
  lines[2] = line.replace(/"level":( ?)"\w+"/, '"level":$1"changed here"');
  expect(lines[2]).not.toBe(line);
  expect(after.equals(Buffer.from(lines.join('\n'), 'latin1'))).toBe(true);
  expect(unfinished(path)).toEqual([]);
});

/** A new record behind another one, by the editor. */
async function insertBelow(page: Page, number: string, text: string): Promise<void> {
  await pick(page, number, editing.insertBelow);
  const area = page.getByRole('textbox', { name: recordEditor.recordAsJson });
  await area.fill(text);
  await area.press('ControlOrMeta+Enter');
  await expect(area).toHaveCount(0);
}

/** One of every kind of file, with what has to be in it after a change, a delete and an insert. */
interface Kind {
  name: string;
  before: Buffer;
  after: Buffer;
}

const bytes = (...parts: (string | Buffer)[]) => Buffer.concat(parts.map((part) => Buffer.from(part)));

/** Not UTF-8. */
const WILD = Buffer.from([0x7b, 0x22, 0xff, 0xfe, 0x22, 0x3a, 0x31, 0x7d]);

function kinds(): Kind[] {
  const mark = '\ufeff';
  const long = `{"long":"${'x'.repeat(5 * 1024 * 1024)}"}`;
  const pretty = (items: string[]) => `{\n  "of": 1,\n  "items": [\n${items.join(',\n')}\n  ]\n}\n`;
  const item = (n: number | string) => `    {\n      "n": ${n}\n    }`;
  return [
    {
      name: 'odd.jsonl',
      before: bytes(
        mark,
        '{ "n" :1 , "m":[ 1,2 ]}\r\n',
        '{"n":2}\r\n',
        '{broken\r\n',
        WILD,
        '\r\n{"n": 5.00}\r\n',
      ),
      after: bytes(
        mark,
        '{ "n" :10 , "m":[ 1,2 ]}\r\n',
        '{"new":1}\r\n',
        '{broken\r\n',
        WILD,
        '\r\n{"n": 5.00}\r\n',
      ),
    },
    {
      name: 'no-end.jsonl',
      before: bytes('{"n":1}\n{"n":2}\n', long),
      after: bytes('{"n":10}\n{"new":1}\n', long),
    },
    {
      name: 'array.json',
      before: bytes('[ {"n":1}, {"n":2} ,{"n":3}]'),
      after: bytes('[ {"n":10}, {"new":1} ,{"n":3}]'),
    },
    {
      name: 'broken-end.json',
      before: bytes('[\n  {"n":1},\n  {"n":2},\n  {"n":3},\n  {"n": oh no'),
      after: bytes('[\n  {"n":10},\n  {"new":1},\n  {"n":3},\n  {"n": oh no'),
    },
    {
      name: 'pretty.json',
      before: bytes(pretty([item(1), item(2), item(3)])),
      after: bytes(pretty([item(10), '    {\n      "new": 1\n    }', item(3)])),
    },
  ];
}

test('every kind of file is saved', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('files');
  mkdirSync(folder);
  const all = kinds();
  const paths = all.map(({ name, before }) => {
    writeFileSync(join(folder, name), before);
    return join(folder, name);
  });
  await page.goto((await run({ files: paths })).url);
  for (const { name, after } of all) {
    await test.step(name, async () => {
      await file(page, name).click();
      await expect(page.locator('#file-name')).toHaveText(name);
      if (name === 'pretty.json') {
        await rows(page).filter({ hasText: '"items"' }).locator('.num').click();
        await actions(page).getByRole('button', { name: common.more }).click();
        await page.getByRole('menuitem', { name: suggestions.zoomIn }).click();
        await expect(page.locator('#crumbs button')).toHaveCount(2);
      }
      await expect(record(page, '3')).toBeVisible();
      await setValue(page, '1', 'n', '10');
      await insertBelow(page, '1', '{"new":1}');
      await isPending(page, 2);
      await pick(page, '2', editing.deleteRecord);
      await isPending(page, 3);
      await saved(page);
      const now = readFileSync(join(folder, name));
      // Not one byte more: a difference shows its place.
      expect(now.toString('latin1').slice(0, 300)).toBe(after.toString('latin1').slice(0, 300));
      expect(now.equals(after)).toBe(true);
      // The next word "Saved" is that of the next file.
      await expect(toast(page, pending.saved)).toHaveCount(0);
    });
  }
  // What was a document is one, for another reader too.
  const read = 'import json,sys\nprint(json.dumps(json.load(open(sys.argv[1]))))';
  expect(JSON.parse(python(read, join(folder, 'array.json')))).toEqual([{ n: 10 }, { new: 1 }, { n: 3 }]);
  expect(JSON.parse(python(read, join(folder, 'pretty.json')))).toEqual({
    of: 1,
    items: [{ n: 10 }, { new: 1 }, { n: 3 }],
  });
  expect(readdirSync(folder).sort()).toEqual(all.map(({ name }) => name).sort());
});

test('a changed file is not written over', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('a.jsonl');
  writeFileSync(path, '{"n":1}\n{"n":2}\n');
  await openPage(page, await run({ files: [path] }));
  await setValue(page, '1', 'n', '10');
  writeFileSync(path, '{"theirs":true}\n');
  await save(page);
  const refusal = dialog(page, pending.notSaved('a.jsonl'));
  await expect(refusal).toBeVisible();
  // The bytes of before are gone: a copy would be damaged.
  await expect(refusal.getByRole('button', { name: pending.saveAs })).toHaveCount(0);
  expect(readFileSync(path, 'utf8')).toBe('{"theirs":true}\n');
  // What was changed can still be kept.
  const download = page.waitForEvent('download');
  await refusal.getByRole('button', { name: pending.exportChanges }).click();
  const kept = testInfo.outputPath('kept.json');
  await (await download).saveAs(kept);
  expect(python('import json,sys\nprint(json.dumps(json.load(open(sys.argv[1]))))', kept)).toContain('10');
  await isPending(page, 1);
  await expect(page.locator('.banner.disk')).toContainText(pending.cannotBeApplied);
});

test('a file that was deleted or replaced can be saved elsewhere', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('a.jsonl');
  const other = testInfo.outputPath('b.jsonl');
  writeFileSync(path, '{"n":1}\n{"n":2}\n');
  await openPage(page, await run({ files: [path] }));
  await setValue(page, '1', 'n', '10');
  writeFileSync(other, '{"theirs":true}\n');
  renameSync(other, path);
  await save(page);
  const refusal = dialog(page, pending.notSaved('a.jsonl'));
  await refusal.getByRole('button', { name: pending.saveAs }).click();
  await writeAs(page, other);
  await expect(toast(page, pending.savedAs('b.jsonl'))).toBeVisible();
  expect(readFileSync(other, 'utf8')).toBe('{"n":10}\n{"n":2}\n');
  expect(readFileSync(path, 'utf8')).toBe('{"theirs":true}\n');
});

test('each refusal leads to Save as', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('files');
  mkdirSync(folder);
  const path = join(folder, 'a.jsonl');
  const taken = join(folder, 'taken.jsonl');
  const open = join(folder, 'open.jsonl');
  const before = '{"n":1}\n{"n":2}\n';
  for (const each of [path, taken, open]) writeFileSync(each, before);
  linkSync(path, join(folder, 'second-name.jsonl'));
  // Another program is at work with this one.
  const lock = join(folder, 'locked.jsonl');
  writeFileSync(lock, 'theirs\n');
  const locker = spawn('python3', [
    ...[
      '-c',
      'import fcntl,sys\nf=open(sys.argv[1])\nfcntl.flock(f,fcntl.LOCK_EX)\nprint("held",flush=True)\nsys.stdin.read()',
    ],
    lock,
  ]);
  try {
    await new Promise<void>((resolve, reject) => {
      locker.stdout.once('data', () => resolve());
      locker.once('close', () => reject(new Error('no lock')));
    });
    const program = await run({ files: [path, open], args: ['--root', testInfo.outputPath('.')] });
    await openPage(page, program);
    await file(page, 'a.jsonl').click();
    await setValue(page, '1', 'n', '10');
    await save(page);
    const box = saveAsDialog(page);
    await expect(box).toContainText(saving.hasNames(2));
    await isPending(page, 1);

    // Each reason stands in the dialog, and what was typed stays.
    const problem = box.getByRole('alert');
    const refused = async (to: string, why: string | RegExp) => {
      await writeAs(page, to);
      await expect(problem).toHaveText(why);
      await expect(pathField(page)).toHaveValue(to);
      await expect(pathField(page)).toBeEnabled();
    };
    await refused(path, saving.ownName);
    await refused(open, saving.targetIsOpen('open.jsonl'));
    await refused('/elsewhere.jsonl', /--root/);
    await refused(join(program.data, 'key'), saving.targetInOwnFolder);
    await refused(lock, saving.locked);
    await refused(join(folder, 'no/such/folder.jsonl'), /folder/);
    await refused(taken, pending.replaceFile('taken.jsonl'));
    expect(readFileSync(taken, 'utf8')).toBe(before);
    expect(readFileSync(lock, 'utf8')).toBe('theirs\n');
    await box.getByRole('button', { name: pending.replace }).click();
    await expect(toast(page, pending.savedAs('taken.jsonl'))).toBeVisible();
    expect(readFileSync(taken, 'utf8')).toBe('{"n":10}\n{"n":2}\n');
    expect(readFileSync(path, 'utf8')).toBe(before);
    await expect(page.locator('#file-name')).toHaveText('taken.jsonl');
    await isPending(page, 0);
    // It is an own file now: Save writes into it.
    await setValue(page, '2', 'n', '20');
    await saved(page);
    expect(readFileSync(taken, 'utf8')).toBe('{"n":10}\n{"n":20}\n');
  } finally {
    locker.kill('SIGKILL');
  }
});

test('a full disk leads to Save as', async ({ page, run }, testInfo) => {
  const small = testInfo.outputPath('small');
  mkdirSync(small);
  const isMounted = spawnSync('mount', ['-t', 'tmpfs', '-o', 'size=3m', 'none', small]).status === 0;
  test.skip(!isMounted, 'Only root can mount a small disk.');
  try {
    const line = `{"n":1,"text":"${'x'.repeat(1_000)}"}\n`;
    const content = line.repeat(2_000);
    writeFileSync(join(small, 'full.jsonl'), content);
    const program = await run({ files: [join(small, 'full.jsonl')] });
    await openPage(page, program);
    await setValue(page, '1', 'n', '10');
    await save(page);
    await expect(saveAsDialog(page)).toContainText(
      /^.*Saving needs about [\d.]+ MB, and [\d.]+ [KM]B are free/,
    );
    await writeAs(page, join(small, 'other.jsonl'));
    await expect(saveAsDialog(page).getByRole('alert')).toHaveText(/Saving needs about/);
    const room = testInfo.outputPath('room.jsonl');
    await writeAs(page, room);
    await expect(toast(page, pending.savedAs('room.jsonl'))).toBeVisible();
    expect(readFileSync(room, 'utf8')).toBe(content.replace('"n":1', '"n":10'));
    expect(readFileSync(join(small, 'full.jsonl'), 'utf8')).toBe(content);
    expect(readdirSync(small)).toEqual(['full.jsonl']);
    await program.stop();
  } finally {
    spawnSync('umount', ['-l', small]);
  }
});

test('piped data is saved elsewhere, and what is lost by it is said', async ({ page, run }, testInfo) => {
  const program = await run({ files: ['--from-pipe'], piped: true });
  await page.goto(program.url);
  program.input?.write('{"n":1}\n{"n":2}\n');
  await expect(record(page, '2')).toBeVisible();
  await setValue(page, '1', 'n', '10');
  await save(page);
  await expect(saveAsDialog(page)).toContainText(saving.copyArriving);
  await expect(saveAsDialog(page)).toContainText(pending.endsReading);
  const path = testInfo.outputPath('kept.jsonl');
  await writeAs(page, path);
  await expect(page.locator('#file-name')).toHaveText('kept.jsonl');
  // The banner speaks of the piped data and not of the new file.
  await expect(page.locator('.banner.late')).toContainText(pending.lateChanges('stdin'));
  program.input?.write('{"n":3}\n');
  program.input?.end();
  expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":2}\n');
  await program.stop();

  const second = await run({ files: ['--from-pipe'], piped: true, text: '{"n":1}\n{"n":2}\n' });
  await openPage(page, second);
  await setValue(page, '1', 'n', '11');
  await expect(async () => {
    await save(page);
    await expect(saveAsDialog(page)).toContainText(pending.deletesCopy, { timeout: 2_000 });
  }).toPass();
  await writeAs(page, testInfo.outputPath('ended.jsonl'));
  await expect(page.locator('#file-name')).toHaveText('ended.jsonl');
  expect(readFileSync(testInfo.outputPath('ended.jsonl'), 'utf8')).toBe('{"n":11}\n{"n":2}\n');
  await expect(page.locator('.banner.late')).toBeHidden();
});

test('another program still writes', async ({ page, context, run }, testInfo) => {
  const path = testInfo.outputPath('log.jsonl');
  writeFileSync(path, '{"n":1}\n{"n":2}\n');
  // It holds the file open, as a logger does.
  const theirs = openSync(path, 'a');
  try {
    const program = await run({ files: [path] });
    const other = await context.newPage();
    for (const tab of [page, other]) await openPage(tab, program);
    await setValue(page, '1', 'n', '10');
    writeSync(theirs, '{"n":3}\n');
    await expect(record(page, '3')).toBeVisible();
    // It has grown, so the user is asked. With a yes the lines of until then are in the file.
    await save(page);
    const question = dialog(page, pending.saveAnywayTitle('log.jsonl'));
    await expect(question).toContainText(saving.stillGrowing('log.jsonl'));
    expect(readFileSync(path, 'utf8')).toBe('{"n":1}\n{"n":2}\n{"n":3}\n');
    await question.getByRole('button', { name: pending.saveAnyway }).click();
    await expect(toast(page, pending.saved)).toBeVisible();
    writeSync(theirs, '{"n":4}\n');
    for (const tab of [page, other]) {
      await expect(tab.locator('.banner.late')).toContainText(pending.lateChanges('log.jsonl'), {
        timeout: 30_000,
      });
    }
    expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":2}\n{"n":3}\n');

    // Each tab closes its own. After the next save it is said once more, also when the file is
    // closed before anybody has looked.
    await page.locator('.banner.late').getByRole('button', { name: common.close }).click();
    await expect(page.locator('.banner.late')).toBeHidden();
    await expect(other.locator('.banner.late')).toBeVisible();
    const again = openSync(path, 'a');
    await setValue(page, '2', 'n', '20');
    await saved(page);
    writeSync(again, '{"n":5}\n');
    closeSync(again);
    await page.locator('#files').getByRole('button', { name: 'Close log.jsonl' }).click();
    await expect(file(page, 'log.jsonl')).toHaveCount(0);
    for (const tab of [page, other]) {
      await expect(tab.locator('.banner.late')).toContainText(pending.lateChanges('log.jsonl'));
    }
    expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":20}\n{"n":3}\n');
  } finally {
    closeSync(theirs);
  }
});

// ----------------------------------------------- what runs beside a save

interface Held {
  release(): Promise<void>;
}

/**
 * Holds the next save of this file, until it is let go: the save opens the file for writing before
 * it writes, and a lease of another process makes that wait. Only Linux has leases.
 */
async function hold(path: string): Promise<Held> {
  const lines = [
    'import fcntl,signal,sys',
    'signal.signal(signal.SIGIO, signal.SIG_IGN)',
    'f=open(sys.argv[1])',
    'fcntl.fcntl(f, fcntl.F_SETLEASE, fcntl.F_RDLCK)',
    'print("held",flush=True)',
    'sys.stdin.read()',
  ];
  const child = spawn('python3', ['-c', lines.join('\n'), path], { stdio: ['pipe', 'pipe', 'inherit'] });
  const ended = new Promise<void>((resolve) => child.once('close', () => resolve()));
  await new Promise<void>((resolve, reject) => {
    child.stdout.once('data', () => resolve());
    void ended.then(() => reject(new Error('no lease')));
  });
  return {
    async release() {
      child.stdin.end();
      await ended;
    },
  };
}

const LINUX_ONLY = 'Only Linux has leases, which hold a save.';

/** A tab shows that a save runs. */
const isWriting = (page: Page) => expect(bar(page)).toContainText(pending.writing(0));

const THREE = '{"n":1}\n{"n":2}\n{"n":3}\n';

test('a switch while a save runs', async ({ page, context, run }, testInfo) => {
  test.skip(process.platform !== 'linux', LINUX_ONLY);
  const folder = testInfo.outputPath('files');
  mkdirSync(folder);
  const path = join(folder, 'a.jsonl');
  const other = join(folder, 'b.jsonl');
  writeFileSync(path, THREE);
  writeFileSync(other, '{"other":1}\n{"other":2}\n');
  await (await run({ args: ['--session', 'other'], files: [other] })).stop();
  const program = await run({ args: ['--session', 'work'], files: [path] });
  const second = await context.newPage();
  for (const tab of [page, second]) await openPage(tab, program);
  await setValue(page, '1', 'n', '10');

  for (const isYes of [false, true]) {
    await test.step(isYes ? 'yes' : 'no', async () => {
      if (isYes) await setValue(page, '2', 'n', '20');
      const before = readFileSync(path, 'utf8');
      const held = await hold(path);
      await save(page);
      for (const tab of [page, second]) await isWriting(tab);
      // The other tab wants to go somewhere else.
      await pickSession(second, 'other');
      const question = dialog(second, pending.switchWhileSaving);
      await expect(question).toContainText('a.jsonl is being saved. Stop the save');
      expect(readFileSync(path, 'utf8')).toBe(before);
      if (!isYes) {
        await question.getByRole('button', { name: common.cancel }).click();
        await held.release();
        await expect(toast(page, pending.saved)).toBeVisible();
        for (const tab of [page, second]) await isPending(tab, 0);
        expect(readFileSync(path, 'utf8')).toBe(before.replace('"n":1}', '"n":10}'));
        await expect(sessionButton(second)).toContainText('work');
        await expect(toast(page, pending.saved)).toHaveCount(0);
        return;
      }
      await question.getByRole('button', { name: pending.stopAndSwitch }).click();
      await held.release();
      for (const tab of [page, second]) {
        await expect(sessionButton(tab)).toContainText('other');
        await expect(record(tab, '1')).toContainText('"other"');
      }
      // Who was saving hears of it, and nothing of a save that is done. The file is the old one.
      await expect(toast(page, pending.closedWhileSaving('a.jsonl'))).toBeVisible();
      await expect(toast(second, pending.closedWhileSaving('a.jsonl'))).toHaveCount(0);
      await expect(toast(page, pending.saved)).toHaveCount(0);
      expect(readFileSync(path, 'utf8')).toBe(before);
    });
  }
  await expect.poll(() => readdirSync(folder).sort()).toEqual(['a.jsonl', 'b.jsonl']);
});

test('a close, a reload and a second save while a save runs', async ({ page, context, run }, testInfo) => {
  test.skip(process.platform !== 'linux', LINUX_ONLY);
  const folder = testInfo.outputPath('files');
  mkdirSync(folder);
  const path = join(folder, 'a.jsonl');
  writeFileSync(path, THREE);
  const program = await run({ files: [path] });
  const second = await context.newPage();
  for (const tab of [page, second]) await openPage(tab, program);
  await setValue(page, '1', 'n', '10');
  const held = await hold(path);
  await save(page);
  for (const tab of [page, second]) await isWriting(tab);

  // The file cannot go meanwhile, and nobody is asked about changes that are being saved.
  await second.locator('#files').getByRole('button', { name: 'Close a.jsonl' }).click();
  await expect(toast(second, editing.waitForSave)).toBeVisible();
  await expect(file(second, 'a.jsonl')).toBeVisible();
  // Nor can it be changed.
  await record(second, '2').locator(`[data-path='["n"]']`).first().dblclick();
  await expect(second.locator('#pending-text')).toContainText(pending.writing(0));

  // The browser asks before the page is left. With a no nothing happens, and with a yes the save
  // goes on without its tab.
  const asked = page.waitForEvent('dialog');
  const reload = page.evaluate(() => location.reload()).catch(() => {});
  const question = await asked;
  expect(question.type()).toBe('beforeunload');
  await question.dismiss();
  await reload;
  await isWriting(page);
  page.once('dialog', (again) => void again.accept());
  await page.reload();
  await expect(record(page, '1')).toBeVisible();
  expect(readFileSync(path, 'utf8')).toBe(THREE);
  await held.release();
  for (const tab of [page, second]) {
    await isPending(tab, 0);
    await expect(record(tab, '1')).toContainText('10');
  }
  expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":2}\n{"n":3}\n');
  expect(readdirSync(folder)).toEqual(['a.jsonl']);

  // The tab that saves is closed.
  await setValue(page, '2', 'n', '20');
  const again = await hold(path);
  await save(page);
  for (const tab of [page, second]) await isWriting(tab);
  await page.close();
  await again.release();
  await isPending(second, 0);
  await expect(record(second, '2')).toContainText('20');
  expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":20}\n{"n":3}\n');
});

test('a save can be stopped', async ({ page, run }, testInfo) => {
  test.skip(process.platform !== 'linux', LINUX_ONLY);
  const path = testInfo.outputPath('a.jsonl');
  writeFileSync(path, THREE);
  await openPage(page, await run({ files: [path] }));
  await setValue(page, '1', 'n', '10');
  const held = await hold(path);
  await save(page);
  await isWriting(page);
  await bar(page).getByRole('button', { name: pending.stopSaving }).click();
  await held.release();
  await isPending(page, 1);
  expect(readFileSync(path, 'utf8')).toBe(THREE);
  expect(unfinished(path)).toEqual([]);
  await saved(page);
  expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":2}\n{"n":3}\n');
});

test('the terminal asks', async ({ page, run }, testInfo) => {
  test.skip(process.platform === 'win32', 'There is no interrupt to send.');
  const path = testInfo.outputPath('a.jsonl');
  writeFileSync(path, THREE);
  const program = await run({ files: [path] });
  await openPage(page, program);
  await setValue(page, '1', 'n', '10');
  await isPending(page, 1);
  program.interrupt();
  const question = 'a.jsonl has pending changes. Press Ctrl+C again to end bigjson without saving them';
  await expect.poll(() => program.said()).toContain(question);
  // It runs: the page can still save, and then one interrupt is enough.
  await saved(page);
  await page.waitForTimeout(600); // two interrupts within half a second are one
  program.interrupt();
  await program.ended;
  expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":2}\n{"n":3}\n');

  const second = await run({ files: [path] });
  await openPage(page, second);
  await setValue(page, '1', 'n', '11');
  await isPending(page, 1);
  second.interrupt();
  await expect.poll(() => second.said()).toContain(question);
  await page.waitForTimeout(1_000);
  second.interrupt();
  await second.ended;
  expect(readFileSync(path, 'utf8')).toBe('{"n":10}\n{"n":2}\n{"n":3}\n');
});

// ------------------------------------------------------ dialogs and exports

const exportDialog = (page: Page) =>
  page.getByRole('dialog', { name: new RegExp(`^(${exportTexts.title}|${exportTexts.titleMatching})$`) });
const exportPreview = (page: Page) => exportDialog(page).getByRole('region', { name: exportTexts.preview });
/** The word at the end of an export. */
const exported = (page: Page, count: number) =>
  expect(page.locator('.toast').filter({ hasText: exportTexts.exported(count) }));

async function openExport(page: Page): Promise<void> {
  await page.getByRole('button', { name: layout.exportButton }).click();
  await expect(exportDialog(page)).toBeVisible();
}

async function exportTo(page: Page, path: string): Promise<void> {
  await exportDialog(page).getByRole('textbox', { name: exportTexts.writeTo }).fill(path);
  await exportDialog(page).getByRole('button', { name: exportTexts.doExport, exact: true }).click();
}

test('dialogs with a preview over a save', async ({ page, context, run }, testInfo) => {
  test.skip(process.platform !== 'linux', LINUX_ONLY);
  const path = testInfo.outputPath('a.jsonl');
  const line = (n: number, level: string) => `{"n":${n},"level":"${level}"}\n`;
  const levels = ['error', 'info', 'error', 'info', 'error'];
  writeFileSync(path, levels.map((level, at) => line(at + 1, level)).join(''));
  const program = await run({ files: [path] });
  const [bulk, exporter] = [await context.newPage(), await context.newPage()];
  for (const tab of [page, bulk, exporter]) await openPage(tab, program);

  for (const tab of [bulk, exporter]) {
    await filterBy(tab, 'level == "error"');
    expect(await matches(tab)).toBe(3);
  }
  await bulk.locator('#bulk-menu').click();
  await bulk.getByRole('menuitem', { name: bulkEdit.setField }).click();
  const form = dialog(bulk, bulkEdit.setTitle);
  await form.locator('input').nth(0).fill('level');
  await form.locator('input').nth(1).fill('"seen"');
  await expect(form.locator('.bulk-sample')).toHaveCount(3);
  const add = form.getByRole('button', { name: bulkEdit.add });
  await expect(add).toBeEnabled();
  await openExport(exporter);
  await expect(exportPreview(exporter)).toContainText('"n":5');

  // One match goes, and one record above the others.
  await setValue(page, '3', 'level', '"info"');
  await pick(page, '2', editing.deleteRecord);
  await isPending(page, 2);
  const held = await hold(path);
  await save(page);
  for (const tab of [page, bulk, exporter]) await isWriting(tab);
  await expect(form.getByRole('alert')).toHaveText(editing.waitForSave);
  await expect(add).toBeDisabled();
  await held.release();
  await expect(toast(page, pending.saved)).toBeVisible();
  const now = [line(1, 'error'), line(3, 'info'), line(4, 'info'), line(5, 'error')];
  expect(readFileSync(path, 'utf8')).toBe(now.join(''));

  // Both dialogs spoke of the records of before. Each tab says why its dialog went, and the next
  // one has the records of the saved file.
  for (const [tab, box] of [
    [bulk, form],
    [exporter, exportDialog(exporter)],
  ] as const) {
    await expect(box).toHaveCount(0);
    await expect(toast(tab, pending.dialogClosed)).toBeVisible();
  }
  await openExport(exporter);
  await expect(exportPreview(exporter)).toContainText('"n":5');
  await expect(exportPreview(exporter)).not.toContainText('"n":3');
  const out = testInfo.outputPath('out.jsonl');
  await exportTo(exporter, out);
  await exported(exporter, 2).toBeVisible();
  expect(readFileSync(out, 'utf8')).toBe(line(1, 'error') + line(5, 'error'));

  await bulk.locator('#bulk-menu').click();
  await bulk.getByRole('menuitem', { name: bulkEdit.setField }).click();
  await form.locator('input').nth(0).fill('level');
  await form.locator('input').nth(1).fill('"seen"');
  await expect(form.locator('.count-line')).toHaveText(bulkEdit.affected(2));
  await expect(form.locator('.bulk-sample')).toHaveCount(2);
  await add.click();
  await expect(form).toHaveCount(0);
  await isPending(page, 1);
  await expect(toast(page, pending.saved)).toHaveCount(0);
  await saved(page);
  expect(readFileSync(path, 'utf8')).toBe(now.join('').replaceAll('"error"', '"seen"'));
});

/** Slow, so that an export of a large file with it still runs when that is saved. */
const SLOW =
  '$.map(r => ({level: r.level, n: JSON.stringify(r).split("").map(c => c.toUpperCase()).length}))';

test('an export and a save', async ({ page, context, run }, testInfo) => {
  test.setTimeout(300_000);
  const path = testInfo.outputPath('large.jsonl');
  copyFileSync(large(), path);
  const program = await run({ files: [path] });
  const exporter = await context.newPage();
  for (const tab of [page, exporter]) await openPage(tab, program);
  await setValue(page, '1', 'level', '"before"');
  await isPending(page, 1);

  await exporter.bringToFront();
  await openExport(exporter);
  await exportDialog(exporter).getByRole('combobox', { name: 'Query' }).fill(SLOW);
  const out = testInfo.outputPath('out.jsonl');
  await exportTo(exporter, out);
  const runs = async () => {
    await expect(exportDialog(exporter)).toContainText(exportTexts.exporting);
    expect(existsSync(out)).toBe(false);
  };
  await runs();
  await page.bringToFront();
  await setValue(page, '2', 'level', '"after"');
  await isPending(page, 2);
  await saved(page);
  await runs();
  await setValue(page, '3', 'level', '"elsewhere"');
  await isPending(page, 1);
  // Save as is offered when Save cannot do it: a second name is such a reason.
  linkSync(path, testInfo.outputPath('second-name.jsonl'));
  await save(page);
  const elsewhere = testInfo.outputPath('elsewhere.jsonl');
  await writeAs(page, elsewhere);
  await expect(toast(page, pending.savedAs('elsewhere.jsonl'))).toBeVisible();
  await runs();

  const [first, second, third] = levels(large());
  expect(first).not.toBe('before');
  expect(levels(path)).toEqual(['before', 'after', third]);
  expect(levels(elsewhere)).toEqual(['before', 'after', 'elsewhere']);
  // The bytes behind are untouched in both.
  for (const each of [path, elsewhere]) python(SAME_BEHIND_THREE, large(), each);
  // The export has all records, in the state in which it began.
  await expect(exportDialog(exporter)).toHaveCount(0, { timeout: 200_000 });
  await expect(exporter.locator('.toast').filter({ hasText: / to .*out\.jsonl/ })).toBeVisible();
  expect(levels(out)).toEqual(['before', second, third]);
  python(ALL_RECORDS, large(), out);

  // No export takes the place of the file that is open now.
  await openExport(page);
  await exportTo(page, elsewhere);
  await expect(exportDialog(page).getByRole('alert')).toHaveText(saving.targetIsOpen('elsewhere.jsonl'));
  expect(levels(elsewhere)).toEqual(['before', 'after', 'elsewhere']);
});

test('what ends an export is said', async ({ page, context, run }, testInfo) => {
  test.setTimeout(300_000);
  const path = testInfo.outputPath('orders.json');
  copyFileSync(generate('orders.json', { dataset: 'orders', records: 200_000 }), path);
  const program = await run({ files: [path] });
  const exporter = await context.newPage();
  for (const tab of [page, exporter]) await tab.goto(program.url);
  await zoomIntoOrders(exporter);
  const out = testInfo.outputPath('out.jsonl');
  const begin = async () => {
    await exporter.bringToFront();
    await openExport(exporter);
    await exportDialog(exporter).getByRole('combobox', { name: 'Query' }).fill(SLOW);
    await exportTo(exporter, out);
    await expect(exportDialog(exporter)).toContainText(exportTexts.exporting);
    await page.bringToFront();
  };
  // Another tab deletes the list that is exported, and saves. The export goes on with what it has.
  await begin();
  await rows(page).filter({ hasText: '"orders"' }).locator('.num').click();
  await actions(page).getByRole('button', { name: common.more }).click();
  await page.getByRole('menuitem', { name: editing.deleteRecord }).click();
  await isPending(page, 1);
  await saved(page);
  await expect(exportDialog(exporter)).toContainText(exportTexts.exporting);
  await expect(exportDialog(exporter)).toHaveCount(0, { timeout: 200_000 });
  await expect(toast(exporter, exportTexts.exported(200_000))).toBeVisible();
  expect(python('import sys\nprint(sum(1 for _ in open(sys.argv[1])))', out)).toBe('200000\n');
  rmSync(out);

  // It reads the file again: that ends the export, and it is said.
  copyFileSync(generate('orders.json', { dataset: 'orders', records: 200_000 }), path);
  await page.getByRole('button', { name: 'Reload', exact: true }).click();
  await expect(rows(page).filter({ hasText: '"orders"' })).toBeVisible();
  await exporter.bringToFront();
  await zoomIntoOrders(exporter);
  await begin();
  appendFileSync(path, ' \n');
  await page.getByRole('button', { name: 'Reload', exact: true }).click();
  await expect(toast(exporter, pending.exportStopped)).toBeVisible();
  await expect(exportDialog(exporter)).toHaveCount(0);
  await expect.poll(() => existsSync(out) || unfinished(out).length > 0).toBe(false);
});

/** The field `level` of the first three lines. */
const levels = (path: string): string[] =>
  JSON.parse(
    python(
      'import json,sys,itertools\n' +
        'print(json.dumps([json.loads(l)["level"] for l in itertools.islice(open(sys.argv[1]),3)]))',
      path,
    ),
  ) as string[];

/** Fails unless the second file has the level of each good line of the first, from the second one on. */
const ALL_RECORDS = [
  'import json,sys,itertools',
  'def good():',
  '  for l in open(sys.argv[1],encoding="utf-8",errors="replace"):',
  '    try: yield json.loads(l).get("level")',
  '    except ValueError: pass',
  'pairs=itertools.zip_longest(good(),(json.loads(l).get("level") for l in open(sys.argv[2])))',
  'next(pairs)',
  'assert all(a==b for a,b in pairs)',
].join('\n');

/** Fails unless both files have the same bytes behind their first three lines. */
const SAME_BEHIND_THREE = [
  'import sys',
  'a,b=[open(p,"rb") for p in sys.argv[1:]]',
  'for f in (a,b):',
  '  for _ in range(3): f.readline()',
  'while True:',
  '  x,y=a.read(1<<20),b.read(1<<20)',
  '  assert x==y',
  '  if not x: break',
].join('\n');

test('a kill while saving', async ({ page, run }, testInfo) => {
  test.setTimeout(300_000);
  const folder = testInfo.outputPath('files');
  mkdirSync(folder);
  const path = join(folder, 'large.jsonl');
  copyFileSync(large(), path);
  const { size } = statSync(path);
  const program = await run({ files: [path] });
  await openPage(page, program);
  await setValue(page, '1', 'level', '"killed"');
  await isPending(page, 1);
  await save(page);
  // In the middle of the writing.
  const deadline = Date.now() + 20_000;
  for (;;) {
    const [name] = unfinished(path);
    const written =
      name === undefined ? 0 : (statSync(join(folder, name), { throwIfNoEntry: false })?.size ?? 0);
    if (written > 0) {
      expect(written).toBeLessThan(size);
      break;
    }
    if (Date.now() > deadline) throw new Error('nothing was written');
  }
  await program.kill();
  // The old file, whole, and one half-written beside it.
  expect(unfinished(path)).toHaveLength(1);
  python(SAME, large(), path);
  await expect(page.locator('.banner.connection')).toBeVisible();

  const again = await run({ files: [path] });
  await openPage(page, again);
  await setValue(page, '1', 'level', '"saved"');
  await isPending(page, 1);
  await saved(page);
  expect(readdirSync(folder)).toEqual(['large.jsonl']);
  python(SAME_BEHIND_THREE, large(), path);
  expect(python('import json,sys\nprint(json.loads(open(sys.argv[1]).readline())["level"])', path)).toBe(
    'saved\n',
  );
});

const SAME = 'import filecmp,sys\nassert filecmp.cmp(sys.argv[1],sys.argv[2],shallow=False)';

// ----------------------------------------------- what is there again after a save

/**
 * What the rows on the screen show, without the numbers of the records. The last ones are left out:
 * the records get the place of the bar when nothing is pending any more.
 */
async function content(page: Page): Promise<string[]> {
  return (await screen(page)).slice(0, 15).map((text) => text.replace(/^[\d,]+/, ''));
}

test('the place stays', async ({ page, context, run }, testInfo) => {
  const path = testInfo.outputPath('events.jsonl');
  copyFileSync(generate('events.jsonl', { records: 100_000 }), path);
  const program = await run({ files: [path] });
  const second = await context.newPage();
  for (const tab of [page, second]) await openPage(tab, program);
  await setValue(page, '2', 'level', '"changed"');
  await pick(page, '1', editing.deleteRecord);
  await isPending(page, 2);

  await second.bringToFront();
  await filterBy(second, 'level == "error"');
  const found = await matches(second);
  await goTo(second, '50%');
  await expect.poll(() => exactTop(second)).toBeGreaterThan(40_000);
  const [filtered, topOfFiltered] = [await content(second), await exactTop(second)];
  await page.bringToFront();
  await goTo(page, '50%');
  await expect.poll(() => exactTop(page)).toBeGreaterThan(40_000);
  // One record is open in lines.
  const before = await content(page);
  await rows(page).nth(12).locator('.fold').first().click();
  await expect.poll(() => content(page)).not.toEqual(before);
  const [unfolded, top] = [await content(page), await exactTop(page)];

  await saved(page);
  await expect.poll(() => content(page)).toEqual(unfolded);
  expect(await exactTop(page)).toBe(top - 1);
  await second.bringToFront();
  await expect.poll(() => content(second)).toEqual(filtered);
  expect(await exactTop(second)).toBe(topOfFiltered - 1);
  await expect(query(second)).toHaveValue('level == "error"');
  expect([found, found - 1]).toContain(await matches(second));
});

const STAGE = 'level == "error"';

for (const way of ['save', 'save as'] as const) {
  test(`a session comes back after a ${way}`, async ({ page, run }, testInfo) => {
    test.setTimeout(180_000);
    const path = testInfo.outputPath('large.jsonl');
    copyFileSync(large(), path);
    const args = ['--session', 'work'];
    const program = await run({ args, files: [path] });
    await openPage(page, program);
    await expect(page.locator('#files .file .info').first()).toHaveText(/^JSONL · [\d,]+ records/);
    await page.locator('#viewport').focus();
    await page.keyboard.press('i');
    await page.getByRole('combobox', { name: 'Field to index' }).fill('level');
    await page.keyboard.press('Enter');
    const isIndexed = async () => {
      const state = page.locator('#drawer .idx-row').filter({ hasText: 'level' }).locator('.idx-state');
      await expect(state).toHaveText(/^ready · /);
    };
    await isIndexed();
    await page.keyboard.press('Escape');

    await setValue(page, '2', 'level', '"error"');
    await pick(page, '1', editing.deleteRecord);
    await isPending(page, 2);
    await query(page).fill(STAGE);
    await page.getByRole('button', { name: layout.nextStage }).click();
    const shownStage = page.locator('#stages-panel [aria-current="true"] .label');
    await expect(shownStage).toHaveText(STAGE);
    // A session keeps what a stage shows, and the filter of the bar only where no stage is shown.
    const [stage, filter] = way === 'save' ? [STAGE, ''] : [filterBar.allRecords, 'status == 500'];
    if (filter) {
      await page.getByRole('treeitem', { name: filterBar.allRecords }).click();
      await filterBy(page, filter);
    }
    const found = await matches(page);
    expect(found).toBeGreaterThan(100);
    await goTo(page, '50%');
    await expect.poll(() => exactTop(page)).toBeGreaterThan(10_000);
    const [shown, top] = [await content(page), await exactTop(page)];

    await expect
      .poll(() => savedSessions(program).get('work')?.view.places[0]?.fraction)
      .toBeGreaterThan(0.4);
    const placeOf = () => savedSessions(program).get('work')?.view.places[0];
    const before = JSON.stringify(placeOf()?.anchor);
    let name = 'large.jsonl';
    if (way === 'save') {
      await saved(page);
    } else {
      // Save cannot do it with a second name, and offers Save as.
      linkSync(path, testInfo.outputPath('second-name.jsonl'));
      await save(page);
      name = 'elsewhere.jsonl';
      await writeAs(page, testInfo.outputPath(name));
      await expect(toast(page, pending.savedAs(name))).toBeVisible();
    }
    const isBack = async () => {
      await expect(page.locator('#file-name')).toHaveText(name);
      await expect(page.locator('#files .file')).toHaveCount(1);
      await expect(shownStage).toHaveText(stage);
      await expect(page.locator('#stages-panel .label').getByText(STAGE, { exact: true })).toBeVisible();
      await expect(query(page)).toHaveValue(filter);
      expect(await matches(page)).toBe(found);
      await expect.poll(() => content(page)).toEqual(shown);
      expect(await exactTop(page)).toBe(top - 1);
      await page.locator('#viewport').focus();
      await page.keyboard.press('i');
      await isIndexed();
      await page.keyboard.press('Escape');
    };
    await isBack();
    // The page tells the session where it is some seconds later. Until then the place of before
    // stands there, or only its share of the bytes.
    const isTold = () => {
      const { file: of, anchor } = placeOf() ?? {};
      return Boolean(of?.endsWith(name) && anchor && JSON.stringify(anchor) !== before);
    };
    await expect.poll(isTold).toBe(true);
    await program.stop();
    const next = await run({ args });
    await page.goto(next.url);
    await isBack();
    // Nothing of it is told as a change of somebody else.
    await expect(page.locator('.banner.since')).toBeHidden();
  });
}
