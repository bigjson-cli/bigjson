// @vitest-environment happy-dom
// The editor of a new record is open, and another tab deletes the records above it and saves. The
// text stays behind the nearest record that is left, or at the start, wherever the user looks.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Change, ContainerPath, RecordId } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { connect, settle } from './connect.ts';
import { drawn, fileOf, giveSizes, showView } from './view.ts';

const ends: (() => void)[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const end of ends.splice(0)) end();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const COUNT = 300;
const records = Array.from({ length: COUNT }, (_, at) => JSON.stringify({ n: at + 1 }));
type List = 'plain' | 'filtered' | 'zoomed';

/** The list on the screen, and another tab that knows all of its records. */
async function twoTabs(list: List) {
  const lines = list === 'zoomed' ? ['{"n":0}', `{"items":[${records}]}`] : records;
  const page = await showView({ samples: [fileOf(lines)] });
  await drawn(page);
  const { session, backend } = page;
  const other = connect(backend.server);
  ends.push(
    () => page.client.close(),
    () => other.transport.close(),
  );
  /** The records of the list as they are now. */
  const read = async (container: ContainerPath) => {
    const { view } = await other.ask('view.open', { file: 1, container, spec: null });
    const found: { id: RecordId; name: number }[] = [];
    for (;;) {
      const last = found.at(-1);
      const from = last ? { id: last.id } : { fraction: 0 };
      const fields = { view: view.id, from, dir: 1 as const, count: 100, inclusive: !last };
      const part = await other.ask('view.window', fields);
      found.push(
        ...part.records.map(({ id, text }) => ({ id, name: (JSON.parse(text) as { n: number }).n })),
      );
      if (part.end === 'end') return found;
    }
  };
  if (list === 'filtered') await session.setFilter('n > 0');
  if (list === 'zoomed') session.zoomTo([backend.server.file(1).root.record(1).id, 'items']);
  await until(() => page.texts()[0] === records[0], 'the list');
  await settle();
  return { ...page, other, read };
}

/** The user looks at the place of the draft, or elsewhere. */
const SCREENS = [null, 100, 250] as const;
/** The record above the draft, how many are deleted from it upwards, and what is above it then. */
const CASES = [
  [1, 1, null],
  [2, 1, 1],
  [100, 100, null],
  [150, 1, 149],
  [150, 100, 50],
] as const;
const all = (['plain', 'filtered', 'zoomed'] as const).flatMap((list) =>
  SCREENS.flatMap((screen) => CASES.map((one) => [list, screen, ...one] as const)),
);

it.each(all)('%s, screen at %s, behind %i, %i deleted', async (list, screen, above, count, left) => {
  const page = await twoTabs(list);
  const { session, other, read, numbers } = page;
  const container = session.place?.path ?? [];
  const before = await read(container);
  const show = async (number: number) => {
    session.goTo({ number });
    await until(() => numbers().includes(String(number)), `${number}`);
    await settle();
  };
  if (above > 2) await show(above);
  session.changes.openEditor(before[above - 1]?.id ?? '', '{"new":1}', true);
  await settle();
  if (screen !== null) await show(screen);
  for (const { id } of before.slice(above - count, above)) {
    await other.ask('change.add', { file: 1, change: { kind: 'delete', container, id } });
  }
  await settle();
  const { windows } = session.place ?? {};
  await other.ask('save', { file: 1 });
  await until(() => session.place?.windows !== windows && Boolean(session.place?.windows), 'the new view');
  await settle();
  const { editor } = session.place ?? {};
  expect(editor).toMatchObject({ isNew: true, text: '{"new":1}' });
  const now = await read(session.place?.path ?? []);
  expect(editor?.id === null ? null : now.find(({ id }) => id === editor?.id)?.name).toBe(left);
  expect(session.notice).toBeNull();
});

it.each([
  [1, [1], null],
  [2, [2], 1],
  [2, [1, 2], null],
  [3, [2, 3], 1],
  [150, [150], 149],
])('behind %i, a save, the screen far away, %j deleted, a save', async (above, gone, left) => {
  const page = await twoTabs('plain');
  const { session, other, read, numbers } = page;
  const show = async (number: number) => {
    session.goTo({ number });
    await until(() => numbers().includes(String(number)), `${number}`);
    await settle();
  };
  const save = async () => {
    const { windows } = session.place ?? {};
    await other.ask('save', { file: 1 });
    await until(() => session.place?.windows !== windows && Boolean(session.place?.windows), 'the new view');
    await settle();
  };
  const idOf = async (name: number) => (await read([])).find((one) => one.name === name)?.id ?? '';
  const change = async (made: Change) => {
    await other.ask('change.add', { file: 1, change: made });
    await settle();
  };
  if (above > 100) await show(above);
  session.changes.openEditor(await idOf(above), '{"new":1}', true);
  await settle();
  // The rows above the draft are not on the screen of the next view.
  await show(280);
  // Each record behind the first one has another id then.
  await change({ kind: 'replace', container: [], id: await idOf(1), text: '{"n":1,"longer":1}' });
  await save();
  for (const name of gone) await change({ kind: 'delete', container: [], id: await idOf(name) });
  await save();
  const { editor } = session.place ?? {};
  const now = await read([]);
  expect(editor?.id === null ? null : now.find(({ id }) => id === editor?.id)?.name).toBe(left);
});
