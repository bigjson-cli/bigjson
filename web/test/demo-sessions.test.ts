// Sessions, indexes on fields and storage of the demo server.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile, type SampleList } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import type {
  ContainerIndexes,
  OpenSession,
  SessionId,
  SessionView,
  StageFilter,
} from '../src/protocol/index.ts';
import * as fileTexts from '../src/texts/files.ts';
import * as filters from '../src/texts/filters.ts';
import * as indexes from '../src/texts/indexes.ts';
import * as sessionTexts from '../src/texts/sessions.ts';
import * as terminal from '../src/texts/terminal.ts';
import { until } from './backend.ts';
import { connect, settle, type TestTab } from './connect.ts';

const [events, orders, users] = SAMPLE_FILES as [SampleFile, SampleFile, SampleFile];
const pathOf = ({ dir, name }: SampleFile) => dir + name;
const [EVENTS, ORDERS, USERS] = [pathOf(events), pathOf(orders), pathOf(users)];

const tabs: TestTab[] = [];
// A count over a million records would go on under the tests that follow.
afterEach(() => {
  for (const { transport } of tabs.splice(0)) transport.close();
  vi.useRealTimers();
});

/** Two tabs of one server. */
function start(options: DemoOptions = {}) {
  const server = new DemoServer(options);
  const started = { server, tab: connect(server), other: connect(server) };
  tabs.push(started.tab, started.other);
  return started;
}

const idOf = async (tab: TestTab, name: string): Promise<SessionId> => {
  const { sessions } = await tab.ask('session.list', {});
  const found = sessions.find((session) => session.name === name);
  if (!found) throw new Error(`There is no session ${name}.`);
  return found.id;
};
const open = async (tab: TestTab, name: string, force = false): Promise<OpenSession | null> => {
  const session = await idOf(tab, name);
  return (await tab.ask('session.open', { session, ...(force && { force }) })).session;
};
const files = async (tab: TestTab) => (await tab.ask('hello', {})).files;
const paths = async (tab: TestTab) => (await files(tab)).map(({ path }) => path);
const fileId = async (tab: TestTab, path = EVENTS) =>
  (await files(tab)).find((file) => file.path === path)?.id ?? -1;
const names = (tab: TestTab) => tab.events.map(({ ev }) => ev);
const refusal = (code: string, message: unknown = expect.any(String)) =>
  expect.objectContaining({ code, message });
const history = async (tab: TestTab) => (await tab.ask('prefs.get', {})).history.map(({ text }) => text);
const use = (tab: TestTab, value: string) => tab.ask('prefs.set', { key: 'historyUse', value });
const updates = (tab: TestTab): ContainerIndexes[] =>
  tab.events.filter((event) => event.ev === 'index.updated');

it('the three sessions of the UI reference', async () => {
  const { tab } = start();
  const { sessions, folder } = await tab.ask('session.list', {});
  expect(folder).toMatch(/\/sessions$/);
  expect(sessions.map(({ name, state, files, first }) => [name, state, files, first])).toEqual([
    ['api errors', 'free', 2, [events.name, users.name]],
    ['march import', 'free', 1, [orders.name]],
    ['old audit', 'elsewhere', 1, ['audit.json']],
  ]);
  for (const { id, bytes } of sessions) {
    expect(id).toMatch(/^[a-z0-9-]{1,32}-[0-9a-f]{8}$/);
    expect(bytes).toBeGreaterThan(0);
  }
  expect(sessions.map(({ usedAt }) => usedAt)).toEqual(
    sessions.map(({ usedAt }) => usedAt).toSorted((a, b) => b - a),
  );
  expect(await tab.ask('hello', {})).not.toHaveProperty('session');
});

it('switching closes and opens the samples', async () => {
  const { tab, other } = start();
  const session = await idOf(tab, 'march import');
  const { view } = await tab.ask('view.open', { file: 1, container: [], spec: null });
  const order: string[] = [];
  tab.transport.onMessage((message) => order.push('ev' in message ? message.ev : 'answer'));
  const answer = await tab.ask('session.open', { session });
  expect(answer.session).toMatchObject({ id: session, name: 'march import', missing: [] });
  await settle();
  expect(order).toEqual(['answer', 'files.updated', 'session.updated']);
  for (const { events } of [tab, other]) {
    expect(events).toEqual([
      { ev: 'files.updated', files: [expect.objectContaining({ path: ORDERS })] },
      { ev: 'session.updated', session: answer.session },
    ]);
  }
  expect((await tab.ask('hello', {})).session).toEqual(answer.session);
  await expect(tab.ask('view.close', { view: view.id })).rejects.toEqual(refusal('not_open'));
  expect((await tab.ask('session.list', {})).sessions[0]).toMatchObject({ id: session, state: 'open' });
});

it('the same session again does nothing', async () => {
  const { tab, other } = start();
  const first = await open(tab, 'api errors');
  await settle();
  tab.events.length = 0;
  other.events.length = 0;
  expect(await open(tab, 'api errors')).toEqual(first);
  await settle();
  expect([...tab.events, ...other.events]).toEqual([]);
});

it('leaving closes everything', async () => {
  const { tab } = start();
  await open(tab, 'api errors');
  await use(tab, 'a == 1');
  expect(await tab.ask('session.open', { session: null })).toMatchObject({ session: null });
  await settle();
  expect(names(tab).slice(-2)).toEqual(['files.updated', 'session.updated']);
  const hello = await tab.ask('hello', {});
  expect(hello.files).toEqual([]);
  expect(hello).not.toHaveProperty('session');
  expect(await history(tab)).toEqual([]);
});

it('what cannot be opened says why', async () => {
  const { tab, other } = start({
    sessions: [
      { name: 'old audit', files: ['/audit.json'], state: 'elsewhere' },
      { name: 'broken one', files: [], state: 'damaged' },
    ],
  });
  const before = await paths(tab);
  await expect(open(tab, 'old audit')).rejects.toEqual(
    refusal('session_busy', sessionTexts.openElsewhere('old audit')),
  );
  const { sessions } = await tab.ask('session.list', {});
  const damaged = sessions.find(({ state }) => state === 'damaged');
  expect(damaged?.name).toBe(damaged?.id); // its own name cannot be read
  await expect(tab.ask('session.open', { session: damaged?.id ?? '' })).rejects.toEqual(
    refusal('session_damaged'),
  );
  // The new name is looked at before the state.
  for (const { id: session } of sessions) {
    for (const op of ['session.rename', 'session.duplicate'] as const) {
      await expect(tab.ask(op, { session, name: 'a/b' })).rejects.toEqual(refusal('bad_name'));
    }
  }
  await expect(tab.ask('session.open', { session: '../..' })).rejects.toEqual(
    refusal('not_found', sessionTexts.noSuchSession),
  );
  expect(await paths(tab)).toEqual(before);
  expect(other.events).toEqual([]);
});

it('the history is that of the session', async () => {
  const { tab } = start();
  await use(tab, 'mine == 1');
  await open(tab, 'api errors');
  expect(await history(tab)).toEqual([]);
  await use(tab, 'level == "error"');
  await open(tab, 'march import');
  expect(await history(tab)).toEqual([]);
  await open(tab, 'api errors');
  expect(await history(tab)).toEqual(['level == "error"']);
  await tab.ask('session.open', { session: null });
  expect(await history(tab)).toEqual(['mine == 1']);
});

it('the queries are those of the session', async () => {
  const { tab } = start();
  const queries = async () => (await tab.ask('prefs.get', {})).queries.map(({ text }) => text);
  const useQuery = (value: string) => tab.ask('prefs.set', { key: 'queryUse', value });
  const starQuery = (text: string) =>
    tab.ask('prefs.set', { key: 'queryStar', value: { text, starred: true } });
  await useQuery('$.map(r => r.starred)');
  await starQuery('$.map(r => r.starred)');
  await useQuery('$.map(r => r.mine)');
  await use(tab, 'mine == 1');

  // One from open files, and an empty one, begin with those that have a star.
  for (const [name, kind] of [
    ['one', 'current'],
    ['two', 'none'],
  ] as const) {
    await tab.ask('session.create', { name, files: kind });
    expect(await queries()).toEqual(['$.map(r => r.starred)']);
    await useQuery(`$.map(r => r.${name})`);
    expect(await history(tab)).toEqual([]);
  }
  expect(await queries()).toEqual(['$.map(r => r.two)', '$.map(r => r.starred)']);
  await open(tab, 'one');
  expect(await queries()).toEqual(['$.map(r => r.one)', '$.map(r => r.starred)']);

  await tab.ask('session.duplicate', { session: await idOf(tab, 'one'), name: 'copy' });
  await tab.ask('prefs.set', { key: 'queryClear', value: {} });
  expect(await queries()).toEqual(['$.map(r => r.starred)']);
  await open(tab, 'copy');
  expect(await queries()).toEqual(['$.map(r => r.one)', '$.map(r => r.starred)']);
  // Those of the user are as they were.
  await tab.ask('session.open', { session: null });
  expect(await queries()).toEqual(['$.map(r => r.mine)', '$.map(r => r.starred)']);
});

it('a place keeps its query', async () => {
  const { tab } = start();
  await open(tab, 'api errors');
  const place = { file: EVENTS, container: [], query: '$.map(r => r.level)', fraction: 0.5 };
  await tab.ask('session.save', { view: { active: EVENTS, places: [place] } });
  await open(tab, 'march import');
  expect((await open(tab, 'api errors'))?.view.places).toEqual([place]);
});

it('an export makes it busy', async () => {
  const { tab } = start({ exporting: true });
  const before = await paths(tab);
  await expect(open(tab, 'march import')).rejects.toEqual(refusal('busy'));
  await expect(tab.ask('session.create', { name: 'new', files: 'none' })).rejects.toEqual(refusal('busy'));
  expect(await paths(tab)).toEqual(before);
  expect(tab.events.filter(({ ev }) => ev !== 'error')).toEqual([]);
  expect(await open(tab, 'march import', true)).toMatchObject({ name: 'march import' });
  // The export has ended.
  expect(await open(tab, 'api errors')).toMatchObject({ name: 'api errors' });
});

it('a session from open files closes nothing', async () => {
  const { tab, other } = start();
  await use(tab, 'plain == 1');
  await use(tab, 'starred == 1');
  await tab.ask('prefs.set', { key: 'historyStar', value: { text: 'starred == 1', starred: true } });
  const before = await files(tab);
  const { view } = await tab.ask('view.open', { file: 1, container: [], spec: null });
  const { session } = await tab.ask('session.create', { name: '  mine ', files: 'current' });
  expect(session).toMatchObject({ name: 'mine', missing: [], view: { active: null, places: [] } });
  expect(await files(tab)).toEqual(before);
  await tab.ask('view.close', { view: view.id }); // it was still open
  expect(await history(tab)).toEqual(['starred == 1']);
  await settle();
  expect(other.events.at(-1)).toEqual({ ev: 'session.updated', session });

  await tab.ask('session.create', { name: 'empty', files: 'none' });
  expect(await files(tab)).toEqual([]);
  await open(tab, 'mine');
  expect(await paths(tab)).toEqual(before.map(({ path }) => path));
});

it('names are checked', async () => {
  const { tab } = start();
  const session = await idOf(tab, 'api errors');
  const wrong = sessionTexts.nameLength(64);
  const attempts = [
    (name: string) => tab.ask('session.create', { name, files: 'current' }),
    (name: string) => tab.ask('session.rename', { session, name }),
    (name: string) => tab.ask('session.duplicate', { session, name }),
  ];
  for (const attempt of attempts) {
    for (const name of ['a/b', 'a\\b', '  ', 'x'.repeat(65), 'a\u0007b']) {
      await expect(attempt(name)).rejects.toEqual(refusal('bad_name', wrong));
    }
    await expect(attempt('March IMPORT')).rejects.toEqual(
      refusal('exists', sessionTexts.nameTaken('March IMPORT')),
    );
  }
  // Its own name in other letters is free.
  await tab.ask('session.rename', { session, name: 'API errors' });
  await tab.ask('session.create', { name: '😀'.repeat(64), files: 'none' });
});

it('a session is renamed, duplicated and deleted', async () => {
  const { tab, other } = start();
  await open(tab, 'api errors');
  await settle();
  const session = await idOf(tab, 'api errors');
  other.events.length = 0;
  await tab.ask('session.rename', { session, name: 'errors' });
  await settle();
  expect(other.events).toEqual([
    { ev: 'session.updated', session: expect.objectContaining({ id: session, name: 'errors' }) },
  ]);
  await tab.ask('session.rename', { session: await idOf(tab, 'march import'), name: 'april' });
  const { id } = await tab.ask('session.duplicate', { session, name: 'errors copy' });
  await settle();
  expect(other.events).toHaveLength(1); // nothing about sessions that are not open
  expect(id).not.toBe(session);
  await expect(tab.ask('session.delete', { session })).rejects.toEqual(
    refusal('busy', sessionTexts.isOpen('errors')),
  );
  await expect(tab.ask('session.delete', { session: await idOf(tab, 'old audit') })).rejects.toEqual(
    refusal('session_busy'),
  );
  await tab.ask('session.delete', { session: await idOf(tab, 'april') });
  const { sessions } = await tab.ask('session.list', {});
  expect(sessions.map(({ name }) => name).toSorted()).toEqual(['errors', 'errors copy', 'old audit']);
  await open(tab, 'errors copy');
  expect(await paths(tab)).toEqual([EVENTS, USERS]);
});

it('what a tab shows is kept', async () => {
  const { tab } = start();
  const place = { file: EVENTS, container: [], filter: 'level == "error"', fraction: 0.5 };
  const view: SessionView = { active: EVENTS, places: [place, { file: ORDERS, container: [], fraction: 0 }] };
  await expect(tab.ask('session.save', { view })).rejects.toEqual(
    refusal('no_session', sessionTexts.noneOpen),
  );
  await open(tab, 'api errors');
  await tab.ask('session.save', { view });
  await open(tab, 'march import');
  expect(await open(tab, 'api errors')).toMatchObject({ view: { active: EVENTS, places: [place] } });
});

it('files that are not there can be mended', async () => {
  const gone = '/gone/users.jsonl';
  const place = { file: gone, container: [], filter: 'plan == "free"', fraction: 0.25 };
  const { tab } = start({
    sessions: [
      {
        name: 'mixed',
        files: [EVENTS, gone, '/nowhere.json', ORDERS],
        held: [ORDERS],
        view: { active: gone, places: [place] },
      },
    ],
  });
  expect((await open(tab, 'mixed'))?.missing).toEqual([
    { path: gone, name: 'users.jsonl', why: 'not_found', message: fileTexts.notFound(gone) },
    { path: '/nowhere.json', name: 'nowhere.json', why: 'not_found', message: expect.any(String) },
    {
      ...{ path: ORDERS, name: 'orders.json', why: 'held' },
      message: fileTexts.madeByAnother,
    },
  ]);
  // What is on the screen does not make the place of a file go that is not there.
  await tab.ask('session.save', { view: { active: EVENTS, places: [] } });
  await settle();
  tab.events.length = 0;

  await tab.ask('session.mend', { files: ['/nowhere.json', ORDERS], how: 'open' });
  await settle();
  expect(names(tab)).toEqual(['files.updated', 'session.updated']);
  expect(await paths(tab)).toEqual([EVENTS, ORDERS]);
  const missing = async () => (await tab.ask('hello', {})).session?.missing.map(({ path }) => path);
  expect(await missing()).toEqual([gone, '/nowhere.json']);

  await tab.ask('session.mend', { files: [gone], how: 'move', path: USERS });
  expect(await paths(tab)).toEqual([EVENTS, ORDERS, USERS]);
  expect((await tab.ask('hello', {})).session?.view.places).toEqual([{ ...place, file: USERS }]);
  await tab.ask('session.mend', { files: ['/nowhere.json'], how: 'remove' });
  expect(await missing()).toEqual([]);
  await expect(tab.ask('session.mend', { files: ['/nowhere.json'], how: 'open' })).rejects.toEqual(
    refusal('not_found', sessionTexts.notMissing),
  );
});

it('a file belongs to the open session', async () => {
  const { tab } = start();
  await open(tab, 'api errors');
  await tab.ask('file.open', { path: ORDERS });
  await tab.ask('file.close', { file: await fileId(tab, USERS) });
  await open(tab, 'march import');
  await open(tab, 'api errors');
  expect(await paths(tab)).toEqual([EVENTS, ORDERS]);
});

/** `api errors` is open, and a view on `events`. */
async function indexed(options: DemoOptions = {}) {
  const started = start(options);
  await open(started.tab, 'api errors');
  const file = await fileId(started.tab);
  await started.tab.ask('view.open', { file, container: [], spec: null });
  await settle();
  started.tab.events.length = 0;
  return { ...started, file, of: { file, container: [] } };
}

it('an index is built in steps', async () => {
  const step = new Stepper();
  const { tab, other, of } = await indexed({ indexing: { steps: 4, step } });
  for (let n = 0; n < 4; n++) {
    step.next(); // the index of the records comes first
    await settle();
  }
  await tab.ask('index.create', { ...of, fields: ['level'] });
  await settle();
  expect(updates(tab).at(-1)?.fields).toEqual([
    { path: 'level', state: 'building', share: 0, bytes: 0, builtAt: null },
  ]);
  const next = async () => {
    step.next();
    await settle();
    return updates(tab)
      .at(-1)
      ?.fields.map(({ state, share }) => [state, share]);
  };
  expect(await next()).toEqual([['building', 0.25]]);
  const { bytes } = updates(tab).at(-1)?.fields[0] ?? { bytes: 0 };
  expect(bytes).toBeGreaterThan(0);
  expect(await next()).toEqual([['building', 0.5]]);

  await tab.ask('index.stop', of);
  await settle();
  expect(updates(tab).at(-1)?.fields[0]).toMatchObject({ state: 'stopped', share: 0.5 });
  const told = updates(tab).length;
  await next();
  expect(updates(tab)).toHaveLength(told);

  await tab.ask('index.create', { ...of, fields: ['level'] }); // it goes on
  expect(await next()).toEqual([['building', 0.75]]);
  expect(await next()).toEqual([['ready', 1]]);
  expect(updates(tab).at(-1)?.fields[0]?.builtAt).toBeGreaterThan(0);
  expect(await tab.ask('index.list', of)).toMatchObject({ fields: updates(tab).at(-1)?.fields });
  expect(updates(other)).toEqual([]); // it has no view on the container
});

it('an index changes no record', async () => {
  // The same records as in the sample, but fewer.
  const some = { ...events, content: { ...(events.content as SampleList), count: 5_000 } };
  const { tab, of } = await indexed({ samples: [some, users], indexableFrom: 1_000_000 });
  const text = 'level == "error" and latency_ms > 1000';
  const look = async (within: StageFilter[] = []) => {
    const { view } = await tab.ask('view.open', { ...of, spec: { mode: 'filter', text, within } });
    const counted = () =>
      tab.events.find((event) => event.ev === 'view.count' && event.view === view.id && event.done);
    await until(() => counted() !== undefined, 'the count');
    const window = { view: view.id, from: { fraction: 0.4 }, dir: 1, count: 50, inclusive: true } as const;
    const { records } = await tab.ask('view.window', window);
    const { unindexed } = view;
    const { view: _, elapsed: __, fromIndex, ...count } = counted() as never as Record<string, unknown>;
    return { records, count, fromIndex, unindexed };
  };
  const before = await look();
  expect(before.fromIndex).toBeUndefined();
  await tab.ask('index.create', { ...of, fields: ['level'] });
  expect((await look()).fromIndex).toBeUndefined(); // the other field is not indexed
  await tab.ask('index.create', { ...of, fields: ['latency_ms'] });
  const after = await look();
  expect(after.fromIndex).toBe(1);
  // A search is no filter whose fields an index could have, and it reads every record.
  const searched = await look([{ text: 'level_2 == 1', search: true }]);
  expect([searched.fromIndex, searched.unindexed]).toEqual([undefined, undefined]);
  expect((await look([{ text: '  ', search: true }])).fromIndex).toBe(1);
  expect(after.records.length).toBeGreaterThan(20);
  expect([after.records, after.count]).toEqual([before.records, before.count]);
});

it('what cannot be indexed says why', async () => {
  const { tab } = start();
  const list = (file: number, container: string[] = []) => tab.ask('index.list', { file, container });
  const create = (file: number, fields: string[], container: string[] = []) =>
    tab.ask('index.create', { file, container, fields });
  expect(await list(1)).toMatchObject({
    refused: 'session',
    fields: [],
    records: { state: 'ready', share: 1, bytes: 0, builtAt: null },
  });
  await expect(create(1, ['level'])).rejects.toEqual(refusal('no_session', sessionTexts.noneOpen));
  await expect(tab.ask('index.rebuild', { file: 1 })).rejects.toEqual(
    refusal('no_session', sessionTexts.noneOpen),
  );

  await open(tab, 'api errors');
  const [file, small] = [await fileId(tab), await fileId(tab, USERS)];
  expect(await list(file)).not.toHaveProperty('refused');
  expect((await list(file)).records.bytes).toBeGreaterThan(0);
  expect(await list(small)).toMatchObject({ refused: 'small' });
  await expect(create(small, ['id'])).rejects.toEqual(refusal('index_refused', indexes.fileIsSmall));
  expect(await list(file, ['0'])).toMatchObject({ refused: 'inside' });
  await expect(create(file, ['id'], ['0'])).rejects.toEqual(refusal('index_refused', indexes.listInRecord));
  for (const text of ['level ==', '[0]', '.', '"a"', '']) {
    await expect(create(file, [text]), text).rejects.toEqual(
      refusal('index_refused', filters.expectedFieldPath),
    );
  }
  const many = Array.from({ length: 16 }, (_, n) => `f${n}`);
  await create(file, many);
  await expect(create(file, ['one_more'])).rejects.toEqual(refusal('index_refused', indexes.tooMany(16)));
  await create(file, ['f0']); // it is there already
  expect((await list(file)).fields.map(({ path }) => path)).toEqual(many);
});

it('a field in a list indexes the list', async () => {
  const { tab, of } = await indexed();
  await tab.ask('index.create', { ...of, fields: ['items[].price', 'user.id', '."user-agent"', 'items'] });
  const { fields } = await tab.ask('index.list', of);
  expect(fields.map(({ path }) => path)).toEqual(['items', 'user.id', '."user-agent"']);
});

it('a view names what could be indexed', async () => {
  const { tab, of } = await indexed();
  const unindexed = async (text: string, at = of) =>
    (await tab.ask('view.open', { ...at, spec: { mode: 'filter', text } })).view.unindexed;
  expect(await unindexed('level == "error" and not exists(user.id)')).toEqual(['level', 'user.id']);
  expect(await unindexed('a == 1 or b == 1 or c == 1 or d == 1 or e == 1')).toEqual(['a', 'b', 'c', 'd']);
  expect(await unindexed('any(tags, . == inner) and tags[0] == "x"')).toEqual(['tags']);
  expect(await unindexed('"lock" or $line > 5')).toBeUndefined();
  await tab.ask('index.create', { ...of, fields: ['level', 'user'] });
  expect(await unindexed('level == "error" and exists(user.id) and exists(ts)')).toEqual(['ts']);
  expect(await unindexed('a == 1', { file: await fileId(tab, USERS), container: [] })).toBeUndefined();
  expect((await tab.ask('view.open', { ...of, spec: null })).view).not.toHaveProperty('unindexed');
});

it('rebuilding reads the file again', async () => {
  const step = new Stepper();
  const { tab, file, of } = await indexed({ indexing: { steps: 1, step } });
  const next = async () => {
    step.next();
    await settle();
  };
  await next();
  await tab.ask('index.create', { ...of, fields: ['level'] });
  await next();
  const state = async () => (await tab.ask('index.list', of)).fields.map(({ state }) => state);
  expect(await state()).toEqual(['ready']);
  const { view } = await tab.ask('view.open', { ...of, spec: null });
  tab.events.length = 0;
  await tab.ask('index.rebuild', { file });
  await settle();
  expect(tab.events[0]).toMatchObject({ ev: 'files.updated' });
  await expect(tab.ask('view.close', { view: view.id })).rejects.toEqual(refusal('not_open'));
  expect((await files(tab))[0]).toMatchObject({ id: file, records: null });
  expect(await state()).toEqual(['building']);
  await next();
  await next();
  expect(await state()).toEqual(['ready']);
});

it('a build goes on when its session is open again', async () => {
  const step = new Stepper();
  const { tab, of } = await indexed({ indexing: { steps: 2, step } });
  const next = async () => {
    step.next();
    await settle();
  };
  await next();
  await next();
  await tab.ask('index.create', { ...of, fields: ['level'] });
  await next();
  await open(tab, 'march import');
  await next();
  await next();
  await open(tab, 'api errors');
  const again = { file: await fileId(tab), container: [] };
  const field = async () => (await tab.ask('index.list', again)).fields[0];
  expect(await field()).toMatchObject({ state: 'building', share: 0.5 });
  for (let n = 0; n < 3; n++) await next();
  expect(await field()).toMatchObject({ state: 'ready', share: 1 });
});

it('a file tells what its indexes take', async () => {
  const { tab, of } = await indexed();
  const told = () => tab.events.filter((event) => event.ev === 'files.updated');
  expect((await files(tab))[0]).not.toHaveProperty('indexes');
  await tab.ask('index.create', { ...of, fields: ['level'] });
  await settle();
  expect(told()).toHaveLength(1);
  const bytes = updates(tab).at(-1)?.fields[0]?.bytes;
  expect(told()[0]?.files[0]).toMatchObject({ indexes: bytes });
  await tab.ask('index.delete', { ...of, fields: ['level', 'nothing'] });
  await settle();
  expect(told()).toHaveLength(2);
  expect(told()[1]?.files[0]).not.toHaveProperty('indexes');
  expect(updates(tab).at(-1)?.fields).toEqual([]);
});

it('storage follows from the sessions', async () => {
  const { tab, of } = await indexed();
  await tab.ask('index.create', { ...of, fields: ['level', 'ts'] });
  const before = await tab.ask('storage.get', {});
  const { fields } = await tab.ask('index.list', of);
  const bytes = fields.reduce((sum, field) => sum + field.bytes, 0);
  expect(before.fieldIndexesMax).toBe(50_000_000_000);
  expect(before.sessions.map(({ name }) => name)).toEqual(['api errors', 'march import', 'old audit']);
  expect(before.sessions[0]).toMatchObject({ state: 'open', fieldIndexes: bytes, copies: 0 });
  expect(before.sessions[2]?.copies).toBeGreaterThan(0);
  expect(before.fieldIndexes).toBe(before.sessions.reduce((sum, { fieldIndexes }) => sum + fieldIndexes, 0));
  const { sessions } = await tab.ask('session.list', {});
  for (const { id, recordIndexes, fieldIndexes, copies } of before.sessions) {
    const listed = sessions.find((session) => session.id === id)?.bytes ?? 0;
    expect(listed).toBeGreaterThanOrEqual(recordIndexes + fieldIndexes + copies);
  }
  for (const what of ['cache', 'copies', 'unused'] as const) {
    expect(before[what], what).toBeGreaterThan(0);
    expect(await tab.ask('storage.clear', { what })).toMatchObject({ freed: before[what] });
    expect((await tab.ask('storage.get', {}))[what]).toBe(0);
    expect(await tab.ask('storage.clear', { what })).toMatchObject({ freed: 0 });
  }
  // What the open session uses is still there.
  expect((await tab.ask('storage.get', {})).sessions[0]).toEqual(before.sessions[0]);
});

it('the server can start with a session', async () => {
  const { tab } = start({ sessions: [{ name: 'mine', files: [USERS], state: 'open' }] });
  const hello = await tab.ask('hello', {});
  expect(hello.session).toMatchObject({ name: 'mine', view: { active: null, places: [] } });
  expect(hello.files.map(({ path }) => path)).toEqual([USERS]);
});

it('indexes that were not used for 30 days can be cleared', async () => {
  const DAY = 24 * 60 * 60 * 1_000;
  const { tab } = start({
    sessions: [
      { name: 'new', files: [EVENTS], age: 29 * DAY },
      { name: 'old', files: [EVENTS], age: 31 * DAY },
    ],
  });
  const { sessions, unused } = await tab.ask('storage.get', {});
  expect(unused).toBe(sessions[1]?.recordIndexes);
  expect(await tab.ask('storage.clear', { what: 'unused' })).toMatchObject({ freed: unused });
  const after = await tab.ask('storage.get', {});
  expect(after.sessions).toEqual([sessions[0], { ...sessions[1], recordIndexes: 0 }]);
  await open(tab, 'old');
  expect((await tab.ask('storage.get', {})).sessions[0]).toMatchObject({ recordIndexes: unused });
});

/** Fields of the first file, as `index.list` gives them. */
const fieldsAt = async (tab: TestTab, path = EVENTS) =>
  (await tab.ask('index.list', { file: await fileId(tab, path), container: [] })).fields;
const star = (tab: TestTab, text: string) =>
  tab.ask('prefs.set', { key: 'historyStar', value: { text, starred: true } });

it('a session from an open session takes over what it has', async () => {
  const step = new Stepper();
  const gone = '/gone.jsonl';
  const place = { file: EVENTS, container: [], filter: 'level == "error"', fraction: 0.5 };
  const { tab } = start({
    indexing: { steps: 1, step },
    sessions: [{ name: 'one', files: [EVENTS, gone], state: 'open' }],
  });
  await tab.ask('session.save', { view: { active: EVENTS, places: [place] } });
  await tab.ask('index.create', { file: await fileId(tab), container: [], fields: ['level'] });
  for (let n = 0; n < 2; n++) {
    step.next();
    await settle();
  }
  expect(await fieldsAt(tab)).toMatchObject([{ path: 'level', state: 'ready' }]);
  await use(tab, 'plain == 1');
  await use(tab, 'starred == 1');
  await star(tab, 'starred == 1');

  const { session } = await tab.ask('session.create', { name: 'two', files: 'current' });
  expect(session?.view).toEqual({ active: EVENTS, places: [place] });
  expect(session?.missing.map(({ path }) => path)).toEqual([gone]);
  expect(await history(tab)).toEqual(['starred == 1']);
  // The name of the field, but not the index.
  expect(await fieldsAt(tab)).toMatchObject([{ path: 'level', state: 'building', share: 0 }]);
  step.next();
  await settle();
  expect(await fieldsAt(tab)).toMatchObject([{ state: 'ready' }]);
  // The old one keeps its own.
  await tab.ask('index.delete', { file: await fileId(tab), container: [], fields: ['level'] });
  await open(tab, 'one');
  expect(await fieldsAt(tab)).toMatchObject([{ path: 'level', state: 'ready' }]);
});

it('a duplicate is a copy of its own', async () => {
  const { tab } = start();
  await open(tab, 'api errors');
  await tab.ask('index.create', { file: await fileId(tab), container: [], fields: ['level'] });
  await settle();
  await use(tab, 'plain == 1');
  await tab.ask('session.duplicate', { session: await idOf(tab, 'api errors'), name: 'copy' });
  const { sessions } = await tab.ask('storage.get', {});
  expect(sessions.find(({ name }) => name === 'copy')).toMatchObject({ recordIndexes: 0, fieldIndexes: 0 });

  // What happens to the first one does not reach the second.
  await tab.ask('index.delete', { file: await fileId(tab), container: [], fields: ['level'] });
  await tab.ask('file.close', { file: await fileId(tab, USERS) });
  await use(tab, 'later == 1');
  await open(tab, 'copy');
  await settle();
  expect(await paths(tab)).toEqual([EVENTS, USERS]);
  expect(await history(tab)).toEqual(['plain == 1']);
  expect(await fieldsAt(tab)).toMatchObject([{ path: 'level', state: 'ready' }]);
});

it('a damaged session tells nothing, and can only be deleted', async () => {
  const { tab } = start({ sessions: [{ name: 'broken', files: [EVENTS], state: 'damaged' }] });
  const [session] = (await tab.ask('session.list', {})).sessions;
  expect(session).toMatchObject({ state: 'damaged', files: 0, first: [] });
  const id = session?.id ?? '';
  // Its name cannot be read either.
  const damaged = refusal('session_damaged', sessionTexts.cannotBeRead(id, sessionTexts.noFormat));
  await expect(tab.ask('session.rename', { session: id, name: 'a' })).rejects.toEqual(damaged);
  await expect(tab.ask('session.duplicate', { session: id, name: 'a' })).rejects.toEqual(damaged);
  await tab.ask('session.delete', { session: id });
  expect((await tab.ask('session.list', {})).sessions).toEqual([]);
});

it('a move is for one file and needs its place', async () => {
  const [one, two] = ['/gone/a.jsonl', '/gone/b.jsonl'];
  const place = { file: one, container: [], fraction: 0.5 };
  const { tab } = start({
    sessions: [
      { name: 'moved', files: [EVENTS, one, two], view: { active: one, places: [place] }, state: 'open' },
    ],
  });
  const onlyMove = refusal('bad_request', terminal.messageUnreadable(sessionTexts.pathOnlyWithMove));
  const missing = async () => (await tab.ask('hello', {})).session?.missing.map(({ path }) => path);
  await expect(tab.ask('session.mend', { files: [one, two], how: 'move', path: USERS })).rejects.toEqual(
    onlyMove,
  );
  await expect(tab.ask('session.mend', { files: [one], how: 'move' })).rejects.toEqual(onlyMove);
  // `path` is only for `move`.
  for (const how of ['open', 'remove'] as const) {
    await expect(tab.ask('session.mend', { files: [one], how, path: USERS })).rejects.toEqual(onlyMove);
  }
  expect([await paths(tab), await missing()]).toEqual([[EVENTS], [one, two]]);

  await tab.ask('session.mend', { files: [one], how: 'move', path: USERS });
  expect((await tab.ask('hello', {})).session?.view).toEqual({
    active: USERS,
    places: [{ ...place, file: USERS }],
  });
  // One that is open already is not opened twice.
  await tab.ask('session.mend', { files: [two], how: 'move', path: EVENTS });
  expect([await paths(tab), await missing()]).toEqual([[EVENTS, USERS], []]);
  expect((await tab.ask('session.list', {})).sessions[0]?.files).toBe(2);
});

it('an active file that is not open is not kept', async () => {
  const { tab } = start({ sessions: [{ name: 'one', files: [EVENTS], state: 'open' }] });
  await tab.ask('session.save', { view: { active: ORDERS, places: [] } });
  expect((await tab.ask('hello', {})).session?.view.active).toBeNull();
});

it('files that have changed are named until they are read again', async () => {
  const { tab } = start({
    sessions: [
      {
        name: 'one',
        files: [EVENTS, USERS, '/gone.json'],
        changed: [EVENTS, USERS, '/gone.json'],
        state: 'open',
      },
    ],
  });
  const changed = async () => (await tab.ask('hello', {})).session?.changed;
  expect(await changed()).toEqual([EVENTS, USERS]);
  await tab.ask('file.reload', { file: await fileId(tab) });
  expect(await changed()).toEqual([USERS]);
  await tab.ask('session.create', { name: 'two', files: 'current' });
  expect((await tab.ask('hello', {})).session).not.toHaveProperty('changed');
});

it('a view changes only the places of the files that it names', async () => {
  const place = (file: string, fraction: number) => ({ file, container: [], fraction });
  const view = { active: ORDERS, places: [place(EVENTS, 0.1), place(USERS, 0.2), place('/gone.json', 0.3)] };
  const { tab } = start({
    sessions: [{ name: 'one', files: [EVENTS, USERS, '/gone.json'], view, state: 'open' }],
  });
  // A tab can have missed that a file was opened.
  await tab.ask('session.save', {
    view: { active: EVENTS, places: [place(EVENTS, 0.5), place(ORDERS, 0.4)] },
  });
  expect((await tab.ask('hello', {})).session?.view).toEqual({
    active: EVENTS,
    places: [place(EVENTS, 0.5), place(USERS, 0.2), place('/gone.json', 0.3)],
  });
  await tab.ask('file.close', { file: await fileId(tab) });
  expect((await tab.ask('hello', {})).session?.view).toEqual({
    active: null,
    places: [place(USERS, 0.2), place('/gone.json', 0.3)],
  });
});

it('the active file that is missing stays the active one', async () => {
  const view = { active: '/gone.json', places: [] };
  const { tab } = start({ sessions: [{ name: 'one', files: [EVENTS, '/gone.json'], view, state: 'open' }] });
  const active = async () => (await tab.ask('hello', {})).session?.view.active;
  await tab.ask('session.save', { view: { active: null, places: [] } });
  expect(await active()).toBe('/gone.json');
  await tab.ask('session.save', { view: { active: EVENTS, places: [] } });
  expect(await active()).toBe(EVENTS);
});

it('a view of another session is ignored', async () => {
  const { tab } = start({ sessions: [{ name: 'one', files: [EVENTS], state: 'open' }] });
  const active = async () => (await tab.ask('hello', {})).session?.view.active;
  const view = { active: EVENTS, places: [] };
  await tab.ask('session.save', { session: 'other-12345678', view });
  expect(await active()).toBeNull();
  await tab.ask('session.save', { session: await idOf(tab, 'one'), view });
  expect(await active()).toBe(EVENTS);
});

it('a missing file that is opened is not missing any more', async () => {
  const { tab, other } = start({
    sessions: [{ name: 'one', files: [EVENTS, USERS], held: [USERS], state: 'open' }],
  });
  await tab.ask('file.open', { path: USERS });
  await settle();
  for (const { events: told } of [tab, other]) {
    expect(told.map(({ ev }) => ev)).toEqual(['files.updated', 'session.updated']);
    expect(told[1]).toMatchObject({ session: { missing: [] } });
  }
  await tab.ask('file.open', { path: ORDERS }); // it was not in the session
  await settle();
  expect(names(tab)).toEqual(['files.updated', 'session.updated', 'files.updated']);
});

it('a session that is in use has nothing unused', async () => {
  const age = 40 * 24 * 60 * 60 * 1_000;
  const { tab } = start({
    sessions: [
      { name: 'here', files: [EVENTS], state: 'open', age },
      { name: 'there', files: [EVENTS], state: 'elsewhere', age },
    ],
  });
  const { sessions, unused } = await tab.ask('storage.get', {});
  expect(sessions.map(({ recordIndexes }) => recordIndexes > 0)).toEqual([true, true]);
  expect(unused).toBe(0);
  await tab.ask('storage.clear', { what: 'unused' });
  expect((await tab.ask('storage.get', {})).sessions).toEqual(sessions);

  // Also when it has been open for that long.
  vi.useFakeTimers({ toFake: ['Date'], now: Date.now() + age });
  await tab.ask('session.duplicate', { session: await idOf(tab, 'here'), name: 'copy' });
  expect((await tab.ask('storage.get', {})).unused).toBe(0);
});

it('an index that is ready stays as it is', async () => {
  const step = new Stepper();
  const { tab, of } = await indexed({ indexing: { steps: 2, step } });
  const told = () => names(tab).filter((ev) => ev === 'files.updated').length;
  const next = async () => {
    step.next();
    await settle();
  };
  await next();
  await next();
  await tab.ask('index.create', { ...of, fields: ['level'] });
  await next();
  expect(told()).toBe(0); // only the end of a build is told
  await next();
  expect(told()).toBe(1);
  const ready = await tab.ask('index.list', of);
  await tab.ask('index.create', { ...of, fields: ['level'] });
  await tab.ask('index.stop', of);
  await next();
  const { fields } = await tab.ask('index.list', of);
  expect(fields).toEqual(ready.fields);
  expect(fields[0]).toMatchObject({ state: 'ready', share: 1 });
});

it('the reason that a session would not change comes first', async () => {
  const { tab } = start();
  const refused = async (path: string, container: string[] = []) =>
    (await tab.ask('index.list', { file: await fileId(tab, path), container })).refused;
  expect(await refused(EVENTS)).toBe('session');
  expect(await refused(USERS)).toBe('small');
  expect(await refused(USERS, ['0'])).toBe('inside');
  await expect(
    tab.ask('index.create', { file: await fileId(tab, USERS), container: [], fields: ['id'] }),
  ).rejects.toEqual(refusal('index_refused'));
});

it('what could be indexed is told without a session, and not when there is no room', async () => {
  const { tab } = start();
  const unindexed = async () => {
    const spec = { mode: 'filter', text: 'level == "error"' } as const;
    return (await tab.ask('view.open', { file: await fileId(tab), container: [], spec })).view.unindexed;
  };
  expect(await unindexed()).toEqual(['level']);
  await open(tab, 'api errors');
  const fields = Array.from({ length: 16 }, (_, n) => `f${n}`);
  await tab.ask('index.create', { file: await fileId(tab), container: [], fields });
  expect(await unindexed()).toBeUndefined();
});

describe('the files in view', () => {
  const wanted = { search: 'timed out', filter: 'n > 1' };
  const place = { file: EVENTS, container: [], filter: 'n > 1', search: 'x', fraction: 0 };
  const view: SessionView = { active: EVENTS, places: [place], chosen: [EVENTS, USERS], wanted };
  const viewNow = async (tab: TestTab) => (await tab.ask('hello', {})).session?.view;
  const started = (saved?: SessionView) =>
    start({
      sessions: [
        { name: 'one', files: [EVENTS, USERS], state: 'open', ...(saved && { view: saved }) },
        { name: 'other', files: [] },
      ],
    });
  const openAgain = async (tab: TestTab) => {
    await open(tab, 'other');
    await open(tab, 'one');
    return viewNow(tab);
  };

  it('are kept with what narrows them', async () => {
    const { tab } = started();
    await tab.ask('session.save', { view: { ...view, chosen: [EVENTS, '/nowhere.jsonl', USERS, EVENTS] } });
    expect(await viewNow(tab)).toEqual(view);
    expect(await openAgain(tab)).toEqual(view);
    // The program leaves out what is empty.
    const empty = { search: '', filter: '' };
    const { filter: _, ...bare } = place;
    await tab.ask('session.save', { view: { ...view, places: [bare], wanted: empty } });
    expect(await viewNow(tab)).toEqual({ ...view, places: [bare], wanted: {} });
    await tab.ask('session.save', { view: { active: EVENTS, places: [place], chosen: [] } });
    expect(await viewNow(tab)).toEqual({ active: EVENTS, places: [place] });
  });

  it('are left alone when an older bigjson has changed the rest', async () => {
    const users = { file: USERS, container: [], fraction: 0 };
    const changed: SessionView[] = [
      { ...view, places: [{ ...place, filter: 'n > 2' }] },
      { ...view, places: [] },
      { ...view, active: null },
      { ...view, chosen: [USERS] },
      { ...view, active: USERS, places: [users, place] },
      { active: EVENTS, places: [place], chosen: [EVENTS] },
    ];
    for (const one of changed) {
      const { active, places } = one;
      expect(await viewNow(started(one).tab)).toEqual({ active, places });
    }
    const [bare] = [{ ...view, places: [users], active: USERS, wanted: { search: 'x' } }];
    expect(await viewNow(started(bare).tab)).toEqual(bare);
  });

  it('keep where a search looks, beside a search', async () => {
    const { tab } = started();
    const save = async (search: string) => {
      const looks = { search, searchIn: { path: 'items[*].title' } };
      const inside = { file: EVENTS, container: ['0'], fraction: 0, search, searchIn: { key: 'a' } };
      const places = [place, inside];
      await tab.ask('session.save', { view: { ...view, places, wanted: { ...looks, filter: 'n > 1' } } });
      const now = await viewNow(tab);
      return [now?.wanted, now?.places.find(({ container }) => container.length > 0)?.searchIn];
    };
    expect(await save('x')).toEqual([
      { search: 'x', searchIn: { path: 'items[*].title' }, filter: 'n > 1' },
      { key: 'a' },
    ]);
    expect(await save('')).toEqual([{ filter: 'n > 1' }, undefined]);
  });

  it('give their filter to the file that is shown when no page does', async () => {
    const [stages, list] = [[{ id: 1, text: 'n > 1', fraction: 0 }], { container: ['0'], fraction: 0 }];
    const { tab } = started();
    const save = async (active: string | null, places: SessionView['places'], filter: string) => {
      await tab.ask('session.save', { view: { ...view, active, places, wanted: { search: 's', filter } } });
      return viewNow(tab);
    };
    const { filter: _, ...bare } = place;
    // Its stage was about the filter of before, and the stages stay.
    expect((await save(EVENTS, [{ ...place, stages, stage: 1 }], 'n > 2'))?.places).toEqual([
      { ...place, filter: 'n > 2', stages },
    ]);
    expect((await save(EVENTS, [place], ''))?.places).toMatchObject([bare]);
    expect((await viewNow(tab))?.places[0]).not.toHaveProperty('filter');
    const inside = { file: USERS, ...list };
    expect((await save(USERS, [inside], 'n > 2'))?.places).toContainEqual({
      ...{ file: USERS, container: [], filter: 'n > 2', fraction: 0 },
    });
    // A file that is not in view keeps its own, and its stages.
    const apart = { ...view, chosen: [USERS], wanted: { filter: 'n > 9' } };
    await tab.ask('session.save', { view: apart });
    expect((await viewNow(tab))?.places[0]).toEqual({ ...place, stages });
    // Nothing is on the screen: the first of them is.
    expect(await save(null, [place], 'n > 1')).toMatchObject({ active: EVENTS });
    // The shown file is closed, and the next one takes its place, also after a new start.
    await save(EVENTS, [place], 'n > 1');
    await tab.ask('file.close', { file: await fileId(tab, EVENTS) });
    const left = await viewNow(tab);
    expect(left).toMatchObject({ active: USERS, chosen: [USERS], wanted: { search: 's', filter: 'n > 1' } });
    expect(await openAgain(tab)).toEqual(left);
  });

  it('go along with a file, and without one that is closed', async () => {
    const { tab, server } = started(view);
    const id = await fileId(tab);
    await tab.ask('save.as', { file: id, path: '/data/copy.jsonl' });
    await until(() => server.files.some(({ path }) => path === '/data/copy.jsonl'), 'the copy');
    expect(await viewNow(tab)).toMatchObject({ active: '/data/copy.jsonl', wanted });
    expect((await viewNow(tab))?.chosen).toEqual(['/data/copy.jsonl', USERS]);
    await tab.ask('file.close', { file: await fileId(tab, USERS) });
    expect((await viewNow(tab))?.chosen).toEqual(['/data/copy.jsonl']);
  });

  it('go along when a missing file is found', async () => {
    const gone = '/nowhere/events.jsonl';
    const files = [gone, USERS];
    const saved = { ...view, active: gone, places: [{ ...place, file: gone }], chosen: [gone, USERS] };
    const { tab } = start({ sessions: [{ name: 'one', files, state: 'open', view: saved }] });
    await tab.ask('session.mend', { files: [gone], how: 'move', path: EVENTS });
    expect(await viewNow(tab)).toEqual(view);
  });
});
