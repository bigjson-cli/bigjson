// The accessibility of the real program (design spec, section 15; UI reference, sections 13, 18,
// 19 and 20): what axe-core finds in each state of the page, that everything has a key, and where
// the focus is. The schema check is not in it.

import {
  closeSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  rmSync,
  writeFileSync,
  writeSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import type { Locator, Page, TestInfo } from '@playwright/test';
import * as banners from '../src/texts/banners.ts';
import * as bulkEdit from '../src/texts/bulk_edit.ts';
import * as common from '../src/texts/common.ts';
import * as editing from '../src/texts/editing.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as inView from '../src/texts/files_in_view.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as filterPopup from '../src/texts/filter_popup.ts';
import * as helpDialog from '../src/texts/help_dialog.ts';
import * as indexPanel from '../src/texts/index_panel.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import * as queries from '../src/texts/queries.ts';
import * as recordEditor from '../src/texts/record_editor.ts';
import * as records from '../src/texts/records.ts';
import * as sessions from '../src/texts/session_dialogs.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as storage from '../src/texts/storage.ts';
import * as topBar from '../src/texts/top_bar.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { type Finding, findings } from './axe.ts';
import { area, bar, chooseOfLine, editValue, field, hold, pendingIs, value } from './edits.ts';
import {
  answered,
  applied,
  applyFilter,
  code,
  count,
  dialog,
  expect,
  matches,
  menuEntry,
  numbers,
  ONLY_CURRENT,
  openBulkChange,
  openPage,
  record,
  rows,
  screen,
  sessionButton,
  slowCondition,
  test,
} from './page.ts';
import { generate, large } from './program.ts';

const events = () => generate('events.jsonl', { records: 2_000 });
const orders = () => generate('orders.json', { dataset: 'orders', records: 2_000 });
const IN_SESSION = ['--session', 'work'];
const IS_ERROR = 'level == "error"';

const button = (page: Page, name: string | RegExp): Locator =>
  page.getByRole('button', { name, exact: typeof name === 'string' });
const item = (page: Page, name: string | RegExp): Locator => page.getByRole('menuitem', { name });
const current = (page: Page): Locator => page.locator('#viewport .flow .row.current');
const picked = (page: Page): Locator => page.locator('#viewport .flow .picked');
const completions = (page: Page): Locator => page.getByRole('listbox', { name: layout.completions });
const drawer = (page: Page): Locator => page.locator('#drawer');
const popover = (page: Page): Locator => page.locator('.popover');
const toast = (page: Page, text: string | RegExp): Locator =>
  page.locator('.toast').filter({ hasText: text });
/** The files and folders of the Open dialog. Its switch has options, too. */
const listed = (box: Locator): Locator => box.locator('.browser-list').getByRole('option');
const chosen = (box: Locator): Locator => box.locator('.browser-list [aria-selected="true"]');
const popup = (page: Page): Locator => page.locator('.filter-popup');
/** The popup goes when its filter is applied. */
const settled = (page: Page): Promise<void> => expect(popup(page)).toHaveCount(0);
/** The field list knows the fields. */
const profiled = (page: Page): Promise<void> => expect(page.locator('#fields .field').first()).toBeVisible();
const more = (page: Page): Locator => page.locator('#view-menu');
const listTab = (page: Page, name: string): Locator => popup(page).getByRole('tab', { name });
const listOf = (page: Page): Locator => popup(page).locator('.lists .list');

/**
 * The first record is at the top. Where it is already, `Home` would show the rows anew, and
 * nobody could see when the next key may come.
 */
async function toTheTop(page: Page): Promise<void> {
  const top = async () => (await numbers(page))[0];
  if ((await top()) === '1') return;
  await page.keyboard.press('Home');
  await expect.poll(top).toBe('1');
}

/** A file of these lines in a folder of the test. */
function fileOf(info: TestInfo, name: string, text: string): string {
  const folder = info.outputPath('files');
  mkdirSync(folder, { recursive: true });
  const path = join(folder, name);
  writeFileSync(path, text);
  return path;
}

// ------------------------------------------------------------------------ axe

/**
 * In a narrow window the open sidebar lies over the bars, until a key or a press closes it. How
 * much of a button looks out from under it is chance, and says nothing about its size, which
 * the state before has shown.
 */
const isUnderTheSidebar = async (page: Page, { rule, where }: Finding) =>
  rule === 'target-size' &&
  (await page.locator('#content').locator(where).count()) > 0 &&
  (await page.evaluate((selector) => {
    const [side, target] = ['.sidebar', selector].map((one) => document.querySelector(one));
    const [over, under] = [side?.getBoundingClientRect(), target?.getBoundingClientRect()];
    return over !== undefined && under !== undefined && under.left < over.right;
  }, where));

/**
 * The words in the open dialog that have less than 4.5, by the colors that the browser has given
 * them. With a modal dialog open, axe says nothing of them. What is off may be faint.
 */
const faintInDialog = (page: Page): Promise<string[]> =>
  page.evaluate(() => {
    type Color = [number, number, number, number];
    const colorOf = (text: string): Color => {
      const [r = 0, g = 0, b = 0, a = 1] = (text.match(/[\d.]+/g) ?? []).map(Number);
      // `color-mix()` is given back as `color(srgb …)`, whose parts go up to 1.
      return text.startsWith('color(') ? [r * 255, g * 255, b * 255, a] : [r, g, b, a];
    };
    const over = ([r, g, b, a]: Color, below: Color): Color => [
      r * a + below[0] * (1 - a),
      g * a + below[1] * (1 - a),
      b * a + below[2] * (1 - a),
      1,
    ];
    const light = (color: Color) => {
      const [r = 0, g = 0, b = 0] = color.slice(0, 3).map((part) => {
        const share = part / 255;
        return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05;
    };
    const behind = (element: Element): Color => {
      const color = colorOf(getComputedStyle(element).backgroundColor);
      if (color[3] === 1 || !element.parentElement) return color;
      return over(color, behind(element.parentElement));
    };
    const box = [...document.querySelectorAll('dialog[open]')].at(-1);
    return [...(box?.querySelectorAll('*') ?? [])].flatMap((element) => {
      const text = [...element.childNodes]
        .map((node) => (node.nodeType === 3 ? node.nodeValue : ''))
        .join('');
      const words = element.matches('input, textarea') ? (element as HTMLInputElement).value : text;
      if (!words?.trim() || element.closest(':disabled') || !element.checkVisibility()) return [];
      const color = colorOf(getComputedStyle(element).color);
      if (color[3] === 0) return []; // the colored copy below the field shows its words
      const below = behind(element);
      const [one, other] = [light(over(color, below)), light(below)];
      const contrast = Math.max(one, other) / Math.min(one, other);
      return contrast < 4.5 ? [`${words.trim()}: ${contrast.toFixed(2)}`] : [];
    });
  });

/** Looks at the states of a page, each also after a finding, and closes what was looked at. */
function eyes(page: Page) {
  const look = async (state: string, isCovered = false) => {
    await test.step(state, async () => {
      // A colour on its way to another one is no colour of the page. Nothing else may move.
      const moves = await page.evaluate(async () => {
        const all = document.getAnimations();
        await Promise.allSettled(
          all.filter((one) => one instanceof CSSTransition).map((one) => one.finished),
        );
        return document.getAnimations().filter((one) => one instanceof CSSAnimation).length;
      });
      expect.soft(moves, `${state}: animations with reduced motion`).toBe(0);
      const found = [];
      for (const one of await findings(page)) {
        if (!(isCovered && (await isUnderTheSidebar(page, one)))) found.push(one);
      }
      expect.soft(found, state).toEqual([]);
      expect.soft(await faintInDialog(page), `${state}: faint words`).toEqual([]);
    });
  };
  const close = async (what: Locator) => {
    await page.keyboard.press('Escape');
    await expect(what).toHaveCount(0);
  };
  return { look, close };
}

for (const theme of ['dark', 'light'] as const) {
  test(`axe finds nothing, ${theme}`, async ({ page, run }, testInfo) => {
    test.setTimeout(300_000);
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
    const press = (key: string) => page.keyboard.press(key);
    const { look, close } = eyes(page);

    // ---------------------------------------------------------- without a file
    const work = fileOf(testInfo, 'work.jsonl', '{"a":1}\n');
    await (await run({ args: IN_SESSION, files: [work] })).stop();
    const empty = await run();
    await page.goto(empty.url);
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
    await expect(button(page, layout.openFilesButton)).toBeVisible();
    await expect(page.locator('#go-on button')).toHaveCount(2);
    await look('empty');
    await empty.stop();

    // ----------------------------------------------------------------- records
    const program = await run({ args: IN_SESSION, files: [events(), orders()] });
    await page.goto(program.url);
    await page.locator('#files .file .open').filter({ hasText: 'events.jsonl' }).click();
    await expect(record(page, '1')).toBeVisible();
    await profiled(page);
    await look('records');

    await page.locator('#viewport').focus();
    await press('ArrowDown');
    await expect(current(page)).toHaveCount(1);
    await look('a current line');
    await press('.');
    await expect(picked(page)).toHaveCount(1);
    await look('a picked value');
    await press('Shift+ArrowRight');
    await expect(rows(page).nth(1)).toContainText('"ts"');
    await look('expanded');
    await button(page, common.more).and(page.locator('.row-actions button')).focus();
    await press('Enter');
    await expect(item(page, records.unfoldFully)).toBeVisible();
    await look('the row menu');
    await close(page.getByRole('menu'));
    await more(page).click();
    await look('the menu of the view, with a record open');
    await item(page, viewBar.collapseAll).click();
    await expect(rows(page).nth(1)).not.toContainText(/^\s*"ts"/);
    await look('the menu of the view, with nothing open');
    await close(page.getByRole('menu'));

    // ------------------------------------------------------------------ filter
    await page.locator('#search').fill('timed');
    await page.locator('#search').press('Enter');
    await matches(page);
    await expect(rows(page).locator('mark').first()).toBeVisible();
    await look('a search');
    await page.locator('#search-clear').click();

    await page.locator('#filter-button').click();
    await look('the filter as rows, with what is suggested');
    await listTab(page, filterPopup.syntax).click();
    await look('the syntax of the filter');
    await listTab(page, filterPopup.code).click();
    await page.keyboard.type('lev');
    await answered(page, 'lev');
    await expect(completions(page).getByRole('option').first()).toBeVisible();
    await look('a filter that is typed, with completions');
    await code(page).fill('level = = 1');
    await code(page).blur();
    await expect(page.locator('.popup-state.error')).toBeVisible();
    await look('a filter with an error');
    await code(page).fill('msg contains "timed"');
    await code(page).press('ControlOrMeta+Enter');
    await matches(page);
    await expect(rows(page).locator('mark').first()).toBeVisible();
    await look('a filter that is applied');
    await page.locator('#filter-button').click();
    await listTab(page, filterPopup.recent).click();
    await expect(listOf(page).locator('.star').first()).toBeVisible();
    await look('the filters that were used');
    await code(page).fill('level == "error"');
    await page.keyboard.press('Escape');
    if (await popup(page).count()) await page.keyboard.press('Escape');
    await expect(page.locator('#filter-differs')).toBeVisible();
    await look('changes that are not applied');
    await applyFilter(page, 'level == "nothing"');
    await expect(page.getByText(viewBar.noMatchIn('2000-events.jsonl'))).toBeVisible();
    await look('nothing matches');
    await applyFilter(page, IS_ERROR);
    await matches(page);
    await more(page).click();
    await item(page, /^Bulk edit/).click();
    await look('the menu of the view, with what can be changed');
    await close(page.getByRole('menu'));

    // ---------------------------------------------------------------- popovers
    for (const [state, opener, there] of [
      ['Go to', page.locator('#st-position'), page.getByRole('textbox', { name: 'Go to record' })],
      ['the menu of the session', sessionButton(page), item(page, sessions.storage)],
    ] as const) {
      await opener.click();
      await expect(there).toBeVisible();
      await look(state);
      await close(popover(page));
    }
    await page.locator('#fields .field').filter({ hasText: 'level' }).first().focus();
    await expect(page.locator('.field-card')).toBeVisible();
    await look('field card');
    await press('ArrowRight');
    await close(page.locator('.field-card'));

    // ----------------------------------------------------------------- dialogs
    await page.locator('#viewport').focus();
    await press('?');
    await expect(dialog(page, helpDialog.title)).toBeVisible();
    await look('shortcuts');
    await close(dialog(page, helpDialog.title));
    await press('ControlOrMeta+o');
    const files = dialog(page, sidebar.openTitle);
    // A short path on every computer: axe counts the names of folders that are cut off on the
    // left as if they lay over the recent files.
    const short = mkdtempSync(join(process.platform === 'win32' ? tmpdir() : '/tmp', 'bj-'));
    writeFileSync(join(short, 'work.jsonl'), '{"a":1}\n');
    await files
      .getByRole('textbox', { name: 'Path' })
      .or(files.getByRole('combobox', { name: 'Path' }))
      .fill(join(short, 'work.jsonl'));
    await expect(chosen(files)).toContainText('work.jsonl');
    await look('Open');
    await close(files);
    rmSync(short, { recursive: true });
    await press('Shift+S');
    await expect(dialog(page, 'Sessions').getByRole('option').first()).toBeVisible();
    await look('Sessions');
    await close(dialog(page, 'Sessions'));
    await sessionButton(page).click();
    await item(page, sessions.storage).click();
    await expect(dialog(page, storage.title).locator('.stored').first()).toBeVisible();
    await look('Storage');
    await close(dialog(page, storage.title));

    await more(page).click();
    await item(page, /^Export/).click();
    const box = dialog(page, /^Export/);
    await box.getByRole('textbox', { name: filterBar.queryLabel }).fill('$.map(r => ({level: r.level}))');
    await box.getByRole('combobox', { name: exportTexts.formatLabel }).selectOption('csv');
    await expect(box.getByRole('region', { name: exportTexts.preview })).toContainText(/^level\r?\n/);
    await expect(box.locator('.preview-status')).toContainText('output');
    await look('the export dialog with a query');
    await press('Escape');
    if (await box.count()) await press('Escape');
    await expect(box).toHaveCount(0);

    // ------------------------------------------------------- a document, narrow
    await page.locator('#files .file .open').filter({ hasText: 'orders.json' }).click();
    // This file is one object, and has the same filter: no key of it matches.
    await expect(applied(page)).toBeVisible();
    await expect(button(page, viewBar.showAll)).toBeVisible();
    await look('an object in which nothing matches');
    await page.locator('#filter-remove').click();
    await expect(button(page, viewBar.showAll)).toBeHidden();
    await page.locator('#zoom-into').click();
    await look('an object, with the menu of its lists');
    await close(page.getByRole('menu'));
    await expect(page.locator('#search')).toHaveAccessibleName(viewBar.searchInObject);
    await page.locator('#search').fill('ORD-');
    await expect(page.locator('#search-count')).toContainText('match');
    await look('an object with a search');
    await page.locator('#search').fill('');
    await page.locator('#files .file .open').filter({ hasText: 'events.jsonl' }).click();
    await applyFilter(page, IS_ERROR);
    await expect(applied(page)).toBeVisible();
    await page.setViewportSize({ width: 380, height: 720 });
    await expect(page.locator('#main')).toHaveClass(/no-side/);
    await screen(page);
    await look('380 pixels');
    await button(page, layout.toggleSidebar).click();
    await expect(page.locator('#main')).not.toHaveClass(/no-side/);
    await look('380 pixels, the sidebar', true);
    await program.stop();

    // ---------------------------------------------------------------- indexes
    await page.setViewportSize({ width: 1280, height: 720 });
    const big = await run({ args: ['--session', 'big'], files: [large()] });
    await openPage(page, big);
    await page.locator('#viewport').focus();
    await press('i');
    await expect(page.getByRole('combobox', { name: indexPanel.fieldToIndex })).toBeFocused();
    await page.keyboard.type('level');
    await press('Enter');
    // The file was written just now, and the index waits until the disk has it.
    await expect(drawer(page).locator('.idx-row .idx-state')).toHaveText(/^ready · /, { timeout: 90_000 });
    await look('Indexes');
  });
}

/** Three files that are lists, and one that is one object. The word `rare` is in the last list alone. */
function severalFiles(info: TestInfo): string[] {
  const lines = (name: string, amount: number) =>
    Array.from({ length: amount }, (_, n) => `${JSON.stringify({ of: name, n })}\n`).join('');
  return [
    fileOf(info, 'a.jsonl', lines('a', 3)),
    fileOf(info, 'b.jsonl', lines('b', 4)),
    fileOf(info, 'c.jsonl', `${lines('c', 5)}{"rare":true}\n`),
    fileOf(info, 'one.json', '{"whole":true}'),
  ];
}
const listedFile = (page: Page, name: string): Locator =>
  page.locator('#files .file').filter({ hasText: name });
const boxOf = (page: Page, name: string): Locator =>
  page.getByRole('checkbox', { name: inView.inViewName(name) });
const allFiles = (page: Page): Locator => page.locator('.all-files .open');
const titleOf = (page: Page): Locator => page.locator('#file-name');

for (const theme of ['dark', 'light'] as const) {
  test(`axe finds nothing with several files in view, ${theme}`, async ({ page, run }, testInfo) => {
    test.setTimeout(180_000);
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
    const { look, close } = eyes(page);
    await openPage(page, await run({ files: severalFiles(testInfo) }));
    await allFiles(page).click();
    await expect(titleOf(page)).toHaveText(inView.allTitle(4));
    await expect(rows(page)).toHaveCount(14);
    await profiled(page);
    await look('all files');
    for (const name of ['a', 'b']) {
      const first = rows(page).filter({ hasText: `"of":"${name}"` });
      await editValue(page, first.first(), ['n'], '9');
    }
    await expect(page.locator('#pending-text')).toHaveText(pending.changesInFiles(2, 2));
    await page.locator('#pending-review').click();
    await expect(drawer(page).locator('.changes-file .change')).toHaveCount(2);
    await look('the changes of two files');
    await boxOf(page, 'b.jsonl').click();
    await expect(titleOf(page)).toHaveText(inView.filesTitle(3));
    await expect(page.locator('#pending-text')).toHaveText(
      inView.andOutOfView(1, pending.changesInFile(1, 'a.jsonl')),
    );
    await look('some files, and a change out of view');
    await page.locator('#pending-review').click();
    await expect(drawer(page)).toBeHidden();
    await listedFile(page, 'b.jsonl').getByRole('button', { name: common.more }).click();
    await expect(item(page, common.close)).toBeVisible();
    await look('the menu of a file');
    await close(page.getByRole('menu'));

    await applyFilter(page, 'n < 2');
    await expect(listedFile(page, 'c.jsonl').locator('.matches')).toHaveText(/^2 match · /);
    await look('the matches of each file');
    await more(page).click();
    await expect(item(page, viewBar.collapseAll)).toBeVisible();
    await expect(item(page, /^Export/)).toHaveCount(0);
    await look('the menu of the view, without what is for one file');
    await close(page.getByRole('menu'));
    await boxOf(page, 'c.jsonl').click();
    await applyFilter(page, 'rare');
    const others = button(page, viewBar.lookInAll(1));
    await expect(others).toBeVisible();
    await look('nothing matches in the files in view');

    // The page closes the sidebar of a window that gets narrow, a moment after it did.
    await page.setViewportSize({ width: 700, height: 720 });
    const toggle = button(page, layout.toggleSidebar);
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await toggle.click();
    for (const width of [700, 390]) {
      await page.setViewportSize({ width, height: 720 });
      await expect(allFiles(page)).toBeVisible();
      await look(`the files, ${width}px wide`, true);
    }

    // Every stop can be seen, and each has a name.
    await page.setViewportSize({ width: 1280, height: 720 });
    await others.click();
    await expect(titleOf(page)).toHaveText(inView.allTitle(4));
    await expect(rows(page)).toHaveCount(1);
    await allFiles(page).focus();
    const stops = await walker(page)(30);
    expect(stops.filter((stop) => stop.endsWith(' ""'))).toEqual([]);
    for (const name of ['a.jsonl', 'b.jsonl', 'c.jsonl', 'one.json']) {
      expect(stops.join('\n')).toContain(`"${inView.inViewName(name)}"`);
    }
  });
}

/** What has the focus now, by its name. */
const nameInUse = (page: Page): Promise<string> =>
  page.evaluate(() => {
    const element = document.activeElement;
    return element?.getAttribute('aria-label') ?? element?.textContent?.trim() ?? '';
  });

for (const theme of ['dark', 'light'] as const) {
  for (const width of [1280, 700, 390]) {
    test(`contrast, names and focus of the bar and the popup, ${theme}, ${width}px`, async ({
      page,
      run,
    }) => {
      test.setTimeout(180_000);
      await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
      await page.setViewportSize({ width, height: 720 });
      await openPage(page, await run({ files: [events()] }));
      const { look, close } = eyes(page);
      const press = (key: string) => page.keyboard.press(key);
      const walk = walker(page);
      const filter = page.locator('#filter-button');
      const rowsOfTree = popup(page).locator('.ft-row');

      // A narrow button shows its icon alone, and keeps its name.
      await expect(filter).toHaveAccessibleName(viewBar.filterButton);
      await expect(more(page)).toHaveAccessibleName(viewBar.more);
      await expect(page.locator('#search')).toHaveAccessibleName(viewBar.searchName);
      await look('the bar');

      await filter.focus();
      await press('Enter');
      await expect(popup(page)).toHaveAccessibleName(layout.filter);
      await listTab(page, filterPopup.code).click();
      await code(page).fill(
        'level == "error" and not (latency_ms > 100) and (service == "api" or any(items, qty > 1) or status in [200, 500])',
      );
      await answered(page, ')');
      await look('the filter as code');
      await listTab(page, filterPopup.tree).click();
      await expect(rowsOfTree).toHaveCount(5);
      await look('the filter as a tree');
      for (const name of [filterPopup.recent, filterPopup.syntax, filterPopup.suggested]) {
        await listTab(page, name).click();
        if (name === filterPopup.syntax) {
          await listOf(page).or(popup(page).locator('.items .oper')).first().focus();
          await popup(page).locator('.items .oper').first().focus();
          await expect(popup(page).locator('.usage')).toBeVisible();
        }
        await look(`the list ${name}`);
      }
      const value = rowsOfTree.first().locator('[data-part="value"]');
      await value.click();
      await expect(page.locator('.ft-list').getByRole('option').first()).toBeVisible();
      await look('the list of a value');
      await press('Escape');
      await rowsOfTree.first().locator('[data-part="field"]').fill('a b');
      await press('Tab');
      await expect(popup(page).locator('.popup-state.error')).toBeVisible();
      await expect(popup(page).locator('.ft-wrong')).toBeVisible();
      await look('a field that is none');
      await press('ControlOrMeta+z');
      await expect(popup(page).locator('.ft-wrong')).toHaveCount(0);

      // Every stop of the popup can be seen, each has a name, and `Esc` goes back to the button.
      await value.focus();
      const stops = await walk(20);
      expect(stops.filter((stop) => stop.endsWith(' ""'))).toEqual([]);
      for (const name of [filterPopup.apply, filterPopup.suggested, common.close, filterPopup.addFilter]) {
        expect(stops.join()).toContain(name);
      }
      await popup(page).getByRole('button', { name: filterPopup.apply }).focus();
      await press('Escape');
      await expect(popup(page)).toHaveCount(0);
      await expect(filter).toBeFocused();

      // The second line: a draft that is not applied, and an applied filter.
      await expect(page.locator('#filter-differs')).toBeVisible();
      await look('changes that are not applied');
      await press('Enter');
      await press('ControlOrMeta+Enter');
      await expect(popup(page)).toHaveCount(0);
      await expect(applied(page)).toBeVisible();
      await matches(page);
      await expect(filter).toBeFocused();
      await look('the second line');
      await applied(page).focus();
      await press('Tab');
      expect(await nameInUse(page)).toBe(viewBar.removeFilter);

      await more(page).focus();
      await press('Enter');
      await look('the menu');
      expect((await walk(5, 'ArrowDown')).join()).toContain(viewBar.wrapLines);
      await item(page, /^Bulk edit/).click();
      await look('the menu, with what can be changed');
      await close(page.getByRole('menu'));
      await expect(more(page)).toBeFocused();
    });
  }
}

/** Records for the tests of editing. Every second one is an error, and the last one is broken. */
const editable = (amount: number): string => {
  const lines = Array.from({ length: amount }, (_, at) => {
    const n = at + 1;
    return `{"n":${n},"level":"${n % 2 === 1 ? 'error' : 'info'}","user":{"id":${n * 7}}}`;
  });
  return `${lines.join('\n')}\n{"n":\n`;
};

for (const theme of ['dark', 'light'] as const) {
  test(`axe finds nothing while editing, ${theme}`, async ({ page, run }, testInfo) => {
    test.setTimeout(300_000);
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
    const press = (key: string) => page.keyboard.press(key);
    const { look, close } = eyes(page);
    const path = fileOf(testInfo, 'edits.jsonl', editable(40));
    await openPage(page, await run({ files: [path] }));
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
    const onRecords = () => page.locator('#viewport').focus();

    // ------------------------------------------------------------- a value
    await value(record(page, '1'), ['level']).click(ONLY_CURRENT);
    await press('Enter');
    await expect(field(page)).toBeFocused();
    await look('a value that is edited');
    await field(page).fill('warn');
    await press('Enter');
    await expect(page.locator('.edit-note')).toHaveText(editing.noValue);
    await look('a value that is no JSON');
    await field(page).fill('"warn"');
    await press('Enter');
    await expect(field(page)).toHaveCount(0);
    await pendingIs(page, 1);
    await expect(record(page, '1').getByRole('img', { name: editing.barChanged })).toBeVisible();
    await look('a changed record, and the bar');

    // --------------------------------------------------------- whole records
    await onRecords();
    await press('ArrowDown');
    await expect(current(page)).toContainText('"n":2');
    await chooseOfLine(page, editing.deleteRecord);
    await expect(record(page, '2').getByRole('img', { name: editing.barDeleted })).toBeVisible();
    await look('a deleted record');
    await press('Shift+F10');
    await expect(item(page, editing.restoreRecord)).toBeVisible();
    await look('the menu of a deleted record');
    await close(page.getByRole('menu'));
    await press('ArrowDown');
    await chooseOfLine(page, editing.duplicateRecord);
    const fresh = record(page, editing.newNumber);
    await expect(fresh.getByRole('img', { name: editing.barNew })).toBeVisible();
    await fresh.locator('.gut .fold').click();
    await expect(rows(page).filter({ has: page.locator('.bar.inserted') })).toHaveCount(7);
    await look('a new record, unfolded');
    await onRecords();
    await press('Home');
    await press('ArrowRight');
    await press('ArrowDown');
    await expect(current(page)).toContainText('"n": 1');
    await chooseOfLine(page, editing.renameKey);
    const name = page.getByRole('textbox', { name: recordEditor.newKey });
    await expect(name).toBeFocused();
    await look('a key that gets another name');
    await name.fill('level');
    await press('Enter');
    await expect(page.locator('.rename-key').getByRole('alert')).toBeVisible();
    await look('a name that is there already');
    await close(name);
    await onRecords();
    await press('ArrowLeft');
    await press('Enter');
    await expect(area(page)).toBeFocused();
    await look('a record as JSON');
    await area(page).fill('{"n": 1');
    await expect(page.locator('.record-editor').getByRole('status')).not.toHaveText(recordEditor.validJson);
    await look('a record that is no JSON');
    await close(area(page));
    await press('End');
    const broken = rows(page).filter({ has: page.locator('.num', { hasText: /^41$/ }) });
    await expect(broken).toBeVisible();
    await look('a broken record');

    // ----------------------------------------------------------- the drawer
    await bar(page).getByRole('button', { name: pending.changes }).click();
    await expect(drawer(page).locator('.change')).toHaveCount(3);
    await look('Changes');
    await bar(page).getByRole('button', { name: pending.discardAll }).click();
    await expect(dialog(page, pending.discardTitle)).toBeVisible();
    await look('the question before all is discarded');
    await close(dialog(page, pending.discardTitle));
    await page.getByRole('button', { name: sidebar.closeNamed('edits.jsonl') }).click();
    const question = page.getByRole('dialog', { name: /^Close .*\?$/ });
    await expect(question).toBeVisible();
    await look('the question before a file is closed');
    await close(question);
    await drawer(page).getByRole('button', { name: common.close }).click();

    // --------------------------------------------------------- bulk changes
    await applyFilter(page, IS_ERROR);
    await matches(page);
    await (await menuEntry(page, /^Bulk edit/)).click();
    await expect(item(page, bulkEdit.setField)).toBeVisible();
    await look('the menu Bulk edit');
    await close(page.getByRole('menu'));
    for (const [entry, title, fields, count] of [
      [bulkEdit.setField, bulkEdit.setTitle, ['level', '"fatal"'], 6],
      [bulkEdit.removeField, bulkEdit.removeTitle, ['level'], 3],
      [bulkEdit.renameField, bulkEdit.renameTitle, ['level', 'severity'], 6],
      [bulkEdit.deleteMatches, bulkEdit.deleteTitle, [], 3],
    ] as const) {
      await openBulkChange(page, entry);
      const box = dialog(page, title);
      for (const [at, text] of fields.entries()) await box.locator('input').nth(at).fill(text);
      await expect(box.getByRole('button', { name: bulkEdit.add })).toBeEnabled();
      await expect(box.locator('.bulk-samples code')).toHaveCount(count);
      await look(title);
      if (title === bulkEdit.setTitle) {
        await box.locator('input').nth(1).fill('fatal');
        await expect(box.getByRole('alert')).toHaveText(exportTexts.notJson);
        await look('a bulk change with a wrong value');
        await box.locator('input').nth(0).fill('level[');
        await box.locator('input').nth(1).fill('1');
        await expect(box.locator('.bulk-preview.stale')).toBeVisible();
        await look('a bulk change with a wrong field');
      }
      await close(box);
    }
    await onRecords();
    await press('Home');
    await value(record(page, '3'), ['level']).click(ONLY_CURRENT);
    await press('Enter');
    await field(page).fill('"info"');
    await press('Enter');
    await expect(record(page, '3')).toContainText(editing.noLongerMatches);
    await look('a record that no longer matches');
    await page.locator('#filter-remove').click();
    await expect(count(page)).toBeHidden();
  });

  test(`axe finds nothing while saving, ${theme}`, async ({ page, run }, testInfo) => {
    test.setTimeout(300_000);
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
    const press = (key: string) => page.keyboard.press(key);
    const { look, close } = eyes(page);
    const path = fileOf(testInfo, 'saves.jsonl', '{"before":true}\n');
    // Its session was used when the file was another one.
    await (await run({ args: IN_SESSION, files: [path] })).stop();
    writeFileSync(path, '{"n":1}\n{"n":2}\n{"n":3}\n');
    await openPage(page, await run({ args: IN_SESSION }));
    await expect(page.locator('.banner.since')).toBeVisible();
    await look('a file that has changed since the session was used');
    await page.locator('.banner.since').getByRole('button').click();

    const edit = async (number: string, text: string) => {
      await value(record(page, number), ['n']).click(ONLY_CURRENT);
      await press('Enter');
      await field(page).fill(text);
      await press('Enter');
      await expect(field(page)).toHaveCount(0);
    };
    await edit('1', '10');
    await pendingIs(page, 1);
    if (process.platform === 'linux') {
      const held = await hold(path);
      await press('ControlOrMeta+s');
      await expect(bar(page).getByRole('button', { name: common.stop })).toBeVisible();
      await expect(page.locator('#pending-text')).toHaveText(pending.writing(0));
      await look('a save that runs');
      await bar(page).getByRole('button', { name: common.stop }).click();
      await held.release();
      await pendingIs(page, 1);
    }

    // ------------------------------------------------- another program writes
    const theirs = openSync(path, 'a');
    writeSync(theirs, '{"n":4}\n');
    await expect(toast(page, banners.recordsAdded(1))).toBeVisible();
    await look('a file that has grown');
    await press('ControlOrMeta+s');
    const anyway = dialog(page, pending.saveAnywayTitle('saves.jsonl'));
    await expect(anyway).toBeVisible();
    await look('the question before a growing file is saved');
    await anyway.getByRole('button', { name: pending.saveAnyway }).click();
    await expect(toast(page, pending.saved)).toBeVisible();
    await pendingIs(page, 0);
    writeSync(theirs, '{"n":5}\n');
    closeSync(theirs);
    const late = page.locator('.banner.late');
    await expect(late).toBeVisible({ timeout: 30_000 });
    await look('a program that writes to the old file');
    await late.getByRole('button', { name: common.close }).click();

    await edit('2', '20');
    writeFileSync(path, '{"other":true}\n');
    const disk = page.locator('.banner.disk');
    await expect(disk).toContainText(pending.cannotBeApplied);
    await look('a file that another program has changed');
    await press('ControlOrMeta+s');
    const refusal = dialog(page, pending.notSaved('saves.jsonl'));
    await expect(refusal).toBeVisible();
    await look('a file that was not saved');
    await close(refusal);
    await disk.getByRole('button', { name: banners.reload }).click();
    const again = dialog(page, pending.readAgain('saves.jsonl'));
    await expect(again).toBeVisible();
    await look('the question before a file is read again');
    await again.getByRole('button', { name: pending.discardAndReload }).click();
    await expect(record(page, '1')).toContainText('"other"');
    await expect(disk).toBeHidden();
    rmSync(path);
    await expect(disk).toContainText(banners.deleted('saves.jsonl'));
    await look('a file that was deleted');
    await disk.getByRole('button', { name: pending.saveAs }).click();
    const saveAs = dialog(page, pending.saveAsTitle);
    await expect(saveAs.getByRole('textbox', { name: pending.path })).toBeFocused();
    await look('Save as');
    await saveAs.getByRole('textbox').fill(fileOf(testInfo, 'taken.jsonl', '{}\n'));
    await press('Enter');
    await expect(saveAs.getByRole('alert')).toBeVisible();
    await look('Save as over another file');
    await close(saveAs);
  });
}

// ------------------------------------------------------------------------ keys

/** What the hands do: keys alone. */
interface Hands {
  page: Page;
  info: TestInfo;
  press(key: string, times?: number): Promise<void>;
  type(text: string): Promise<void>;
  /** Goes to an element with `Tab`, or backwards. It fails when no `Tab` leads there. */
  tab(to: Locator, key?: 'Tab' | 'Shift+Tab'): Promise<void>;
  /** The same, and presses it. */
  use(it: Locator, key?: string): Promise<void>;
  /** Goes to an entry of the open menu with `↓`, and presses it. */
  choose(name: string | RegExp): Promise<void>;
}

/** The part of the UI reference, the action, its keys, and how it is done and seen. */
type Action = readonly [part: string, action: string, keys: string, act: (hands: Hands) => Promise<void>];

/** More stops than the page has. */
const STOPS_MAX = 150;

function handsOf(page: Page, info: TestInfo): Hands {
  const press = async (key: string, times = 1) => {
    for (let time = 0; time < times; time++) await page.keyboard.press(key);
  };
  const hasFocus = (it: Locator) =>
    it.evaluateAll((all) => all.some((element) => element === document.activeElement));
  const tab = async (to: Locator, key: 'Tab' | 'Shift+Tab' = 'Tab') => {
    await expect(to.first(), 'it is there').toBeVisible();
    for (let stop = 0; stop < STOPS_MAX; stop++) {
      if (await hasFocus(to)) return;
      await press(key);
    }
    throw new Error(`${key} does not lead to ${to}`);
  };
  return {
    ...{ page, info, press, tab },
    type: (text) => page.keyboard.type(text),
    use: async (it, key = 'Enter') => {
      await tab(it);
      await press(key);
    },
    choose: async (name) => {
      const wanted = item(page, name);
      await expect(wanted).toBeEnabled();
      const entries = await item(page, /./).count();
      for (let step = 0; step <= entries; step++) {
        if (await hasFocus(wanted)) return press('Enter');
        await press('ArrowDown');
      }
      throw new Error(`↓ does not lead to ${name}`);
    },
  };
}

/** Fails when the pointer was used, or when a step leaves the focus nowhere. */
async function doAll(page: Page, info: TestInfo, actions: readonly Action[]): Promise<void> {
  const hands = handsOf(page, info);
  for (const [part, action, keys, act] of actions) {
    await test.step(`${part}: ${action}, by ${keys}`, async () => {
      await act(hands);
      const where = () => page.evaluate(() => document.activeElement?.tagName ?? 'nothing');
      await expect.poll(where, `the focus after "${action}"`).not.toMatch(/^(BODY|HTML|nothing)$/);
    });
  }
  const pointed = await page.evaluate(() => (window as unknown as { pointed: number }).pointed);
  expect(pointed, 'presses of the pointer').toBe(0);
}

/** Counts what a pointer does, over all pages of a test. */
async function watchPointer(page: Page): Promise<void> {
  await page.addInitScript(() => {
    Object.assign(window, { pointed: 0 });
    const counted = window as unknown as { pointed: number };
    window.addEventListener('pointerdown', () => counted.pointed++, true);
  });
}

/** Opens the filter as code, writes one and applies it. */
async function applyKeys({ page, press, type, tab }: Hands, text: string, lastWord: string): Promise<void> {
  await tab(page.locator('#viewport'));
  await press('f');
  if (!(await code(page).count())) {
    await tab(listTab(page, filterPopup.tree), 'Shift+Tab');
    await press('ArrowLeft');
    await tab(code(page));
  }
  await press('ControlOrMeta+a');
  await type(text);
  await answered(page, lastWord);
  // A field with several lines tells nothing about its list.
  if (await page.getByRole('listbox', { name: layout.completions }).count()) await press('Escape');
  await expect(page.getByRole('listbox', { name: layout.completions })).toHaveCount(0);
  await press('ControlOrMeta+Enter');
  await settled(page);
}

/** Goes to the tabs beside the editor of the popup, and with the arrows to one of them. */
async function showList({ page, tab, press }: Hands, name: string): Promise<void> {
  const wanted = listTab(page, name);
  await tab(popup(page).locator('.lists [role="tab"][tabindex="0"]'));
  for (let step = 0; step < 3 && (await wanted.getAttribute('aria-selected')) !== 'true'; step++) {
    await press('ArrowRight');
  }
  await expect(wanted).toBeFocused();
}

/** Opens the menu of the view, and presses an entry of it. */
async function pick({ page, use, choose }: Hands, name: string | RegExp): Promise<void> {
  await use(more(page));
  await choose(name);
}

const isPressed = (it: Locator, value: boolean) => expect(it).toHaveAttribute('aria-pressed', String(value));

/** Sections 3, 4, 5 and 9: the frame, the records and the filter. */
const VIEWER: Action[] = [
  // ------------------------------------------------------------- the top bar
  [
    '3',
    'Close and open the sidebar',
    'Tab, Enter',
    async ({ page, tab, press }) => {
      const toggle = button(page, layout.toggleSidebar);
      await tab(toggle);
      await press('Enter');
      await expect(toggle).toHaveAttribute('aria-expanded', 'false');
      await press('Space');
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    },
  ],
  [
    '3',
    'Open files',
    'Ctrl O, or Tab, Enter',
    async ({ page, press, use }) => {
      for (const open of [
        () => press('ControlOrMeta+o'),
        () => use(page.locator('#open-files')),
        () => use(page.locator('#add-file')),
      ]) {
        await open();
        await expect(dialog(page, sidebar.openTitle)).toBeVisible();
        await press('Escape');
        await expect(dialog(page, sidebar.openTitle)).toHaveCount(0);
      }
    },
  ],
  [
    '3',
    'Keyboard shortcuts',
    '?, or Tab, Enter; Close',
    async ({ page, press, use, tab }) => {
      await use(button(page, layout.keyboardShortcuts));
      await expect(dialog(page, helpDialog.title)).toBeVisible();
      await use(dialog(page, helpDialog.title).getByRole('button', { name: common.close }).first());
      await expect(dialog(page, helpDialog.title)).toHaveCount(0);
      await tab(page.locator('#viewport'));
      await press('?');
      await expect(dialog(page, helpDialog.title)).toBeVisible();
      await press('Escape');
      await expect(dialog(page, helpDialog.title)).toHaveCount(0);
    },
  ],
  [
    '3',
    'Switch theme',
    'Tab, Enter',
    async ({ page, use, press }) => {
      const root = page.locator('html');
      const before = (await root.getAttribute('data-theme')) ?? '';
      await use(button(page, layout.switchTheme));
      await expect(root).not.toHaveAttribute('data-theme', before);
      await press('Enter');
      await expect(root).toHaveAttribute('data-theme', before);
    },
  ],
  // -------------------------------------------------------------- the sidebar
  [
    '3',
    'Make a file active',
    'Tab, Enter',
    async ({ page, use }) => {
      const file = (name: string) => page.locator('#files .open').filter({ hasText: name });
      await use(file('orders.json'));
      await expect(page.locator('#file-name')).toHaveText(/orders\.json$/);
      await use(file('events.jsonl'));
      await expect(page.locator('#file-name')).toHaveText(/events\.jsonl$/);
      await expect(record(page, '1')).toBeVisible();
      await profiled(page);
    },
  ],
  [
    '3',
    'Find a field, and filter by it',
    'Tab, type, Enter; Esc',
    async ({ page, tab, type, use, press }) => {
      await tab(page.getByRole('searchbox', { name: layout.findField }));
      await type('LATENCY');
      await expect(page.locator('#fields .field')).toHaveCount(1);
      await use(page.locator('#fields .field'));
      await expect(popup(page).locator('.popup-edit input').first()).toHaveValue('latency_ms');
      await expect
        .poll(() => page.evaluate(() => document.activeElement?.closest('.filter-popup') !== null))
        .toBe(true);
      await press('Escape');
      if (await popup(page).count()) await press('Escape');
      await settled(page);
      await expect(applied(page)).toBeHidden();
      // The unfinished row is the draft still.
      await use(page.locator('#filter-button'));
      await use(popup(page).getByRole('button', { name: filterPopup.clear, exact: true }));
      await press('Escape');
      if (await popup(page).count()) await press('Escape');
      await settled(page);
      await tab(page.getByRole('searchbox', { name: layout.findField }), 'Shift+Tab');
      await press('ControlOrMeta+a');
      await press('Delete');
    },
  ],
  [
    '3',
    'Use a condition of the field card',
    'Tab, →, ↓, Enter; Esc',
    async ({ page, tab, press }) => {
      const card = page.locator('.field-card');
      await tab(page.locator('#fields .field').filter({ hasText: 'level' }));
      await expect(card).toBeVisible();
      await press('ArrowRight');
      await expect(card).toBeFocused();
      await press('Escape');
      await expect(card).toHaveCount(0);
      await expect(page.locator('#fields .field').filter({ hasText: 'level' })).toBeFocused();
      await press('Shift+Tab');
      await press('Tab');
      await expect(card).toBeVisible();
      await press('ArrowRight');
      await press('ArrowDown');
      const first = card.locator('button').first();
      await expect(first).toBeFocused();
      const text = (await first.locator('code').textContent()) ?? '';
      await press('Enter');
      await expect(applied(page)).toHaveText(text);
      await settled(page);
      await matches(page);
    },
  ],
  // --------------------------------------------------------------- the filter
  [
    '3, 5',
    'Clear the filter',
    'Tab, Enter',
    async (hands) => {
      const { page, use } = hands;
      await use(page.locator('#filter-remove'));
      await expect(applied(page)).toBeHidden();
      await expect(count(page)).toBeHidden();
    },
  ],
  [
    '3',
    'Search, and end it',
    '/, type, Enter; Tab, Enter; Esc',
    async ({ page, press, type, tab, use }) => {
      await tab(page.locator('#viewport'));
      await press('/');
      await expect(page.locator('#search')).toBeFocused();
      await type('timed');
      await press('Enter');
      await expect(page.locator('#viewport')).toBeFocused();
      await matches(page);
      await use(page.locator('#search-clear'));
      await expect(page.locator('#search')).toBeFocused();
      await expect(count(page)).toBeHidden();
      await press('Escape');
      await expect(page.locator('#viewport')).toBeFocused();
    },
  ],
  [
    '5',
    'Type a filter, complete it, apply it',
    'F, ←, Tab, Ctrl Enter',
    async (hands) => {
      const { page, press, type, tab, use } = hands;
      await tab(page.locator('#viewport'));
      await press('f');
      await tab(listTab(page, filterPopup.tree), 'Shift+Tab');
      await press('ArrowLeft');
      await tab(code(page));
      await type('lev');
      await answered(page, 'lev');
      await expect(completions(page).getByRole('option').first()).toContainText('level');
      await press('Tab');
      await expect(code(page)).toHaveValue(/^level ?$/);
      await type(' == "error"');
      await answered(page, '"error"');
      await press('ControlOrMeta+Enter');
      await matches(page);
      await expect(page.locator('#filter-button')).toBeFocused();
      await expect(applied(page)).toHaveText(IS_ERROR);
      // The line below the bar opens it too.
      await use(applied(page));
      await expect(popup(page)).toBeVisible();
      await press('Escape');
      if (await popup(page).count()) await press('Escape');
      await settled(page);
    },
  ],
  [
    '5',
    'Use a recent filter, keep it at the top, and clear the others',
    'Tab, Enter, Space',
    async (hands) => {
      const { page, use, press, tab } = hands;
      await applyKeys(hands, 'status >= 500', '500');
      await use(page.locator('#filter-button'));
      await showList(hands, filterPopup.recent);
      const entry = listOf(page).locator('button.use').filter({ hasText: IS_ERROR });
      await use(entry);
      await expect(code(page)).toHaveValue(IS_ERROR);
      const star = listOf(page).locator('.entry').filter({ hasText: IS_ERROR }).locator('.star');
      await tab(star);
      await press('Space');
      await isPressed(star, true);
      await use(listOf(page).getByRole('button', { name: filterBar.clearHistory }));
      // The one that is applied stands there as well.
      await expect(listOf(page).locator('.entry')).toHaveCount(2);
      await use(popup(page).getByRole('button', { name: filterPopup.apply }));
      await settled(page);
      await expect(applied(page)).toHaveText(IS_ERROR);
    },
  ],
  [
    '3, 5',
    'Add what is suggested, and an example of the syntax',
    'Tab, Enter',
    async (hands) => {
      const { page, use } = hands;
      await use(page.locator('#filter-remove'));
      await expect(applied(page)).toBeHidden();
      await use(page.locator('#filter-button'));
      await showList(hands, filterPopup.suggested);
      const first = listOf(page).locator('button').first();
      const text = (await first.locator('code').textContent()) ?? '';
      await use(first);
      await expect(code(page)).toHaveValue(text);
      await showList(hands, filterPopup.syntax);
      await use(popup(page).locator('.help .items button').first());
      await expect(code(page)).toHaveValue(/ and |\nand /);
      await use(popup(page).getByRole('button', { name: filterPopup.apply }));
      await settled(page);
      await expect(applied(page)).toContainText(text);
    },
  ],
  // ------------------------------------------------------------- the view bar
  [
    '3',
    'Expand to a level, and collapse all',
    'Tab, Enter, ↓; Esc',
    async ({ page, use, press, choose }) => {
      await use(page.locator('#filter-remove'));
      await expect(count(page)).toBeHidden();
      const inside = rows(page).filter({ hasText: /^\s*"level":/ });
      await use(more(page));
      for (const depth of ['1', '3', layout.allLevels, '2']) {
        const one = page.getByRole('menuitemradio', { name: depth, exact: true });
        for (
          let step = 0;
          step < 12 && !(await one.evaluate((it) => it === document.activeElement));
          step++
        ) {
          await press('ArrowDown');
        }
        await press('Enter');
        await expect(one).toHaveAttribute('aria-checked', 'true');
        await expect(one).toBeFocused();
      }
      await expect(inside.first()).toBeVisible();
      await choose(viewBar.collapseAll);
      await expect(inside).toHaveCount(0);
      await press('Escape');
      await expect(more(page)).toBeFocused();
    },
  ],
  [
    '3',
    'Colors and Wrap long lines',
    'Tab, Enter, ↑',
    async ({ page, use, press }) => {
      await use(more(page));
      for (const [name, atFirst] of [
        [viewBar.wrapLines, false],
        [layout.colours, true],
      ] as const) {
        const entry = page.getByRole('menuitemcheckbox', { name });
        await press('ArrowUp');
        await expect(entry).toBeFocused();
        for (const isOn of [atFirst, !atFirst]) {
          await expect(entry).toHaveAttribute('aria-checked', String(isOn));
          await press('Enter');
        }
        await expect(entry).toHaveAttribute('aria-checked', String(atFirst));
      }
      await press('Escape');
    },
  ],
  // -------------------------------------------------------------- the records
  [
    '4',
    'Move line by line, page by page, and to the ends',
    '↑ ↓, Space, PgUp PgDn, Home End',
    async ({ page, tab, press }) => {
      await tab(page.locator('#viewport'));
      await toTheTop(page);
      await press('ArrowDown');
      // Read before the move is drawn, it would be the line of before.
      await expect(current(page).locator('.num')).toHaveText('2');
      const before = 2;
      await press('ArrowDown');
      await expect(current(page).locator('.num')).toHaveText(String(before + 1));
      await press('ArrowUp');
      await expect(current(page).locator('.num')).toHaveText(String(before));
      const top = async () => Number((await numbers(page))[0]?.replaceAll(',', ''));
      for (const [down, up] of [
        ['Space', 'Shift+Space'],
        ['PageDown', 'PageUp'],
      ] as const) {
        await press(down);
        await expect.poll(top).toBeGreaterThan(1);
        await press(up);
        await expect.poll(top).toBe(1);
      }
      await press('End');
      await expect(record(page, '2,000')).toBeVisible();
      await press('Home');
      await expect.poll(top).toBe(1);
    },
  ],
  [
    '4',
    'Expand, collapse, and expand a record fully',
    '→ ←, Shift →',
    async ({ page, press }) => {
      const inside = rows(page).filter({ hasText: /^\s*"level":/ });
      await press('ArrowDown');
      await press('ArrowRight');
      await expect(inside.first()).toBeVisible();
      await press('ArrowLeft');
      await expect(inside).toHaveCount(0);
      await press('Shift+ArrowRight');
      await expect(
        rows(page)
          .filter({ hasText: /^\s*"id":/ })
          .first(),
      ).toBeVisible();
      await press('ArrowLeft');
      await expect(inside).toHaveCount(0);
    },
  ],
  [
    '4',
    'Pick a value of a record',
    '. and ,',
    async ({ page, press }) => {
      await press('.');
      const first = await picked(page).getAttribute('data-path');
      await press('.');
      await expect(picked(page)).not.toHaveAttribute('data-path', first ?? '');
      await press(',');
      await expect(picked(page)).toHaveAttribute('data-path', first ?? '');
    },
  ],
  [
    '9',
    'Go to a record, a part, the first and the last',
    'G, or Tab, Enter',
    async ({ page, press, type, use }) => {
      const field = page.getByRole('textbox', { name: 'Go to record' });
      for (const [target, number] of [
        ['1500', '1,500'],
        ['50%', '1,001'],
        ['last', '2,000'],
        ['first', '1'],
      ] as const) {
        if (target === '50%') await use(page.locator('#st-position'));
        else await press('g');
        await expect(field).toBeFocused();
        await type(target);
        await press('Enter');
        await expect(record(page, number)).toBeVisible();
        await expect(page.locator('#viewport')).toBeFocused();
      }
    },
  ],
  // ------------------------------------------------------ the actions of a row
  [
    '7',
    'Copy a value, its path, and the record',
    'Tab, Enter; menu ↓',
    async ({ page, press, tab, choose }) => {
      const copies = () => page.evaluate(() => (window as unknown as { copies: string[] }).copies);
      await expect(current(page).locator('.num')).toHaveText('1'); // it was gone to
      await press('.');
      const path = (await picked(page).getAttribute('data-path')) ?? '[]';
      await tab(button(page, records.copyValue));
      await press('Enter');
      await expect.poll(async () => (await copies()).length).toBe(1);
      for (const entry of ['Copy path', 'Copy record as JSON']) {
        await tab(button(page, common.more).and(page.locator('.row-actions button')));
        await press('Enter');
        await choose(new RegExp(`^${entry}`));
      }
      await expect.poll(async () => (await copies()).length).toBe(3);
      const [, name, text] = await copies();
      expect(name).toBe((JSON.parse(path) as string[]).join('.'));
      expect(JSON.parse(text ?? '')).toHaveProperty('level');
    },
  ],
  [
    '5, 7',
    'Filter by this, and show it in context',
    'Tab, Enter; menu ↓',
    async ({ page, tab, press, choose }) => {
      await tab(button(page, 'Filter by this'), 'Shift+Tab');
      await press('Enter');
      const first = popover(page).getByRole('menuitem').first();
      await expect(first).toBeFocused();
      const text = (await first.textContent()) ?? '';
      await press('Enter');
      await expect(applied(page)).toHaveText(text);
      await expect(page.locator('#viewport')).toBeFocused();
      await settled(page);
      await screen(page);
      await toTheTop(page);
      await press('ArrowDown');
      await tab(button(page, common.more).and(page.locator('.row-actions button')));
      await press('Enter');
      await choose(/^Show in context/);
      await expect(applied(page)).toBeHidden();
      await expect(count(page)).toBeHidden();
    },
  ],
  // --------------------------------------------------------- a document, lists
  [
    '3, 4',
    'Zoom into a list, and back',
    'Tab, Enter; →; menu ↓; Backspace',
    async ({ page, use, tab, press, choose }) => {
      const crumbs = page.locator('#crumbs button');
      await use(page.locator('#files .open').filter({ hasText: 'orders.json' }));
      await expect(rows(page).filter({ hasText: '"orders"' })).toBeVisible();
      const back = async (by: 'key' | 'crumb') => {
        await expect(crumbs).toHaveCount(2);
        if (by === 'crumb') await use(crumbs.first());
        else {
          await tab(page.locator('#viewport'));
          await press('Backspace');
        }
        await expect(crumbs).toHaveCount(1);
      };
      // By the line of the breadcrumb, by the menu, and by the arrow on a list that is shown as a stub.
      await use(page.locator('#zoom-into'));
      await choose(/^orders/);
      await back('crumb');
      await tab(page.locator('#viewport'));
      await toTheTop(page);
      const list = current(page).filter({ hasText: '"orders"' });
      await expect(async () => {
        await press('ArrowDown');
        await expect(list).toHaveCount(1, { timeout: 100 });
      }).toPass();
      await tab(button(page, common.more).and(page.locator('.row-actions button')));
      await press('Enter');
      await choose(/^Zoom in/);
      await back('key');
    },
  ],
  [
    '3',
    'Go to a member of an object',
    'Tab, Enter',
    async ({ page, use }) => {
      await use(page.locator('#fields .field').filter({ hasText: 'orders' }));
      await expect(current(page)).toContainText('"orders"');
    },
  ],
  [
    '3',
    'Leave a list with the focus on one of its fields',
    'Tab, Backspace, G',
    async ({ page, use, tab, press, choose }) => {
      await use(page.locator('#zoom-into'));
      await choose(/^orders/);
      await expect(page.locator('#crumbs button')).toHaveCount(2);
      await tab(page.locator('#fields .field').filter({ hasText: 'status' }), 'Shift+Tab');
      await press('Backspace');
      await expect(page.locator('#crumbs button')).toHaveCount(1);
      // The field went with its list. The next key is one of the page, and no letter in a search.
      await expect(page.locator('#viewport')).toBeFocused();
      await press('g');
      await expect(page.getByRole('textbox', { name: 'Go to record' })).toBeFocused();
      await expect(page.getByRole('searchbox', { name: layout.findField })).toHaveValue('');
      await press('Escape');
    },
  ],
];

test('everything has a key: the viewer and the filter', async ({ page, run }, testInfo) => {
  test.setTimeout(180_000);
  await watchPointer(page);
  await page.addInitScript(() => {
    const copies: string[] = [];
    Object.assign(window, { copies });
    navigator.clipboard.write = async (items) => {
      for (const one of items) copies.push(await (await one.getType('text/plain')).text());
    };
    navigator.clipboard.writeText = async (text) => {
      copies.push(text);
    };
  });
  const program = await run({ files: [orders(), events()] });
  await page.goto(program.url);
  await expect(page.locator('#files .file')).toHaveCount(2);
  await doAll(page, testInfo, VIEWER);
});

/** Section 8: the Open dialog, the list of files, and a document that breaks off. */
const FILES: Action[] = [
  [
    '8',
    'Open a file by its path',
    'Ctrl O, type, Enter',
    async ({ page, info, press, type }) => {
      await press('ControlOrMeta+o');
      const box = dialog(page, sidebar.openTitle);
      await expect(box.locator('input').first()).toBeFocused();
      await expect(listed(box).first()).toBeVisible();
      await press('ControlOrMeta+a');
      await type(info.outputPath('files', 'broken.json'));
      await expect(box.getByRole('button', { name: sidebar.openFile, exact: true })).toBeEnabled();
      await press('Enter');
      await expect(box).toHaveCount(0);
      await expect(page.locator('#file-name')).toHaveText('broken.json');
    },
  ],
  [
    '4',
    'Read a document that breaks off as JSONL',
    '↓, →',
    async ({ page, tab, press }) => {
      await tab(page.locator('#viewport'));
      await press('End');
      const last = page
        .locator('#viewport .row.current')
        .filter({ has: page.locator('[data-act="reopen"]') });
      await expect(async () => {
        await press('ArrowDown');
        await expect(last).toHaveCount(1, { timeout: 100 });
      }).toPass();
      await press('ArrowRight');
      await expect(page.locator('#file-format')).toHaveText('JSONL');
      await expect(record(page, '1')).toBeVisible();
    },
  ],
  [
    '8',
    'Read a file as the other kind',
    'Tab, Enter; menu ↓',
    async ({ page, tab, press, choose }) => {
      const row = page.locator('#files .file').filter({ hasText: 'broken.json' });
      await tab(row.getByRole('button', { name: common.more }), 'Shift+Tab');
      await press('Enter');
      await choose(sidebar.reopenJson);
      await expect(page.locator('#file-format')).toHaveText('JSON');
      await expect(rows(page).first()).toBeVisible();
    },
  ],
  [
    '8',
    'Choose files in folders',
    'Tab, ↓, Space, Enter',
    async ({ page, use, tab, press }) => {
      await use(page.locator('#open-files'));
      const box = dialog(page, sidebar.openTitle);
      const options = listed(box);
      await expect(options.first()).toBeVisible();
      // Up by the path, and down again.
      const crumbs = box.getByRole('navigation', { name: sidebar.folder }).getByRole('button');
      const before = await crumbs.count();
      await tab(crumbs.nth(before - 2));
      await press('Enter');
      await expect(crumbs).toHaveCount(before - 1);
      await tab(options.filter({ hasText: /^files/ }));
      await press('Enter');
      await expect(crumbs).toHaveCount(before);
      await tab(options.filter({ hasText: 'f00.jsonl' }));
      await press('Space');
      await press('ArrowDown');
      await expect(options.filter({ hasText: 'f01.jsonl' })).toBeFocused();
      await press('Space');
      await expect(chosen(box)).toHaveCount(2);
      await use(box.getByRole('button', { name: sidebar.openCount(2) }));
      await expect(box).toHaveCount(0);
    },
  ],
  [
    '8',
    'See all files, and use a recent one',
    'Tab, type, Enter',
    async ({ page, use, tab, press, type }) => {
      await use(page.locator('#open-files'));
      const box = dialog(page, sidebar.openTitle);
      await expect(listed(box).first()).toBeVisible();
      await expect(listed(box).filter({ hasText: 'notes.txt' })).toHaveCount(0);
      await tab(box.getByRole('combobox', { name: sidebar.whichFiles }));
      await type(sidebar.allFiles);
      await expect(listed(box).filter({ hasText: 'notes.txt' })).toHaveCount(1);
      await use(box.locator('.browser-recent .item').first(), 'Space');
      await expect(chosen(box)).toHaveCount(1);
      await use(box.getByRole('button', { name: common.cancel }));
      await expect(box).toHaveCount(0);
      await press('Shift+Tab');
    },
  ],
  [
    '8',
    'Find a file, and close those that are found',
    'Tab, type, Enter',
    async ({ page, tab, type, use, press }) => {
      const search = page.getByRole('searchbox', { name: layout.findFile });
      await tab(search);
      await type('f1');
      const names = page.locator('#files .file').filter({ visible: true });
      await expect(names).toHaveCount(10);
      await use(page.locator('#close-listed'));
      await expect(names).toHaveCount(14);
      await press('Shift+Tab');
    },
  ],
  [
    '8',
    'Close a file, and the others',
    'Tab, Enter; menu ↓',
    async ({ page, use, tab, press, choose }) => {
      const files = page.locator('#files .file');
      const before = await files.count();
      await use(page.getByRole('button', { name: sidebar.closeNamed('f05.jsonl') }));
      await expect(files).toHaveCount(before - 1);
      await tab(files.filter({ hasText: 'long.jsonl' }).getByRole('button', { name: common.more }));
      await press('Enter');
      await choose(sidebar.closeOthers);
      await expect(files).toHaveCount(1);
      await expect(page.locator('#file-name')).toHaveText('long.jsonl');
    },
  ],
  [
    '4',
    'Show more of a long text',
    '→',
    async ({ page, tab, press }) => {
      const text = rows(page).filter({ hasText: /^\s*"text":/ });
      await tab(page.locator('#viewport'));
      await toTheTop(page);
      await press('ArrowDown');
      await press('ArrowRight');
      await expect(text).toBeVisible();
      await press('ArrowDown');
      await expect(current(page)).toContainText('"text":');
      await expect(text.getByRole('button', { name: records.showMore, includeHidden: true })).toHaveCount(1);
      await press('ArrowRight');
      await expect(text.getByRole('button', { name: records.showMore, includeHidden: true })).toHaveCount(0);
      await expect(text).toContainText('the end');
    },
  ],
  [
    '8',
    'Read a file again that has changed',
    'Tab, Enter',
    async ({ page, info, use }) => {
      fileOf(info, 'long.jsonl', '{"other":1}\n');
      const banner = page.locator('.banner.disk');
      await expect(banner).toBeVisible();
      await use(banner.getByRole('button', { name: 'Reload', exact: true }));
      await expect(rows(page).filter({ hasText: '"other"' })).toBeVisible(); // it is still unfolded
      await expect(banner).toBeHidden();
    },
  ],
  [
    '8',
    'Close the last file, and open another',
    'Tab, Enter',
    async ({ page, use, press }) => {
      await use(page.getByRole('button', { name: sidebar.closeNamed('long.jsonl') }));
      await expect(button(page, layout.openFilesButton)).toBeFocused();
      await press('Enter');
      await expect(dialog(page, sidebar.openTitle)).toBeVisible();
      await press('Escape');
      await expect(button(page, layout.openFilesButton)).toBeFocused();
    },
  ],
];

test('everything has a key: files', async ({ page, run }, testInfo) => {
  test.setTimeout(180_000);
  await watchPointer(page);
  const names = Array.from({ length: 22 }, (_, n) => `f${String(n).padStart(2, '0')}.jsonl`);
  for (const name of names) fileOf(testInfo, name, `{"of":"${name}"}\n`);
  const long = fileOf(testInfo, 'long.jsonl', `{"text":"${'x'.repeat(3_000)} the end"}\n`);
  fileOf(testInfo, 'broken.json', '{"a":1,"b":[1,2}\n');
  fileOf(testInfo, 'notes.txt', 'nothing\n');
  const files = [...names.slice(2), long];
  const program = await run({ files, cwd: testInfo.outputPath('files') });
  await openPage(page, program);
  await doAll(page, testInfo, FILES);
});

/** Section 23: the files in view. */
const FILES_IN_VIEW: Action[] = [
  [
    '23',
    'View all files, and go back',
    'Tab, Enter, Space; Ctrl A',
    async ({ page, use, press }) => {
      await use(allFiles(page));
      await expect(titleOf(page)).toHaveText(inView.allTitle(4));
      await expect(rows(page)).toHaveCount(14);
      await use(page.getByRole('checkbox', { name: inView.allInView }), 'Space');
      await expect(titleOf(page)).toHaveText('a.jsonl');
      await press('ControlOrMeta+a');
      await expect(titleOf(page)).toHaveText(inView.allTitle(4));
    },
  ],
  [
    '23',
    'Take a file out of the view, and add it',
    'Tab, Space; ↑ ↓',
    async ({ page, use, press }) => {
      await use(boxOf(page, 'b.jsonl'), 'Space');
      await expect(boxOf(page, 'b.jsonl')).not.toBeChecked();
      await expect(titleOf(page)).toHaveText(inView.filesTitle(3));
      await press('ArrowDown');
      await expect(boxOf(page, 'c.jsonl')).toBeFocused();
      await press('ArrowUp');
      await press('Space');
      await expect(titleOf(page)).toHaveText(inView.allTitle(4));
    },
  ],
  [
    '23',
    'Take an object out of the view, and add it',
    'Tab, Space',
    async ({ page, use, press }) => {
      await use(boxOf(page, 'one.json'), 'Space');
      await expect(boxOf(page, 'one.json')).not.toBeChecked();
      await expect(rows(page)).toHaveCount(13);
      await press('Space');
      await expect(boxOf(page, 'one.json')).toBeChecked();
      await expect(titleOf(page)).toHaveText(inView.allTitle(4));
    },
  ],
  [
    '23',
    'View one file, and all again',
    'Tab, Enter; Ctrl A',
    async ({ page, use, press }) => {
      await use(listedFile(page, 'c.jsonl').locator('.open'));
      await expect(titleOf(page)).toHaveText('c.jsonl');
      await press('Enter');
      await expect(titleOf(page)).toHaveText('c.jsonl');
      await press('ControlOrMeta+a');
      await expect(titleOf(page)).toHaveText(inView.allTitle(4));
    },
  ],
  [
    '23',
    'Go from the records of one file to those of the next, and hear which file it is',
    'Tab, ↓',
    async ({ page, tab, press }) => {
      await tab(page.locator('#viewport'));
      const said = page.locator('#viewport .said');
      await press('Home');
      await expect(said).toHaveText(/^a\.jsonl, Record 1/);
      await press('ArrowDown', 2);
      await expect(said).toHaveText(/^Record 3/);
      await press('ArrowDown');
      await expect(said).toHaveText(/^b\.jsonl, Record 1/);
      await expect(current(page)).toContainText('"of":"b"');
      await press('ArrowDown', 10);
      await expect(said).toHaveText(/^one\.json, /);
      await expect(current(page)).toContainText('"whole": true');
    },
  ],
  [
    '23',
    'Look in all files',
    'Tab, Enter',
    async (hands) => {
      const { page, use, press } = hands;
      await use(listedFile(page, 'a.jsonl').locator('.open'));
      await applyKeys(hands, 'rare', 'rare');
      const others = button(page, viewBar.lookInAll(1));
      await use(others);
      await expect(titleOf(page)).toHaveText(inView.allTitle(4));
      await expect(rows(page)).toHaveCount(1);
      await press('Tab');
    },
  ],
];

test('everything has a key: the files in view', async ({ page, run }, testInfo) => {
  test.setTimeout(120_000);
  await watchPointer(page);
  await openPage(page, await run({ files: severalFiles(testInfo) }));
  await doAll(page, testInfo, FILES_IN_VIEW);
});

/** Sections 15 and 17: sessions, files that are not there, and the storage. */
const SESSIONS: Action[] = [
  [
    '15',
    'Continue with a session',
    'Tab, Enter',
    async ({ page, use }) => {
      await use(page.locator('#go-on').getByRole('button', { name: /^s1/ }));
      await expect(sessionButton(page)).toContainText('s1');
      await expect(record(page, '1')).toContainText('"s1"');
    },
  ],
  [
    '15',
    'Rename, duplicate and leave a session',
    'Tab, Enter; menu ↓',
    async ({ page, use, choose, press, type }) => {
      await use(sessionButton(page));
      await choose(sessions.renameAsk);
      await press('ControlOrMeta+a');
      await type('one');
      await press('Enter');
      await expect(sessionButton(page)).toContainText('one');
      await expect(dialog(page, sessions.renameTitle)).toHaveCount(0);
      await use(sessionButton(page));
      await choose(sessions.duplicateAsk);
      await expect(dialog(page, sessions.duplicateTitle).getByRole('textbox')).toHaveValue('one copy');
      await press('Enter');
      await expect(dialog(page, sessions.duplicateTitle)).toHaveCount(0);
      await use(sessionButton(page));
      await choose(sessions.leave);
      await expect(toast(page, sessions.leftSaved('one'))).toBeVisible();
      await expect(button(page, layout.openFilesButton)).toBeVisible();
    },
  ],
  [
    '15',
    'Make a session, and save as one',
    'Tab, Enter; menu ↓',
    async ({ page, info, use, choose, press, type }) => {
      await use(sessionButton(page));
      await choose(sessions.newSession);
      await type('new');
      await press('Enter');
      await expect(sessionButton(page)).toContainText('new');
      await expect(page.locator('#empty .big')).toHaveText(topBar.noFiles('new'));
      await use(sessionButton(page));
      await choose(sessions.leave);
      await expect(sessionButton(page)).toContainText(sessions.noSession);
      await press('ControlOrMeta+o');
      const box = dialog(page, sidebar.openTitle);
      await expect(listed(box).first()).toBeVisible();
      await press('ControlOrMeta+a');
      await type(info.outputPath('files', 's2.jsonl'));
      await expect(box.getByRole('button', { name: sidebar.openFile, exact: true })).toBeEnabled();
      await press('Enter');
      await expect(record(page, '1')).toContainText('"s2"');
      await use(sessionButton(page));
      await choose(sessions.saveAsSession);
      await type('saved');
      await press('Enter');
      await expect(sessionButton(page)).toContainText('saved');
    },
  ],
  [
    '15, 18',
    'Find a session, and open it',
    'Shift S, type, ↓, Enter',
    async ({ page, tab, press, type }) => {
      await tab(page.locator('#viewport'));
      await press('Shift+S');
      const list = dialog(page, 'Sessions');
      await expect(list.getByRole('option').first()).toBeFocused();
      await tab(list.getByRole('searchbox', { name: sessions.find }), 'Shift+Tab');
      await type('s3');
      await expect(list.getByRole('option')).toHaveCount(1);
      await press('ArrowDown');
      await expect(list.getByRole('option')).toBeFocused();
      await press('Enter');
      await expect(sessionButton(page)).toContainText('s3');
      await expect(record(page, '1')).toContainText('"s3"');
    },
  ],
  [
    '15',
    'Delete a session',
    'Shift S, ↓, →, Enter; menu ↓',
    async ({ page, tab, press, choose, use }) => {
      await tab(page.locator('#viewport'));
      await press('Shift+S');
      const list = dialog(page, 'Sessions');
      const all = list.getByRole('option');
      await expect(all.first()).toBeFocused();
      const before = await all.count();
      await press('ArrowDown');
      await press('ArrowRight');
      await press('Enter');
      await choose(storage.deleteSession);
      const question = page.getByRole('dialog', { name: /^Delete .*\?$/ });
      await use(question.getByRole('button', { name: common.doDelete, exact: true }));
      await expect(all).toHaveCount(before - 1);
      await press('Escape');
      await expect(list).toHaveCount(0);
    },
  ],
  [
    '17',
    'See the storage, and open or delete a session there',
    'Tab, Enter; menu ↓',
    async ({ page, use, choose, press }) => {
      await use(sessionButton(page));
      await choose(sessions.storage);
      const box = dialog(page, storage.title);
      const others = box.locator('.stored').getByRole('button', { name: common.more });
      await expect(others.first()).toBeVisible();
      const before = await others.count();
      await use(others.first());
      await choose(storage.deleteSession);
      await use(
        page
          .getByRole('dialog', { name: /^Delete .*\?$/ })
          .getByRole('button', { name: common.doDelete, exact: true }),
      );
      await expect(others).toHaveCount(before - 1);
      // Something to clear is there after the copy of a session was left out of it.
      const clear = box.locator('.outside button').and(page.locator(':enabled'));
      if (await clear.count()) await use(clear.first());
      await press('Escape');
      await expect(box).toHaveCount(0);
    },
  ],
  [
    '15',
    'Mend a file that is not there',
    'Tab, Enter; menu ↓',
    async ({ page, info, press, choose, use, type, tab }) => {
      const gone = page.locator('#files .missing-open');
      await tab(page.locator('#viewport'));
      await press('Shift+S');
      const list = dialog(page, 'Sessions');
      await expect(list.getByRole('option').first()).toBeFocused();
      await tab(list.getByRole('searchbox', { name: sessions.find }), 'Shift+Tab');
      await type('gone');
      await press('ArrowDown');
      await press('Enter');
      await expect(gone).toHaveCount(3);
      const [first, second, third] = ['gone1.jsonl', 'gone2.jsonl', 'gone3.jsonl'] as const;
      // Back at its place.
      fileOf(info, first, '{"of":"gone1"}\n');
      await use(gone.filter({ hasText: first }));
      await choose(common.tryAgain);
      await expect(gone).toHaveCount(2);
      await use(gone.filter({ hasText: second }));
      await choose(sidebar.findIt);
      await expect(listed(page.getByRole('dialog')).first()).toBeVisible();
      await press('ControlOrMeta+a');
      await type(info.outputPath('files', 's4.jsonl'));
      const open = page.getByRole('dialog').getByRole('button', { name: sidebar.openFile, exact: true });
      await expect(open).toBeEnabled();
      await press('Enter');
      await expect(gone).toHaveCount(1);
      await use(gone.filter({ hasText: third }));
      await choose(sidebar.takeOutOfSession);
      await expect(gone).toHaveCount(0);
    },
  ],
];

test('everything has a key: sessions and storage', async ({ page, run }, testInfo) => {
  test.setTimeout(180_000);
  await watchPointer(page);
  const make = async (name: string, files: string[]) => {
    const paths = files.map((file) => fileOf(testInfo, `${file}.jsonl`, `{"of":"${file}"}\n`));
    await (await run({ args: ['--session', name], files: paths })).stop();
    return paths;
  };
  for (const path of await make('gone', ['gone1', 'gone2', 'gone3'])) rmSync(path);
  // The last five are offered to go on with, and a search is there from eight on.
  for (const n of [7, 6, 5, 4, 3, 2, 1]) await make(`s${n}`, [`s${n}`]);
  await page.goto((await run({ cwd: testInfo.outputPath('files') })).url);
  await expect(page.locator('#go-on button')).toHaveCount(6);
  await doAll(page, testInfo, SESSIONS);
});

/** Section 16: the indexes, and what the status bar offers. */
const INDEXES: Action[] = [
  [
    '16, 18',
    'Index a field',
    'I, type, Enter; Esc',
    async ({ page, tab, press, type }) => {
      await tab(page.locator('#viewport'));
      await press('i');
      await expect(page.getByRole('combobox', { name: indexPanel.fieldToIndex })).toBeFocused();
      await type('level');
      await press('Enter');
      await expect(drawer(page).locator('.idx-state').last()).toHaveText(/^ready · /);
      await press('Escape');
      await expect(drawer(page)).toBeHidden();
    },
  ],
  [
    '16',
    'Index the field of a card',
    'Tab, →, End, Enter',
    async ({ page, tab, press }) => {
      const field = page.locator('#fields .field').filter({ hasText: 'status' });
      await tab(field, 'Shift+Tab');
      const card = page.locator('.field-card');
      await expect(card.locator('button.card-index')).toHaveText(indexPanel.indexThisField);
      await press('ArrowRight');
      await press('End');
      await expect(card.locator('button.card-index')).toBeFocused();
      await press('Enter');
      // It opens the panel, which has the focus then.
      await expect(card).toHaveCount(0);
      const states = drawer(page)
        .locator('.idx-state')
        .filter({ hasText: /^ready · / });
      await expect(drawer(page).locator('.idx-row')).toHaveCount(2);
      await expect(states).toHaveCount(3); // with that of the records
      await press('Escape');
      await expect(drawer(page)).toBeHidden();
    },
  ],
  [
    '16',
    'Open the indexes from the menu of the file, and delete one',
    'Tab, Enter; menu ↓',
    async ({ page, tab, press, choose }) => {
      await tab(page.locator('#files .file').getByRole('button', { name: common.more }), 'Shift+Tab');
      await press('Enter');
      await choose(sidebar.indexes);
      await expect(drawer(page)).toBeVisible();
      const fields = drawer(page).locator('.idx-row .idx-path');
      await expect(fields).toHaveCount(2);
      await tab(drawer(page).getByRole('button', { name: indexPanel.moreFor('status') }));
      await press('Enter');
      await choose(common.doDelete);
      await expect(fields).toHaveCount(1);
    },
  ],
  [
    '16, 17',
    'Rebuild all, and see the storage',
    'Tab, Enter',
    async ({ page, use, press }) => {
      await use(drawer(page).getByRole('button', { name: indexPanel.rebuildAll }));
      const question = page.getByRole('dialog', { name: /^Rebuild the indexes of/ });
      await use(question.getByRole('button', { name: indexPanel.rebuild, exact: true }));
      await expect(question).toHaveCount(0);
      await expect(drawer(page).locator('.idx-row .idx-state')).toHaveText(/^ready · /);
      await use(drawer(page).getByRole('button', { name: sessions.storage }));
      await expect(dialog(page, storage.title)).toBeVisible();
      await press('Escape');
      await expect(dialog(page, storage.title)).toHaveCount(0);
      await use(drawer(page).getByRole('button', { name: common.close }));
      await expect(drawer(page)).toBeHidden();
    },
  ],
  [
    '5, 9',
    'Stop a count',
    'Tab, Enter',
    async (hands) => {
      const { page, tab, press } = hands;
      // The first record matches at once, and all others take long.
      const slow = slowCondition(20);
      await applyKeys(hands, `$line == 1 or ${slow}`, slow.slice(slow.indexOf('/[')));
      await expect(count(page)).toHaveText(/^Counting… \d+%/);
      await tab(page.locator('#st-cancel'));
      await press('Enter');
      await expect(count(page)).toHaveText(/^Counting stopped at/);
    },
  ],
];

test('everything has a key: indexes', async ({ page, run }, testInfo) => {
  test.setTimeout(180_000);
  await watchPointer(page);
  // Rebuilding asks nothing of a file that others use, so this one is its own.
  const path = testInfo.outputPath('large.jsonl');
  copyFileSync(large(), path);
  try {
    await openPage(page, await run({ args: IN_SESSION, files: [path] }));
    await expect(page.locator('#files .file .info')).toHaveText(/^[\d,]+ records/);
    await profiled(page);
    await doAll(page, testInfo, INDEXES);
  } finally {
    rmSync(path, { force: true });
  }
});

/** Section 19: an export with a query. */
const EXPORTS: Action[] = [
  [
    '19',
    'Export with a query',
    'Tab, Enter; type; Ctrl Enter',
    async (hands) => {
      const { page, info, use, tab, press, type } = hands;
      await pick(hands, /^Export/);
      const box = dialog(page, exportTexts.title);
      const field = box.getByRole('textbox', { name: filterBar.queryLabel });
      await use(box.getByRole('button', { name: queries.startFromFields }));
      await expect(field).toHaveValue(/^\$\.map/);
      await expect(field).toBeFocused();
      await press('ControlOrMeta+a');
      await type('$.map(r => r.level)');
      await tab(box.getByRole('combobox', { name: exportTexts.formatLabel }));
      await type('JSON array');
      await expect(box.getByRole('combobox', { name: exportTexts.formatLabel })).toHaveValue('json');
      await tab(box.getByRole('combobox', { name: exportTexts.missing }));
      await type(exportTexts.writeNull);
      await tab(box.getByRole('region', { name: exportTexts.preview }));
      await tab(box.getByRole('textbox', { name: exportTexts.writeTo }));
      await press('ControlOrMeta+a');
      const path = info.outputPath('levels.json');
      await type(path);
      await press('ControlOrMeta+Enter');
      await expect(toast(page, path)).toBeVisible();
      await expect(box).toHaveCount(0);
      expect(JSON.parse(readFileSync(path, 'utf8'))).toContain('error');
    },
  ],
  [
    '19',
    'Use a query again, and leave the dialog',
    'Tab, Enter; Cancel',
    async (hands) => {
      const { page, use, press } = hands;
      await pick(hands, /^Export/);
      const box = dialog(page, exportTexts.title);
      await use(box.getByRole('button', { name: exportTexts.recentQueries }));
      const recent = box.getByRole('dialog', { name: exportTexts.recentQueries });
      await expect(recent.locator('button.item').first()).toBeFocused();
      await press('Enter');
      await expect(box.getByRole('textbox', { name: filterBar.queryLabel })).toHaveValue(
        '$.map(r => r.level)',
      );
      await use(box.getByRole('button', { name: common.cancel, exact: true }));
      await expect(box).toHaveCount(0);
    },
  ],
  [
    '19',
    'Download',
    'Tab, Enter',
    async (hands) => {
      const { page, use } = hands;
      await pick(hands, /^Export/);
      const box = dialog(page, exportTexts.title);
      const download = page.waitForEvent('download');
      await use(box.getByRole('button', { name: common.download, exact: true }));
      await (await download).delete();
      await expect(box).toHaveCount(0);
    },
  ],
];

test('everything has a key: exports', async ({ page, run }, testInfo) => {
  test.setTimeout(180_000);
  await watchPointer(page);
  await page.addInitScript(() => {
    const copies: string[] = [];
    Object.assign(window, { copies });
    navigator.clipboard.writeText = async (text) => {
      copies.push(text);
    };
    navigator.clipboard.write = async (items) => {
      for (const one of items) copies.push(await (await one.getType('text/plain')).text());
    };
  });
  await openPage(page, await run({ files: [events()] }));
  await profiled(page);
  await doAll(page, testInfo, EXPORTS);
});

/** The entry of the menu of the current line, by the key that opens it. */
async function ofLine({ page, tab, press, choose }: Hands, name: string): Promise<void> {
  await tab(page.locator('#viewport'));
  await press('Shift+F10');
  await choose(new RegExp(`^${name}$`));
}
const inRecords = (page: Page) => expect(page.locator('#viewport')).toBeFocused();
const ofBar = (page: Page, name: string): Locator => bar(page).getByRole('button', { name });
/** The records are those of the new file: the rows of before have bars. A key is for them only then. */
const savedRows = (page: Page) => expect(rows(page).locator('.bar')).toHaveCount(0);
/** `Ctrl S`, and the file is written. */
async function saveByKey({ page, press }: Hands): Promise<void> {
  await press('ControlOrMeta+s');
  await expect(page.locator('.toast').getByText(pending.saved, { exact: true })).toBeVisible();
  await pendingIs(page, 0);
  await savedRows(page);
}

/** Sections 7 and 21: editing. */
const EDITING: Action[] = [
  [
    '21',
    'Insert a record into an empty file',
    'Tab, Enter, type, Ctrl Enter',
    async ({ page, use, type, press }) => {
      await use(button(page, editing.insertRecord));
      await expect(area(page)).toBeFocused();
      await type('"first": 1');
      await press('ControlOrMeta+Enter');
      await expect(record(page, editing.newNumber)).toContainText('{"first":1}');
      await inRecords(page);
    },
  ],
  [
    '7',
    'Edit a value, and leave one as it was',
    '., Enter, type, Enter; Esc; menu ↓',
    async ({ page, tab, use, type, press, choose }) => {
      await use(page.locator('#files .open').filter({ hasText: 'edits.jsonl' }));
      await expect(record(page, '1')).toBeVisible();
      await tab(page.locator('#viewport'));
      await press('ArrowDown');
      await press('.');
      await press('Enter');
      await expect(field(page)).toHaveValue('1');
      await type('100');
      await press('Enter');
      await expect(record(page, '1')).toContainText('"n":100');
      await inRecords(page);
      await pendingIs(page, 1);
      // By the menu of the line.
      await tab(page.locator('#viewport'));
      await press('Shift+F10');
      await choose(new RegExp(`^${editing.edit} ?Enter$`));
      await expect(field(page)).toBeFocused();
      await type('7');
      await press('Escape');
      await inRecords(page);
      await expect(record(page, '1')).toContainText('"n":100');
    },
  ],
  [
    '7',
    'Edit a record as JSON, and leave one as it was',
    'Enter, type, Ctrl Enter; Tab, Enter; menu ↓',
    async (hands) => {
      const { page, press, type, use } = hands;
      await press('ArrowDown');
      await press('Enter');
      await expect(area(page)).toBeFocused();
      await press('ControlOrMeta+a');
      await type('{"n": 2, "whole": true}');
      await press('ControlOrMeta+Enter');
      await expect(record(page, '2')).toContainText('"whole":true');
      await inRecords(page);
      for (const name of [common.cancel, recordEditor.apply]) {
        // On the whole record `Edit` opens the editor, and has no second entry. With a value picked it has.
        if (name === recordEditor.apply) await press('.');
        await ofLine(hands, name === recordEditor.apply ? editing.editRecord : `${editing.edit} ?Enter`);
        await expect(area(page)).toBeFocused();
        await press('ControlOrMeta+a');
        await type('{"n": 22}');
        await use(page.locator('.record-editor').getByRole('button', { name }));
        await expect(area(page)).toHaveCount(0);
        await expect(record(page, '2')).toContainText(name === common.cancel ? '"whole":true' : '{"n":22}');
        await inRecords(page);
      }
    },
  ],
  [
    '7, 21',
    'Insert below and above, and duplicate',
    'menu ↓, Enter, type, Ctrl Enter',
    async (hands) => {
      const { page, press, type } = hands;
      const fresh = rows(page).filter({ has: page.locator('.bar.inserted') });
      await ofLine(hands, editing.insertBelow);
      await type('"below": 1');
      await press('ControlOrMeta+Enter');
      await expect(fresh).toHaveCount(1);
      await expect(current(page)).toContainText('"below":1');
      await ofLine(hands, editing.duplicateRecord);
      await expect(fresh).toHaveCount(2);
      await press('Home');
      await expect(current(page)).toContainText('"n":100');
      await ofLine(hands, editing.insertAbove);
      await type('"above": 1');
      await press('ControlOrMeta+Enter');
      await expect(fresh).toHaveCount(3);
      await expect(current(page)).toContainText('"above":1');
    },
  ],
  [
    '7',
    'Delete a record, and restore it',
    'menu ↓; Tab, Enter',
    async (hands) => {
      const { page, press, tab } = hands;
      await press('ArrowDown');
      await expect(current(page)).toContainText('"n":100');
      for (const isByButton of [false, true]) {
        await ofLine(hands, editing.deleteRecord);
        await expect(current(page)).toHaveClass(/deleted/);
        if (isByButton) {
          await tab(button(page, editing.restore));
          await press('Enter');
        } else await ofLine(hands, editing.restoreRecord);
        await expect(current(page)).not.toHaveClass(/deleted/);
        await inRecords(page);
      }
    },
  ],
  [
    '21',
    'Rename a key, and leave one as it was',
    'menu ↓, type, Enter; Tab, Enter; Esc',
    async (hands) => {
      const { page, press, type, use } = hands;
      const name = page.getByRole('textbox', { name: recordEditor.newKey });
      await press('ArrowRight');
      await press('ArrowDown');
      await expect(current(page)).toContainText('"n": 100');
      await ofLine(hands, editing.renameKey);
      await type('x');
      await press('Escape');
      await expect(name).toHaveCount(0);
      await ofLine(hands, editing.renameKey);
      await type('x');
      await use(page.locator('.rename-key').getByRole('button', { name: common.cancel }));
      await expect(name).toHaveCount(0);
      await expect(current(page)).toContainText('"n": 100');
      await ofLine(hands, editing.renameKey);
      await type('number');
      await press('Enter');
      await expect(current(page)).toContainText('"number": 100');
      await inRecords(page);
    },
  ],
  [
    '7',
    'Undo and redo',
    'Ctrl Z, Ctrl Shift Z, Ctrl Y; Tab, Enter',
    async ({ page, press, use }) => {
      await press('ControlOrMeta+z');
      await expect(rows(page).filter({ hasText: '"n": 100' })).toHaveCount(1);
      await press('ControlOrMeta+Shift+z');
      await expect(rows(page).filter({ hasText: '"number": 100' })).toHaveCount(1);
      await press('ControlOrMeta+z');
      await expect(rows(page).filter({ hasText: '"number": 100' })).toHaveCount(0);
      await press('ControlOrMeta+y');
      await expect(rows(page).filter({ hasText: '"number": 100' })).toHaveCount(1);
      await use(ofBar(page, pending.undo));
      await expect(rows(page).filter({ hasText: '"number": 100' })).toHaveCount(0);
      await use(ofBar(page, pending.redo));
      await expect(rows(page).filter({ hasText: '"number": 100' })).toHaveCount(1);
    },
  ],
  [
    '7',
    'See the changes, go to a record, and revert one',
    'Tab, Enter; Esc',
    async ({ page, press, use, tab }) => {
      await use(ofBar(page, pending.changes));
      await expect(drawer(page).getByRole('button', { name: common.close })).toBeFocused();
      const all = drawer(page).locator('.change');
      await expect(page.locator('#pending-text')).toHaveText(pending.barCount(7));
      await expect(all).toHaveCount(7);
      const second = all.filter({ hasText: records.numbered(2) }).first();
      await use(second.locator('button.change-title'));
      await expect(current(page)).toContainText('{"n":22}');
      await use(second.getByRole('button', { name: pending.revertChange }));
      await expect(all).toHaveCount(6);
      await expect(record(page, '2')).toContainText('"whole":true');
      await use(drawer(page).getByRole('button', { name: common.close }));
      await expect(drawer(page)).toBeHidden();
      await use(ofBar(page, pending.changes));
      await expect(drawer(page)).toBeVisible();
      await press('Escape');
      await expect(drawer(page)).toBeHidden();
      await tab(page.locator('#viewport'));
    },
  ],
  [
    '7',
    'Discard all, and take that back',
    'Tab, Enter; Ctrl Z',
    async ({ page, press, use }) => {
      const question = dialog(page, pending.discardTitle);
      const text = (await page.locator('#pending-text').textContent()) ?? '';
      await use(ofBar(page, pending.discardAll));
      await use(question.getByRole('button', { name: common.cancel }));
      await expect(page.locator('#pending-text')).toHaveText(text);
      await use(ofBar(page, pending.discardAll));
      await use(question.getByRole('button', { name: pending.discardAll }));
      await pendingIs(page, 0);
      await inRecords(page);
      await press('ControlOrMeta+z');
      await expect(page.locator('#pending-text')).toHaveText(text);
    },
  ],
  [
    '7, 21',
    'Save, and stop a save',
    'Ctrl S; Tab, Enter',
    async (hands) => {
      const { page, info, use, press, type } = hands;
      if (process.platform === 'linux') {
        const held = await hold(info.outputPath('files', 'edits.jsonl'));
        await use(ofBar(page, common.save));
        await expect(ofBar(page, common.stop)).toBeFocused();
        await press('Enter');
        await held.release();
        await expect(ofBar(page, pending.discardAll)).toBeEnabled();
      }
      await saveByKey(hands);
      await inRecords(page);
      const text = readFileSync(info.outputPath('files', 'edits.jsonl'), 'utf8');
      expect(text).toMatch(/^{"above": ?1}\n{"number":100,/);
      // By the button.
      await press('Home');
      await press('Enter');
      await expect(area(page)).toBeFocused();
      await press('ControlOrMeta+a');
      await type('{"above": 2}');
      await press('ControlOrMeta+Enter');
      await pendingIs(page, 1);
      await use(ofBar(page, common.save));
      await pendingIs(page, 0);
      await savedRows(page);
      await inRecords(page);
    },
  ],
  [
    '21',
    'Keep the changes of a file that another program has changed, and read it again',
    'Tab, Enter',
    async (hands) => {
      const { page, info, use, press, type } = hands;
      await press('Enter');
      await expect(area(page)).toBeFocused();
      await press('ControlOrMeta+a');
      await type('{"above": 3}');
      await press('ControlOrMeta+Enter');
      await pendingIs(page, 1);
      const path = fileOf(info, 'edits.jsonl', '{"theirs":1}\n');
      const disk = page.locator('.banner.disk');
      await expect(disk).toBeVisible();
      const download = page.waitForEvent('download');
      await use(disk.getByRole('button', { name: pending.exportChanges }));
      await (await download).delete();
      await use(disk.getByRole('button', { name: banners.reload }));
      const question = dialog(page, pending.readAgain('edits.jsonl'));
      await use(question.getByRole('button', { name: pending.discardAndReload }));
      await expect(record(page, '1')).toContainText('"theirs"');
      await pendingIs(page, 0);
      rmSync(path);
      await expect(disk).toContainText(banners.deleted('edits.jsonl'));
    },
  ],
  [
    '21',
    'Save as, over another file',
    'Tab, Enter, type, Enter',
    async ({ page, info, use, press, type }) => {
      const taken = fileOf(info, 'taken.jsonl', '{}\n');
      await use(page.locator('.banner.disk').getByRole('button', { name: pending.saveAs }));
      const box = dialog(page, pending.saveAsTitle);
      await expect(box.getByRole('textbox', { name: pending.path })).toBeFocused();
      await press('ControlOrMeta+a');
      await type(taken);
      await use(box.getByRole('button', { name: common.save, exact: true }));
      await expect(box.getByRole('button', { name: pending.replace, exact: true })).toBeFocused();
      await press('Enter');
      await expect(box).toHaveCount(0);
      expect(readFileSync(taken, 'utf8')).toBe('{"theirs":1}\n');
      await expect(page.locator('#file-name')).toHaveText('taken.jsonl');
    },
  ],
  [
    '21',
    'Close a file with changes',
    'Tab, Enter',
    async ({ page, use, tab, press, type }) => {
      await tab(page.locator('#viewport'));
      await press('Home');
      await press('.');
      await press('Enter');
      await expect(field(page)).toBeFocused();
      await type('2');
      await press('Enter');
      await pendingIs(page, 1);
      const files = page.locator('#files .file');
      const before = await files.count();
      const question = page.getByRole('dialog', { name: /^Close .*\?$/ });
      const close = page.getByRole('button', { name: sidebar.closeNamed('taken.jsonl') });
      await use(close);
      await use(question.getByRole('button', { name: common.cancel }));
      await expect(question).toHaveCount(0);
      await use(close);
      await use(question.getByRole('button', { name: pending.closeWithoutSaving }));
      await expect(files).toHaveCount(before - 1);
    },
  ],
];

test('everything has a key: editing', async ({ page, run }, testInfo) => {
  test.setTimeout(180_000);
  await watchPointer(page);
  const files = [fileOf(testInfo, 'edits.jsonl', editable(12)), fileOf(testInfo, 'empty.jsonl', '')];
  const program = await run({ files });
  await page.goto(program.url);
  await page.locator('#files .open').filter({ hasText: 'empty.jsonl' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('#file-name')).toHaveText('empty.jsonl');
  await doAll(page, testInfo, EDITING);
});

/** What the records say to a screen reader, and what the steps do. */
const saidOf = (page: Page) => ({
  line: page.locator('#viewport > .said'),
  step: page.locator('#pending + .said'),
});

test('edits a value by keyboard alone', async ({ page, run }, testInfo) => {
  await watchPointer(page);
  const path = fileOf(testInfo, 'one.jsonl', '{"n":1,"level":"error"}\n{"n":2}\n');
  await openPage(page, await run({ files: [path] }));
  const { press, tab, type } = handsOf(page, testInfo);
  const { line, step } = saidOf(page);
  await tab(page.locator('#viewport'));
  await press('ArrowDown');
  await press('ArrowRight');
  await press('ArrowDown', 2);
  await expect(line).toHaveText('level: "error"');
  await press('Enter');
  await expect(field(page)).toBeFocused();
  await type('"warn"');
  await press('Enter');
  await expect(current(page)).toContainText('"level": "warn"');
  await inRecords(page);
  await expect(line).toHaveText('level: "warn", changed');
  await press('ControlOrMeta+z');
  await expect(current(page)).toContainText('"level": "error"');
  await inRecords(page);
  // The bar has gone with the last change, and its number with it.
  await pendingIs(page, 0);
  await expect(step).toHaveText('Undo is done, nothing is pending');
  await expect(line).toHaveText('level: "error"');
  await press('ControlOrMeta+y');
  await expect(step).toHaveText('Redo is done');
  await expect(line).toHaveText('level: "warn", changed');
  await press('ControlOrMeta+s');
  await expect(page.locator('.toast').getByText(pending.saved, { exact: true })).toBeVisible();
  await inRecords(page);
  expect(readFileSync(path, 'utf8')).toBe('{"n":1,"level":"warn"}\n{"n":2}\n');
  // The next key is one of the records, as soon as those of the new file are there.
  await savedRows(page);
  await press('ArrowUp');
  await expect(line).toHaveText('n: 1');
  expect(await page.evaluate(() => (window as unknown as { pointed: number }).pointed)).toBe(0);
});

test('a mistake in an edit is said', async ({ page, run }, testInfo) => {
  const path = fileOf(testInfo, 'one.jsonl', '{"n":1}\n{"n":2}\n');
  await openPage(page, await run({ files: [path] }));
  const { press, tab, type } = handsOf(page, testInfo);
  const alert = page.getByRole('alert').filter({ hasText: editing.noValue });
  await tab(page.locator('#viewport'));
  await press('ArrowDown');
  await press('.');
  await press('Enter');
  await expect(field(page)).toBeFocused();
  // Nothing is wrong before somebody has said that it is done.
  await type('warn');
  await expect(field(page)).not.toHaveAttribute('aria-invalid');
  await expect(alert).toHaveCount(0);
  for (const key of ['Enter', 'ControlOrMeta+s']) {
    await press(key);
    await expect(alert).toBeVisible();
    await expect(field(page)).toBeFocused();
    await expect(field(page)).toHaveAttribute('aria-invalid', 'true');
    await expect(field(page)).toHaveAccessibleDescription(editing.noValue);
    await expect(field(page)).toHaveValue('warn');
    await press('ControlOrMeta+a');
    await type('"warn"');
    await expect(alert).toHaveCount(0);
    await expect(field(page)).not.toHaveAttribute('aria-invalid');
    await press('ControlOrMeta+a');
    await type('warn');
  }
  await pendingIs(page, 0);
  expect(readFileSync(path, 'utf8')).toBe('{"n":1}\n{"n":2}\n');
  await press('Escape');
  await inRecords(page);
  await expect(record(page, '1')).toContainText('{"n":1}');
});

test('makes a bulk change by keyboard alone', async ({ page, run }, testInfo) => {
  test.setTimeout(120_000);
  await watchPointer(page);
  const path = fileOf(testInfo, 'bulk.jsonl', editable(12));
  await openPage(page, await run({ files: [path] }));
  const hands = handsOf(page, testInfo);
  const { press, tab, type, use } = hands;
  await applyKeys(hands, IS_ERROR, '"error"');
  await matches(page);
  for (const [made, [entry, title, fields, shown]] of (
    [
      [bulkEdit.setField, bulkEdit.setTitle, ['level', '"fatal"'], '"fatal"'],
      [bulkEdit.renameField, bulkEdit.renameTitle, ['n', 'number'], 'number: 1'],
      [bulkEdit.removeField, bulkEdit.removeTitle, ['user'], 'user: '],
      [bulkEdit.deleteMatches, bulkEdit.deleteTitle, [], '"error"'],
    ] as const
  ).entries()) {
    await tab(more(page));
    await press('Enter');
    await hands.choose(/^Bulk edit/);
    await hands.choose(entry);
    const box = dialog(page, title);
    for (const [at, text] of fields.entries()) {
      const input = box.locator('input').nth(at);
      if (at === 0) await expect(input).toBeFocused();
      else await tab(input);
      await type(text);
    }
    if (fields.length === 0) await expect(box.getByRole('button', { name: common.cancel })).toBeFocused();
    await expect(box.locator('.bulk-samples')).toContainText(shown);
    const amount = box.getByRole('status').filter({ hasText: bulkEdit.affected(6) });
    await expect(amount).toHaveAttribute('aria-busy', 'false');
    const add = box.getByRole('button', { name: bulkEdit.add });
    await expect(add).toBeEnabled();
    await tab(add);
    await press('Enter');
    await expect(box).toHaveCount(0);
    await pendingIs(page, 1);
    await inRecords(page);
    // Look at it, and take it back: the filter finds the same records for the next one.
    await use(ofBar(page, pending.changes));
    const change = drawer(page).locator('.change');
    await expect(change).toHaveCount(1);
    await expect(change).toContainText(IS_ERROR);
    await use(change.getByRole('button', { name: pending.revertChange }));
    await pendingIs(page, 0);
    await expect(drawer(page).getByRole('button', { name: common.close })).toBeFocused();
    await press('Escape');
    await expect(drawer(page)).toBeHidden();
    await expect(count(page), `after change ${made + 1}`).toHaveText(/^6 match/);
  }
  expect(await page.evaluate(() => (window as unknown as { pointed: number }).pointed)).toBe(0);
  expect(readFileSync(path, 'utf8')).toBe(editable(12));
});

// ----------------------------------------------------------------------- focus

interface Stop {
  /** The element, for a message. */
  what: string;
  /** Which stop it is in the order of the page. */
  at: number;
  /** Whether an outline is drawn around it, or around the box that stands for it. */
  isOutlined: boolean;
}

/** What has the focus, and whether that can be seen. `null`: nothing on the page. */
const stopOf = (page: Page): Promise<Stop | null> =>
  page.evaluate(() => {
    const element = document.activeElement;
    if (!element || element === document.body || element === document.documentElement) return null;
    const isDrawn = (one: Element) => {
      const { outlineStyle, outlineWidth, outlineColor } = getComputedStyle(one);
      const [, , , alpha = '1'] = outlineColor.match(/[\d.]+/g) ?? [];
      return outlineStyle !== 'none' && Number.parseFloat(outlineWidth) >= 1 && Number(alpha) > 0.5;
    };
    // The box of a field stands for it.
    const box = element.matches('input, textarea')
      ? element.closest('.search-field, .query-lines, .code-lines, .editor-box')
      : null;
    const name = element.getAttribute('aria-label') ?? element.textContent?.trim().slice(0, 40) ?? '';
    return {
      what: `${element.tagName.toLowerCase()}${element.id && `#${element.id}`} "${name}"`,
      at: [...document.querySelectorAll('*')].indexOf(element),
      isOutlined: isDrawn(element) || (box !== null && isDrawn(box)),
    };
  });

/** Goes on from the focused element until the focus comes back to it. Gives the stops in their order. */
const walker =
  (page: Page) =>
  async (atLeast: number, key = 'Tab'): Promise<string[]> => {
    const seen: Stop[] = [];
    for (let step = 0; step < STOPS_MAX; step++) {
      await page.keyboard.press(key);
      const stop = await stopOf(page);
      // Between the last stop and the first one the focus is on the browser itself.
      if (!stop) continue;
      if (seen.some(({ at }) => at === stop.at)) break;
      seen.push(stop);
    }
    expect(seen.length, 'stops').toBeGreaterThan(atLeast);
    expect(seen.length, 'stops').toBeLessThan(STOPS_MAX);
    expect(seen.filter(({ isOutlined }) => !isOutlined).map(({ what }) => what)).toEqual([]);
    return seen.map(({ what }) => what);
  };

for (const theme of ['dark', 'light'] as const) {
  test(`the focus can be seen, ${theme}`, async ({ page, run }) => {
    await page.emulateMedia({ colorScheme: theme });
    await openPage(
      page,
      await run({ args: IN_SESSION, files: [orders(), events()], cwd: dirname(events()) }),
    );
    await page.locator('#files .file .open').filter({ hasText: 'events.jsonl' }).click();
    await profiled(page);
    await applyFilter(page, 'latency_ms > 1');
    await matches(page);
    await page.locator('#viewport').focus();
    await page.keyboard.press('ArrowDown');

    const walk = walker(page);
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await page.locator('#toggle-side').focus();
    const stops = await walk(40);
    // One of each region, in the order in which they stand on the page.
    const regions = [
      '#session-button',
      '#field-search',
      '#search',
      '#filter-button',
      '#view-menu',
      '#filter-applied',
      '#viewport',
      records.copyValue,
      '#st-position',
    ];
    const places = regions.map((part) => stops.findIndex((stop) => stop.includes(part)));
    expect(places).not.toContain(-1);
    expect(places, stops.join('\n')).toEqual(places.toSorted((a, b) => a - b));
    // In a menu, by its own keys; beside a popover and the drawer, which do not hold the focus.
    await sessionButton(page).focus();
    await page.keyboard.press('Enter');
    await expect(item(page, sessions.renameAsk)).toBeFocused();
    expect((await walk(4, 'ArrowDown')).join()).toContain(sessions.storage);
    await page.keyboard.press('Escape');
    await more(page).focus();
    await page.keyboard.press('Enter');
    expect((await walk(6, 'ArrowDown')).join()).toContain(viewBar.wrapLines);
    await page.keyboard.press('Escape');
    await page.locator('#filter-button').focus();
    await page.keyboard.press('Enter');
    await expect(popup(page)).toBeVisible();
    const beside = (await walk(40)).join();
    for (const name of [filterPopup.suggested, filterPopup.apply]) expect(beside).toContain(name);
    await page.locator('#viewport').focus();
    await page.locator('#filter-button').click();
    await expect(popup(page)).toHaveCount(0);
    await page.locator('#viewport').focus();
    await page.keyboard.press('i');
    await expect(drawer(page).getByRole('button', { name: common.close })).toBeFocused();
    const withDrawer = (await walk(40)).join();
    for (const name of [indexPanel.rebuildAll, sessions.storage]) expect(withDrawer).toContain(name);
    await page.locator('#viewport').focus();
    await page.keyboard.press('i');
    await expect(drawer(page)).toBeHidden();
    // In the dialogs, which keep the focus.
    await page.locator('#viewport').focus();
    await page.keyboard.press('Shift+S');
    await expect(dialog(page, 'Sessions').getByRole('option')).toBeFocused();
    await walk(3);
    await page.keyboard.press('Escape');
    await page.keyboard.press('ControlOrMeta+o');
    await expect(listed(dialog(page, sidebar.openTitle)).first()).toBeVisible();
    await walk(6);
    await page.keyboard.press('Escape');
    await more(page).focus();
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await expect(dialog(page, /^Export/)).toBeVisible();
    await walk(8);
  });

  test(`the focus can be seen while editing, ${theme}`, async ({ page, run }, testInfo) => {
    await page.emulateMedia({ colorScheme: theme });
    await openPage(page, await run({ files: [fileOf(testInfo, 'edits.jsonl', editable(12))] }));
    const walk = walker(page);
    const press = (key: string) => page.keyboard.press(key);
    const isSeen = async (it: Locator) => {
      await expect(it).toBeFocused();
      expect((await stopOf(page))?.isOutlined).toBe(true);
    };
    await page.locator('#viewport').focus();
    await press('ArrowDown');
    await press('.');
    await press('Enter');
    await isSeen(field(page));
    await page.keyboard.type('wrong');
    await press('Enter');
    await isSeen(field(page));
    await press('ControlOrMeta+a');
    await page.keyboard.type('100');
    await press('Enter');
    await pendingIs(page, 1);
    await press('ArrowDown');
    await press('Enter');
    await isSeen(area(page));
    await press('Tab');
    await isSeen(page.locator('.record-editor').getByRole('button', { name: common.cancel }));
    await press('Escape');
    await press('ArrowRight');
    await press('ArrowDown');
    await chooseOfLine(page, editing.renameKey);
    await isSeen(page.getByRole('textbox', { name: recordEditor.newKey }));
    await press('Escape');
    // The bar stands behind the records and before the status bar, and the drawer in between.
    await ofBar(page, pending.changes).focus();
    await press('Enter');
    await expect(drawer(page).getByRole('button', { name: common.close })).toBeFocused();
    // Its buttons are stops too, and it comes later than the drawer.
    await expect(drawer(page).locator('.change')).toHaveCount(1);
    const stops = await walk(30);
    const names = [pending.undo, pending.revertChange, '#st-position'];
    const places = names.map((name) => stops.findIndex((stop) => stop.includes(name)));
    expect(places).not.toContain(-1);
    await ofBar(page, pending.discardAll).focus();
    await press('Enter');
    await expect(dialog(page, pending.discardTitle)).toBeVisible();
    await walk(1);
  });
}
