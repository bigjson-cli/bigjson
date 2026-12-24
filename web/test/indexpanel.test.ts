// @vitest-environment happy-dom
// The drawer `Indexes`, what the field card and the file row say, and the ways that lead on.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, type DemoSession, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import { buildingText, indexEntry, indexPanel } from '../src/indexpanel.ts';
import type { FieldIndexInfo, IndexInfo, IndexState } from '../src/protocol/index.ts';
import type { Session } from '../src/session.ts';
import { failure, type TestBackend, until } from './backend.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage, press } from './panels-page.ts';
import { fileOf } from './view.ts';

const ways = vi.hoisted(() => ({ saveAs: vi.fn(), openStorage: vi.fn() }));
vi.mock('../src/sessionspanel.ts', () => ({ mountSessions: () => ({ open() {}, saveAs: ways.saveAs }) }));
vi.mock('../src/storagepanel.ts', () => ({ mountStorage: () => ({ open: ways.openStorage }) }));

const line = (n: number) =>
  JSON.stringify({
    level: n % 2 ? 'info' : 'error',
    latency_ms: n,
    user: { id: `u${n}` },
    items: [{ price: n }],
  });
const LOG: SampleFile = { ...fileOf(Array.from({ length: 100 }, (_, n) => line(n))), name: 'log.jsonl' };
const LISTS: SampleFile = {
  ...{ dir: '/', name: 'lists.json', kind: 'json', sizeLabel: '' },
  content: [{ key: 'a', value: `[${Array.from({ length: 100 }, (_, n) => line(n)).join(', ')}]` }],
};
const SAMPLES = [LOG, LISTS];
const [LOG_PATH, LISTS_PATH] = ['/log.jsonl', '/lists.json'];
const listA = new DemoServer({ samples: SAMPLES }).rootOf(LISTS_PATH)?.record(0).id ?? '';
const WORK: DemoSession = { name: 'work', files: [LOG_PATH, LISTS_PATH], state: 'open' };
const EMPTY: DemoSession = { name: 'empty', files: [] };

/** Set by the two rounds below. */
let inTurns = false;
afterEach(() => {
  closePages();
  ways.saveAs.mockReset();
  ways.openStorage.mockReset();
});

async function page(options: DemoOptions = {}, prepare: (backend: TestBackend) => void = () => {}) {
  const shown = await openPage(
    { samples: SAMPLES, sessions: [WORK, EMPTY], indexableFrom: 100, ...options },
    (backend) => {
      backend.inTurns = inTurns;
      prepare(backend);
    },
  );
  await settle();
  const { session, backend } = shown;
  const panel = indexPanel(session);
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  return { ...shown, panel, notices, push: pusher(backend, session) };
}

/** Sends `index.updated` for the container on the screen. */
const pusher =
  (backend: TestBackend, session: Session) =>
  (fields: FieldIndexInfo[], more: { records?: IndexInfo; refused?: string } = {}) =>
    backend.push({
      ev: 'index.updated',
      file: session.active?.info.id,
      container: session.place?.path,
      records: info('ready'),
      fields,
      ...more,
    });

const info = (state: IndexState, more: Partial<IndexInfo> = {}): IndexInfo => ({
  state,
  share: state === 'ready' ? 1 : 0.4,
  bytes: 3_000_000,
  builtAt: null,
  ...more,
});
const field = (path: string, state: IndexState, more: Partial<IndexInfo> = {}): FieldIndexInfo => ({
  path,
  ...info(state, more),
});

const drawer = () => $('drawer');
const inDrawer = <T extends Element = HTMLElement>(selector: string) => drawer().querySelector(selector) as T;
const input = () => inDrawer<HTMLInputElement>('input');
const rows = () => [...drawer().querySelectorAll<HTMLElement>('li.idx-row')];
const stateOf = (row: Element | undefined) => row?.querySelector('.idx-state')?.textContent ?? '';
const recordsState = () => stateOf(inDrawer('.idx-records'));
const note = () => inDrawer('.idx-note');
const status = () => inDrawer('[role="status"]');
const isShown = (element: Element | null) => element !== null && element.closest('[hidden]') === null;
const form = () => inDrawer('form');
const refusal = () => inDrawer('.idx-refused');
const menuLabels = () => [...document.querySelectorAll('.menu button')].map((b) => b.textContent);
const dialog = () => document.querySelector('dialog');
const typeField = (value: string) => {
  input().value = value;
  input().dispatchEvent(new Event('input', { bubbles: true }));
};
const at1402 = () => new Date(new Date().setHours(14, 2, 0, 0)).getTime();

describe.each([
  ['the events in the turn of their answer', false],
  ['each message in a turn of its own', true],
])('%s', (_, isInTurns) => {
  beforeEach(() => {
    inTurns = isInTurns;
  });

  it('each state has its line', async () => {
    const { panel, push } = await page();
    panel.open();
    expect(drawer().hidden).toBe(false);
    push([
      field('a', 'building', { bytes: 38_000_000 }),
      field('b', 'ready', { builtAt: at1402() }),
      field('c', 'stopped'),
      field('d', 'failed', { message: 'There is not enough space for the index' }),
    ]);
    await until(() => rows().length === 4, 'the rows');
    expect(rows().map(stateOf)).toEqual([
      'building 40% · 38 MB',
      'ready · 3 MB · today, 14:02',
      'stopped at 40% · 3 MB. The built part is used.',
      'There is not enough space for the index',
    ]);
    expect(rows()[3]?.querySelector('.idx-state')?.classList.contains('bad')).toBe(true);
    const bars = rows().map((row) => row.querySelector<HTMLElement>('[role="progressbar"]'));
    expect(bars.map(isShown)).toEqual([true, false, false, false]);
    expect(bars[0]?.getAttribute('aria-valuenow')).toBe('40');
    expect(bars[0]?.getAttribute('aria-label')).toBe('a');
    expect(inDrawer('.idx-count').textContent).toBe('4 of 16');

    push([], { records: info('building', { bytes: 185_000 }) });
    await until(() => recordsState() === 'building 40% · 185 KB', 'the records');
    push([], { records: info('ready', { bytes: 185_000, builtAt: at1402() }) });
    await until(() => recordsState() === 'ready · 185 KB · today, 14:02', 'ready');
    push([], { records: info('stopped') });
    await until(() => recordsState() === 'stopped at 40% · 3 MB. The built part is used.', 'stopped');
    push([], { records: info('failed', { message: 'No room' }) });
    await until(() => recordsState() === 'No room', 'failed');
    // Only in memory: no size and no time.
    push([], { records: info('ready', { bytes: 0 }) });
    await until(() => recordsState() === 'ready', 'in memory');
  });

  it('progress moves without drawing anew', async () => {
    const { panel, push } = await page();
    panel.open();
    push([field('level', 'building', { share: 0 }), field('user', 'building', { share: 0 })]);
    await until(() => rows().length === 2, 'the rows');
    const before = rows();
    const more = before[1]?.querySelector('button') as HTMLElement;
    more.focus();
    for (let step = 1; step <= 100; step++) {
      push([
        field('level', 'building', { share: step / 100 }),
        field('user', 'building', { share: step / 200 }),
      ]);
    }
    await until(() => stateOf(rows()[0]) === 'building 100% · 3 MB', 'the last step');
    expect(rows()[0]).toBe(before[0]);
    expect(rows()[1]).toBe(before[1]);
    expect(document.activeElement).toBe(more);
  });

  it('a field is added', async () => {
    const { panel, backend, session } = await page();
    panel.open();
    await until(() => input().list?.options.length !== 0, 'the names');
    expect([...(input().list?.options ?? [])].map(({ value }) => value)).toContain('level');
    expect(document.activeElement).toBe(input());
    typeField('level');
    press('Enter', input());
    expect(input().value).toBe('');
    expect(document.activeElement).toBe(input());
    await until(() => backend.count('index.create') === 1, 'the request');
    expect(backend.requests('index.create')[0]).toMatchObject({
      file: session.active?.info.id,
      container: [],
      fields: ['level'],
    });
    await until(() => stateOf(rows()[0]).startsWith('ready'), 'the index');
    expect([...(input().list?.options ?? [])].map(({ value }) => value)).not.toContain('level');
    // And with the button, one after the other.
    typeField('latency_ms');
    button('Add', drawer()).click();
    await until(() => rows().length === 2, 'the second');
    typeField('   ');
    press('Enter', input());
    await settle();
    expect(backend.count('index.create')).toBe(2);
  });

  it('the names of the applied filter come first', async () => {
    const { panel, session } = await page();
    await session.setFilter('latency_ms > 3');
    panel.open();
    await until(() => (input().list?.options.length ?? 0) > 1, 'the names');
    expect(input().list?.options[0]?.value).toBe('latency_ms');
  });

  it('a field in a list names the list', async () => {
    const { panel, backend } = await page();
    panel.open();
    expect(isShown(note())).toBe(false);
    typeField('items[].price');
    expect(note().textContent).toBe('items is indexed: items[].price is a part of it.');
    expect(isShown(note())).toBe(true);
    press('Enter', input());
    await until(() => backend.count('index.create') === 1, 'the request');
    expect(backend.requests('index.create')[0]?.fields).toEqual(['items[].price']);
    expect(isShown(note())).toBe(false);
    typeField('level');
    expect(isShown(note())).toBe(false);
  });

  it('why nothing can be added', async () => {
    const { panel, push } = await page();
    panel.open();
    push([], { refused: 'session' });
    await until(() => isShown(refusal()), 'no session');
    expect(refusal().querySelector('p')?.textContent).toBe('Indexes are kept in a session.');
    expect(isShown(form())).toBe(false);
    button('Save as session…', drawer()).click();
    expect(ways.saveAs).toHaveBeenCalledOnce();
    push([], { refused: 'small' });
    await until(
      () =>
        refusal().querySelector('p')?.textContent ===
        'This file is small: filters on it are fast without an index.',
      'small',
    );
    push([], { refused: 'inside' });
    await until(
      () =>
        refusal().querySelector('p')?.textContent ===
        'A list inside a record cannot be indexed. Go back to the file.',
      'inside',
    );
    push(Array.from({ length: 16 }, (_, n) => field(`f${n}`, 'ready')));
    await until(
      () => refusal().querySelector('p')?.textContent === '16 fields are indexed. Delete one to add another.',
      'full',
    );
    expect(isShown(form())).toBe(false);
    push([field('f0', 'ready')]);
    await until(() => isShown(form()), 'room again');
    expect(isShown(refusal())).toBe(false);
  });

  it('the menu of a field', async () => {
    const { panel, push, backend } = await page();
    panel.open();
    const menuOf = async (state: IndexState) => {
      push([field('level', state)]);
      await until(() => rows().length === 1, 'the row');
      await settle();
      button('More for level', drawer()).click();
      return menuLabels();
    };
    expect(await menuOf('building')).toEqual(['Stop', 'Delete']);
    expect(await menuOf('ready')).toEqual(['Delete']);
    expect(await menuOf('stopped')).toEqual(['Go on', 'Delete']);
    button('Go on').click();
    await until(() => backend.count('index.create') === 1, 'go on');
    expect(backend.requests('index.create')[0]?.fields).toEqual(['level']);
    await settle();
    expect(await menuOf('failed')).toEqual(['Go on', 'Delete']);
    expect(await menuOf('building')).toEqual(['Stop', 'Delete']);
    button('Stop').click();
    await until(() => backend.count('index.stop') === 1, 'stop');
    await menuOf('ready');
    expect(document.querySelector('.menu .danger')?.textContent).toBe('Delete');
    button('Delete').click();
    await until(() => backend.count('index.delete') === 1, 'delete');
    expect(backend.requests('index.delete')[0]?.fields).toEqual(['level']);
    expect(dialog()).toBeNull();
  });

  it('after a delete the focus goes on', async () => {
    const { panel, session } = await page();
    await session.createIndex(['level', 'latency_ms']);
    panel.open();
    await until(() => rows().length === 2, 'the rows');
    const remove = async (name: string) => {
      const more = button(`More for ${name}`, drawer());
      more.focus();
      more.click();
      button('Delete').click();
    };
    await remove('level');
    await until(() => rows().length === 1, 'one row');
    expect(document.activeElement).toBe(button('More for latency_ms', drawer()));
    await remove('latency_ms');
    await until(() => rows().length === 0, 'no row');
    expect(document.activeElement).toBe(input());
  });

  it('rebuilding asks first', async () => {
    const { panel, backend, session } = await page();
    panel.open();
    const rebuild = button('Rebuild all…', drawer());
    expect(isShown(rebuild)).toBe(true);
    rebuild.click();
    expect(dialog()?.querySelector('h2')?.textContent).toBe('Rebuild the indexes of log.jsonl?');
    expect(dialog()?.querySelector('.dialog-body')?.textContent).toBe(
      'bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong.',
    );
    button('Cancel', dialog() as HTMLDialogElement).click();
    await settle();
    expect(backend.count('index.rebuild')).toBe(0);
    rebuild.click();
    button('Rebuild', dialog() as HTMLDialogElement).click();
    await until(() => backend.count('index.rebuild') === 1, 'the request');
    expect(backend.requests('index.rebuild')[0]).toMatchObject({ file: session.active?.info.id });

    closePages();
    const without = await page({ sessions: [EMPTY] });
    without.panel.open();
    await settle();
    expect(isShown(button('Rebuild all…', drawer()))).toBe(false);
  });

  it('a drawer follows the container', async () => {
    const { panel, session, push } = await page();
    await session.createIndex(['level']);
    panel.open();
    await until(() => rows().length === 1, 'the row');
    expect(inDrawer('.idx-file').textContent).toBe('log.jsonl');
    const [log, lists] = session.files;
    session.activate(lists as NonNullable<typeof lists>);
    // Nothing of the old file is shown while the new one is read.
    expect(rows()).toEqual([]);
    expect(inDrawer('.idx-file').textContent).toBe('lists.json');
    await until(() => session.indexes !== null, 'the indexes');
    await settle();
    expect(rows()).toEqual([]);
    session.zoomTo([listA], 'a');
    await until(() => session.indexes?.container.length === 1, 'the list');
    await session.createIndex(['latency_ms']);
    await until(() => rows().length === 1, 'its row');
    expect(inDrawer('.idx-file').textContent).toBe('lists.json › a');
    expect(rows()[0]?.querySelector('.idx-path')?.textContent).toBe('latency_ms');
    // An update of a container that is not on the screen changes nothing.
    push([field('x', 'ready')], {});
    session.activate(log as NonNullable<typeof log>);
    await until(() => rows()[0]?.querySelector('.idx-path')?.textContent === 'level', 'the first again');
    expect(rows()).toHaveLength(1);
  });

  it('the end is announced once', async () => {
    const { panel, push } = await page();
    panel.open();
    push([field('level', 'building')]);
    await until(() => rows().length === 1, 'building');
    expect(status().textContent).toBe('');
    push([field('level', 'ready')]);
    await until(() => status().textContent === 'level is indexed', 'the end');
    status().textContent = '';
    push([field('level', 'ready')]);
    await settle();
    expect(status().textContent).toBe('');
  });

  it('an index that is built at once is announced too', async () => {
    const { panel } = await page();
    panel.open();
    typeField('level');
    press('Enter', input());
    await until(() => status().textContent === 'level is indexed', 'the end');
  });

  it('the key opens and closes it', async () => {
    const { panel } = await page();
    const outside = $('add-file');
    outside.focus();
    panel.open();
    expect(drawer().hidden).toBe(false);
    panel.open();
    expect(drawer().hidden).toBe(true);
    expect(document.activeElement).toBe(outside);
    panel.open();
    outside.setAttribute('aria-haspopup', 'menu');
    outside.focus();
    panel.open(); // the choice `Indexes…` of a menu
    expect(drawer().hidden).toBe(false);
    outside.removeAttribute('aria-haspopup');
    button('Close', drawer()).click();
    expect(drawer().hidden).toBe(true);
    panel.open();
    press('Escape', input());
    expect(drawer().hidden).toBe(true);
  });

  it('it closes without a file', async () => {
    const { panel, session } = await page();
    panel.open();
    await session.closeAll(session.files);
    await until(() => drawer().hidden === true, 'closed');
    panel.open();
    expect(drawer().hidden).toBe(true);
    panel.add(['level']);
    expect(drawer().hidden).toBe(true);
  });

  it('an old menu or question does nothing', async () => {
    const { panel, session, backend, push } = await page();
    panel.open();
    push([field('level', 'ready')]);
    await until(() => rows().length === 1, 'the row');
    const [log, lists] = session.files;
    button('More for level', drawer()).click();
    session.activate(lists as NonNullable<typeof lists>);
    expect(document.querySelector('.menu')).toBeNull();
    session.activate(log as NonNullable<typeof log>);
    button('Rebuild all…', drawer()).click();
    session.activate(lists as NonNullable<typeof lists>);
    expect(dialog()).toBeNull();
    button('Rebuild all…', drawer()).click();
    // Another tab leaves the session.
    const other = session.client.request('session.open', { session: null });
    await other;
    await until(() => dialog() === null, 'the question is gone');
    expect(backend.count('index.rebuild')).toBe(0);
    expect(backend.count('index.delete')).toBe(0);
  });

  it('a failed request is told and leaves nothing behind', async () => {
    const { panel, backend, notices, push, session } = await page();
    panel.open();
    push([field('level', 'building')]);
    await until(() => rows().length === 1, 'the row');
    backend.reply = (message) =>
      message.op.startsWith('index.') ? failure('internal', `no ${message.op}`) : undefined;
    typeField('latency_ms');
    press('Enter', input());
    await until(() => input().value === 'latency_ms', 'the text is back');
    button('More for level', drawer()).click();
    button('Stop').click();
    button('More for level', drawer()).click();
    button('Delete').click();
    button('Rebuild all…', drawer()).click();
    button('Rebuild', dialog() as HTMLDialogElement).click();
    await until(() => notices.length === 4, 'the messages');
    expect([...notices].sort()).toEqual([
      'no index.create',
      'no index.delete',
      'no index.rebuild',
      'no index.stop',
    ]);
    expect(drawer().querySelector('button:disabled, input:disabled')).toBeNull();
    expect(rows()).toHaveLength(1);
    // The connection breaks while a request waits.
    backend.reply = (message) => (message.op === 'index.create' ? 'hold' : undefined);
    typeField('user');
    press('Enter', input());
    backend.lose();
    await until(() => notices.length === 5, 'the loss');
    expect(notices[4]).toBe('The connection to bigjson was lost.');
    expect(drawer().querySelector('button:disabled, input:disabled')).toBeNull();
    expect(session.indexes).not.toBeNull();
  });

  it('it looks right while the program knows no indexes', async () => {
    const { panel, session, notices } = await page({}, (backend) => {
      backend.reply = (message) =>
        message.op === 'index.list' || message.op === 'storage.get' ? failure('internal') : undefined;
    });
    panel.open();
    await settle();
    expect(session.indexes).toBeNull();
    expect(rows()).toEqual([]);
    expect(isShown(form())).toBe(false);
    expect(isShown(refusal())).toBe(true);
    expect(refusal().querySelector('p')?.textContent).toBe('Nothing is known about the indexes yet.');
    expect(isShown(inDrawer('.idx-records'))).toBe(false);
    expect(inDrawer('.idx-usage').textContent).toBe('');
    expect(notices).toEqual([]);
  });

  it('the footer says what all indexes take', async () => {
    const { panel, backend, session } = await page();
    panel.open();
    await until(() => inDrawer('.idx-usage').textContent !== '', 'the usage');
    expect(inDrawer('.idx-usage').textContent).toMatch(/^.+ of 50 GB used$/);
    const asked = backend.count('storage.get');
    typeField('level');
    press('Enter', input());
    await until(() => backend.count('storage.get') > asked, 'asked again');
    await settle();
    const after = backend.count('storage.get');
    const push = pusher(backend, session);
    push([field('level', 'building', { share: 0.1 })]);
    push([field('level', 'building', { share: 0.2 })]);
    await settle();
    // One more for the change to `building`, none for the progress.
    expect(backend.count('storage.get')).toBe(after + 1);
  });

  it('every way leads on', async () => {
    const { panel, backend, session } = await page();
    panel.open();
    button('Storage…', drawer()).click();
    expect(ways.openStorage).toHaveBeenCalledOnce();
    button('Close', drawer()).click();

    const slow = async (text: string) => {
      await session.setFilter(text);
      await until(() => session.place?.count?.done === true, 'the count');
      await settle();
      backend.push({ ...session.place?.count, ev: 'view.count', elapsed: 2_000 });
    };
    await slow('level == "error"');
    await until(() => isShown($('st-index-hint')), 'the offer');
    $('st-index-hint').click();
    expect(drawer().hidden).toBe(false);
    await until(() => backend.count('index.create') === 1, 'the fields');
    expect(backend.requests('index.create')[0]?.fields).toEqual(['level']);
    expect(ways.saveAs).not.toHaveBeenCalled();

    closePages();
    const without = await page({ sessions: [EMPTY] });
    await without.session.setFilter('level == "error"');
    await until(() => without.session.place?.count?.done === true, 'the count');
    await settle();
    without.backend.push({ ...without.session.place?.count, ev: 'view.count', elapsed: 2_000 });
    await until(() => isShown($('st-index-hint')), 'the offer');
    $('st-index-hint').click();
    expect(ways.saveAs).toHaveBeenCalledOnce();
    expect(without.backend.count('index.create')).toBe(0);
    await without.session.createSession('new', 'current');
    await until(() => without.backend.count('index.create') === 1, 'the fields');
    expect(without.backend.requests('index.create')[0]?.fields).toEqual(['level']);
  });

  it('what was asked without a session is dropped when the user gives up', async () => {
    const { panel, backend, session } = await page({ sessions: [EMPTY] });
    panel.add(['level']);
    expect(ways.saveAs).toHaveBeenCalledOnce();
    // In the dialog that asks, the user goes on.
    const asking = document.body.appendChild(document.createElement('dialog'));
    asking.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    asking.remove();
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    await session.createSession('new', 'current');
    await settle();
    expect(backend.count('index.create')).toBe(0);
  });

  it('what is done in the dialog that asks keeps the request', async () => {
    const { panel, backend, session } = await page({ sessions: [EMPTY] });
    panel.add(['level']);
    const asking = document.body.appendChild(document.createElement('dialog'));
    const name = asking.appendChild(document.createElement('input'));
    name.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    press('a', name);
    asking.remove();
    await session.createSession('new', 'current');
    await until(() => backend.count('index.create') === 1, 'the fields');
  });

  it('what was asked for one file is not done on another', async () => {
    const { panel, backend, session } = await page({ sessions: [EMPTY] });
    panel.add(['level']);
    session.activate(session.files[1] as NonNullable<(typeof session.files)[number]>);
    await session.createSession('new', 'current');
    await settle();
    expect(backend.count('index.create')).toBe(0);
  });

  // -------------------------------------------------- the card and the file row

  const card = (session: Session, path: string) => indexEntry(session, path);

  it('the field card has one line', async () => {
    const { session, push, backend } = await page();
    const entry = card(session, 'level');
    expect(entry?.textContent).toBe('Index this field');
    (entry?.matches('button') ? entry : entry?.querySelector('button'))?.click();
    await until(() => backend.count('index.create') === 1, 'the request');
    expect(drawer().hidden).toBe(false);
    push([field('level', 'ready')]);
    await until(() => card(session, 'level')?.textContent === 'Indexed', 'indexed');
    push([field('level', 'building')]);
    await until(() => card(session, 'level')?.textContent === 'Indexing 40%', 'indexing');
    push([field('level', 'stopped')]);
    await until(() => card(session, 'level')?.textContent === 'Index this field', 'stopped');
    push([], { refused: 'small' });
    await until(() => card(session, 'level') === null, 'small');
    closePages();
    const without = await page({ sessions: [EMPTY] });
    expect(card(without.session, 'level')).toBeNull();
  });

  it('an index of a list serves what is in it', async () => {
    const { session, push } = await page();
    push([field('items', 'ready'), field('user', 'ready')]);
    await until(() => card(session, 'items[].price')?.textContent === 'Indexed', 'the list');
    expect(card(session, 'user.id')?.textContent).toBe('Indexed');
    expect(card(session, 'items')?.textContent).toBe('Indexed');
    expect(card(session, 'itemsx')?.textContent).toBe('Index this field');
    expect(card(session, '.')).toBeNull();
  });

  it('the file row says what is being built', async () => {
    const step = new Stepper();
    const { session, push } = await page({ indexing: { steps: 3, step } });
    const file = session.active as NonNullable<Session['active']>;
    push([field('level', 'building'), field('user', 'building', { share: 0.9 })]);
    // The index of the records comes first.
    await until(() => session.indexes !== null, 'the indexes');
    expect(file.indexed).toBeLessThan(1);
    expect(buildingText(session, file)).toBeNull();
    while (file.indexed < 1) {
      step.next();
      await settle();
    }
    push([field('level', 'building'), field('user', 'building', { share: 0.9 })]);
    await until(() => buildingText(session, file) === 'indexing level 40%', 'the text');
    push([field('level', 'ready')]);
    await until(() => buildingText(session, file) === null, 'none');
  });
});
