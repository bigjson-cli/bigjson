// Reading with a finger, in a window as small as a phone. Playwright has no swipe, so the touches
// go to the browser by its own protocol, which Chromium alone has.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { CDPSession, Page } from '@playwright/test';
import { exactTop, expect, goTo, record, rows, screen, test, toggleLook, topNumber } from './page.ts';
import { generate } from './program.ts';

test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } });
test.skip(({ browserName }) => browserName !== 'chromium', 'the touches go by the protocol of Chromium');

const LINE = 22;
type Place = [x: number, y: number];

interface Hand {
  down(...at: Place[]): Promise<void>;
  move(...at: Place[]): Promise<void>;
  lift(): Promise<void>;
  /** From one place to another. It rests at the end, unless it is `fast`. */
  swipe(from: Place, to: Place, isFast?: boolean): Promise<void>;
}

async function handOn(page: Page): Promise<Hand> {
  const cdp: CDPSession = await page.context().newCDPSession(page);
  const send = async (type: 'touchStart' | 'touchMove' | 'touchEnd', at: Place[]) => {
    await cdp.send('Input.dispatchTouchEvent', { type, touchPoints: at.map(([x, y], id) => ({ x, y, id })) });
  };
  const hand: Hand = {
    down: (...at) => send('touchStart', at),
    move: (...at) => send('touchMove', at),
    lift: () => send('touchEnd', []),
    swipe: async (from, to, isFast = false) => {
      const steps = isFast ? 4 : 10;
      await hand.down(from);
      for (let step = 1; step <= steps; step++) {
        const part = step / steps;
        await hand.move([from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part]);
      }
      // The speed is that of the last tenth of a second.
      if (!isFast) await page.waitForTimeout(150);
      await hand.lift();
    },
  };
  return hand;
}

/** How far the first record is above the top of the view. Each has one line. */
async function depth(page: Page): Promise<number> {
  await screen(page);
  return page.evaluate((line) => {
    const view = document.querySelector('#viewport')?.getBoundingClientRect();
    const row = document.querySelector('#viewport .flow .row');
    const number = Number(row?.querySelector('.num')?.textContent?.replaceAll(',', ''));
    return (number - 1) * line + (view?.top ?? 0) - (row?.getBoundingClientRect().top ?? 0);
  }, LINE);
}

const write = (folder: string, name: string, count: number): string => {
  const path = join(folder, name);
  const line = (_: unknown, at: number) =>
    `${JSON.stringify({ n: at + 1, of: name, text: 'word '.repeat(9) })}\n`;
  writeFileSync(path, Array.from({ length: count }, line).join(''));
  return path;
};

test('a swipe scrolls one file, and a fast one goes on', async ({ page, run }, testInfo) => {
  const program = await run({ files: [write(testInfo.outputPath('.'), 'a.jsonl', 2_000)] });
  await page.goto(program.url);
  await expect(record(page, '1')).toBeVisible();
  const hand = await handOn(page);
  await hand.swipe([200, 600], [200, 300]);
  expect(await depth(page)).toBeCloseTo(300, 0);
  await hand.swipe([200, 300], [200, 400]);
  expect(await depth(page)).toBeCloseTo(200, 0);
  await hand.swipe([200, 200], [200, 700]);
  expect(await depth(page)).toBe(0);

  await hand.swipe([200, 700], [200, 400], true);
  await expect.poll(() => depth(page)).toBeGreaterThan(400);
  // Neither of them was a click.
  await expect(page.locator('#viewport .row.current')).toHaveCount(0);

  await page.emulateMedia({ reducedMotion: 'reduce' });
  const before = await depth(page);
  await hand.swipe([200, 700], [200, 400], true);
  expect(await depth(page)).toBeCloseTo(before + 300, 0);
});

test('a tap opens a record, and a swipe from the same place does not', async ({ page, run }, testInfo) => {
  const program = await run({ files: [write(testInfo.outputPath('.'), 'a.jsonl', 60)] });
  await page.goto(program.url);
  const hand = await handOn(page);
  const arrow = await record(page, '20').locator('.fold').boundingBox();
  if (!arrow) throw new Error('no arrow');
  const at: Place = [arrow.x + arrow.width / 2, arrow.y + arrow.height / 2];
  await hand.swipe(at, [at[0], at[1] - 2 * LINE]);
  expect(await depth(page)).toBeCloseTo(2 * LINE, 0);
  await expect(rows(page).filter({ hasText: /^\d*"of"/ })).toHaveCount(0);
  await hand.swipe([at[0], at[1] - 2 * LINE], at);
  await hand.down(at);
  await hand.lift();
  await expect(rows(page).filter({ hasText: '"of": "a.jsonl"' }).first()).toBeVisible();
  await expect(record(page, '20')).toHaveText(/\{$/);
});

test('a tap on a row expands it, and one that stops the rows does not', async ({ page, run }, testInfo) => {
  const program = await run({ files: [write(testInfo.outputPath('.'), 'a.jsonl', 4_000)] });
  await page.goto(program.url);
  await expect(record(page, '1')).toBeVisible();
  const hand = await handOn(page);
  const open = page.locator('#viewport .flow .row.k-open');
  await hand.swipe([200, 700], [200, 200], true);
  await hand.down([200, 400]);
  await hand.lift();
  await screen(page);
  // It was still under way, or the tap would have been one.
  expect(await topNumber(page)).toBeGreaterThan(20);
  await expect(open).toHaveCount(0);
  await expect(page.locator('#viewport .row.current')).toHaveCount(0);
  await hand.swipe([200, 400], [200, 300]);
  await expect(open).toHaveCount(0);
  // Behind the time in which two taps would be a double one.
  await page.waitForTimeout(600);
  await hand.down([200, 400]);
  await hand.lift();
  await expect(open).toHaveCount(1);
  await expect(page.locator('#viewport .row.current')).toHaveCount(1);
  await expect(page.locator('.value-input')).toHaveCount(0);
});

test('a tap after a flick to an end of the list is a tap', async ({ page, run }, testInfo) => {
  const program = await run({ files: [write(testInfo.outputPath('.'), 'a.jsonl', 2_000)] });
  await page.goto(program.url);
  await expect(record(page, '1')).toBeVisible();
  const hand = await handOn(page);
  const tapOn = async (number: string) => {
    // On its number: a tap on a value would lead to the line of the value.
    const box = await record(page, number).locator('.num').boundingBox();
    if (!box) throw new Error('no row');
    await hand.down([box.x + box.width / 2, box.y + box.height / 2]);
    await hand.lift();
    await expect(record(page, number)).toHaveClass(/current/, { timeout: 2_000 });
  };
  await hand.swipe([200, 200], [200, 700], true);
  expect(await depth(page)).toBe(0);
  await tapOn('5');
  await page.keyboard.press('End');
  await expect(record(page, '2,000')).toBeVisible();
  // One of 200 pixels, after which Chromium gives a click in any case.
  await hand.swipe([200, 700], [200, 500], true);
  await screen(page);
  await tapOn('1,995');
  // And one that ends in the middle, when all rows that the finger has touched are gone.
  await hand.swipe([200, 200], [200, 700], true);
  const middle = await topNumber(page);
  expect(middle).toBeLessThan(1_940);
  await tapOn((middle + 5).toLocaleString('en-US'));
});

test('a finger that selects text moves nothing', async ({ page, run }, testInfo) => {
  const program = await run({ files: [write(testInfo.outputPath('.'), 'a.jsonl', 60)] });
  await page.goto(program.url);
  await expect(record(page, '10')).toBeVisible();
  const hand = await handOn(page);
  const word = await record(page, '10').locator('.s').first().boundingBox();
  if (!word) throw new Error('no word');
  const at: Place = [word.x + word.width / 2, word.y + word.height / 2];
  await hand.down(at);
  // Touches of the protocol never become a long press, so the page is told what one does.
  await record(page, '10')
    .locator('.s')
    .first()
    .evaluate((element) => getSelection()?.selectAllChildren(element));
  await hand.move([at[0], at[1] - 100]);
  await hand.lift();
  expect(await depth(page)).toBe(0);
});

test('two fingers zoom the page, and move no row', async ({ page, run }, testInfo) => {
  const program = await run({ files: [write(testInfo.outputPath('.'), 'a.jsonl', 60)] });
  await page.goto(program.url);
  await expect(record(page, '1')).toBeVisible();
  const hand = await handOn(page);
  await hand.down([200, 400], [200, 440]);
  for (let by = 20; by <= 200; by += 20) await hand.move([200, 400 - by], [200, 440 + by]);
  await hand.lift();
  await expect.poll(() => page.evaluate(() => visualViewport?.scale)).toBeGreaterThan(1.5);
  expect(await depth(page)).toBe(0);
});

test('a swipe goes through three files in one list', async ({ page, run }, testInfo) => {
  const folder = testInfo.outputPath('.');
  const files = ['a.jsonl', 'b.jsonl', 'c.jsonl'].map((name) => write(folder, name, 30));
  const program = await run({ files });
  await page.goto(program.url);
  await expect(rows(page).first()).toBeVisible();
  if (!(await page.locator('.all-files').isVisible())) await page.locator('#toggle-side').click();
  await page.locator('.all-files .open').click();
  if (await page.locator('.all-files').isVisible()) await page.locator('#toggle-side').click();
  const hand = await handOn(page);
  const seen = new Set<string>();
  const look = async () => {
    for (const text of await screen(page)) {
      const [, n, of] = /"n":(\d+),"of":"(\w)/.exec(text) ?? [];
      if (n && of) seen.add(`${of}${n}`);
    }
  };
  await look();
  expect(seen).toContain('a1');
  for (let turn = 0; turn < 8; turn++) {
    await hand.swipe([200, 600], [200, 200]);
    await look();
  }
  expect(seen).toContain('c30');
  expect(seen.size).toBe(90);
  for (let turn = 0; turn < 8; turn++) await hand.swipe([200, 200], [200, 600]);
  expect((await screen(page))[0]).toContain('"n":1,"of":"a.jsonl"');
});

test('a swipe reads what is far down, and the thumb goes there', async ({ page, run }) => {
  const program = await run({ files: [generate('events.jsonl', { records: 100_000 })] });
  await page.goto(program.url);
  await expect(record(page, '1')).toBeVisible();
  const hand = await handOn(page);
  await goTo(page, '50000');
  await expect.poll(() => topNumber(page)).toBe(50_000);
  await hand.swipe([200, 700], [200, 700 - 10 * LINE]);
  expect(await exactTop(page)).toBe(50_010);

  const view = await page.locator('#viewport').boundingBox();
  const thumb = await page.locator('#viewport .thumb').boundingBox();
  if (!view || !thumb) throw new Error('no scrollbar');
  const middle = thumb.y + thumb.height / 2;
  // 23 pixels from the edge is beside what is seen of it.
  const from: Place = [view.x + view.width - 23, middle];
  expect(from[0]).toBeLessThan(thumb.x);
  await hand.swipe(from, [from[0], middle - view.height / 4]);
  await expect.poll(() => topNumber(page)).toBeLessThan(30_000);
  expect(await topNumber(page)).toBeGreaterThan(15_000);
});

test('a swipe goes over wrapped lines', async ({ page, run }, testInfo) => {
  const program = await run({ files: [write(testInfo.outputPath('.'), 'a.jsonl', 60)] });
  await page.goto(program.url);
  await toggleLook(page);
  const hand = await handOn(page);
  const top = async () => (await record(page, '10').boundingBox())?.y ?? Number.NaN;
  await screen(page);
  const before = await top();
  await hand.swipe([200, 500], [200, 350]);
  await screen(page);
  expect(await top()).toBeCloseTo(before - 150, 0);
});
