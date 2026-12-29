// @vitest-environment happy-dom
// The tree of stages in the sidebar.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { TabPlace } from '../src/files.ts';
import type { StageChange } from '../src/protocol/index.ts';
import * as common from '../src/texts/common.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as stageTexts from '../src/texts/stages.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import { failure } from './backend.ts';
import { connect, settle } from './connect.ts';
import { button, closePages, openPage, press, setWidth } from './panels-page.ts';
import { fileOf } from './view.ts';

const tabs: { transport: { close(): void } }[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
  closePages();
  setWidth(1024);
});

const LINES: SampleFile = {
  ...fileOf(
    Array.from({ length: 100 }, (_, n) =>
      JSON.stringify({ level: n % 2 ? 'error' : 'info', service: n % 3 ? 'pay' : 'auth', n }),
    ),
  ),
  name: 'events.jsonl',
};

/** errors(1) › pay(2) › timeout(3), the rest(4); auth(5). */
const TREE: StageChange[] = [
  { kind: 'add', text: 'level == "error"' },
  { kind: 'add', parent: 1, text: 'service == "pay"' },
  { kind: 'add', parent: 2, text: 'n > 10' },
  { kind: 'add', parent: 2, text: 'n > 10', rest: true },
  { kind: 'add', parent: 1, text: 'service == "auth"' },
];

async function show(made: StageChange[] = TREE) {
  const page = await openPage({ samples: [LINES] });
  const { session, backend } = page;
  const other = connect(backend.server);
  tabs.push(other);
  const place = session.place as TabPlace;
  const change = async (step: StageChange) => {
    await other.ask('stages.change', { file: place.file.info.id, container: [], change: step });
    await settle();
  };
  for (const step of made) await change(step);
  if (made === TREE) await change({ kind: 'rename', stage: 1, name: 'errors' });
  const tree = $('stage-tree');
  const rows = () => [...tree.querySelectorAll<HTMLElement>('[role="treeitem"]')];
  const labels = () => rows().map((row) => row.querySelector('.label')?.textContent);
  const row = (label: string) => {
    const found = rows().find((one) => one.querySelector('.label')?.textContent === label);
    if (!found) throw new Error(`There is no row ${label}: ${labels().join(', ')}`);
    return found;
  };
  const focused = () => (document.activeElement as HTMLElement).querySelector('.label')?.textContent;
  const items = () => [...document.querySelectorAll<HTMLButtonElement>('.popover [role="menuitem"]')];
  const item = (name: string) => {
    const found = items().find((one) => one.querySelector('.text')?.textContent === name);
    if (!found) throw new Error(`There is no menu item ${name}.`);
    return found;
  };
  const dialog = () => document.querySelector('dialog.dialog');
  const key = async (name: string, init: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    (document.activeElement ?? document.body).dispatchEvent(event);
    await settle();
    return event.defaultPrevented;
  };
  return { ...page, place, change, tree, rows, labels, row, focused, items, item, dialog, key };
}

const ALL = [
  filterBar.allRecords,
  'errors',
  'service == "pay"',
  'n > 10',
  stageTexts.theRest,
  'service == "auth"',
];

describe('the tree', () => {
  it('is not there without a stage', async () => {
    const { change } = await show([]);
    expect($('stages-panel').hidden).toBe(true);
    await change({ kind: 'add', text: 'n > 1' });
    expect($('stages-panel').hidden).toBe(false);
    expect($('stage-count').textContent).toBe('1');
    await change({ kind: 'delete', stage: 1 });
    expect($('stages-panel').hidden).toBe(true);
  });

  it('the tree has its roles', async () => {
    const { tree, rows, labels } = await show();
    expect(tree.getAttribute('role')).toBe('tree');
    expect(labels()).toEqual(ALL);
    expect(rows().map((row) => row.getAttribute('aria-level'))).toEqual(['1', '2', '3', '4', '4', '3']);
    expect(rows().map((row) => row.getAttribute('aria-expanded'))).toEqual([
      'true',
      'true',
      'true',
      null,
      null,
      null,
    ]);
    expect(rows().map((row) => row.tabIndex)).toEqual([0, -1, -1, -1, -1, -1]);
    expect(rows().map((row) => row.getAttribute('aria-current'))).toEqual([
      'true',
      null,
      null,
      null,
      null,
      null,
    ]);
    expect(rows().map((row) => row.getAttribute('aria-setsize'))).toEqual(['1', '1', '2', '2', '2', '2']);
    expect(rows().map((row) => row.getAttribute('aria-posinset'))).toEqual(['1', '1', '1', '1', '2', '2']);
    // The More buttons are not in the tab order.
    for (const row of rows()) {
      expect(row.querySelector('button')?.tabIndex).toBe(-1);
      expect(row.querySelector('button')?.getAttribute('aria-label')).toBe(common.more);
    }
  });

  it('a row has its label and its count', async () => {
    const { rows, row, session } = await show();
    expect(rows()[0]?.getAttribute('aria-label')).toBe(
      stageTexts.rowName(statusBar.records(100), filterBar.allRecords),
    );
    expect(row('errors').getAttribute('aria-label')).toBe(
      stageTexts.rowName(stageTexts.countNotKnown, 'errors'),
    );
    expect(row('errors').querySelector('.count')?.textContent).toBe('…');
    await session.stages.show(1);
    await settle();
    expect(row('errors').getAttribute('aria-label')).toBe(
      stageTexts.rowName(statusBar.records(50), 'errors'),
    );
    expect(row('errors').querySelector('.count')?.textContent).toBe('50');
    expect(row('errors').title).toBe('level == "error"');
  });

  it('names hold what is seen', async () => {
    const { rows, session } = await show();
    await session.stages.show(1);
    await settle();
    // Signs without a sound, such as `…`, do not count.
    const words = (text: string | null) => (text ?? '').replace(/[^\p{L}\p{N} ]/gu, '').trim();
    const seen = rows().map((row) => words(row.textContent));
    expect(seen.slice(0, 2)).toEqual([`${filterBar.allRecords} 100`, 'errors 50']);
    for (const [index, row] of rows().entries()) {
      expect(words(row.getAttribute('aria-label'))).toContain(seen[index]);
    }
  });

  it('names are text', async () => {
    const { change, rows, tree } = await show([{ kind: 'add', text: 'level == "<img src=x>"' }]);
    await change({ kind: 'add', parent: 1, text: 'n > 1' });
    await change({ kind: 'rename', stage: 2, name: '<b>bold</b>' });
    expect(tree.querySelector('img, b')).toBeNull();
    expect(rows().map((row) => row.querySelector('.label')?.textContent)).toContain('<b>bold</b>');
    expect(rows()[1]?.querySelector('.label')?.textContent).toBe('level == "<img src=x>"');
  });

  it('a very long filter is cut', async () => {
    const { rows } = await show([{ kind: 'add', text: `n != ${'9'.repeat(5_000)}` }]);
    const row = rows()[1] as HTMLElement;
    for (const text of [row.title, row.textContent ?? '', row.getAttribute('aria-label') ?? '']) {
      expect(text.length).toBeLessThan(1_100);
    }
  });
});

describe('by keyboard', () => {
  it('the arrows walk the tree', async () => {
    const { rows, focused, key, labels } = await show();
    rows()[0]?.focus();
    await key('ArrowDown');
    expect(focused()).toBe('errors');
    await key('End');
    expect(focused()).toBe('service == "auth"');
    await key('ArrowUp');
    expect(focused()).toBe(stageTexts.theRest);
    await key('Home');
    expect(focused()).toBe(filterBar.allRecords);
    await key('ArrowUp');
    expect(focused()).toBe(filterBar.allRecords);
    // In and out.
    await key('ArrowRight');
    expect(focused()).toBe('errors');
    await key('ArrowRight');
    expect(focused()).toBe('service == "pay"');
    await key('ArrowLeft');
    expect(labels()).toEqual([filterBar.allRecords, 'errors', 'service == "pay"', 'service == "auth"']);
    expect(focused()).toBe('service == "pay"');
    expect(document.activeElement?.getAttribute('aria-expanded')).toBe('false');
    await key('ArrowLeft');
    expect(focused()).toBe('errors');
    await key('ArrowDown');
    await key('ArrowRight');
    expect(labels()).toEqual(ALL);
    expect(focused()).toBe('service == "pay"');
    await key('ArrowDown');
    await key('ArrowLeft');
    expect(focused()).toBe('service == "pay"');
    // One row is in the tab order: the one with the focus.
    expect(rows().filter((row) => row.tabIndex === 0)).toEqual([document.activeElement]);
  });

  it('what was closed stays closed, until it holds the shown stage', async () => {
    const { rows, labels, key, change, session } = await show();
    rows()[2]?.focus();
    await key('ArrowLeft');
    await change({ kind: 'add', text: 'n > 50' });
    expect(labels()).toEqual([
      filterBar.allRecords,
      'errors',
      'service == "pay"',
      'service == "auth"',
      'n > 50',
    ]);
    await session.stages.show(3);
    await settle();
    expect(labels()).toContain('n > 10');
  });

  it('keys act on a stage', async () => {
    const { rows, row, key, place, session, dialog, items } = await show();
    rows()[0]?.focus();
    await key('End');
    await key('Enter');
    expect(place.stage).toBe(5);
    expect(document.activeElement).toBe(row('service == "auth"'));
    await key('Home');
    await key(' ');
    expect(place.stage).toBeNull();

    row('errors').focus();
    expect(await key('F2')).toBe(true);
    expect(dialog()?.querySelector('h2')?.textContent).toBe(stageTexts.renameTitle);
    button(common.cancel, dialog() as Element).click();

    row('errors').focus();
    expect(await key('e')).toBe(true);
    expect([place.stage, place.editing]).toEqual([1, 1]);
    expect(document.activeElement).toBe($('query'));
    session.stages.stopEditing();

    row('service == "auth"').focus();
    expect(await key('F10', { shiftKey: true })).toBe(true);
    expect(items().map((one) => one.querySelector('.text')?.textContent)).toEqual([
      stageTexts.show,
      stageTexts.renameAction,
      stageTexts.editFilter,
      stageTexts.showRest,
      stageTexts.copyAsFilter,
      stageTexts.deleteAction,
    ]);
    await key('Escape');
    expect(document.activeElement).toBe(row('service == "auth"'));
    await key('ContextMenu');
    expect(items().length).toBe(6);
    await key('Escape');

    await key('Delete');
    expect(place.stages.map(({ id }) => id)).toEqual([1, 2, 3, 4]);
    // `All records` can only be shown.
    row(filterBar.allRecords).focus();
    await key('F10', { shiftKey: true });
    expect(items().map((one) => one.textContent)).toEqual([stageTexts.show]);
    await key('Escape');
    for (const name of ['F2', 'e', 'Delete']) expect(await key(name)).toBe(false);
    expect(dialog()).toBeNull();
  });

  it('a key with Ctrl, Meta or Alt is left to the browser', async () => {
    const { row, key, dialog, place } = await show();
    row('errors').focus();
    for (const more of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) {
      for (const name of ['e', 'Delete', 'Enter', 'F2']) expect(await key(name, more)).toBe(false);
    }
    expect([dialog(), place.stage]).toEqual([null, null]);
  });
});

describe('by pointer', () => {
  it('a click shows, the arrow opens and closes, More has the menu', async () => {
    const { row, labels, place, item, items } = await show();
    row('errors').click();
    await settle();
    expect(place.stage).toBe(1);
    expect(document.activeElement).toBe(row('errors'));

    row('service == "pay"').querySelector<HTMLElement>('.twist')?.click();
    expect(labels()).not.toContain('n > 10');
    expect(place.stage).toBe(1);
    row('service == "pay"').querySelector<HTMLElement>('.twist')?.click();
    expect(labels()).toContain('n > 10');

    row('service == "auth"').querySelector('button')?.click();
    expect(place.stage).toBe(1);
    expect(items().length).toBe(6);
    item(stageTexts.show).click();
    await settle();
    expect(place.stage).toBe(5);
  });

  it('the rest and a copy', async () => {
    const { row, item, place, session, labels } = await show();
    const copy = vi.spyOn(session.stages, 'copyAsFilter');
    row('service == "auth"').querySelector('button')?.click();
    item(stageTexts.copyAsFilter).click();
    expect(copy).toHaveBeenCalledExactlyOnceWith(5);
    row('service == "auth"').querySelector('button')?.click();
    item(stageTexts.showRest).click();
    await settle();
    expect(labels()).toEqual([...ALL, stageTexts.theRest]);
    expect(place.stage).toBe(6);
  });
});

describe('renaming', () => {
  const rename = async () => {
    const page = await show();
    page.row('errors').focus();
    await page.key('F2');
    const field = () => page.dialog()?.querySelector('input') as HTMLInputElement;
    return { ...page, field };
  };

  it('takes the name, and the focus comes back to the row', async () => {
    const { field, dialog, row, place } = await rename();
    expect(field().value).toBe('errors');
    expect(dialog()?.textContent).toContain(stageTexts.renameHint);
    field().value = 'bad ones';
    button(common.rename, dialog() as Element).click();
    await settle();
    expect(dialog()).toBeNull();
    expect(place.stages[0]?.name).toBe('bad ones');
    expect(document.activeElement).toBe(row('bad ones'));
  });

  it('a refused name keeps the dialog with the reason', async () => {
    const { field, dialog, place } = await rename();
    field().value = 'x'.repeat(65);
    button(common.rename, dialog() as Element).click();
    await settle();
    expect(dialog()?.querySelector('[role="alert"]')?.textContent).toMatch(/\w/);
    expect(place.stages[0]?.name).toBe('errors');
  });

  it('closes when the stage is deleted elsewhere', async () => {
    const { dialog, change, tree } = await rename();
    await change({ kind: 'delete', stage: 1 });
    expect(dialog()).toBeNull();
    expect(tree.contains(document.activeElement) || document.activeElement === $('viewport')).toBe(true);
  });
});

describe('a question about another chain', () => {
  it('closes when the filter above the stage is changed elsewhere', async () => {
    const { row, key, dialog, change } = await show();
    row('n > 10').focus();
    await key('F2');
    await change({ kind: 'rename', stage: 2, name: 'pay' });
    expect(dialog()).not.toBeNull();
    await change({ kind: 'edit', stage: 2, text: 'service != "auth"' });
    expect(dialog()).toBeNull();
  });
});

describe('deleting', () => {
  it('deleting asks when there is something below', async () => {
    const { row, key, dialog, place, change } = await show();
    row('errors').focus();
    await key('Delete');
    expect(dialog()?.querySelector('h2')?.textContent).toBe(stageTexts.deleteTitle('errors'));
    expect(dialog()?.textContent).toContain(stageTexts.goneThenFileStays(stageTexts.belowMany(4)));
    // What is below can change while the question stands.
    await change({ kind: 'delete', stage: 2 });
    expect(dialog()?.textContent).toContain(stageTexts.goneThenFileStays(stageTexts.belowOne));
    button(common.cancel, dialog() as Element).click();
    expect(place.stages.map(({ id }) => id)).toEqual([1, 5]);
    expect(document.activeElement).toBe(row('errors'));

    row('service == "auth"').focus();
    await key('Delete');
    expect(dialog()).toBeNull();
    expect(place.stages.map(({ id }) => id)).toEqual([1]);
    row('errors').focus();
    await key('Delete');
    expect(dialog()).toBeNull();
    expect(place.stages).toEqual([]);
    expect(document.activeElement).toBe($('viewport'));
  });

  it('after deleting, the focus is on a neighbour', async () => {
    const { row, key, dialog, focused } = await show();
    row('n > 10').focus();
    await key('Delete');
    expect(focused()).toBe(stageTexts.restOf('n > 10'));
    row('service == "pay"').focus();
    await key('Delete');
    button(common.doDelete, dialog() as Element).click();
    await settle();
    expect(focused()).toBe('service == "auth"');
    await key('Delete');
    // None below: the one above.
    expect(focused()).toBe('errors');
  });

  it('a change of another tab leaves the focus where it was, or next to it', async () => {
    const { row, change, focused } = await show();
    row('n > 10').focus();
    await change({ kind: 'rename', stage: 3, name: 'timeouts' });
    expect(focused()).toBe('timeouts');
    await change({ kind: 'delete', stage: 2 });
    expect(focused()).toBe('service == "auth"');
  });

  it('a menu of a stage that goes away closes', async () => {
    const { row, change, items } = await show();
    row('service == "auth"').focus();
    row('service == "auth"').querySelector('button')?.click();
    await change({ kind: 'delete', stage: 5 });
    expect(items()).toEqual([]);
    expect($('stage-tree').contains(document.activeElement)).toBe(true);
  });
});

describe('the sidebar', () => {
  it('T goes to the shown stage', async () => {
    const { session, key, row } = await show();
    await session.stages.show(2);
    await settle();
    await key('t');
    expect(document.activeElement).toBe(row('service == "pay"'));
  });

  it('a closed sidebar is opened for the tree', async () => {
    const { key, row } = await show();
    $('toggle-side').click();
    expect($('main').classList.contains('no-side')).toBe(true);
    await key('t');
    expect($('main').classList.contains('no-side')).toBe(false);
    expect(document.activeElement).toBe(row(filterBar.allRecords));
  });

  it('in a narrow window it closes again when a stage is chosen', async () => {
    setWidth(600);
    const { key, row, place } = await show();
    const isShut = () => $('main').classList.contains('no-side');
    expect(isShut()).toBe(true);
    await key('t');
    expect(isShut()).toBe(false);
    await key('ArrowDown');
    await key('Enter');
    expect([isShut(), place.stage]).toEqual([true, 1]);
    expect(document.activeElement).toBe($('viewport'));

    await key('t');
    await key('e');
    expect([isShut(), place.editing]).toEqual([true, 1]);
    expect(document.activeElement).toBe($('query'));
    $('viewport').focus();

    await key('t');
    row('errors').focus();
    await key('Escape');
    expect(isShut()).toBe(true);
    expect(document.activeElement).toBe($('viewport'));
  });

  it('in a narrow window the rest closes it too', async () => {
    setWidth(600);
    const { key, item, place } = await show();
    await key('t');
    await key('End');
    await key('ContextMenu');
    item(stageTexts.showRest).click();
    await settle();
    expect($('main').classList.contains('no-side')).toBe(true);
    expect(place.stage).toBe(6);
    expect(document.activeElement).toBe($('viewport'));
  });

  it('a menu of All records closes with the tree', async () => {
    const { key, change, items, tree } = await show([{ kind: 'add', text: 'n > 1' }]);
    await key('t');
    await key('ContextMenu');
    expect(items().length).toBe(1);
    await change({ kind: 'delete', stage: 1 });
    expect(items()).toEqual([]);
    expect(document.activeElement).toBe($('viewport'));
    expect(tree.childElementCount).toBe(0);
  });

  it('Esc in the tree does nothing in a wide window', async () => {
    const { row, key } = await show();
    row('errors').focus();
    expect(await key('Escape')).toBe(false);
    expect(press('Tab')).toBe(true);
  });
});

describe('a key that is held, and two presses', () => {
  const CHAIN: StageChange[] = Array.from({ length: 12 }, (_, n) => ({
    ...{ kind: 'add' as const, text: `n > ${n}` },
    ...(n > 0 && { parent: n }),
  }));

  const held = async (name: string, init: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent('keydown', {
      ...{ key: name, bubbles: true, cancelable: true, repeat: true },
      ...init,
    });
    (document.activeElement ?? document.body).dispatchEvent(event);
    await settle();
    return event.defaultPrevented;
  };

  it('held Delete takes one stage, not the chain', async () => {
    const { key, rows, place, dialog } = await show(CHAIN);
    rows()[0]?.focus();
    await key('End');
    await key('Delete');
    for (let n = 0; n < 20; n++) expect(await held('Delete')).toBe(true);
    expect(place.stages.length).toBe(11);
    expect(dialog()).toBeNull();
  });

  it('no other key that changes something repeats', async () => {
    const { key, row, rows, place, dialog, items, backend } = await show();
    await key('t');
    row('errors').focus();
    const before = backend.count('view.open');
    for (const name of ['Enter', ' ', 'F2', 'e', 'E', 'ContextMenu']) expect(await held(name)).toBe(true);
    expect(await held('F10', { shiftKey: true })).toBe(true);
    expect([place.stage, place.editing, dialog(), items()]).toEqual([null, null, null, []]);
    expect(backend.count('view.open')).toBe(before);
    // The arrows do.
    await held('ArrowDown');
    expect(document.activeElement).toBe(rows()[2]);
  });

  it('a second Delete before the answer sends nothing', async () => {
    const { row, key, backend, session, place } = await show();
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
    row(stageTexts.theRest).focus();
    await key('Delete');
    await key('Delete');
    expect(backend.count('stages.change')).toBe(1);
    backend.release();
    await settle();
    expect(place.stages.map(({ id }) => id)).toEqual([1, 2, 3, 5]);
    expect(notices).toEqual([]);
  });

  it('nothing is done to a stage below one that is being deleted', async () => {
    const { row, key, item, backend, dialog, place } = await show();
    backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
    row('service == "pay"').focus();
    await key('Delete');
    button(common.doDelete, dialog() as Element).click();
    await settle();
    row(stageTexts.theRest).focus();
    for (const name of ['Delete', 'F2', 'e', 'Enter']) await key(name);
    row(stageTexts.theRest).querySelector('button')?.click();
    item(stageTexts.showRest).click();
    await settle();
    expect(backend.count('stages.change')).toBe(1);
    expect([dialog(), place.editing, place.stage]).toEqual([null, null, null]);
  });

  it('a delete that was refused can be asked for again', async () => {
    const { row, key, backend, place, session } = await show();
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    backend.reply = ({ op }) => (op === 'stages.change' ? failure('stage_refused', 'Not now.') : undefined);
    row(stageTexts.theRest).focus();
    await key('Delete');
    expect([notices, place.stages.length]).toEqual([['Not now.'], 5]);
    backend.reply = () => undefined;
    await key('Delete');
    expect([backend.count('stages.change'), place.stages.length]).toEqual([2, 4]);
  });

  const theRest = async (page: Awaited<ReturnType<typeof show>>, label: string) => {
    page.row(label).querySelector('button')?.click();
    page.item(stageTexts.showRest).click();
    await settle();
  };

  it('The rest twice makes one stage and shows it', async () => {
    const page = await show();
    const notices: (string | null)[] = [];
    page.session.on('notice', () => notices.push(page.session.notice));
    page.backend.reply = ({ op }) => (op === 'stages.change' ? 'hold' : undefined);
    await theRest(page, 'service == "auth"');
    await theRest(page, 'service == "auth"');
    page.backend.release();
    await settle();
    expect(page.place.stages.map(({ id }) => id)).toEqual([1, 2, 3, 4, 5, 6]);
    expect([page.place.stage, notices]).toEqual([6, []]);
  });

  for (const [held, ops] of [
    ['the view', ['view.open']],
    ['the stage and the view', ['view.open', 'stages.change']],
  ] as const) {
    it(`The rest after another choice shows it, with ${held} held back`, async () => {
      const page = await show();
      await page.session.stages.show(1);
      await settle();
      page.backend.reply = ({ op }) => ((ops as readonly string[]).includes(op) ? 'hold' : undefined);
      await theRest(page, 'service == "auth"');
      page.row(filterBar.allRecords).click();
      await settle();
      await theRest(page, 'service == "auth"');
      page.backend.release();
      await settle();
      expect(page.place.stage).toBe(6);
    });
  }
});

describe('a held key in what the tree opens', () => {
  /** Whether the browser is kept from doing what it does with a repeat. */
  const isStopped = (target: Element | null | undefined, key: string) => {
    if (!target) throw new Error('nothing there');
    const event = new KeyboardEvent('keydown', { key, repeat: true, bubbles: true, cancelable: true });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };

  it('chooses nothing from the menu', async () => {
    const { row, items } = await show();
    row('errors').querySelector('button')?.click();
    expect([isStopped(items()[0], 'Enter'), isStopped(items()[0], ' ')]).toEqual([true, true]);
  });

  it('presses no button of the question', async () => {
    const { row, key, dialog } = await show();
    row('errors').focus();
    await key('Delete');
    expect(isStopped(button(common.doDelete, dialog() as Element), 'Enter')).toBe(true);
  });

  it('renames once, and types its spaces into the name', async () => {
    const { row, key, dialog } = await show();
    row('errors').focus();
    await key('F2');
    const field = dialog()?.querySelector('input');
    expect(isStopped(field, 'Enter')).toBe(true);
    expect(isStopped(button(common.rename, dialog() as Element), 'Enter')).toBe(true);
    expect(isStopped(field, ' ')).toBe(false);
  });
});

describe('what else is guarded', () => {
  it('a count that comes alone fills the row', async () => {
    const { row, session, backend } = await show();
    backend.keepsBack = (message) => 'ev' in message && message.ev === 'view.count';
    await session.stages.show(1);
    await settle();
    expect(row('errors').querySelector('.count')?.textContent).toBe('…');
    backend.letIn();
    await settle();
    expect(row('errors').querySelector('.count')?.textContent).toBe('50');
  });

  it('Rename pressed twice renames once', async () => {
    const { row, key, dialog, backend } = await show();
    row('errors').focus();
    await key('F2');
    (dialog()?.querySelector('input') as HTMLInputElement).value = 'x';
    const press = button(common.rename, dialog() as Element);
    press.click();
    press.click();
    await settle();
    expect(backend.count('stages.change')).toBe(1);
  });

  it('the focus on More goes to More of the next row', async () => {
    const { row, change } = await show();
    row('n > 10').querySelector('button')?.focus();
    await change({ kind: 'delete', stage: 3 });
    expect(document.activeElement).toBe(row(stageTexts.restOf('n > 10')).querySelector('button'));
  });

  it('a window that narrows does not leave the focus in the closed sidebar', async () => {
    const { row } = await show();
    row('errors').focus();
    setWidth(600);
    await settle();
    expect($('main').classList.contains('no-side')).toBe(true);
    expect(document.activeElement).toBe($('viewport'));
  });

  it('a name stands without the marks that turn text around', async () => {
    const { change, rows, row, key, dialog } = await show();
    await change({ kind: 'rename', stage: 1, name: '\u202egnp.x' });
    expect(rows()[1]?.textContent).not.toContain('\u202e');
    expect(rows()[1]?.getAttribute('aria-label')).not.toContain('\u202e');
    row('\ufffdgnp.x').focus();
    await key('Delete');
    expect(dialog()?.querySelector('h2')?.textContent).toBe(stageTexts.deleteTitle('\ufffdgnp.x'));
    expect(dialog()?.getAttribute('aria-label')).toBe(stageTexts.deleteTitle('\ufffdgnp.x'));
  });
});

describe('a window that narrows under a dialog or a menu', () => {
  it('does not get the focus back into the closed sidebar', async () => {
    const { row, key, dialog } = await show();
    row('errors').focus();
    await key('F2');
    setWidth(600);
    await settle();
    button(common.cancel, dialog() as Element).click();
    expect(document.activeElement).toBe($('viewport'));
  });

  it('nor from a menu', async () => {
    const { row, key } = await show();
    row('errors').focus();
    await key('ContextMenu');
    setWidth(600);
    await settle();
    await key('Escape');
    expect(document.activeElement).toBe($('viewport'));
  });
});

describe('names with marks of direction', () => {
  it('keeps the marks that Arabic and Hebrew names hold, and makes tabs into spaces', async () => {
    const { change, rows } = await show([{ kind: 'add', text: 'n\t>\t1' }]);
    expect(rows()[1]?.querySelector('.label')?.textContent).toBe('n > 1');
    await change({ kind: 'add', parent: 1, text: 'n > 2' });
    // A name with a control character is refused, so these come by the filter and the name.
    await change({ kind: 'rename', stage: 2, name: 'a\u200eb\u200fc\u061cd\u202ee' });
    expect(rows()[2]?.querySelector('.label')?.textContent).toBe('a\u200eb\u200fc\u061cd\ufffde');
  });

  it('isolates the name in the title of the question', async () => {
    const { row, key, dialog } = await show();
    row('errors').focus();
    await key('Delete');
    const title = dialog()?.querySelector('h2');
    expect(title?.querySelector('bdi')?.textContent).toBe('errors');
    expect(title?.textContent).toBe(stageTexts.deleteTitle('errors'));
  });
});

describe('a label that can be seen and read', () => {
  it('makes line breaks spaces and isolating marks harmless', async () => {
    const { change, rows } = await show([{ kind: 'add', text: 'n\n>\r1' }]);
    expect(rows()[1]?.querySelector('.label')?.textContent).toBe('n > 1');
    await change({ kind: 'rename', stage: 1, name: 'a\u2066b\u2067c\u2068d\u2069e' });
    expect(rows()[1]?.querySelector('.label')?.textContent).toBe('a\ufffdb\ufffdc\ufffdd\ufffde');
  });

  it('shows the filter where a name has nothing to see', async () => {
    const { change, rows, row, key, dialog, session, place } = await show();
    await change({ kind: 'rename', stage: 1, name: '\u200e\u200f\u061c' });
    expect(rows()[1]?.querySelector('.label')?.textContent).toBe('level == "error"');
    // Also in the name of a rest of it.
    await change({ kind: 'rename', stage: 3, name: '\u200f' });
    await session.stages.show(4);
    await settle();
    const chain = [...$('stage-chain').querySelectorAll('.label')].map(({ textContent }) => textContent);
    expect(chain.slice(1)).toEqual(['level == "error"', 'service == "pay"', stageTexts.restOf('n > 10')]);
    row('level == "error"').focus();
    await key('Delete');
    expect(dialog()?.querySelector('h2')?.textContent).toBe(stageTexts.deleteTitle('level == "error"'));
    // The name itself is as it was.
    expect(place.stages[0]?.name).toBe('\u200e\u200f\u061c');
  });

  // An "e" with an acute accent of its own, and a family of four that is one sign. `before`
  // letters stand in front of it, so that the cut at 200 falls inside it.
  for (const [what, sign, before] of [
    ['a letter and its accent', 'e\u0301', 193],
    ['a family', '\u{1f468}\u200d\u{1f469}\u200d\u{1f467}\u200d\u{1f466}', 190],
  ] as const) {
    it(`is cut between signs, not inside ${what}`, async () => {
      const { change, rows } = await show([{ kind: 'add', text: 'n > 1' }]);
      const start = `n != "${'x'.repeat(before)}`;
      await change({ kind: 'add', parent: 1, text: `${start}${sign}tail"` });
      expect(rows()[2]?.querySelector('.label')?.textContent).toBe(`${start}…`);
    });
  }
});
