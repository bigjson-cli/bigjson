// @vitest-environment happy-dom
// The dialog `Save as`, and the questions before pending changes are lost.
import { afterEach, describe, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { FileTab } from '../src/files.ts';
import type { Change } from '../src/protocol/index.ts';
import { waitForSave } from '../src/texts/editing.ts';
import * as pending from '../src/texts/pending.ts';
import { ownName } from '../src/texts/saving.ts';
import { failure, until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { button, closePages, openPage } from './panels-page.ts';
import { fileOf } from './view.ts';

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
    choose('Stop');
    await until(() => choices().includes('Cancel'), 'the end');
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
