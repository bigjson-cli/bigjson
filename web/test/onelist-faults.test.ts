// @vitest-environment happy-dom
// Several files in view as one list: files that are replaced on the disk, views that cannot be
// opened or have gone, and rows that cannot be read again.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { FileTab } from '../src/files.ts';
import { failure, until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, type Shown, showView } from './view.ts';

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const NAMES = ['a', 'b', 'c'];
/** The files `a`, `b` and `c`, all in view, with so many records each. */
async function show(count = 3): Promise<Shown> {
  const samples: SampleFile[] = NAMES.map((name) => ({
    ...fileOf(Array.from({ length: count }, (_, n) => `{"f":"${name}","n":${n}}`)),
    name: `${name}.jsonl`,
  }));
  const shown = await showView({ samples });
  open.push(shown);
  await settle();
  return shown;
}
const file = ({ session }: Shown, at: number) => session.files[at] as FileTab;
async function chooseAll({ session }: Shown): Promise<void> {
  session.choose({ files: session.files.map(({ info }) => info.id), before: null, last: null });
  await settle();
}
const rowsOf = (shown: Shown) =>
  shown.texts().map((text) => {
    const [, name, n] = /"f":\s*"(\w)".*"n":\s*(\d+)/.exec(text) ?? [];
    return name ? `${name}${n}` : text;
  });
const ALL = NAMES.flatMap((name) => [0, 1, 2].map((n) => `${name}${n}`));
const message = ({ host }: Shown) => host.querySelector<HTMLElement>('.nothing:not([hidden])');
/** Presses `Try again` in a row. */
const againIn = (shown: Shown, row: number) =>
  shown.click(shown.rows()[row]?.querySelector('[data-act="again"]'));
/** The files for which a view was asked. */
const opened = ({ backend }: Shown) => backend.requests('view.open').map((ask) => ask.file);

it('the same filter again asks anew for each file that was replaced on the disk, and only for these', async () => {
  const shown = await show();
  await chooseAll(shown);
  await shown.session.setFilter('n < 2');
  await settle();
  const again = async () => {
    const before = opened(shown).length;
    expect(await shown.session.setFilter('n < 2')).toBe(true);
    await settle();
    return opened(shown).slice(before);
  };
  expect(await again()).toEqual([]);
  const replaced = (at: number) =>
    shown.backend.push({
      ev: 'file.changed',
      file: file(shown, at).info.id,
      what: 'changed',
      canSaveAs: true,
    });
  replaced(1);
  expect(await again()).toEqual([file(shown, 1).info.id]);
  expect(await again()).toEqual([]);
  replaced(0);
  replaced(2);
  expect((await again()).sort()).toEqual([file(shown, 0).info.id, file(shown, 2).info.id].sort());
  expect(rowsOf(shown)).toEqual(['a0', 'a1', 'b0', 'b1', 'c0', 'c1']);
});

it('a file that cannot be opened has a row with its name, and the others are there', async () => {
  const shown = await show();
  const second = file(shown, 1).info.id;
  shown.backend.reply = (ask) =>
    ask.op === 'view.open' && ask.file === second ? failure('read_failed', 'The disk is broken') : undefined;
  await chooseAll(shown);
  expect(rowsOf(shown)).toEqual([
    ...ALL.slice(0, 3),
    'b.jsonl cannot be shown: The disk is brokenTry again',
    ...ALL.slice(6),
  ]);
  expect(message(shown)).toBeNull();
  // Again and again: the reason stays, until the file can be read.
  againIn(shown, 3);
  await settle();
  expect(rowsOf(shown)).toHaveLength(7);
  shown.backend.reply = () => undefined;
  againIn(shown, 3);
  await settle();
  expect(rowsOf(shown)).toEqual(ALL);
});

it('when no file can be opened, Try again asks for all of them', async () => {
  const shown = await show();
  shown.backend.reply = ({ op }) => (op === 'view.open' ? failure('read_failed', 'Broken') : undefined);
  // The first one has a view already: the filter opens it anew.
  await chooseAll(shown);
  for (const { place } of shown.session.files) shown.session.closePart(place);
  await shown.session.setFilter('n < 9');
  shown.backend.lose();
  await until(() => shown.client.state === 'open', 'the connection');
  await settle();
  expect(rowsOf(shown)).toEqual(NAMES.map((name) => `${name}.jsonl cannot be shown: BrokenTry again`));
  expect(message(shown)).toBeNull();
  shown.backend.reply = () => undefined;
  againIn(shown, 1);
  await settle();
  expect(rowsOf(shown)).toEqual(ALL);
  expect(message(shown)).toBeNull();
});

it('after a lost connection all rows come back by themselves', async () => {
  const shown = await show();
  await chooseAll(shown);
  shown.backend.lose();
  await until(() => shown.client.state !== 'open', 'the loss');
  await until(() => shown.client.state === 'open', 'the connection');
  await settle();
  expect(shown.session.files.map(({ place }) => place.windows !== null)).toEqual([true, true, true]);
  expect(rowsOf(shown)).toEqual(ALL);
});

it('rows that cannot be read again are told, with the name of their file', async () => {
  const shown = await show();
  await chooseAll(shown);
  const { place, info } = file(shown, 1);
  const view = place.windows?.view.id;
  const tell = vi.spyOn(shown.session, 'tell');
  shown.backend.reply = (ask) =>
    ask.op === 'view.window' && ask.view === view ? failure('read_failed', 'The disk is broken') : undefined;
  const change = { kind: 'delete' as const, container: [], id: shown.line(4).id };
  await shown.client.request('change.add', { file: info.id, change });
  await settle();
  expect(tell.mock.calls).toEqual([['b.jsonl cannot be shown: The disk is broken']]);
});

it('what is wrong with the filter in one file does not cover the others', async () => {
  const shown = await show();
  await chooseAll(shown);
  await shown.session.setFilter('n < 2');
  await settle();
  const { place } = file(shown, 0);
  shown.backend.push({ ...failure('internal'), view: place.windows?.view.id });
  await settle();
  expect(place.isBroken).toBe(true);
  expect(message(shown)).toBeNull();
  expect(rowsOf(shown)).toEqual(['a0', 'a1', 'b0', 'b1', 'c0', 'c1']);
  // With this file alone it is told as ever.
  shown.session.choose({ files: [place.file.info.id], before: null, last: null });
  await settle();
  expect(message(shown)?.textContent).toContain('Something went wrong while filtering');
});

it('a file of the list that is read again is there again, and the place stays', async () => {
  const shown = await show();
  await chooseAll(shown);
  const { session } = shown;
  await session.reload(file(shown, 1));
  await settle();
  expect(rowsOf(shown)).toEqual(ALL);
  expect(session.active?.info.name).toBe('a.jsonl');
});

it('a syntax error stands behind the records of its file, and the next file follows', async () => {
  const shown = await show();
  const syntaxError = { offset: 9, reason: 'unexpected character', context: '}}' };
  const second = file(shown, 1).info.id;
  await chooseAll(shown);
  const windows = file(shown, 1).place.windows as NonNullable<FileTab['place']['windows']>;
  vi.spyOn(windows, 'syntaxError', 'get').mockReturnValue(syntaxError);
  shown.session.view.update(() => {});
  await settle();
  const kinds = shown.rows().map((_, at) => shown.line(at));
  const at = kinds.findIndex(({ kind }) => kind === 'syntax-error');
  expect(at).toBe(6);
  expect(kinds[at]?.file).toBe(second);
  expect(rowsOf(shown).filter((_, row) => row !== at)).toEqual(ALL);
  // The arrows lead over it into the next file.
  shown.session.view.select?.(shown.line(5));
  for (const row of [6, 7]) {
    shown.key('ArrowDown');
    await settle();
    expect(shown.session.view.current).toMatchObject({
      file: shown.line(row).file,
      kind: shown.line(row).kind,
    });
  }
});

it('Try again opens the view of a replaced file anew, also after a finished count', async () => {
  const shown = await show();
  await chooseAll(shown);
  await shown.session.setFilter('n < 2');
  await settle();
  const second = file(shown, 1).info.id;
  const before = opened(shown).length;
  shown.session.tryAgain();
  await settle();
  expect(opened(shown).slice(before)).toEqual([]);
  shown.backend.push({ ev: 'file.changed', file: second, what: 'changed', canSaveAs: true });
  shown.session.tryAgain();
  await settle();
  expect(opened(shown).slice(before)).toEqual([second]);
});
