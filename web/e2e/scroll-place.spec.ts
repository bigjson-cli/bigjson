// The place of the thumb and of the status bar in a list whose first key is nearly all of the bytes,
// and where dragging and "Go to" lead in an expanded key.

import { appendFileSync, writeFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import { expect, openPage, rows, screen, test, wheel } from './page.ts';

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
  expect(Math.abs((await thumb(page)) - wanted)).toBeLessThan(0.6);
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
