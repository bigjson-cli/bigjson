// @vitest-environment happy-dom
// The bar of the pending changes, the drawer `Changes`, and Save.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { Editing } from '../src/editing.ts';
import type { FileTab, Place } from '../src/files.ts';
import type { Change, ErrorCode } from '../src/protocol/index.ts';
import type { DataView as RowsView } from '../src/session.ts';
import { data } from '../src/text.ts';
import { ofFile } from '../src/texts/banners.ts';
import * as common from '../src/texts/common.ts';
import { waitForSave } from '../src/texts/editing.ts';
import * as pending from '../src/texts/pending.ts';
import { wasSearched } from '../src/texts/view_bar.ts';
import { failure, type TestBackend, until } from './backend.ts';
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

/** Lets a save go on step by step, and looks before each one. */
const stepUntil = (stepper: Stepper, isTrue: () => boolean, what: string) =>
  until(() => {
    if (!isTrue()) stepper.next();
    return isTrue();
  }, what);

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

    // Both could be done, but not while a save runs.
    pushed(backend, 1, { rev: 51, undoable: true, redoable: true });
    expect(off()).toEqual([]);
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
      /^This discards 2 pending changes to .a\.jsonl.\. The file on the disk stays/,
    );
    expect(choices()).toEqual(['Cancel', 'Discard all']);
    // Not as a primary button too: its red cannot be read on the accent.
    expect(button('Discard all', dialog()).className).toBe('btn destructive');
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

  it('a yes to discard is for the changes that were asked about', async () => {
    const one = await page();
    const { backend, id, other, file } = one;
    await change(one, set(id(0)));
    $('pending-discard').click();
    expect(paragraphs()).toEqual([pending.discardText(1, 'a.jsonl')]);
    await other.ask('change.add', { file: 1, change: set(id(1)) });
    await until(() => file.pending.count === 2, 'their change');
    choose('Discard all');
    // It asks again, once, with the number of now.
    expect(document.querySelectorAll('dialog')).toHaveLength(1);
    expect(paragraphs()).toEqual([pending.discardText(2, 'a.jsonl')]);
    await settle();
    expect([backend.count('change.discard'), file.pending.count]).toEqual([0, 2]);
    choose('Discard all');
    await until(() => file.pending.count === 0, 'no change');
    expect([backend.count('change.discard'), dialog()]).toEqual([1, undefined]);

    // When they are gone meanwhile, there is nothing left to ask.
    await change(one, set(id(0)));
    $('pending-discard').click();
    await other.ask('change.undo', { file: 1 });
    await until(() => file.pending.count === 0, 'their undo');
    choose('Discard all');
    await settle();
    expect([backend.count('change.discard'), dialog()]).toEqual([1, undefined]);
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
    $('search').focus();
    await session.changes.undo();
    await until(() => !isShown('pending'), 'no change');
    expect(document.activeElement).toBe($('search'));
  });
});

describe('what an undo has done is said', () => {
  const press = (key: string, shiftKey = false) =>
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent('keydown', { key, shiftKey, ctrlKey: true, bubbles: true, cancelable: true }),
    );
  const voice = () => $('pending').nextElementSibling as HTMLElement;
  /** What was to be said is said: its timer began before this one, and is shorter. */
  const said = () => new Promise((resolve) => setTimeout(resolve, 250));

  it('by a key and by a button, and that nothing is left', async () => {
    const one = await page();
    await change(one, set(one.id(0)), set(one.id(1)));
    expect([voice().getAttribute('role'), voice().closest('[hidden]'), voice().textContent]).toEqual([
      'status',
      null,
      '',
    ]);
    press('z');
    await until(() => voice().textContent !== '', 'the sentence');
    expect(voice().textContent).toBe('Undo is done');
    $('pending-undo').click();
    expect(voice().textContent).toBe('');
    await until(() => voice().textContent !== '', 'the sentence');
    expect([voice().textContent, isShown('pending')]).toEqual(['Undo is done, nothing is pending', false]);
    press('Z', true);
    await until(() => voice().textContent === 'Redo is done', 'the sentence');
    $('pending-redo').click();
    await until(() => voice().textContent === '', 'the start');
    await until(() => voice().textContent === 'Redo is done', 'the sentence');
    // It is not true any more after another change.
    await change(one, set(one.id(2)));
    expect(voice().textContent).toBe('');
    await said();
    expect(voice().textContent).toBe('');
  });

  it.each([false, true])('of steps that come fast what they lead to, in turns: %s', async (inTurns) => {
    const one = await page();
    const { backend, session, file } = one;
    backend.inTurns = inTurns;
    /** All are sent before the first one is answered, also those for which there is nothing to do. */
    const fast = async (keys: string) => {
      backend.reply = ({ op }) => (op === 'change.undo' || op === 'change.redo' ? 'hold' : undefined);
      const before = backend.sent.length;
      for (const key of keys) press(key);
      expect(backend.sent.length - before).toBe(keys.length);
      backend.release();
      await until(() => voice().textContent !== '', `a sentence after ${keys}`);
      return [voice().textContent, file.pending.count];
    };
    await change(one, set(one.id(0)), set(one.id(1)));
    await until(() => file.pending.count === 2, 'the changes');
    expect(await fast('zz')).toEqual(['Undo is done, nothing is pending', 0]);
    expect(await fast('yyyy')).toEqual(['Redo is done', 2]);
    expect(await fast('zzzzzz')).toEqual(['Undo is done, nothing is pending', 0]);
    // The page does not know yet that there will be something to undo.
    expect(await fast('yyyyyyzzzzz')).toEqual(['Undo is done, nothing is pending', 0]);
    expect(await fast('yyzzzzyyyyy')).toEqual(['Redo is done', 2]);
    expect(await fast('zyyy')).toEqual(['Redo is done', 2]);
    // The first one is answered, and nothing was said of it yet when the second one is sent.
    await said(); // so that the redo is over
    press('z');
    await until(() => file.pending.count === 1, 'the first undo');
    backend.reply = ({ op }) => (op === 'change.undo' ? 'hold' : undefined);
    press('z');
    await said();
    expect(voice().textContent).toBe('');
    backend.release();
    await until(() => voice().textContent !== '', 'a sentence');
    expect(voice().textContent).toBe('Undo is done, nothing is pending');
    expect(await fast('yy')).toEqual(['Redo is done', 2]);
    // A key that is held beyond the end does not take the sentence away.
    await session.changes.undo();
    expect(await fast('z')).toEqual(['Undo is done, nothing is pending', 0]);
    press('z');
    await said();
    expect(voice().textContent).toBe('Undo is done, nothing is pending');
  });

  it('nothing is said when nothing was done', async () => {
    const one = await page();
    const { backend, session } = one;
    const thenChange = async (json: string) => {
      await change(one, set(one.id(0), json));
      await said();
      expect(voice().textContent).toBe('');
    };
    press('z');
    await until(() => backend.count('change.undo') === 1, 'the request');
    await thenChange('10');
    press('y');
    await until(() => backend.count('change.redo') === 1, 'the request');
    await thenChange('11');
    // Refused, with something to bring back.
    await session.changes.undo();
    await settle();
    backend.reply = ({ op }) => (op === 'change.redo' ? failure('internal', 'It broke') : undefined);
    press('y');
    await until(() => session.notice === 'It broke', 'the refusal');
    backend.reply = () => undefined;
    await thenChange('12');
    // Another tab was faster, and there was nothing left to take back.
    backend.reply = ({ op }) => (op === 'change.undo' ? {} : undefined);
    press('z');
    await said();
    expect(voice().textContent).toBe('');
  });

  it('nothing is said of a file that is not on the screen any more', async () => {
    const one = await page({ samples: [lines(), lines('b.jsonl')] });
    const { backend, session, file } = one;
    const other = session.files[1] as FileTab;
    await change(one, set(one.id(0)), set(one.id(1)));
    backend.reply = ({ op }) => (op === 'change.undo' ? 'hold' : undefined);
    press('z');
    session.activate(other);
    backend.release();
    await until(() => file.pending.count === 1, 'the undo');
    await said();
    expect(voice().textContent).toBe('');
    // Nor does a sentence stay when another file comes.
    session.activate(file);
    press('z');
    await until(() => voice().textContent !== '', 'the sentence');
    session.activate(other);
    expect(voice().textContent).toBe('');
  });

  it('the answer to a step of another file does not end that of this one', async () => {
    const one = await page({ samples: [lines(), lines('b.jsonl')] });
    const { backend, session, file } = one;
    const other = session.files[1] as FileTab;
    await change(one, set(one.id(0)));
    session.activate(other);
    await until(() => Boolean(other.place.windows), 'the other view');
    await change(one, set(backend.server.file(other.info.id).root.record(0).id));
    await until(() => other.pending.count === 1, 'its change');
    session.activate(file);
    backend.reply = ({ op }) => (op === 'change.undo' ? 'hold' : undefined);
    press('z');
    session.activate(other);
    press('z');
    await until(() => backend.count('change.undo') === 2, 'both requests');
    const last = backend.requests('change.undo').at(-1)?.id;
    backend.keepsBack = (message) => 're' in message && message.re === last;
    backend.release();
    await until(() => file.pending.count === 0, 'the undo of the first file');
    await said();
    expect(voice().textContent).toBe('');
    backend.letIn();
    await until(() => voice().textContent !== '', 'the sentence');
    expect(voice().textContent).toBe('Undo is done, nothing is pending');
  });

  it('the line is said behind it, for whoever is on the records', async () => {
    const sayCurrent = vi.fn();
    const one = await page({}, undefined, { sayCurrent });
    await change(one, set(one.id(0)), set(one.id(1)));
    $('pending-undo').focus();
    $('pending-undo').click();
    await until(() => voice().textContent !== '', 'the sentence');
    expect(sayCurrent).not.toHaveBeenCalled();
    $('viewport').focus();
    press('z');
    await until(() => sayCurrent.mock.calls.length === 1, 'the line');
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

  it('one whose value or record is gone is marked', async () => {
    const one = await listing(entry(1, { kind: 'delete' }), {
      ...entry(2, { kind: 'set', path: ['a'], before: '1', after: '2' }),
      rests: true,
    });
    const notes = () =>
      [...drawer().querySelectorAll('.change')].map((row) => row.querySelector('.form-note')?.textContent);
    // The newest is on top.
    expect(notes()).toEqual(['Its value or record is gone. Save leaves this change out.', undefined]);
    // It counts as before.
    expect(text('pending-text')).toBe('2 pending changes');
    // A step can bring back what it belongs to.
    one.backend.reply = ({ op }) =>
      op === 'change.list'
        ? {
            changes: [entry(2, { kind: 'set', path: ['a'], before: '1', after: '2' })],
            ...{ rev: 9, undoable: true, redoable: false },
          }
        : undefined;
    pushed(one.backend, 1, { rev: 9 });
    await settle();
    expect(notes()).toEqual([undefined]);
  });

  it('a change is taken back by the state of the list that has shown it', async () => {
    const one = await listing(entry(1, { kind: 'delete' }));
    one.backend.sent.length = 0;
    // Nobody has listed them since.
    one.backend.reply = ({ op }) => (op === 'change.list' ? 'hold' : undefined);
    pushed(one.backend, 1, { rev: 9 });
    reverts()[0]?.click();
    expect(one.backend.requests('change.revert')).toMatchObject([{ seq: 1, rev: 2 }]);
  });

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
          ...filter('n > 3', [{ text: 'm' }, { text: 'k', rest: true }, { text: 'Pay', search: true }]),
        },
        pending.bulkRename(2, 'b', 'a'),
        undefined,
        undefined,
        ['m', 'The rest of k', wasSearched('Pay'), 'n > 3'],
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
    session.tell(data('before'));
    let answer = (_isThere: boolean): void => {};
    goTo.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    goTo.mockResolvedValueOnce(true);
    inserted?.click();
    first?.click();
    answer(false);
    await settle();
    expect(session.notice).toBe('before');
    // Nor without a connection: the banner speaks of that.
    const state = vi.spyOn(session.client, 'state', 'get').mockReturnValue('reconnecting');
    goTo.mockResolvedValueOnce(false);
    first?.click();
    await settle();
    expect(session.notice).toBe('before');
    state.mockRestore();
    // Nor when another list came instead: the session has told why.
    session.zoomTo([id(0), 'items']);
    await settle();
    session.tell(data('before'));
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
    const offsetTop = vi.spyOn(HTMLElement.prototype, 'offsetTop', 'get');
    offsetTop.mockImplementation(function (this: HTMLElement) {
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
    // The progress of a save is told many times: nothing is measured for it.
    offsetTop.mockClear();
    one.session.emit('changes');
    expect(offsetTop).not.toHaveBeenCalled();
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
    expect((document.activeElement as HTMLElement).title).toBe(common.close);
    expect(drawer().querySelector('h2')?.textContent).toBe(pending.changes);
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

  it('a list that cannot be read is asked for once', async () => {
    const one = await page({}, (backend) => {
      backend.reply = ({ op }) => (op === 'change.list' ? failure('internal', 'It broke') : undefined);
    });
    const { backend, session } = one;
    pushed(backend, 2);
    await openDrawer();
    expect([backend.count('change.list'), session.notice]).toEqual([1, 'It broke']);
    session.emit('changes');
    session.emit('files');
    await settle();
    expect(backend.count('change.list')).toBe(1);
    // Another change, or the drawer opened anew, is a new reason to ask.
    pushed(backend, 3);
    await settle();
    expect(backend.count('change.list')).toBe(2);
    $('pending-review').click();
    await openDrawer();
    expect(backend.count('change.list')).toBe(3);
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

describe('Save', () => {
  /** `Ctrl S`, from wherever the focus is. */
  const save = () =>
    document.body.dispatchEvent(
      new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true }),
    );
  const toast = () => document.querySelector('.toast')?.textContent;

  it('a save shows its progress', async () => {
    const stepper = new Stepper();
    const one = await page({ samples: [lines(), lines('b.jsonl')], saving: { steps: 2, step: stepper } });
    const { session, backend, id } = one;
    await change(one, set(id(0)));
    save();
    await until(() => text('pending-text') === 'Writing a new copy… 0%', 'the start');
    const line = $('pending-progress');
    expect([line.hidden, line.style.width]).toEqual([false, '0%']);
    // Another event does not put the same words there again: they would be said twice.
    const words = $('pending-text').firstChild;
    session.emit('changes');
    expect($('pending-text').firstChild).toBe(words);
    // A reader hears the begin and the end, and not each percent.
    const live = () => $('pending-text').getAttribute('aria-live');
    expect([$('pending-text').getAttribute('role'), live()]).toEqual(['status', 'polite']);
    await stepUntil(stepper, () => !text('pending-text').endsWith(' 0%'), 'the half');
    expect(text('pending-text')).toMatch(/^Writing a new copy… (49|50)%$/);
    expect(line.style.width).toMatch(/^(49|50)[.%]/);
    expect(live()).toBe('off');
    $('pending-stop').click();
    await until(() => text('pending-text') === '1 pending change', 'the end');
    // The user has stopped it: nobody has to say so.
    expect([session.notice, dialog()]).toEqual([null, undefined]);
    expect([line.hidden, live()]).toEqual([true, 'polite']);

    save();
    // A second press is no second save.
    save();
    await stepUntil(stepper, () => !isShown('pending'), 'the end');
    expect([session.notice, toast()]).toEqual([pending.saved, pending.saved]);
    expect(pending.saved).toBe('Saved');
    expect(backend.count('save')).toBe(2);
  });

  it('another tab was faster', async () => {
    const stepper = new Stepper();
    const one = await page({ saving: { steps: 1, step: stepper } });
    const { session, backend, other, id, file } = one;
    await change(one, set(id(0)));
    backend.reply = ({ op }) => (op === 'save' ? 'hold' : undefined);
    save();
    await until(() => backend.count('save') === 1, 'the request');
    const theirs = other.ask('save', { file: 1 });
    await until(() => other.events.some(({ ev }) => ev === 'save.progress'), 'their save');
    await settle();
    expect(isShown('pending-stop')).toBe(true);
    backend.release();
    await until(() => session.notice === waitForSave, 'the refusal');
    // Theirs goes on, and cannot be stopped here.
    expect([file.pending.saving, isShown('pending-stop')]).toEqual([0, false]);
    await stepUntil(stepper, () => file.pending.saving === null, 'the end');
    await theirs;
  });

  it('the yes of another tab stops it', async () => {
    const stepper = new Stepper();
    const one = await page({ samples: [lines(), lines('b.jsonl')], saving: { steps: 3, step: stepper } });
    const { session, other, id, file } = one;
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    await change(one, set(id(0)));
    // One that was stopped here says nothing of the next one.
    save();
    await until(() => file.pending.saving !== null, 'the first save');
    $('pending-stop').click();
    await until(() => file.pending.saving === null, 'its end');
    expect(notices).toEqual([]);
    save();
    await until(() => file.pending.saving !== null, 'the second save');
    const switched = { name: 'theirs', files: 'none' } as const;
    // The server takes a yes only from somebody who was asked.
    await expect(other.ask('session.create', switched)).rejects.toMatchObject({ code: 'busy' });
    await other.ask('session.create', { ...switched, force: true });
    await until(() => session.files.length === 0, 'the switch');
    await settle();
    expect(notices).toContain('\u2068a.jsonl\u2069 is no longer open. Check whether it was saved.');
  });

  it.each(['a new session', 'one that is there'])(
    'who stops it with a yes of their own is not told: %s',
    async (how) => {
      const stepper = new Stepper();
      const one = await page({
        saving: { steps: 3, step: stepper },
        sessions: [{ name: 'there', files: [] }],
      });
      const { session, id, file } = one;
      const there = (await session.sessions()).sessions[0]?.id ?? '';
      const notices: (string | null)[] = [];
      session.on('notice', () => notices.push(session.notice));
      await change(one, set(id(0)));
      save();
      await until(() => file.pending.saving !== null, 'the save');
      const go = (force: boolean) =>
        how === 'a new session'
          ? session.createSession('mine', 'none', force)
          : session.openSession(there, force);
      await expect(go(false)).rejects.toMatchObject({ code: 'busy' });
      await go(true);
      await settle();
      expect([session.files.includes(file), notices]).toEqual([false, []]);
    },
  );

  it.each(['a new session', 'one that is there'])(
    'a yes that the server refuses stops nothing, and that of another tab is told: %s',
    async (how) => {
      const stepper = new Stepper();
      const one = await page({
        saving: { steps: 3, step: stepper },
        sessions: [{ name: 'there', files: [] }],
      });
      const { session, backend, other, id, file } = one;
      const there = (await session.sessions()).sessions[0]?.id ?? '';
      const notices: (string | null)[] = [];
      session.on('notice', () => notices.push(session.notice));
      await change(one, set(id(0)));
      save();
      await until(() => file.pending.saving !== null, 'the save');
      backend.reply = ({ op }) => (op.startsWith('session.') ? failure('exists') : undefined);
      const mine =
        how === 'a new session'
          ? session.createSession('mine', 'none', true)
          : session.openSession(there, true);
      await expect(mine).rejects.toMatchObject({ code: 'exists' });
      expect(file.pending.saving).not.toBeNull();
      const switched = { name: 'theirs', files: 'none' } as const;
      await expect(other.ask('session.create', switched)).rejects.toMatchObject({ code: 'busy' });
      await other.ask('session.create', { ...switched, force: true });
      await until(() => session.files.length === 0, 'the switch');
      await settle();
      expect(notices).toContain(pending.closedWhileSaving('a.jsonl'));
    },
  );

  it('a save of a file that is not on the screen any more names it', async () => {
    const stepper = new Stepper();
    const one = await page({ samples: [lines(), lines('b.jsonl')], saving: { steps: 1, step: stepper } });
    const { session, id, file } = one;
    await change(one, set(id(0)));
    save();
    await until(() => file.pending.saving === 0, 'the start');
    session.activate(session.files[1] as FileTab);
    expect(isShown('pending')).toBe(false);
    await stepUntil(stepper, () => session.notice !== null, 'the message');
    expect(session.notice).toBe(ofFile('a.jsonl', pending.saved));
  });

  it('each failure has its dialog', async () => {
    const one = await page();
    const { session, backend, id, file } = one;
    const answer = (code: ErrorCode, message: string) => {
      backend.reply = ({ op }) => (op === 'save' ? failure(code, message) : undefined);
    };
    await change(one, set(id(0)));

    // Why Save cannot do it leads to Save as.
    for (const code of ['no_space', 'cannot_replace', 'locked'] as const) {
      answer(code, `Because of ${code}.\u202e`);
      save();
      await until(() => title() === pending.saveAsTitle, code);
      expect(paragraphs()[0]).toBe(`Because of ${code}.\ufffd`);
      choose('Cancel');
    }

    answer('write_failed', 'The disk is broken');
    save();
    await until(() => title() === pending.notSaved('a.jsonl'), 'the reason');
    expect(title()?.replace(/[\u2068\u2069]/g, '')).toBe('a.jsonl was not saved');
    expect(paragraphs()).toEqual([
      'The disk is broken',
      'Your file is unchanged and your changes are still pending',
    ]);
    expect(choices()).toEqual(['Close']);
    choose('Close');
    // Of no other failure is it known that the file is as it was.
    answer('internal', 'Something is wrong');
    save();
    await until(() => title() === pending.notSaved('a.jsonl'), 'the reason');
    expect(paragraphs()).toEqual(['Something is wrong']);
    choose('Close');

    answer('changed', 'The file changed since it was opened');
    save();
    await until(() => title() === pending.notSaved('a.jsonl'), 'the reason');
    expect(paragraphs()).toEqual(['The file changed since it was opened']);
    expect(choices()).toEqual(['Cancel', 'Export pending changes', 'Reload']);
    const exported = vi.spyOn(session.changes, 'exportChanges').mockResolvedValue();
    choose('Export pending changes');
    expect(exported).toHaveBeenCalledExactlyOnceWith(file);
    // Reload loses the changes, so it asks.
    save();
    await until(() => title() === pending.notSaved('a.jsonl'), 'the reason');
    choose('Reload');
    expect(title()).toBe(pending.readAgain('a.jsonl'));
    choose('Cancel');
    expect(backend.count('file.reload')).toBe(0);
    // The bytes of before can be read when another file has taken the place of this one.
    backend.push({ ev: 'file.changed', file: 1, what: 'changed', canSaveAs: true });
    save();
    await until(() => title() === pending.notSaved('a.jsonl'), 'the reason');
    expect(choices()).toEqual(['Cancel', 'Save as…', 'Export pending changes', 'Reload']);
    choose('Save as…');
    expect(title()).toBe(pending.saveAsTitle);
    choose('Cancel');

    // What needs no dialog.
    for (const [code, told] of [
      ['saving', true],
      ['disconnected', true],
      ['bad_request', false],
    ] as const) {
      session.tell(data('before'));
      answer(code as ErrorCode, `It was ${code}`);
      const before = backend.count('save');
      save();
      await until(() => backend.count('save') > before && file.pending.saving === null, code);
      await settle();
      expect([session.notice, dialog()]).toEqual([told ? `It was ${code}` : 'before', undefined]);
    }
    // Nobody here has stopped it. The program says the second when another session is opened.
    for (const code of ['cancelled', 'not_open'] as const) {
      session.tell(data('before'));
      answer(code, `It was ${code}`);
      save();
      await until(() => session.notice !== 'before', code);
      expect([session.notice, dialog()]).toEqual([pending.closedWhileSaving('a.jsonl'), undefined]);
    }
    expect(file.pending.count).toBe(1);
  });

  it('a file that grows', async () => {
    const one = await page();
    const { backend, id, file } = one;
    await change(one, set(id(0)));
    backend.server.changeOnDisk(1, 'grown');
    save();
    await until(() => title() === pending.saveAnywayTitle('a.jsonl'), 'the question');
    expect(paragraphs()).toEqual([
      'a.jsonl is still being written to. What is added after the save is lost if that program keeps the file open.',
    ]);
    expect(choices()).toEqual(['Cancel', 'Save anyway']);
    choose('Cancel');
    expect([backend.count('save'), file.pending.count]).toEqual([1, 1]);
    save();
    await until(() => title() === pending.saveAnywayTitle('a.jsonl'), 'the question');
    choose('Save anyway');
    await until(() => toast() === pending.saved, 'the save');
    expect(backend.requests('save').map(({ force }) => force)).toEqual([undefined, undefined, true]);
    expect(file.pending.count).toBe(0);
  });

  it('piped data and copies', async () => {
    for (const [more, path] of [
      [{ name: 'stdin', input: 'ended', path: '/tmp/bigjson/copy-1' }, 'stdin'],
      [{ name: 'dropped.jsonl', path: '/tmp/bigjson/copy-2' }, 'dropped.jsonl'],
    ] as const) {
      const one = await page();
      const { session, backend, id } = one;
      await change(one, set(id(0)));
      backend.push({
        ev: 'files.updated',
        files: session.files.map(({ info }) => ({ ...info, ...more })),
      });
      const reason = 'bigjson deletes this copy. Use Save as.';
      backend.reply = ({ op }) => (op === 'save' ? failure('cannot_replace', reason) : undefined);
      save();
      await until(() => title() === pending.saveAsTitle, 'the dialog');
      expect(paragraphs()[0]).toBe(reason);
      // Its folder is one of the program: nobody wants a file there.
      expect(dialog().querySelector('input')?.value).toBe(path);
      closePages();
    }
  });

  it('a save while a value is typed', async () => {
    const one = await page();
    const { session, backend, id, file } = one;
    await change(one, set(id(0)));
    let answer = (_isCommitted: boolean): void => {};
    const editing = session.editors?.editing as Editing;
    const commit = vi
      .spyOn(editing, 'commit')
      .mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    save();
    save();
    await settle();
    expect([commit.mock.calls.length, backend.count('save')]).toEqual([1, 0]);
    answer(false);
    await settle();
    expect([backend.count('save'), session.notice]).toEqual([0, null]);

    $('pending-save').click();
    expect(commit).toHaveBeenCalledTimes(2);
    answer(true);
    await until(() => session.notice === pending.saved, 'the save');
    expect([backend.count('save'), file.pending.count]).toEqual([1, 0]);
  });

  it('a save says that it does not take the text in the JSON editor', async () => {
    const one = await page();
    const { session, backend, id } = one;
    const draft = (text?: string) => {
      session.editors?.editor.insert(null, true);
      if (session.place?.editor && text) session.place.editor.text = text;
    };
    // Nobody has changed the text: there is nothing to say.
    draft();
    save();
    await settle();
    expect(session.notice).toBeNull();
    draft('{"new":1}');
    save();
    await until(() => session.notice !== null, 'the word');
    expect([session.notice, backend.count('save')]).toEqual([pending.draftNotSaved, 0]);
    await change(one, set(id(0)));
    save();
    await until(() => session.notice !== pending.draftNotSaved, 'the save');
    expect(session.notice).toBe(pending.savedWithoutDraft);
    expect(session.place?.editor?.text).toBe('{"new":1}');
    draft();
    await change(one, set(id(0), '11'));
    save();
    await until(() => session.notice !== pending.savedWithoutDraft, 'the save');
    expect(session.notice).toBe(pending.saved);
  });

  it('nothing to save', async () => {
    const one = await page();
    const { session, backend, id } = one;
    save();
    await settle();
    expect([backend.count('save'), session.notice, dialog()]).toEqual([0, null, undefined]);
    await change(one, set(id(0)));
    Object.assign(session.client.hello as object, { readOnly: true });
    save();
    await settle();
    expect([backend.count('save'), session.notice]).toEqual([0, null]);
  });
});

const itemOf = async (tab: TestTab, record: string): Promise<string> => {
  const { view } = await tab.ask('view.open', { file: 1, container: [record, 'items'], spec: null });
  const from = { fraction: 0 };
  const rows = await tab.ask('view.window', { view: view.id, from, dir: 1, count: 1, inclusive: true });
  return rows.records[0]?.id ?? '';
};
