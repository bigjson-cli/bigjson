// @vitest-environment happy-dom
// The start of the page: what `boot` and `buildLayout` do.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import previewPage from '../../design/mockup/index.html?raw';
import demoPage from '../demo.html?raw';
import page from '../index.html?raw';
import { mountBanners } from '../src/banner.ts';
import { boot } from '../src/boot.ts';
import { mountExport } from '../src/bulk.ts';
import { mountBulkEdit } from '../src/bulkedit.ts';
import { h } from '../src/dom.ts';
import { type Editing, mountEditing } from '../src/editing.ts';
import { mountFilterPopup } from '../src/filterpopup.ts';
import { mountHelp } from '../src/help.ts';
import { mountIndexes } from '../src/indexpanel.ts';
import { buildLayout, text as inMarkup } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import { mountPending } from '../src/pending.ts';
import { mountRecordEditor } from '../src/recordeditor.ts';
import { mountSaveAs } from '../src/saveas.ts';
import { mountSearchBar } from '../src/searchbar.ts';
import type { Session } from '../src/session.ts';
import { mountSessions } from '../src/sessionspanel.ts';
import { mountSidebar } from '../src/sidebar.ts';
import { mountStageBar } from '../src/stagebar.ts';
import { mountStagesPanel } from '../src/stagespanel.ts';
import { mountStatusBar } from '../src/statusbar.ts';
import { mountStorage } from '../src/storagepanel.ts';
import { data } from '../src/text.ts';
import * as layout from '../src/texts/layout.ts';
import * as pending from '../src/texts/pending.ts';
import { mountTopbar } from '../src/topbar.ts';
import { mountViewMenu } from '../src/viewmenu.ts';

// Stand-ins for all that `panels.ts` mounts.
vi.mock('../src/banner.ts', () => ({ mountBanners: vi.fn() }));
vi.mock('../src/bulk.ts', () => ({ mountExport: vi.fn() }));
vi.mock('../src/bulkedit.ts', () => ({ mountBulkEdit: vi.fn() }));
vi.mock('../src/drawers.ts', () => ({ makeDrawers: vi.fn(() => 'the drawers') }));
vi.mock('../src/drop.ts', () => ({ mountDrop: vi.fn() }));
vi.mock('../src/editing.ts', () => ({ mountEditing: vi.fn() }));
vi.mock('../src/filterpopup.ts', () => ({ mountFilterPopup: vi.fn() }));
vi.mock('../src/help.ts', () => ({ mountHelp: vi.fn() }));
vi.mock('../src/indexpanel.ts', () => ({ mountIndexes: vi.fn() }));
// The strict doors take their other functions from it.
vi.mock('../src/layers.ts', async (original) => ({
  ...(await original<typeof import('../src/layers.ts')>()),
  resetLayers: vi.fn(),
  toast: vi.fn(),
}));
vi.mock('../src/openfiles.ts', () => ({ mountOpenFiles: vi.fn(() => ({ open: vi.fn() })) }));
vi.mock('../src/pending.ts', () => ({ mountPending: vi.fn() }));
vi.mock('../src/recordeditor.ts', () => ({ mountRecordEditor: vi.fn(() => 'the editor') }));
vi.mock('../src/rowactions.ts', () => ({ mountRowActions: vi.fn() }));
vi.mock('../src/saveas.ts', () => ({ mountSaveAs: vi.fn() }));
vi.mock('../src/searchbar.ts', () => ({ mountSearchBar: vi.fn() }));
vi.mock('../src/sessionspanel.ts', () => ({ mountSessions: vi.fn() }));
vi.mock('../src/sidebar.ts', () => ({ mountSidebar: vi.fn() }));
vi.mock('../src/stagebar.ts', () => ({ mountStageBar: vi.fn() }));
vi.mock('../src/stagespanel.ts', () => ({ mountStagesPanel: vi.fn() }));
vi.mock('../src/statusbar.ts', () => ({ mountStatusBar: vi.fn(() => ({ goTo: vi.fn() })) }));
vi.mock('../src/storagepanel.ts', () => ({ mountStorage: vi.fn() }));
vi.mock('../src/topbar.ts', () => ({ mountTopbar: vi.fn() }));
vi.mock('../src/viewmenu.ts', () => ({ mountViewMenu: vi.fn() }));

const root = document.documentElement;
const systemPrefers = (theme: 'light' | 'dark') =>
  vi
    .spyOn(window, 'matchMedia')
    .mockImplementation(
      (query) => ({ matches: query === `(prefers-color-scheme: ${theme})` }) as MediaQueryList,
    );

beforeEach(() => {
  delete root.dataset.theme;
  document.body.replaceChildren();
});

it('the token leaves the address bar', () => {
  systemPrefers('dark');
  const replace = vi.spyOn(history, 'replaceState');
  history.pushState(null, '', '/?t=abc');
  boot();
  expect(replace).toHaveBeenCalledExactlyOnceWith(null, '', '/');
  expect(location.search).toBe('');
  history.pushState(null, '', '/?a=1&t=abc#x');
  boot();
  expect(replace).toHaveBeenLastCalledWith(null, '', '/?a=1#x');
  boot();
  expect(replace).toHaveBeenCalledTimes(2);
});

it('the theme of the system counts without a choice', () => {
  systemPrefers('light');
  boot();
  expect(root.dataset.theme).toBe('light');
  root.dataset.theme = 'dark'; // written by the server
  boot();
  expect(root.dataset.theme).toBe('dark');
  delete root.dataset.theme;
  systemPrefers('dark');
  boot();
  expect(root.dataset.theme).toBe('dark');
});

describe('the layout', () => {
  /** The simple view has a bar of its own, whose elements `searchbar.ts` and `viewmenu.ts` make. The list of files makes its own, too. */
  const OLD_BARS = '#modes, .schema-bar, .filterbar, .suggest, .toolbar, #add-file, #file-count';
  const LATER = ['modes', 'schema-bar', 'edit-schema'];

  it('the page has every element', () => {
    const preview = new DOMParser().parseFromString(
      previewPage.slice(previewPage.indexOf('<body>')), // its head wants to load files
      'text/html',
    );
    for (const later of preview.querySelectorAll(OLD_BARS)) later.remove();
    const wanted = [...preview.querySelectorAll('[id]')].map(({ id }) => id);
    expect(wanted.length).toBeGreaterThan(40);

    buildLayout(document.body);
    const ids = [...document.querySelectorAll('[id]')].map(({ id }) => id);
    const added = [
      ...['empty-command'],
      ...['session-button', 'go-on', 'st-from-index', 'st-index-hint', 'i-layers'],
      ...['stage-chain', 'stages-panel', 'stages-title', 'stage-count', 'stage-tree'],
      ...['pending-stop', 'search-bar', 'lines', 'i-search', 'i-schema', 'i-dots'],
    ];
    expect(ids.toSorted()).toEqual([...wanted, ...added].toSorted());
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of LATER) expect(ids).not.toContain(id);
    expect(document.getElementById('empty-command')).toMatchObject({ tagName: 'CODE', textContent: '' });
    expect(document.body.textContent).not.toMatch(/preview/i);
  });

  it('nothing but the bar is between the top bar and the records', () => {
    buildLayout(document.body);
    const shown = [...(document.getElementById('content')?.children ?? [])]
      .filter((element) => !(element as HTMLElement).hidden)
      .map(({ id }) => id);
    // The lines are empty, or hidden themselves.
    expect(shown).toEqual(['search-bar', 'lines', 'viewport']);
    expect(document.getElementById('lines')?.childElementCount).toBe(0);
    expect(document.getElementById('st-filter')).toMatchObject({ hidden: true });
  });

  it('the elements of sessions and indexes wait', () => {
    buildLayout(document.body);
    for (const id of ['session-button', 'go-on', 'st-from-index', 'st-index-hint', 'drawer']) {
      expect(document.getElementById(id), id).toMatchObject({ hidden: true });
    }
    const button = document.getElementById('session-button');
    expect(button?.previousElementSibling?.className).toBe('wordmark');
    expect(button?.nextElementSibling?.className).toBe('vr');
    expect([button?.getAttribute('aria-haspopup'), button?.getAttribute('aria-expanded')]).toEqual([
      'menu',
      'false',
    ]);
  });

  it('the elements of stages wait', () => {
    buildLayout(document.body);
    const at = (id: string) => document.getElementById(id) as HTMLElement;
    for (const id of ['stage-chain', 'stages-panel']) expect(at(id), id).toMatchObject({ hidden: true });
    const chain = at('stage-chain');
    expect([chain.tagName, chain.getAttribute('aria-label')]).toEqual(['NAV', layout.stages]);
    expect(chain.previousElementSibling?.id).toBe('search-bar');
    expect(at('stages-panel').nextElementSibling?.classList.contains('fields-head')).toBe(true);
    const tree = at('stage-tree');
    expect([tree.getAttribute('role'), tree.getAttribute('aria-labelledby')]).toEqual([
      'tree',
      'stages-title',
    ]);
  });

  it('the page has the parts for editing', () => {
    buildLayout(document.body);
    const at = (id: string) => document.getElementById(id) as HTMLElement;
    const bar = at('pending');
    expect(bar.hidden).toBe(true);
    expect(['role', 'aria-label'].map((name) => bar.getAttribute(name))).toEqual(['group', pending.bar]);
    // Below the records, at the end of what is beside the sidebar.
    expect(bar.previousElementSibling).toBe(at('viewport'));
    expect(at('content').lastElementChild).toBe(bar);
    expect(at('pending-text').getAttribute('role')).toBe('status');
    expect(at('pending-text').textContent).toBe('');
    const buttons = [...bar.querySelectorAll('button')];
    expect(buttons.map(({ id, textContent, hidden }) => [id, textContent?.trim(), hidden])).toEqual([
      ['pending-review', pending.changes, false],
      ['pending-undo', pending.undo, false],
      ['pending-redo', pending.redo, false],
      ['pending-discard', pending.discardAll, false],
      ['pending-stop', pending.stopSaving, true],
      ['pending-save', pending.save, false],
    ]);
    // The key is that of the system: package i writes it.
    expect(at('pending-save').querySelector('kbd')?.textContent).toBe('');
    expect(at('pending-progress').hidden).toBe(true);
  });

  it('a text in the markup is escaped', () => {
    const words = `<img src=x onerror="alert(1)"> & 'more' &lt;`;
    const holder = document.createElement('div');
    const html = inMarkup(data(words));
    holder.innerHTML = `<p title="${html}">${html}</p>`;
    expect(holder.children).toHaveLength(1);
    expect(holder.querySelector('p')).toMatchObject({ title: words, textContent: words });
    expect(holder.querySelector('p')?.childElementCount).toBe(0);
  });

  it('the page has its landmarks', () => {
    buildLayout(document.body);
    const mains = [...document.querySelectorAll<HTMLElement>('main')];
    expect(mains.map(({ id }) => id)).toEqual(['content', 'empty']);
    const shown = () => mains.filter(({ hidden }) => !hidden).map(({ id }) => id);
    expect(shown()).toEqual(['content']);
    // As the top bar does it without a file: `no file is open` in `topbar.test.ts`.
    for (const main of mains) main.hidden = !main.hidden;
    expect(shown()).toEqual(['empty']);
    const headings = [...document.querySelectorAll('h1')];
    expect(headings.map(({ textContent, className }) => [textContent, className])).toEqual([
      ['bigjson', 'said'],
    ]);
    expect(headings[0]?.closest('main, [hidden]')).toBeNull(); // so it is there with a file and without
    expect(document.querySelector('.wordmark')?.getAttribute('aria-hidden')).toBe('true');
  });

  it('names hold what is seen', () => {
    buildLayout(document.body);
    const named = [...document.querySelectorAll('[aria-label]')].filter((element) =>
      element.matches('button, a, input'),
    );
    expect(named.length).toBeGreaterThan(3);
    for (const element of named) {
      expect(element.getAttribute('aria-label')).toContain(element.textContent?.trim());
    }
  });

  it('has no style attribute and no script', () => {
    buildLayout(document.body);
    expect(document.body.querySelectorAll('[style], script, style')).toHaveLength(0);
  });
});

it('the tag for the theme is there once', () => {
  expect(page.split('<html lang="en">')).toHaveLength(2);
});

it('both pages link the nineteen style sheets, in the same order', () => {
  const names = [
    'tokens',
    'layout',
    'data',
    'panels',
    'filelist',
    'filter',
    'stages',
    'sessions',
    'indexes',
    'export',
    'editing',
    'recordeditor',
    'pending',
    'bulkedit',
    'popup',
    'tree',
    'lists',
    'bar',
    'layers',
  ];
  const sheets = names.map((name) => `/src/styles/${name}.css`);
  for (const html of [page, demoPage]) {
    expect([...html.matchAll(/<link rel="stylesheet" href="([^"]+)">/g)].map(([, href]) => href)).toEqual(
      sheets,
    );
  }
});

it('`h` sets properties, attributes and texts, and makes no HTML out of a text', () => {
  const onclick = vi.fn();
  const text = '<img src=x onerror=alert(1)>';
  const button = h(
    'button.btn.primary',
    { onclick, disabled: false, 'aria-label': text, title: null },
    text,
    null,
  );
  button.click();
  expect(onclick).toHaveBeenCalledOnce();
  expect([button.className, button.getAttribute('aria-label')]).toEqual(['btn primary', text]);
  expect([button.childElementCount, button.textContent]).toEqual([0, text]);
  expect(button.hasAttribute('title')).toBe(false);
});

it('every way leads to its place', () => {
  const open = {
    ...{ sessions: vi.fn(), indexes: vi.fn(), storage: vi.fn(), saveAs: vi.fn(), add: vi.fn() },
    ...{
      next: vi.fn(),
      tree: vi.fn(),
      save: vi.fn(),
      undo: vi.fn(),
      redo: vi.fn(),
      commit: vi.fn(),
      saveFileAs: vi.fn(),
      exports: vi.fn(),
      bulk: vi.fn(),
      filter: vi.fn(),
    },
  };
  const attachEditors = vi.fn();
  const session = { stages: { next: open.next }, attachEditors, on: vi.fn() } as unknown as Session;
  const mounts = {
    ...{ mountTopbar, mountSidebar, mountStatusBar, mountStorage, mountSessions, mountIndexes },
    ...{ mountStageBar, mountStagesPanel, mountExport, mountBulkEdit, mountSaveAs, mountPending },
    ...{ mountRecordEditor, mountEditing, mountBanners, mountFilterPopup, mountSearchBar, mountViewMenu },
  };
  const early: string[] = [];
  vi.mocked(mountStorage).mockImplementation(() => {
    early.push('storage');
    return { open: open.storage };
  });
  vi.mocked(mountSessions).mockImplementation(() => {
    early.push('sessions');
    return { open: open.sessions, saveAs: open.saveAs };
  });
  vi.mocked(mountIndexes).mockImplementation(() => {
    early.push('indexes');
    return { open: open.indexes, add: open.add };
  });
  vi.mocked(mountStagesPanel).mockImplementation(() => ({ focus: open.tree }));
  vi.mocked(mountExport).mockImplementation(() => ({ open: open.exports }));
  vi.mocked(mountBulkEdit).mockImplementation(() => ({ open: open.bulk }));
  const popup = { isOpen: false, open: open.filter, close: () => {} };
  vi.mocked(mountFilterPopup).mockImplementation(() => popup);
  vi.mocked(mountSaveAs).mockImplementation(() => ({ open: open.saveFileAs }));
  vi.mocked(mountPending).mockImplementation(() => ({ save: open.save, undo: open.undo, redo: open.redo }));
  const editing = { commit: open.commit } as unknown as Editing;
  vi.mocked(mountEditing).mockImplementation(() => editing);
  // The top bar is still the first one, before what it opens is there.
  vi.mocked(mountTopbar).mockImplementation(() => {
    expect(early).toEqual([]);
  });
  mountPanels(session);
  for (const [name, mount] of Object.entries(mounts)) expect(mount, name).toHaveBeenCalledOnce();

  /** What the second argument of a mount leads to. */
  const leads = (mount: unknown, name: string, ...given: unknown[]) => {
    for (const one of Object.values(open)) one.mockClear();
    const to = vi.mocked(mount as (...all: unknown[]) => unknown).mock.calls[0]?.[1];
    (to as Record<string, (...all: unknown[]) => void>)[name]?.(...given);
    return Object.entries(open).flatMap(([key, { mock }]) => mock.calls.map((call) => [key, ...call]));
  };
  expect(leads(mountTopbar, 'openSessions')).toEqual([['sessions']]);
  expect(leads(mountSidebar, 'openIndexes')).toEqual([['indexes']]);
  expect(leads(mountSidebar, 'openFilter', 'level')).toEqual([['filter', { field: 'level' }]]);
  expect(leads(mountHelp, 'openFilter')).toEqual([['filter', {}]]);
  expect(leads(mountViewMenu, 'exportRecords')).toEqual([['exports']]);
  expect(leads(mountViewMenu, 'bulkEdit', 'rename')).toEqual([['bulk', 'rename']]);
  expect(mountSearchBar).toHaveBeenCalledWith(session, popup);
  expect(leads(mountStatusBar, 'openIndexes')).toEqual([['indexes']]);
  expect(leads(mountStatusBar, 'addIndexes', ['level'])).toEqual([['add', ['level']]]);
  expect(leads(mountSessions, 'openStorage')).toEqual([['storage']]);
  expect(leads(mountIndexes, 'openStorage')).toEqual([['storage']]);
  expect(leads(mountIndexes, 'saveAs')).toEqual([['saveAs']]);
  expect(vi.mocked(mountIndexes).mock.calls[0]?.[1].drawers).toBe('the drawers');
  expect(leads(mountHelp, 'openSessions')).toEqual([['sessions']]);
  expect(leads(mountHelp, 'openIndexes')).toEqual([['indexes']]);
  expect(leads(mountHelp, 'nextStage')).toEqual([['next']]);
  expect(leads(mountHelp, 'focusStages')).toEqual([['tree']]);
  for (const name of ['save', 'undo', 'redo']) expect(leads(mountHelp, name)).toEqual([[name]]);
  expect(leads(mountPending, 'commit')).toEqual([['commit']]);
  expect(leads(mountPending, 'saveAs', 'why')).toEqual([['saveFileAs', undefined, 'why']]);
  // The save of a file can fail when another one is on the screen.
  const file = { info: { id: 2 } };
  expect(leads(mountPending, 'saveAs', 'why', file)).toEqual([['saveFileAs', file, 'why']]);

  // The editors know each other, and the session knows both.
  const editor = 'the editor';
  expect(mountEditing).toHaveBeenCalledWith(session, editor);
  expect(attachEditors).toHaveBeenCalledExactlyOnceWith({ editing, editor });
  expect(vi.mocked(mountHelp).mock.calls[0]?.[1].editing).toBe(editing);
  expect(vi.mocked(mountPending).mock.calls[0]?.[1].drawers).toBe('the drawers');
  for (const one of Object.values(open)) one.mockClear();
  vi.mocked(mountBanners).mock.calls[0]?.[1]('why');
  expect(open.saveFileAs).toHaveBeenCalledExactlyOnceWith(undefined, 'why');
});
