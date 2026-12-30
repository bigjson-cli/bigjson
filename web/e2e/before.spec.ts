// A session of a bigjson from before: what it held of stages is still there, and what it showed is
// one filter.

import { createHash, randomBytes } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { TestInfo } from '@playwright/test';
import * as popup from '../src/texts/filter_popup.ts';
import * as filters from '../src/texts/filters.ts';
import * as stages from '../src/texts/stages.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { applied, exactTop, expect, matches, search, sessionButton, test } from './page.ts';

/**
 * The first line of the state as the release 0.2.0 has written it, with `FILE` for the path. Three
 * stages: `errors`, the rest of `n > 500` in it, which is shown with `n > 100` in the bar, and
 * `n > 50` below that.
 */
const STATE = String.raw`{"format":1,"name":"work","usedAt":1798636048838,"files":[{"key":"3f315486256d804f","path":"FILE","origin":{"from":"named"}}],"view":{"active":"FILE","places":[{"file":"FILE","container":[],"filter":"n > 100","anchor":{"id":"4990","line":0,"px":0.0},"fraction":0.2,"stages":[{"id":1,"name":"errors","text":"level == \"error\"","anchor":{"id":"10090","line":0,"px":0.0},"fraction":0.4},{"id":2,"parent":1,"text":"n > 500","rest":true,"anchor":{"id":"4990","line":0,"px":0.0},"fraction":0.2},{"id":3,"parent":2,"text":"n > 50","fraction":0.0}],"stage":2}]},"history":[]}`;
const STAGES = /"stages":(\[.*?\])/;
const ID = 'work-30f7ebfc';

const hash = (...parts: (string | Buffer)[]): Buffer => {
  const all = createHash('sha256');
  for (const part of parts) all.update(part);
  return all.digest();
};
/** `Seal::within` of the program. */
const within = (secret: Buffer, kind: string, name: string): Buffer => {
  const lengths = Buffer.alloc(16);
  lengths.writeBigUInt64LE(BigInt(kind.length), 0);
  lengths.writeBigUInt64LE(BigInt(name.length), 8);
  return hash(secret, lengths, kind, name);
};

const args = ['--session', 'work'];

/** Puts a session with this state, and the file of it, where the next start finds them. */
function prepare(testInfo: TestInfo, made: string) {
  const levels = ['error', 'info', 'warn', 'debug'];
  const line = (n: number) => `${JSON.stringify({ n, level: levels[n % 4] })}\n`;
  const path = testInfo.outputPath('logs.jsonl');
  writeFileSync(path, Array.from({ length: 1_000 }, (_, n) => line(n)).join(''));
  const data = testInfo.outputPath('data');

  // The state is sealed with the secret of the user.
  const own = join(data, 'data');
  const secret = randomBytes(32);
  const state = made.replaceAll('"FILE"', () => JSON.stringify(path));
  const seal = hash(within(within(secret, 'session', ID), 'state', ''), hash(state));
  const folder = join(own, 'sessions', ID);
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(own, 'key'), secret, { mode: 0o600 });
  writeFileSync(join(folder, 'session.jsonl'), `${state}\n{"seal":"${seal.toString('hex')}"}\n`);
  const onDisk = () => readFileSync(join(folder, 'session.jsonl'), 'utf8').split('\n')[0] ?? '';
  return { data, state, onDisk };
}

test('a session of 0.2.0 with stages', async ({ page, run }, testInfo) => {
  const { data, state, onDisk } = prepare(testInfo, STATE);
  const first = await run({ args, data });
  await page.goto(first.url);
  await expect(sessionButton(page)).toContainText('work');
  // Every fourth from 104 to 500, with the record at the top that stood there.
  await expect(applied(page)).toContainText('level == "error"');
  await expect(applied(page)).toContainText('n > 100');
  expect(await matches(page)).toBe(100);
  await expect.poll(() => exactTop(page)).toBe(201);
  const note = page.locator('.toast').filter({ hasText: viewBar.stagesJoined });
  await expect(note).toBeVisible();
  const filter = await applied(page).textContent();

  // Each stage is in `Recent`, and a click puts the way to it into the draft.
  await page.locator('#filter-button').click();
  const dialog = page.locator('.filter-popup');
  await dialog.getByRole('tab', { name: popup.recent }).click();
  const before = dialog.locator('.list section');
  await expect(before.getByRole('heading')).toHaveText(viewBar.recentStages);
  await expect(before.locator('button.use')).toHaveText(['errors', stages.restOf('n > 500'), 'n > 50']);
  await before.locator('button.use').first().click();
  await page.locator('#popup-code').click();
  await expect(page.locator('.code-area')).toHaveValue('level == "error"');
  await expect(applied(page)).toHaveText(filter ?? '');
  await page.keyboard.press('Escape');

  // The next save names no stage any more, and the tree stays letter by letter.
  await search(page, 'level');
  await expect.poll(onDisk).toContain('"search":"level"');
  expect(onDisk()).not.toContain('"stage":');
  expect(STAGES.exec(onDisk())?.[1]).toBe(STAGES.exec(state)?.[1]);
  await first.stop();

  await page.goto((await run({ args, data })).url);
  await expect(applied(page)).toHaveText(filter ?? '');
  expect(await matches(page)).toBe(100);
  await expect(note).toHaveCount(0);
  expect(STAGES.exec(onDisk())?.[1]).toBe(STAGES.exec(state)?.[1]);
});

test('twenty stages below each other, and a filter in the bar', async ({ page, run }, testInfo) => {
  // As many as a list could have. The filter of the bar makes one link more.
  const stages = Array.from({ length: 20 }, (_, at) => ({
    ...{ id: at + 1, ...(at > 0 && { parent: at }) },
    ...{ text: `n > ${at}`, fraction: 0 },
  }));
  const made = JSON.parse(STATE);
  Object.assign(made.view.places[0], { filter: 'level == "error"', stages, stage: 20 });
  delete made.view.places[0].anchor;
  const { data } = prepare(testInfo, JSON.stringify(made));
  await page.goto((await run({ args, data })).url);
  await expect(page.locator('.toast').filter({ hasText: viewBar.stagesJoined })).toBeVisible();
  // Every fourth from 20 to 996.
  expect(await matches(page)).toBe(245);
});

test('stages that are too long for one filter are left in Recent', async ({ page, run }, testInfo) => {
  // A filter has 100 patterns at most: each stage alone has fewer, and the way to the second has more.
  const patterns = (from: number) =>
    Array.from({ length: 60 }, (_, at) => `level matches /${from + at}|./`).join(' and ');
  const made = JSON.parse(STATE);
  Object.assign(made.view.places[0], {
    ...{ filter: 'n > 100', stage: 2 },
    stages: [
      { id: 1, name: 'first', text: patterns(1), fraction: 0 },
      { id: 2, parent: 1, name: 'second', text: patterns(61), fraction: 0 },
    ],
  });
  delete made.view.places[0].anchor;
  const { data } = prepare(testInfo, JSON.stringify(made));
  await page.goto((await run({ args, data })).url);
  await expect(page.locator('.toast').filter({ hasText: viewBar.stagesNotJoined })).toBeVisible();
  // All records, and the filter that stood in the bar waits as the draft.
  await expect(applied(page)).toBeHidden();
  await expect(page.locator('#st-count')).toBeHidden();
  await expect(page.locator('#filter-differs')).toBeVisible();
  await page.locator('#filter-differs').click();
  await page.locator('#popup-code').click();
  const code = page.locator('.code-area');
  await expect(code).toHaveValue('n > 100');

  const dialog = page.locator('.filter-popup');
  await dialog.getByRole('tab', { name: popup.recent }).click();
  const before = dialog.locator('.list section button.use');
  await expect(before).toHaveText(['first', 'second']);
  // The way to the first one fits, and the way to the second says why not.
  await before.first().click();
  await expect(code).toHaveValue(patterns(1));
  await before.last().click();
  await expect(
    page.locator('.toast, .popup-state, .lists-note').getByText(filters.tooManyStagePatterns(100)),
  ).toBeVisible();
});

for (const width of [1280, 390]) {
  test(`long entries of Recent stand below each other, ${width} px wide`, async ({ page, run }, testInfo) => {
    const long = (n: number, words: number) =>
      Array.from({ length: words }, (_, at) => `n != ${n * 1_000 + at}`).join(' and ');
    // Of about 60 characters, and one of 400: as stages, and as filters that were used.
    const texts = [long(2, 5), long(3, 5), long(4, 32), long(5, 5), long(6, 5)];
    const made = JSON.parse(STATE);
    made.view.places[0] = {
      ...{ file: 'FILE', container: [], fraction: 0 },
      stages: texts.map((text, at) => ({ id: at + 1, text, fraction: 0 })),
    };
    made.history = texts.map((text) => ({ text: text.replaceAll('!=', '>='), starred: false }));
    const { data } = prepare(testInfo, JSON.stringify(made));
    await page.setViewportSize({ width, height: 900 });
    await page.goto((await run({ args, data })).url);
    await page.locator('#filter-button').click();
    const dialog = page.locator('.filter-popup');
    await dialog.getByRole('tab', { name: popup.recent }).click();
    const entries = dialog.locator('.list button.use');
    await expect(entries).toHaveCount(10);
    // All at one moment: none begins before the one above it ends, and none is larger than its box.
    const places = await entries.evaluateAll((all) =>
      all.map((entry) => {
        const { top, bottom } = entry.getBoundingClientRect();
        const code = entry.querySelector('code')?.getBoundingClientRect();
        return { top, bottom, isInside: code !== undefined && code.top >= top && code.bottom <= bottom };
      }),
    );
    for (const [at, { top, isInside }] of places.entries()) {
      expect(isInside, `entry ${at}`).toBe(true);
      expect(top, `entry ${at}`).toBeGreaterThanOrEqual(places[at - 1]?.bottom ?? Number.NEGATIVE_INFINITY);
    }
    // Who presses near the lower edge means this one.
    for (const entry of await entries.all()) {
      await entry.scrollIntoViewIfNeeded();
      const isHit = await entry.evaluate((button) => {
        const { left, bottom } = button.getBoundingClientRect();
        return document.elementFromPoint(left + 20, bottom - 4)?.closest('button') === button;
      });
      expect(isHit, (await entry.textContent()) ?? '').toBe(true);
    }
    const second = entries.nth(1);
    const text = (await second.textContent()) ?? '';
    await second.scrollIntoViewIfNeeded();
    const { height } = (await second.boundingBox()) ?? { height: 0 };
    await second.click({ position: { x: 20, y: height - 4 } });
    await page.locator('#popup-code').click();
    // The code of the filter stands on several lines.
    await expect
      .poll(async () => (await page.locator('.code-area').inputValue()).replace(/\s+/g, ' '))
      .toBe(text);
  });
}
