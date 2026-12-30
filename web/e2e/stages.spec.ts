// Stages with the real program: step by step through a file, by pointer and by keyboard, in
// two tabs, over a new start, and in a narrow window (design spec, section 8b).

import {
  closeSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
  writeSync,
} from 'node:fs';
import { dirname, join } from 'node:path';
import type { Locator, Page } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as helpDialog from '../src/texts/help_dialog.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import * as records from '../src/texts/records.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as stageTexts from '../src/texts/stages.ts';
import * as suggestions from '../src/texts/suggestions.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import {
  answered,
  count,
  dialog,
  exactTop,
  expect,
  filterBy,
  goTo,
  openPage,
  pickSession,
  query,
  record,
  rows,
  savedSessions,
  sessionButton,
  test,
  zoomIntoOrders,
} from './page.ts';
import { generate, large, type Program, type StartOptions } from './program.ts';

/** With all levels, five services, and two broken lines. */
const events = () => generate('events.jsonl', { records: 2_000 });
const IN_SESSION = ['--session', 'work'];

const tree = (page: Page) => page.getByRole('tree', { name: layout.stages });
const stages = (page: Page) => tree(page).getByRole('treeitem');
/** A row of the tree, by its whole label. The top is `All records`. */
const stage = (page: Page, label: string): Locator =>
  stages(page).filter({ has: page.locator('.label').getByText(label, { exact: true }) });
/** The one on the screen. */
const shown = (page: Page) => tree(page).locator('[aria-current="true"] .label');
const labels = (page: Page) => stages(page).locator('.label').allTextContents();

const chain = (page: Page) => page.getByRole('navigation', { name: layout.stages });
/** The labels of the chain, without their counts. */
const way = (page: Page) => chain(page).locator('.chain-part .label').allTextContents();

const nextStage = (page: Page) => page.getByRole('button', { name: layout.nextStage });
const toast = (page: Page, text: string | RegExp) => page.locator('.toast').filter({ hasText: text });

/** The number of records that the tree says, once it is known. */
async function countOf(row: Locator): Promise<number> {
  const known = /, ([\d,]+) records?$/;
  await expect(row).toHaveAttribute('aria-label', known);
  return Number(known.exec((await row.getAttribute('aria-label')) ?? '')?.[1]?.replaceAll(',', ''));
}

/** Writes a filter, and makes it a stage with the button. Waits until that is on the screen. */
async function narrow(page: Page, text: string): Promise<number> {
  await query(page).fill(text);
  await nextStage(page).click();
  await expect(shown(page)).toHaveText(text);
  await expect(query(page)).toHaveValue('');
  return countOf(stage(page, text).last());
}

/** An entry of the menu of a stage, with the pointer. */
async function choose(page: Page, row: Locator, entry: string): Promise<void> {
  await row.hover();
  await row.getByRole('button', { name: 'More' }).click();
  await page.getByRole('menuitem', { name: entry }).click();
}

/** Writes with the keyboard into the filter, which has the focus, and closes the completions. */
async function type(page: Page, text: string, lastWord: string): Promise<void> {
  await page.keyboard.type(text);
  await answered(page, lastWord);
  if ((await query(page).getAttribute('aria-expanded')) === 'true') await page.keyboard.press('Escape');
  await expect(query(page)).toHaveAttribute('aria-expanded', 'false');
  await expect(query(page)).toHaveValue(text);
}

/** Replaces the clipboard with one that keeps what it is given: WebKit lets no test read it. */
async function keepCopies(page: Page): Promise<() => Promise<string[]>> {
  await page.addInitScript(() => {
    const copies: string[] = [];
    Object.assign(window, { copies });
    navigator.clipboard.write = async (items) => {
      for (const item of items) copies.push(await (await item.getType('text/plain')).text());
    };
    navigator.clipboard.writeText = async (text) => {
      copies.push(text);
    };
  });
  return () => page.evaluate(() => (window as unknown as { copies: string[] }).copies);
}

test('sorts a file by stages', async ({ page, run }) => {
  await openPage(page, await run({ files: [events()] }));
  await expect(chain(page)).toBeHidden();
  await expect(tree(page)).toBeHidden();
  await expect(nextStage(page)).toBeDisabled();

  await test.step('the tree of the design spec', async () => {
    const errors = await narrow(page, 'level == "error"');
    expect(errors).toBeGreaterThan(20);
    const top = await countOf(stage(page, filterBar.allRecords));
    expect(top).toBe(2_000);
    const ofApi = await narrow(page, 'service == "api"');
    const slow = await narrow(page, 'latency_ms > 100');
    expect(await way(page)).toEqual([
      filterBar.allRecords,
      'level == "error"',
      'service == "api"',
      'latency_ms > 100',
    ]);
    await choose(page, stage(page, 'latency_ms > 100'), stageTexts.showRest);
    await expect(shown(page)).toHaveText(stageTexts.theRest);
    expect(slow + (await countOf(stage(page, stageTexts.theRest)))).toBe(ofApi);
    // Another branch, from the stage that was left.
    await chain(page)
      .getByRole('button', { name: /^level == "error"/ })
      .click();
    await expect(shown(page)).toHaveText('level == "error"');
    const ofAuth = await narrow(page, 'service == "auth"');
    expect(ofApi + ofAuth).toBeLessThanOrEqual(errors);
    expect(await labels(page)).toEqual([
      filterBar.allRecords,
      'level == "error"',
      'service == "api"',
      'latency_ms > 100',
      stageTexts.theRest,
      'service == "auth"',
    ]);
    const levels = await stages(page).evaluateAll((all) => all.map((row) => row.getAttribute('aria-level')));
    expect(levels).toEqual(['1', '2', '3', '4', '4', '3']);
  });

  await test.step('kind by kind, until nothing is left', async () => {
    let left = await countOf(stage(page, 'level == "error"'));
    const all = await countOf(stage(page, filterBar.allRecords));
    await choose(page, stage(page, 'level == "error"'), stageTexts.showRest);
    await expect(shown(page)).toHaveText(stageTexts.theRest);
    const rest = stages(page).and(page.locator('[aria-current="true"]'));
    left = all - left;
    expect(await countOf(rest)).toBe(left);
    // The last one is for the broken lines.
    for (const text of ['level == "info"', 'level == "warn"', 'level == "debug"', '$valid == false']) {
      const kind = await narrow(page, text);
      expect(kind, text).toBeGreaterThan(0);
      left -= kind;
      await choose(page, stage(page, text), stageTexts.showRest);
      await expect(shown(page)).toHaveText(stageTexts.theRest);
      expect(await countOf(rest), text).toBe(left);
    }
    expect(left).toBe(0);
    const viewport = page.locator('#content');
    await expect(viewport.getByText(records.noRecordsLeft)).toBeVisible();
    await expect(rows(page)).toHaveCount(0);
    await viewport.getByRole('button', { name: `${records.backTo}the rest of level == "debug"` }).click();
    await expect(shown(page)).toHaveText(stageTexts.theRest);
    // Two broken lines, and nothing else.
    await expect(rows(page)).toHaveCount(2);
  });
});

test('does all of it by keyboard', async ({ page, run }) => {
  const copies = await keepCopies(page);
  await openPage(page, await run({ files: [events()] }));
  const press = (key: string) => page.keyboard.press(key);
  const focused = page.locator('#stage-tree li:focus');

  await test.step('make', async () => {
    await press('/');
    await expect(query(page)).toBeFocused();
    await type(page, 'level == "error"', '"error"');
    await press('Control+Enter');
    await expect(shown(page)).toHaveText('level == "error"');
    await expect(query(page)).toBeFocused();
    await expect(query(page)).toHaveValue('');
    await type(page, 'status >= 500', '500');
    await press('Enter');
    await expect(page.locator('#filter-summary')).not.toHaveText(/Applying…|Enter to apply/);
    // Out of the field, and the filter that is applied becomes a stage.
    await page.keyboard.press('Shift+Tab');
    await press('n');
    await expect(shown(page)).toHaveText('status >= 500');
  });

  await test.step('show', async () => {
    await press('t');
    await expect(focused).toHaveAttribute('aria-label', /^status >= 500, /);
    await press('ArrowUp');
    await expect(focused).toHaveAttribute('aria-label', /^level == "error", /);
    await press('Home');
    await expect(focused).toHaveAttribute('aria-label', /^All records, /);
    await press('Enter');
    await expect(shown(page)).toHaveText(filterBar.allRecords);
    await expect(record(page, '1')).toBeVisible();
    await expect(focused).toHaveCount(1);
  });

  await test.step('close and open, in and out', async () => {
    await press('ArrowRight');
    await expect(focused).toHaveAttribute('aria-label', /^level == "error", /);
    await press('ArrowLeft');
    await expect(focused).toHaveAttribute('aria-expanded', 'false');
    await expect(stages(page)).toHaveCount(2);
    await press('ArrowRight');
    await expect(stages(page)).toHaveCount(3);
    await press('End');
    await expect(focused).toHaveAttribute('aria-label', /^status >= 500, /);
    await press('ArrowLeft');
    await expect(focused).toHaveAttribute('aria-label', /^level == "error", /);
  });

  await test.step('rename', async () => {
    await press('F2');
    const name = dialog(page, stageTexts.renameTitle).getByRole('textbox', { name: common.name });
    await expect(name).toBeFocused();
    await page.keyboard.type('errors');
    await press('Enter');
    await expect(dialog(page, stageTexts.renameTitle)).toHaveCount(0);
    await expect(focused).toHaveAttribute('aria-label', /^errors, /);
  });

  await test.step('the rest, and the copy, from the menu', async () => {
    await press('Shift+F10');
    await expect(page.getByRole('menuitem', { name: 'Show' })).toBeFocused();
    for (let step = 0; step < 3; step++) await press('ArrowDown');
    await expect(page.getByRole('menuitem', { name: stageTexts.showRest })).toBeFocused();
    await press('Enter');
    await expect(shown(page)).toHaveText(stageTexts.theRest);
    const rest = stage(page, stageTexts.theRest);
    const left = await countOf(rest);
    expect((await countOf(stage(page, 'errors'))) + left).toBe(2_000);
    // The focus is where the menu was.
    await expect(focused).toHaveAttribute('aria-label', /^errors, /);
    await press('End');
    await expect(focused).toHaveAttribute('aria-label', new RegExp(`^${stageTexts.theRest}, `));
    await press('Shift+F10');
    await press('End');
    await press('ArrowUp');
    await expect(page.getByRole('menuitem', { name: stageTexts.copyAsFilter })).toBeFocused();
    await press('Enter');
    const copy = '(not (level == "error") or $valid == false or $bytes > 67108864)';
    await expect.poll(copies).toEqual([copy]);
    // It has the same records.
    await press('Home');
    await press('Enter');
    await expect(shown(page)).toHaveText(filterBar.allRecords);
    await press('/');
    await query(page).fill(copy);
    await answered(page, ')');
    if ((await query(page).getAttribute('aria-expanded')) === 'true') await press('Escape');
    await press('Enter');
    await expect(page.locator('#st-count')).toContainText(`${left.toLocaleString('en-US')} match`);
    await press('Escape');
  });

  await test.step('edit', async () => {
    await press('Shift+Tab');
    await press('t');
    await press('Home');
    await press('ArrowDown');
    await expect(focused).toHaveAttribute('aria-label', /^errors, /);
    await press('e');
    await expect(query(page)).toBeFocused();
    await expect(query(page)).toHaveValue('level == "error"');
    await expect(chain(page).getByRole('status')).toHaveText(
      'Editing errors · Enter changes it, Esc leaves it',
    );
    await query(page).fill('');
    await type(page, 'level == "warn"', '"warn"');
    const before = await countOf(stage(page, 'errors'));
    await press('Enter');
    await expect(chain(page).getByRole('status')).toHaveText('');
    await expect(query(page)).toHaveValue('');
    await expect.poll(() => countOf(stage(page, 'errors'))).not.toBe(before);
  });

  await test.step('delete', async () => {
    await press('Shift+Tab');
    await press('t');
    await expect(focused).toHaveAttribute('aria-label', /^errors, /);
    await press('Delete');
    const question = dialog(page, 'Delete errors?');
    await expect(question).toContainText(stageTexts.goneThenFileStays(stageTexts.belowOne));
    await press('Escape');
    await expect(question).toHaveCount(0);
    await expect(focused).toHaveAttribute('aria-label', /^errors, /);
    await press('ArrowDown');
    await expect(focused).toHaveAttribute('aria-label', /^status >= 500, /);
    // Nothing is below it, so nothing is asked.
    await press('Delete');
    await expect(stages(page)).toHaveCount(3);
    await press('Home');
    await press('ArrowDown');
    await press('Delete');
    await expect(stages(page)).toHaveCount(2);
    await expect(focused).toHaveCount(1);
    await press('Delete');
    await expect(tree(page)).toBeHidden();
    await expect(chain(page)).toBeHidden();
    await expect(page.locator('#viewport')).toBeFocused();
  });
});

test('a second tab follows', async ({ page, context, run }) => {
  const program = await run({ files: [events()] });
  const other = await context.newPage();
  await openPage(page, program);
  await openPage(other, program);
  await page.bringToFront();
  await narrow(page, 'level == "error"');
  const slow = await narrow(page, 'latency_ms > 100');

  await test.step('add', async () => {
    await expect(stages(other)).toHaveCount(3);
    // It stays where it is.
    await expect(shown(other)).toHaveText(filterBar.allRecords);
    await expect(record(other, '1')).toBeVisible();
    // A tab behind another one draws a frame a second.
    await other.bringToFront();
    await stage(other, 'latency_ms > 100').click();
    expect(await countOf(stage(other, 'latency_ms > 100'))).toBe(slow);
  });

  await test.step('edit above', async () => {
    const before = await rows(other).first().textContent();
    await page.bringToFront();
    await choose(page, stage(page, 'level == "error"'), stageTexts.editFilter);
    await expect(query(page)).toHaveValue('level == "error"');
    await filterBy(page, 'level == "info"');
    await expect(stage(other, 'level == "info"')).toBeVisible();
    await expect(shown(other)).toHaveText('latency_ms > 100');
    const now = await countOf(stage(other, 'latency_ms > 100'));
    expect(now).toBeGreaterThan(slow);
    await expect(rows(other).first()).not.toHaveText(before ?? '');
    await stage(page, 'latency_ms > 100').click();
    expect(await countOf(stage(page, 'latency_ms > 100'))).toBe(now);
  });

  await test.step('delete', async () => {
    await choose(page, stage(page, 'latency_ms > 100'), stageTexts.deleteAction);
    await expect(shown(other)).toHaveText('level == "info"');
    await expect(
      toast(other, new RegExp(`^${stageTexts.deletedElsewhere('latency_ms > 100')}$`)),
    ).toBeVisible();
    await expect(toast(page, 'in another tab')).toHaveCount(0);
    const left = [
      await countOf(stage(page, 'level == "info"')),
      await countOf(stage(other, 'level == "info"')),
    ];
    expect(left[0]).toBe(left[1]);
    await expect(rows(other).first()).toBeVisible();
  });
});

test('comes back after a kill', async ({ page, run }) => {
  const path = events();
  const first = await run({ args: IN_SESSION, files: [path] });
  await openPage(page, first);
  // Five branches of ten stages.
  for (let branch = 0; branch < 5; branch++) {
    if (branch > 0) {
      await chain(page)
        .getByRole('button', { name: /^All records/ })
        .click();
      await expect(shown(page)).toHaveText(filterBar.allRecords);
    }
    for (let depth = 0; depth < 10; depth++)
      await narrow(page, `latency_ms >= ${depth} or $line == ${branch}`);
  }
  await expect(stages(page)).toHaveCount(51);
  const wanted = 'latency_ms >= 6 or $line == 3';
  await choose(page, stage(page, wanted), stageTexts.renameAction);
  await dialog(page, stageTexts.renameTitle).getByRole('textbox', { name: common.name }).fill('the middle');
  await page.keyboard.press('Enter');
  await stage(page, 'the middle').click();
  await expect(shown(page)).toHaveText('the middle');
  const found = await countOf(stage(page, 'the middle'));
  await goTo(page, '50%');
  await expect.poll(() => exactTop(page)).toBeGreaterThan(800);
  const top = await exactTop(page);
  const before = await labels(page);

  // An id of a line is where it starts.
  const lines = readFileSync(path, 'utf8').split('\n', top - 1);
  const start = Buffer.byteLength(lines.join('\n')) + 1;
  interface Place {
    stages?: { id: number; name?: string }[];
    stage?: number;
    anchor?: { id: string };
  }
  const place = () => (savedSessions(first).get('work')?.view.places[0] ?? {}) as Place;
  await expect
    .poll(() => {
      const { stages = [], stage, anchor } = place();
      return [stages.length, stages.find(({ id }) => id === stage)?.name, anchor?.id];
    })
    .toEqual([50, 'the middle', String(start)]);
  await first.kill();

  await page.goto((await run({ args: IN_SESSION })).url);
  await expect(sessionButton(page)).toContainText('work');
  await expect(stages(page)).toHaveCount(51);
  expect(await labels(page)).toEqual(before);
  // The way to the stage is one filter now, with the same records at the same place.
  await expect(toast(page, viewBar.stagesJoined)).toBeVisible();
  await expect(shown(page)).toHaveText(filterBar.allRecords);
  await expect.poll(() => exactTop(page)).toBe(top);
  await expect(count(page)).toContainText(`${found.toLocaleString('en-US')} match`);
});

test('lives without a session', async ({ page, run }) => {
  await openPage(page, await run({ files: [events()] }));
  await narrow(page, 'level == "error"');
  await narrow(page, 'latency_ms > 100');
  await page.reload();
  await expect(record(page, '1')).toBeVisible();
  await expect(stages(page)).toHaveCount(3);
  expect(await labels(page)).toEqual([filterBar.allRecords, 'level == "error"', 'latency_ms > 100']);

  const path = events();
  await page.locator('#files .file').hover();
  await page.getByRole('button', { name: /^Close / }).click();
  await expect(page.locator('#files .file')).toHaveCount(0);
  await expect(tree(page)).toBeHidden();
  await page.keyboard.press('ControlOrMeta+o');
  await dialog(page, sidebar.openTitle).getByLabel(pending.path).fill(path);
  await dialog(page, sidebar.openTitle).getByRole('button', { name: sidebar.openFile }).click();
  await expect(record(page, '1')).toBeVisible();
  await expect(tree(page)).toBeHidden();
  // The numbers begin anew, and so does the tree.
  await narrow(page, 'level == "warn"');
  await expect(stages(page)).toHaveCount(2);
});

test('keeps the stages of a list inside a file', async ({ page, run }) => {
  const path = generate('orders.json', { dataset: 'orders', records: 2_000 });
  const program = await run({ files: [path] });
  await openPage(page, program);
  await zoomIntoOrders(page);
  await narrow(page, 'status == "paid"');
  const found = await narrow(page, 'total > 100');
  // The file itself has a tree of its own.
  await page.locator('#viewport').focus();
  await page.keyboard.press('Backspace');
  await expect(page.locator('#crumbs button')).toHaveCount(1);
  await expect(tree(page)).toBeHidden();
  await narrow(page, '$key == "orders"');
  await expect(stages(page)).toHaveCount(2);
  await zoomIntoOrdersOf(page);
  await expect(shown(page)).toHaveText('total > 100');

  await pickSession(page, 'Save as session…');
  await dialog(page, 'Save as session').getByRole('textbox', { name: 'Name' }).fill('work');
  await page.keyboard.press('Enter');
  await expect(sessionButton(page)).toContainText('work');
  await pickSession(page, 'Leave the session');
  await expect(page.locator('#files .file')).toHaveCount(0);
  await expect(tree(page)).toBeHidden();
  await pickSession(page, 'work');
  await expect(sessionButton(page)).toContainText('work');
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  expect(await labels(page)).toEqual([filterBar.allRecords, 'status == "paid"', 'total > 100']);
  await expect(query(page)).toHaveValue('(status == "paid") and (total > 100)');
  await expect(count(page)).toContainText(`${found.toLocaleString('en-US')} match`);
  await page.locator('#viewport').focus();
  await page.keyboard.press('Backspace');
  await expect(stages(page)).toHaveCount(2);
  await expect(query(page)).toHaveValue('$key == "orders"');
});

/** From the stage of the file in which `orders` is the only record. */
async function zoomIntoOrdersOf(page: Page): Promise<void> {
  await rows(page).filter({ hasText: '"orders"' }).locator('.num').click();
  await page
    .getByRole('group', { name: records.lineActions })
    .getByRole('button', { name: common.more })
    .click();
  await page.getByRole('menuitem', { name: suggestions.zoomIn }).click();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
}

/** Zooms into a member of the document on the screen. */
async function zoomInto(page: Page, name: string): Promise<void> {
  await rows(page)
    .filter({ hasText: `"${name}"` })
    .locator('.num')
    .click();
  await page
    .getByRole('group', { name: records.lineActions })
    .getByRole('button', { name: common.more })
    .click();
  await page.getByRole('menuitem', { name: suggestions.zoomIn }).click();
  await expect(page.locator('#crumbs button')).toHaveCount(2);
}

/** How many lists with stages the session `work` has on the disk. */
const treesOnDisk = (program: Program): number => {
  const places = (savedSessions(program).get('work')?.view.places ?? []) as { stages?: unknown[] }[];
  return places.filter(({ stages }) => stages).length;
};

/**
 * Another connection, which only asks: one request after the other. Gives the lists of which
 * the server told it no filter of a stage.
 */
const askBeside = (page: Page, requests: object[]): Promise<string[]> =>
  page.evaluate(async (requests) => {
    const socket = new WebSocket(`ws://${location.host}/ws`);
    await new Promise((resolve) => socket.addEventListener('open', resolve, { once: true }));
    const ask = (id: number, request: object) =>
      new Promise<unknown>((resolve, reject) => {
        const listen = ({ data }: MessageEvent) => {
          const answer = JSON.parse(String(data));
          if (answer.re !== id) return;
          socket.removeEventListener('message', listen);
          if (answer.ev) reject(new Error(answer.message));
          else resolve(answer);
        };
        socket.addEventListener('message', listen);
        socket.send(JSON.stringify({ id, ...request }));
      });
    type Place = { container: unknown[]; stages?: { text: string }[] };
    const hello = (await ask(0, { op: 'hello' })) as { session: { view: { places: Place[] } } };
    for (const [at, request] of requests.entries()) await ask(at + 1, request);
    socket.close();
    const untold = hello.session.view.places.filter(({ stages }) => stages?.every(({ text }) => text === ''));
    return untold.map(({ container }) => String(container[0]));
  }, requests);

/**
 * A new start with nine lists whose trees are together too large for a message. The page shows
 * `l0`. The lists `l6`, `l7` and `l8` were left at their first stage, with a filter in the bar.
 */
async function withoutTexts(
  page: Page,
  run: (options: Partial<StartOptions>) => Promise<Program>,
  path: string,
) {
  const names = Array.from({ length: 9 }, (_, at) => `l${at}`);
  const text = JSON.stringify(Object.fromEntries(names.map((name) => [name, [1, 2]])));
  writeFileSync(path, text);
  const first = await run({ args: IN_SESSION, files: [path] });
  await openPage(page, first);
  const lists = names.map((name) => String(text.indexOf(`"${name}"`)));
  const change = (name: string, change: object) => {
    const container = [lists[names.indexOf(name)]];
    return { op: 'stages.change', file: 1, container, change };
  };
  // 1 MiB each, of blanks that take six bytes in a message: nobody types that.
  const large = `. >${'\v'.repeat(1024 * 1024 - 100)}1`;
  // As a page saves it whose tree has no room either.
  const stage = { id: 1, text: '', fraction: 0.5 };
  const places = names.map((_, at) => ({
    ...{ file: path, container: [lists[at]], fraction: 0, stages: [stage] },
    ...(at >= 6 && { filter: '$line > 0', stage: 1 }),
  }));
  await askBeside(page, [
    ...names.map((name) => change(name, { kind: 'add', text: large })),
    { op: 'session.save', view: { active: path, places } },
  ]);
  const placesOf = (program: Program) =>
    savedSessions(program).get('work')?.view.places as { container: unknown[]; stage?: number }[];
  await expect.poll(() => placesOf(first)?.map(({ stage }) => stage)).toEqual([...Array(6), 1, 1, 1]);
  expect(treesOnDisk(first)).toBe(9);
  await first.stop();

  const second = await run({ args: IN_SESSION });
  await page.goto(second.url);
  await expect(page.locator('#crumbs button')).toHaveCount(2);
  await expect(stages(page)).toHaveCount(2);
  // The oldest ones come without their filters.
  expect((await askBeside(page, [])).toSorted()).toEqual(lists.slice(6).toSorted());
  const leave = async () => {
    await page.locator('#viewport').focus();
    await page.keyboard.press('Backspace');
    await expect(page.locator('#crumbs button')).toHaveCount(1);
  };
  return {
    second,
    change,
    leave,
    onScreen: () => placesOf(second)?.[0]?.container,
    pathOf: (name: string) => [lists[names.indexOf(name)]],
  };
}

test('finds the stages for which a message had no room', async ({ page, run }, testInfo) => {
  const { second, leave, onScreen, pathOf } = await withoutTexts(
    page,
    run,
    testInfo.outputPath('lists.json'),
  );
  await leave();
  await zoomInto(page, 'l8');
  await expect(stages(page)).toHaveCount(2);
  await expect(toast(page, viewBar.stagesJoined)).toBeVisible();
  await expect(query(page)).toHaveValue(/^\(\. >\s+1\) and \(\$line > 0\)$/);
  await expect(rows(page)).toHaveCount(1);
  await expect.poll(onScreen).toEqual(pathOf('l8'));
  expect(treesOnDisk(second)).toBe(9);
});

test('follows what another tab does with stages for which a message had no room', async ({
  page,
  run,
}, testInfo) => {
  const { change, leave } = await withoutTexts(page, run, testInfo.outputPath('lists.json'));
  await askBeside(page, [
    change('l8', { kind: 'delete', stage: 1 }),
    change('l7', { kind: 'edit', stage: 1, text: '. == 2' }),
    change('l7', { kind: 'add', text: '. == 1' }),
    change('l7', { kind: 'delete', stage: 2 }),
    change('l6', { kind: 'rename', stage: 1, name: 'all of them' }),
  ]);
  await expect(page.locator('.toast')).toHaveCount(0);
  // Of the stage that was edited the new filter counts.
  await leave();
  await zoomInto(page, 'l7');
  await expect(query(page)).toHaveValue('(. == 2) and ($line > 0)');
  await expect(rows(page)).toHaveCount(1);
  await expect(stages(page)).toHaveCount(2);
  await leave();
  await zoomInto(page, 'l6');
  await expect(query(page)).toHaveValue(/ and \(\$line > 0\)$/);
  await expect(rows(page)).toHaveCount(1);
  await expect(stages(page).last()).toHaveText(/all of them/);

  // The one that is gone: all records, and the filter is not applied.
  await leave();
  await zoomInto(page, 'l8');
  await expect(toast(page, stageTexts.shownGone)).toBeVisible();
  await expect(rows(page)).toHaveCount(2);
  await expect(query(page)).toHaveValue('$line > 0');
  await expect(tree(page)).toHaveCount(0);
  await query(page).fill('. > 1');
  await nextStage(page).click();
  await expect(shown(page)).toHaveText('. > 1');
  await expect(rows(page)).toHaveCount(1);
  await expect(query(page)).toHaveValue('');
});

test('comes back to a list that the index has not reached', async ({ page, run }, testInfo) => {
  const path = testInfo.outputPath('large', 'late.json');
  mkdirSync(dirname(path), { recursive: true });
  try {
    const file = openSync(path, 'w');
    const items = Buffer.from(`,{"a":"${'x'.repeat(60)}","b":[1,2,3]}`.repeat(10_000));
    writeSync(file, '{"big":[1');
    for (let part = 0; part < 700; part++) writeSync(file, items);
    writeSync(file, '],\n"orders":[{"s":1},{"s":2},{"s":3}]}');
    closeSync(file);
    const first = await run({ args: IN_SESSION, files: [path] });
    await page.goto(first.url);
    await expect(rows(page).filter({ hasText: '"orders"' })).toBeVisible();
    await zoomInto(page, 'orders');
    await narrow(page, 's > 1');
    await filterBy(page, 's > 2');
    await expect(rows(page)).toHaveCount(1);
    await expect
      .poll(() => JSON.stringify(savedSessions(first).get('work')?.view))
      .toContain('"filter":"s > 2"');
    await first.kill();
    // As if it had been ended before the index was there.
    const sessions = join(first.data, 'sessions');
    for (const id of readdirSync(sessions)) {
      rmSync(join(sessions, id, 'indexes'), { recursive: true, force: true });
    }

    const second = await run({ args: IN_SESSION });
    const said: string[] = [];
    await page.exposeFunction('noteToast', (text: string) => said.push(text));
    await page.addInitScript(() => {
      new MutationObserver(() => {
        const text = document.querySelector('.toast')?.textContent;
        if (text) (window as unknown as { noteToast(text: string): void }).noteToast(text);
      }).observe(document, { subtree: true, childList: true, characterData: true });
    });
    await page.goto(second.url);
    await expect(rows(page)).toHaveCount(1);
    await expect(query(page)).toHaveValue('(s > 1) and (s > 2)');
    await expect(page.locator('#crumbs button')).toHaveCount(2);
    expect(said.filter((text) => text.includes('gone'))).toEqual([]);
  } finally {
    rmSync(path, { force: true });
  }
});

test('exports the stage', async ({ page, run }, testInfo) => {
  await openPage(page, await run({ files: [events()] }));
  await narrow(page, 'level == "info"');
  await choose(page, stage(page, 'level == "info"'), stageTexts.showRest);
  const rest = await countOf(stage(page, stageTexts.theRest));
  const inStage = await narrow(page, 'latency_ms > 100 or $valid == false');
  expect(inStage).toBeLessThan(rest);
  const lines = readFileSync(events(), 'utf8').split('\n').filter(Boolean);
  const exported = async (name: string, filter?: string) => {
    if (filter) await filterBy(page, filter);
    await page.getByRole('button', { name: layout.exportButton }).click();
    const own = dialog(page, exportTexts.titleMatching);
    await expect(own.locator('.stage-line')).toHaveText(
      `In All records › ${stageTexts.restOf('level == "info"')} › latency_ms > 100 or $valid == false`,
    );
    const path = testInfo.outputPath(name);
    await own.getByRole('textbox', { name: exportTexts.writeTo }).fill(path);
    await own.getByRole('button', { name: exportTexts.doExport, exact: true }).click();
    await expect(
      page.getByText(new RegExp(`^${exportTexts.exported(0).split('0')[0]}\\d`)).last(),
    ).toContainText(path);
    return readFileSync(path, 'utf8').split('\n').filter(Boolean);
  };
  const all = await exported('stage.jsonl');
  expect(all).toHaveLength(inStage);
  // As the lines say it, one by one.
  const parsed = (line: string): Record<string, unknown> | null => {
    try {
      return JSON.parse(line) as Record<string, unknown>;
    } catch {
      return null;
    }
  };
  const isIn = (line: string) => {
    const one = parsed(line);
    return one === null || (one.level !== 'info' && Number(one.latency_ms) > 100);
  };
  expect(all).toEqual(lines.filter(isIn));
  // With a filter in the bar, only what it leaves.
  const errors = await exported('filtered.jsonl', 'level == "error"');
  expect(errors).toEqual(all.filter((line) => parsed(line)?.level === 'error'));
  expect(errors.length).toBeGreaterThan(0);
});

test('an index answers a stage', async ({ page, run }) => {
  await openPage(page, await run({ args: IN_SESSION, files: [large()] }));
  await expect(page.locator('#files .file .info').first()).toHaveText(/^JSONL · [\d,]+ records/);
  const errors = await narrow(page, 'level == "error"');
  expect(errors).toBeGreaterThan(10_000);
  const ofApi = await narrow(page, 'service == "api"');
  const fromIndex = page.locator('#st-from-index');
  await expect(fromIndex).toBeHidden();

  await page.locator('#viewport').focus();
  await page.keyboard.press('i');
  const drawer = page.locator('#drawer');
  await expect(page.getByRole('combobox', { name: 'Field to index' })).toBeFocused();
  for (const field of ['level', 'service']) {
    await page.keyboard.type(field);
    await page.keyboard.press('Enter');
  }
  await expect(drawer.locator('.idx-state').filter({ hasText: /^ready · .* · / })).toHaveCount(3);
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();

  // The same again in other words: the program keeps what it has found for a text.
  await chain(page)
    .getByRole('button', { name: /^All records/ })
    .click();
  expect(await narrow(page, 'level in ["error"]')).toBe(errors);
  await expect(fromIndex).toHaveText('· index');
  expect(await narrow(page, 'service in ["api"]')).toBe(ofApi);
  await expect(fromIndex).toHaveText('· index');
  await expect(fromIndex).toHaveAttribute('title', 'Answered from the indexes on level, service');
  await choose(page, stage(page, 'service in ["api"]'), stageTexts.showRest);
  await expect(shown(page)).toHaveText(stageTexts.theRest);
  expect(await countOf(stage(page, stageTexts.theRest))).toBe(errors - ofApi);
  await expect(fromIndex).toHaveText('· index');
});

test('names and filters are text', async ({ page, run }, testInfo) => {
  const [script, image] = ['<script>window.mark=1</script>', '<img src=x onerror=window.mark=2>'];
  const path = testInfo.outputPath('html.jsonl');
  const line = (at: number) => JSON.stringify({ level: at % 4 ? image : script, n: at });
  writeFileSync(path, `${Array.from({ length: 40 }, (_, at) => line(at)).join('\n')}\n`);
  await openPage(page, await run({ files: [path] }));
  const filter = `level == ${JSON.stringify(image)}`;
  expect(await narrow(page, filter)).toBe(30);
  await expect(chain(page).locator('.chain-part').last()).toHaveAttribute('title', filter);
  await narrow(page, 'n > 100');
  // Said on a button, where nothing is left.
  await expect(page.getByRole('button', { name: `${records.backTo}${filter}` })).toBeVisible();
  await choose(page, stage(page, filter), stageTexts.renameAction);
  const name = dialog(page, stageTexts.renameTitle).getByRole('textbox', { name: common.name });
  await name.fill(`${script} & ${image}`.slice(0, 64));
  await page.keyboard.press('Enter');
  const named = `${script} & ${image}`.slice(0, 64);
  await expect(stage(page, named)).toHaveAttribute('title', filter);
  expect(await way(page)).toEqual([filterBar.allRecords, named, 'n > 100']);
  await choose(page, stage(page, named), stageTexts.deleteAction);
  await expect(dialog(page, `Delete ${named}?`)).toBeVisible();
  await page.keyboard.press('Escape');
  await choose(page, stage(page, named), stageTexts.editFilter);
  await expect(chain(page).getByRole('status')).toContainText(`Editing ${named}`);
  await query(page).press('Escape');
  await choose(page, stage(page, named), stageTexts.showRest);
  await expect(chain(page).locator('.chain-part').last()).toContainText(stageTexts.restOf(named));
  await page.getByRole('button', { name: layout.exportButton }).click();
  await expect(page.locator('.stage-line')).toContainText(named);
  await page.keyboard.press('Escape');

  // The violations of the policy are looked at after every test.
  const injected = await page.evaluate(() => ({
    mark: (window as unknown as { mark?: number }).mark ?? null,
    elements: document.querySelectorAll('body img, body script, body [onerror]').length,
  }));
  expect(injected).toEqual({ mark: null, elements: 0 });
});

/** What lies outside the window, or over something else that is pressed or read. */
const faultsIn = (page: Page, selector: string): Promise<string[]> =>
  page.evaluate((selector) => {
    const top = [...document.querySelectorAll<HTMLElement>(selector)].at(-1);
    if (!top) return [`no ${selector}`];
    const faults: string[] = [];
    const name = (one: Element) =>
      `${one.tagName}.${one.className} "${(one.textContent ?? '').slice(0, 30)}"`;
    /** What is left of an element inside of those that cut or scroll it. */
    const boxOf = (one: Element) => {
      let { left, right, top, bottom } = one.getBoundingClientRect();
      for (let around = one.parentElement; around; around = around.parentElement) {
        if (getComputedStyle(around).overflow === 'visible') continue;
        const box = around.getBoundingClientRect();
        [left, right] = [Math.max(left, box.left), Math.min(right, box.right)];
        [top, bottom] = [Math.max(top, box.top), Math.min(bottom, box.bottom)];
      }
      return { left, right, top, bottom };
    };
    const isSeen = (one: Element) => {
      const { left, right, top, bottom } = boxOf(one);
      const { visibility, opacity } = getComputedStyle(one);
      return right - left > 1 && bottom - top > 1 && visibility !== 'hidden' && opacity !== '0';
    };
    const leaves = [...top.querySelectorAll<HTMLElement>('*')].filter(
      (one) =>
        isSeen(one) &&
        (one.matches('button, input, select, li') ||
          (one.children.length === 0 &&
            one.textContent !== '' &&
            !one.closest('button, [aria-hidden="true"]'))),
    );
    for (const one of [top, ...leaves]) {
      const { left, right } = one.getBoundingClientRect();
      if (left < -0.5 || right > innerWidth + 0.5) faults.push(`outside: ${name(one)}`);
    }
    leaves.forEach((one, index) => {
      const a = boxOf(one);
      for (const other of leaves.slice(index + 1)) {
        if (one.contains(other) || other.contains(one)) continue;
        const b = boxOf(other);
        const wide = Math.min(a.right, b.right) - Math.max(a.left, b.left);
        const high = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        if (wide > 1 && high > 1) faults.push(`overlap: ${name(one)} and ${name(other)}`);
      }
    });
    return faults;
  }, selector);

test('fits a narrow window', async ({ page, run }) => {
  await openPage(page, await run({ files: [events()] }));
  // Long ones, and more of them than there is room for.
  const texts = ['level != "debug"', 'latency_ms > 1 and latency_ms < 100000', 'status >= 200', 'bytes > 10'];
  for (const text of texts) await narrow(page, text);
  await page.setViewportSize({ width: 380, height: 720 });
  const fits = (what: string, selector: string) =>
    expect.poll(() => faultsIn(page, selector), { message: what }).toEqual([]);

  await test.step('the chain and the bar', async () => {
    const more = chain(page).getByRole('button', { name: '2 more stages' });
    await expect(more).toBeVisible();
    await fits('the chain', '.filterbar');
    await more.click();
    await expect(page.getByRole('menuitem', { name: 'level != "debug"' })).toBeVisible();
    await fits('the menu of the middle stages', '.popover');
    await page.getByRole('menuitem', { name: 'level != "debug"' }).click();
    await expect(chain(page).locator('[aria-current="true"]')).toContainText('level != "debug"');
    await fits('the chain of one stage', '.filterbar');
  });

  await test.step('the tree over the records', async () => {
    await page.locator('#viewport').focus();
    await page.keyboard.press('t');
    await expect(stage(page, 'level != "debug"')).toBeFocused();
    await fits('the tree', '#stages-panel');
    await page.keyboard.press('Shift+F10');
    await expect(page.getByRole('menuitem', { name: 'Show' })).toBeFocused();
    await fits('the menu of a stage', '.popover');
    await page.keyboard.press('Escape');
    await page.keyboard.press('F2');
    await expect(dialog(page, stageTexts.renameTitle)).toBeVisible();
    await fits(stageTexts.renameTitle, 'dialog[open]');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Delete');
    await expect(dialog(page, /^Delete /)).toBeVisible();
    await fits('Delete', 'dialog[open]');
    await page.keyboard.press('Escape');
    // Choosing one closes the sidebar, and the records are seen.
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await expect(page.locator('#viewport')).toBeFocused();
    await expect(chain(page).locator('[aria-current="true"]')).toContainText('bytes > 10');
    await expect(rows(page).first()).toBeVisible();
  });

  await test.step('the bar while a stage is edited', async () => {
    await page.keyboard.press('t');
    await page.keyboard.press('e');
    await expect(query(page)).toBeFocused();
    await expect(chain(page).getByRole('status')).toContainText('Editing bytes > 10');
    await fits('the bar', '.filterbar');
  });
});

test('the keys of stages', async ({ page, run }) => {
  await openPage(page, await run({ files: [events()] }));
  const press = (key: string) => page.keyboard.press(key);
  await test.step('what the dialog says', async () => {
    await press('?');
    const says = (text: string) => dialog(page, helpDialog.title).getByText(text, { exact: true });
    for (const text of [helpDialog.makeStage, helpDialog.applyAndStage, helpDialog.treeOfStages]) {
      await expect(says(text)).toBeVisible();
    }
    await press('Escape');
  });

  await test.step('T does nothing without a stage, nor N without a filter', async () => {
    await page.locator('#viewport').focus();
    await press('t');
    await press('n');
    await expect(page.locator('#viewport')).toBeFocused();
    await expect(tree(page)).toBeHidden();
  });

  await test.step('N makes the filter a stage', async () => {
    await filterBy(page, 'level == "error"');
    await page.locator('#viewport').focus();
    await press('n');
    await expect(shown(page)).toHaveText('level == "error"');
    await expect(query(page)).toHaveValue('');
  });

  await test.step('Ctrl Enter applies and makes it a stage', async () => {
    await press('/');
    await type(page, 'latency_ms > 100', '100');
    await press('ControlOrMeta+Enter');
    await expect(shown(page)).toHaveText('latency_ms > 100');
    await expect(query(page)).toHaveValue('');
  });

  await test.step('N and T are letters while typing', async () => {
    await expect(query(page)).toBeFocused();
    await page.keyboard.type('nt');
    await expect(query(page)).toHaveValue('nt');
    await expect(stages(page)).toHaveCount(3);
    await query(page).fill('');
  });

  await test.step('T goes to the tree', async () => {
    await page.locator('#viewport').focus();
    await press('t');
    await expect(stage(page, 'latency_ms > 100')).toBeFocused();
  });
});
