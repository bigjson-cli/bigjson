// Filtering with the real program: typing, the count, the marks, searching, the
// strip and the history, and what the reviews of the server found.

import { appendFileSync, copyFileSync, existsSync, readFileSync, statSync, truncateSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as filters from '../src/texts/filters.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import * as records from '../src/texts/records.ts';
import * as sidebar from '../src/texts/sidebar.ts';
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

/** The note while a search runs; its group is the count. */
const CHECKED = records.searchingChecked(7).replace('7', '([\\d,]+)');

/** Opens the Open dialog of a loaded page and opens a file from the disk, not from the memory. */
async function openFromDisk(page: Page, path: string): Promise<void> {
  await page.locator('#empty-open').click();
  await page.getByRole('combobox', { name: pending.path }).fill(path);
  const open = page.getByRole('button', { name: sidebar.openFile, exact: true });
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

test('a typed condition is applied by Enter', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  await page.keyboard.press('/');
  await page.keyboard.type('latency_ms > 500');
  // With the answer for the last letter the list has nothing to offer, and is gone.
  await answered(page, '500');
  await expect(page.getByRole('listbox', { name: layout.completions })).toBeHidden();
  await page.keyboard.press('Enter');
  await matches(page);
  await expect(query(page)).toBeFocused();
  await expect(query(page)).toHaveValue('latency_ms > 500');
});

test('keeps the record on top', async ({ page, run }) => {
  const path = hundredThousand();
  await openPage(page, await run({ files: [path] }));
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill('50%');
  await page.keyboard.press('Enter');
  await expect(record(page, '1')).toHaveCount(0);
  // Until the index has come so far, the number is an estimate, with a sign before it.
  await expect.poll(() => topNumber(page)).toBeGreaterThan(40_000);
  const before = await topNumber(page);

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
  // The first record. While the file is indexed, it has no number yet, or an estimate.
  const first = rows(page).first();
  await expect(first).toContainText('{"ts":"2026-12-01T00:00:00.');
  await expect(first.locator('.num')).toHaveText(/^(≈?1)?$/);
  // What was read while opening is taken out again, so that the search takes long.
  dropFromMemory(path);
  await page.evaluate((note) => {
    const seen = { searched: new Set<string>(), counting: new Set<string>() };
    Object.assign(window, { seen });
    const look = () => {
      const view = document.querySelector('#viewport')?.textContent ?? '';
      const searched = new RegExp(note).exec(view)?.[1];
      if (searched) seen.searched.add(searched);
      const status = document.querySelector('#st-count')?.textContent ?? '';
      if (status.startsWith('Counting…')) seen.counting.add(status);
    };
    new MutationObserver(look).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  }, CHECKED);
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
  let windows = 0;
  page.on('websocket', (socket) => {
    socket.on('framesent', ({ payload }) => {
      if ((JSON.parse(String(payload)) as { op: string }).op === 'view.window') windows += 1;
    });
  });
  await openPage(page, await run({ files: [path] }));
  dropFromMemory(path);
  await filterBy(page, 'needle == true');
  await page.locator('#st-cancel').click();
  await expect(count(page)).toHaveText(/^Counting stopped at <?\d+%$/);
  await expect(page.locator('#st-cancel')).toBeHidden();
  await expect(page.locator('#count-progress')).toBeHidden();
  // The search too: no note says that it goes on, and nothing is dim.
  const viewport = page.locator('#viewport');
  const searchOn = viewport.getByRole('button', { name: records.searchOn });
  await expect(searchOn).toBeVisible();
  await expect(viewport).toContainText(records.searchStopped);
  await expect(viewport.getByText(records.searching)).toBeHidden();
  await expect(viewport.locator('.flow.waiting')).toHaveCount(0);
  // What has to come after a window that would have been asked for by itself.
  const asked = windows;
  await filterBy(page, 'level ==');
  await expect(page.locator('#filter-error')).toBeVisible();
  expect(windows).toBe(asked);

  await searchOn.click();
  await expect(rows(page).filter({ hasText: '"needle"' })).toBeVisible({ timeout: 300_000 });
  await expect(searchOn).toBeHidden();
});

test('Continue the search goes to where a stopped jump was going', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = needle();
  await openPage(page, await run({ files: [path] }));
  await filterBy(page, '$line < 260 or needle == true');
  await expect(record(page, '1')).toBeVisible();
  await query(page).blur();
  dropFromMemory(path);
  // The only match behind 40% is the last line of the file.
  await page.locator('#viewport').focus();
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill('40%');
  await page.keyboard.press('Enter');
  await page.locator('#st-cancel').click();
  const searchOn = page.getByRole('button', { name: records.searchOn });
  await expect(searchOn).toBeFocused();
  await expect(record(page, '1')).toBeVisible();
  await searchOn.click();
  await expect(rows(page).filter({ hasText: '"needle"' })).toBeVisible({ timeout: 300_000 });
  await expect(searchOn).toBeHidden();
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
  await expect(count(page)).toContainText('Counting…');
  times.length = 0;
  let during = 0;
  await page.locator('#viewport').hover();
  for (let turn = 0; turn < 200; turn++) {
    await page.mouse.wheel(0, 600);
    if ((await count(page).textContent())?.startsWith('Counting…')) during = turn + 1;
  }
  await screen(page);
  await expect.poll(() => sent.size, { message: 'every window was answered' }).toBe(0);
  const sorted = [...times].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)] ?? 0;
  const note = `${times.length} windows, median ${median.toFixed(1)} ms, largest ${sorted.at(-1)?.toFixed(1)} ms, ${during} of 200 wheel events during the count`;
  testInfo.annotations.push({ type: 'windows', description: note });
  console.log(`${testInfo.project.name}: ${note}`);
  expect(times.length, note).toBeGreaterThan(5);
  expect(during, note).toBeGreaterThanOrEqual(20);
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
  const group = page.getByRole('group', { name: records.lineActions });
  await record(page, '20').locator('.gut').click();
  await group.getByRole('button', { name: records.filterByThis }).click();
  // Without a picked value the menu says so; a click on a value picks it.
  await page.keyboard.press('Escape');
  await record(page, '20')
    .locator('[data-path]', { hasText: /^"(info|warn|error|debug)"$/ })
    .first()
    .click();
  await group.getByRole('button', { name: records.filterByThis }).click();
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
  await group.getByRole('button', { name: common.more }).click();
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
  const list = page.getByRole('dialog', { name: filterBar.recentFilters });
  const entries = list.locator('button.item .text');
  await page.locator('#filter-history').click();
  await expect(entries).toHaveText(['status >= 500', 'level == "error"', 'Clear history']);
  await list
    .locator('.item-row', { hasText: 'level == "error"' })
    .getByRole('button', { name: 'Add star' })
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
    await expect(count(page)).toContainText('Counting…');
    truncateSync(path, Math.floor(statSync(path).size / 100));
    await expect(count(page)).not.toContainText('Counting…', { timeout: 60_000 });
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
  await expect(page.locator('#filter-summary')).toHaveText('Applying…');
  release();
  await matches(page);
  await expect(page.locator('#filter-summary')).toContainText('match');
});

for (const before of ['', 'level == "warn"']) {
  test(`Esc calls back a filter that is being applied${before && ', and keeps the earlier one'}`, async ({
    page,
    run,
  }) => {
    const sent: string[] = [];
    page.on('websocket', (socket) => {
      socket.on('framesent', ({ payload }) => sent.push((JSON.parse(String(payload)) as { op: string }).op));
    });
    let release = () => {};
    let isHolding = false;
    await page.routeWebSocket(/\/ws$/, (socket) => {
      const server = socket.connectToServer();
      socket.onMessage((message) => {
        const { op, spec } = JSON.parse(String(message)) as { op: string; spec?: unknown };
        if (isHolding && op === 'view.open' && spec) release = () => server.send(message);
        else server.send(message);
      });
    });
    await openPage(page, await run({ files: [twoThousand()] }));
    if (before) {
      await filterBy(page, before);
      await matches(page);
    }
    const shown = await screen(page);
    const counted = (await count(page).textContent()) ?? '';

    isHolding = true;
    await filterBy(page, 'level == "error"');
    await expect(page.locator('#filter-summary')).toHaveText('Applying…');
    await query(page).press('Escape');
    await expect(query(page)).toHaveValue(before);
    const closed = sent.filter((op) => op === 'view.close').length;
    release();
    // The view comes, and is closed at once: nobody wants it.
    await expect.poll(() => sent.filter((op) => op === 'view.close').length).toBeGreaterThan(closed);
    await expect(query(page)).toHaveValue(before);
    await expect(page.locator('#filter-summary')).not.toContainText('apply');
    expect(await screen(page)).toEqual(shown);
    expect((await count(page).textContent()) ?? '').toBe(counted);
    await page.locator('#filter-history').click();
    const entries = page.getByRole('dialog', { name: filterBar.recentFilters }).locator('button.item .text');
    await expect(entries).toHaveText(before ? [before, 'Clear history'] : []);
  });
}

test('tells why a filter is refused without a place', async ({ page, run }) => {
  await openPage(page, await run({ files: [twoThousand()] }));
  // WebKit cuts the text of a field at 524,288 characters, so the text is long in
  // bytes and not in characters: each of these takes three.
  await filterBy(page, `msg contains "${'€'.repeat(400_000)}"`);
  await expect(page.locator('#filter-error')).toHaveText(filters.tooLong);
  await expect(record(page, '1')).toBeVisible();
});

/** A message of the program, as far as this test changes it. */
interface Told {
  ev?: string;
  records?: unknown;
  view?: { records: number | null; end: number | null };
  file?: { records: number | null };
  files?: { id: number; size: number; records: number | null }[];
}

/**
 * The page is told that the file is not indexed yet: no number of records, an estimate
 * for each record, and no `index.progress`, until `release` is called. The release
 * program has nothing that holds its index back, and an index that is raced against
 * is sometimes done first. So it is what the page is told that is held.
 */
async function holdTheIndex(page: Page, total: number): Promise<() => void> {
  let isHeld = true;
  let finish = () => {};
  await page.routeWebSocket(/\/ws$/, (socket) => {
    const server = socket.connectToServer();
    server.onMessage((data) => {
      const message = JSON.parse(String(data)) as Told;
      for (const { id, size } of message.files ?? []) {
        finish = () => {
          const facts = { file: id, container: [], bytes: size, records: total, done: true };
          socket.send(JSON.stringify({ ev: 'index.progress', ...facts }));
        };
      }
      if (!isHeld) socket.send(data);
      else if (message.ev !== 'index.progress') {
        if (Array.isArray(message.records)) {
          message.records = (message.records as { number: number }[]).map((record) => {
            return { ...record, number: null, estimate: record.number };
          });
        }
        if (message.view) Object.assign(message.view, { records: null, end: null });
        for (const file of [message.file, ...(message.files ?? [])])
          if (file instanceof Object) file.records = null;
        socket.send(JSON.stringify(message));
      }
    });
  });
  return () => {
    isHeld = false;
    finish();
  };
}

test('shows an estimated number and then the exact one', async ({ page, run }) => {
  const release = await holdTheIndex(page, 2_000);
  await page.goto((await run({ files: [twoThousand()] })).url);
  // Not `openPage`: it waits for a record with the number 1, which none has yet.
  await expect(rows(page).first()).toBeVisible();
  await filterBy(page, 'level == "error"');
  await matches(page);
  await screen(page);
  await expect(page.locator('#st-index')).toHaveText(/^indexing/);
  const estimates = await numbers(page);
  expect(estimates.length).toBeGreaterThan(5);
  for (const number of estimates) expect(number).toMatch(/^≈[\d,]+$/);

  release();
  await expect(page.locator('#st-index')).toHaveText('indexed');
  await expect.poll(() => numbers(page)).toEqual(estimates.map((number) => number.slice(1)));
});

/** The numbers of the rows, as they were seen at any moment, that are estimates. */
const watchForEstimates = (page: Page) =>
  page.evaluate(() => {
    const seen = new Set<string>();
    Object.assign(window, { seen });
    const look = () => {
      for (const number of document.querySelectorAll('#viewport .flow .num')) {
        if (number.textContent?.startsWith('≈')) seen.add(number.textContent);
      }
    };
    new MutationObserver(look).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  });

// The test above holds what the page is told. This one takes what the program says,
// and so races its index: it has three tries.
test('shows an estimate of the program before the index is done', async ({ page, run }) => {
  skipElsewhere();
  test.setTimeout(600_000);
  const path = large();
  let estimates = 0;
  for (let attempt = 1; attempt <= 3 && estimates === 0; attempt++) {
    const program = await run();
    await page.goto(program.url);
    await openFromDisk(page, path);
    await expect(page.locator('#viewport .thumb')).toBeVisible();
    await watchForEstimates(page);
    await page.locator('#viewport').focus();
    await page.keyboard.press('End');
    await expect(page.locator('#st-index')).toHaveText('indexed', { timeout: 300_000 });
    estimates = await page.evaluate(() => (window as unknown as { seen: Set<string> }).seen.size);
    await program.stop();
  }
  expect(estimates, 'estimated numbers seen in three tries').toBeGreaterThan(0);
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
