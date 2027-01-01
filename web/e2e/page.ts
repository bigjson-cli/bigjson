// What the end-to-end tests share: a program of their own, the rows of the page,
// and the check that the page reports no fault.
//
// Nothing here waits a fixed time. A test waits for what a frame shows, and where
// it needs rows that have stopped moving, for two equal readings, each taken
// after the next frames were drawn.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { availableParallelism } from 'node:os';
import { join } from 'node:path';
import { test as base, expect, type Locator, type Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as filterPopup from '../src/texts/filter_popup.ts';
import * as layout from '../src/texts/layout.ts';
import * as records from '../src/texts/records.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { breachesOf, errorsOf } from './faults.ts';
import { type Program, type StartOptions, startProgram } from './program.ts';

export { expect };

interface Fixtures {
  /** The programs that `run` has started. */
  programs: Program[];
  /** Starts a program with the test's own data folder, or `data`. It is stopped after the test. */
  run: (options?: Partial<StartOptions>) => Promise<Program>;
  /** Everything that the console and the security policy have told. */
  said: string[];
}

export const test = base.extend<Fixtures>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright reads the names of the fixtures from here.
  programs: async ({}, use) => use([]),

  run: async ({ programs }, use, testInfo) => {
    await use(async (options = {}) => {
      const program = await startProgram({ data: testInfo.outputPath('run'), ...options });
      programs.push(program);
      return program;
    });
    for (const program of programs) await program.stop();
  },

  said: [
    async ({ page, browserName, programs }, use, testInfo) => {
      const said: string[] = [];
      const violations: string[] = [];
      await page.exposeFunction('reportViolation', (what: string) => violations.push(what));
      await page.addInitScript(() => {
        document.addEventListener('securitypolicyviolation', (event) => {
          const report = (window as unknown as { reportViolation(what: string): void }).reportViolation;
          report(`${event.violatedDirective}: ${event.blockedURI}`);
        });
      });
      page.on('console', (message) => said.push(`${message.type()}: ${message.text()}`));
      page.on('pageerror', (error) => said.push(`error: ${error.message}`));
      await use(said);
      // Every page of every test.
      const run = { browser: browserName, hasFailed: testInfo.errors.length > 0 };
      expect(breachesOf(violations, run), 'violations of the security policy').toEqual([]);
      const hosts = programs.map(({ url }) => new URL(url).host);
      expect(errorsOf(said, hosts), 'errors of the page').toEqual([]);
    },
    { auto: true },
  ],
});

/** The rows that are drawn, not the hidden ones that are only measured. */
export const rows = (page: Page): Locator => page.locator('#viewport .flow .row');

/** With Alt a click makes a line the current one, picks a value, and expands nothing. */
export const ONLY_CURRENT = { modifiers: ['Alt' as const] };

/** The first row whose record has this number. */
export const record = (page: Page, number: string): Locator =>
  rows(page).filter({ has: page.locator('.num', { hasText: new RegExp(`^${number}$`) }) });

const nextFrames = (page: Page): Promise<void> =>
  page.evaluate(
    () => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
  );

/** The texts of the rows on screen, once they have stopped moving. */
export async function screen(page: Page): Promise<string[]> {
  const read = () =>
    page.evaluate(() => {
      const view = document.querySelector('#viewport');
      if (!view) return [];
      const box = view.getBoundingClientRect();
      return [...view.querySelectorAll('.flow .row')]
        .filter((row) => {
          const at = row.getBoundingClientRect();
          return at.bottom > box.top + 1 && at.top < box.bottom - 1;
        })
        .map((row) => row.textContent ?? '');
    });
  let before: string[] = [];
  await expect(async () => {
    await nextFrames(page);
    const now = await read();
    const isStill = now.length > 0 && JSON.stringify(now) === JSON.stringify(before);
    before = now;
    expect(isStill, 'the rows have stopped moving').toBe(true);
  }).toPass();
  return before;
}

/** Opens the link and waits for the first record. */
export async function openPage(page: Page, program: Program): Promise<void> {
  await page.goto(program.url);
  await expect(record(page, '1')).toBeVisible();
}

/** The member `orders` of `orders.json`, opened on its own. */
export async function zoomIntoOrders(page: Page): Promise<void> {
  // A small list stands on one line with its name, a large one is a stub: the
  // menu of the row leads into both. To point at it is enough.
  await rows(page).filter({ hasText: '"orders"' }).locator('.num').hover();
  await page
    .getByRole('group', { name: records.lineActions })
    .getByRole('button', { name: common.more })
    .click();
  await page.getByRole('menuitem', { name: suggestions.zoomIn }).click();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  await expect(record(page, '1')).toBeVisible();
}

/** The wheel over the records. */
export async function wheel(page: Page, pixels: number, times = 1): Promise<void> {
  await page.locator('#viewport').hover();
  for (let turn = 0; turn < times; turn++) await page.mouse.wheel(0, pixels);
}

/** The filter as code, in its popup. */
export const code = (page: Page): Locator =>
  page.getByRole('dialog', { name: layout.filter }).getByRole('textbox', { name: filterPopup.asCode });

/** The filter that is applied, in the line below the bar. Hidden without one. */
export const applied = (page: Page): Locator => page.locator('#filter-applied');

/**
 * Waits until the answer of the program for this very text is there, and with it
 * its completions. Before that, `Tab` and `Enter` take none of them.
 */
export async function answered(page: Page, lastWord: string): Promise<void> {
  await expect(page.locator('.code-copy [class^="t-"]').last()).toHaveText(lastWord);
}

/** Opens the filter as code, by the keyboard. */
export async function openCode(page: Page): Promise<Locator> {
  await page.locator('#viewport').focus();
  await page.keyboard.press('f');
  await page.getByRole('tab', { name: filterPopup.code }).click();
  await expect(code(page)).toBeFocused();
  return code(page);
}

/** Writes a filter and applies it. An empty one removes it. */
export async function applyFilter(page: Page, text: string): Promise<void> {
  const field = await openCode(page);
  await field.fill(text);
  await field.press('ControlOrMeta+Enter');
}

/** Looks for a text in the records. An empty one ends that. The focus goes to the records. */
export async function search(page: Page, text: string): Promise<void> {
  await page.locator('#search').fill(text);
  await page.locator('#search').press('Enter');
}

/** An entry of the menu with the three dots. */
export async function menuEntry(page: Page, name: string | RegExp): Promise<Locator> {
  await page.getByRole('button', { name: viewBar.more, exact: true }).and(page.locator('#view-menu')).click();
  return page.locator('.view-menu').getByRole('menuitem', { name });
}

/** Turns `Wrap long lines`, or `Colors`, on or off, and goes to the records. */
export async function toggleLook(page: Page, name: string = viewBar.wrapLines): Promise<void> {
  await page.locator('#view-menu').click();
  await page.getByRole('menuitemcheckbox', { name }).click();
  await page.keyboard.press('Escape');
  await page.locator('#viewport').focus();
}

/** Opens one of the four dialogs of a bulk change. */
export async function openBulkChange(page: Page, name: string): Promise<void> {
  await (await menuEntry(page, /^Bulk edit/)).click();
  await page.locator('.view-menu').getByRole('menuitem', { name }).click();
}

/** Opens the export dialog. */
export async function openExport(page: Page): Promise<void> {
  await (await menuEntry(page, /^Export/)).click();
}

/** The count of the filtered view in the status bar. */
export const count = (page: Page): Locator => page.locator('#st-count');

/**
 * A condition that no generated event meets, and that takes long, so that a count goes on until a
 * test has acted. All cores share the work, so the pattern is tried on the more events the more cores
 * there are. More patterns would not do: each core needs memory for each, and the program has a limit.
 */
export const slowCondition = (digits: number): string =>
  `bytes % 20 < ${availableParallelism()} and $raw matches /[aeiou].{40}\\d{${digits}}/`;

/** The number of matches, once the count is done. */
export async function matches(page: Page): Promise<number> {
  // The popup goes when the filter is applied. Until then the count is that of the one before.
  await expect(page.locator('.filter-popup')).toHaveCount(0);
  let found: string | undefined;
  await expect(async () => {
    const text = (await count(page).textContent()) ?? '';
    found = /^([\d,]+) match(?:es)? .* counted in /.exec(text)?.[1];
    expect(found, `the count is done: ${text}`).toBeDefined();
  }).toPass();
  return Number(found?.replaceAll(',', ''));
}

/** The numbers of the rows that are on the screen, from the top. */
export function numbers(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const view = document.querySelector('#viewport');
    if (!view) return [];
    const box = view.getBoundingClientRect();
    return [...view.querySelectorAll('.flow .row')]
      .filter((row) => {
        const at = row.getBoundingClientRect();
        return at.bottom > box.top + 1 && at.top < box.bottom - 1;
      })
      .map((row) => row.querySelector('.num')?.textContent ?? '')
      .filter((number) => number !== '');
  });
}

/** The number of the record that stands at the top. */
export async function topNumber(page: Page): Promise<number> {
  await screen(page);
  const [first] = await numbers(page);
  return Number((first ?? '').replaceAll(',', ''));
}

/** Whether something is painted on the scrollbar. */
export function hasMarks(page: Page): Promise<boolean> {
  return page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>('#viewport .track canvas');
    const pen = canvas?.getContext('2d');
    if (!canvas || canvas.hidden || !pen || canvas.height === 0) return false;
    const { data } = pen.getImageData(0, 0, canvas.width, canvas.height);
    return data.some((value, at) => at % 4 === 3 && value > 0);
  });
}

/** Goes to a part of the records, such as `50%`, and waits for the row there. */
export async function goTo(page: Page, target: string): Promise<void> {
  await page.locator('#viewport').focus();
  await page.keyboard.press('g');
  await page.getByRole('textbox', { name: 'Go to record' }).fill(target);
  await page.keyboard.press('Enter');
}

/** The number at the top once it is exact, and no estimate. */
export async function exactTop(page: Page): Promise<number> {
  await expect.poll(() => topNumber(page)).toBeGreaterThan(0);
  return topNumber(page);
}

export const dialog = (page: Page, name: string | RegExp): Locator => page.getByRole('dialog', { name });

/** The button that names the open session. */
export const sessionButton = (page: Page): Locator => page.locator('#session-button');

/** Chooses an entry of the menu of the session button. */
export async function pickSession(page: Page, label: string): Promise<void> {
  await sessionButton(page).click();
  await page.getByRole('menuitem', { name: label }).click();
}

export async function saveAs(page: Page, name: string): Promise<void> {
  await pickSession(page, 'Save as session…');
  await dialog(page, 'Save as session').getByRole('textbox', { name: 'Name' }).fill(name);
  await page.keyboard.press('Enter');
  await expect(sessionButton(page)).toContainText(name);
}

/** What the program has written of its sessions, by their names. */
export function savedSessions(program: Program): Map<string, SavedState> {
  const folder = join(program.data, 'sessions');
  const found = new Map<string, SavedState>();
  for (const id of existsSync(folder) ? readdirSync(folder) : []) {
    const path = join(folder, id, 'session.jsonl');
    if (!existsSync(path)) continue;
    const state = JSON.parse(readFileSync(path, 'utf8').split('\n')[0] ?? '') as SavedState;
    found.set(state.name, state);
  }
  return found;
}

export interface SavedState {
  name: string;
  files: { key: string; path?: string }[];
  view: {
    active: string | null;
    places: { file: string; container: unknown[]; filter?: string; anchor?: unknown; fraction: number }[];
  };
}
