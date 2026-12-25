// @vitest-environment happy-dom
// The tree of stages in the sidebar.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { TabPlace } from '../src/files.ts';
import type { StageChange } from '../src/protocol/index.ts';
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

const ALL = ['All records', 'errors', 'service == "pay"', 'n > 10', 'the rest', 'service == "auth"'];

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
      expect(row.querySelector('button')?.getAttribute('aria-label')).toBe('More');
    }
  });

  it('a row has its label and its count', async () => {
    const { rows, row, session } = await show();
    expect(rows()[0]?.getAttribute('aria-label')).toBe('All records, 100 records');
    expect(row('errors').getAttribute('aria-label')).toBe('errors, count not known');
    expect(row('errors').querySelector('.count')?.textContent).toBe('…');
    await session.stages.show(1);
    await settle();
    expect(row('errors').getAttribute('aria-label')).toBe('errors, 50 records');
    expect(row('errors').querySelector('.count')?.textContent).toBe('50');
    expect(row('errors').title).toBe('level == "error"');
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
    expect(focused()).toBe('the rest');
    await key('Home');
    expect(focused()).toBe('All records');
    await key('ArrowUp');
    expect(focused()).toBe('All records');
    // In and out.
    await key('ArrowRight');
    expect(focused()).toBe('errors');
    await key('ArrowRight');
    expect(focused()).toBe('service == "pay"');
    await key('ArrowLeft');
    expect(labels()).toEqual(['All records', 'errors', 'service == "pay"', 'service == "auth"']);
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
    expect(labels()).toEqual(['All records', 'errors', 'service == "pay"', 'service == "auth"', 'n > 50']);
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
    expect(dialog()?.querySelector('h2')?.textContent).toBe('Rename the stage');
    button('Cancel', dialog() as Element).click();

    row('errors').focus();
    expect(await key('e')).toBe(true);
    expect([place.stage, place.editing]).toEqual([1, 1]);
    expect(document.activeElement).toBe($('query'));
    session.stages.stopEditing();

    row('service == "auth"').focus();
    expect(await key('F10', { shiftKey: true })).toBe(true);
    expect(items().map((one) => one.querySelector('.text')?.textContent)).toEqual([
      'Show',
      'Rename…',
      'Edit the filter',
      'The rest',
      'Copy as one filter',
      'Delete…',
    ]);
    await key('Escape');
    expect(document.activeElement).toBe(row('service == "auth"'));
    await key('ContextMenu');
    expect(items().length).toBe(6);
    await key('Escape');

    await key('Delete');
    expect(place.stages.map(({ id }) => id)).toEqual([1, 2, 3, 4]);
    // `All records` can only be shown.
    row('All records').focus();
    await key('F10', { shiftKey: true });
    expect(items().map((one) => one.textContent)).toEqual(['Show']);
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
    item('Show').click();
    await settle();
    expect(place.stage).toBe(5);
  });

  it('the rest and a copy', async () => {
    const { row, item, place, session, labels } = await show();
    const copy = vi.spyOn(session.stages, 'copyAsFilter');
    row('service == "auth"').querySelector('button')?.click();
    item('Copy as one filter').click();
    expect(copy).toHaveBeenCalledExactlyOnceWith(5);
    row('service == "auth"').querySelector('button')?.click();
    item('The rest').click();
    await settle();
    expect(labels()).toEqual([...ALL, 'the rest']);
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
    expect(dialog()?.textContent).toContain('Without a name it is shown by its filter');
    field().value = 'bad ones';
    button('Rename', dialog() as Element).click();
    await settle();
    expect(dialog()).toBeNull();
    expect(place.stages[0]?.name).toBe('bad ones');
    expect(document.activeElement).toBe(row('bad ones'));
  });

  it('a refused name keeps the dialog with the reason', async () => {
    const { field, dialog, place } = await rename();
    field().value = 'x'.repeat(65);
    button('Rename', dialog() as Element).click();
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
    expect(dialog()?.querySelector('h2')?.textContent).toBe('Delete errors?');
    expect(dialog()?.textContent).toContain(
      'The 4 stages below it are deleted too. The file stays as it is.',
    );
    // What is below can change while the question stands.
    await change({ kind: 'delete', stage: 2 });
    expect(dialog()?.textContent).toContain('The stage below it is deleted too. The file stays as it is.');
    button('Cancel', dialog() as Element).click();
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
    expect(focused()).toBe('the rest of n > 10');
    row('service == "pay"').focus();
    await key('Delete');
    button('Delete', dialog() as Element).click();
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
    expect(document.activeElement).toBe(row('All records'));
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
    item('The rest').click();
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
