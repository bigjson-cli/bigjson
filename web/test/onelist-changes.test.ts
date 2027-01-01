// @vitest-environment happy-dom
// The bar, the drawer `Changes`, Undo, Save and Discard all with several files in view, on the real
// page and the demo server. The records of all files have the same ids.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { Editing } from '../src/editing.ts';
import type { FileTab, LineRef } from '../src/files.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import { Session } from '../src/session.ts';
import { waitForSave } from '../src/texts/editing.ts';
import * as pending from '../src/texts/pending.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { button, closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

let session: Session;
let backend: TestBackend;
const tabs: TestTab[] = [];

const sample = (name: string, records = 3): SampleFile => ({
  ...fileOf(Array.from({ length: records }, (_, n) => `{"f":"${name}","n":${n}}`)),
  name: `${name}.jsonl`,
});
async function open(names: readonly string[] = ['a', 'b', 'c'], options: DemoOptions = {}): Promise<void> {
  document.body.replaceChildren();
  backend = new TestBackend(
    new DemoServer({ samples: names.map((name) => sample(name)), sessions: [], ...options }),
  );
  await openTab();
}
/** The page is loaded, or loaded again. */
async function openTab(): Promise<void> {
  buildLayout(document.body);
  session = new Session(testClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  await session.start();
  await settle();
}
async function reload(): Promise<void> {
  closePages();
  session.client.close();
  giveSizes(); // which went with the page
  document.body.replaceChildren();
  await openTab();
}
beforeEach(() => giveSizes());
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
  closePages();
  session.client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const file = (at: number) => session.files[at] as FileTab;
const idOf = (at: number) => file(at).info.id;
async function view(...at: number[]): Promise<void> {
  session.choose({ files: at.map(idOf), before: null, last: null });
  await settle();
}
const editing = () => session.editors?.editing as Editing;
/** The line of a record, without a look at the screen. */
const line = (at: number, record = 0): LineRef => ({
  ...{ id: backend.server.file(idOf(at)).root.record(record).id, key: '[]', path: [], kind: 'compact' },
  ...(session.isOneOfSeveral && { file: idOf(at) }),
});
/** Deletes a record of a file, as the page does it. */
async function remove(at: number, record = 0): Promise<void> {
  const ref = line(at, record);
  await until(() => Boolean(session.placeOf(ref)?.windows?.record(ref.id)), 'the record');
  editing().remove(ref);
  await settle();
}
/** Another tab deletes one. */
async function other(at: number, record: number): Promise<void> {
  if (tabs.length === 0) {
    const tab = connect(backend.server);
    tabs.push(tab);
    await tab.ask('hello', {});
  }
  const { id } = backend.server.file(idOf(at)).root.record(record);
  await tabs[0]?.ask('change.add', { file: idOf(at), change: { kind: 'delete', container: [], id } });
  await settle();
}
const plain = (text: string | null | undefined) => text?.replace(/[\u2068\u2069]/g, '') ?? null;
const said = () => ($('pending').hidden ? null : plain($('pending-text').textContent));
const counts = () => session.files.map(({ pending }) => pending.count);
const isOff = (name: string) => ($(`pending-${name}`) as HTMLButtonElement).disabled;
const press = (key: string, init: KeyboardEventInit = {}) =>
  document.body.dispatchEvent(
    new KeyboardEvent('keydown', { key, ctrlKey: true, bubbles: true, cancelable: true, ...init }),
  );
const walks = () =>
  backend.sent.flatMap((message) =>
    message.op === 'change.undo' || message.op === 'change.redo'
      ? [`${message.op.slice(7)} ${session.files.findIndex(({ info }) => info.id === message.file)}`]
      : [],
  );
const dialog = () => [...document.querySelectorAll('dialog')].at(-1) as HTMLDialogElement | undefined;
const title = () => plain(dialog()?.querySelector('h2')?.textContent);
const asks = () => plain(dialog()?.querySelector('.dialog-body p')?.textContent);
const choose = (name: string) => button(name, dialog()?.querySelector('footer') as HTMLElement).click();
const voice = () => $('pending').nextElementSibling as HTMLElement;
const toldNow = () => plain(session.notice);

describe('the bar', () => {
  it('counts the files in view, and tells of those out of view', async () => {
    await open();
    await view(0, 1);
    expect(said()).toBeNull();
    await remove(1);
    expect(said()).toBe('1 change in b.jsonl');
    await remove(1, 1);
    expect(said()).toBe('2 changes in b.jsonl');
    await remove(0);
    expect(said()).toBe('3 changes in 2 files');
    await other(2, 0);
    expect(said()).toBe('3 changes in 2 files · 1 out of view');
    expect($('pending-text').title).toBe($('pending-text').textContent);
    await view(1, 2);
    expect(said()).toBe('3 changes in 2 files · 1 out of view');
    await view(0, 2);
    expect(said()).toBe('2 changes in 2 files · 2 out of view');
    // With one file it is as ever.
    await view(1);
    expect(said()).toBe('2 pending changes');
    expect($('pending-text').hasAttribute('title')).toBe(false);
  });

  it('only files out of view have changes: nothing can be done here', async () => {
    await open();
    await view(0, 1, 2);
    await remove(0);
    await remove(0, 1);
    await view(1, 2);
    expect(said()).toBe('2 changes in files out of view');
    expect(['review', 'undo', 'redo', 'discard', 'save'].map(isOff)).toEqual([false, true, true, true, true]);
    const { length } = backend.sent;
    press('z');
    press('y');
    press('s');
    await settle();
    // Others are sent by timers.
    const isChange = ({ op }: { op: string }) => op.startsWith('change.') || op.startsWith('save');
    expect(backend.sent.slice(length).filter(isChange)).toEqual([]);
    expect(counts()).toEqual([2, 0, 0]);
    await view(0, 1);
    press('z');
    await settle();
    await view(1, 2);
    expect(said()).toBe('1 change in a file out of view');
  });
});

describe('Undo and Redo', () => {
  it('go through the steps in the order in which they were made', async () => {
    await open();
    // Also those that were made with one file in view.
    await view(2);
    await remove(2);
    await view(0, 1, 2);
    for (const [at, record] of [
      [0, 0],
      [1, 0],
      [0, 1],
      [1, 1],
    ] as const)
      await remove(at, record);
    for (let left = 0; left < 5; left++) {
      $('pending-undo').click();
      await settle();
    }
    expect(walks()).toEqual(['undo 1', 'undo 0', 'undo 1', 'undo 0', 'undo 2']);
    expect(counts()).toEqual([0, 0, 0]);
    press('z');
    for (let left = 0; left < 5; left++) press(left % 2 ? 'y' : 'Z', { shiftKey: left % 2 === 0 });
    await settle();
    await settle();
    expect(walks().slice(5)).toEqual(['redo 2', 'redo 0', 'redo 1', 'redo 0', 'redo 1']);
    expect(counts()).toEqual([2, 2, 1]);
  });

  it.each([false, true])('each step once, however fast the keys come, in turns: %s', async (inTurns) => {
    await open();
    await view(0, 1, 2);
    for (const record of [0, 1, 2]) for (const at of [0, 1, 2]) await remove(at, record);
    backend.inTurns = inTurns;
    for (let left = 0; left < 7; left++) press('z');
    press('y');
    press('y');
    press('z');
    await until(() => walks().length === 10, 'all steps');
    await until(() => counts().join() === '2,1,0' || counts().join() === '1,1,1', 'the changes');
    expect(walks()).toEqual([
      ...['undo 2', 'undo 1', 'undo 0', 'undo 2', 'undo 1', 'undo 0', 'undo 2'],
      ...['redo 2', 'redo 0', 'undo 0'],
    ]);
    await until(() => counts().join() === '1,1,1', 'the changes');
  });

  it('a step in a file out of view is passed over, and stays', async () => {
    await open();
    await view(0, 1, 2);
    await remove(0);
    await remove(1);
    await remove(2);
    await view(0, 1);
    press('z');
    press('z');
    press('z');
    await settle();
    await settle();
    expect(walks()).toEqual(['undo 1', 'undo 0']);
    expect(counts()).toEqual([0, 0, 1]);
    await view(0, 1, 2);
    press('z');
    await settle();
    expect(counts()).toEqual([0, 0, 0]);
  });

  it('steps of another tab come after the own ones, those of the first file first', async () => {
    await open();
    await view(0, 1, 2);
    await other(1, 2);
    await other(1, 1);
    await remove(2);
    await other(0, 2);
    backend.inTurns = true;
    for (let left = 0; left < 6; left++) press('z');
    await until(() => counts().join() === '0,0,0', 'no change');
    await settle();
    expect(walks()).toEqual(['undo 2', 'undo 0', 'undo 1', 'undo 1']);
  });

  it('a save ends the steps of its file: what others change there later comes at last', async () => {
    await open();
    await view(0);
    await remove(0);
    await view(1);
    await remove(1);
    press('s');
    await until(() => toldNow() === pending.saved, 'the message');
    await settle();
    await other(1, 1);
    await view(0, 1);
    press('z');
    press('z');
    await until(() => counts().join() === '0,0,0', 'no change');
    expect(walks()).toEqual(['undo 0', 'undo 1']);
  });

  it('after a reload of the page nothing is known of the order, and nothing is lost', async () => {
    await open();
    await view(0, 1, 2);
    await remove(1);
    await remove(2);
    await remove(1, 1);
    backend.sent.length = 0;
    await reload();
    await view(0, 1, 2);
    expect(said()).toBe('3 changes in 2 files');
    expect([isOff('undo'), isOff('redo')]).toEqual([false, true]);
    // It was asked what can be taken back, and not for the changes.
    const lists = backend.requests('change.list').filter(({ before }) => before !== 0);
    expect(lists).toEqual([]);
    for (let left = 0; left < 3; left++) press('z');
    await until(() => counts().join() === '0,0,0', 'no change');
    expect(walks()).toEqual(['undo 1', 'undo 1', 'undo 2']);
    // A key that comes before the page has heard what can be taken back.
    await remove(1);
    await remove(2);
    await reload();
    expect(counts()).toEqual([0, 1, 1]);
    backend.inTurns = true;
    session.choose({ files: [0, 1, 2].map(idOf), before: null, last: null });
    press('z');
    press('z');
    await until(() => counts().join() === '0,0,0', 'no change');
  });

  it('a change that is sent after the keys is not taken back by them', async () => {
    await open();
    await view(0, 1);
    await remove(0);
    await remove(1);
    press('z');
    press('z');
    editing().remove(line(1, 2));
    await settle();
    await settle();
    expect(walks()).toEqual(['undo 1', 'undo 0']);
    expect(counts()).toEqual([0, 1, 0]);
  });

  it('a refused step names its file, and stays', async () => {
    await open();
    await view(0, 1);
    await remove(0);
    await remove(1);
    backend.reply = ({ op }) => (op === 'change.undo' ? failure('internal', 'It broke') : undefined);
    press('z');
    await until(() => toldNow() === 'b.jsonl: It broke', 'the refusal');
    backend.reply = () => undefined;
    press('z');
    press('z');
    await settle();
    await settle();
    expect(walks()).toEqual(['undo 1', 'undo 1', 'undo 0']);
  });

  it('what was done is said, and whether anything is left', async () => {
    await open();
    await view(0, 1, 2);
    await remove(0);
    await remove(1);
    press('z');
    await until(() => voice().textContent !== '', 'the sentence');
    expect(voice().textContent).toBe('Undo is done');
    press('z');
    await until(() => voice().textContent === 'Undo is done, nothing is pending', 'the sentence');
    press('y');
    await until(() => voice().textContent === 'Redo is done', 'the sentence');
    // Another choice of files: it is not about these.
    await view(1, 2);
    expect(voice().textContent).toBe('');
    // Others are left out of view.
    await remove(1);
    press('z');
    await until(() => voice().textContent !== '', 'the sentence');
    expect(voice().textContent).toBe('Undo is done');
  });
});

describe('the drawer', () => {
  const sections = () => [...$('drawer').querySelectorAll<HTMLElement>('.changes-file')];
  const heads = () =>
    sections().map((section) => [
      plain(section.querySelector('h3')?.textContent),
      section.querySelector('.changes-count')?.textContent,
      [...section.querySelectorAll('.change-title')].map(({ textContent }) => textContent),
    ]);
  const away = () => $('drawer').querySelector<HTMLElement>('.changes-away') as HTMLElement;
  const review = async () => {
    $('pending-review').click();
    await settle();
  };

  it('has the changes of each file under its name, in the order of the list', async () => {
    await open();
    await view(0, 1, 2);
    await remove(2);
    await remove(0);
    await remove(0, 2);
    await view(0, 2);
    await review();
    expect(heads()).toEqual([
      ['a.jsonl', '2', ['Record 3 · deleted', 'Record 1 · deleted']],
      ['c.jsonl', '1', ['Record 1 · deleted']],
    ]);
    const [first] = sections();
    expect(first?.querySelector('h3')?.title).toBe(file(0).info.path);
    expect(plain(first?.querySelector('ul')?.getAttribute('aria-label'))).toBe('a.jsonl');
    expect(away().hidden).toBe(true);
    await view(0, 1);
    expect(heads().map(([name]) => name)).toEqual(['a.jsonl']);
    expect(away().textContent).toBe('1 more change in a file out of view');
    await view(1);
    // As ever: no name, and nothing of the others.
    expect([sections(), away().hidden]).toEqual([[], true]);
    expect($('drawer').textContent).toContain(pending.nothing);
    await view(1, 2);
    await view(0);
    expect([...$('drawer').querySelectorAll('.change-title')]).toHaveLength(2);
    expect(sections()).toEqual([]);
  });

  it('a file whose last change goes has no name there any more', async () => {
    await open();
    await view(0, 1);
    await remove(0);
    await remove(1);
    await review();
    sections()[0]?.querySelector<HTMLElement>('.change .icon-btn')?.focus();
    sections()[0]?.querySelector<HTMLElement>('.change .icon-btn')?.click();
    await settle();
    expect(backend.requests('change.revert')).toMatchObject([{ file: idOf(0) }]);
    expect(heads().map(([name]) => name)).toEqual(['b.jsonl']);
    expect(counts()).toEqual([0, 1, 0]);
    // The focus is at the next one.
    expect(document.activeElement).toBe(sections()[0]?.querySelector('.change .icon-btn'));
    press('z');
    await settle();
    // A revert is a step, and this tab made it last.
    expect(counts()).toEqual([1, 1, 0]);
  });

  it('a click on a change goes to its record among the others', async () => {
    await open();
    await view(0, 1, 2);
    await remove(0, 1);
    await remove(1, 1);
    await review();
    sections()[1]?.querySelector<HTMLElement>('button.change-title')?.click();
    await until(() => session.view.current?.file === idOf(1), 'the record');
    expect(session.view.current).toMatchObject({ file: idOf(1), id: line(1, 1).id });
    expect(session.inView).toHaveLength(3);
    await settle();
    expect(toldNow()).toBeNull();
    // One that a filter hides: the sentence of before. It was changed before the filter came.
    await session.setFilter('n == 0');
    await settle();
    sections()[0]?.querySelector<HTMLElement>('button.change-title')?.click();
    await until(() => toldNow() === pending.recordNotShown, 'the sentence');
    expect(session.inView).toHaveLength(3);
  });

  it('a click leads also to a file far away that nobody has come to yet', async () => {
    const names = Array.from({ length: 60 }, (_, at) => `f${String(at).padStart(2, '0')}`);
    await open(names);
    await other(50, 1);
    await view(...names.keys());
    await review();
    expect(file(50).place.windows).toBeNull();
    sections()[0]?.querySelector<HTMLElement>('button.change-title')?.click();
    await until(() => session.view.current?.file === idOf(50), 'the record');
    await settle();
    const { id } = line(50, 1);
    expect(session.view.current).toMatchObject({ id });
    expect(session.view.elementOf(line(50, 1))?.textContent).toContain('f50');
    expect([toldNow(), session.inView.length]).toEqual([null, 60]);
  });

  it('asks only for the files that are seen', async () => {
    const names = Array.from({ length: 60 }, (_, at) => `f${String(at).padStart(2, '0')}`);
    await open(names);
    for (let at = 0; at < 60; at++) await other(at, 0);
    await view(...names.keys());
    expect(said()).toBe('60 changes in 60 files');
    // Each name is 30 high, and so is each change. 440 of them are seen.
    const top = vi.spyOn(HTMLElement.prototype, 'offsetTop', 'get');
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (this: HTMLElement) {
      return this.matches('.changes-file') ? 30 + 30 * this.querySelectorAll('.change').length : 30;
    });
    top.mockImplementation(function (this: HTMLElement) {
      if (!this.matches('.changes-file')) return 0;
      const before = sections().slice(0, sections().indexOf(this));
      return before.reduce((sum, section) => sum + section.offsetHeight, 0);
    });
    backend.sent.length = 0;
    await review();
    await until(() => sections()[7]?.querySelector('.change') !== null, 'the changes that are seen');
    await settle();
    const asked = () => backend.requests('change.list').filter(({ before }) => before !== 0).length;
    expect(asked()).toBe(8);
    expect(heads().map(([, count]) => count)).toEqual(Array(60).fill('1'));
    const body = $('drawer').querySelector('.drawer-body') as HTMLElement;
    body.scrollTop = 30 * 40;
    body.dispatchEvent(new Event('scroll'));
    await until(() => asked() > 8, 'the next ones');
    await settle();
    expect(asked()).toBeLessThan(20);
    expect(sections()[8]?.querySelector('.change')).toBeNull();
  });
});

describe('Save', () => {
  it('writes every file in view that has changes, and no other', async () => {
    await open();
    await view(0, 1, 2);
    await remove(0);
    await remove(1);
    await remove(2);
    await view(0, 1);
    press('s');
    await until(() => toldNow() === 'Saved 2 files', 'the message');
    expect(backend.requests('save').map((ask) => ask.file)).toEqual([idOf(0), idOf(1)]);
    expect(counts()).toEqual([0, 0, 1]);
    expect(said()).toBe('1 change in a file out of view');
    // There is nothing to take back in them any more.
    press('z');
    await settle();
    expect(walks()).toEqual([]);
    // One file is named.
    await view(0, 2);
    $('pending-save').click();
    await until(() => toldNow() === 'c.jsonl: Saved', 'the message');
  });

  it('a value that is typed is committed first', async () => {
    await open();
    await view(0, 1);
    await remove(0);
    editing().edit(line(1), ['n']);
    await settle();
    const input = $('viewport').querySelector('input.value-input') as HTMLInputElement;
    input.value = '7x';
    press('s');
    await settle();
    expect(backend.count('save')).toBe(0);
    input.value = '77';
    press('s');
    await until(() => toldNow() === 'Saved 2 files', 'the message');
    expect(backend.server.file(idOf(1)).root.record(0).text).toContain('77');
  });

  it('one that cannot be written does not stop the others, and the questions come one by one', async () => {
    await open(['a', 'b', 'c', 'd']);
    await view(0, 1, 2, 3);
    for (const at of [0, 1, 2, 3]) await remove(at);
    backend.reply = (message) => {
      if (message.op !== 'save' || message.force) return undefined;
      if (message.file === idOf(0)) return failure('changed', 'It is another one.');
      if (message.file === idOf(1)) return failure('no_space', 'There is no room.');
      return message.file === idOf(2) ? failure('busy', 'It grows.') : undefined;
    };
    press('s');
    await until(() => dialog() !== undefined, 'the first question');
    expect(backend.requests('save')).toHaveLength(4);
    expect(toldNow()).toBe('d.jsonl: Saved');
    expect(counts()).toEqual([1, 1, 1, 0]);
    expect([title(), document.querySelectorAll('dialog').length]).toEqual(['a.jsonl was not saved', 1]);
    choose('Cancel');
    await until(() => title() === 'Save as', 'the second question');
    expect(asks()).toBe('b.jsonl: There is no room.');
    choose('Cancel');
    await until(() => title() === 'Save c.jsonl anyway?', 'the third question');
    choose('Save anyway');
    await until(() => toldNow() === 'c.jsonl: Saved', 'the message');
    await settle();
    expect([dialog(), counts()]).toEqual([undefined, [1, 1, 0, 0]]);
  });

  it('Stop leaves what is done as saved, and the rest as it was', async () => {
    const stepper = new Stepper();
    await open(['a', 'b', 'c'], { saving: { steps: 2, step: stepper } });
    await view(0, 1, 2);
    for (const at of [0, 1, 2]) await remove(at);
    press('s');
    await until(() => file(0).pending.saving !== null, 'the save');
    expect(said()).toBe('Writing a new copy… 0%');
    expect([$('pending-stop').hidden, isOff('undo'), isOff('save')]).toEqual([false, true, true]);
    // Nothing else is done meanwhile.
    press('z');
    press('s');
    await settle();
    expect(toldNow()).toBe(waitForSave);
    const shares = new Set<string | null>();
    await until(() => {
      if (file(1).pending.saving === null) stepper.next();
      shares.add(said());
      return file(1).pending.saving !== null;
    }, 'the second file');
    expect(said()).toBe('Writing a new copy… 33%');
    $('pending-stop').click();
    await until(() => toldNow() === 'a.jsonl: Saved', 'the message');
    await settle();
    expect(counts()).toEqual([0, 1, 1]);
    expect(backend.count('save')).toBe(2);
    expect([dialog(), said(), $('pending-stop').hidden]).toEqual([undefined, '2 changes in 2 files', true]);
  });

  it('nothing is typed in a file that waits for its save, and what is typed elsewhere stays', async () => {
    const stepper = new Stepper();
    await open(['a', 'b', 'c', 'd'], { saving: { steps: 2, step: stepper } });
    await view(0, 1, 2, 3);
    for (const at of [0, 1, 2]) await remove(at);
    // A draft that is open already goes along.
    editing().editRecord(line(2, 1));
    await until(() => $('viewport').querySelector('.record-editor') !== null, 'the editor');
    const area = $('viewport').querySelector('.record-editor textarea') as HTMLTextAreaElement;
    area.value = '{"f":"c","n":424242}';
    area.dispatchEvent(new Event('input', { bubbles: true }));
    press('s');
    await until(() => file(0).pending.saving !== null, 'the save');
    const field = () => $('viewport').querySelector<HTMLInputElement>('input.value-input');
    const tell = vi.spyOn(session, 'tell');
    const ways: [string, () => void][] = [
      ['a value', () => editing().edit(line(2, 2), ['n'])],
      ['a name', () => editing().rename(line(2, 2), ['n'])],
      ['a new record', () => editing().insertBelow(line(2, 2))],
    ];
    for (const [name, run] of ways) {
      tell.mockClear();
      run();
      await settle();
      expect(tell.mock.calls, name).toEqual([[waitForSave]]);
    }
    expect([field(), document.querySelector('input.new-key')]).toEqual([null, null]);
    // That file is not written.
    editing().edit(line(3), ['n']);
    await settle();
    (field() as HTMLInputElement).value = '7';
    await until(() => {
      stepper.next();
      return toldNow() === pending.savedFilesWithoutDraft(3);
    }, 'the message');
    expect(field()?.value).toBe('7');
    await until(() => area.isConnected, 'the editor in the new view');
    expect([area.value, session.changes.edited?.file]).toEqual(['{"f":"c","n":424242}', file(2)]);
    // It is over, and all can be changed again.
    await remove(1, 1);
    expect(counts()[1]).toBe(1);
  });

  it('a new name that is typed is committed first', async () => {
    await open();
    await view(0, 1);
    await remove(0);
    editing().rename(line(1), ['n']);
    const input = document.querySelector('input.new-key') as HTMLInputElement;
    input.value = 'f'; // there is one with this name
    press('s');
    await settle();
    expect([backend.count('save'), input.isConnected]).toEqual([0, true]);
    input.value = 'm';
    press('s');
    await until(() => toldNow() === 'Saved 2 files', 'the message');
    expect(backend.server.file(idOf(1)).root.record(0).text).toContain('"m"');
  });

  it('files with one name are told apart by a folder', async () => {
    const samples = ['/x/one', '/x/two', '/y'].map((dir, at) => ({
      ...sample(at < 2 ? 'users' : 'c'),
      dir: `${dir}/`,
    }));
    await open([], { samples });
    await view(0, 1, 2);
    for (const at of [0, 1]) await remove(at);
    backend.reply = ({ op }) => (op === 'save' ? failure('busy', 'It grows.') : undefined);
    press('s');
    await until(() => title() === 'Save one/users.jsonl anyway?', 'the first question');
    choose('Cancel');
    await until(() => title() === 'Save two/users.jsonl anyway?', 'the second question');
    choose('Cancel');
    await view(1, 2);
    expect(said()).toBe('1 change in two/users.jsonl · 1 out of view');
  });

  it('a file that is taken out of view meanwhile is not written', async () => {
    const stepper = new Stepper();
    await open(['a', 'b', 'c'], { saving: { steps: 1, step: stepper } });
    await view(0, 1, 2);
    for (const at of [0, 1, 2]) await remove(at);
    press('s');
    await until(() => file(0).pending.saving !== null, 'the save');
    await view(0, 2);
    await until(() => {
      stepper.next();
      return toldNow() === 'Saved 2 files';
    }, 'the message');
    expect(counts()).toEqual([0, 1, 0]);
  });

  it('a draft in the JSON editor is told', async () => {
    await open();
    await view(0, 1, 2);
    editing().editRecord(line(1));
    await until(() => $('viewport').querySelector('.record-editor') !== null, 'the editor');
    const area = $('viewport').querySelector('.record-editor textarea') as HTMLTextAreaElement;
    area.value = '{"f":"b","n":9}';
    area.dispatchEvent(new Event('input', { bubbles: true }));
    press('s');
    await until(() => toldNow() === `b.jsonl: ${pending.draftNotSaved}`, 'the sentence');
    await remove(0);
    await remove(2);
    press('s');
    await until(() => toldNow() === pending.savedFilesWithoutDraft(2), 'the sentence');
    // It is open still.
    expect(area.isConnected).toBe(true);
    expect(area.value).toBe('{"f":"b","n":9}');
  });
});

describe('Discard all', () => {
  it('asks with both numbers, and leaves what is out of view', async () => {
    await open();
    await view(0, 1, 2);
    await remove(0);
    await remove(0, 1);
    await remove(1);
    await remove(2);
    await view(0, 1);
    $('pending-discard').click();
    expect(asks()).toBe(
      'This discards 3 pending changes in 2 files. The files on the disk stay as they are.',
    );
    choose('Cancel');
    await settle();
    expect(backend.count('change.discard')).toBe(0);
    $('pending-discard').click();
    choose('Discard all');
    await settle();
    expect(counts()).toEqual([0, 0, 1]);
    // It is a step in each of them.
    press('z');
    press('z');
    await settle();
    await settle();
    expect(counts()).toEqual([2, 1, 1]);
    // With changes in one file only, that one is named.
    await view(0, 2);
    press('z');
    await settle();
    $('pending-discard').click();
    expect(asks()).toBe('This discards 2 pending changes to a.jsonl. The file on the disk stays as it is.');
  });

  it('asks again when others came meanwhile, also in a file that had none', async () => {
    await open();
    await view(0, 1);
    await remove(0);
    $('pending-discard').click();
    expect(asks()).toBe('This discards 1 pending change to a.jsonl. The file on the disk stays as it is.');
    await other(1, 0);
    choose('Discard all');
    await settle();
    expect(backend.count('change.discard')).toBe(0);
    expect(asks()).toBe(
      'This discards 2 pending changes in 2 files. The files on the disk stay as they are.',
    );
    await other(1, 1);
    choose('Discard all');
    await settle();
    expect(asks()).toMatch(/^This discards 3 /);
    choose('Discard all');
    await settle();
    expect([counts(), dialog()]).toEqual([[0, 0, 0], undefined]);
  });
});

it('a file with a value that is typed is not closed by the list, however far one goes', async () => {
  const names = Array.from({ length: 40 }, (_, at) => `f${String(at).padStart(2, '0')}`);
  await open(names);
  await view(...names.keys());
  editing().edit(line(0), ['n']);
  await settle();
  const input = $('viewport').querySelector('input.value-input') as HTMLInputElement;
  input.value = '5';
  for (const to of ['last', { fraction: 0.5 }, 'last', { fraction: 0.3 }, 'last'] as const) {
    session.goTo(to);
    await settle();
  }
  const open24 = session.files.filter(({ place }) => place.windows).length;
  expect(open24).toBeGreaterThanOrEqual(24);
  expect(open24).toBeLessThan(40);
  expect([file(0).place.windows !== null, input.isConnected]).toEqual([true, true]);
  // News of another file leave it alone.
  await other(30, 0);
  expect([input.isConnected, toldNow()]).toEqual([true, null]);
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
  await settle();
  expect(counts()[0]).toBe(1);
});

it('a record that was changed stays listed, though it does not match any more', async () => {
  await open();
  await view(0, 1);
  await session.setFilter('n == 1');
  await settle();
  const rows = () => [...$('viewport').querySelectorAll('.flow .row .code')].map((it) => it.textContent);
  expect(rows()).toHaveLength(2);
  const { id } = line(1, 1);
  await session.changes.add({ kind: 'set', container: [], id, path: ['n'], text: '5' }, line(1, 1));
  await settle();
  expect(rows()).toHaveLength(2);
  expect(rows()[1]).toContain('5');
});

it('while nobody edits, nothing here looks at the files in view, however many they are', async () => {
  const names = Array.from({ length: 128 }, (_, at) => `f${String(at).padStart(3, '0')}`);
  await open(names);
  await view(...names.keys());
  const looks = vi.fn();
  const read = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(file(0)), 'pending');
  for (const one of session.files) {
    Object.defineProperty(one, 'pending', {
      configurable: true,
      get() {
        // Others count the files. Only what stands in this module counts here.
        if (/\bpending\.ts|changedFiles/.test(new Error().stack ?? '')) looks();
        return read?.get?.call(one);
      },
      set(value) {
        read?.set?.call(one, value);
      },
    });
  }
  for (const topic of ['changes', 'place', 'files', 'connection'] as const) session.emit(topic);
  session.standAt(file(5));
  expect(looks).not.toHaveBeenCalled();
  await remove(3);
  looks.mockClear();
  // One file has changes. What is the same as before is not looked at again.
  for (const topic of ['changes', 'place'] as const) session.emit(topic);
  session.standAt(file(9));
  expect(looks.mock.calls.length).toBeLessThan(10);
});
