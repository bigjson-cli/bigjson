// @vitest-environment happy-dom
// The dialog `Save as`, and the questions before pending changes are lost.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { startApp } from '../src/app.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, type DemoSession, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { FileTab } from '../src/files.ts';
import type { Change } from '../src/protocol/index.ts';
import { dropChanges } from '../src/saveas.ts';
import { Session } from '../src/session.ts';
import { waitForSave } from '../src/texts/editing.ts';
import * as pending from '../src/texts/pending.ts';
import { ownName } from '../src/texts/saving.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { button, closePages, openPage } from './panels-page.ts';
import { endTimers, fileOf } from './view.ts';

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
  closePages();
});

const lines = (name = 'a.jsonl'): SampleFile => ({
  ...fileOf(['{"n":0}', '{"n":1}', '{"n":2}', '{"n":3}']),
  name,
});

async function page(options: DemoOptions = {}) {
  const opened = await openPage({ samples: [lines(), lines('b.jsonl')], ...options });
  const { session, backend } = opened;
  const other = connect(backend.server);
  tabs.push(other);
  await other.ask('hello', {});
  /** Another tab changes the `n` of a record: this one hears of it by the events. */
  const change = async (record: number, value: number, file = 1) => {
    const id = backend.server.file(file).root.record(record).id;
    const change: Change = { kind: 'set', container: [], id, path: ['n'], text: String(value) };
    await other.ask('change.add', { file, change });
    await settle();
  };
  return { ...opened, other, change, file: session.files[0] as FileTab };
}

/** Lets a save go on step by step, and looks before each one. */
const stepUntil = (stepper: Stepper, isTrue: () => boolean, what: string) =>
  until(() => {
    if (!isTrue()) stepper.next();
    return isTrue();
  }, what);

const dialog = () => [...document.querySelectorAll('dialog')].at(-1) as HTMLDialogElement;
const title = () => dialog()?.querySelector('h2')?.textContent;
const paragraphs = () =>
  [...dialog().querySelectorAll<HTMLElement>('.dialog-body p')]
    .filter(({ hidden }) => !hidden)
    .map((one) => one.textContent);
const choices = () => [...dialog().querySelectorAll('footer button')].map((one) => one.textContent);
const choose = (name: string) => button(name, dialog().querySelector('footer') as HTMLElement).click();
const input = () => dialog().querySelector('input') as HTMLInputElement;
const type = (value: string) => {
  input().value = value;
  input().dispatchEvent(new Event('input', { bubbles: true }));
};
const problem = () => {
  const error = dialog().querySelector('.dialog-error') as HTMLElement;
  return error.hidden ? null : error.textContent;
};

describe('Save as', () => {
  const gone = { ev: 'file.changed', file: 1, what: 'gone', canSaveAs: true };
  /** Opens the dialog for the first file. */
  async function dialogOf(options: DemoOptions = {}) {
    const one = await page(options);
    const open = () => {
      one.backend.push(gone);
      button('Save as…', document.querySelector('.banner.disk') as HTMLElement).click();
    };
    open();
    return { ...one, open };
  }

  it('save as', async () => {
    const { session, backend, change, file } = await dialogOf();
    await change(0, 9);
    expect([title(), paragraphs(), choices()]).toEqual(['Save as', [], ['Cancel', 'Save']]);
    // What is typed takes the place of the name, without its ending.
    const { value, selectionStart, selectionEnd } = input();
    expect([value, value.slice(selectionStart ?? 0, selectionEnd ?? 0)]).toEqual(['/a.jsonl', 'a']);
    expect(document.activeElement).toBe(input());

    type('  ');
    choose('Save');
    expect(problem()).toBe('Type a path');
    type('/a.jsonl');
    expect(problem()).toBeNull();
    choose('Save');
    await until(() => problem() === ownName, 'the refusal');
    expect(document.activeElement).toBe(input());

    type('/b.jsonl');
    choose('Save');
    await until(() => problem() === 'b.jsonl is open here. Choose another name.', 'the refusal');

    // One that exists: the same button says what it does.
    await session.closeAll([session.files[1] as FileTab]);
    choose('Save');
    await until(() => problem() === pending.replaceFile('b.jsonl'), 'the question');
    expect(problem()?.replace(/[\u2068\u2069]/g, '')).toBe('b.jsonl exists. Replace it?');
    expect(choices()).toEqual(['Cancel', 'Replace']);
    expect(document.activeElement).toBe(button('Replace', dialog()));
    // The yes is for this name alone.
    type('/c.jsonl');
    expect(choices()).toEqual(['Cancel', 'Save']);
    type('/b.jsonl');
    choose('Save');
    await until(() => choices().includes('Replace'), 'the question again');
    choose('Replace');
    await until(() => dialog() === undefined, 'the end');
    expect(session.notice).toBe(pending.savedAs('b.jsonl'));
    expect(backend.requests('save.as').at(-1)).toMatchObject({ path: '/b.jsonl', overwrite: true });
    expect(backend.requests('save.as').filter(({ overwrite }) => overwrite)).toHaveLength(1);
    await until(() => file.info.name === 'b.jsonl', 'the new name');
    expect([file.pending.count, session.active]).toEqual([0, file]);
  });

  it('says that the text in the JSON editor is not in the new file', async () => {
    const { session, change, file } = await dialogOf();
    choose('Cancel');
    await change(0, 9);
    session.editors?.editor.insert(null, true);
    const { place } = session;
    if (place?.editor) place.editor.text = '{"new":1}';
    button('Save as…', document.querySelector('.banner.disk') as HTMLElement).click();
    type('/c.jsonl');
    choose('Save');
    await until(() => session.notice !== null, 'the word');
    expect([session.notice, file.info.name]).toEqual([pending.savedWithoutDraft, 'c.jsonl']);
    // It is still there, to be applied to the new file.
    expect(session.place?.editor?.text).toBe('{"new":1}');
  });

  it('says what becomes of piped data', async () => {
    const { session, backend, file } = await dialogOf();
    const tell = (state?: 'arriving' | 'ended') =>
      backend.push({
        ev: 'files.updated',
        files: session.files.map(({ info }) => (info.id === file.info.id ? { ...info, input: state } : info)),
      });
    expect(paragraphs()).toEqual([]);
    // It ends while the dialog is open.
    tell('arriving');
    expect(paragraphs()).toEqual([pending.endsReading]);
    tell('ended');
    expect(paragraphs()).toEqual([pending.deletesCopy]);
  });

  it('save as that runs', async () => {
    const stepper = new Stepper();
    const { backend, change, file, open } = await dialogOf({ saving: { steps: 2, step: stepper } });
    await change(0, 9);
    type('/c.jsonl');
    choose('Save');
    await until(() => paragraphs().includes('Writing a new copy… 0%'), 'the start');
    expect(choices()).toEqual(['Stop', 'Save']);
    expect([input().disabled, button('Save', dialog()).disabled]).toEqual([true, true]);
    expect(document.activeElement).toBe(button('Stop', dialog()));
    // A reader hears that it has begun, and not each percent.
    const state = dialog().querySelector('[role="status"]') as HTMLElement;
    expect(state.getAttribute('aria-live')).toBe('polite');
    await stepUntil(stepper, () => !paragraphs().includes('Writing a new copy… 0%'), 'the half');
    expect([state.textContent, state.getAttribute('aria-live')]).toEqual([
      expect.stringMatching(/^Writing a new copy… [1-9]\d?%$/),
      'off',
    ]);
    choose('Stop');
    await until(() => choices().includes('Cancel'), 'the end');
    expect(state.getAttribute('aria-live')).toBe('polite');
    expect([problem(), paragraphs(), input().value]).toEqual([null, [], '/c.jsonl']);
    expect(document.activeElement).toBe(input());
    expect(file.info.name).toBe('a.jsonl');

    // Who closes the dialog lets it go on: the bar has its progress, and can stop it.
    choose('Save');
    await until(() => file.pending.saving === 0, 'the start');
    button('Close', dialog()).click();
    expect(dialog()).toBeUndefined();
    expect([$('pending-text').textContent, $('pending-stop').hidden]).toEqual([
      'Writing a new copy… 0%',
      false,
    ]);
    $('pending-stop').click();
    await until(() => file.pending.saving === null, 'the end');
    await settle();
    expect(dialog()).toBeUndefined();

    // A failure is told as that of any save.
    open();
    type('/c.jsonl');
    choose('Save');
    await until(() => file.pending.saving === 0, 'the start');
    button('Close', dialog()).click();
    backend.server.failSaveAt = 'rename';
    await stepUntil(stepper, () => dialog() !== undefined, 'the reason');
    expect([title(), paragraphs()]).toEqual(['Save as', ['Another program has this file open']]);
  });

  it('the yes of another tab stops it', async () => {
    const stepper = new Stepper();
    const { session, other, file } = await dialogOf({ saving: { steps: 3, step: stepper } });
    const notices: (string | null)[] = [];
    session.on('notice', () => notices.push(session.notice));
    type('/new.jsonl');
    choose('Save');
    await until(() => file.pending.saving !== null, 'the save');
    const switched = { name: 'theirs', files: 'none' } as const;
    // The server takes a yes only from somebody who was asked.
    await expect(other.ask('session.create', switched)).rejects.toMatchObject({ code: 'busy' });
    await other.ask('session.create', { ...switched, force: true });
    await until(() => session.files.length === 0, 'the switch');
    await settle();
    expect(notices).toContain(pending.closedWhileSaving('a.jsonl'));
    expect(dialog()).toBeUndefined();
  });

  it('the bar has the progress also without a change', async () => {
    const stepper = new Stepper();
    const { session, file } = await dialogOf({ saving: { steps: 1, step: stepper } });
    expect($('pending').hidden).toBe(true);
    type('/c.jsonl');
    choose('Save');
    await until(() => file.pending.saving === 0, 'the start');
    button('Close', dialog()).click();
    expect([$('pending').hidden, $('pending-stop').hidden]).toEqual([false, false]);
    await stepUntil(stepper, () => session.notice !== null, 'the end');
    expect([session.notice, $('pending').hidden]).toEqual([pending.savedAs('c.jsonl'), true]);
  });

  it('a file that was changed cannot be saved elsewhere either', async () => {
    const { backend, change } = await dialogOf();
    await change(0, 9);
    backend.reply = ({ op }) => (op === 'save.as' ? failure('changed', 'It changed') : undefined);
    type('/c.jsonl');
    choose('Save');
    await until(() => title() === pending.notSaved('a.jsonl'), 'the reason');
    expect(document.querySelectorAll('dialog')).toHaveLength(1);
    expect(paragraphs()).toEqual(['It changed']);
  });

  it('the dialog goes with its file', async () => {
    const { session, other } = await dialogOf();
    await other.ask('file.close', { file: 1 });
    await until(() => session.files.length === 1, 'the end of the file');
    expect(dialog()).toBeUndefined();
  });

  it('two saves of one file', async () => {
    const stepper = new Stepper();
    const { session, change, file, backend } = await dialogOf({ saving: { steps: 1, step: stepper } });
    choose('Cancel');
    await change(0, 9);
    $('pending-save').click();
    await until(() => file.pending.saving === 0, 'the save');
    button('Save as…', document.querySelector('.banner.disk') as HTMLElement).click();
    type('/c.jsonl');
    choose('Save');
    await until(() => problem() === waitForSave, 'the refusal');
    expect(backend.count('save.as')).toBe(0);
    // The one that runs can still be stopped.
    choose('Cancel');
    expect($('pending-stop').hidden).toBe(false);
    await stepUntil(stepper, () => session.notice === pending.saved, 'the end');
  });
});

describe('before changes are lost', () => {
  const LOST = 'It has 2 pending changes. They will be lost.';
  const menuItem = (name: string) => button(name, document.querySelector('.menu') as HTMLElement);
  const moreOf = (row: number) => button('More', $('files').querySelectorAll('li')[row]);

  it('reload, reopen and rebuild ask', async () => {
    const session: DemoSession = { name: 'work', files: ['/a.jsonl', '/b.jsonl'], state: 'open' };
    const { backend, change, file } = await page({ sessions: [session] });
    const isGone = () => until(() => file.pending.count === 0 && dialog() === undefined, 'the reload');
    const ways: [string, () => void, 'file.reload' | 'index.rebuild', string[]][] = [
      [
        'reload',
        () => {
          backend.push({ ev: 'file.changed', file: 1, what: 'changed', canSaveAs: false });
          button('Reload', document.querySelector('.banner.disk') as HTMLElement).click();
        },
        'file.reload',
        [LOST],
      ],
      [
        'rebuild',
        () => {
          moreOf(0).click();
          menuItem('Indexes…').click();
          button('Rebuild all…', $('drawer')).click();
        },
        'index.rebuild',
        [expect.stringMatching(/^bigjson reads the whole file again\./), LOST],
      ],
    ];
    for (const [name, ask, op, texts] of ways) {
      await change(0, 7);
      await change(1, 8);
      expect(file.pending.count, name).toBe(2);
      ask();
      await until(() => dialog() !== undefined, name);
      expect([title(), paragraphs()], name).toEqual([pending.readAgain('a.jsonl'), texts]);
      expect(title()?.replace(/[\u2068\u2069]/g, '')).toBe('Read a.jsonl again?');
      expect(choices()).toEqual(['Cancel', 'Discard changes and reload']);
      choose('Cancel');
      await settle();
      expect([backend.count(op), file.pending.count], name).toEqual([0, 2]);
      ask();
      await until(() => dialog() !== undefined, name);
      const { rev } = file.pending;
      choose('Discard changes and reload');
      await isGone();
      expect(backend.requests(op), name).toMatchObject([{ file: 1, drop: rev }]);
    }
    // As another kind: the demo server reads a file as one kind only.
    await change(0, 7);
    moreOf(0).click();
    menuItem('Reopen as JSON').click();
    expect([title(), paragraphs()]).toEqual([
      pending.readAgain('a.jsonl'),
      ['It has 1 pending change. It will be lost.'],
    ]);
    choose('Discard changes and reload');
    await until(() => backend.count('file.reload') === 2, 'the request');
    expect(backend.requests('file.reload')[1]).toMatchObject({ as: 'json', drop: file.pending.rev });
  });

  it('a file that was deleted on the disk is not said to stay', async () => {
    const { backend, change } = await page({ samples: [lines(), lines('b.jsonl'), lines('c.jsonl')] });
    await change(0, 7);
    backend.push({ ev: 'file.changed', file: 1, what: 'gone', canSaveAs: true });
    button('Close a.jsonl', $('files')).click();
    expect(paragraphs()).toEqual(['It has 1 pending change. It will be lost.']);
    choose('Cancel');
    await change(0, 7, 2);
    moreOf(2).click();
    menuItem('Close the others').click();
    expect(title()).toBe(pending.closeFiles(2));
    expect(paragraphs()).toEqual(['2 pending changes in 2 files will be lost']);
  });

  it('a change of another tab in between', async () => {
    const { session, backend, change, file } = await page();
    const close = () => button('Close a.jsonl', $('files')).click();
    await change(0, 7);
    close();
    expect(paragraphs()[0]).toBe(
      'It has 1 pending change. It will be lost. The file on the disk stays as it is.',
    );
    await change(1, 8);
    // The question stays as it was asked, and its yes is for that alone.
    expect(paragraphs()[0]).toBe(
      'It has 1 pending change. It will be lost. The file on the disk stays as it is.',
    );
    choose('Close without saving');
    await until(() => dialog() !== undefined, 'the next question');
    expect([title(), paragraphs()[0]]).toEqual([
      pending.closeFile('a.jsonl'),
      `${LOST} The file on the disk stays as it is.`,
    ]);
    expect([session.files.length, file.pending.count]).toEqual([2, 2]);
    // The same once more.
    await change(2, 9);
    choose('Close without saving');
    await until(() => dialog() !== undefined, 'one more');
    expect(paragraphs()[0]).toBe(
      'It has 3 pending changes. They will be lost. The file on the disk stays as it is.',
    );
    const { rev } = file.pending;
    choose('Close without saving');
    await until(() => session.files.length === 1, 'the end');
    const drops = backend.requests('file.close').map(({ drop }) => drop);
    expect(drops).toEqual([rev - 2, rev - 1, rev]);
    expect(session.notice).toBeNull();
  });

  it('a change that this tab has not heard of', async () => {
    const { session, backend, other, file } = await page();
    // The events of the other tab are on their way.
    backend.keepsBack = (message) => 'ev' in message && message.ev !== 'error';
    const id = backend.server.file(1).root.record(0).id;
    const change: Change = { kind: 'set', container: [], id, path: ['n'], text: '7' };
    await other.ask('change.add', { file: 1, change });
    button('Close a.jsonl', $('files')).click();
    expect(dialog()).toBeUndefined();
    await until(() => dialog() !== undefined, 'the question');
    expect(backend.requests('file.close').map((sent) => 'drop' in sent)).toEqual([false]);
    expect(paragraphs()[0]).toBe(
      'It has 1 pending change. It will be lost. The file on the disk stays as it is.',
    );
    // The user is asked, and is not told the refusal as well.
    expect(session.notice).toBeNull();
    choose('Cancel');
    backend.letIn();
    expect([session.files.includes(file), file.pending.count]).toEqual([true, 1]);
    // It was undone meanwhile: then nobody has to be asked.
    backend.reply = ({ op }) => (op === 'change.list' ? 'hold' : undefined);
    backend.keepsBack = (message) => 'ev' in message && message.ev !== 'error';
    await other.ask('change.undo', { file: 1 });
    button('Close a.jsonl', $('files')).click();
    choose('Close without saving');
    await until(() => session.files.length === 1, 'the end');
    expect(dialog()).toBeUndefined();
  });

  it('a file of which only the number of changes is known', async () => {
    // The other tab has changed it before this one was opened.
    const first = await page();
    await first.change(0, 7);
    const { server } = first.backend;
    const backend = new TestBackend(server);
    const session = new Session(testClient(backend));
    await session.start();
    const files = session.files;
    expect(files[0]?.pending).toMatchObject({ count: 1, rev: 0 });
    const run = vi.fn();
    const ask = vi.fn((_lost, _files, yes: () => void) => {
      yes();
      return null;
    });
    await dropChanges(session, files.slice(0, 1), { loss: 'close', ask, run });
    expect(run.mock.calls[0]?.[1]).toMatchObject({ revs: new Map([[1, 1]]) });
    // One that another tab has closed is not asked about.
    ask.mockClear();
    await first.other.ask('file.close', { file: 2 });
    const gone = files[1] as FileTab;
    await until(() => session.files.length === 1, 'the end of the file');
    await dropChanges(session, [gone], { loss: 'close', ask, run });
    expect(ask).not.toHaveBeenCalled();
    session.client.close();
  });

  it('a question goes with its file', async () => {
    const { session, other, backend, change } = await page();
    const close = () => button('Close a.jsonl', $('files')).click();
    await change(0, 7);
    close();
    expect(title()).toBe(pending.closeFile('a.jsonl'));
    // The other file closes: this question is still a good one.
    await other.ask('file.close', { file: 2 });
    await until(() => session.files.length === 1, 'the end of the other file');
    expect(title()).toBe(pending.closeFile('a.jsonl'));
    await other.ask('file.close', { file: 1, drop: session.files[0]?.pending.rev ?? 0 });
    await until(() => session.files.length === 0, 'the end of the file');
    expect(dialog()).toBeUndefined();
    closePages();

    // A double click before this tab has heard of the change: one yes is enough.
    const two = await page();
    two.backend.keepsBack = (message) => 'ev' in message && message.ev !== 'error';
    const id = two.backend.server.file(1).root.record(0).id;
    await two.other.ask('change.add', { file: 1, change: { kind: 'delete', container: [], id } });
    close();
    close();
    await until(() => dialog() !== undefined, 'the question');
    await settle();
    choose('Close without saving');
    await until(() => two.session.files.length === 1, 'the end of the file');
    expect(dialog()).toBeUndefined();
    expect(backend.count('file.close')).toBe(0);
  });

  it('a server that never says why comes to an end', async () => {
    const { session, backend } = await page();
    backend.reply = ({ op }) => (op === 'file.close' ? failure('busy', 'It is busy') : undefined);
    button('Close a.jsonl', $('files')).click();
    await until(() => session.notice === 'It is busy', 'the sentence');
    expect([dialog(), session.files.length]).toEqual([undefined, 2]);
    expect(backend.count('file.close')).toBeLessThan(10);
  });

  it('while a save runs nobody is asked', async () => {
    const stepper = new Stepper();
    const { session, change, file } = await page({ saving: { steps: 1, step: stepper } });
    await change(0, 7);
    $('pending-save').click();
    await until(() => file.pending.saving === 0, 'the save');
    button('Close a.jsonl', $('files')).click();
    await until(() => session.notice === waitForSave, 'the sentence');
    expect([dialog(), session.files.length]).toEqual([undefined, 2]);
    await stepUntil(stepper, () => file.pending.saving === null, 'the end');
  });

  it('a file that is being saved is not dropped with the others', async () => {
    const stepper = new Stepper();
    const { session, backend, change } = await page({
      samples: [lines(), lines('b.jsonl'), lines('c.jsonl')],
      saving: { steps: 1, step: stepper },
    });
    const [first, second] = session.files as [FileTab, FileTab];
    await change(0, 7);
    await change(0, 8, 2);
    $('pending-save').click();
    await until(() => first.pending.saving === 0, 'the save');
    moreOf(2).click();
    menuItem('Close the others').click();
    // The question speaks of the second file alone.
    expect(paragraphs()[0]).toBe('1 pending change in 1 file will be lost');
    // Then the save of the first one fails, and its changes are still there.
    $('pending-stop').click();
    await until(() => first.pending.saving === null, 'the end of the save');
    choose('Close without saving');
    await until(() => dialog() !== undefined, 'the next question');
    expect([session.files.includes(first), session.files.includes(second)]).toEqual([true, false]);
    expect([title(), paragraphs()[0]]).toEqual([
      pending.closeFile('a.jsonl'),
      'It has 1 pending change. It will be lost. The file on the disk stays as it is.',
    ]);
    expect(backend.requests('file.close').map((sent) => 'drop' in sent)).toEqual([false, true]);
  });

  it('leaving the page', async () => {
    endTimers();
    const server = new DemoServer({ samples: [lines()] });
    const backend = new TestBackend(server);
    const session = startApp(document.body, backend);
    await until(() => session.place?.windows != null, 'the records');
    const leave = () => {
      const event = new Event('beforeunload', { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    };
    expect(leave()).toBe(false);
    const pushed = (count: number, rev: number) =>
      backend.push({
        ...{ ev: 'changes.updated', file: 1, count, rev, undoable: true, redoable: false, touched: [] },
      });
    pushed(1, 1);
    expect(leave()).toBe(true);
    pushed(0, 2);
    expect(leave()).toBe(false);
    pushed(1, 3);
    // Nothing can be saved any more, so there is nothing to ask.
    const state = vi.spyOn(session.client, 'state', 'get').mockReturnValue('stopped');
    expect(leave()).toBe(false);
    state.mockRestore();
    expect(leave()).toBe(true);
    pushed(0, 4);
    session.client.close();
  });
});
