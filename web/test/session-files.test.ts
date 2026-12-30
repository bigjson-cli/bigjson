// @vitest-environment happy-dom
// What a session changes in the sidebar, on the empty screen and in the banners: files
// that are not there, the question before closing, and the command of a stopped bigjson.
// Everything runs twice: with the messages of an answer in the turn of the request, and
// each in a turn of its own, as over a WebSocket.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { START_COMMAND, startCommand } from '../src/banner.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import { DEMO_SESSIONS, type DemoSession } from '../src/demo/sessions.ts';
import { $ } from '../src/dom.ts';
import { buildingOf, indexEntry } from '../src/indexpanel.ts';
import type { MissingFile, OpenFile, OpenSession, ProfileGetAnswer } from '../src/protocol/index.ts';
import * as common from '../src/texts/common.ts';
import * as fileTexts from '../src/texts/files.ts';
import * as indexPanelTexts from '../src/texts/index_panel.ts';
import * as layout from '../src/texts/layout.ts';
import * as texts from '../src/texts/sidebar.ts';
import { failure, type TestBackend, until } from './backend.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage, press, setWidth } from './panels-page.ts';

const openIndexes = vi.hoisted(() => vi.fn());
vi.mock(import('../src/indexpanel.ts'), async (original) => ({
  ...(await original()),
  mountIndexes: () => ({ open: openIndexes, add: () => {} }),
  buildingOf: vi.fn(() => null),
  indexEntry: vi.fn(() => null),
}));

const [events, orders, users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];
const pathOf = (sample: SampleFile) => sample.dir + sample.name;

beforeEach(() => {
  vi.mocked(buildingOf).mockReturnValue(null);
  vi.mocked(indexEntry).mockReturnValue(null);
});
afterEach(() => {
  closePages();
  setWidth(1024);
});

const api: DemoSession = { ...(DEMO_SESSIONS[0] as DemoSession), state: 'open' };
const three = () => ({ sessions: [api, ...DEMO_SESSIONS.slice(1)] });
const gone = (path: string, why: MissingFile['why'], message = 'Gone.'): MissingFile => ({
  path,
  name: path.slice(path.lastIndexOf('/') + 1),
  why,
  message,
});

const dialog = () => [...document.querySelectorAll('dialog')].at(-1) as HTMLDialogElement | undefined;
const title = () => dialog()?.querySelector('h2')?.textContent;
const paragraphs = () =>
  [...(dialog()?.querySelectorAll('.dialog-body p:not([hidden])') ?? [])].map((p) => p.textContent);
const primary = () => dialog()?.querySelector('footer .primary') as HTMLButtonElement;
const items = () => [...document.querySelectorAll<HTMLButtonElement>('.popover [role="menuitem"]')];
const labels = () => items().map((item) => item.querySelector('.text')?.textContent);
const item = (label: string) =>
  items().find((one) => one.querySelector('.text')?.textContent === label) as HTMLButtonElement;
const missingRows = () => [...$('files').querySelectorAll<HTMLElement>('li.file.missing')];
const missingTexts = () =>
  missingRows().map((row) => [
    row.querySelector('.name')?.textContent,
    row.querySelector('.reason')?.textContent,
  ]);
const rowOf = (name: string) =>
  [...$('files').querySelectorAll<HTMLElement>('li.file')].find(
    (row) => row.querySelector('.name')?.textContent === name,
  ) as HTMLElement;
const moreOf = (name: string) => button(common.more, rowOf(name));
const banner = (of: 'held' | 'connection') =>
  document.querySelector<HTMLElement>(`.banner.${of}:not([hidden])`);
const toasts = () => document.querySelector('.toast')?.textContent ?? '';
const goOn = () => $('go-on');
const goOnNames = () => [...goOn().querySelectorAll('button .name')].map((name) => name.textContent);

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
  /** The server says that other files are missing. */
  const tellMissing = async (backend: TestBackend, saved: OpenSession, missing: MissingFile[]) => {
    backend.push({ ev: 'session.updated', session: { ...saved, missing } });
    await settle();
  };
  const withInfo = async (backend: TestBackend, infos: OpenFile[]) => {
    backend.push({ ev: 'files.updated', files: infos });
    await settle();
  };

  it('missing files stand below the open ones', async () => {
    const { backend, session } = await open(three());
    await tellMissing(backend, session.saved as OpenSession, [
      gone('/a/users.jsonl', 'not_found'),
      gone('/a/prices.json', 'held'),
      gone('/a/linked.json', 'link'),
      gone('/a/secret.json', 'no_permission'),
      gone('/b/far.json', 'outside_root'),
      gone('/b/odd.json', 'read_failed', 'The disk was removed.'),
    ]);
    expect(missingTexts()).toEqual([
      ['users.jsonl', texts.notFound],
      ['prices.json', texts.notOpened],
      ['linked.json', 'Not opened: a link leads out of the project now'],
      ['secret.json', texts.noPermission],
      ['far.json', texts.outsideRoot],
      ['odd.json', 'The disk was removed.'],
    ]);
    // The open ones stand first; a missing one cannot be active.
    const rows = [...$('files').querySelectorAll('li.file')];
    expect(rows.slice(0, 2).map((row) => row.classList.contains('missing'))).toEqual([false, false]);
    const button_ = missingRows()[0]?.querySelector('.missing-open') as HTMLButtonElement;
    expect([
      button_.getAttribute('aria-current'),
      button_.getAttribute('aria-disabled'),
      button_.title,
    ]).toEqual([null, null, '/a/users.jsonl']);
    expect($('file-count').textContent).toBe('8');
    // A row is changed, never made again.
    const first = missingRows()[0];
    await tellMissing(backend, session.saved as OpenSession, [gone('/a/users.jsonl', 'held')]);
    expect(missingRows()).toHaveLength(1);
    expect(missingRows()[0]).toBe(first);
    expect(missingTexts()).toEqual([['users.jsonl', texts.notOpened]]);
  });

  it('a missing file can be found or taken out', async () => {
    const lost = '/data/gone.json';
    const held = pathOf(users);
    const { session, backend } = await open({
      sessions: [{ name: 'work', files: [lost, held], held: [held], state: 'open' }],
    });
    const mend = vi.spyOn(session, 'mendFiles');
    expect(missingRows()).toHaveLength(2);
    // Both the row and its `More` open the menu.
    (missingRows()[0] as HTMLElement).querySelector<HTMLElement>('.missing-open')?.click();
    expect(labels()).toEqual([common.tryAgain, texts.findIt, texts.takeOutOfSession]);
    press('Escape');
    moreOf('users.jsonl').click();
    expect(labels()).toEqual([texts.openMissing, texts.findIt, texts.takeOutOfSession]);
    item(texts.openMissing).click();
    expect(mend).toHaveBeenLastCalledWith([held], 'open', undefined);
    await until(() => missingRows().length === 1 && session.files.length === 1, 'the file');
    // Find it: the Open dialog picks one file.
    moreOf('gone.json').click();
    item(texts.findIt).click();
    await until(() => (dialog()?.querySelectorAll('.browser-row').length ?? 0) > 0, 'the folder');
    const path = dialog()?.querySelector('input') as HTMLInputElement;
    const type = (value: string) => {
      path.value = value;
      path.dispatchEvent(new Event('input'));
    };
    type(pathOf(orders));
    await until(() => primary().disabled === false, 'the selection');
    // Only one can be picked.
    type(pathOf(events));
    await until(
      () => primary().textContent === texts.openFile && primary().disabled === false,
      'the other one',
    );
    expect(dialog()?.querySelectorAll('[aria-selected="true"]')).toHaveLength(1);
    primary().click();
    await until(() => dialog() === undefined, 'the dialog to close');
    expect(mend).toHaveBeenLastCalledWith([lost], 'move', pathOf(events));
    await until(() => missingRows().length === 0, 'no missing file');
    expect(backend.requests('session.mend').at(-1)).toMatchObject({ how: 'move', path: pathOf(events) });
  });

  it('a missing file can be taken out', async () => {
    const { session, backend } = await open({
      sessions: [{ name: 'work', files: ['/data/gone.json'], state: 'open' }],
    });
    const mend = vi.spyOn(session, 'mendFiles');
    moreOf('gone.json').click();
    item(texts.takeOutOfSession).click();
    await until(() => missingRows().length === 0, 'it to go');
    expect(mend).toHaveBeenCalledExactlyOnceWith(['/data/gone.json'], 'remove', undefined);
    expect(backend.count('session.mend')).toBe(1);
  });

  it('mending shows nothing twice and leaves nothing pending', async () => {
    const { backend } = await open({
      sessions: [{ name: 'work', files: ['/data/gone.json'], state: 'open' }],
    });
    const tryAgain = () => {
      moreOf('gone.json').click();
      item(common.tryAgain).click();
    };
    backend.reply = ({ op }) => (op === 'session.mend' ? 'hold' : undefined);
    tryAgain();
    tryAgain();
    expect(backend.count('session.mend')).toBe(1);
    backend.release();
    await settle();
    // Refused: told, and it can be asked again.
    backend.reply = ({ op }) => (op === 'session.mend' ? failure('internal', 'No.') : undefined);
    tryAgain();
    await until(() => toasts() === 'No.', 'the reason');
    tryAgain();
    await until(() => backend.count('session.mend') === 3, 'another one');
    // The connection is lost while it waits.
    backend.reply = ({ op }) => (op === 'session.mend' ? 'hold' : undefined);
    tryAgain();
    backend.lose();
    await settle();
    expect(missingRows()).toHaveLength(1);
  });

  it('`Open them all` and a row share one request for each file', async () => {
    const held = [pathOf(events), pathOf(users)];
    const { backend } = await open({ sessions: [{ name: 'theirs', files: held, held, state: 'open' }] });
    backend.reply = ({ op }) => (op === 'session.mend' ? 'hold' : undefined);
    moreOf('events-2026-12.jsonl').click();
    item(texts.openMissing).click();
    const all = button('Open them all', banner('held') as HTMLElement);
    all.click();
    // As a press that came before the button was disabled.
    all.disabled = false;
    all.click();
    expect(backend.requests('session.mend').map(({ files }) => files)).toEqual([[held[0]], [held[1]]]);
  });

  it('`Find it…` says so when the file is being tried already', async () => {
    const { backend } = await open({
      sessions: [{ name: 'work', files: ['/data/gone.json'], state: 'open' }],
    });
    backend.reply = ({ op }) => (op === 'session.mend' ? 'hold' : undefined);
    moreOf('gone.json').click();
    item(common.tryAgain).click();
    moreOf('gone.json').click();
    item(texts.findIt).click();
    await until(() => (dialog()?.querySelectorAll('.browser-row').length ?? 0) > 0, 'the folder');
    const path = dialog()?.querySelector('input') as HTMLInputElement;
    path.value = pathOf(orders);
    path.dispatchEvent(new Event('input'));
    await until(() => primary().disabled === false, 'the selection');
    primary().click();
    await until(() => (dialog()?.textContent ?? '').includes(texts.stillOpening), 'the reason');
    expect([backend.count('session.mend'), title()]).toEqual([1, texts.openTitle]);
  });

  it('a double press on a session of the empty screen opens it once', async () => {
    const { backend } = await open({ samples: [], sessions: [{ name: 'one', files: [] }] });
    await until(() => !goOn().hidden, 'the list');
    backend.reply = ({ op }) => (op === 'session.open' ? 'hold' : undefined);
    const one = goOn().querySelector('button') as HTMLButtonElement;
    one.click();
    one.click();
    await until(() => backend.count('session.open') > 0, 'the request');
    await settle();
    expect(backend.count('session.open')).toBe(1);
    backend.release();
    await until(() => goOn().hidden === true, 'the session');
    // After that it can be asked for again.
    expect(backend.count('session.open')).toBe(1);
  });

  it('an older list of the empty screen does not take the place of a newer one', async () => {
    const { session, backend } = await open({ samples: [], sessions: [{ name: 'one', files: [] }] });
    await until(() => !goOn().hidden, 'the list');
    let reads = 0;
    backend.reply = ({ op }) => {
      if (op !== 'session.list') return undefined;
      reads += 1;
      return reads === 1 ? 'hold' : undefined;
    };
    session.emit('session');
    session.emit('session');
    await settle();
    backend.reply = () => undefined;
    // The first read is answered last, with a session that the second did not have.
    backend.server.sessions.create('newest', 'none', false);
    backend.server.sessions.open(null, false);
    backend.release();
    await settle();
    expect(goOnNames()).toEqual(['one', 'All sessions…'].slice(0, 1));
  });

  it('the line of the index in an open card follows the index', async () => {
    const profile: ProfileGetAnswer = {
      fields: [
        { path: 'level', inArray: false, presence: 1, types: [{ type: 'string', share: 1 }], top: [] },
      ],
      suggestions: [],
      sampled: 10,
      whole: true,
    };
    let text = 'Indexing 40%';
    vi.mocked(indexEntry).mockImplementation(() => {
      const entry = document.createElement('p');
      entry.textContent = text;
      return entry;
    });
    const { session } = await open({ samples: [events] }, (backend) => {
      backend.reply = ({ op }) => (op === 'profile.get' ? profile : undefined);
    });
    $('fields').querySelector('button.field')?.dispatchEvent(new Event('pointerenter'));
    await until(() => document.querySelector('.field-card') !== null, 'the card');
    const card = document.querySelector('.field-card');
    text = 'Indexed';
    session.emit('indexes');
    expect(document.querySelector('.card-index')?.textContent).toBe('Indexed');
    expect(document.querySelector('.field-card')).toBe(card);
  });

  describe('the index line of an open card', () => {
    const profile: ProfileGetAnswer = {
      fields: [
        { path: 'level', inArray: false, presence: 1, types: [{ type: 'string', share: 1 }], top: [] },
      ],
      suggestions: [],
      sampled: 10,
      whole: true,
    };
    /** What `indexEntry` gives next: a button, a line, or nothing. */
    let next: ['button' | 'p', string] | null = null;
    const card = () => document.querySelector<HTMLElement>('.field-card');
    const line = () => card()?.querySelector<HTMLElement>('.card-index') ?? null;
    const openCard = async (first: typeof next) => {
      next = first;
      vi.mocked(indexEntry).mockImplementation(() => {
        if (!next) return null;
        const entry = document.createElement(next[0]);
        entry.textContent = next[1];
        return entry;
      });
      const page = await open({ samples: [events] }, (backend) => {
        backend.reply = ({ op }) => (op === 'profile.get' ? profile : undefined);
      });
      $('fields').querySelector('button.field')?.dispatchEvent(new Event('pointerenter'));
      await until(() => card() !== null, 'the card');
      return page;
    };

    it('is no element when there is nothing to say, and comes later', async () => {
      const { session } = await openCard(null);
      expect([line(), card()?.lastElementChild?.tagName]).toEqual([null, 'SECTION']);
      next = ['p', 'Indexed'];
      session.emit('indexes');
      expect(line()?.textContent).toBe('Indexed');
      expect(card()?.lastElementChild).toBe(line());
      next = null;
      session.emit('indexes');
      expect(line()).toBeNull();
    });

    it('is drawn again on the topic `session`', async () => {
      const { session } = await openCard(['p', 'Indexing 40%']);
      const shown = card();
      next = ['p', 'Indexed'];
      session.emit('session');
      expect([line()?.textContent, card()]).toEqual(['Indexed', shown]);
    });

    it('keeps its button when it says the same', async () => {
      const { session } = await openCard(['button', 'Index this field']);
      const own = line();
      own?.focus();
      session.emit('indexes');
      expect(line()).toBe(own);
      expect(document.activeElement).toBe(own);
    });

    it('keeps the card open when the button with the focus is replaced', async () => {
      const { session } = await openCard(['button', 'Index this field']);
      for (const then of [
        ['button', 'Go on'],
        ['p', 'Indexing 1%'],
      ] as const) {
        const own = line() as HTMLElement;
        own.focus();
        // A browser tells that the focus has left when it removes the button.
        const replace = own.replaceWith.bind(own);
        own.replaceWith = (...nodes) => {
          own.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: null }));
          replace(...nodes);
        };
        vi.useFakeTimers();
        next = [then[0], then[1]];
        session.emit('indexes');
        vi.advanceTimersByTime(200);
        vi.useRealTimers();
        expect(card()).not.toBeNull();
        expect(document.activeElement).toBe(then[0] === 'button' ? line() : card());
      }
    });
  });

  it('the picker says why a file cannot be moved there', async () => {
    const { backend } = await open({
      sessions: [{ name: 'work', files: ['/data/gone.json'], state: 'open' }],
    });
    moreOf('gone.json').click();
    item(texts.findIt).click();
    await until(() => (dialog()?.querySelectorAll('.browser-row').length ?? 0) > 0, 'the folder');
    const path = dialog()?.querySelector('input') as HTMLInputElement;
    path.value = pathOf(orders);
    path.dispatchEvent(new Event('input'));
    await until(() => primary().disabled === false, 'the selection');
    backend.reply = ({ op }) =>
      op === 'session.mend' ? failure('not_found', 'It is not missing.') : undefined;
    primary().click();
    await until(() => (dialog()?.textContent ?? '').includes('It is not missing.'), 'the reason');
    expect(primary().disabled).toBe(false);
  });

  it('files of somebody else wait for a word', async () => {
    const held = [pathOf(events), pathOf(users)];
    const { session, backend } = await open({
      sessions: [{ name: 'theirs', files: held, held, state: 'open' }],
    });
    const mend = vi.spyOn(session, 'mendFiles');
    expect(banner('held')?.querySelector('span')?.textContent).toBe(
      'This session was made by somebody else. 2 files were not opened.',
    );
    // There is no file, so the banner stands on the empty screen.
    expect($('empty').contains(banner('held'))).toBe(true);
    button('Show them', banner('held') as HTMLElement).click();
    expect([...(dialog()?.querySelectorAll('.paths li') ?? [])].map((li) => li.textContent)).toEqual(held);
    button('Close', dialog() as HTMLElement).click();
    backend.reply = ({ op }) => (op === 'session.mend' ? 'hold' : undefined);
    button('Open them all', banner('held') as HTMLElement).click();
    expect(button('Open them all', banner('held') as HTMLElement).disabled).toBe(true);
    backend.release();
    await until(() => banner('held') === null, 'the files');
    expect(mend).toHaveBeenCalledExactlyOnceWith(held, 'open', undefined);
    expect(session.files).toHaveLength(2);
    // With a file open it stands above the records, and a refusal leaves the button.
    await tellMissing(backend, session.saved as OpenSession, [gone('/a/x.json', 'held')]);
    expect(banner('held')?.querySelector('span')?.textContent).toBe(
      'This session was made by somebody else. 1 file was not opened.',
    );
    expect($('content').contains(banner('held'))).toBe(true);
    backend.reply = ({ op }) => (op === 'session.mend' ? failure('internal', 'No.') : undefined);
    button('Open them all', banner('held') as HTMLElement).click();
    await until(() => toasts() === 'No.', 'the reason');
    expect(button('Open them all', banner('held') as HTMLElement).disabled).toBe(false);
  });

  it('a link that leads out names nobody', async () => {
    const links = [pathOf(events), pathOf(users)];
    const { session, backend } = await open({
      sessions: [{ name: 'mine', files: [pathOf(orders), ...links], links, state: 'open' }],
    });
    const mend = vi.spyOn(session, 'mendFiles');
    const said = () => banner('held')?.querySelector('span')?.textContent;
    expect(said()).toBe('2 files were not opened: each has a link that leads out of the project now');
    expect(missingTexts().map(([, reason]) => reason)).toEqual([
      fileTexts.linkLeadsOut,
      fileTexts.linkLeadsOut,
    ]);
    const saved = session.saved as OpenSession;
    await tellMissing(backend, saved, [gone(links[0] as string, 'link'), gone('/a/x.json', 'not_found')]);
    expect(said()).toBe('1 file was not opened: a link leads out of the project now');
    // With a file that somebody else named it is about both.
    await tellMissing(backend, saved, [gone(links[0] as string, 'link'), gone(links[1] as string, 'held')]);
    expect(said()).toBe('This session was made by somebody else. 2 files were not opened.');
    // The menu and the buttons are those of a held file.
    moreOf(events.name).click();
    expect(labels()).toEqual([texts.openMissing, texts.findIt, texts.takeOutOfSession]);
    button('Show them', banner('held') as HTMLElement).click();
    expect([...(dialog()?.querySelectorAll('.paths li') ?? [])].map((li) => li.textContent)).toEqual(links);
    button('Close', dialog() as HTMLElement).click();
    button('Open them all', banner('held') as HTMLElement).click();
    await until(() => session.files.length === 3, 'the files');
    expect(mend).toHaveBeenCalledExactlyOnceWith(links, 'open', undefined);
  });

  it('an empty session says so', async () => {
    const { session, backend } = await open({ sessions: [{ name: 'bare', files: [], state: 'open' }] });
    const big = () => $('empty').querySelector('.big')?.textContent;
    expect([big(), goOn().hidden]).toEqual(['bare has no files yet', true]);
    await tellMissing(backend, session.saved as OpenSession, [gone('/a/x.json', 'not_found')]);
    expect(big()).toBe('None of the files of this session can be opened');
    await session.openSession(null);
    await settle();
    expect(big()).toBe(layout.dropHere);
  });

  it('the empty screen goes on', async () => {
    const options = (count: number): DemoOptions => ({
      samples: [],
      sessions: Array.from({ length: count }, (_, n) => ({
        name: `work ${n}`,
        files: ['/x.json'],
        age: n * 60_000,
      })),
    });
    await open(options(0));
    await settle();
    expect([goOn().hidden, goOnNames()]).toEqual([true, []]);
    closePages();
    await open(options(2));
    await until(() => !goOn().hidden, 'the list');
    expect([goOnNames(), goOn().textContent]).toEqual([
      ['work 0', 'work 1'],
      'Continue withwork 01 fileNowwork 11 file1 minuteAll sessions…',
    ]);
    closePages();
    const { backend } = await open(options(7));
    await until(() => !goOn().hidden, 'the list');
    expect(goOnNames()).toEqual(['work 0', 'work 1', 'work 2', 'work 3', 'work 4']);
    expect(button('All sessions…', goOn())).toBeDefined();
    // A button opens its session; with another tab's one in between, the list follows.
    (goOn().querySelector('button') as HTMLElement).click();
    await until(() => goOn().hidden === true, 'the session');
    expect(backend.requests('session.open')).toHaveLength(1);
  });

  it('the empty screen leads to all sessions', async () => {
    const { session } = await open({ samples: [], sessions: [{ name: 'one', files: [] }] });
    const sessions = vi.spyOn(session, 'sessions');
    await until(() => !goOn().hidden, 'the list');
    button('All sessions…', goOn()).click();
    await until(() => dialog()?.getAttribute('aria-label') === 'Sessions', 'the dialog');
    expect(sessions).toHaveBeenCalled();
  });

  it('the empty screen follows another tab and a list that fails', async () => {
    const { session, backend } = await open({ samples: [], sessions: [{ name: 'one', files: [] }] });
    await until(() => !goOn().hidden, 'the list');
    const one = goOn().querySelector('button');
    one?.focus();
    const [info] = (await session.sessions()).sessions;
    await session.client.request('session.rename', { session: info?.id ?? '', name: 'two' });
    // No event tells of a session that is not open; the next look reads the list again.
    backend.push({ ev: 'session.updated', session: null });
    await until(() => goOnNames()[0] === 'two', 'the new name');
    expect(goOn().querySelector('button')).toBe(one);
    backend.reply = ({ op }) => (op === 'session.list' ? failure('internal', 'No.') : undefined);
    backend.push({ ev: 'session.updated', session: null });
    await until(() => goOn().hidden === true, 'the list to go');
  });

  it('closing asks only for indexes', async () => {
    const { session, backend } = await open(three());
    const [first, second] = session.files.map(({ info }) => info) as [OpenFile, OpenFile];
    const close = vi.spyOn(session, 'closeAll').mockResolvedValue();
    const x = (name: string) => button(texts.closeNamed(name), $('files')).click();
    await withInfo(backend, [first, second]);
    x(second.name);
    expect([dialog(), close.mock.calls.length]).toEqual([undefined, 1]);
    // With an index there is a question; the number of them comes when the server tells it.
    backend.reply = ({ op }) =>
      op === 'index.list'
        ? { file: first.id, container: [], records: {}, fields: [{ path: 'a' }, { path: 'b' }] }
        : undefined;
    await withInfo(backend, [{ ...first, indexes: 4_100_000 }, second]);
    x(first.name);
    expect(title()).toBe(texts.takeOutFile(first.name));
    await until(
      () => paragraphs()[0] === texts.countIndexesAndAfter(texts.fileStays, 2, 4_100_000),
      'the number',
    );
    expect(paragraphs()).toEqual([texts.countIndexesAndAfter(texts.fileStays, 2, 4_100_000)]);
    expect(primary().textContent).toBe(texts.takeOut);
    button(common.cancel, dialog() as HTMLElement).click();
    expect(close).toHaveBeenCalledTimes(1);
    // A dropped copy.
    backend.reply = ({ op }) => (op === 'index.list' ? failure('internal') : undefined);
    await withInfo(backend, [
      { ...first, path: '/cache/9f2e', name: 'dropped.jsonl', indexes: 4_100_000 },
      second,
    ]);
    x('dropped.jsonl');
    expect(paragraphs()).toEqual([texts.indexesAndAfter(texts.copyDeletedToo, 4_100_000)]);
    primary().click();
    expect(close).toHaveBeenCalledTimes(2);
    // Without a session nothing is asked.
    closePages();
    const plain = await open();
    const closed = vi.spyOn(plain.session, 'closeAll').mockResolvedValue();
    await withInfo(
      plain.backend,
      plain.session.files.map(({ info }) => ({ ...info, indexes: 4_100_000 })),
    );
    button(texts.closeNamed('events-2026-12.jsonl'), $('files')).click();
    expect([dialog(), closed.mock.calls.length]).toEqual([undefined, 1]);
  });

  it('the question says what the indexes take when their number comes', async () => {
    const { session, backend } = await open(three());
    const [first, second] = session.files.map(({ info }) => info) as [OpenFile, OpenFile];
    expect(first.kind).toBe('jsonl');
    const answer = { file: first.id, container: [], records: {}, fields: [{ path: 'a' }, { path: 'b' }] };
    backend.reply = ({ op }) => (op === 'index.list' ? answer : undefined);
    await withInfo(backend, [{ ...first, indexes: 1_000_000 }, second]);
    backend.keepsBack = (message) => 'fields' in message;
    button(texts.closeNamed(first.name), $('files')).click();
    expect(paragraphs()).toEqual([texts.indexesAndAfter(texts.fileStays, 1_000_000)]);
    await withInfo(backend, [{ ...first, indexes: 9_000_000 }, second]);
    backend.letIn();
    await settle();
    expect(paragraphs()).toEqual([texts.countIndexesAndAfter(texts.fileStays, 2, 9_000_000)]);
  });

  it('closing many files asks once', async () => {
    const { session, backend } = await open(three());
    await session.openFiles([pathOf(orders)]);
    await settle();
    const close = vi.spyOn(session, 'closeAll').mockResolvedValue();
    const infos = session.files.map(({ info }) => info);
    await withInfo(
      backend,
      infos.map((info, n) => (n > 0 ? { ...info, indexes: n * 1_000_000 } : info)),
    );
    moreOf(infos[0]?.name ?? '').click();
    item(texts.closeOthers).click();
    // The first one stays, so only the two others are closed.
    expect(title()).toBe(texts.takeOutFiles(2));
    expect(paragraphs()).toEqual([texts.filesStay(texts.indexesOfSome(2, 3_000_000))]);
    expect(primary().textContent).toBe(texts.takeOut);
    primary().click();
    expect(close.mock.lastCall?.[0]).toEqual(session.files.slice(1));
    // `Close N files` with all of them: two have indexes.
    const search = $('file-search') as HTMLInputElement;
    search.value = 'o';
    search.dispatchEvent(new Event('input'));
    $('close-listed').click();
    expect(title()).toBe(texts.takeOutFiles(session.files.filter((f) => f.info.name.includes('o')).length));
    expect(paragraphs()).toEqual([texts.filesStay(texts.indexesOfSome(2, 3_000_000))]);
    button(common.cancel, dialog() as HTMLElement).click();
    // With standard input among them.
    await withInfo(
      backend,
      infos.map((info, n) =>
        n === 2 ? { ...info, name: 'stdin', input: 'ended', indexes: 2_000_000 } : info,
      ),
    );
    moreOf(infos[0]?.name ?? '').click();
    item(texts.closeOthers).click();
    expect(title()).toBe(texts.closeFileAndOthers(1, 'stdin'));
    expect(paragraphs()).toEqual([
      texts.copyGone('stdin'),
      texts.otherStays,
      texts.indexesOfSome(1, 2_000_000),
    ]);
    expect(primary().textContent).toBe(texts.closeAndDelete);
  });

  it('several pipes are closed with one question', async () => {
    const { session, backend } = await open(three());
    await session.openFiles([pathOf(orders)]);
    await settle();
    const close = vi.spyOn(session, 'closeAll').mockResolvedValue();
    const infos = session.files.map(({ info }) => info);
    const piped = (first: 'arriving' | 'ended') =>
      infos.map((info, n) =>
        n === 1
          ? { ...info, name: 'stdin', input: first }
          : n === 2
            ? { ...info, name: 'stdin 2', input: 'ended' as const }
            : info,
      );
    const closeTwo = () => {
      moreOf(infos[0]?.name ?? '').click();
      item(texts.closeOthers).click();
    };
    await withInfo(backend, piped('ended').slice(0, 3));
    closeTwo();
    expect(title()).toBe(texts.closePiped(2));
    expect(paragraphs()).toEqual([texts.copiesGone]);
    dialog()?.close();
    await withInfo(backend, piped('arriving').slice(0, 3));
    closeTwo();
    expect(paragraphs()).toEqual([texts.stopsReading, texts.copiesGone]);
    dialog()?.close();
    // With another file: `closeFiles` looks for more than one.
    await withInfo(backend, [
      ...piped('arriving').slice(0, 3),
      { ...(infos[0] as OpenFile), id: 99, path: '/a/z.json', name: 'z.json' },
    ]);
    closeTwo();
    expect(title()).toBe(texts.closePipedAndOthers(2, 1));
    primary().click();
    expect(close.mock.calls.map(([files]) => files)).toEqual([session.files.slice(1)]);
  });

  it('a stopped bigjson names the session', async () => {
    const { session, backend } = await open(three());
    const saved = session.saved as OpenSession;
    /** The command for a session of this name. One page serves all of them. */
    const command = (name: string, folder?: string) =>
      startCommand({ active: null, files: [], saved: { ...saved, name, ...(folder && { folder }) } });
    const start = (args: string) => `${START_COMMAND} ${args}`;
    expect(command('a')).toBe(start('--session=a'));
    expect(command('my logs')).toBe(start('--session="my logs"'));
    expect(command('x; rm -rf ~')).toBe(start('--session="x; rm -rf ~"'));
    const marks = ['\u202a', '\u202e', '\u2066', '\u2069'].map((mark) => `a${mark}b`);
    for (const bad of [
      '$(x)',
      'a`b',
      'a%b',
      'a!b',
      'a"b',
      'a\\b',
      'a\nb',
      'a\u2019b',
      'a\u0007b',
      ...marks,
    ]) {
      expect([bad, command(bad)]).toEqual([bad, null]);
    }
    expect(command('a', '/w/shop/sessions')).toBe(start('--session-dir=/w/shop/sessions --session=a'));
    expect(command('a', '/w/my shop/s')).toBe(start("--session-dir='/w/my shop/s' --session=a"));
    for (const folder of ["/w/it's/s", '/w/a\u202eb']) expect(command('a', folder)).toBeNull();
    // What the banner says, with a command and without one.
    await tellMissing(backend, { ...saved, name: 'my logs' }, []);
    session.client.close();
    expect(banner('connection')?.textContent).toBe(
      `bigjson has stoppedStart it again: ${start('--session="my logs"')}`,
    );
    closePages();
    const other = await open(three());
    await tellMissing(other.backend, { ...(other.session.saved as OpenSession), name: '$(x)' }, []);
    other.session.client.close();
    expect(banner('connection')?.textContent).toBe('bigjson has stoppedStart it again with this session');
    closePages();
    // Without a session the files are named, as before.
    const plain = await open({ samples: [events] });
    plain.session.client.close();
    expect(banner('connection')?.textContent).toBe(
      `bigjson has stoppedStart it again: ${start(pathOf(events))}`,
    );
  });

  it('the menu of a file leads to its indexes', async () => {
    const { session } = await open();
    const target = session.files[1]?.info.name ?? '';
    session.activate(session.files[0] as never);
    moreOf(target).click();
    expect(labels().slice(-1)).toEqual([texts.indexes]);
    expect(document.querySelector('.popover hr')).not.toBeNull();
    expect(labels().indexOf(texts.closeOthers)).toBeLessThan(labels().indexOf(texts.indexes));
    const openPanel = vi.spyOn(session, 'zoomTo');
    openIndexes.mockClear();
    // The drawer is open, and the pressed button has no focus, as in Safari.
    $('drawer').hidden = false;
    expect(document.activeElement).not.toBe(moreOf(target));
    // The panel knows a choice of a menu by the focus on its button, and stays open.
    let focused: Element | null = null;
    openIndexes.mockImplementation(() => {
      focused = document.activeElement;
    });
    item(texts.indexes).click();
    expect(openIndexes).toHaveBeenCalledTimes(1);
    expect(focused).toBe(moreOf(target));
    expect(session.active?.info.name).toBe(target);
    expect(session.place?.path).toEqual([]);
    expect(openPanel).not.toHaveBeenCalled();
    session.zoomTo(['x'], 'x');
    openPanel.mockClear();
    moreOf(target).click();
    item(texts.indexes).click();
    expect(openPanel).toHaveBeenCalledExactlyOnceWith([]);
    expect(openIndexes).toHaveBeenCalledTimes(2);
  });

  it('the search finds missing files too', async () => {
    const many = Array.from({ length: 21 }, (_, n) => ({ ...events, dir: '/data/', name: `log-${n}.jsonl` }));
    const { backend, session } = await open({
      samples: many,
      sessions: [{ name: 'work', files: [...many.map(pathOf), '/a/lost.json'], state: 'open' }],
    });
    const search = $('file-search') as HTMLInputElement;
    const find = (value: string) => {
      search.value = value;
      search.dispatchEvent(new Event('input'));
    };
    const shown = () => missingRows().map((row) => row.hidden);
    find('lost');
    expect(shown()).toEqual([false]);
    expect($('files').textContent).not.toContain(texts.noFile);
    expect($('close-listed').hidden).toBe(true);
    find('log-1');
    expect(shown()).toEqual([true]);
    // The open ones alone are closed.
    expect($('close-listed').textContent).toBe(texts.closeFiles(11));
    await tellMissing(backend, session.saved as OpenSession, []);
    expect(missingRows()).toHaveLength(0);
  });

  it('a narrow window keeps the list open for a missing file', async () => {
    setWidth(800);
    await open({ sessions: [{ name: 'work', files: ['/a/lost.json'], state: 'open' }] });
    $('toggle-side').click();
    missingRows()[0]?.querySelector<HTMLElement>('.missing-open')?.click();
    expect($('main').classList.contains('no-side')).toBe(false);
    expect(labels()).toContain(texts.findIt);
  });

  it('the row tells of an index', async () => {
    const { session } = await open({ samples: [events, orders] });
    // What is being built changes later: the rows are drawn again on the topic.
    vi.mocked(buildingOf).mockImplementation((file) =>
      file.info.name === events.name
        ? { text: indexPanelTexts.indexingPath('level', 40), percent: 40 }
        : null,
    );
    session.emit('indexes');
    const row = rowOf(events.name);
    const info = () => row.querySelector('.info')?.textContent;
    expect(info()).toBe('JSONL · indexing level 40%');
    // Also on `index`, which is told of files that are not on the screen.
    vi.mocked(buildingOf).mockImplementation((file) =>
      file.info.name === events.name
        ? { text: indexPanelTexts.indexingPath('level', 70), percent: 70 }
        : null,
    );
    session.emit('index');
    expect(info()).toBe('JSONL · indexing level 70%');
    vi.mocked(buildingOf).mockImplementation((file) =>
      file.info.name === events.name
        ? { text: indexPanelTexts.indexingPath('level', 40), percent: 40 }
        : null,
    );
    session.emit('index');
    expect(row.querySelector('.info')?.textContent).toBe('JSONL · indexing level 40%');
    expect((row.querySelector('.progress') as HTMLElement).style.width).toBe('40%');
    // What stands between the count and the size.
    expect(rowOf(orders.name).querySelector('.info')?.textContent).toContain(' records · ');
  });

  it('the field card offers the index', async () => {
    const profile: ProfileGetAnswer = {
      fields: [
        { path: 'level', inArray: false, presence: 1, types: [{ type: 'string', share: 1 }], top: [] },
      ],
      suggestions: [],
      sampled: 10,
      whole: true,
    };
    vi.mocked(indexEntry).mockImplementation((_, path) => {
      const entry = document.createElement('button');
      entry.textContent = `Index ${path}`;
      return entry;
    });
    await open({ samples: [events] }, (backend) => {
      backend.reply = ({ op }) => (op === 'profile.get' ? profile : undefined);
    });
    $('fields').querySelector('button.field')?.dispatchEvent(new Event('pointerenter'));
    await until(() => document.querySelector('.field-card') !== null, 'the card');
    expect(document.querySelector('.field-card')?.lastElementChild?.textContent).toBe('Index level');
  });
});
