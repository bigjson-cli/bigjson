// The bar above the records with the real program (design of the simple view): search and filter
// together list what the command line gives, the records stand still, and a file that grows is
// followed while a search counts.
import { appendFileSync, copyFileSync, existsSync, readFileSync, truncateSync } from 'node:fs';
import type { Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as filterPopup from '../src/texts/filter_popup.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  applied,
  applyFilter,
  count,
  exactTop,
  expect,
  goTo,
  matches,
  numbers,
  openExport,
  openPage,
  rows,
  screen,
  search,
  test,
} from './page.ts';
import { dropFromMemory, generate, runExport } from './program.ts';

const hundredThousand = () => generate('events.jsonl', { records: 100_000 });

/** Each narrows the list alone, and both together. One finds nothing, and one the broken lines. */
const COMBINATIONS: [search: string, filter: string][] = [
  ['checkout', ''],
  ['TIMED Out', ''],
  ['"level":"error"', ''],
  ['', 'level == "error"'],
  ['', 'latency_ms > 500 and not (service == "api")'],
  ['', '$valid == false'],
  ['checkout', 'level == "info"'],
  // Without parentheses around the filter the `or` would let more through.
  ['timed', 'level == "error" or status >= 500'],
  ['50', 'status >= 500 and any(items, qty > 1)'],
  ['pay', 'missing(user) or latency_ms < 20'],
  ['e', '$valid == false'],
  ['no record has this', 'level == "error"'],
];

/** The filter for the command line that says the same as both. */
const together = (text: string, filter: string): string =>
  [filter && `(${filter})`, text && `$raw icontains ${JSON.stringify(text)}`].filter(Boolean).join(' and ');

const linesOf = (text: string): string[] => text.split('\n').filter(Boolean);

/** What the page gives when it exports the list. */
async function downloaded(page: Page, path: string): Promise<string> {
  await openExport(page);
  const box = page.getByRole('dialog', { name: /^Export/ });
  const download = page.waitForEvent('download');
  await box.getByRole('button', { name: common.download }).click();
  await (await download).saveAs(path);
  await expect(box).toHaveCount(0);
  return readFileSync(path, 'utf8');
}

test('search, filter and both equal the command line', async ({ page, run }, testInfo) => {
  test.setTimeout(300_000);
  const path = hundredThousand();
  const all = linesOf(readFileSync(path, 'utf8'));
  expect(all).toHaveLength(100_000);
  /** The number of a record by its text. The generated ones differ. */
  const numberOf = new Map(all.map((line, at) => [line, at + 1]));
  expect(numberOf.size).toBe(all.length);
  await openPage(page, await run({ files: [path] }));

  expect(COMBINATIONS).toHaveLength(12);
  for (const [at, [text, filter]] of COMBINATIONS.entries()) {
    await test.step(`${text || '-'} | ${filter || '-'}`, async () => {
      const { code, out } = await runExport(testInfo.outputPath(`export-${at}`), [
        ...[path, '--filter', together(text, filter), '--no-cache'],
      ]);
      expect(code).toBe(0);
      const expected = linesOf(out.toString());
      // The search is that of the page alone: the command line is not the only witness.
      if (!filter) {
        expect(expected).toEqual(all.filter((line) => line.toLowerCase().includes(text.toLowerCase())));
      }
      if (at < 11) expect(expected.length).toBeGreaterThan(0);
      expect(expected.length).toBeLessThan(all.length);

      await applyFilter(page, filter);
      await search(page, text);
      if (filter) await expect(applied(page)).toHaveText(filter);
      else await expect(applied(page)).toBeHidden();
      await expect.poll(() => matches(page)).toBe(expected.length);
      const [before] = ((await page.locator('#search-count').textContent()) ?? '').split(' ');
      expect(Number(before?.replaceAll(',', ''))).toBe(expected.length);
      if (expected.length === 0) {
        await expect(rows(page)).toHaveCount(0);
        return;
      }

      const listed = expected.map((line) => (numberOf.get(line) ?? 0).toLocaleString('en-US'));
      await page.locator('#viewport').focus();
      await page.keyboard.press('Home');
      await expect
        .poll(async () => {
          await screen(page);
          const shown = await numbers(page);
          return shown.length > 0 && shown.join() === listed.slice(0, shown.length).join();
        }, 'the first records')
        .toBe(true);
      await page.keyboard.press('End');
      await expect
        .poll(async () => {
          await screen(page);
          const shown = await numbers(page);
          return shown.length > 0 && shown.join() === listed.slice(-shown.length).join();
        }, 'the last records')
        .toBe(true);
      expect(linesOf(await downloaded(page, testInfo.outputPath(`page-${at}.jsonl`)))).toEqual(expected);
    });
  }
});

interface Watched {
  frames: number;
  /** Records that stood there in two frames, one after the other. */
  shared: number;
  /** So far one of them has moved in the window at most, and against the top of the list. */
  moved: number;
  inList: number;
}

/** Notes in every frame where each record stands, until `stopWatching`. */
const watchRecords = (page: Page): Promise<void> =>
  page.evaluate(() => {
    const watching = { frames: 0, shared: 0, moved: 0, inList: 0, frame: 0 };
    let last = new Map<string, [number, number]>();
    const look = () => {
      const top = document.querySelector('#viewport')?.getBoundingClientRect().top ?? 0;
      const now = new Map<string, [number, number]>();
      for (const row of document.querySelectorAll('#viewport .flow .row')) {
        const number = row.querySelector('.num')?.textContent;
        const { top: y } = row.getBoundingClientRect();
        if (number) now.set(number, [y, y - top]);
      }
      const both = [...now].flatMap(([number, at]) => {
        const before = last.get(number);
        return before ? [{ at, before }] : [];
      });
      for (const { at, before } of both) {
        watching.moved = Math.max(watching.moved, Math.abs(at[0] - before[0]));
        watching.inList = Math.max(watching.inList, Math.abs(at[1] - before[1]));
      }
      watching.frames += 1;
      watching.shared = Math.max(watching.shared, both.length);
      if (now.size > 0) last = now;
      watching.frame = requestAnimationFrame(look);
    };
    look();
    Object.assign(window, { watching });
  });

const stopWatching = (page: Page): Promise<Watched> =>
  page.evaluate(() => {
    const { watching } = window as unknown as { watching: Watched & { frame: number } };
    cancelAnimationFrame(watching.frame);
    return watching;
  });

test('the records do not move', async ({ page, run }) => {
  await openPage(page, await run({ files: [hundredThousand()] }));
  await goTo(page, '50000');
  await expect.poll(() => exactTop(page)).toBeGreaterThan(49_000);
  const popup = page.locator('.filter-popup');

  /** `by`: the height of a line that comes above the list, or goes. */
  const still = async (what: string, act: () => Promise<void>, by = 0) => {
    await test.step(what, async () => {
      const before = await screen(page);
      await watchRecords(page);
      await act();
      const after = await screen(page);
      const { frames, shared, moved, inList } = await stopWatching(page);
      expect(frames).toBeGreaterThan(3);
      expect(shared, 'records that were seen twice').toBeGreaterThan(10);
      expect(moved, 'in the window').toBe(by);
      expect(inList, 'in the list').toBe(0);
      expect(after[0]).toBe(before[0]);
    });
  };

  await still('the popup opens, changes its view and its list, and closes', async () => {
    await page.keyboard.press('f');
    await expect(popup).toBeVisible();
    for (const name of [
      ...[filterPopup.code, filterPopup.tree],
      ...[filterPopup.recent, filterPopup.syntax, filterPopup.suggested],
    ]) {
      await popup.getByRole('tab', { name, exact: true }).click();
    }
    await page.keyboard.press('Escape');
    await expect(popup).toHaveCount(0);
  });
  await still('the menu', async () => {
    await page.locator('#view-menu').click();
    await expect(page.locator('.view-menu')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('.view-menu')).toHaveCount(0);
  });
  // Every record passes, so all that happens is that the second line comes, and goes. It stands in
  // the flow: the list begins below it, with the same record at its top.
  await still(
    'the second line comes',
    async () => {
      await applyFilter(page, '$line > 0');
      expect(await matches(page)).toBe(100_000);
      await expect(applied(page)).toBeVisible();
    },
    34,
  );
  await still(
    'the second line goes',
    async () => {
      await page.locator('#filter-remove').click();
      await expect(applied(page)).toBeHidden();
      await expect(count(page)).toBeHidden();
    },
    34,
  );
  await still('a search that every record passes', async () => {
    await page.locator('#search').fill('{');
    expect(await matches(page)).toBeGreaterThan(99_000);
    await page.locator('#search-clear').click();
    await expect(count(page)).toBeHidden();
  });
});

for (const width of [1280, 700, 390]) {
  test(`the first record stands 45px below the top bar, ${width}px wide`, async ({ page, run }) => {
    await page.setViewportSize({ width, height: 720 });
    await openPage(page, await run({ files: [generate('events.jsonl', { records: 2_000 })] }));
    const boxOf = async (selector: string) => {
      const box = await page.locator(selector).first().boundingBox();
      if (!box) throw new Error(`${selector} is not there`);
      return box;
    };
    const [top, bar, first] = [
      await boxOf('.topbar'),
      await boxOf('.search-bar'),
      await boxOf('#viewport .flow .row'),
    ];
    expect(first.y - (top.y + top.height)).toBe(45);
    // Nothing but the bar is between them.
    expect([bar.y, bar.height]).toEqual([top.y + top.height, 45]);
  });
}

test('follows a file that grows, while a search counts', async ({ page, run }, testInfo) => {
  test.skip(process.platform !== 'linux', 'Only Linux can drop a file from the page cache.');
  test.setTimeout(600_000);
  const path = testInfo.outputPath('grows.jsonl');
  copyFileSync(generate('events.jsonl', { size: '2GiB' }), path);
  const line = (n: number, text: string) => `${JSON.stringify({ n, text })}\n`;
  appendFileSync(path, line(0, 'the NEEDLE'));
  try {
    await openPage(page, await run({ files: [path] }));
    dropFromMemory(path);
    await search(page, 'needle');
    const found = page.locator('#search-count');
    await expect(found).toHaveText(viewBar.soFar(0));
    // It grows while it is counted, and after that.
    for (let n = 1; n <= 6; n++) appendFileSync(path, line(n, n % 2 ? 'a needle' : 'hay'));
    await expect(found).toHaveText(viewBar.soFar(0));
    await expect(found).toHaveText(/^4 match/, { timeout: 300_000 });
    await expect(count(page)).not.toContainText('Counting…');
    await expect(rows(page)).toHaveCount(4);
    appendFileSync(path, line(7, 'one more needle') + line(8, 'hay'));
    await expect(found).toHaveText(/^5 match/);
    await expect(rows(page)).toContainText([
      ...['the NEEDLE', 'a needle', 'a needle', 'a needle', 'one more needle'],
    ]);
  } finally {
    // It is large, and the next browser makes its own.
    if (existsSync(path)) truncateSync(path, 0);
  }
});
