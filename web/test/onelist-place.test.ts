// @vitest-environment happy-dom
// The place in a list of several files stays when one of them is read again, saved, closed or grows.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { FileTab, TabPlace } from '../src/files.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const file = ({ session }: Shown, name: string) =>
  session.files.find(({ info }) => info.name === `${name}.jsonl`) as FileTab;
const rowsOf = (shown: Shown) =>
  shown.texts().map((text) => {
    const [, name, n] = /"f":\s*"(\w)".*"n":\s*(\d+)/.exec(text) ?? [];
    return name ? `${name}${n}` : text;
  });
/** Three files with 30 records each, all in view, with `b5` as the first row. */
async function atB5(): Promise<Shown> {
  const samples: SampleFile[] = ['a', 'b', 'c'].map((name) => ({
    ...fileOf(Array.from({ length: 30 }, (_, n) => `{"f":"${name}","n":${n}}`)),
    name: `${name}.jsonl`,
  }));
  const shown = await showView({ samples });
  open.push(shown);
  await settle();
  shown.session.choose({ files: shown.session.files.map(({ info }) => info.id), before: null, last: null });
  await settle();
  shown.wheel(35 * LINE);
  await settle();
  expect(rowsOf(shown)[0]).toBe('b5');
  return shown;
}

it.each(['a', 'b', 'c'])('when %s is read again', async (name) => {
  const shown = await atB5();
  await shown.session.reload(file(shown, name));
  await settle();
  expect(rowsOf(shown)[0]).toBe('b5');
  expect(shown.session.active).toBe(file(shown, 'b'));
});

it.each(['a', 'c'])('when %s is closed', async (name) => {
  const shown = await atB5();
  await shown.session.closeAll([file(shown, name)]);
  await settle();
  expect(shown.session.inView).toHaveLength(2);
  expect(rowsOf(shown)[0]).toBe('b5');
});

it('when the file of the first row is closed, the next one begins', async () => {
  const shown = await atB5();
  await shown.session.closeAll([file(shown, 'b')]);
  await settle();
  expect(rowsOf(shown)[0]).toBe('c0');
});

it.each(['a', 'b', 'c'])('when a change in %s is saved', async (name) => {
  const shown = await atB5();
  const own = file(shown, name);
  const change = { kind: 'set' as const, container: [], id: '0', path: ['n'], text: '99' };
  const records = await shown.client.request('change.add', { file: own.info.id, change });
  expect(records).toBeTruthy();
  await settle();
  expect(own.pending.count).toBe(1);
  await shown.session.changes.save(own);
  await until(() => own.pending.saving === null && own.pending.count === 0, 'the save');
  await settle();
  expect(rowsOf(shown)[0]).toBe('b5');
});

it('when another file comes into view, and its view is open before anything is drawn', async () => {
  const shown = await atB5();
  const { session } = shown;
  const [a, b, c] = ['a', 'b', 'c'].map((name) => file(shown, name).info.id) as [number, number, number];
  session.choose({ files: [b], before: null, last: b });
  await settle();
  expect(rowsOf(shown)[0]).toBe('b5');
  const frames: (() => void)[] = [];
  vi.stubGlobal('requestAnimationFrame', (run: () => void) => frames.push(run));
  const go = async () => {
    vi.stubGlobal('requestAnimationFrame', (run: () => void) => setTimeout(run));
    for (const run of frames.splice(0)) run();
    await settle();
  };
  session.choose({ files: [b, c], before: null, last: c });
  await until(() => file(shown, 'c').place.windows !== null, 'the view');
  await settle();
  await go();
  expect(rowsOf(shown)[0]).toBe('b5');
  // The same when the filter comes before the frame, and when the file of the first row goes.
  vi.stubGlobal('requestAnimationFrame', (run: () => void) => frames.push(run));
  session.choose({ files: [a, b, c], before: null, last: a });
  void session.setFilter('n >= 3');
  await until(() => file(shown, 'a').place.filter !== null, 'the filter');
  await settle();
  await go();
  expect(rowsOf(shown)[0]).toBe('b5');
});

it('when all records unfold, and fold again', async () => {
  const shown = await atB5();
  shown.session.foldAll(true, 1);
  await settle();
  expect(shown.line(0)).toMatchObject({ kind: 'open', file: file(shown, 'b').info.id });
  expect(shown.texts()[1]).toContain('"b"');
  expect(shown.texts()[2]).toContain('5');
  // The list is read on into the next file, and its records are open, too.
  shown.key('End');
  await settle();
  expect(shown.texts().slice(-4).join('')).toMatch(/^\{.*"c".*29.*\}$/);
  shown.session.foldAll(false);
  await settle();
  expect(rowsOf(shown).at(-1)).toBe('c29');
});

it('when its place in the file becomes another one before the list is drawn', async () => {
  const shown = await atB5();
  const { session } = shown;
  const [b, c] = ['b', 'c'].map((name) => file(shown, name).info.id) as [number, number];
  const place = file(shown, 'b').place as TabPlace;
  const next = place.windows?.next(shown.line(5).id, 1) as { id: string };
  const frames: (() => void)[] = [];
  vi.stubGlobal('requestAnimationFrame', (run: () => void) => frames.push(run));
  session.choose({ files: [b, c], before: null, last: b });
  // After a save the records have other ids, and a record can be asked for.
  place.anchor = { id: next.id, line: 0, px: 0 };
  session.view.show(place);
  vi.stubGlobal('requestAnimationFrame', (run: () => void) => setTimeout(run));
  for (const run of frames.splice(0)) run();
  await settle();
  expect(rowsOf(shown)[0]).toBe('b11');
});

it('a record by its number is one of the file of the first row, and scrolling ends the search for it', async () => {
  const shown = await atB5();
  const { session, backend } = shown;
  session.goTo({ number: 21 });
  await settle();
  expect(rowsOf(shown)[0]).toBe('b20');
  expect(session.view.current).toMatchObject({ file: file(shown, 'b').info.id });
  const isNumber = (ask: { op: string; from?: object }) =>
    ask.op === 'view.window' && 'number' in (ask.from ?? {});
  backend.reply = (ask) => (isNumber(ask as never) ? 'hold' : undefined);
  session.goTo({ number: 2 });
  await settle();
  // The scroller knows of the search: after a moment the rows are pale.
  await until(() => session.view.waiting, 'the pale rows');
  shown.wheel(3 * LINE);
  await settle();
  expect(session.view.waiting).toBe(false);
  expect(rowsOf(shown)[0]).toBe('b23');
  backend.release();
  await settle();
  expect(rowsOf(shown)[0]).toBe('b23');
});
