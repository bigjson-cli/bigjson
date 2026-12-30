// The accessibility of the real program (design spec, section 15; UI reference, sections 13, 18,
// 19 and 20): what axe-core finds in each state of the page, that everything has a key, and where
// the focus is. Editing and the schema check are not in it.

import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Locator, Page, TestInfo } from '@playwright/test';
import * as common from '../src/texts/common.ts';
import * as exportTexts from '../src/texts/export_dialog.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as helpDialog from '../src/texts/help_dialog.ts';
import * as indexPanel from '../src/texts/index_panel.ts';
import * as layout from '../src/texts/layout.ts';
import * as queries from '../src/texts/queries.ts';
import * as records from '../src/texts/records.ts';
import * as sessions from '../src/texts/session_dialogs.ts';
import * as sidebar from '../src/texts/sidebar.ts';
import * as stageTexts from '../src/texts/stages.ts';
import * as storage from '../src/texts/storage.ts';
import * as topBar from '../src/texts/top_bar.ts';
import { type Finding, findings } from './axe.ts';
import {
  answered,
  count,
  dialog,
  expect,
  hasMarks,
  matches,
  numbers,
  openPage,
  query,
  record,
  rows,
  screen,
  sessionButton,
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
const tree = (page: Page): Locator => page.getByRole('tree', { name: layout.stages });
const completions = (page: Page): Locator => page.getByRole('listbox', { name: layout.completions });
const drawer = (page: Page): Locator => page.locator('#drawer');
const popover = (page: Page): Locator => page.locator('.popover');
const toast = (page: Page, text: string | RegExp): Locator =>
  page.locator('.toast').filter({ hasText: text });
/** The files and folders of the Open dialog. Its switch has options, too. */
const listed = (box: Locator): Locator => box.locator('.browser-list').getByRole('option');
const chosen = (box: Locator): Locator => box.locator('.browser-list [aria-selected="true"]');
/** A stage in the tree, by its filter or its name. */
const stage = (page: Page, label: string): Locator =>
  tree(page)
    .getByRole('treeitem')
    .filter({ has: page.locator('.label').getByText(label, { exact: true }) });
const applied = (page: Page): Promise<void> =>
  expect(page.locator('#filter-summary')).not.toHaveText(/Applying…|Enter to apply/);
/** The field list knows the fields, and the strip its suggestions. */
const profiled = (page: Page): Promise<void> => expect(page.locator('#chips .more')).toBeVisible();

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
 * What is left out, and why. The field for a query is a `textarea` with the role of a combobox
 * and `aria-multiline` (UI reference, section 19): it has a list of completions as the filter
 * has, and more than one line. ARIA knows no such field. Without the role a reader is told of
 * no completions; without `aria-multiline` it would say that there is one line.
 */
const LEFT_OUT = ['aria-allowed-attr', 'aria-allowed-role'];
const isKnown = ({ rule, where }: Finding) => where === '#export-query' && LEFT_OUT.includes(rule);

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

for (const theme of ['dark', 'light'] as const) {
  test(`axe finds nothing, ${theme}`, async ({ page, run }, testInfo) => {
    test.setTimeout(300_000);
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
    const press = (key: string) => page.keyboard.press(key);

    /** Looks at the page as it is. Every state is looked at, also after a finding. */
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
          if (!isKnown(one) && !(isCovered && (await isUnderTheSidebar(page, one)))) found.push(one);
        }
        expect.soft(found, state).toEqual([]);
      });
    };
    const close = async (what: Locator) => {
      await press('Escape');
      await expect(what).toHaveCount(0);
    };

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
    await button(page, layout.collapseAll).click();
    await expect(rows(page).nth(1)).not.toContainText(/^\s*"ts"/);

    // ------------------------------------------------------------------ filter
    await query(page).focus();
    await page.keyboard.type('lev');
    await answered(page, 'lev');
    await expect(completions(page).getByRole('option').first()).toBeVisible();
    await look('a filter that is typed, with completions');
    await query(page).fill('level = = 1');
    await query(page).press('Enter');
    await expect(page.locator('#filter-error')).toBeVisible();
    await expect(page.locator('#viewport.stale')).toBeVisible();
    await look('a filter that is refused');
    await query(page).fill('msg contains "timed"');
    await query(page).blur();
    await query(page).press('Enter');
    await matches(page);
    await expect(rows(page).locator('mark').first()).toBeVisible();
    await expect.poll(() => hasMarks(page)).toBe(true);
    await look('a filter that is applied, with marks');
    await query(page).fill('level == "nothing"');
    await query(page).blur();
    await query(page).press('Enter');
    await expect(page.getByText(records.noMatch)).toBeVisible();
    await look('nothing matches');

    for (const text of [IS_ERROR, 'latency_ms > 100']) {
      await query(page).fill(text);
      await query(page).blur();
      await query(page).press('Control+Enter');
      await expect(tree(page).locator('[aria-current="true"] .label')).toHaveText(text);
    }
    await expect(stage(page, 'latency_ms > 100')).toHaveAttribute('aria-label', /, [\d,]+ records?$/);
    await look('stages with the tree');
    await stage(page, IS_ERROR).focus();
    await press('Shift+F10');
    await expect(item(page, stageTexts.showRest)).toBeVisible();
    await look('the menu of a stage');
    await close(page.getByRole('menu'));
    await stage(page, IS_ERROR).focus();
    await press('e');
    await expect(page.locator('#stage-chain').getByRole('status')).toContainText('Editing');
    await look('a stage that is edited');
    await press('Escape');
    await expect(page.locator('#stage-chain').getByRole('status')).toHaveText('');

    // ---------------------------------------------------------------- popovers
    for (const [state, opener, there] of [
      ['history', button(page, filterBar.recentFilters), popover(page).locator('.star').first()],
      ['cheat sheet', button(page, filterBar.syntax), popover(page).locator('.cheat')],
      ['suggestions', page.locator('#chips .more'), popover(page).locator('.all-suggestions')],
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
    await files
      .getByRole('textbox', { name: 'Path' })
      .or(files.getByRole('combobox', { name: 'Path' }))
      .fill(work);
    await expect(chosen(files)).toContainText('work.jsonl');
    await look('Open');
    await close(files);
    await press('Shift+S');
    await expect(dialog(page, 'Sessions').getByRole('option').first()).toBeVisible();
    await look('Sessions');
    await close(dialog(page, 'Sessions'));
    await sessionButton(page).click();
    await item(page, sessions.storage).click();
    await expect(dialog(page, storage.title).locator('.stored').first()).toBeVisible();
    await look('Storage');
    await close(dialog(page, storage.title));

    await button(page, layout.exportButton).click();
    const box = dialog(page, /^Export/);
    await box.getByRole('combobox', { name: filterBar.queryLabel }).fill('$.map(r => ({level: r.level}))');
    await box.getByRole('combobox', { name: exportTexts.formatLabel }).selectOption('csv');
    await expect(box.getByRole('region', { name: exportTexts.preview })).toContainText(/^level\r?\n/);
    await expect(box.locator('.preview-status')).toContainText('output');
    await look('the export dialog with a query');
    await press('Escape');
    if (await box.count()) await press('Escape');
    await expect(box).toHaveCount(0);

    // ------------------------------------------------------- a document, narrow
    await page.locator('#files .file .open').filter({ hasText: 'orders.json' }).click();
    await expect(rows(page).filter({ hasText: '"orders"' })).toBeVisible();
    await look('an object');
    await page.locator('#files .file .open').filter({ hasText: 'events.jsonl' }).click();
    await expect(tree(page)).toBeVisible();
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
    await expect(drawer(page).locator('.idx-row .idx-state')).toHaveText(/^ready · /);
    await look('Indexes');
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

/** Closes the completions, if there are some, and applies what is typed. */
async function applyKeys({ page, press }: Hands, lastWord: string): Promise<void> {
  await answered(page, lastWord);
  if ((await query(page).getAttribute('aria-expanded')) === 'true') await press('Escape');
  await expect(query(page)).toHaveAttribute('aria-expanded', 'false');
  await press('Enter');
  await applied(page);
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
    'Find a field, and put it into the filter',
    'Tab, type, Enter',
    async ({ page, tab, type, use, press }) => {
      await tab(page.getByRole('searchbox', { name: layout.findField }));
      await type('LATENCY');
      await expect(page.locator('#fields .field')).toHaveCount(1);
      await use(page.locator('#fields .field'));
      await expect(query(page)).toHaveValue(/^latency_ms ?$/);
      await expect(query(page)).toBeFocused();
      await answered(page, 'latency_ms');
      if ((await query(page).getAttribute('aria-expanded')) === 'true') await press('Escape');
      await press('Escape');
      await expect(query(page)).toHaveValue('');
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
      await expect(query(page)).toHaveValue(text);
      await applied(page);
      await matches(page);
    },
  ],
  // --------------------------------------------------------------- the filter
  [
    '3, 5',
    'Clear the filter',
    'Tab, Enter',
    async ({ page, use }) => {
      await use(button(page, layout.clearFilter));
      await expect(query(page)).toHaveValue('');
      await expect(count(page)).toBeHidden();
    },
  ],
  [
    '5',
    'Type a filter, complete it, apply it',
    '/, Tab, Enter',
    async (hands) => {
      const { page, press, type, tab } = hands;
      await tab(page.locator('#viewport'));
      await press('/');
      await expect(query(page)).toBeFocused();
      await type('lev');
      await answered(page, 'lev');
      await expect(completions(page).getByRole('option').first()).toContainText('level');
      await press('Tab');
      await expect(query(page)).toHaveValue(/^level ?$/);
      await type(' == "error"');
      await applyKeys(hands, '"error"');
      await matches(page);
    },
  ],
  [
    '5',
    'Leave the filter',
    'Esc',
    async ({ page, press }) => {
      await press('Escape');
      await expect(page.locator('#viewport')).toBeFocused();
    },
  ],
  [
    '5',
    'Use a recent filter',
    'Tab, Enter, ↓',
    async ({ page, use, press }) => {
      await use(button(page, filterBar.recentFilters));
      const entries = popover(page).locator('button.item');
      await expect(entries.first()).toBeFocused();
      await expect(entries.first()).toHaveText(IS_ERROR);
      await press('ArrowDown');
      const text = (await entries.nth(1).textContent()) ?? '';
      await expect(entries.nth(1)).toBeFocused();
      await press('Enter');
      await expect(query(page)).toHaveValue(text);
      await applied(page);
    },
  ],
  [
    '5',
    'Keep a filter at the top, and clear the others',
    'Tab, Enter, ↓, Space',
    async ({ page, use, press, tab }) => {
      await use(button(page, filterBar.recentFilters));
      const star = popover(page).locator('.item-row').filter({ hasText: IS_ERROR }).locator('.star');
      await tab(star);
      await press('Space');
      await isPressed(star, true);
      await use(popover(page).getByRole('button', { name: filterBar.clearHistory }));
      await expect(popover(page).locator('.item-row')).toHaveCount(1);
      await tab(star);
      await press('Escape');
      await expect(popover(page)).toHaveCount(0);
    },
  ],
  [
    '5',
    'Use an example of the cheat sheet',
    'Tab, Enter',
    async ({ page, use }) => {
      await use(button(page, filterBar.syntax));
      await use(popover(page).locator('button.example').filter({ hasText: 'status != 200' }));
      await expect(query(page)).toHaveValue('status != 200');
      await applied(page);
    },
  ],
  [
    '3, 5',
    'Use a suggestion',
    'Tab, Enter',
    async ({ page, use, press }) => {
      const chip = page.locator('#chips button.chip').first();
      const text = (await chip.locator('.text').textContent()) ?? '';
      await use(chip);
      await expect(query(page)).toHaveValue(text);
      await applied(page);
      await use(page.locator('#chips .more'));
      const second = popover(page).locator('button.example').nth(1);
      const other = (await second.locator('code').textContent()) ?? '';
      await expect(popover(page).locator('button.example').first()).toBeFocused();
      await press('ArrowDown');
      await expect(second).toBeFocused();
      await press('Shift+Enter');
      await expect(query(page)).toHaveValue(`${text} and ${other}`);
      await applied(page);
    },
  ],
  [
    '3',
    'Fold the suggestions',
    'Tab, Enter',
    async ({ page, use, press }) => {
      const fold = button(page, layout.toggleSuggestions);
      await use(fold);
      await expect(fold).toHaveAttribute('aria-expanded', 'false');
      await press('Enter');
      await expect(fold).toHaveAttribute('aria-expanded', 'true');
    },
  ],
  // ------------------------------------------------------------- the view bar
  [
    '3',
    'Expand and collapse all, and the depth',
    'Tab, Enter',
    async ({ page, use }) => {
      await use(button(page, layout.clearFilter));
      await expect(count(page)).toBeHidden();
      const inside = rows(page).filter({ hasText: /^\s*"level":/ });
      await use(button(page, layout.expandAll));
      await expect(inside.first()).toBeVisible();
      await use(button(page, layout.collapseAll));
      await expect(inside).toHaveCount(0);
      for (const depth of ['1', '3', layout.allLevels, '2']) {
        const one = page.locator('#depth').getByRole('button', { name: depth, exact: true });
        await use(one);
        await isPressed(one, true);
      }
      await use(button(page, layout.collapseAll));
      await expect(inside).toHaveCount(0);
    },
  ],
  [
    '3',
    'Colors and Wrap',
    'Tab, Enter',
    async ({ page, use, press }) => {
      for (const [name, atFirst] of [
        [layout.colours, true],
        [layout.wrap, false],
      ] as const) {
        const toggle = button(page, name);
        await isPressed(toggle, atFirst);
        await use(toggle);
        await isPressed(toggle, !atFirst);
        await press('Enter');
        await isPressed(toggle, atFirst);
      }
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
      const before = Number(await current(page).locator('.num').textContent());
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
      await expect(query(page)).toHaveValue(text);
      await expect(page.locator('#viewport')).toBeFocused();
      await applied(page);
      await screen(page);
      await toTheTop(page);
      await press('ArrowDown');
      await tab(button(page, common.more).and(page.locator('.row-actions button')));
      await press('Enter');
      await choose(/^Show in context/);
      await expect(query(page)).toHaveValue('');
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
      // By the suggestion, by the menu, and by the arrow on a list that is shown as a stub.
      await use(page.locator('#chips button.chip').filter({ hasText: 'orders' }));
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
    async ({ page, use, tab, press }) => {
      await use(page.locator('#chips button.chip').filter({ hasText: 'orders' }));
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
    async ({ page, tab, press, type }) => {
      await tab(page.locator('#viewport'));
      await press('/');
      // The first record matches at once, and all others take long.
      await type('$line == 1 or $raw matches /(\\w+\\W+){60}\\d{9}/');
      await answered(page, '/(\\w+\\W+){60}\\d{9}/');
      if ((await query(page).getAttribute('aria-expanded')) === 'true') await press('Escape');
      await press('Enter');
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
    await expect(page.locator('#files .file .info')).toHaveText(/^JSONL · [\d,]+ records/);
    await profiled(page);
    await doAll(page, testInfo, INDEXES);
  } finally {
    rmSync(path, { force: true });
  }
});

/** Sections 19 and 20: an export with a query, and stages. */
const EXPORTS_AND_STAGES: Action[] = [
  [
    '19',
    'Export with a query',
    'Tab, Enter; type; Ctrl Enter',
    async ({ page, info, use, tab, press, type }) => {
      await use(button(page, layout.exportButton));
      const box = dialog(page, exportTexts.title);
      const field = box.getByRole('combobox', { name: filterBar.queryLabel });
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
    async ({ page, use, press }) => {
      await use(button(page, layout.exportButton));
      const box = dialog(page, exportTexts.title);
      await use(box.getByRole('button', { name: exportTexts.recentQueries }));
      const recent = box.getByRole('dialog', { name: exportTexts.recentQueries });
      await expect(recent.locator('button.item').first()).toBeFocused();
      await press('Enter');
      await expect(box.getByRole('combobox', { name: filterBar.queryLabel })).toHaveValue(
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
    async ({ page, use }) => {
      await use(button(page, layout.exportButton));
      const box = dialog(page, exportTexts.title);
      const download = page.waitForEvent('download');
      await use(box.getByRole('button', { name: common.download, exact: true }));
      await (await download).delete();
      await expect(box).toHaveCount(0);
    },
  ],
  [
    '20',
    'Make stages',
    'Ctrl Enter; N; Tab, Enter',
    async (hands) => {
      const { page, tab, press, type, use } = hands;
      const shown = tree(page).locator('[aria-current="true"] .label');
      await tab(page.locator('#viewport'));
      await press('/');
      await type(IS_ERROR);
      await answered(page, '"error"');
      if ((await query(page).getAttribute('aria-expanded')) === 'true') await press('Escape');
      await press('ControlOrMeta+Enter');
      await expect(shown).toHaveText(IS_ERROR);
      await expect(query(page)).toBeFocused();
      await type('status >= 500');
      await applyKeys(hands, '500');
      await press('Escape');
      await press('n');
      await expect(shown).toHaveText('status >= 500');
      await press('/');
      await type('latency_ms > 1');
      await answered(page, '1');
      if ((await query(page).getAttribute('aria-expanded')) === 'true') await press('Escape');
      await use(button(page, layout.nextStage));
      await expect(shown).toHaveText('latency_ms > 1');
    },
  ],
  [
    '20',
    'Go up the chain',
    'Tab, Enter',
    async ({ page, use }) => {
      const chain = page.getByRole('navigation', { name: layout.stages });
      await use(chain.getByRole('button', { name: /^level == "error"/ }));
      await expect(tree(page).locator('[aria-current="true"] .label')).toHaveText(IS_ERROR);
    },
  ],
  [
    '20',
    'Move in the tree, show, close and open',
    'T, ↑ ↓ Home End, → ←, Enter',
    async ({ page, tab, press }) => {
      const all = tree(page).getByRole('treeitem');
      await tab(page.locator('#viewport'));
      await press('t');
      await expect(stage(page, IS_ERROR)).toBeFocused();
      await press('ArrowDown');
      await expect(stage(page, 'status >= 500')).toBeFocused();
      await press('Home');
      await expect(all.first()).toBeFocused();
      await press('End');
      await expect(all.last()).toBeFocused();
      await press('ArrowUp', 2);
      await press('ArrowLeft');
      await expect(all).toHaveCount(2);
      await press('ArrowRight');
      await expect(all).toHaveCount(4);
      await press('Enter');
      await expect(stage(page, IS_ERROR)).toHaveAttribute('aria-current', 'true');
    },
  ],
  [
    '20',
    'Rename a stage',
    'F2, type, Enter',
    async ({ page, press, type }) => {
      await press('F2');
      await expect(dialog(page, stageTexts.renameTitle).getByRole('textbox')).toBeFocused();
      await type('errors');
      await press('Enter');
      await expect(stage(page, 'errors')).toBeFocused();
    },
  ],
  [
    '20',
    'Edit the filter of a stage',
    'E, type, Enter',
    async ({ page, press }) => {
      await press('e');
      await expect(query(page)).toBeFocused();
      await expect(query(page)).toHaveValue(IS_ERROR);
      await press('Escape');
      await expect(query(page)).toHaveValue('');
      await expect(page.locator('#stage-chain').getByRole('status')).toHaveText('');
    },
  ],
  [
    '20',
    'Show the rest, and copy the chain',
    'T, Shift F10; menu ↓',
    async ({ page, tab, press, choose }) => {
      await tab(page.locator('#viewport'));
      await press('t');
      await press('Shift+F10');
      await choose(stageTexts.showRest);
      await expect(tree(page).locator('[aria-current="true"] .label')).toHaveText(stageTexts.theRest);
      await press('Shift+F10');
      await choose(stageTexts.copyAsFilter);
      await expect
        .poll(() => page.evaluate(() => (window as unknown as { copies: string[] }).copies))
        .toHaveLength(1);
    },
  ],
  [
    '20',
    'Delete stages',
    'Delete; Tab, Enter',
    async ({ page, press, use }) => {
      await expect(stage(page, 'errors')).toBeFocused();
      await press('Delete');
      await use(
        page
          .getByRole('dialog', { name: stageTexts.deleteTitle('errors') })
          .getByRole('button', { name: common.doDelete, exact: true }),
      );
      await expect(tree(page).getByRole('treeitem')).toHaveCount(2);
      await press('End');
      await press('Delete');
      await expect(tree(page)).toBeHidden();
      await expect(page.locator('#viewport')).toBeFocused();
    },
  ],
  [
    '20',
    'Leave an empty stage',
    'Tab, Enter',
    async (hands) => {
      const { page, press, type, use } = hands;
      await press('/');
      await type('level == "nothing"');
      await answered(page, '"nothing"');
      if ((await query(page).getAttribute('aria-expanded')) === 'true') await press('Escape');
      await press('ControlOrMeta+Enter');
      await expect(page.getByText(records.noRecordsLeft)).toBeVisible();
      await use(
        page.locator('#content').getByRole('button', { name: `${records.backTo}${filterBar.allRecords}` }),
      );
      await expect(record(page, '1')).toBeVisible();
    },
  ],
];

test('everything has a key: exports and stages', async ({ page, run }, testInfo) => {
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
  await doAll(page, testInfo, EXPORTS_AND_STAGES);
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
    const box = element.matches('input, textarea') ? element.closest('.query, .query-lines') : null;
    const name = element.getAttribute('aria-label') ?? element.textContent?.trim().slice(0, 40) ?? '';
    return {
      what: `${element.tagName.toLowerCase()}${element.id && `#${element.id}`} "${name}"`,
      at: [...document.querySelectorAll('*')].indexOf(element),
      isOutlined: isDrawn(element) || (box !== null && isDrawn(box)),
    };
  });

for (const theme of ['dark', 'light'] as const) {
  test(`the focus can be seen, ${theme}`, async ({ page, run }) => {
    await page.emulateMedia({ colorScheme: theme });
    await openPage(
      page,
      await run({ args: IN_SESSION, files: [orders(), events()], cwd: dirname(events()) }),
    );
    await page.locator('#files .file .open').filter({ hasText: 'events.jsonl' }).click();
    await profiled(page);
    await query(page).fill(IS_ERROR);
    await query(page).press('Control+Enter');
    await expect(tree(page)).toBeVisible();
    await query(page).fill('latency_ms > 1');
    await query(page).blur();
    await query(page).press('Enter');
    await matches(page);
    await page.locator('#viewport').focus();
    await page.keyboard.press('ArrowDown');

    /** From the first element on, until the focus comes back to it. Gives the stops in their order. */
    const walk = async (atLeast: number, key = 'Tab') => {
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
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await page.locator('#toggle-side').focus();
    const stops = await walk(40);
    // One of each region, in the order in which they stand on the page.
    const regions = [
      '#session-button',
      '#field-search',
      '#query',
      '#fold-strip',
      '#toggle-wrap',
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
    await button(page, filterBar.recentFilters).focus();
    await page.keyboard.press('Enter');
    await expect(popover(page).locator('button.item').first()).toBeFocused();
    const beside = (await walk(40)).join();
    for (const name of [filterBar.star, filterBar.clearHistory]) expect(beside).toContain(name);
    await page.keyboard.press('Escape');
    await expect(popover(page)).toHaveCount(0);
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
    await button(page, layout.exportButton).focus();
    await page.keyboard.press('Enter');
    await expect(dialog(page, /^Export/)).toBeVisible();
    await walk(8);
  });
}
