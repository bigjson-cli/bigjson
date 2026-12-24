// @vitest-environment happy-dom
// The dialog `Storage`. Everything runs twice: with the messages of an answer in the turn
// of the request, and each in a turn of its own, as over a WebSocket.
import { afterEach, describe, expect, it } from 'vitest';
import type { DemoOptions } from '../src/demo/server.ts';
import { DEMO_SESSIONS, type DemoSession } from '../src/demo/sessions.ts';
import { $ } from '../src/dom.ts';
import type { StorageGetAnswer } from '../src/protocol/index.ts';
import { failure, type TestBackend, until } from './backend.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage, press } from './panels-page.ts';

afterEach(closePages);

const api: DemoSession = { ...(DEMO_SESSIONS[0] as DemoSession), state: 'open' };
const three = () => ({ sessions: [api, ...DEMO_SESSIONS.slice(1)] });
const answer: StorageGetAnswer = {
  folder: '~/.local/share/bigjson',
  cache: 310e6,
  copies: 12e6,
  unused: 96e6,
  fieldIndexes: 1.2e9,
  fieldIndexesMax: 50e9,
  sessions: [
    {
      id: 'm',
      name: 'march import',
      state: 'free',
      usedAt: 0,
      recordIndexes: 0,
      fieldIndexes: 96e6,
      copies: 0,
    },
    {
      id: 'o',
      name: 'old audit',
      state: 'elsewhere',
      usedAt: 0,
      recordIndexes: 0,
      fieldIndexes: 0,
      copies: 4e6,
    },
    {
      id: 'a',
      name: 'api errors',
      state: 'open',
      usedAt: 0,
      recordIndexes: 0,
      fieldIndexes: 1.2e9,
      copies: 0,
    },
  ],
};

const dialog = (at = -1) => [...document.querySelectorAll('dialog')].at(at) as HTMLDialogElement | undefined;
const title = () => dialog()?.querySelector('h2')?.textContent;
const body = () => dialog(0)?.querySelector('.storage') as HTMLElement;
const stored = () => [...(body()?.querySelectorAll<HTMLElement>('.stored') ?? [])];
const parts = (row: HTMLElement) =>
  ['name', 'state', 'indexes', 'copies'].map((part) => row.querySelector(`.${part}`)?.textContent ?? '');
const outside = () =>
  [...(body()?.querySelectorAll<HTMLElement>('.outside > *') ?? [])].map((cell) => cell.textContent);
const clear = (at: number) =>
  [...body().querySelectorAll<HTMLButtonElement>('.outside button')][at] as HTMLButtonElement;
const complaint = () => {
  const error = dialog(0)?.querySelector('.dialog-error') as HTMLElement | null;
  return error && !error.hidden ? error.textContent : null;
};
const items = () => [...document.querySelectorAll<HTMLButtonElement>('.popover [role="menuitem"]')];
const item = (label: string) =>
  items().find((one) => one.querySelector('.text')?.textContent === label) as HTMLButtonElement;
const toasts = () => document.querySelector('.toast')?.textContent ?? '';
const primary = () => dialog()?.querySelector('footer .primary') as HTMLButtonElement;

describe.each([
  ['the events in the turn of their answer', false],
  ['each message in a turn of its own', true],
])('%s', (_, inTurns) => {
  const open = async (more: DemoOptions = {}, prepare: (backend: TestBackend) => void = () => {}) => {
    const page = await openPage(more, (backend) => {
      backend.inTurns = inTurns;
      prepare(backend);
    });
    await settle();
    return page;
  };
  const openStorage = async () => {
    $('session-button').click();
    await until(() => items().length > 0, 'the menu');
    item('Storage…').click();
    await until(() => dialog()?.getAttribute('aria-label') === 'Storage', 'the dialog');
  };
  const shown = async () => {
    await openStorage();
    await until(() => stored().length > 0, 'the sizes');
  };
  const fixed = (backend: TestBackend) => {
    backend.reply = ({ op }) => (op === 'storage.get' ? answer : undefined);
  };

  it('waits for the sizes', async () => {
    const { backend } = await open(three(), (b) => {
      b.reply = ({ op }) => (op === 'storage.get' ? 'hold' : undefined);
    });
    await openStorage();
    expect(body().textContent).toContain('Adding up…');
    expect(stored()).toHaveLength(0);
    backend.release();
    await until(() => stored().length === 3, 'the sizes');
    expect(body().querySelector('.form-note')?.hasAttribute('hidden')).toBe(true);
  });

  it('the figures of all parts', async () => {
    await open(three(), fixed);
    await shown();
    // The largest first.
    expect(stored().map(parts)).toEqual([
      ['api errors', 'open', 'indexes 1.2 GB', 'copies –'],
      ['march import', '', 'indexes 96.0 MB', 'copies –'],
      ['old audit', 'open elsewhere', 'indexes –', 'copies 4.0 MB'],
    ]);
    expect(body().querySelector('h3')?.textContent).toBe('Sessions1.3 GB');
    expect(outside()).toEqual([
      'Indexes not used for 30 days',
      '96.0 MB',
      'Clear',
      'Index cache of files without a session',
      '310 MB',
      'Clear',
      'Copies outside of sessions',
      '12.0 MB',
      'Clear',
    ]);
    expect(body().textContent).toContain('Indexes on fields: 1.2 GB of 50.0 GB');
    expect(body().textContent).toContain('In ~/.local/share/bigjson');
    // The open session has nothing that could be done with it here.
    expect(stored()[0]?.querySelector('.more')?.hasAttribute('hidden')).toBe(true);
    (stored()[1] as HTMLElement).querySelector<HTMLElement>('.more')?.click();
    expect(items().map((one) => one.querySelector('.text')?.textContent)).toEqual(['Open', 'Delete…']);
  });

  it('clearing tells what it freed', async () => {
    const { backend } = await open(three());
    await shown();
    const cache = () => outside()[4];
    expect(cache()).toBe('310 MB');
    backend.reply = ({ op }) => (op === 'storage.clear' ? 'hold' : undefined);
    clear(1).click();
    expect([clear(1).textContent, clear(1).disabled]).toEqual(['Clearing…', true]);
    backend.release();
    await until(() => cache() === '0 B', 'the row');
    expect(toasts()).toBe('Freed 310 MB');
    expect([clear(1).textContent, clear(1).disabled]).toEqual(['Clear', true]);
    // Without a question.
    expect(dialog()?.getAttribute('aria-label')).toBe('Storage');
  });

  it('copies are asked about', async () => {
    const { backend } = await open(three());
    await shown();
    clear(2).click();
    expect(title()).toBe('Delete the copies (12.0 MB)?');
    expect(dialog()?.textContent).toContain(
      'Copies of dropped files are deleted. Your own files stay as they are.',
    );
    button('Cancel', dialog() as HTMLElement).click();
    expect(backend.count('storage.clear')).toBe(0);
    clear(2).click();
    button('Delete', dialog() as HTMLElement).click();
    await until(() => toasts() === 'Freed 12.0 MB', 'the toast');
    expect(backend.requests('storage.clear')).toMatchObject([{ what: 'copies' }]);
    expect(outside()[7]).toBe('0 B');
  });

  it('nothing to clear is disabled', async () => {
    await open(three(), (backend) => {
      backend.reply = ({ op }) =>
        op === 'storage.get' ? { ...answer, cache: 0, copies: 0, unused: 0 } : undefined;
    });
    await shown();
    expect([0, 1, 2].map((at) => clear(at).disabled)).toEqual([true, true, true]);
  });

  it('a refused clearing and a lost connection leave nothing disabled', async () => {
    const { backend } = await open(three());
    await shown();
    backend.reply = ({ op }) =>
      op === 'storage.clear' ? failure('internal', 'It cannot be cleared.') : undefined;
    const reads = backend.count('storage.get');
    clear(1).click();
    await until(() => backend.count('storage.get') > reads, 'the sizes to be read again');
    await settle();
    // Still there after that answer.
    expect(complaint()).toBe('It cannot be cleared.');
    expect([clear(1).textContent, clear(1).disabled]).toEqual(['Clear', false]);
    backend.reply = ({ op }) => (op === 'storage.clear' ? 'hold' : undefined);
    clear(1).click();
    backend.lose();
    await until(() => clear(1).textContent === 'Clear', 'the end');
    expect(clear(1).disabled).toBe(false);
  });

  it('the reason of an action goes when the connection is back, or after a delete', async () => {
    const { backend } = await open(three());
    await shown();
    backend.reply = ({ op }) => (op === 'storage.clear' ? 'hold' : undefined);
    clear(1).click();
    backend.lose();
    await until(() => complaint() === 'The connection to bigjson was lost.', 'the reason');
    backend.reply = () => undefined;
    await until(() => complaint() === null, 'the reason to go');
    backend.reply = ({ op }) => (op === 'storage.clear' ? failure('internal', 'No.') : undefined);
    clear(1).click();
    await until(() => complaint() === 'No.', 'the reason');
    const row = stored().find((each) => parts(each)[0] === 'march import') as HTMLElement;
    row.querySelector<HTMLElement>('.more')?.click();
    item('Delete…').click();
    await until(() => title() === 'Delete march import?', 'the question');
    primary().click();
    await until(() => stored().length === 2 && complaint() === null, 'the list without it');
  });

  it('a size that cannot be read says so', async () => {
    const { backend } = await open(three(), (b) => {
      b.reply = ({ op }) => (op === 'storage.get' ? failure('internal', 'No.') : undefined);
    });
    await openStorage();
    await until(() => complaint() === 'No.', 'the reason');
    expect(body().querySelector('.form-note')?.hasAttribute('hidden')).toBe(true);
    backend.reply = () => undefined;
    backend.lose();
    await until(() => stored().length === 3, 'the sizes');
    expect(complaint()).toBeNull();
  });

  it('another tab changes what is there', async () => {
    const { session, backend } = await open(three());
    await shown();
    const first = stored()[0];
    const row = () => stored().find((each) => parts(each)[0] === 'march import') as HTMLElement;
    await session.client.request('session.rename', {
      session: answerIdOf(await session.sessions(), 'api errors'),
      name: 'renamed',
    });
    await until(() => stored().some((each) => parts(each)[0] === 'renamed'), 'the new name');
    expect(stored()).toContain(first);
    // A session that another tab deleted while its question was shown.
    (row().querySelector('.more') as HTMLElement).click();
    item('Delete…').click();
    await until(() => title() === 'Delete march import?', 'the question');
    await session.client.request('session.delete', {
      session: answerIdOf(await session.sessions(), 'march import'),
    });
    primary().click();
    await until(() => (dialog()?.textContent ?? '').includes('no such session'), 'the reason');
    expect(primary().disabled).toBe(false);
    expect(backend.count('session.delete')).toBe(2);
  });

  it('a session is opened and deleted from here', async () => {
    const { session, backend } = await open(three());
    await shown();
    const row = (name: string) => stored().find((each) => parts(each)[0] === name) as HTMLElement;
    (row('march import').querySelector('.more') as HTMLElement).click();
    item('Delete…').click();
    await until(() => title() === 'Delete march import?', 'the question');
    primary().click();
    await until(() => stored().length === 2, 'it to go');
    expect(backend.count('session.delete')).toBe(1);
    (row('old audit').querySelector('.more') as HTMLElement).click();
    expect(item('Open').disabled).toBe(true);
    press('Escape');
    await settle();
    expect(row('old audit').querySelector<HTMLElement>('.name')?.title).toBe('old audit');
    await session.openSession(null);
    await until(
      () => stored().length === 2 && !row('api errors').querySelector<HTMLElement>('.more')?.hidden,
      'the list',
    );
    (row('api errors').querySelector('.more') as HTMLElement).click();
    item('Open').click();
    await until(() => session.saved?.name === 'api errors', 'the session');
    expect(dialog()).toBeUndefined();
    expect(backend.requests('session.open').at(-1)?.session).not.toBeNull();
  });

  it('an older answer about the sizes does not take the place of a newer one', async () => {
    let sizes = 0;
    const { backend, session } = await open(three(), (b) => {
      b.reply = ({ op }) => {
        if (op !== 'storage.get') return undefined;
        sizes += 1;
        return { ...answer, cache: sizes * 1e6 };
      };
    });
    await shown();
    // The answer to the first of two reads comes last.
    backend.reply = ({ op }) => {
      if (op !== 'storage.get') return undefined;
      sizes += 1;
      return sizes === 2 ? 'hold' : { ...answer, cache: 3e6 };
    };
    session.emit('session');
    session.emit('session');
    await until(() => outside()[4] === '3.0 MB', 'the newer one');
    backend.reply = () => undefined;
    backend.release();
    await settle();
    expect(outside()[4]).toBe('3.0 MB');
  });

  it('clearing by keyboard keeps the focus in the dialog', async () => {
    const { backend } = await open(three());
    await shown();
    const close = button('Close', dialog()?.querySelector('footer') as HTMLElement);
    clear(1).focus();
    clear(1).click();
    expect(document.activeElement).toBe(close);
    await until(() => outside()[4] === '0 B', 'the row');
    expect(document.activeElement).toBe(close);
    // Refused: the button is there again, and has the focus.
    backend.reply = ({ op }) => (op === 'storage.clear' ? failure('internal', 'No.') : undefined);
    clear(0).focus();
    clear(0).click();
    await until(() => complaint() === 'No.', 'the reason');
    expect(document.activeElement).toBe(clear(0));
    // The same after the question about copies.
    backend.reply = () => undefined;
    clear(2).focus();
    clear(2).click();
    // A browser gives the button that is pressed the focus.
    const remove = button('Delete', dialog() as HTMLElement);
    remove.focus();
    remove.click();
    expect([document.activeElement, document.querySelectorAll('dialog').length]).toEqual([close, 1]);
  });
});

const answerIdOf = (list: { sessions: readonly { id: string; name: string }[] }, name: string) =>
  list.sessions.find((one) => one.name === name)?.id ?? '';
