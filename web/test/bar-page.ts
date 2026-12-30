// The bar and its menu on the demo server, without the rest of the page: until the old bars are
// gone, the page has no place for them.
import type { BarPlace, BarSession } from '../src/barseam.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import { h } from '../src/dom.ts';
import { resetLayers } from '../src/layers.ts';
import { mountSearchBar } from '../src/searchbar.ts';
import { Session } from '../src/session.ts';
import type { MenuActions } from '../src/viewmenu.ts';
import { mountViewMenu } from '../src/viewmenu.ts';
import { TestBackend, testClient, until } from './backend.ts';

const sessions: Session[] = [];

/** Stands in for the popup: it only notes what is asked of it. */
export class FakePopup {
  isOpen = false;
  readonly opened: ({ field?: string } | undefined)[] = [];
  readonly #session: BarSession;
  constructor(session: BarSession) {
    this.#session = session;
  }
  open(options?: { field?: string }): void {
    this.opened.push(options);
    this.isOpen = true;
    this.#session.emit('filter');
  }
  close(): void {
    this.isOpen = false;
    this.#session.emit('filter');
  }
}

export interface BarPage {
  backend: TestBackend;
  session: BarSession;
  popup: FakePopup;
  /** What the menu has asked for. */
  asked: string[];
}

/** Until the session has a search, it only keeps what was typed for each list. */
function searching(session: Session): BarSession {
  return Object.assign(session, {
    async setSearch(this: Session, search: string): Promise<boolean> {
      const place: BarPlace | null = this.place;
      if (place) Object.assign(place, { search });
      this.emit('filter');
      return place !== null;
    },
  });
}

export async function openBar(
  options: DemoOptions = {},
  prepare: (backend: TestBackend) => void = () => {},
): Promise<BarPage> {
  const viewport = h('div', { id: 'viewport', tabIndex: 0 });
  document.body.replaceChildren(h('div', { id: 'search-bar' }), h('div', { id: 'lines' }), viewport);
  const backend = new TestBackend(new DemoServer(options));
  prepare(backend);
  const session = searching(new Session(testClient(backend)));
  sessions.push(session);
  session.attach({
    show: () => {},
    update: (change) => change(),
    goTo: () => {},
    focus: () => viewport.focus(),
    top: null,
    waiting: false,
    nothing: null,
    lineAt: () => null,
    elementOf: () => null,
    flash: () => {},
  });
  const popup = new FakePopup(session);
  const asked: string[] = [];
  const actions: MenuActions = {
    exportRecords: () => asked.push('export'),
    bulkEdit: (what) => asked.push(what),
  };
  mountSearchBar(session, popup);
  mountViewMenu(session, actions);
  await session.start();
  await viewOf(session);
  return { backend, session, popup, asked };
}

/** Waits until the view of the place on the screen is there. */
export const viewOf = (session: Session): Promise<void> =>
  until(() => Boolean(session.place?.windows) && session.place?.applying === null, 'the view');

/** Applies a filter and waits until its count is done. */
export async function filterBy(session: Session, text: string): Promise<void> {
  if (!(await session.setFilter(text))) throw new Error(`The filter was not applied: ${text}`);
  await until(() => Boolean(session.place?.count?.done), 'the count');
}

export function closeBars(): void {
  resetLayers();
  for (const { client } of sessions.splice(0)) client.close();
}
