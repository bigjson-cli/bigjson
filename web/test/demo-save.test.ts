// Save and Save as in the demo server: nothing is written, but everything is where a save of
// the program would leave it.
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { FOLDER } from '../src/demo/sessions.ts';
import type { Change, ContainerPath, RecordId, ServerEvent, ViewRecord } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';
import { fileOf } from './view.ts';

const tabs: TestTab[] = [];
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
});

const LINES = ['{"n":0,"items":[{"p":1},{"p":2},{"p":3}]}', '{"n":1}', '{"n":2}', '{"n":3}'];
const lines = (texts: readonly string[] = LINES, name = 'test.jsonl'): SampleFile => ({
  ...fileOf(texts),
  name,
});
const DOCUMENT: SampleFile = {
  ...{ dir: '/', name: 'test.json', kind: 'json', sizeLabel: '' },
  content: [
    { key: 'made', value: '"é"' },
    {
      key: 'rows',
      value: { count: 4, recordBytes: 60, make: (at) => ({ text: LINES[at] as string, valid: true }) },
    },
    { key: 'meta', value: '{"tags":["a","b"]}' },
  ],
};

/** A list without records. */
const EMPTY = {
  ...{ count: 0, recordBytes: 1 },
  make: () => ({ text: '1', valid: true as const }),
};

function start(options: DemoOptions = {}, samples: SampleFile[] = [lines()]) {
  const server = new DemoServer({ samples, ...options });
  const started = { server, tab: connect(server), other: connect(server) };
  tabs.push(started.tab, started.other);
  return started;
}

const openView = async (tab: TestTab, container: ContainerPath = [], text?: string) => {
  const spec = text === undefined ? null : ({ mode: 'filter', text } as const);
  return (await tab.ask('view.open', { file: 1, container, spec })).view;
};
const read = async (tab: TestTab, container: ContainerPath = [], file = 1): Promise<ViewRecord[]> => {
  const { view } = await tab.ask('view.open', { file, container, spec: null });
  const from = { fraction: 0 };
  const { records } = await tab.ask('view.window', {
    view: view.id,
    from,
    dir: 1,
    count: 200,
    inclusive: true,
  });
  await tab.ask('view.close', { view: view.id });
  return records;
};
const idsOf = async (tab: TestTab, container: ContainerPath = []) =>
  (await read(tab, container)).map(({ id }) => id);
const textsOf = (records: readonly ViewRecord[]) => records.map(({ text }) => text.trimEnd());
const add = (tab: TestTab, change: Change) => tab.ask('change.add', { file: 1, change });
const insert = (tab: TestTab, after: RecordId | null, text: string, container: ContainerPath = []) =>
  add(tab, { kind: 'insert', container, after, text });
const remove = (tab: TestTab, id = '', container: ContainerPath = []) =>
  add(tab, { kind: 'delete', container, id });
const save = (tab: TestTab, force = false) => tab.ask('save', { file: 1, ...(force && { force }) });
const refusal = (code: string, message: unknown = expect.any(String)) =>
  expect.objectContaining({ code, message });
const eventsOf = <E extends ServerEvent['ev']>(tab: TestTab, ev: E) =>
  tab.events.filter((event): event is Extract<ServerEvent, { ev: E }> => event.ev === ev);
const forget = (...all: TestTab[]) => {
  for (const { events } of all) events.length = 0;
};
const openFile = async (tab: TestTab) => (await tab.ask('hello', {})).files[0];

/** The bytes of a file, from the texts of its records at their places. */
async function bytesOf(tab: TestTab): Promise<string> {
  const { size = 0, kind } = (await openFile(tab)) ?? {};
  const bytes = Buffer.alloc(size, '?');
  const records = await read(tab);
  if (kind === 'jsonl') {
    for (const { at, bytes: length, text } of records) {
      bytes.write(`${text}${' '.repeat((length ?? 0) - Buffer.byteLength(text))}\n`, at);
    }
    return bytes.toString();
  }
  bytes.write('{\n');
  for (const [index, { at, id, key }] of records.entries()) {
    const { text } = (await tab.ask('record.get', { file: 1, container: [], record: id, full: true })) as {
      text: string;
    };
    const end = index < records.length - 1 ? ',\n' : '\n}\n';
    bytes.write(`  ${JSON.stringify(key)}: ${text}${end}`, at - 2);
  }
  return bytes.toString();
}

describe('a save moves the ids', () => {
  it('of lines, with the anchors of each tab', async () => {
    const { tab, other } = start();
    const [zero = '', one = '', two = '', three = ''] = await idsOf(tab);
    const items = await idsOf(tab, [zero, 'items']);
    const views = {
      all: await openView(tab),
      filtered: await openView(tab, [], 'n > 1'),
      inside: await openView(other, [zero, 'items']),
      gone: await openView(other, [zero, 'items', 2]),
    };
    const { id: added = '' } = await insert(tab, null, '{"new": "é"}');
    await remove(tab, two);
    await add(tab, { kind: 'rename', container: [], id: zero, path: ['items'], to: 'things' });
    await remove(tab, items[0], [zero, 'items']);
    await insert(tab, items[1] as string, '9', [zero, 'items']);
    await add(tab, { kind: 'set', container: [], id: zero, path: ['things', 2], text: '7' });
    await tab.ask('view.hint', { view: views.all.id, anchor: two, keep: [zero, two, added, three, 'no'] });
    await tab.ask('view.hint', { view: views.filtered.id, anchor: 'none' });
    await other.ask('view.hint', { view: views.inside.id, anchor: items[0] as string, keep: items });
    await settle();
    forget(tab, other);

    const order: string[] = [];
    tab.transport.onMessage((message) => order.push('ev' in message ? message.ev : 'answer'));
    const { file, identity, anchors } = await save(tab);
    await settle();
    expect(order).toEqual(['save.progress', 'answer', 'save.progress', 'files.updated', 'profile.ready']);

    const texts = ['{"new":"é"}', '{"n":0,"things":[{"p":2},9,7]}', '{"n":1}', '{"n":3}'];
    const records = await read(tab);
    expect(textsOf(records)).toEqual(texts);
    expect(records.every((record) => !record.state && !record.changed)).toBe(true);
    const [first, second, third, fourth] = records.map(({ id }) => id);
    expect(await bytesOf(tab)).toMatch(
      /^\{"new":"é"\} *\n\{"n":0,"things":\[\{"p":2\},9,7\]\} *\n\{"n":1\} *\n\{"n":3\} *\n$/,
    );
    expect(file).toMatchObject({ id: 1, pending: 0, records: 4, size: identity.size });
    expect(await openFile(tab)).toEqual(file);
    expect(identity.head).toMatch(/^[0-9a-f]{64}$/);
    // The newest view comes first.
    expect(anchors).toEqual([
      { view: views.filtered.id, container: [], anchor: null, ids: {} },
      {
        ...{ view: views.all.id, container: [], anchor: fourth },
        ids: { [zero]: second, [added]: first, [three]: fourth },
      },
    ]);
    const done = { ev: 'save.progress', file: 1, written: file.size, total: file.size, done: true };
    const begun = { ...done, written: 0, done: false };
    expect(eventsOf(tab, 'save.progress')).toEqual([begun, { ...done, anchors }]);
    const things = await idsOf(tab, [second as string, 'things']);
    expect(eventsOf(other, 'save.progress')).toEqual([
      begun,
      {
        ...done,
        anchors: [
          // The item was another value.
          { view: views.gone.id, container: null, anchor: null, ids: {} },
          {
            ...{ view: views.inside.id, container: [second, 'things'], anchor: things[0] },
            ids: { [items[1] as string]: things[0], [items[2] as string]: things[2] },
          },
        ],
      },
    ]);
    expect(third).not.toBe(one);
    for (const { id } of [views.all, views.filtered]) {
      await expect(tab.ask('view.hint', { view: id, anchor: null })).rejects.toEqual(refusal('not_open'));
    }
    // Both directions are empty, and the number of the state goes on.
    const { rev, ...list } = await tab.ask('change.list', { file: 1 });
    expect(list).toMatchObject({ changes: [], undoable: false, redoable: false });
    expect(rev).toBe(7);
    // No number is used twice.
    expect(await insert(tab, null, '1')).toMatchObject({ seq: 8, id: 'start+1' });
  });

  it('of a document', async () => {
    const { tab, other } = start({}, [DOCUMENT]);
    expect(JSON.parse(await bytesOf(tab))).toEqual({
      ...{ made: 'é', rows: LINES.map((text) => JSON.parse(text)), meta: { tags: ['a', 'b'] } },
    });
    const [made = '', rows = '', meta = ''] = await idsOf(tab);
    const list = await idsOf(tab, [rows]);
    const inRows = await openView(other, [rows, 0, 'items']);
    const tags = await openView(other, [meta, 'tags']);
    await add(tab, { kind: 'rename', container: [], id: made, path: [], to: 'at' });
    await insert(tab, null, '[]', [rows]);
    await remove(tab, list[1], [rows]);
    await remove(tab, list[3], [rows]);
    await insert(tab, list[3] as string, '"last"', [rows]);
    await save(tab);
    const expected = {
      at: 'é',
      rows: [[], JSON.parse(LINES[0] as string), JSON.parse(LINES[2] as string), 'last'],
      meta: { tags: ['a', 'b'] },
    };
    expect(JSON.parse(await bytesOf(tab))).toEqual(expected);
    const [, newRows = '', newMeta = ''] = await idsOf(tab);
    const progress = eventsOf(other, 'save.progress').at(-1);
    expect(progress?.anchors?.map(({ container }) => container)).toEqual([
      [newMeta, 'tags'],
      [newRows, 1, 'items'],
    ]);
    for (const { id, container } of [
      { id: inRows.id, container: [newRows, 1, 'items'] },
      { id: tags.id, container: [newMeta, 'tags'] },
    ]) {
      expect(progress?.anchors?.find(({ view }) => view === id)?.container).toEqual(container);
      expect((await read(tab, container)).length).toBeGreaterThan(1);
    }
    // Once more, on top of the first save: a list that is empty, and a member that goes.
    for (const id of await idsOf(tab, [newRows])) await remove(tab, id, [newRows]);
    await remove(tab, newMeta);
    await save(tab);
    expect(JSON.parse(await bytesOf(tab))).toEqual({ at: 'é', rows: [] });
  });

  it('of a list that only moves, and to the record above when none is left below', async () => {
    const { tab } = start({}, [DOCUMENT]);
    const [made = '', rows = ''] = await idsOf(tab);
    const before = await idsOf(tab, [rows]);
    await add(tab, { kind: 'set', container: [], id: made, path: [], text: '"a longer text"' });
    const view = await openView(tab, [rows]);
    await tab.ask('view.hint', { view: view.id, anchor: before[3] as string });
    const { anchors } = await save(tab);
    const [, moved = ''] = await idsOf(tab);
    const shift = Number(moved) - Number(rows);
    expect(shift).toBeGreaterThan(0);
    const after = await idsOf(tab, [moved]);
    expect(after).toEqual(before.map((id) => `${Number(id) + shift}`));
    expect(anchors).toEqual([{ view: view.id, container: [moved], anchor: after[3], ids: {} }]);
    const again = await openView(tab, [moved]);
    await tab.ask('view.hint', { view: again.id, anchor: after[2] as string });
    for (const id of after.slice(2)) await remove(tab, id, [moved]);
    expect((await save(tab)).anchors).toMatchObject([{ container: [moved], anchor: after[1] }]);
  });

  it('of a view in a list that nobody has touched', async () => {
    const { tab, other } = start({}, [DOCUMENT]);
    const [, rows = '', meta = ''] = await idsOf(tab);
    const sub = await openView(other, [rows, 0, 'items']);
    const change = async (text: string) => {
      const last = (await idsOf(tab)).at(-1) ?? meta;
      await add(tab, { kind: 'set', container: [], id: last, path: ['tags'], text });
    };
    await change('1');
    await save(tab);
    expect(eventsOf(other, 'save.progress').at(-1)?.anchors).toMatchObject([
      { view: sub.id, container: [rows, 0, 'items'] },
    ]);
    // The map of an earlier save says nothing about this one.
    await remove(tab, (await idsOf(tab, [rows]))[0], [rows]);
    await save(tab);
    const ids = await idsOf(tab, [rows]);
    const list = await openView(other, [rows]);
    await other.ask('view.hint', { view: list.id, anchor: ids[1] as string, keep: ids });
    await tab.ask('stages.change', {
      file: 1,
      container: [rows, 1],
      change: { kind: 'add', text: '$line > 0' },
    });
    await change('2');
    forget(other);
    await save(tab);
    expect(eventsOf(other, 'save.progress').at(-1)?.anchors).toEqual([
      {
        view: list.id,
        container: [rows],
        anchor: ids[1],
        ids: Object.fromEntries(ids.map((id) => [id, id])),
      },
    ]);
    const stages = async (at: number) =>
      (await tab.ask('stages.get', { file: 1, container: [rows, at] })).stages;
    expect([(await stages(0)).length, (await stages(1)).length]).toEqual([0, 1]);
    // Also when nothing is pending.
    await tab.ask('save.as', { file: 1, path: '/new.json' });
    expect((await stages(1)).length).toBe(1);
  });

  it('and other views of the file go on after it', async () => {
    const none = { count: 0, recordBytes: 1, make: () => ({ text: '1', valid: true as const }) };
    const { tab } = start({}, [{ ...lines(), content: none }]);
    await insert(tab, null, '{"n":5}');
    await save(tab);
    expect(textsOf(await read(tab))).toEqual(['{"n":5}']);
    const [id = ''] = await idsOf(tab);
    await add(tab, { kind: 'set', container: [], id, path: ['n'], text: '6' });
    await remove(tab, id);
    await save(tab);
    expect(await openFile(tab)).toMatchObject({ records: 0, size: 0 });
    // Closed and opened again, it is as it was saved.
    await insert(tab, null, '{"n":7}');
    await save(tab);
    await tab.ask('file.close', { file: 1 });
    const { file } = await tab.ask('file.open', { path: '/test.jsonl' });
    expect(textsOf(await read(tab, [], file.id))).toEqual(['{"n":7}']);
    const { entries } = await tab.ask('fs.list', { path: '/', all: false });
    expect(entries.find(({ name }) => name === 'test.jsonl')?.size).toBe(file.size);
  });
});

it('a save while the file is indexed', async () => {
  const step = new Stepper();
  const { tab } = start({ indexing: { steps: 3, step } });
  const [zero = ''] = await idsOf(tab);
  step.next();
  await until(() => eventsOf(tab, 'index.progress').length === 1, 'the first step');
  await remove(tab, zero);
  const { file } = await save(tab);
  // The lines were counted while they were written.
  expect(file.records).toBe(3);
  forget(tab);
  step.next();
  await settle();
  step.next();
  await settle();
  expect(eventsOf(tab, 'index.progress')).toEqual([]);
  expect(await openFile(tab)).toMatchObject({ records: 3 });
});

it('a list of a document is not there until the index has come to it again', async () => {
  const step = new Stepper();
  const savedIndexing = { steps: 2, step };
  const { tab, other } = start({ savedIndexing }, [DOCUMENT]);
  const [, rows = ''] = await idsOf(tab);
  const list = await openView(other, [rows]);
  await remove(tab, (await idsOf(tab, [rows]))[0], [rows]);
  forget(other);
  const { file } = await save(tab);
  expect(file.records).toBeNull();
  await settle();
  const [anchor] = eventsOf(other, 'save.progress').at(-1)?.anchors ?? [];
  expect(anchor).toMatchObject({ view: list.id, container: [expect.any(String)] });
  const container = anchor?.container ?? [];
  const GONE = refusal('container_gone');
  const asks = [
    () => openView(other, container),
    () => other.ask('profile.get', { file: 1, container }),
    () => other.ask('index.list', { file: 1, container }),
    () => insert(other, null, '1', container),
    () => other.ask('stages.change', { file: 1, container, change: { kind: 'add', text: '$line > 0' } }),
  ];
  for (const ask of asks) await expect(ask()).rejects.toEqual(GONE);
  await expect(other.ask('index.create', { file: 1, container, fields: ['n'] })).rejects.toEqual(GONE);
  // The file itself can be opened at once.
  await openView(other);
  for (let steps = 0; steps < 2; steps++) {
    step.next();
    await until(() => eventsOf(other, 'index.progress').length > steps, 'the next step');
    // The list begins in the first half of the file.
    for (const ask of asks) await ask();
    expect((await openFile(tab))?.records).toBe(steps === 0 ? null : 3);
  }
});

it('the same after a rebuild, but a list of lines is there at once', async () => {
  for (const [sample, isLate] of [
    [DOCUMENT, true],
    [lines(), false],
  ] as const) {
    const step = new Stepper();
    const sessions = [{ name: 'one', files: [`/${sample.name}`], state: 'open' as const }];
    const { tab } = start({ indexing: { steps: 2, step }, sessions }, [sample]);
    await openFile(tab); // the tab is connected, and hears of each step
    for (let steps = 0; steps < 2; steps++) {
      step.next();
      await until(() => eventsOf(tab, 'index.progress').length > steps, 'the next step');
    }
    const [zero = '', rows = ''] = await idsOf(tab);
    await openView(tab, isLate ? [rows] : [zero, 'items']);
    const container = isLate ? [rows] : [zero, 'items'];
    await tab.ask('index.rebuild', { file: 1 });
    const asked = openView(tab, container);
    if (isLate) await expect(asked).rejects.toEqual(refusal('container_gone'));
    else await asked;
  }
});

it('a save of nothing writes nothing, and ends in all tabs', async () => {
  const { server, tab, other } = start();
  const [zero = '', one = ''] = await idsOf(tab);
  const view = await openView(tab);
  await tab.ask('view.hint', { view: view.id, anchor: one, keep: [zero] });
  forget(tab, other);
  const { anchors, file } = await save(tab);
  expect(anchors).toEqual([{ view: view.id, container: [], anchor: one, ids: { [zero]: zero } }]);
  expect(file).toEqual(await openFile(tab));
  await settle();
  expect(tab.events).toEqual([expect.objectContaining({ ev: 'save.progress', done: true, anchors })]);
  expect(other.events).toEqual([expect.objectContaining({ ev: 'save.progress', done: true, anchors: [] })]);
  expect(server.file(1).rev).toBe(0);
  // The views are gone, as after every save.
  await expect(tab.ask('view.hint', { view: view.id, anchor: null })).rejects.toEqual(refusal('not_open'));
});

it.each(['changed', 'grown', 'gone'] as const)(
  'a save of nothing is done when the file has %s',
  async (what) => {
    const { server, tab } = start();
    server.changeOnDisk(1, what);
    expect(await save(tab)).toMatchObject({ file: { id: 1, pending: 0 } });
    // The file is still another one.
    await expect(insert(tab, null, '1').then(() => save(tab))).rejects.toEqual(
      refusal(what === 'grown' ? 'busy' : 'changed'),
    );
  },
);

it('an answer is never older than an event before it', async () => {
  const { server, tab, other } = start();
  const [zero = '', one = ''] = await idsOf(tab);
  let heard = 0;
  let checked = 0;
  other.transport.onMessage((message) => {
    if ('ev' in message && message.ev === 'changes.updated') heard = message.rev;
  });
  const check = async () => {
    await settle();
    const { view } = await other.ask('view.open', { file: 1, container: [], spec: null });
    const from = { fraction: 0 };
    const window = await other.ask('view.window', { view: view.id, from, dir: 1, count: 1, inclusive: true });
    const [first] = window.records;
    const record = await other.ask('record.get', { file: 1, container: [], record: first?.id ?? '' });
    const { rev } = await other.ask('change.list', { file: 1 });
    expect([window.rev, record.rev, rev]).toEqual(Array(3).fill(server.file(1).rev));
    expect(window.rev).toBeGreaterThanOrEqual(Math.max(1, heard));
    checked += 1;
  };
  await remove(tab, one);
  await check();
  await tab.ask('change.undo', { file: 1 });
  await check();
  await add(tab, { kind: 'set', container: [], id: zero, path: ['n'], text: '5' });
  await save(tab);
  await check();
  await tab.ask('file.reload', { file: 1 });
  await check();
  await tab.ask('save.as', { file: 1, path: '/c.jsonl' });
  await check();
  expect([heard, checked]).toEqual([3, 5]);
});

describe('a save fails where the test wants', () => {
  it.each([
    ['compare', 'changed', 'The file changed since it was opened'],
    [
      'allow',
      'cannot_replace',
      'This file has 2 names, and saving would change only one of them. Use Save as.',
    ],
    ['room', 'no_space', /^Saving needs about .* are free$/],
    ['create', 'write_failed', /^\/test.jsonl cannot be written: /],
    ['write', 'write_failed', /^\/test.jsonl cannot be written: /],
    ['compareAgain', 'changed', 'The file changed since it was opened'],
    ['rename', 'locked', 'Another program has this file open'],
  ] as const)('%s: %s', async (failSaveAt, code, message) => {
    const { server, tab, other } = start({ failSaveAt });
    const [zero = '', one = ''] = await idsOf(tab);
    const view = await openView(other);
    await remove(tab, zero);
    await add(tab, { kind: 'set', container: [], id: one, path: ['n'], text: '8' });
    const before = [await read(tab), await openFile(tab), await tab.ask('change.list', { file: 1 })];
    forget(tab, other);
    await expect(save(tab)).rejects.toEqual(
      refusal(code, typeof message === 'string' ? message : expect.stringMatching(message)),
    );
    await settle();
    const failed = { ev: 'save.progress', file: 1, done: true, failed: true };
    const begun = { ev: 'save.progress', file: 1, written: 0, done: false };
    expect(other.events).toEqual([begun, failed].map((one) => expect.objectContaining(one)));
    expect(other.events[1]).not.toHaveProperty('anchors');
    // The answer comes first.
    expect(tab.events.map(({ ev }) => ev)).toEqual(['save.progress', 'error', 'save.progress']);
    const after = [await read(tab), await openFile(tab), await tab.ask('change.list', { file: 1 })];
    expect(after).toEqual([before[0], before[1], { ...before[2], re: expect.any(Number) }]);
    await other.ask('view.hint', { view: view.id, anchor: null });
    await tab.ask('change.undo', { file: 1 });
    await tab.ask('change.redo', { file: 1 });
    // The next one goes through.
    expect(server.failSaveAt).toBeNull();
    await save(tab);
    expect(textsOf(await read(tab))).toEqual(['{"n":8}', ...LINES.slice(2)]);
  });
});

it('a fault after the last step ends the save in all tabs', async () => {
  const { server, tab, other } = start();
  await insert(tab, null, '1');
  vi.spyOn(server, 'takeSaved').mockImplementationOnce(() => {
    throw new Error('a fault');
  });
  await expect(save(tab)).rejects.toEqual(refusal('internal'));
  await settle();
  for (const one of [tab, other]) {
    expect(eventsOf(one, 'save.progress')).toMatchObject([
      { file: 1, done: false },
      { file: 1, done: true, failed: true },
    ]);
  }
  await save(tab);
});

describe('a save takes its time', () => {
  async function saving(steps = 4) {
    const step = new Stepper();
    const samples = [lines(), lines(['1'], 'b.jsonl')];
    const sessions = [{ name: 'one', files: ['/test.jsonl', '/b.jsonl'], state: 'open' as const }];
    const started = start({ saving: { steps, step }, sessions }, samples);
    const [zero = ''] = await idsOf(started.tab);
    await remove(started.tab, zero);
    forget(started.tab, started.other);
    const answer = save(started.tab);
    answer.catch(() => {});
    const target = started.tab.lastId();
    await until(() => eventsOf(started.other, 'save.progress').length === 1, 'the start of the save');
    return { ...started, step, answer, target, zero };
  }

  it('and tells how far it is', async () => {
    const { tab, other, step, answer } = await saving();
    for (let told = 2; told <= 4; told++) {
      step.next();
      await until(() => eventsOf(other, 'save.progress').length === told, 'the next step');
    }
    step.next();
    const { file } = await answer;
    await settle();
    const progress = eventsOf(other, 'save.progress');
    expect(progress.map(({ written, total, done }) => [written / total, done].map(Number))).toEqual([
      ...[
        [0, 0],
        [0.25, 0],
        [0.5, 0],
        [0.75, 0],
        [1, 1],
      ].map(([share, done]) => [expect.closeTo(share as number, 1), done]),
    ]);
    expect(eventsOf(tab, 'save.progress')).toHaveLength(5);
    expect(file.pending).toBe(0);
  });

  it('nothing changes meanwhile, and the rest goes on', async () => {
    const { server, tab, other, step, answer, zero } = await saving(1);
    const SAVING = refusal('saving', 'Wait until the save is done');
    const { rev } = server.file(1);
    for (const ask of [
      () => remove(other, zero),
      () => other.ask('change.undo', { file: 1 }),
      () => other.ask('change.redo', { file: 1 }),
      () => other.ask('change.discard', { file: 1 }),
      () => other.ask('change.revert', { file: 1, seq: 1 }),
      () => save(other),
      () => other.ask('save.as', { file: 1, path: '/c.jsonl' }),
      () => other.ask('file.close', { file: 1, drop: rev }),
      () => other.ask('file.reload', { file: 1, drop: rev }),
      () => other.ask('index.rebuild', { file: 1, drop: rev }),
    ]) {
      await expect(ask()).rejects.toEqual(SAVING);
    }
    expect((await read(other))[0]?.state).toBe('deleted');
    const view = await openView(other, [], 'n > 0');
    expect(await other.ask('export', { view: view.id, format: 'jsonl' })).toMatchObject({ records: 3 });
    // Another file has nothing to do with it.
    await other.ask('change.add', {
      file: 2,
      change: { kind: 'insert', container: [], after: null, text: '2' },
    });
    step.next();
    await answer;
    await remove(tab, (await idsOf(tab))[0]);
  });

  it('can be stopped', async () => {
    const { tab, other, step, answer, target, zero } = await saving();
    step.next();
    await tab.ask('cancel', { target });
    await expect(answer).rejects.toEqual(refusal('cancelled'));
    await settle();
    expect(eventsOf(other, 'save.progress').at(-1)).toMatchObject({ done: true, failed: true });
    expect((await read(tab))[0]).toMatchObject({ id: zero, state: 'deleted' });
    await tab.ask('change.undo', { file: 1 });
    await tab.ask('change.redo', { file: 1 });
    // After its end there is nothing to stop.
    const again = save(tab);
    const id = tab.lastId();
    for (let steps = 0; steps < 4; steps++) {
      await settle();
      step.next();
    }
    await again;
    await tab.ask('cancel', { target: id });
    expect(textsOf(await read(tab))).toEqual(LINES.slice(1));
  });

  it('goes on without its tab', async () => {
    const { tab, other, step } = await saving(1);
    tab.transport.close();
    await settle();
    step.next();
    await until(() => eventsOf(other, 'save.progress').at(-1)?.done === true, 'the end of the save');
    expect(eventsOf(other, 'save.progress').at(-1)).not.toHaveProperty('failed');
    expect(eventsOf(other, 'files.updated').at(-1)?.files[0]).toMatchObject({ pending: 0 });
    expect(textsOf(await read(other))).toEqual(LINES.slice(1));
  });

  it('is a question of its own when the session is left', async () => {
    const step = new Stepper();
    const { tab, other } = start({ saving: { steps: 1, step } }, [
      fileOf(LINES),
      { ...fileOf(LINES), name: 'b.jsonl' },
    ]);
    for (const file of [1, 2]) {
      await tab.ask('change.add', {
        file,
        change: { kind: 'insert', container: [], after: null, text: '1' },
      });
    }
    const leave = (force: boolean) => other.ask('session.create', { name: 'x', files: 'none', force });
    await expect(leave(false)).rejects.toEqual(refusal('busy', expect.stringContaining('pending changes')));
    const answer = expect(save(tab)).rejects.toEqual(refusal('cancelled'));
    await settle();
    await expect(leave(true)).rejects.toEqual(
      refusal('busy', 'test.jsonl is being saved, and b.jsonl has pending changes. Switch, and lose both?'),
    );
    // The changes of the other file were asked about before.
    expect((await leave(true)).session).not.toBeNull();
    await answer;
  });

  it('a save as without a change is asked about without changes', async () => {
    const step = new Stepper();
    const { tab, other } = start({ saving: { steps: 1, step } }, [
      fileOf(LINES),
      { ...fileOf(LINES), name: 'b.jsonl' },
    ]);
    const leave = (force: boolean) => other.ask('session.create', { name: 'x', files: 'none', force });
    const saves: Promise<unknown>[] = [];
    for (const [file, question] of [
      [1, 'test.jsonl is being saved. Stop the save and switch?'],
      [2, 'test.jsonl and 1 other file are being saved. Stop the save and switch?'],
    ] as const) {
      const saved = tab.ask('save.as', { file, path: `/new-${file}.jsonl` });
      saves.push(expect(saved).rejects.toEqual(refusal('cancelled')));
      await settle();
      await expect(leave(false)).rejects.toEqual(refusal('busy', question));
    }
    expect((await leave(true)).session).not.toBeNull();
    await Promise.all(saves);
  });

  it('is stopped when the session is left', async () => {
    const { tab, other, answer } = await saving();
    const leave = (force: boolean) => other.ask('session.open', { session: null, force });
    const ASKED = refusal(
      'busy',
      'test.jsonl is being saved. Stop the save, discard the changes and switch?',
    );
    await expect(leave(false)).rejects.toEqual(ASKED);
    expect((await leave(true)).session).toBeNull();
    await expect(answer).rejects.toEqual(refusal('cancelled'));
    await settle();
    // The file is closed, so nobody hears of its save any more.
    expect(eventsOf(other, 'save.progress')).toHaveLength(1);
    // Nothing was written.
    const { file } = await tab.ask('file.open', { path: '/test.jsonl' });
    expect(textsOf(await read(tab, [], file.id))).toEqual(LINES);
  });

  it('an export goes on over it', async () => {
    const step = new Stepper();
    const { tab } = start({ filtering: { records: 1, step } });
    const [zero = '', one = ''] = await idsOf(tab);
    await add(tab, { kind: 'set', container: [], id: one, path: ['n'], text: '"é"' });
    const view = await openView(tab);
    let isDone = false;
    const query = '$.map(r => r.n)';
    const running = tab.ask('export', { view: view.id, format: 'jsonl', query }).finally(() => {
      isDone = true;
    });
    await settle();
    step.next();
    await remove(tab, zero);
    await save(tab);
    while (!isDone) {
      step.next();
      await new Promise((resolve) => setTimeout(resolve));
    }
    // The records of the moment at which it began.
    expect(await running).toMatchObject({ records: 4, failed: 0 });
  });
});

describe('a file that changes on the disk', () => {
  it.each([
    ['changed', false],
    ['gone', true],
  ] as const)('%s', async (what, canSaveAs) => {
    const { server, tab, other } = start();
    const [zero = ''] = await idsOf(tab);
    await remove(tab, zero);
    server.changeOnDisk(1, what);
    await settle();
    expect(eventsOf(other, 'file.changed')).toEqual([{ ev: 'file.changed', file: 1, what, canSaveAs }]);
    const CHANGED = refusal('changed', 'The file changed since it was opened');
    await expect(save(tab, true)).rejects.toEqual(CHANGED);
    const undo = tab.ask('change.undo', { file: 1 });
    const saveAs = () => tab.ask('save.as', { file: 1, path: '/c.jsonl' });
    if (canSaveAs) {
      // The old bytes can still be read.
      await undo;
      await tab.ask('change.redo', { file: 1 });
      expect((await saveAs()).file.name).toBe('c.jsonl');
      return;
    }
    await expect(undo).rejects.toEqual(CHANGED);
    await expect(saveAs()).rejects.toEqual(CHANGED);
    // The list stays, and a reload ends it.
    expect((await tab.ask('change.list', { file: 1 })).changes).toHaveLength(1);
    await tab.ask('file.reload', { file: 1, drop: 1 });
    await insert(tab, null, '1');
    await save(tab);
  });

  it('grown', async () => {
    const step = new Stepper();
    const { server, tab } = start({ saving: { steps: 1, step } });
    const [zero = ''] = await idsOf(tab);
    await remove(tab, zero);
    const GROWN = refusal(
      'busy',
      'test.jsonl is still being written to. What is added after the save is lost if that program keeps the file open.',
    );
    // While it is written.
    const running = save(tab);
    await until(() => eventsOf(tab, 'save.progress').length === 1, 'the start of the save');
    server.changeOnDisk(1, 'grown');
    step.next();
    await expect(running).rejects.toEqual(GROWN);
    // Before it.
    await expect(save(tab)).rejects.toEqual(GROWN);
    await insert(tab, null, '1');
    const forced = save(tab, true);
    await settle();
    step.next();
    expect((await forced).file.pending).toBe(0);
  });
});

it('save as moves the file', async () => {
  const { tab, other } = start({}, [lines(), lines(['1'], 'b.jsonl'), lines(['2'], 'c.jsonl')]);
  await tab.ask('file.close', { file: 3 });
  const [zero = ''] = await idsOf(tab);
  await remove(tab, zero);
  const view = await openView(other);
  const saveAs = (path: string, overwrite = false) => tab.ask('save.as', { file: 1, path, overwrite });
  for (const [path, reason] of [
    ['/test.jsonl', refusal('cannot_replace', 'This is the file that you are saving. Choose another name.')],
    ['/b.jsonl', refusal('write_failed', 'b.jsonl is open here. Choose another name.')],
    ['/c.jsonl', refusal('exists', 'c.jsonl exists')],
    ['/x/../data/.././c.jsonl', refusal('exists', 'c.jsonl exists')],
    ['../../../c.jsonl', refusal('exists', 'c.jsonl exists')],
    [
      '/none/c.jsonl',
      refusal('write_failed', '/none/c.jsonl cannot be written: No such file or directory (os error 2)'),
    ],
    ['none/c.jsonl', refusal('write_failed')],
    ['/data', refusal('write_failed', '/data cannot be written: it is a folder')],
    ...['', '.', '/', '/data/', '/data/.', '..'].map(
      (path) => [path, refusal('not_found', 'The path does not end with the name of a file')] as const,
    ),
    ...['x.json', 'sessions/x.json'].map(
      (name) =>
        [
          `${FOLDER.slice(0, FOLDER.lastIndexOf('/'))}/${name}`,
          refusal(
            'write_failed',
            'bigjson keeps its own files in this folder and deletes some of them. Choose another folder.',
          ),
        ] as const,
    ),
  ] as const) {
    await expect(saveAs(path), path).rejects.toEqual(reason);
  }
  expect(await openFile(tab)).toMatchObject({ path: '/test.jsonl', pending: 1 });
  forget(other);
  const { file } = await saveAs('/c.jsonl', true);
  expect(file).toMatchObject({ id: 1, path: '/c.jsonl', name: 'c.jsonl', pending: 0, records: 3 });
  await settle();
  expect(eventsOf(other, 'save.progress').at(-1)?.anchors).toMatchObject([{ view: view.id, container: [] }]);
  expect(eventsOf(other, 'files.updated').at(-1)?.files[0]).toEqual(file);
  expect(textsOf(await read(tab))).toEqual(LINES.slice(1));
  // The old file is as it was, and can be opened again.
  const { file: old } = await tab.ask('file.open', { path: '/test.jsonl' });
  expect(textsOf(await read(tab, [], old.id))).toEqual(LINES);
  // Without a change there is still a copy to be made.
  expect((await saveAs('/data/d.jsonl')).file.path).toBe('/data/d.jsonl');
});

it('an export goes to the same places', async () => {
  const { tab } = start({}, [lines(), lines(['1'], 'c.jsonl')]);
  await tab.ask('file.close', { file: 2 });
  const { id: view } = await openView(tab);
  const exportTo = async (path: string, overwrite = false) => {
    const answer = await tab.ask('export', { view, format: 'jsonl', path, overwrite });
    return 'path' in answer && answer.path;
  };
  for (const [path, overwrite, reason] of [
    ['', true, refusal('not_found', 'The path does not end with the name of a file')],
    ['/data/', true, refusal('not_found', 'The path does not end with the name of a file')],
    ['/none/x.jsonl', true, refusal('not_found', '/none is not a folder')],
    ['none/x.jsonl', true, refusal('not_found', 'none is not a folder')],
    ['../../../test.jsonl', true, refusal('write_failed', 'test.jsonl is open here. Choose another name.')],
    ['/data', false, refusal('exists', 'data exists')],
    ['/data', true, refusal('write_failed', '/data cannot be written: it is a folder')],
    ['/c.jsonl', false, refusal('exists', 'c.jsonl exists')],
  ] as const) {
    await expect(exportTo(path, overwrite), path).rejects.toEqual(reason);
  }
  expect(await exportTo('/c.jsonl', true)).toBe('/c.jsonl');
  expect(await exportTo('./new.jsonl')).toBe('/var/log/shop/new.jsonl');
  await expect(exportTo('/var/log/shop/new.jsonl')).rejects.toEqual(refusal('exists'));
  // It is there for Save as, too.
  await expect(tab.ask('save.as', { file: 1, path: 'new.jsonl', overwrite: false })).rejects.toEqual(
    refusal('exists', 'new.jsonl exists'),
  );
});

it('a name alone is a file in the folder of the program', async () => {
  const { tab } = start();
  const { file } = await tab.ask('save.as', { file: 1, path: './c.jsonl', overwrite: false });
  expect(file).toMatchObject({ path: '/var/log/shop/c.jsonl', name: 'c.jsonl' });
});

it('a place of a session that is no longer there does not stop a save', async () => {
  const file = '/test.json';
  const sessions = [{ name: 'one', files: [file], state: 'open' as const }];
  const { tab } = start({ sessions }, [DOCUMENT]);
  const [made = ''] = await idsOf(tab);
  const places = [['9999'], ['9999', 1, 'items'], [made, 'no']].map((container) => ({
    ...{ file, container, fraction: 0 },
  }));
  await tab.ask('session.save', { view: { active: file, places } });
  await remove(tab, made);
  expect((await save(tab)).file).toMatchObject({ pending: 0 });
  expect((await tab.ask('hello', {})).session?.view?.places).toEqual([]);
});

it.each([
  // A file without a line end at its end stays that way.
  ['lines', lines([]), [], '5'],
  [
    'a list in a document',
    { ...DOCUMENT, content: [{ key: 'rows', value: EMPTY }] },
    ['rows'],
    '{\n  "rows": [5]\n}\n',
  ],
] as const)('a list without records takes one, and is saved: %s', async (_, sample, path, bytes) => {
  const { tab } = start({}, [sample as SampleFile]);
  const container = path.length ? [(await idsOf(tab))[0] as string] : [];
  expect(await read(tab, container)).toEqual([]);
  await insert(tab, null, '5', container);
  expect(textsOf(await read(tab, container))).toEqual(['5']);
  expect((await save(tab)).file.size).toBe(bytes.length);
  expect(await bytesOf(tab)).toBe(bytes);
});

it('an empty file with new records has a start and an end', async () => {
  const { tab } = start({}, [lines([])]);
  const ids = [await insert(tab, null, '1'), await insert(tab, null, '2')].map(({ id }) => id);
  const { id: view } = await openView(tab);
  for (const [fraction, dir, expected] of [
    [0, 1, [ids[1], ids[0]]],
    [0, -1, [ids[1]]],
    [1, -1, [ids[1], ids[0]]],
    [0.5, 1, [ids[0]]],
  ] as const) {
    const window = { view, from: { fraction }, dir, count: 9, inclusive: true };
    const { records } = await tab.ask('view.window', window);
    expect(records.map(({ id }) => id)).toEqual(expected);
  }
});

it('a list that was saved often looks no more often into what it was at first', async () => {
  const { server, tab } = start();
  const looks = vi.spyOn(server.file(1).root, 'record');
  const counts: number[] = [];
  for (let round = 0; round < 6; round++) {
    await insert(tab, null, String(round));
    await save(tab);
    looks.mockClear();
    await read(tab);
    await read(tab);
    counts.push(looks.mock.calls.length);
  }
  expect(Math.max(...counts)).toBeLessThanOrEqual(4 * LINES.length);
});

it('a session follows a save', async () => {
  // What was at the new path is missing.
  const sessions = [{ name: 'one', files: ['/test.json', '/new.json'], state: 'open' as const }];
  const { tab } = start({ sessions, indexableFrom: 0 }, [DOCUMENT]);
  const [made = '', rows = '', meta = ''] = await idsOf(tab);
  const stage = (container: ContainerPath, text: string) =>
    tab.ask('stages.change', { file: 1, container, change: { kind: 'add', text } });
  await stage([rows], 'n > 1');
  await stage([meta, 'tags'], '$line > 0');
  await tab.ask('index.create', { file: 1, container: [rows], fields: ['n'] });
  const file = '/test.json';
  await tab.ask('session.save', {
    view: {
      active: file,
      places: [
        { file, container: [rows], fraction: 0.5, anchor: { id: '9', line: 0, px: 0 }, filter: 'n > 0' },
        { file, container: [meta, 'tags'], fraction: 0 },
      ],
    },
  });
  await add(tab, { kind: 'rename', container: [], id: made, path: [], to: 'longer' });
  await remove(tab, meta);
  await tab.ask('save.as', { file: 1, path: '/new.json' });
  await settle();
  const [, now = ''] = await idsOf(tab);
  expect(now).not.toBe(rows);
  const container = [now];
  expect((await tab.ask('stages.get', { file: 1, container })).stages).toMatchObject([{ text: 'n > 1' }]);
  const indexes = await tab.ask('index.list', { file: 1, container });
  expect(indexes.fields).toMatchObject([{ path: 'n', state: 'ready' }]);
  const { session } = await tab.ask('hello', {});
  expect(session?.view.active).toBe('/new.json');
  expect(session?.missing).toEqual([]);
  const [place, ...others] = session?.view.places ?? [];
  expect(place).toMatchObject({ file: '/new.json', container, fraction: 0.5, filter: 'n > 0' });
  expect(place).not.toHaveProperty('anchor');
  expect(others.filter((one) => one.container.length > 1)).toEqual([]);
  // It is the file of the session from now on.
  await tab.ask('session.open', { session: null });
  await tab.ask('session.open', { session: session?.id ?? '' });
  expect((await openFile(tab))?.path).toBe('/new.json');
});
