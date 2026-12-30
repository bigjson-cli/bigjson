// @vitest-environment happy-dom
// Editing in a list of several files, on the real page and the demo server. The records of all
// files have the same ids, so whatever is done in the wrong file would be done to a record there.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { Editing } from '../src/editing.ts';
import type { LineRef } from '../src/files.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import { Session } from '../src/session.ts';
import * as recordEditor from '../src/texts/record_editor.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

// The page keeps it off until part n5: see `onelist-readonly.test.ts`.
vi.mock('../src/onelist.ts', async (load) => ({
  ...(await load<typeof import('../src/onelist.ts')>()),
  EDITS_SEVERAL_FILES: true,
}));

let session: Session;
let backend: TestBackend;
beforeEach(async () => {
  giveSizes();
  document.body.replaceChildren();
  const samples = ['a', 'b', 'c'].map((name) => ({
    ...fileOf([0, 1, 2].map((n) => `{"f":"${name}","n":${n}}`)),
    name: `${name}.jsonl`,
  }));
  backend = new TestBackend(new DemoServer({ samples, sessions: [] }));
  buildLayout(document.body);
  session = new Session(testClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  await session.start();
  await settle();
  session.choose({ files: session.files.map(({ info }) => info.id), before: null, last: null });
  await until(() => rows().length === 9, 'the rows of all files');
  await settle();
});
afterEach(() => {
  closePages();
  session.client.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const rows = () => [...$('viewport').querySelectorAll<HTMLElement>('.flow .row')];
const texts = () => rows().map((row) => row.querySelector('.code')?.textContent ?? '');
const line = (row: number) => session.view.lineAt(rows()[row] as Element) as LineRef;
const editing = () => session.editors?.editing as Editing;
const idOf = (at: number) => session.files[at]?.info.id;
/** What the server was asked to change, with the file. */
const changes = () => backend.requests('change.add').map(({ file, change }) => [file, change.kind]);
const recordsOf = (name: string) => texts().filter((text) => text.includes(`"f":"${name}"`));
const key = async (target: Element, name: string, init: KeyboardEventInit = {}) => {
  target.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init }));
  await settle();
};
const counts = () => session.files.map(({ pending }) => pending.count);

it('a value', async () => {
  // The first record of the second file: the first file has one with the same id.
  expect(line(3).id).toBe(line(0).id);
  editing().edit(line(3), ['n']);
  await settle();
  const input = $('viewport').querySelector('input.value-input') as HTMLInputElement;
  expect(input.value).toBe('0');
  // Frames come meanwhile, and the first row is that of another file.
  session.view.update(() => {});
  await settle();
  expect(session.active?.info.name).toBe('a.jsonl');
  expect(input.isConnected).toBe(true);
  input.value = '70';
  await key(input, 'Enter');
  expect(changes()).toEqual([[idOf(1), 'set']]);
  expect(counts()).toEqual([0, 1, 0]);
  expect(recordsOf('a')).toHaveLength(3);
  expect(texts()[0]).toContain('"n":0');
  expect(texts()[3]).toContain('"n":70');
});

it('a record in the JSON editor', async () => {
  editing().editRecord(line(4));
  await until(() => $('viewport').querySelector('.record-editor') !== null, 'the editor');
  await settle();
  const area = $('viewport').querySelector('.record-editor textarea') as HTMLTextAreaElement;
  expect(area.value).toContain('"b"');
  expect(session.changes.edited?.file.info.id).toBe(idOf(1));
  // It stands in its own row, and there is only one.
  expect(rows().findIndex((row) => row.contains(area))).toBe(4);
  area.value = '{"f":"b","n":71}';
  area.dispatchEvent(new Event('input', { bubbles: true }));
  await key(area, 'Enter', { ctrlKey: true });
  expect(changes()).toEqual([[idOf(1), 'replace']]);
  expect($('viewport').querySelector('.record-editor')).toBeNull();
  expect(texts()[1]).toContain('"n":1');
  expect(texts()[4]).toContain('"n":71');
  expect(session.view.current).toMatchObject({ file: idOf(1) });
});

it('Escape closes the JSON editor, and changes nothing', async () => {
  editing().editRecord(line(7));
  await until(() => $('viewport').querySelector('.record-editor') !== null, 'the editor');
  await key($('viewport').querySelector('.record-editor textarea') as Element, 'Escape');
  expect($('viewport').querySelector('.record-editor')).toBeNull();
  expect(changes()).toEqual([]);
  expect(session.view.current).toMatchObject({ file: idOf(2), id: line(7).id });
});

it('a new record below, and one above the first of a file', async () => {
  for (const [insert, kind] of [
    [() => editing().insertBelow(line(3)), 'below'],
    [() => editing().insertAbove(line(3)), 'above'],
  ] as const) {
    const { length } = changes();
    insert();
    await until(() => $('viewport').querySelector('.record-editor') !== null, 'the editor');
    await settle();
    const area = $('viewport').querySelector('.record-editor textarea') as HTMLTextAreaElement;
    area.value = `{"f":"b","new":"${kind}"}`;
    area.dispatchEvent(new Event('input', { bubbles: true }));
    await key(area, 'Enter', { ctrlKey: true });
    await until(() => texts().some((text) => text.includes(`"${kind}"`)), 'the new record');
    expect(changes().slice(length)).toEqual([[idOf(1), 'insert']]);
  }
  expect(texts().slice(2, 6)).toEqual([
    expect.stringContaining('"f":"a","n":2'),
    expect.stringContaining('"above"'),
    expect.stringContaining('"f":"b","n":0'),
    expect.stringContaining('"below"'),
  ]);
  expect(counts()).toEqual([0, 2, 0]);
});

it('delete, restore, duplicate', async () => {
  editing().remove(line(3));
  await settle();
  expect(changes()).toEqual([[idOf(1), 'delete']]);
  expect(rows()[3]?.className).toContain('deleted');
  expect(rows()[0]?.className).not.toContain('deleted');
  editing().restore(line(3));
  await settle();
  expect(counts()).toEqual([0, 0, 0]);
  editing().duplicate(line(5));
  await settle();
  expect(changes().at(-1)).toEqual([idOf(1), 'duplicate']);
  expect(recordsOf('b')).toHaveLength(4);
  // A new record is taken back when it is deleted.
  editing().remove(line(6));
  await settle();
  expect(recordsOf('b')).toHaveLength(3);
  expect(counts()).toEqual([0, 0, 0]);
});

it('the name of a member', async () => {
  editing().rename(line(3), ['n']);
  const input = document.querySelector('input.new-key') as HTMLInputElement;
  input.value = 'm';
  await key(input, 'Enter');
  expect(changes()).toEqual([[idOf(1), 'rename']]);
  expect(texts()[0]).toContain('"n":0');
  expect(texts()[3]).toContain('"m":0');
});

it('nothing is changed in a file that is being saved, and the others can be', async () => {
  const told: (string | null)[] = [];
  session.on('notice', () => told.push(session.notice));
  const second = session.files[1] as unknown as { pending: object };
  second.pending = { ...second.pending, saving: { bytes: 0, total: 1 } };
  editing().remove(line(3));
  await settle();
  expect(changes()).toEqual([]);
  expect(told).toHaveLength(1);
  editing().remove(line(0));
  await settle();
  expect(changes()).toEqual([[idOf(0), 'delete']]);
});

it('the button of the editor', async () => {
  editing().editRecord(line(8));
  await until(() => $('viewport').querySelector('.record-editor') !== null, 'the editor');
  const area = $('viewport').querySelector('.record-editor textarea') as HTMLTextAreaElement;
  area.value = '{"f":"c"}';
  area.dispatchEvent(new Event('input', { bubbles: true }));
  const apply = [...$('viewport').querySelectorAll('button')].find(
    ({ textContent }) => textContent === recordEditor.apply,
  );
  apply?.click();
  await settle();
  expect(changes()).toEqual([[idOf(2), 'replace']]);
});
