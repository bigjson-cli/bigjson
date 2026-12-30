import { expect, it } from 'vitest';
import { DemoServer } from '../src/demo/server.ts';
import { TabFile } from '../src/files.ts';
import * as texts from '../src/texts/files.ts';
import * as records from '../src/texts/records.ts';
import type { Windows } from '../src/windows.ts';
import { connect, settle } from './connect.ts';

const info = {
  id: 1,
  path: '/a.jsonl',
  name: 'a.jsonl',
  kind: 'jsonl',
  holds: 'list',
  size: 100,
  pending: 0,
  records: 9,
} as const;

const USERS = '/data/exports/users.jsonl';

it('file.open finds the file that is open already, and tells nobody', async () => {
  const { ask, events } = connect();
  const { files } = await ask('hello', {});
  const { file } = await ask('file.open', { path: USERS });
  expect(file).toEqual(files.find((open) => open.path === USERS));
  await settle();
  expect(events).toEqual([]);
});

it('file.close closes the file for all tabs, with its views', async () => {
  const server = new DemoServer();
  const [one, two] = [connect(server), connect(server)];
  const { file } = await one.ask('file.open', { path: USERS });
  const { view } = await two.ask('view.open', { file: file.id, container: [], spec: null });

  expect(await one.ask('file.close', { file: file.id })).toEqual({ re: one.lastId() });

  expect((await two.ask('hello', {})).files.map((open) => open.path)).not.toContain(USERS);
  await expect(two.ask('view.close', { view: view.id })).rejects.toMatchObject({ code: 'not_open' });
  await expect(one.ask('file.close', { file: file.id })).rejects.toMatchObject({ code: 'not_open' });
});

it('file.open opens a closed file again, under a new id, as the last one', async () => {
  const { ask } = connect();
  const old = (await ask('file.open', { path: USERS })).file;
  await ask('file.close', { file: old.id });
  const { file } = await ask('file.open', { path: USERS, as: 'jsonl' });
  expect(file).toEqual({ ...old, id: expect.any(Number) });
  expect(file.id).not.toBe(old.id);
  expect((await ask('hello', {})).files.at(-1)).toEqual(file);
});

it('files.updated goes to all tabs when a file is closed or opened, after the answer', async () => {
  const server = new DemoServer();
  const [one, two] = [connect(server), connect(server)];
  const { file } = await one.ask('file.open', { path: USERS });
  const order: string[] = [];
  one.transport.onMessage((message) => order.push('ev' in message ? message.ev : 'answer'));

  const told = [one.next('files.updated'), two.next('files.updated')];
  await one.ask('file.close', { file: file.id });
  for (const event of await Promise.all(told)) expect(event.files).toHaveLength(3);

  const toldAgain = [one.next('files.updated'), two.next('files.updated')];
  await one.ask('file.open', { path: USERS });
  for (const event of await Promise.all(toldAgain)) expect(event.files.at(-1)?.path).toBe(USERS);
  expect(order).toEqual(['answer', 'files.updated', 'answer', 'files.updated']);
});

it('file.open refuses a path without a file, and a folder', async () => {
  const { ask } = connect();
  await expect(ask('file.open', { path: '/data/no.json' })).rejects.toMatchObject({
    code: 'not_found',
    message: texts.notFound('/data/no.json'),
  });
  await expect(ask('file.open', { path: '/data/exports' })).rejects.toMatchObject({
    code: 'is_folder',
    message: texts.isFolder('/data/exports'),
  });
});

it('a path that is not whole begins in the folder of the program', async () => {
  const { ask } = connect();
  const START = '/var/log/shop';
  for (const path of ['', '.', '../shop/']) {
    await expect(ask('file.open', { path }), path).rejects.toMatchObject({
      code: 'is_folder',
      message: texts.isFolder(START),
    });
  }
  await expect(ask('file.open', { path: 'no.json' })).rejects.toMatchObject({
    code: 'not_found',
    message: texts.notFound('no.json'),
  });
  const { file } = await ask('file.open', { path: './events-2026-12.jsonl' });
  expect(file.path).toBe(`${START}/events-2026-12.jsonl`);
});

it('file.open refuses to read a sample as another kind', async () => {
  const { ask } = connect();
  const { file } = await ask('file.open', { path: USERS });
  await ask('file.close', { file: file.id });
  await expect(ask('file.open', { path: USERS, as: 'json' })).rejects.toMatchObject({ code: 'internal' });
});

it('leaving a stage remembers its place', () => {
  const { place } = new TabFile(info, 2);
  place.stages = [
    { id: 1, text: 'a == 1' },
    { id: 2, parent: 1, text: 'b == 1' },
  ];
  const at = (id: string, fraction: number) => ({ anchor: { id, line: 1, px: 3 }, fraction });
  Object.assign(place, at('10', 0.1));
  const line = { id: '10', key: '', path: [], kind: 'compact' } as const;
  Object.assign(place, { draft: 'typed', refused: { message: 'No.' }, current: line });
  place.goTo(1);
  // One that was never shown begins at the top, with nothing of the other.
  expect(place).toMatchObject({ stage: 1, anchor: null, fraction: 0 });
  expect(place).toMatchObject({ draft: '', refused: null, current: null, editing: null });
  Object.assign(place, at('20', 0.2));
  place.editing = 1;
  place.goTo(2);
  expect(place.editing).toBeNull();
  Object.assign(place, at('30', 0.3));
  place.goTo(1);
  expect(place).toMatchObject({ stage: 1, ...at('20', 0.2) });
  place.goTo(null);
  expect(place).toMatchObject({ stage: null, ...at('10', 0.1) });
  expect(place.left.get(2)).toEqual(at('30', 0.3));
});

it('only what is folded by hand is to be kept', () => {
  const [info] = new DemoServer().files;
  if (!info) throw new Error('no file');
  const { place } = new TabFile(info, 2);
  place.folds.setOpen('5', [], true);
  place.folds.openFully('6');
  place.folds.showInFull('7', ['a']);
  expect(place.kept()).toEqual(['7', '6', '5']);
  // "Fold all" forgets what was done to single records, but not that a text is shown in full.
  place.folds.setAll(false);
  expect(place.kept()).toEqual(['7']);
  expect(place.folds.isFull('7', ['a'])).toBe(true);
});

it('numbers in the breadcrumb of a document do not outlive a save', () => {
  const info = new DemoServer().files.find(({ kind }) => kind === 'json');
  if (!info) throw new Error('no document');
  const file = new TabFile(info, 2);
  const place = file.placeAt(['50', 'orders', 6], 2);
  file.place = place;
  file.setLabel(['50'], 'data');
  file.setLabel(['50', 'orders', 6], records.numbered(7), true);
  const view = { id: 9 };
  Object.assign(place, { windows: { view, told: null, close: () => {} } });
  const labels = () => place.crumbs.slice(1).map(({ label }) => label);
  expect(labels()).toEqual(['data', 'orders', records.numbered(7)]);
  const moveTo = (container: (string | number)[]) =>
    file.moveTo([{ view: 9, container, anchor: null, ids: {} }], 2);
  moveTo(['60', 'orders', 4]);
  // A name is still right, and a place in a list is counted from now.
  expect(labels()).toEqual(['data', 'orders', records.numbered(5)]);
  file.setLabel(['60', 'orders', 4], records.numbered(5), true);
  moveTo(['60', 'orders', 2]);
  expect(labels()).toEqual(['data', 'orders', records.numbered(3)]);
  // In a document that is a list, the record itself has a number.
  file.setLabel(['60'], records.numbered(3), true);
  moveTo(['60', 'orders', 4]);
  expect(labels()[0]).toBe(records.numbered(3));
  moveTo(['70', 'orders', 4]);
  expect(labels()[0]).toBe(records.unnumbered);
});

it('of the records above a new one the nearest hundred are known', () => {
  const { place } = new TabFile(info, 2);
  const ids = (count: number, from = 0) => Array.from({ length: count }, (_, at) => `${from + at}`);
  const seen = (found: ReturnType<Windows['above']>) => {
    Object.assign(place, { windows: { above: () => found } });
    return place.above;
  };
  place.editor = { id: 'a', isNew: true, text: '' };
  expect(seen({ ids: ids(90), isAll: true })).toMatchObject({ ids: ids(90), isAll: true });
  // The rows begin at the screen again. What was known is known still.
  expect(seen({ ids: ids(5), isAll: false })).toMatchObject({ ids: ids(90), isAll: true });
  expect(seen(null)).toMatchObject({ ids: ids(90), isAll: true });
  // Others have come between them, and one of those of before does not fit any more.
  const more = [...ids(11, 1_000), ...ids(5)];
  const all = [...more, ...ids(84, 5)];
  expect(seen({ ids: more, isAll: false })).toMatchObject({ ids: all, isAll: false });
  expect(place.above.ids).toHaveLength(100);
  place.editor = { id: 'b', isNew: true, text: '' };
  expect(seen(null)).toMatchObject({ isAll: false });
  expect(place.above.ids).toEqual([]);
});
