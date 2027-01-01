// The page with the panels on the demo server, for the tests of the panels. The
// data view is a stand-in that a test can fill.
import { vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import { closePopover, resetLayers } from '../src/layers.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
// biome-ignore lint/suspicious/noShadowRestrictedNames: the plan of phase 1 fixes this name.
import { type DataView, Session } from '../src/session.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { fileOf } from './view.ts';

const sessions: Session[] = [];

export interface Page {
  backend: TestBackend;
  session: Session;
  view: DataView;
}

export async function openPage(
  options: DemoOptions = {},
  prepare: (backend: TestBackend) => void = () => {},
  view: Partial<DataView> = {},
  beforeStart: (session: Session) => void = () => {},
): Promise<Page> {
  document.body.replaceChildren();
  delete document.documentElement.dataset.theme;
  buildLayout(document.body);
  const backend = new TestBackend(new DemoServer(options));
  prepare(backend);
  const session = new Session(testClient(backend));
  sessions.push(session);
  const full: DataView = {
    show: () => {},
    update: (change) => change(),
    goTo: () => {},
    focus: () => $('viewport').focus(),
    top: null,
    waiting: false,
    nothing: null,
    lineAt: () => null,
    elementOf: () => null,
    flash: () => {},
    ...view,
  };
  session.attach(full);
  mountPanels(session);
  beforeStart(session);
  await session.start();
  if (session.place) await until(() => Boolean(session.place?.windows || session.place?.failed), 'the view');
  return { backend, session, view: full };
}

export function closePages(): void {
  resetLayers();
  for (const { client } of sessions.splice(0)) client.close();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
}

/** The element by its id, as text. */
export const text = (id: string): string => $(id).textContent ?? '';

/** A button by its text or its label, inside an element. */
export function button(name: string, within: ParentNode = document.body): HTMLButtonElement {
  const found = [...within.querySelectorAll('button')].find(
    (b) => b.getAttribute('aria-label') === name || b.textContent?.trim() === name,
  );
  if (!found) throw new Error(`There is no button ${name}.`);
  return found;
}

export const press = (key: string, target: EventTarget = document.activeElement ?? document.body) =>
  target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));

export function setWidth(width: number): void {
  (window as unknown as { happyDOM: { setViewport(size: { width: number }): void } }).happyDOM.setViewport({
    width,
  });
}

/** An entry of the menu of the view by the words with which it begins. It opens the menu first. */
export function menuEntry(name: string): HTMLButtonElement {
  if (!document.querySelector('.view-menu')) $('view-menu').click();
  const entries = [...document.querySelectorAll<HTMLButtonElement>('.view-menu button')];
  const found = entries.find((it) => !it.closest('[hidden]') && it.textContent?.startsWith(name));
  if (!found) throw new Error(`The menu has no entry ${name}.`);
  return found;
}

/** Whether an entry of the menu can be used. The menu is closed again. */
export function canUse(name: string): boolean {
  const isOn = menuEntry(name).getAttribute('aria-disabled') !== 'true';
  closePopover();
  return isOn;
}

/** So many files that the list has `Find a file`, and with it a button that closes several. */
export const crowd: readonly SampleFile[] = Array.from({ length: 21 }, (_, n) => ({
  ...fileOf(['{"z":1}']),
  name: `z-${n}.txt`,
}));

/** Closes all files with this in their names, as `Close N files` does. */
export function closeFound(text: string): void {
  const search = $('file-search') as HTMLInputElement;
  search.value = text;
  search.dispatchEvent(new Event('input'));
  $('close-listed').click();
}
