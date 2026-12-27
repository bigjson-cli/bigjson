// @vitest-environment happy-dom
// The bar of the pending changes, the drawer `Changes`, and Save.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { FileTab, Place } from '../src/files.ts';
import type { Change } from '../src/protocol/index.ts';
import type { DataView as RowsView } from '../src/session.ts';
import * as common from '../src/texts/common.ts';
import * as pending from '../src/texts/pending.ts';
import { type TestBackend, until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { button, closePages, openPage, text } from './panels-page.ts';
import { fileOf } from './view.ts';

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
  closePages();
});

const LINES = ['{"n":0,"items":[{"p":1},{"p":2}]}', '{"n":1}', '{"n":2}', '{"n":3}'];
const lines = (name = 'a.jsonl', texts: readonly string[] = LINES): SampleFile => ({
  ...fileOf(texts),
  name,
});

type Page = Awaited<ReturnType<typeof page>>;
async function page(
  options: DemoOptions = {},
  prepare: (backend: TestBackend) => void = () => {},
  view: Partial<RowsView> = {},
) {
  const opened = await openPage({ samples: [lines()], ...options }, prepare, view);
  const { session, backend } = opened;
  const other = connect(backend.server);
  tabs.push(other);
  await other.ask('hello', {});
  const ids = backend.server.file(1).root;
  return { ...opened, other, id: (index: number) => ids.record(index).id, file: session.files[0] as FileTab };
}

const set = (id: string, json = '10', path = ['n']): Change => ({
  ...{ kind: 'set', container: [], id, path, text: json },
});
/** Makes changes, and waits for their events. */
async function change({ session }: Page, ...changes: Change[]): Promise<void> {
  for (const one of changes) await session.changes.add(one);
  await settle();
}

const bar = () => $('pending');
const isShown = (id: string) => !$(id).hidden && !$(id).closest('[hidden]');
const off = () =>
  [...bar().querySelectorAll('button')].filter((one) => !one.hidden && one.disabled).map((one) => one.id);
const drawer = () => $('drawer');
const titles = () => [...drawer().querySelectorAll('.change-title')].map((one) => one.textContent);
const codes = (kind: string) =>
  [...drawer().querySelectorAll('.change')].map((one) => one.querySelector(`code.${kind}`)?.textContent);
const reverts = () => [...drawer().querySelectorAll<HTMLButtonElement>('.change-head .icon-btn')];
const dialog = () => [...document.querySelectorAll('dialog')].at(-1) as HTMLDialogElement;
const title = () => dialog()?.querySelector('h2')?.textContent;
const paragraphs = () => [...dialog().querySelectorAll('.dialog-body p')].map((one) => one.textContent);
const choices = () => [...dialog().querySelectorAll('footer button')].map((one) => one.textContent);
const choose = (name: string) => button(name, dialog().querySelector('footer') as HTMLElement).click();
const pushed = (backend: TestBackend, count: number, more: object = {}) =>
  backend.push({
    ...{ ev: 'changes.updated', file: 1, count, rev: count + 1, undoable: true, redoable: false },
    ...{ touched: [], ...more },
  });
async function openDrawer(): Promise<void> {
  $('pending-review').click();
  await settle();
}

describe('the bar', () => {
  it('the bar says what is pending', async () => {
    const { backend } = await page();
    expect(isShown('pending')).toBe(false);
    for (const [count, said] of [
      [1, '1 pending change'],
      [2, '2 pending changes'],
      [12_000, '12,000 pending changes'],
    ] as const) {
      pushed(backend, count);
      expect([isShown('pending'), text('pending-text')]).toEqual([true, said]);
    }
    pushed(backend, 0, { rev: 20_000 });
    expect(isShown('pending')).toBe(false);
    expect(bar().querySelector('kbd')?.textContent).toBe('Ctrl S');
  });

  it('the buttons know what is possible', async () => {
    const stepper = new Stepper();
    const one = await page({ saving: { steps: 2, step: stepper } });
    const { backend, session, other, id } = one;
    await change(one, set(id(0)));
    expect(off()).toEqual(['pending-redo']);
    pushed(backend, 1, { rev: 50, undoable: false, redoable: true });
    expect(off()).toEqual(['pending-undo']);
    expect([isShown('pending-discard'), isShown('pending-stop')]).toEqual([true, false]);

    const all = ['pending-review', 'pending-undo', 'pending-redo'];
    // Of this tab: it can be stopped.
    $('pending-save').click();
    await until(() => session.active?.pending.saving !== null, 'the save');
    expect(off()).toEqual([...all, 'pending-save']);
    expect([isShown('pending-discard'), isShown('pending-stop')]).toEqual([false, true]);
    $('pending-stop').click();
    await until(() => session.active?.pending.saving === null, 'the end of the save');
    expect([isShown('pending-discard'), isShown('pending-stop')]).toEqual([true, false]);
    expect(session.active?.pending.count).toBe(1);

    // Of another tab: it cannot.
    other.ask('save', { file: 1 }).catch(() => {});
    await until(() => session.active?.pending.saving !== null, 'the other save');
    expect(off()).toEqual([...all, 'pending-discard', 'pending-save']);
    expect(isShown('pending-stop')).toBe(false);
    closePages();

    const reads = await page();
    Object.assign(reads.session.client.hello as object, { readOnly: true });
    pushed(reads.backend, 3);
    expect(isShown('pending')).toBe(false);
  });

  it('discard asks', async () => {
    const one = await page({ samples: [lines(), lines('b.jsonl')] });
    const { session, backend, id, file } = one;
    await change(one, set(id(0)), set(id(1)));
    $('pending-discard').click();
    expect(title()).toBe(pending.discardTitle);
    expect(paragraphs()).toEqual([pending.discardText(2, 'a.jsonl')]);
    expect(paragraphs()[0]).toMatch(
      /^This discards 2 pending changes to .a\.jsonl.\. The file on disk stays/,
    );
    expect(choices()).toEqual(['Cancel', 'Discard all']);
    expect(dialog().querySelector('.primary')?.classList.contains('destructive')).toBe(true);
    choose('Cancel');
    await settle();
    expect(backend.count('change.discard')).toBe(0);

    // It is about this file, and about no other one that comes to the screen meanwhile.
    $('pending-discard').click();
    session.activate(session.files[1] as FileTab);
    choose('Discard all');
    await settle();
    expect(backend.count('change.discard')).toBe(0);

    session.activate(file);
    $('pending-discard').click();
    choose('Discard all');
    await until(() => !isShown('pending'), 'no change');
    await session.changes.undo();
    await until(() => isShown('pending'), 'the changes');
    expect(file.pending.count).toBe(2);
  });

  it('the focus stays when a button goes', async () => {
    const stepper = new Stepper();
    const one = await page({ saving: { steps: 2, step: stepper } });
    const { session, id } = one;
    await change(one, set(id(0)));
    // The bar goes with its last change.
    $('pending-undo').focus();
    $('pending-undo').click();
    await until(() => !isShown('pending'), 'no change');
    expect(document.activeElement).toBe($('viewport'));

    await change(one, set(id(0)));
    $('pending-save').focus();
    $('pending-save').click();
    await until(() => session.active?.pending.saving !== null, 'the save');
    expect(document.activeElement).toBe($('pending-stop'));
    $('pending-stop').click();
    await until(() => session.active?.pending.saving === null, 'the end');
    expect(document.activeElement).toBe($('pending-review'));
    // Who is elsewhere stays there.
    $('query').focus();
    await session.changes.undo();
    await until(() => !isShown('pending'), 'no change');
    expect(document.activeElement).toBe($('query'));
  });
});

describe('the drawer', () => {
  const entry = (seq: number, more: object) => ({ seq, container: [], id: '9', number: 5, ...more });
  const filter = (where: string, within?: object[]) => ({
    where: { mode: 'filter', text: where, ...(within && { within }) },
  });
  /** The drawer with these entries, as the server lists them: oldest first. */
  async function listing(...entries: object[]): Promise<Page> {
    const one = await page({}, (backend) => {
      backend.reply = ({ op }) =>
        op === 'change.list'
          ? { changes: entries, rev: entries.length + 1, undoable: true, redoable: false }
          : undefined;
    });
    pushed(one.backend, entries.length);
    await openDrawer();
    return one;
  }

  it('the drawer names each change', async () => {
    const cases: [object, string, (string | undefined)?, (string | undefined)?, string[]?][] = [
      [{ kind: 'set', path: ['user', 'plan'], before: '1', after: '2' }, 'Record 5 · user.plan', '1', '2'],
      [{ kind: 'set', path: [], before: '1', after: '2' }, 'Record 5 · whole record', '1', '2'],
      [{ kind: 'replace', before: '{}', after: '[]' }, 'Record 5 · whole record', '{}', '[]'],
      [
        { kind: 'set', path: ['a', 0], before: '1', after: '2', number: 1_204, id: '7+3' },
        'New record after 1,204 · a[0]',
        '1',
        '2',
      ],
      [{ kind: 'insert', after: '{}', id: '7+1' }, 'New record after 5', undefined, '{}'],
      [{ kind: 'duplicate', after: '{}', id: '7+2' }, 'New record after 5', undefined, '{}'],
      [
        { kind: 'insert', after: '{}', id: 'start+1', number: null },
        'New record at the start',
        undefined,
        '{}',
      ],
      [{ kind: 'insert', after: '{}', id: '7+4', number: null }, 'New record', undefined, '{}'],
      [{ kind: 'delete' }, 'Record 5 · deleted'],
      [{ kind: 'delete', number: null }, 'Record · deleted'],
      [
        { kind: 'rename', path: ['user', 'plan'], before: 'plan', after: 'tier' },
        `Record 5 · ${pending.keyRenamed('user.plan')}`,
        'plan',
        'tier',
      ],
      [{ kind: 'rename', path: [], before: 'a', after: 'b' }, 'Record 5 · renamed', 'a', 'b'],
      [
        { kind: 'bulk', action: { op: 'delete' }, count: 1, ...filter('n > 3') },
        pending.bulkDelete(1),
        undefined,
        undefined,
        ['n > 3'],
      ],
      [
        { kind: 'bulk', action: { op: 'set', path: 'a.b', text: '"x"' }, count: 1_200, ...filter('n > 3') },
        pending.bulkSet(1_200, 'a.b', '"x"'),
        undefined,
        undefined,
        ['n > 3'],
      ],
      [
        { kind: 'bulk', action: { op: 'remove', path: 'a' }, count: 2, ...filter('', [{ text: 'm' }]) },
        pending.bulkRemove(2, 'a'),
        undefined,
        undefined,
        ['m'],
      ],
      [
        {
          ...{ kind: 'bulk', action: { op: 'rename', path: 'a', to: 'b' }, count: 2 },
          ...filter('n > 3', [{ text: 'm' }, { text: 'k', rest: true }]),
        },
        pending.bulkRename(2, 'b', 'a'),
        undefined,
        undefined,
        ['m', 'The rest of k', 'n > 3'],
      ],
    ];
    await listing(...cases.map(([more], index) => entry(index + 1, more)));
    expect(drawer().getAttribute('aria-label')).toBe('Changes');
    // Newest first.
    const newest = cases.toReversed();
    expect(titles()).toEqual(newest.map(([, said]) => said));
    expect(codes('before')).toEqual(newest.map(([, , before]) => before));
    expect(codes('after')).toEqual(newest.map(([, , , after]) => after));
    const wheres = [...drawer().querySelectorAll('.change')].map((one) =>
      [...one.querySelectorAll('code.where')].map((code) => code.textContent),
    );
    expect(wheres).toEqual(newest.map(([, , , , where]) => where ?? []));
    // Whole sentences: two numbers or two names can stand in each other's place.
    const plain = titles().map((one) => one?.replace(/[\u2068\u2069]/g, ''));
    expect(plain.slice(0, 4)).toEqual([
      'Rename a to b in 2 records where',
      'Remove a from 2 records where',
      'Set a.b to "x" in 1,200 records where',
      'Delete 1 record where',
    ]);
    // Only what stands for one record leads there.
    const kinds = [...drawer().querySelectorAll('.change-title')].map((one) => one.tagName);
    expect(kinds).toEqual(newest.map(([more]) => ('action' in more ? 'SPAN' : 'BUTTON')));
    closePages();

    await page();
    // The drawer can be opened without a change by nobody but a page that is behind.
    const { backend } = await page();
    pushed(backend, 1);
    $('pending-review').click();
    pushed(backend, 0, { rev: 9 });
    expect(drawer().textContent).toContain(pending.nothing);
  });

  it('a change leads to its record', async () => {
    // As the data view does it: it asks for the record that is to be on top.
    const show = ({ windows, anchor }: Place) => anchor && windows?.seek({ id: anchor.id }, 1, () => {});
    const one = await page({}, undefined, { show });
    const { session, id, other } = one;
    await change(
      one,
      set(id(1)),
      { kind: 'set', container: [id(0), 'items'], id: await itemOf(other, id(0)), path: ['p'], text: '9' },
      { kind: 'insert', container: [], after: id(2), text: '{"new":1}' },
    );
    await openDrawer();
    const [inserted, item, first] = [...drawer().querySelectorAll<HTMLElement>('button.change-title')];
    expect(first?.title).toBe(pending.goToRecord);
    first?.click();
    await until(() => session.place?.current?.id === id(1), 'the record');
    // The list opens.
    item?.click();
    await until(() => session.place?.path.length === 2, 'the list');
    await until(() => session.place?.current !== null, 'the item');
    expect(session.place?.path).toEqual([id(0), 'items']);

    // One that is gone.
    inserted?.click();
    await until(() => session.place?.current?.id.includes('+') ?? false, 'the new record');
    await settle();
    expect(session.notice).toBeNull();
    const goTo = vi.spyOn(session, 'goToRecord').mockResolvedValue(false);
    inserted?.click();
    await until(() => session.notice === pending.recordNotShown, 'the sentence');
    // Of two only the last one tells.
    session.tell('before');
    let answer = (_isThere: boolean): void => {};
    goTo.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    goTo.mockResolvedValueOnce(true);
    inserted?.click();
    first?.click();
    answer(false);
    await settle();
    expect(session.notice).toBe('before');
    // Nor when another list came instead: the session has told why.
    session.zoomTo([id(0), 'items']);
    await settle();
    session.tell('before');
    first?.click();
    await settle();
    expect(session.notice).toBe('before');
  });

  it('older ones', async () => {
    const many = Array.from({ length: 1_005 }, (_, n) => `{"n":${n}}`);
    const one = await page({ samples: [lines('a.jsonl', many)] });
    const { backend, id } = one;
    const server = backend.server;
    for (let n = 0; n < 1_000; n++) server.pending.add(server.file(1), set(id(n), '-1'), null);
    server.pending.add(server.file(1), set(id(1_000), '-1'), null).tell();
    await settle();
    await openDrawer();
    expect(titles()).toHaveLength(1_000);
    expect(titles()[0]).toBe('Record 1,001 · n');
    const older = button(pending.showOlder, drawer());
    expect(older.hidden).toBe(false);
    older.focus();
    older.click();
    await until(() => titles().length === 1_001, 'the older one');
    expect(titles().at(-1)).toBe('Record 1 · n');
    expect(older.hidden).toBe(true);
    // The button is gone: the focus is at what it has brought.
    expect(document.activeElement).toBe(reverts().at(-1));
  });

  it('another tab adds one', async () => {
    const one = await page();
    const { other, id } = one;
    await change(one, set(id(0)), set(id(1)), set(id(2)));
    await openDrawer();
    const [, second] = drawer().querySelectorAll<HTMLElement>('.change');
    const body = drawer().querySelector('.drawer-body') as HTMLElement;
    // Each entry is 50 high: happy-dom does not lay out the page.
    vi.spyOn(HTMLElement.prototype, 'offsetTop', 'get').mockImplementation(function (this: HTMLElement) {
      return [...(this.parentElement?.children ?? [])].indexOf(this) * 50;
    });
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(50);
    body.scrollTop = 60; // the second one is the first that is seen, 10 pixels cut off
    const focused = second?.querySelector('.change-title') as HTMLElement;
    focused.focus();
    await other.ask('change.add', { file: 1, change: set(id(3)) });
    await until(() => titles().length === 4, 'the new one');
    expect(titles()[0]).toBe('Record 4 · n');
    expect([body.scrollTop, document.activeElement]).toEqual([110, focused]);
    // At the top the newest one is seen.
    body.scrollTop = 0;
    await other.ask('change.add', { file: 1, change: set(id(0), '7') });
    await until(() => titles().length === 5, 'one more');
    expect(body.scrollTop).toBe(0);
  });

  it('names in the drawer are text', async () => {
    const bad = '<img src=x onerror=alert(1)>\u202e\n';
    const clean = '<img src=x onerror=alert(1)>\ufffd ';
    await listing(
      entry(1, { kind: 'set', path: [bad], before: bad, after: bad }),
      entry(2, { kind: 'rename', path: [bad], before: bad, after: bad }),
      entry(3, { kind: 'bulk', action: { op: 'set', path: bad, text: bad }, count: 2, ...filter(bad) }),
    );
    expect(drawer().querySelector('img')).toBeNull();
    expect(drawer().textContent).not.toMatch(/[\u202e\n]/);
    expect(titles()[0]).toBe(pending.bulkSet(2, clean, clean));
    expect(codes('before')).toEqual([undefined, clean, clean]);
    expect(codes('where')).toEqual([clean, undefined, undefined]);
  });

  it('one change is taken back', async () => {
    const one = await page();
    const { session, id } = one;
    await change(one, set(id(0)), set(id(1)), set(id(2)));
    await openDrawer();
    const [, second] = reverts();
    expect([second?.getAttribute('aria-label'), second?.title]).toEqual([
      pending.revertChange,
      pending.revert,
    ]);
    second?.focus();
    second?.click();
    await until(() => titles().length === 2, 'one less');
    expect(titles()).toEqual(['Record 3 · n', 'Record 1 · n']);
    expect(document.activeElement).toBe(reverts()[1]);
    reverts()[1]?.click();
    await until(() => titles().length === 1, 'one');
    expect(document.activeElement).toBe(reverts()[0]);
    reverts()[0]?.click();
    await until(() => session.active?.pending.count === 0, 'none');
    expect(drawer().textContent).toContain(pending.nothing);
    expect(document.activeElement).toBe(button(common.close, drawer()));
    // Undo brings it back, in the drawer too.
    await session.changes.undo();
    await until(() => titles().length === 1, 'the change');
  });

  it('the drawer follows the file', async () => {
    const one = await page({ samples: [lines(), lines('b.jsonl')] });
    const { session, id, file } = one;
    const second = session.files[1] as FileTab;
    await change(one, set(id(0)));
    await openDrawer();
    expect($('pending-review').getAttribute('aria-expanded')).toBe('true');
    session.activate(second);
    expect([titles(), drawer().textContent?.includes(pending.nothing)]).toEqual([[], true]);
    session.activate(file);
    await until(() => titles().length === 1, 'the change of the first file');
    // Nothing is asked for while it is closed.
    $('pending-review').click();
    expect([drawer().hidden, $('pending-review').getAttribute('aria-expanded')]).toEqual([true, 'false']);
    const lists = one.backend.count('change.list');
    await change(one, set(id(1)));
    expect(one.backend.count('change.list')).toBe(lists);
    await openDrawer();
    expect(titles()).toHaveLength(2);
    vi.spyOn(session, 'closeAll');
    const revs = new Map([[file.info.id, file.pending.rev]]);
    await session.closeAll([...session.files], { revs });
    expect(drawer().hidden).toBe(true);
  });

  it('the drawer has the buttons of the bar', async () => {
    const stepper = new Stepper();
    const one = await page({ saving: { steps: 4, step: stepper } });
    const { session, id, backend } = one;
    await change(one, set(id(0)));
    await openDrawer();
    const footer = drawer().querySelector('footer') as HTMLElement;
    button('Discard all', footer).click();
    expect(title()).toBe(pending.discardTitle);
    // What was opened from the drawer goes with it.
    $('pending-review').click();
    expect(dialog()).toBeUndefined();
    await openDrawer();
    button('Save', footer).focus();
    button('Save', footer).click();
    await until(() => session.active?.pending.saving === 0, 'the save');
    expect(footer.textContent).toContain('Writing a new copy… 0%');
    expect(button('Save', footer).disabled).toBe(true);
    expect(reverts()[0]?.disabled).toBe(true);
    expect(document.activeElement).toBe(button('Stop', footer));
    button('Stop', footer).click();
    await until(() => session.active?.pending.saving === null, 'the end');
    expect(footer.textContent).not.toContain('Writing');
    expect(reverts()[0]?.disabled).toBe(false);
    await session.changes.undo();
    await until(() => session.active?.pending.count === 0, 'no change');
    const states = ['Discard all', 'Save'].map((name) => button(name, footer).disabled);
    expect(states).toEqual([true, true]);
    expect(backend.count('change.discard')).toBe(0);
  });
});

const itemOf = async (tab: TestTab, record: string): Promise<string> => {
  const { view } = await tab.ask('view.open', { file: 1, container: [record, 'items'], spec: null });
  const from = { fraction: 0 };
  const rows = await tab.ask('view.window', { view: view.id, from, dir: 1, count: 1, inclusive: true });
  return rows.records[0]?.id ?? '';
};
