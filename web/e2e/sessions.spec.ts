// Named sessions with the real program: what comes back, who may open what, and that
// all of it works in two tabs, by keyboard and in a narrow window.
import { cpSync, mkdirSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Page } from '@playwright/test';
import {
  count,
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
  saveAs,
  savedSessions,
  sessionButton,
  test,
  zoomIntoOrders,
} from './page.ts';
import { generate, type Program } from './program.ts';

const hundredThousand = () => generate('events.jsonl', { records: 100_000 });
const orders = () => generate('orders.json', { dataset: 'orders', records: 2_000 });

const IN_SESSION = ['--session', 'work'];

const file = (page: Page, name: string) => page.locator('#files .file .open').filter({ hasText: name });
const missing = (page: Page) => page.locator('#files .file.missing');
const toast = (page: Page, text: string | RegExp) => page.locator('.toast').filter({ hasText: text });

/** Writes a small file whose lines hold its name. */
function write(path: string, name: string, records = 3): string {
  mkdirSync(dirname(path), { recursive: true });
  const line = (n: number) => `{"of":"${name}","level":"${n % 2 ? 'info' : 'error'}","n":${n}}\n`;
  writeFileSync(path, Array.from({ length: records }, (_, at) => line(at + 1)).join(''));
  return path;
}

/** The state of a session that the program has written, once it `is` as wanted. */
async function onDisk(program: Program, name: string, is: (view: string) => boolean): Promise<void> {
  const view = () => JSON.stringify(savedSessions(program).get(name)?.view ?? null);
  await expect.poll(() => is(view()), { message: `the state of ${name} on the disk` }).toBe(true);
}

/** Makes sessions with one small file each, from the command line. */
async function makeSessions(
  run: (options: { args: string[]; files: string[] }) => Promise<Program>,
  folder: string,
  names: readonly string[],
): Promise<void> {
  for (const name of names) {
    const path = write(join(folder, `${name}.jsonl`), name);
    const program = await run({ args: ['--session', name], files: [path] });
    await program.stop();
  }
}

test('comes back to its place', async ({ page, run }) => {
  const first = await run({ files: [orders(), hundredThousand()] });
  await page.goto(first.url);
  await file(page, 'events.jsonl').click();
  await expect(record(page, '1')).toBeVisible();
  await filterBy(page, 'level == "error"');
  const found = await matches(page);
  await goTo(page, '50%');
  await expect.poll(() => exactTop(page)).toBeGreaterThan(40_000);
  const top = await exactTop(page);

  await file(page, 'orders.json').click();
  await zoomIntoOrders(page);
  await goTo(page, '1500');
  await expect.poll(() => exactTop(page)).toBeGreaterThan(1_400);
  const inOrders = await exactTop(page);
  await file(page, 'events.jsonl').click();
  await expect.poll(() => exactTop(page)).toBe(top);
  await saveAs(page, 'work');
  await first.stop();

  const second = await run({ args: IN_SESSION });
  await page.goto(second.url);
  await expect(sessionButton(page)).toContainText('work');
  await expect(page.locator('#file-name')).toHaveText(/events\.jsonl$/);
  await expect(query(page)).toHaveValue('level == "error"');
  expect(await matches(page)).toBe(found);
  await expect.poll(() => exactTop(page)).toBe(top);
  await file(page, 'orders.json').click();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  await expect(page.locator('#crumbs')).toContainText('orders');
  await expect(count(page)).toBeHidden();
  await expect.poll(() => exactTop(page)).toBe(inOrders);
});

test('switches in two tabs', async ({ page, context, run }, testInfo) => {
  await makeSessions(run, testInfo.outputPath('files'), ['first', 'second']);
  const program = await run({ args: ['--session', 'second'] });
  const other = await context.newPage();
  await openPage(page, program);
  await openPage(other, program);
  await expect(record(other, '1')).toContainText('"second"');

  await page.keyboard.press('Shift+S');
  const list = dialog(page, 'Sessions');
  await expect(list.getByRole('option', { name: /^second/ })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(list.getByRole('option', { name: /^first/ })).toBeFocused();
  await page.keyboard.press('Enter');
  for (const tab of [page, other]) {
    await expect(sessionButton(tab)).toContainText('first');
    await expect(tab.locator('#files .file')).toHaveCount(1);
    await expect(record(tab, '1')).toContainText('"first"');
  }
  await expect(toast(other, 'Session first was opened in another tab')).toBeVisible();
  await expect(toast(page, 'in another tab')).toHaveCount(0);
});

test('survives a kill', async ({ page, run }) => {
  const path = hundredThousand();
  const first = await run({ args: IN_SESSION, files: [path] });
  await openPage(page, first);
  await goTo(page, '50%');
  await expect.poll(() => exactTop(page)).toBeGreaterThan(40_000);
  const top = await exactTop(page);
  // An id of a line is where it starts.
  const lines = readFileSync(path, 'utf8').split('\n', top - 1);
  const start = Buffer.byteLength(lines.join('\n')) + 1;
  await onDisk(first, 'work', (view) => view.includes(`"${start}"`));
  await first.kill();

  await page.goto((await run({ args: IN_SESSION })).url);
  await expect.poll(() => exactTop(page)).toBe(top);
});

test('finds a file that has moved', async ({ page, run }, testInfo) => {
  const before = write(testInfo.outputPath('files', 'old', 'logs.jsonl'), 'logs', 40);
  const after = testInfo.outputPath('files', 'new', 'moved.jsonl');
  const first = await run({ args: IN_SESSION, files: [before] });
  await openPage(page, first);
  await filterBy(page, 'level == "error"');
  expect(await matches(page)).toBe(20);
  await onDisk(first, 'work', (view) => view.includes('level =='));
  await first.stop();
  mkdirSync(dirname(after));
  renameSync(before, after);

  await page.goto((await run({ args: IN_SESSION })).url);
  await expect(missing(page)).toContainText('not found');
  await expect(page.locator('#empty')).toContainText('None of the files of this session could be opened');
  await missing(page).locator('.missing-open').click();
  await page.getByRole('menuitem', { name: 'Find it…' }).click();
  await page.getByRole('combobox', { name: 'Path' }).fill(after);
  const open = page.getByRole('button', { name: 'Open file', exact: true });
  await expect(open).toBeEnabled();
  await open.click();
  await expect(page.locator('#file-name')).toHaveText('moved.jsonl');
  await expect(missing(page)).toHaveCount(0);
  await expect(query(page)).toHaveValue('level == "error"');
  expect(await matches(page)).toBe(20);
});

test('a file that changed since the session was used is told', async ({ page, run }, testInfo) => {
  const path = write(testInfo.outputPath('files', 'logs.jsonl'), 'logs', 40);
  const first = await run({ args: IN_SESSION, files: [path] });
  await openPage(page, first);
  await first.stop();
  write(path, 'changed', 30);

  await openPage(page, await run({ args: IN_SESSION }));
  await expect(record(page, '1')).toContainText('"changed"');
  const banner = page.locator('.banner.since');
  await expect(banner).toHaveText('This file changed since the session was used. The place can differ.');
  await banner.getByRole('button', { name: 'Close' }).click();
  await expect(banner).toBeHidden();
});

test('opens nothing of a stranger', async ({ page, run }, testInfo) => {
  const path = write(testInfo.outputPath('files', 'private.jsonl'), 'private');
  const theirs = await run({ args: IN_SESSION, files: [path], data: testInfo.outputPath('theirs') });
  await theirs.stop();
  // Another user has another secret, and gets the folder as it is.
  const mine = testInfo.outputPath('mine');
  const sessions = join(mine, 'data', 'sessions');
  cpSync(join(theirs.data, 'sessions'), sessions, { recursive: true });
  expect(readdirSync(sessions)).toHaveLength(1);

  await page.goto((await run({ args: IN_SESSION, data: mine })).url);
  const banner = page.locator('.banner.held');
  await expect(banner).toContainText('This session was made by somebody else. 1 file was not opened.');
  await expect(missing(page)).toContainText('not opened: somebody else made this session');
  await expect(page.locator('#empty')).toBeVisible();
  await expect(page.locator('#viewport .row')).toHaveCount(0);
  await banner.getByRole('button', { name: 'Show them' }).click();
  await expect(dialog(page, 'Files that were not opened')).toContainText(path);
  await page.keyboard.press('Escape');
  await banner.getByRole('button', { name: 'Open them all' }).click();
  await expect(record(page, '1')).toContainText('"private"');
  await expect(banner).toBeHidden();
  await expect(missing(page)).toHaveCount(0);
});

/** Presses a key until the element with the focus says this. */
async function pressUntil(page: Page, key: string, label: string): Promise<void> {
  const focused = () =>
    page.evaluate(() => {
      const element = document.activeElement;
      return element?.getAttribute('aria-label') ?? element?.textContent?.trim() ?? '';
    });
  for (let presses = 0; presses < 12; presses++) {
    if ((await focused()) === label) return;
    await page.keyboard.press(key);
  }
  throw new Error(`${key} does not lead to ${label}, but to ${await focused()}`);
}

test('manages sessions by keyboard', async ({ page, run }, testInfo) => {
  const path = write(testInfo.outputPath('files', 'logs.jsonl'), 'logs');
  await openPage(page, await run({ files: [path] }));
  const { keyboard } = page;
  const list = dialog(page, 'Sessions');
  const names = list.getByRole('option').locator('.name');
  /** `More` of the row that has the focus, and an entry of it. */
  const choose = async (label: string) => {
    await pressUntil(page, 'Tab', 'More');
    await keyboard.press('Enter');
    await expect(page.getByRole('menu')).toBeVisible();
    await pressUntil(page, 'ArrowDown', label);
    await keyboard.press('Enter');
  };
  /** Types a name into the dialog that is open, in the place of the one that is there. */
  const typeName = async (title: string, name: string) => {
    const field = dialog(page, title).getByRole('textbox', { name: 'Name' });
    await expect(field).toBeFocused();
    await keyboard.press('ControlOrMeta+a');
    await keyboard.type(name);
    await keyboard.press('Enter');
    await expect(dialog(page, title)).toHaveCount(0);
  };

  await keyboard.press('Shift+S');
  await expect(list).toContainText('No sessions yet');
  await pressUntil(page, 'Tab', 'New session…');
  await keyboard.press('Enter');
  await typeName('New session', 'one');
  await expect(sessionButton(page)).toContainText('one');

  await keyboard.press('Shift+S');
  await expect(names).toHaveText(['one']);
  await expect(list.getByRole('option')).toBeFocused();
  await choose('Rename…');
  await typeName('Rename session', 'uno');
  await expect(names).toHaveText(['uno']);
  await expect(list.getByRole('option', { name: /^uno/ })).toBeFocused();

  await choose('Duplicate…');
  await typeName('Duplicate session', 'due');
  await expect(names).toHaveText(['due', 'uno']);
  await expect(list.getByRole('option', { name: /^due/ })).toBeFocused();
  // Into the other one, and back to the list.
  await keyboard.press('Enter');
  await expect(sessionButton(page)).toContainText('due');
  await expect(record(page, '1')).toBeVisible();

  await keyboard.press('Shift+S');
  await expect(names).toHaveText(['due', 'uno']);
  await expect(list.getByRole('option', { name: /^due/ })).toBeFocused();
  await keyboard.press('ArrowDown');
  await expect(list.getByRole('option', { name: /^uno/ })).toBeFocused();
  await choose('Delete…');
  await expect(dialog(page, 'Delete uno?')).toBeVisible();
  await pressUntil(page, 'Tab', 'Delete');
  await keyboard.press('Enter');
  await expect(names).toHaveText(['due']);
  await expect(list.getByRole('option', { name: /^due/ })).toBeFocused();
  await keyboard.press('Escape');
  await expect(list).toHaveCount(0);
  // The file of the user stays.
  expect(readFileSync(path, 'utf8')).toContain('logs');
});

test('a second program is refused', async ({ page, run }, testInfo) => {
  const path = write(testInfo.outputPath('files', 'logs.jsonl'), 'logs');
  const first = await run({ args: IN_SESSION, files: [path] });
  await openPage(page, first);
  await expect(run({ args: IN_SESSION })).rejects.toThrow(
    /ended with 1 and no link:[\s\S]*The session work is open in another bigjson\./,
  );
  // The first one goes on.
  await filterBy(page, 'level == "error"');
  expect(await matches(page)).toBe(1);
  await first.stop();
  await openPage(page, await run({ args: IN_SESSION }));
});

/** What is wrong with the look of an element: what is cut, or lies outside the window. */
const faultsIn = (page: Page, selector: string): Promise<string[]> =>
  page.evaluate((selector) => {
    const faults: string[] = [];
    const top = [...document.querySelectorAll<HTMLElement>(selector)].at(-1);
    if (!top) return [`no ${selector}`];
    const name = (element: Element) =>
      `${element.tagName.toLowerCase()}.${element.className} "${(element.textContent ?? '').slice(0, 30)}"`;
    const isShown = (element: Element) =>
      element.getClientRects().length > 0 && getComputedStyle(element).visibility !== 'hidden';
    const all = [top, ...top.querySelectorAll<HTMLElement>('*')].filter(isShown);
    for (const element of all) {
      const at = element.getBoundingClientRect();
      if (at.width === 0 || at.height === 0) continue;
      if (at.left < -0.5 || at.right > innerWidth + 0.5) faults.push(`outside: ${name(element)}`);
      const { overflowX, textOverflow } = getComputedStyle(element);
      const isCut = element.scrollWidth > element.clientWidth + 1 && element.clientWidth > 0;
      // A long name ends with `…`, and a list that scrolls does so on purpose, but not sideways.
      if (isCut && overflowX !== 'visible' && textOverflow !== 'ellipsis' && element.tagName !== 'INPUT') {
        faults.push(`cut: ${name(element)}`);
      }
    }
    // What can be pressed, and what is only text, does not lie over its like.
    const leaves = all.filter(
      (element) =>
        element.matches('button, input, select') ||
        (element.children.length === 0 && element.textContent !== '' && !element.closest('button')),
    );
    leaves.forEach((one, index) => {
      const a = one.getBoundingClientRect();
      for (const other of leaves.slice(index + 1)) {
        if (one.contains(other) || other.contains(one)) continue;
        const b = other.getBoundingClientRect();
        const wide = Math.min(a.right, b.right) - Math.max(a.left, b.left);
        const high = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        if (wide > 1 && high > 1) faults.push(`overlap: ${name(one)} and ${name(other)}`);
      }
    });
    return faults;
  }, selector);

test('fits a narrow window', async ({ page, run }, testInfo) => {
  await page.setViewportSize({ width: 380, height: 720 });
  const long = `${'a very long name '.repeat(3)}of a session`;
  await makeSessions(run, testInfo.outputPath('files'), ['first', long]);
  const path = write(testInfo.outputPath('files', `${'long-'.repeat(12)}name.jsonl`), 'logs');
  await openPage(page, await run({ files: [path] }));
  const fits = async (what: string, selector = 'dialog[open]') => {
    // A dialog can still grow with what the program answers.
    await expect.poll(() => faultsIn(page, selector), { message: what }).toEqual([]);
  };
  /** Each dialog that the menu of the session button leads to. */
  const each = async (label: string, title: string, content = title) => {
    await pickSession(page, label);
    await expect(dialog(page, title)).toContainText(content);
    await fits(label);
    await page.keyboard.press('Escape');
    await expect(dialog(page, title)).toHaveCount(0);
  };

  await fits('the top bar', '.topbar');
  await sessionButton(page).click();
  await expect(page.getByRole('menuitem', { name: 'first' })).toBeVisible();
  await fits('the menu', '.popover');
  await page.keyboard.press('Escape');
  await each('Save as session…', 'Save as session');
  await each('New session…', 'New session');
  await saveAs(page, `${long}, too`.slice(0, 64));
  await fits('the top bar with a session', '.topbar');
  await each('Rename…', 'Rename session');
  await each('Duplicate…', 'Duplicate session');
  await each('Storage…', 'Storage', 'Indexes on fields:');

  await pickSession(page, 'All sessions…');
  const list = dialog(page, 'Sessions');
  await expect(list.getByRole('option')).toHaveCount(3);
  await fits('All sessions…');
  await list.locator('.session-row').last().getByRole('button', { name: 'More' }).click();
  await page.getByRole('menuitem', { name: 'Delete…' }).click();
  await expect(dialog(page, /^Delete /)).toBeVisible();
  await fits('Delete…');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(list).toHaveCount(0);

  await page.keyboard.press('i');
  const drawer = page.locator('#drawer');
  await expect(drawer).toContainText('This file is small');
  await expect(drawer).toContainText('of 50 GB used');
  await fits('the drawer', '#drawer');
  const box = await drawer.boundingBox();
  expect(box?.x).toBeGreaterThanOrEqual(0);
  expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(380);
  await drawer.getByRole('button', { name: 'Rebuild all…' }).click();
  await fits('Rebuild all…');
});
