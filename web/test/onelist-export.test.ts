// @vitest-environment happy-dom
// An export writes one file. While several are in view the menu does not offer it.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { mountExport } from '../src/bulk.ts';
import { mountDataView } from '../src/dataview.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { FileTab } from '../src/files.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import { Session } from '../src/session.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

let session: Session;
let backend: TestBackend;
beforeEach(async () => {
  giveSizes();
  document.body.replaceChildren();
  const samples = ['a', 'b'].map((name) => ({
    ...fileOf([0, 1, 2].map((n) => `{"f":"${name}","n":${n}}`)),
    name: `${name}.jsonl`,
  }));
  backend = new TestBackend(new DemoServer({ samples, sessions: [] }));
  buildLayout(document.body);
  session = new Session(testClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  await session.start();
  await settle();
});
afterEach(() => {
  closePages();
  session.client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const viewed = () => $('viewport').querySelectorAll('.flow .row').length;
async function show(...at: number[]): Promise<void> {
  const files = at.map((one) => (session.files[one] as FileTab).info.id);
  session.choose({ files, before: null, last: null });
  await until(() => viewed() === 3 * at.length, 'the rows of the files');
  await settle();
}
/** The entry of the menu, which stays open. */
function exportEntry(): HTMLElement {
  if (!document.querySelector('.view-menu')) $('view-menu').click();
  return document.querySelector('.view-menu [role="menuitem"]') as HTMLElement;
}
/** What the menu shows, and whether its first child is a line. */
const entries = () =>
  [...(document.querySelector('.view-menu')?.children ?? [])]
    .filter((it) => !(it as HTMLElement).hidden)
    .map((it) => (it.tagName === 'HR' ? '-' : (it.textContent ?? '')));
const dialog = () => document.querySelector('dialog[open]');
const asked = () => backend.sent.filter(({ op }) => op === 'export.preview' || op === 'export');

it('an export waits until one file is in view', async () => {
  await show(0, 1);
  const LEFT = ['Expand levels123All', 'Collapse all', '-', 'Colors', 'Wrap long lines'];
  expect(exportEntry().hidden).toBe(true);
  // No line is left behind either.
  expect(entries()).toEqual(LEFT);
  exportEntry().click();
  expect(dialog()).toBeNull();
  // Nor with a filter, whose count is that of all of them; and by no other way.
  await session.setFilter('n > 0');
  await until(() => viewed() === 4, 'the matches');
  await settle();
  expect(entries()).toEqual(LEFT);
  // The arrows go past what is not there.
  const menu = document.querySelector('.view-menu') as HTMLElement;
  menu.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true }));
  expect(document.activeElement?.textContent).toBe('1');
  mountExport(session).open();
  expect(dialog()).toBeNull();
  expect(asked()).toEqual([]);

  // The open menu follows the choice.
  session.choose({ files: [(session.files[1] as FileTab).info.id], before: null, last: null });
  await until(() => viewed() === 2 && Boolean(session.place?.count?.done), 'the matches of one file');
  await settle();
  expect(exportEntry().hasAttribute('aria-disabled')).toBe(false);
  expect(entries().slice(0, 3)).toEqual([viewBar.exportRecords(2), viewBar.bulkEditRecords(2), '-']);
  expect(exportEntry().querySelector('.text')?.textContent).toBe(viewBar.exportRecords(2));
  exportEntry().click();
  expect(dialog()).not.toBeNull();
});

it('an open dialog never goes on to another file', async () => {
  await show(0);
  exportEntry().click();
  await until(() => asked().length === 1, 'the preview');
  await settle();
  const name = dialog()?.querySelector<HTMLInputElement>('.write-to')?.value;
  expect(name).toContain('a.');
  await show(1, 0);
  await settle();
  expect(dialog()).toBeNull();
  expect(asked()).toHaveLength(1);
});
