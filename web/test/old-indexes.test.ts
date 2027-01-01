// @vitest-environment happy-dom
// The page makes no index on a field and tells of none. A session can have some from before: it goes
// on working, and the page says only that they are deleted with their file, and what they take.
import { afterEach, describe, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, Stepper } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import * as common from '../src/texts/common.ts';
import * as sessionDialogs from '../src/texts/session_dialogs.ts';
import * as texts from '../src/texts/sidebar.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import * as storage from '../src/texts/storage.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage, text } from './panels-page.ts';
import { fileOf } from './view.ts';

const line = (n: number) => JSON.stringify({ level: n % 2 ? 'info' : 'error', n });
const sample = (name: string): SampleFile => ({
  ...fileOf(Array.from({ length: 100 }, (_, n) => line(n))),
  name,
});
const LOG = sample('log.jsonl');

afterEach(closePages);

const dialog = () => [...document.querySelectorAll('dialog')].at(-1);
const info = () => $('files').querySelector('.file .info')?.textContent ?? '';
const card = () => document.querySelector('.field-card');
/** All that the page shows and says, without what is hidden. */
function said(): string {
  const page = document.body.cloneNode(true) as HTMLElement;
  for (const hidden of page.querySelectorAll('[hidden]')) hidden.remove();
  const labels = [...page.querySelectorAll('*')].flatMap((element) =>
    ['title', 'aria-label', 'placeholder'].map((name) => element.getAttribute(name) ?? ''),
  );
  const texts = document.createTreeWalker(page, NodeFilter.SHOW_TEXT);
  const words: string[] = [];
  while (texts.nextNode()) words.push(texts.currentNode.textContent ?? '');
  return [...words, ...labels].join('\n');
}

describe.each([
  ['the events in the turn of their answer', false],
  ['each message in a turn of its own', true],
])('%s', (_, inTurns) => {
  /** A page whose session has an index on `level`. */
  async function open(options: DemoOptions = {}) {
    const shown = await openPage(
      {
        ...{ samples: [LOG, sample('other.jsonl')], indexableFrom: 100 },
        sessions: [{ name: 'work', files: ['/log.jsonl'], state: 'open' }],
        ...options,
      },
      (backend) => {
        backend.inTurns = inTurns;
      },
    );
    await settle();
    const { session } = shown;
    const file = session.active?.info.id ?? 0;
    const create = () =>
      session.client.request('index.create', { file, container: [], fields: ['level'] }).then(settle);
    return { ...shown, file, create };
  }

  it('a filter on an indexed field shows its matches, and no word about the index', async () => {
    const { session, backend, create } = await open();
    await create();
    await session.setFilter('level == "error"');
    await until(() => session.place?.count?.done === true, 'the count');
    await settle();
    // As of a large file: a slow count, and one that the index has answered.
    for (const fromIndex of [0, 1]) {
      const facts = { ...session.place?.count, ev: 'view.count', elapsed: 20_000, fromIndex };
      backend.push(facts);
      await settle();
      expect(text('st-count')).toContain(statusBar.matches(50));
      // What is left is how far the file is read.
      expect(text('st-index')).toBe(statusBar.indexed);
      expect(said().match(/\bindex\w*/gi)).toEqual([statusBar.indexed]);
      expect([...$('st-filter').querySelectorAll('button:not([hidden])')]).toEqual([]);
    }
  });

  it('the page asks for no indexes, and changes none', async () => {
    const { session, backend, create } = await open();
    await create();
    await session.setFilter('n > 3');
    await until(() => session.place?.count?.done === true, 'the count');
    await settle();
    expect(backend.sent.filter(({ op }) => op.startsWith('index.')).map(({ op }) => op)).toEqual([
      'index.create', // that of this test
    ]);
  });

  it('the row of the file says its records while an index is built', async () => {
    const { backend, file } = await open();
    const before = info();
    const records = { state: 'ready', share: 1, bytes: 0, builtAt: null };
    for (const state of ['building', 'failed', 'stopped']) {
      const field = { path: 'level', state, share: 0.4, bytes: 1, builtAt: null, message: 'No.' };
      backend.push({ ev: 'index.updated', file, container: [], records, fields: [field] });
      await settle();
      expect(info()).toBe(before);
      expect(said()).not.toContain('No.');
    }
  });

  it('the card of a field ends with its filters', async () => {
    const { session, create } = await open();
    await create();
    await until(() => session.fields.profile !== null, 'the fields');
    $('fields').querySelector('button.field')?.dispatchEvent(new Event('pointerenter'));
    await until(() => card() !== null, 'the card');
    expect(card()?.lastElementChild?.tagName).toBe('SECTION');
    expect(card()?.lastElementChild?.querySelector('h3')?.textContent).toBe(texts.conditions);
    expect(card()?.textContent).not.toMatch(/index/i);
  });

  it('closing the file says that its index is deleted', async () => {
    const { session, create } = await open();
    await create();
    await until(() => (session.active?.info.indexes ?? 0) > 0, 'the size');
    const size = session.active?.info.indexes ?? 0;
    button(texts.closeNamed('log.jsonl'), $('files')).click();
    const question = () => dialog()?.querySelector('.dialog-body p')?.textContent;
    await until(() => question() === texts.indexAndAfter(texts.fileStays, size), 'the question');
    button(common.cancel, dialog()).click();
    expect(session.files).toHaveLength(1);
  });

  it('the storage names indexes on fields only when there are some', async () => {
    const { session, create } = await open();
    const openStorage = async () => {
      $('session-button').click();
      const entry = () =>
        [...document.querySelectorAll<HTMLElement>('.menu .item')].find(
          ({ textContent }) => textContent === sessionDialogs.storage,
        );
      await until(() => entry() !== undefined, 'the menu of the session');
      entry()?.click();
      await until(() => dialog()?.querySelector('.stored') != null, 'the sizes');
      const notes = [...(dialog()?.querySelectorAll<HTMLElement>('.storage-note') ?? [])];
      button(common.close, dialog()).click();
      return notes.filter(({ hidden }) => !hidden).map(({ textContent }) => textContent);
    };
    expect(await openStorage()).toHaveLength(1);
    await create();
    await until(() => (session.active?.info.indexes ?? 0) > 0, 'the size');
    const notes = await openStorage();
    expect(notes).toHaveLength(2);
    expect(notes[0]).toBe(storage.fieldIndexes(50_000_000_000, session.active?.info.indexes ?? 0));
  });
});

it('the status bar says how far the file is read, and then that it is', async () => {
  const step = new Stepper();
  const { session } = await openPage({ samples: [LOG], indexing: { steps: 2, step } });
  expect(text('st-index')).toBe(statusBar.indexingPercent(0));
  step.next();
  await until(() => (session.active?.indexed ?? 0) > 0, 'the first step');
  expect(text('st-index')).toMatch(/^indexing \d+%$/);
  expect(info()).toBe(text('st-index'));
  step.next();
  await until(() => text('st-index') === statusBar.indexed, 'the end');
});
