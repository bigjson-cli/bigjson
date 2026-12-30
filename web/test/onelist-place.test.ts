// @vitest-environment happy-dom
// The place in a list of several files stays when one of them is read again, saved, closed or grows.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { FileTab } from '../src/files.ts';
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
