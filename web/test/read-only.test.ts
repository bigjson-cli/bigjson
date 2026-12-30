// @vitest-environment happy-dom
// With `--read-only` the page shows nothing of editing. Every message of editing is
// marked, the whole page is walked, and the screen is looked at for marks after each step. The
// same walk without the option finds them, so it looks where they are.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import { Session } from '../src/session.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { closePages, press } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

/** Puts `⟦area.name⟧` before what a message says. */
const marked = vi.hoisted(
  () =>
    (area: string, texts: Record<string, unknown>, isIn: (name: string) => boolean = () => true) =>
      Object.fromEntries(
        Object.entries(texts).map(([name, text]) => {
          if (!isIn(name)) return [name, text];
          const mark = `⟦${area}.${name}⟧`;
          if (typeof text !== 'function') return [name, mark + text];
          return [name, (...values: unknown[]) => mark + text(...values)];
        }),
      ),
);
vi.mock('../src/texts/editing.ts', async (real) => marked('editing', await real()));
vi.mock('../src/texts/record_editor.ts', async (real) => marked('record_editor', await real()));
vi.mock('../src/texts/bulk_edit.ts', async (real) => marked('bulk_edit', await real()));
vi.mock('../src/texts/view_bar.ts', async (real) =>
  marked('view_bar', await real(), (name) => name.startsWith('bulkEdit')),
);
// Not those of exports and of the dialog that opens files.
vi.mock('../src/texts/saving.ts', async (real) =>
  marked('saving', await real(), (name) => name !== 'targetIsOpen'),
);
vi.mock('../src/texts/pending.ts', async (real) =>
  marked('pending', await real(), (name) => name !== 'path' && name !== 'replace'),
);
// Of dropped files only what speaks of changes.
vi.mock('../src/texts/dropping.ts', async (real) =>
  marked('dropping', await real(), (name) => name === 'copyNote'),
);
vi.mock('../src/texts/help_dialog.ts', async (real) => {
  const keys = ['edit', 'editCurrent', 'editValue', 'doubleClick', 'applyValue', 'leaveValue'];
  return marked('help_dialog', await real(), (name) =>
    [...keys, 'applyRecord', 'leaveRecord'].includes(name),
  );
});

const open: Session[] = [];
afterEach(() => {
  closePages();
  for (const { client } of open.splice(0)) client.close();
});

const TEXTS = Array.from({ length: 30 }, (_, n) => `{"n":${n},"user":{"id":7}}`);

/** What a person sees or hears of the page: not what stands in something hidden. */
function onScreen(): string {
  const said: string[] = [];
  const look = (element: Element) => {
    if (element.matches('[hidden], script, style, dialog:not([open])')) return;
    for (const name of ['title', 'aria-label', 'placeholder', 'data-title']) {
      said.push(element.getAttribute(name) ?? '');
    }
    if (element instanceof HTMLInputElement) said.push(element.value);
    for (const child of element.childNodes) {
      if (child instanceof Element) look(child);
      else said.push(child.textContent ?? '');
    }
  };
  look(document.body);
  return said.join('\n');
}

async function show(readOnly: boolean) {
  giveSizes();
  document.body.replaceChildren();
  const backend = new TestBackend(new DemoServer({ samples: [fileOf(TEXTS)], sessions: [] }));
  const { connect } = backend;
  backend.connect = () => {
    const transport = connect.call(backend);
    const { onMessage } = transport;
    transport.onMessage = (listener) =>
      onMessage.call(transport, (message) =>
        listener('limits' in message ? { ...message, readOnly } : message),
      );
    return transport;
  };
  buildLayout(document.body);
  const session = new Session(testClient(backend));
  open.push(session);
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  /** All that was on the screen or was told, step by step. */
  const seen: string[] = [];
  session.on('notice', () => seen.push(session.notice ?? ''));
  await session.start();
  const viewport = $('viewport');
  const rows = () => [...viewport.querySelectorAll<HTMLElement>('.flow .row')];
  await until(() => rows().length > 0, 'the rows');
  await settle();
  const look = async () => {
    await settle();
    seen.push(onScreen());
  };
  const click = async (element: Element | null | undefined) => {
    (element as HTMLElement | null | undefined)?.click();
    await look();
  };
  const key = async (name: string, init: KeyboardEventInit = {}, target: Element = viewport) => {
    target.dispatchEvent(
      new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init }),
    );
    await look();
  };
  const leave = async () => {
    for (const dialog of document.querySelectorAll('dialog')) dialog.close();
    press('Escape');
    await look();
  };
  return { backend, session, viewport, rows, seen, look, click, key, leave };
}

const items = () => [...document.querySelectorAll<HTMLButtonElement>('.popover button')];

async function walk(readOnly: boolean) {
  const page = await show(readOnly);
  const { click, key, leave, rows, viewport } = page;
  await page.look();

  // The actions of a row, and its menu.
  viewport.focus();
  await key('ArrowDown');
  await click(rows()[0]);
  await click(document.querySelector('.row-actions [aria-label="More"]'));
  const menu = items().map((item) => item.textContent ?? '');
  await leave();

  // A double-click on a value, and `Enter`.
  const value = () => rows()[0]?.querySelector<HTMLElement>(`[data-path='["n"]']`);
  value()?.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true }));
  await page.look();
  await leave();
  viewport.focus();
  await key('ArrowDown');
  await key('Enter');
  await leave();

  // The keys.
  for (const [name, shiftKey] of [
    ['s', false],
    ['z', false],
    ['z', true],
    ['y', false],
  ] as const) {
    await key(name, { ctrlKey: true, shiftKey });
  }
  await key('?');
  const help = document.querySelector('dialog[open]')?.textContent ?? '';
  await leave();

  // The bulk menu and its dialogs.
  await page.session.setFilter('n >= 0');
  await until(() => page.session.place?.count?.done === true, 'the count');
  await page.look();
  const entry = (words: string) => items().find((one) => one.textContent?.includes(words));
  await click($('view-menu'));
  const isBulkShown = entry('Bulk edit')?.hidden === false;
  await leave();
  if (isBulkShown) {
    for (let at = 0; at < 4; at++) {
      await click($('view-menu'));
      await click(entry('Bulk edit'));
      await click(document.querySelectorAll('.menu-inside button')[at]);
      await leave();
    }
  }

  // The export, with all of its fields.
  await click($('view-menu'));
  await click(entry('Export'));
  await leave();

  // A file that is dropped and not found on the disk.
  const dropped = new Event('drop', { bubbles: true, cancelable: true });
  const files = [new File(['{}'], 'elsewhere.jsonl', { lastModified: 1 })];
  Object.defineProperty(dropped, 'dataTransfer', { value: { types: ['Files'], files } });
  window.dispatchEvent(dropped);
  await until(() => document.querySelector('dialog.dropped input') !== null, 'the field for the path');
  await page.look();
  await leave();

  const written = ['change.add', 'change.undo', 'change.redo', 'change.discard', 'save', 'save.as'] as const;
  const asked = written.filter((op) => page.backend.requests(op).length > 0);
  return { ...page, menu, help, isBulkShown, asked, said: page.seen.join('\n') };
}

describe('with `--read-only`', () => {
  it('shows no word of it, in no menu, dialog, key or list of keys', async () => {
    const page = await walk(true);
    expect(page.said.match(/⟦[^⟧]*⟧/g)).toBeNull();
    expect(page.said).not.toContain('--read-only');
    expect(page.isBulkShown).toBe(false);
    expect(page.asked).toEqual([]);
    expect(page.help).not.toBe('');
  });

  it('takes `Ctrl S` from the browser all the same', async () => {
    const page = await show(true);
    const event = new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true });
    page.viewport.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it('has no bar, no dot and no `Restore` for what another tab has changed', async () => {
    const page = await show(true);
    const other = connect(page.backend.server);
    const file = page.session.active?.info.id ?? 0;
    const id = page.session.view.lineAt(page.rows()[0] as Element)?.id ?? '';
    await other.ask('change.add', { file, change: { kind: 'delete', container: [], id } });
    await until(() => page.session.active?.pending.count === 1, 'the change');
    await settle();
    page.viewport.focus();
    await page.key('ArrowDown');
    await page.click(page.rows()[0]);
    const actions = document.querySelector('.row-actions:not([hidden])');
    expect(actions).not.toBeNull();
    expect(actions?.querySelector<HTMLElement>('.restore')?.hidden).toBe(true);
    expect($('pending').hidden).toBe(true);
    expect(
      [...document.querySelectorAll<HTMLElement>('#files .file .changed')].map((dot) => dot.hidden),
    ).toEqual([true]);
    other.transport.close();
  });

  it('without it the same walk finds them', async () => {
    const page = await walk(false);
    const found = new Set(page.said.match(/⟦[^⟧]*⟧/g));
    for (const name of [
      'editing.edit',
      'editing.editRecord',
      'editing.deleteRecord',
      'editing.newValue',
      'view_bar.bulkEdit',
      'view_bar.bulkEditRecords',
      'bulk_edit.setTitle',
      'bulk_edit.deleteTitle',
      'help_dialog.edit',
      'help_dialog.editValue',
      'pending.save',
      'dropping.copyNote',
    ]) {
      expect(found).toContain(`⟦${name}⟧`);
    }
    expect(page.isBulkShown).toBe(true);
  });
});
