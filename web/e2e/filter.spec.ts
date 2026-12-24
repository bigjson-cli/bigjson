// Filtering with the real program: typing, the count, the marks, searching, the
// strip and the history, and what the reviews of the server found.
import { appendFileSync, copyFileSync, existsSync, readFileSync, statSync, truncateSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';
import {
  answered,
  applyTyped,
  count,
  expect,
  filterBy,
  hasMarks,
  matches,
  numbers,
  openPage,
  query,
  record,
  rows,
  screen,
  test,
  topNumber,
  wheel,
  zoomIntoOrders,
} from './page.ts';
import { dropFromMemory, generate, withLastLine } from './program.ts';

const twoThousand = () => generate('events.jsonl', { records: 2_000 });
const hundredThousand = () => generate('events.jsonl', { records: 100_000 });
const orders = () => generate('orders.json', { dataset: 'orders', records: 2_000 });
const large = () => generate('events.jsonl', { size: '2GiB' });
/** The large file with one more line, the only one with a field `needle`. */
const needle = () => withLastLine(large(), '2GiB-needle.jsonl', '{"needle":true}');

/** The records of a file of events, with their numbers. A broken line has no values. */
const lines = (path: string) => readFileSync(path, 'utf8').split('\n').filter(Boolean);
const levelOf = (line: string): string | undefined => {
  try {
    return (JSON.parse(line) as { level?: string }).level;
  } catch {
    return undefined;
  }
};

const skipElsewhere = () =>
  test.skip(
    process.platform !== 'linux',
    'Only Linux can drop a file from the page cache. Elsewhere the pass is done before a hand can act.',
  );

/** Opens the Open dialog of a loaded page and opens a file from the disk, not from the memory. */
async function openFromDisk(page: Page, path: string): Promise<void> {
  await page.locator('#empty-open').click();
  await page.getByRole('combobox', { name: 'Path' }).fill(path);
  const open = page.getByRole('button', { name: 'Open file', exact: true });
  await expect(open).toBeEnabled();
  dropFromMemory(path);
  await open.click();
}

test('filters by typing', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await page.keyboard.press('/');
  await page.keyboard.type('lev');
  await expect(page.getByRole('option', { name: /\blevel\b/ })).toBeVisible();
  await answered(page, 'lev');
  await page.keyboard.press('Tab');
  await expect(query(page)).toHaveValue(/^level ?$/);
  await page.keyboard.type(' == "error"');
  await expect(query(page)).toHaveValue('level == "error"');
  await applyTyped(page);

  const expected = lines(twoThousand()).filter((line) => levelOf(line) === 'error').length;
  expect(await matches(page)).toBe(expected);
  await screen(page);
  const shown = await rows(page).allTextContents();
  expect(shown.length).toBeGreaterThan(0);
  for (const row of shown) expect(row).toContain('"error"');
  await expect.poll(() => hasMarks(page)).toBe(true);
});

test('keeps the record on top', async ({ page, run }) => {
  const path = hundredThousand();
  await openPage(page, await run({ files: [path] }));
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill('50%');
  await page.keyboard.press('Enter');
  await expect(record(page, '1')).toHaveCount(0);
  const before = await topNumber(page);
  expect(before).toBeGreaterThan(40_000);

  // The record on top, or the next one that matches.
  const all = lines(path);
  const expected = all.findIndex((line, at) => at >= before - 1 && levelOf(line) === 'info') + 1;
  expect(expected).toBeGreaterThanOrEqual(before);
  await filterBy(page, 'level == "info"');
  await matches(page);
  expect(await topNumber(page)).toBe(expected);

  await page.locator('#filter-clear').click();
  await expect(count(page)).toBeHidden();
  expect(await topNumber(page)).toBe(expected);
});

test('finds one match at the end', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = needle();
  const program = await run();
  await page.goto(program.url);
  await openFromDisk(page, path);
  await expect(record(page, '1')).toBeVisible();
  // What was read while opening is taken out again, so that the search takes long.
  dropFromMemory(path);
  await page.evaluate(() => {
    const seen = { searched: new Set<string>(), counting: new Set<string>() };
    Object.assign(window, { seen });
    const look = () => {
      const view = document.querySelector('#viewport')?.textContent ?? '';
      const searched = /searching… ([\d,]+) records checked/.exec(view)?.[1];
      if (searched) seen.searched.add(searched);
      const status = document.querySelector('#st-count')?.textContent ?? '';
      if (status.startsWith('counting…')) seen.counting.add(status);
    };
    new MutationObserver(look).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  });
  await filterBy(page, 'needle == true');
  await expect(rows(page).filter({ hasText: '"needle"' })).toBeVisible({ timeout: 300_000 });
  await expect(count(page)).toContainText('1 match', { timeout: 300_000 });
  const seen = await page.evaluate(() => {
    const { searched, counting } = (window as unknown as { seen: Record<string, Set<string>> }).seen;
    return { searched: [...(searched ?? [])], counting: [...(counting ?? [])] };
  });
  const searched = seen.searched.map((text) => Number(text.replaceAll(',', '')));
  expect(searched.length, `searching…: ${searched}`).toBeGreaterThan(1);
  expect(searched).toEqual([...searched].sort((a, b) => a - b));
  expect(seen.counting.length, 'the progress in the status bar').toBeGreaterThan(0);
});

test('stops a search and a count', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = needle();
  await openPage(page, await run({ files: [path] }));
  dropFromMemory(path);
  await filterBy(page, 'needle == true');
  await page.locator('#st-cancel').click();
  await expect(count(page)).toHaveText(/^counting stopped at <?\d+%$/);
  await expect(page.locator('#st-cancel')).toBeHidden();
  await expect(page.locator('#count-progress')).toBeHidden();
});

test('scrolls while it counts', async ({ page, run }, testInfo) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = large();
  const sent = new Map<number, number>();
  const times: number[] = [];
  page.on('websocket', (socket) => {
    socket.on('framesent', ({ payload }) => {
      const message = JSON.parse(String(payload)) as { id: number; op: string };
      if (message.op === 'view.window') sent.set(message.id, performance.now());
    });
    socket.on('framereceived', ({ payload }) => {
      const message = JSON.parse(String(payload)) as { re?: number; ev?: string };
      const start = message.ev === undefined && message.re !== undefined ? sent.get(message.re) : undefined;
      if (start === undefined || message.re === undefined) return;
      times.push(performance.now() - start);
      sent.delete(message.re);
    });
  });
  await openPage(page, await run({ files: [path] }));
  dropFromMemory(path);
  await filterBy(page, 'latency_ms > 100');
  await expect(count(page)).toContainText('counting…');
  times.length = 0;
  let during = 0;
  await page.locator('#viewport').hover();
  for (let turn = 0; turn < 200; turn++) {
    await page.mouse.wheel(0, 600);
    if ((await count(page).textContent())?.startsWith('counting…')) during = turn + 1;
  }
  await screen(page);
  await expect.poll(() => sent.size, { message: 'every window was answered' }).toBe(0);
  const sorted = [...times].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)] ?? 0;
  const note = `${times.length} windows, median ${median.toFixed(1)} ms, largest ${sorted.at(-1)?.toFixed(1)} ms, ${during} of 200 wheel events during the count`;
  testInfo.annotations.push({ type: 'windows', description: note });
  console.log(`${testInfo.project.name}: ${note}`);
  expect(times.length, note).toBeGreaterThan(5);
  expect(during, note).toBeGreaterThan(0);
  expect(sorted.at(-1), note).toBeLessThan(1_000);
});

test('uses a suggestion and adds another', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  const chips = page.locator('#chips button.chip');
  await expect(chips.nth(1)).toBeVisible();
  const first = (await chips.nth(0).locator('.text').textContent()) ?? '';
  const second = (await chips.nth(1).locator('.text').textContent()) ?? '';
  await chips.nth(0).click();
  await expect(query(page)).toHaveValue(first);
  await matches(page);
  await chips.nth(1).click({ modifiers: ['Shift'] });
  await expect(query(page)).toHaveValue(/ and /);
  const joined = await query(page).inputValue();
  expect(joined).toContain(first);
  expect(joined).toContain(second);
  await expect(page.locator('#filter-error')).toBeHidden();
  await matches(page);
});

test('filters by a value and shows it in context', async ({ page, run }) => {
  await openPage(page, await run({ files: [hundredThousand()] }));
  await record(page, '20').hover();
  const group = page.getByRole('group', { name: 'Actions for this line' });
  await record(page, '20').locator('.gut').click();
  await group.getByRole('button', { name: 'Filter by this' }).click();
  // Without a picked value the menu says so; a click on a value picks it.
  await page.keyboard.press('Escape');
  await record(page, '20')
    .locator('[data-path]', { hasText: /^"(info|warn|error|debug)"$/ })
    .first()
    .click();
  await group.getByRole('button', { name: 'Filter by this' }).click();
  const condition = page.getByRole('menuitem').first();
  const text = (await condition.textContent()) ?? '';
  expect(text).toContain('level');
  await condition.click();
  await expect(query(page)).toHaveValue(text);
  await matches(page);

  const row = record(page, '20');
  await expect(row).toBeVisible();
  const before = (await row.boundingBox())?.y ?? 0;
  await row.hover();
  await group.getByRole('button', { name: 'More' }).click();
  await page.getByRole('menuitem', { name: /Show in context/ }).click();
  await expect(count(page)).toBeHidden();
  await expect(query(page)).toHaveValue('');
  await expect(record(page, '19')).toBeVisible();
  await screen(page);
  const after = (await row.boundingBox())?.y ?? 0;
  expect(Math.abs(after - before), `from ${before} to ${after}`).toBeLessThanOrEqual(1);
});

test('keeps the history', async ({ page, run }) => {
  const files = [twoThousand()];
  const first = await run({ files });
  await openPage(page, first);
  await filterBy(page, 'level == "error"');
  await matches(page);
  await filterBy(page, 'status >= 500');
  await matches(page);
  const list = page.getByRole('dialog', { name: 'Recent filters' });
  const entries = list.locator('button.item .text');
  await page.locator('#filter-history').click();
  await expect(entries).toHaveText(['status >= 500', 'level == "error"', 'Clear history']);
  await list
    .locator('.item-row', { hasText: 'level == "error"' })
    .getByRole('button', { name: 'Star' })
    .click();
  await expect(entries).toHaveText(['level == "error"', 'status >= 500', 'Clear history']);
  await first.stop();

  await openPage(page, await run({ files }));
  await page.locator('#filter-history').click();
  await expect(entries).toHaveText(['level == "error"', 'status >= 500', 'Clear history']);
  await list.getByText('Clear history').click();
  await expect(entries).toHaveText(['level == "error"']);
});

test('shows an error with its column', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await filterBy(page, 'level ==');
  await expect(page.locator('#filter-error')).toContainText('(column 9)');
  await expect(record(page, '1')).toBeVisible();
  await expect(record(page, '2')).toBeVisible();
  await expect(count(page)).toBeHidden();
});

test('filters an object', async ({ page, run }) => {
  const path = orders();
  await openPage(page, await run({ files: [path], cwd: dirname(path) }));
  await filterBy(page, '$key contains "a"');
  expect(await matches(page)).toBe(2);
  await screen(page);
  await expect(rows(page).filter({ hasText: '"meta"' })).toHaveCount(1);
  await expect(rows(page).filter({ hasText: '"generated_at"' })).toHaveCount(1);
  await expect(rows(page).filter({ hasText: '"orders"' })).toHaveCount(0);
});

test('follows a growing file under a filter', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('grows.jsonl');
  copyFileSync(twoThousand(), path);
  await openPage(page, await run({ files: [path] }));
  await filterBy(page, 'level == "error"');
  const before = await matches(page);
  const added = [1, 2, 3, 4, 5].map((n) =>
    JSON.stringify({ level: n <= 2 ? 'error' : 'info', msg: `added ${n}` }),
  );
  appendFileSync(path, `${added.join('\n')}\n`);
  await expect.poll(() => matches(page)).toBe(before + 2);
});

test('fits a narrow window', async ({ page, run }) => {
  await page.setViewportSize({ width: 380, height: 720 });
  await openPage(page, await run({ files: [twoThousand()] }));
  await filterBy(page, 'level == "error"');
  await matches(page);
  const found = await page.evaluate(() => {
    const faults: string[] = [];
    const nameOf = (element: Element) => element.id || element.className || element.tagName;
    const boxOf = (selector: string) => (document.querySelector(selector) as Element).getBoundingClientRect();
    // The top bar, the filter bar and the view bar: nothing lies over anything else.
    for (const bar of ['header', '.filterbar', '.toolbar']) {
      const controls = [...document.querySelectorAll(`${bar} :is(button, input, nav, .summary, #file-name)`)]
        // The breadcrumb cuts its own buttons off: only its box is seen.
        .filter((element) => !element.matches('nav button'))
        .map((element) => ({ element, box: element.getBoundingClientRect() }))
        .filter(({ box }) => box.width > 0 && box.height > 0);
      if (controls.length < 3) faults.push(`${bar}: only ${controls.length} controls`);
      const outer = boxOf(bar);
      for (const [at, a] of controls.entries()) {
        const { top, bottom, right } = a.box;
        if (top < outer.top - 1 || bottom > outer.bottom + 1 || right > outer.right + 1) {
          faults.push(`${nameOf(a.element)} is cut by ${bar}`);
        }
        for (const b of controls.slice(at + 1)) {
          if (a.element.contains(b.element) || b.element.contains(a.element)) continue;
          const x = Math.min(a.box.right, b.box.right) - Math.max(a.box.left, b.box.left);
          const y = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
          if (x > 1 && y > 1) faults.push(`${nameOf(a.element)} over ${nameOf(b.element)}`);
        }
      }
    }
    // Nothing in the view bar is higher than the bar, as a label that breaks into two lines is.
    for (const control of document.querySelectorAll('.toolbar button')) {
      if (control.scrollHeight > control.clientHeight + 1) faults.push(`${nameOf(control)} wraps`);
    }
    // The summary takes no room from the text of the filter.
    const input = boxOf('.query-field');
    if (input.width < boxOf('#query-box').width / 2) faults.push(`the input has ${input.width} pixels`);
    return faults;
  });
  expect(found).toEqual([]);
});

// ------------------------------------------ what the reviews of the server found

test('leaves counting when the file is cut', async ({ page, run }, testInfo) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = testInfo.outputPath('cut.jsonl');
  copyFileSync(large(), path);
  try {
    await openPage(page, await run({ files: [path] }));
    dropFromMemory(path);
    await filterBy(page, 'needle == true');
    await expect(count(page)).toContainText('counting…');
    truncateSync(path, Math.floor(statSync(path).size / 100));
    await expect(count(page)).not.toContainText('counting…', { timeout: 60_000 });
    await expect(page.locator('#st-cancel')).toBeHidden();
    await expect(page.locator('#count-progress')).toBeHidden();
    await expect(page.locator('.banner').first()).toBeVisible();
  } finally {
    // It is large, and the next browser makes its own.
    if (existsSync(path)) truncateSync(path, 0);
  }
});

/** Holds back every `view.open` with a filter until `release` is called. */
async function holdFilteredViews(page: Page): Promise<() => void> {
  const held: (() => void)[] = [];
  let isReleased = false;
  await page.routeWebSocket(/\/ws$/, (socket) => {
    const server = socket.connectToServer();
    socket.onMessage((message) => {
      const { op, spec } = JSON.parse(String(message)) as { op: string; spec?: unknown };
      if (op === 'view.open' && spec && !isReleased) held.push(() => server.send(message));
      else server.send(message);
    });
  });
  return () => {
    isReleased = true;
    for (const send of held.splice(0)) send();
  };
}

test('shows that a filter is being applied', async ({ page, run }) => {
  const release = await holdFilteredViews(page);
  await openPage(page, await run({ files: [twoThousand()] }));
  await filterBy(page, 'level == "error"');
  await expect(page.locator('#filter-summary')).toHaveText('applying…');
  release();
  await matches(page);
  await expect(page.locator('#filter-summary')).toContainText('match');
});

test('tells why a filter is refused without a place', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await filterBy(page, `msg contains "${'x'.repeat(1_100_000)}"`);
  await expect(page.locator('#filter-error')).toHaveText('This filter is too long');
  await expect(record(page, '1')).toBeVisible();
});

test('shows an estimated number and then the exact one', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = large();
  const program = await run();
  await page.goto(program.url);
  await openFromDisk(page, path);
  await expect(page.locator('#viewport .thumb')).toBeVisible();
  await page.evaluate(() => {
    const seen = new Set<string>();
    Object.assign(window, { seen });
    const look = () => {
      for (const number of document.querySelectorAll('#viewport .flow .num')) {
        if (number.textContent?.startsWith('≈')) seen.add('estimate');
      }
    };
    new MutationObserver(look).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  });
  await filterBy(page, 'level == "error"');
  await page.locator('#viewport').focus();
  await page.keyboard.press('End');
  await expect(page.locator('#st-index')).toHaveText('indexed', { timeout: 300_000 });
  await matches(page);
  expect(await page.evaluate(() => (window as unknown as { seen: Set<string> }).seen.size)).toBe(1);
  await expect.poll(async () => (await numbers(page)).every((number) => /^[\d,]+$/.test(number))).toBe(true);
  await wheel(page, -200);
  await screen(page);
  expect((await numbers(page)).join(' ')).not.toContain('≈');
});

test('filters in a zoomed list', async ({ page, run }) => {
  const path = orders();
  await openPage(page, await run({ files: [path], cwd: dirname(path) }));
  await zoomIntoOrders(page);
  await filterBy(page, 'status == "paid"');
  expect(await matches(page)).toBeGreaterThan(0);
  await screen(page);
  for (const row of await rows(page).allTextContents()) expect(row).toContain('"paid"');
});
