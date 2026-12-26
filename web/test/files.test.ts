import { expect, it } from 'vitest';
import { DemoServer } from '../src/demo/server.ts';
import { TabFile } from '../src/files.ts';
import { connect, settle } from './connect.ts';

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
    message: 'No file at `/data/no.json`',
  });
  await expect(ask('file.open', { path: '/data/exports' })).rejects.toMatchObject({ code: 'is_folder' });
});

it('file.open refuses to read a sample as another kind', async () => {
  const { ask } = connect();
  const { file } = await ask('file.open', { path: USERS });
  await ask('file.close', { file: file.id });
  await expect(ask('file.open', { path: USERS, as: 'json' })).rejects.toMatchObject({ code: 'internal' });
});

it('leaving a stage remembers its place', () => {
  const info = {
    id: 1,
    path: '/a.jsonl',
    name: 'a.jsonl',
    kind: 'jsonl',
    size: 100,
    pending: 0,
    records: 9,
  } as const;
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
