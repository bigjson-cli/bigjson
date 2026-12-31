// The place of the thumb and of the status bar in a list whose first key is nearly all of the bytes,
// and where dragging and "Go to" lead in an expanded key.

import { appendFileSync, writeFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import * as editing from '../src/texts/editing.ts';
import * as pending from '../src/texts/pending.ts';
import { clickOfLine, pendingIs } from './edits.ts';
import {
  applyFilter,
  expect,
  matches,
  openPage,
  record,
  rows,
  screen,
  test,
  toggleLook,
  wheel,
} from './page.ts';

const items = (count: number) => Array.from({ length: count }, (_, n) => ({ n, name: `item ${n}` }));
/** 8 MB for the first key, 300 items for the second. */
const heavy = () => ({
  first: Array.from({ length: 40_000 }, (_, n) => ({ n, text: 'x'.repeat(150) })),
  second: items(300),
});
const query = () => ({ query: 'select 1', rows: items(300) });

const position = (page: Page) => page.locator('#st-position');
/** The percentage in the status bar. */
async function percent(page: Page): Promise<number> {
  return Number(/([\d.]+)%/.exec((await position(page).textContent()) ?? '')?.[1]);
}
/** The place of the thumb in its track, in percent. */
const thumb = (page: Page) =>
  page.evaluate(() => {
    const track = document.querySelector('#viewport .track') as HTMLElement;
    const thumb = track.querySelector('.thumb') as HTMLElement;
    const [outer, inner] = [track.getBoundingClientRect(), thumb.getBoundingClientRect()];
    return (100 * (inner.top - outer.top)) / (outer.height - inner.height);
  });
async function expectPlace(page: Page, wanted: number): Promise<void> {
  await expect.poll(async () => Math.abs((await percent(page)) - wanted)).toBeLessThan(0.3);
  await expect.poll(async () => Math.abs((await thumb(page)) - wanted)).toBeLessThan(0.6);
}
const goTo = async (page: Page, text: string) => {
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill(text);
  await page.keyboard.press('Enter');
};
/** Expands the second key, and goes to the first line. */
async function expandSecond(page: Page): Promise<void> {
  await expect(rows(page)).toHaveCount(2);
  await rows(page).nth(1).locator('[data-act="fold"]').first().click();
  await expect.poll(() => rows(page).count()).toBeGreaterThan(10);
  await screen(page);
}

for (const [name, make] of [
  ['heavy.json', heavy],
  ['query.json', query],
] as const) {
  test(`the place in the lines of ${name}`, async ({ page, run }, testInfo) => {
    const path = testInfo.outputPath(name);
    writeFileSync(path, JSON.stringify(make(), null, 2));
    await openPage(page, await run({ files: [path] }));
    await expandSecond(page);
    await expectPlace(page, 0);

    await goTo(page, '50%');
    await expectPlace(page, 50);
    await goTo(page, 'last');
    await expectPlace(page, 100);
    await page.locator('#viewport').hover();
    await wheel(page, -3, 100);
    await expect.poll(() => percent(page)).toBeLessThan(100);
    expect(await percent(page)).toBeGreaterThan(97);

    // To the middle of the open key with the thumb.
    const track = await page.locator('#viewport .track').boundingBox();
    const at = await page.locator('#viewport .thumb').boundingBox();
    if (!track || !at) throw new Error('No scrollbar');
    const x = at.x + at.width / 2;
    await page.mouse.move(x, at.y + at.height / 2);
    await page.mouse.down();
    await page.mouse.move(x, track.y + track.height / 2, { steps: 5 });
    await expectPlace(page, 50);
    await page.mouse.up();
    await page.mouse.move(x - 300, track.y + track.height / 2);
    await expectPlace(page, 50);
    // It is an item of the open key, and not its first line.
    await expect(
      rows(page)
        .filter({ hasText: /"n": 14\d/ })
        .first(),
    ).toBeVisible();
  });
}

test('a record that comes to a followed file counts at once', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('grows.jsonl');
  const lines = (count: number) => Array.from({ length: count }, (_, n) => `{"n":${n}}\n`).join('');
  writeFileSync(path, `{"text":"${'x'.repeat(100_000)}"}\n${lines(99)}`);
  await openPage(page, await run({ files: [path] }));
  await goTo(page, 'last');
  await expectPlace(page, 100);
  await goTo(page, '50%');
  await expectPlace(page, 50);
  const first = (await screen(page))[0];
  appendFileSync(path, lines(100));
  await expect(page.locator('#st-records')).toHaveText('200 records');
  // The rows stay, and there are more below them.
  await expect.poll(() => percent(page)).toBeLessThan(30);
  expect(await percent(page)).toBeGreaterThan(10);
  expect((await screen(page))[0]).toBe(first);
});

test('a long list counts bytes, and a share leads into its open record', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('long.jsonl');
  const small = Array.from({ length: 2_000 }, (_, n) => `{"n":${10_000 + n},"text":"${'y'.repeat(80)}"}\n`);
  const large = `${JSON.stringify({ rows: Array.from({ length: 30_000 }, (_, n) => 100_000 + n) })}\n`;
  writeFileSync(path, [...small, large, ...small].join(''));
  await openPage(page, await run({ files: [path] }));
  await goTo(page, '2001');
  await expect(rows(page).first().locator('.num')).toHaveText('2,001');
  await rows(page).first().locator('[data-act="fold"]').first().click();
  await expect(rows(page).nth(1)).toContainText('rows');
  await goTo(page, '50%');
  await expectPlace(page, 50);
  await expect(position(page)).toContainText('2,001');
  const seen = await screen(page);
  expect(
    seen.some((row) => /11[45]\d{3}/.test(row)),
    seen.join('\n'),
  ).toBe(true);
});

/** Scrolls down until the end, and gives every place that the thumb had, also for one frame. */
async function placesDown(page: Page): Promise<number[]> {
  await page.evaluate(() => {
    const track = document.querySelector('#viewport .track') as HTMLElement;
    const thumb = track.querySelector('.thumb') as HTMLElement;
    const seen: number[] = [];
    Object.assign(window, { seen });
    const note = () => seen.push(Number(/-?[\d.e-]+(?=px)/.exec(thumb.style.transform)?.[0]));
    note();
    new MutationObserver(note).observe(thumb, { attributes: true, attributeFilter: ['style'] });
  });
  await expect(async () => {
    await wheel(page, 700, 3);
    expect(await percent(page)).toBe(100);
  }).toPass({ intervals: [20] });
  return page.evaluate(() => (window as unknown as { seen: number[] }).seen);
}
const isSteady = (places: readonly number[]) =>
  places.every((place, at) => at === 0 || place >= (places[at - 1] as number) - 0.01);

test('scrolling down never moves the thumb up, in a list of a thousand', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('uneven.jsonl');
  const line = (n: number) => (n < 100 ? `"${'x'.repeat(20_000)}"\n` : `"${1e6 + n}-${'y'.repeat(10)}"\n`);
  writeFileSync(path, Array.from({ length: 1_000 }, (_, n) => line(n)).join(''));
  await openPage(page, await run({ files: [path] }));
  const places = await placesDown(page);
  expect(places.length).toBeGreaterThan(20);
  expect(isSteady(places), places.join(' ')).toBe(true);
});

test('nor in many short files of which only the next ones are open', async ({ page, run }, testInfo) => {
  const files = Array.from({ length: 14 }, (_, file) => {
    const path = testInfo.outputPath(`${10 + file}.jsonl`);
    const text = file < 2 ? 'x'.repeat(3_000) : 'y';
    writeFileSync(path, Array.from({ length: 40 }, (_, n) => `{"n":${n},"text":"${text}"}\n`).join(''));
    return path;
  });
  await openPage(page, await run({ files }));
  await page.locator('.all-files').getByRole('checkbox').click();
  await expect(page.locator('#viewport .thumb')).toBeVisible();
  await page.evaluate(() => {
    const thumb = document.querySelector('#viewport .thumb') as HTMLElement;
    const seen: number[] = [];
    Object.assign(window, { seen });
    const note = () => seen.push(Number(/-?[\d.e-]+(?=px)/.exec(thumb.style.transform)?.[0]));
    new MutationObserver(note).observe(thumb, { attributes: true, attributeFilter: ['style'] });
  });
  await expect(async () => {
    await wheel(page, 200, 3);
    expect(await thumb(page)).toBeGreaterThan(99.9);
  }).toPass({ intervals: [20] });
  const places = await page.evaluate(() => (window as unknown as { seen: number[] }).seen);
  expect(places.length).toBeGreaterThan(10);
  expect(isSteady(places), places.join(' ')).toBe(true);
});

test('lines that come to a file change its unit once, and only past the limit', async ({
  page,
  run,
}, testInfo) => {
  const path = testInfo.outputPath('limit.jsonl');
  const line = (n: number) => `{"n":${n},"text":"${n < 100 ? 'x'.repeat(3_000) : ''}"}\n`;
  writeFileSync(path, Array.from({ length: 399 }, (_, n) => line(n)).join(''));
  await openPage(page, await run({ files: [path] }));
  await goTo(page, '200');
  await expect(rows(page).first().locator('.num')).toHaveText('200');
  const inLines = await percent(page);
  expect(inLines).toBeLessThan(56);
  expect(inLines).toBeGreaterThan(49);
  for (let n = 399; n < 405; n++) {
    appendFileSync(path, line(n));
    await expect(page.locator('#st-records')).toHaveText(`${n + 1} records`);
    // Up to 400 the lines count, and the bytes from then on.
    if (n < 400) await expect.poll(() => percent(page)).toBeLessThan(56);
    else await expect.poll(() => percent(page)).toBeGreaterThan(90);
  }
  // Seven records less, and it is saved: 398 are left. It does not go back.
  for (let n = 0; n < 7; n++) {
    await clickOfLine(page, record(page, `${201 + n}`), editing.deleteRecord);
    await pendingIs(page, n + 1);
    expect(await percent(page)).toBeGreaterThan(90);
  }
  await page.keyboard.press('ControlOrMeta+s');
  await page.getByRole('button', { name: pending.saveAnyway }).click(); // it was written to just now
  await expect(page.locator('#st-records')).toHaveText('398 records');
  await screen(page);
  await expect.poll(() => percent(page)).toBeGreaterThan(90);
});

test('an edit and its undo leave the thumb where it is', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('edited.jsonl');
  const line = (n: number) => `{"n":${n},"text":"${n < 100 ? 'x'.repeat(3_000) : ''}"}\n`;
  writeFileSync(path, Array.from({ length: 1_500 }, (_, n) => line(n)).join(''));
  await openPage(page, await run({ files: [path] }));
  await placesDown(page);
  await goTo(page, '700');
  await expect(rows(page).first().locator('.num')).toHaveText('700');
  await screen(page);
  const before = await thumb(page);
  await clickOfLine(page, record(page, '705'), editing.deleteRecord);
  await pendingIs(page, 1);
  await screen(page);
  expect(await thumb(page)).toBeCloseTo(before, 1);
  await page.keyboard.press('ControlOrMeta+z');
  await pendingIs(page, 0);
  await screen(page);
  expect(await thumb(page)).toBeCloseTo(before, 1);
});

test('added lines do not throw the thumb, not for one frame', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('added.jsonl');
  const line = (n: number) => `{"n":${n},"text":"${n < 100 ? 'x'.repeat(3_000) : ''}"}\n`;
  writeFileSync(path, Array.from({ length: 1_500 }, (_, n) => line(n)).join(''));
  await openPage(page, await run({ files: [path] }));
  await placesDown(page);
  await wheel(page, -700, 22);
  await screen(page);
  const before = await thumb(page);
  const from = await page.evaluate(() => (window as unknown as { seen: number[] }).seen.length);
  for (let n = 1_500; n < 1_505; n++) {
    appendFileSync(path, line(n));
    await expect(page.locator('#st-records')).toHaveText(`${(n + 1).toLocaleString('en')} records`);
    await screen(page);
  }
  expect(await thumb(page)).toBeCloseTo(before, 0);
  const seen = await page.evaluate(() => (window as unknown as { seen: number[] }).seen);
  const places = seen.slice(from - 1);
  expect(Math.max(...places) - Math.min(...places), places.join(' ')).toBeLessThan(3);
});

/** 300 equal records of 18 KB. Of an expanded one most lines stand behind what the page has at first. */
function notesFile(path: string, count = 300): void {
  const notes = Array.from({ length: 60 }, (_, n) => `${n} `.padEnd(170, 'x'));
  const values = Array.from({ length: 1_500 }, (_, n) => 100_000 + n);
  const line = (n: number) => `${JSON.stringify({ n: 1_000 + n, notes, values })}\n`;
  writeFileSync(path, Array.from({ length: count }, (_, n) => line(n)).join(''));
}
async function expandAll(page: Page): Promise<void> {
  await page.locator('#view-menu').click();
  await page.getByRole('menuitemradio', { name: 'All' }).click();
  await page.keyboard.press('Escape');
  await expect.poll(() => rows(page).count()).toBeGreaterThan(20);
}

test('a filter, its end, Wrap and Reload set the thumb to the true place', async ({
  page,
  run,
}, testInfo) => {
  const path = testInfo.outputPath('notes.jsonl');
  notesFile(path);
  await openPage(page, await run({ files: [path] }));
  await expandAll(page);
  await goTo(page, '150');
  await expectPlace(page, 49.7);
  await applyFilter(page, 'n < 1200');
  expect(await matches(page)).toBe(200);
  await expectPlace(page, 74.5);
  await wheel(page, 22, 4);
  await expectPlace(page, 74.5);
  await applyFilter(page, 'n >= 0');
  expect(await matches(page)).toBe(300);
  await expectPlace(page, 49.7);
  await toggleLook(page);
  await goTo(page, '150');
  await expectPlace(page, 49.7);
  await toggleLook(page);
  await applyFilter(page, '');
  await expectPlace(page, 49.7);
  notesFile(path, 290);
  await page.locator('.banner.disk').getByRole('button', { name: 'Reload' }).click();
  await expect(page.locator('#st-records')).toHaveText('290 records');
  await expectPlace(page, 51.4);
});

test('all records expanded: each turn of the wheel moves the thumb its way, without a leap', async ({
  page,
  run,
}, testInfo) => {
  const path = testInfo.outputPath('notes.jsonl');
  notesFile(path);
  await openPage(page, await run({ files: [path] }));
  await expandAll(page);
  const number = async () =>
    Number(/[\d,]+/.exec((await position(page).textContent()) ?? '')?.[0].replace(',', ''));
  for (const pixels of [230 * 22, 545 * 22]) {
    await goTo(page, 'first');
    await expect.poll(() => thumb(page)).toBe(0);
    let before = 0;
    for (let turn = 0; turn < 40; turn++) {
      await wheel(page, pixels);
      await screen(page);
      const [now, record] = [await thumb(page), await number()];
      expect(now).toBeGreaterThan(before);
      expect(now - before).toBeLessThan(5);
      if (record > 10) expect(Math.abs(now - (100 * (record - 0.5)) / 300)).toBeLessThan(3);
      before = now;
    }
    await wheel(page, -22);
    await screen(page);
    const up = await thumb(page);
    expect(up).toBeLessThan(before);
    expect(up).toBeGreaterThan(before - 1);
  }
});

test('a line that is added while one scrolls down does not throw the thumb back', async ({
  page,
  run,
}, testInfo) => {
  const path = testInfo.outputPath('grows.jsonl');
  // The first hundred say little of the lines of the others.
  const msg = Array.from({ length: 40 }, (_, n) => `${n} `.padEnd(140, 'x'));
  const stats = Array.from({ length: 300 }, (_, n) => ({ a: n, b: n }));
  const line = (n: number) => `${JSON.stringify(n < 100 ? { n, msg } : { n, stats })}\n`;
  writeFileSync(path, Array.from({ length: 200 }, (_, n) => line(n)).join(''));
  await openPage(page, await run({ files: [path] }));
  await expandAll(page);
  let before = await thumb(page);
  const places = [before];
  for (let added = 0; added < 12; added++) {
    for (let turn = 0; turn < 8; turn++) {
      await wheel(page, 68 * 22);
      await screen(page);
      places.push(await thumb(page));
    }
    appendFileSync(path, '{"n":1}\n');
    await expect(page.locator('#st-records')).toHaveText(`${201 + added} records`);
    await screen(page);
    places.push(await thumb(page));
  }
  for (const place of places.slice(1)) {
    // The three lines of a new record are a small part of all, and move it by no more than that.
    expect(place, places.map((one) => one.toFixed(2)).join(' ')).toBeGreaterThanOrEqual(before - 0.05);
    before = place;
  }
  expect(before).toBeGreaterThan(20);
});

test('many lines that are added move the thumb by their share', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('log.jsonl');
  const lines = (from: number, to: number) =>
    Array.from({ length: to - from }, (_, n) => `{"n":${from + n}}\n`).join('');
  writeFileSync(path, lines(0, 100));
  await openPage(page, await run({ files: [path] }));
  await wheel(page, 22, 36);
  await expect(rows(page).first().locator('.num')).toHaveText('37');
  await expect.poll(() => percent(page)).toBeGreaterThan(45);
  appendFileSync(path, lines(100, 300));
  await expect(page.locator('#st-records')).toHaveText('300 records');
  await expect.poll(() => percent(page)).toBeLessThan(20);
  await screen(page);
  const now = await thumb(page);
  await expect(rows(page).first().locator('.num')).toHaveText('37');
  await goTo(page, 'first');
  await expect.poll(() => thumb(page)).toBe(0);
  await goTo(page, '37');
  await expect.poll(() => thumb(page)).toBeCloseTo(now, 3);
});
