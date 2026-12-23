// Scrolling, going to a place, and files that change while they are shown.
import { execFileSync } from 'node:child_process';
import { appendFileSync, closeSync, fstatSync, openSync, readSync, renameSync } from 'node:fs';
import { copyFile } from 'node:fs/promises';
import { expect, openPage, record, rows, screen, test, wheel } from './page.ts';
import { generate } from './program.ts';

const hundredThousand = () => generate('events.jsonl', { records: 100_000 });
const twoThousand = () => generate('events.jsonl', { records: 2_000 });

test('shows the first screen', async ({ page, run, said }) => {
  const program = await run({ files: [hundredThousand()] });
  expect(program.url).toContain('t=');
  await openPage(page, program);
  await screen(page);
  await expect(rows(page).first().locator('.num')).toHaveText('1');
  expect(new URL(page.url()).searchParams.has('t')).toBe(false);
  expect(said).toEqual([]);
});

test('scrolls without a jump', async ({ page, run }) => {
  await openPage(page, await run({ files: [hundredThousand()] }));
  const start = await screen(page);
  await wheel(page, 100, 200);
  await expect(record(page, '1')).toHaveCount(0);
  await screen(page);
  await wheel(page, -100, 200);
  await expect(rows(page).first().locator('.num')).toHaveText('1');
  expect(await screen(page)).toEqual(start);
});

/** The time stamp of the last line of a file of events. No other record has it. */
function lastStamp(path: string): string {
  const file = openSync(path, 'r');
  try {
    const bytes = Buffer.alloc(64 * 1024);
    const length = readSync(file, bytes, 0, bytes.length, fstatSync(file).size - bytes.length);
    const lines = bytes.subarray(0, length).toString().trimEnd().split('\n');
    const stamp = /"ts":"([^"]+)"/.exec(lines.at(-1) ?? '')?.[1];
    if (!stamp) throw new Error('The last line has no time stamp');
    return stamp;
  } finally {
    closeSync(file);
  }
}

/** Takes a file out of the page cache. Only Linux can be asked for that. */
function dropFromMemory(path: string): void {
  const dd = [`of=${path}`, 'oflag=nocache', 'conv=notrunc,fdatasync', 'count=0', 'status=none'];
  execFileSync('dd', dd);
}

test('drags to the end while indexing', async ({ page, run }) => {
  test.skip(
    process.platform !== 'linux',
    'Only Linux can drop a file from the page cache. Elsewhere the index is done before the drag.',
  );
  test.setTimeout(400_000); // the file is made first
  const path = generate('events.jsonl', { size: '2GiB' });
  const stamp = lastStamp(path);
  const program = await run();
  await page.goto(program.url);
  await page.locator('#empty-open').click();
  await page.getByRole('combobox', { name: 'Path' }).fill(path);
  const open = page.getByRole('button', { name: 'Open file', exact: true });
  await expect(open).toBeEnabled();
  // The index of a file that is in the memory already is done before a hand can
  // move. So it is read from the disk, as a file of that size would be, and
  // opened from a page that is loaded already.
  dropFromMemory(path);
  await open.click();
  const thumb = page.locator('#viewport .thumb');
  await expect(thumb).toBeVisible();
  const track = await page.locator('#viewport .track').boundingBox();
  const at = await thumb.boundingBox();
  if (!track || !at) throw new Error('No scrollbar');
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  await page.mouse.down();
  await page.mouse.move(at.x + at.width / 2, track.y + track.height);
  // Both are read at the same moment.
  const seen = await page.waitForFunction(
    (last) => {
      const index = document.querySelector('#st-index')?.textContent ?? '';
      const shown = [...document.querySelectorAll('#viewport .flow .row')].some((row) =>
        row.textContent?.includes(last),
      );
      return shown || index === 'indexed' ? { shown, index } : false;
    },
    stamp,
    { polling: 'raf', timeout: 60_000 },
  );
  const { shown, index } = (await seen.jsonValue()) as { shown: boolean; index: string };
  await page.mouse.up();
  expect(index, 'the index was done before the last record was on screen').toMatch(/^indexing/);
  expect(shown).toBe(true);
});

test('goes to a number', async ({ page, run }) => {
  await openPage(page, await run({ files: [hundredThousand()] }));
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill('50000');
  await page.keyboard.press('Enter');
  await expect(rows(page).first().locator('.num')).toHaveText('50,000');
  await expect(rows(page).first()).toHaveClass(/\bcurrent\b/);
});

test('follows a growing file', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('grows.jsonl');
  await copyFile(twoThousand(), path);
  await openPage(page, await run({ files: [path] }));
  await expect(page.locator('#st-records')).toHaveText('2,000 records');
  appendFileSync(path, [1, 2, 3, 4, 5].map((n) => `{"appended":${n}}\n`).join(''));
  await expect(page.locator('.toast')).toHaveText('5 records were added.');
  await expect(page.locator('#st-records')).toHaveText('2,005 records');
  await page.locator('#viewport').focus();
  await page.keyboard.press('End');
  await expect(record(page, '2,005')).toContainText('"appended":5');
});

test('reloads a replaced file', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('replaced.jsonl');
  await copyFile(twoThousand(), path);
  await openPage(page, await run({ files: [path] }));
  const other = testInfo.outputPath('other.jsonl');
  appendFileSync(other, '{"replaced":"yes"}\n{"replaced":"also"}\n');
  renameSync(other, path);
  const banner = page.locator('.banner.disk');
  await expect(banner).toContainText('This file changed on disk.');
  await banner.getByRole('button', { name: 'Reload' }).click();
  await expect(record(page, '1')).toContainText('"replaced":"yes"');
  await expect(page.locator('#st-records')).toHaveText('2 records');
  await expect(banner).toBeHidden();
});
