// @vitest-environment happy-dom
// A file that is another one after a reload: the lists in it are found again by their names.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { TabFile, TabPlace } from '../src/files.ts';
import type { FilterPopup } from '../src/filterpopup.ts';
import { closePopover } from '../src/layers.ts';
import { buildLayout } from '../src/layout.ts';
import type { ContainerPath, RequestMessage, SessionView } from '../src/protocol/index.ts';
import { viewOf } from '../src/savestate.ts';
import { mountSearchBar } from '../src/searchbar.ts';
import { Session } from '../src/session.ts';
import * as editing from '../src/texts/editing.ts';
import * as records from '../src/texts/records.ts';
import { failure, TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';

type Members = [key: string, value: unknown][];

const documentOf = (members: Members): SampleFile => ({
  ...{ dir: '/', name: 'shop.json', kind: 'json', sizeLabel: '' },
  content: members.map(([key, value]) => ({ key, value: JSON.stringify(value) })),
});

const ORDERS = [
  { n: 1, lines: [{ line: 10 }] },
  { n: 2, lines: [{ line: 20 }] },
  { n: 3, lines: [{ line: 30 }] },
];
const USERS = [{ user: 'a' }, { user: 'b' }];
const LIMITS = { low: 1, of: { day: 5 } };
const BEFORE: Members = [
  ['orders', ORDERS],
  ['users', USERS],
  ['limits', LIMITS],
];
/** `users` stands where `orders` stood. */
const TURNED: Members = [
  ['users', USERS],
  ['orders', [...ORDERS, { n: 4, lines: [] }]],
  ['limits', LIMITS],
];

const sessions: Session[] = [];
beforeEach(() => document.body.replaceChildren());
afterEach(() => {
  closePopover();
  for (const session of sessions.splice(0)) session.client.close();
});

async function tab(server: DemoServer) {
  const backend = new TestBackend(server);
  const session = new Session(testClient(backend));
  sessions.push(session);
  await session.start();
  await until(() => Boolean(session.place?.windows), 'the file');
  const file = session.files[0] as TabFile;
  const id = file.info.id;
  const notices: (string | null)[] = [];
  session.on('notice', () => notices.push(session.notice));
  /** Zooms in as the user does: a place in a record has its number in the breadcrumb. */
  const zoom = async (name: string, ...inside: (string | number)[]): Promise<TabPlace> => {
    const { root } = server.file(id);
    const at = Array.from({ length: root.count }, (_, index) => root.record(index));
    const record = at.find(({ key }) => key === name);
    session.zoomTo([record?.id ?? ''], name);
    if (inside.length > 0) session.zoomTo([record?.id ?? '', ...inside]);
    await until(() => Boolean(session.place?.windows), 'the list');
    return file.place;
  };
  const shown = async () => {
    await until(() => Boolean(session.place?.windows) || Boolean(session.place?.failed), 'a list');
    await settle();
    const { place } = session;
    const texts: string[] = [];
    place?.windows?.seek({ fraction: 0 }, 1, () => {});
    await settle();
    const { root } = server.file(id);
    const view = place?.windows?.view;
    for (let at = 0; view && at < root.count; at++) texts.push(root.record(at).id);
    return {
      crumbs: place?.crumbs.map(({ label }) => label),
      name: root.count > 0 ? texts.indexOf(String(place?.path[0])) : -1,
      records: view?.records,
    };
  };
  return { backend, session, file, id, notices, zoom, shown };
}

const open = async (members: Members = BEFORE) => {
  const server = new DemoServer({ samples: [documentOf(members)], sessions: [] });
  server.openFile('/shop.json');
  return { server, ...(await tab(server)) };
};

/** What was asked for a list of the file. */
const askedAt = (sent: readonly RequestMessage[]): ContainerPath[] =>
  sent.flatMap((message) =>
    'container' in message && message.container.length > 0 ? [message.container as ContainerPath] : [],
  );

it('a list on the screen is the one with its name', async () => {
  const { server, backend, session, file, id, notices, zoom, shown } = await open();
  const place = await zoom('orders');
  await session.setFilter('n > 1');
  place.anchor = { id: place.path[0] as string, line: 3, px: 4 };
  place.folds.setOpen('7', [], true);
  server.rewrite(id, documentOf(TURNED));
  const sent = backend.sent.length;
  await session.reload(file);
  expect(await shown()).toEqual({ crumbs: ['shop.json', 'orders'], name: 1, records: 4 });
  expect(session.place).toBe(place);
  expect([place.filter?.text, place.anchor, place.current]).toEqual(['n > 1', null, null]);
  expect(place.folds.isOpen('7', [])).toBe(place.folds.isOpen('8', []));
  // Nobody has asked what stands where the list was.
  const asked = askedAt(backend.sent.slice(sent));
  expect(asked.length).toBeGreaterThan(2);
  for (const path of asked) expect(path).toEqual(place.path);
  expect(notices).not.toContain(records.partGone);
});

it('another tab finds it, too', async () => {
  const { server, session, file, id, notices, zoom, shown } = await open();
  const place = await zoom('orders');
  const other = await tab(server);
  server.rewrite(id, documentOf(TURNED));
  await until(() => file.disk !== null, 'the banner');
  await other.session.reload(other.file);
  await until(() => place.path[0] === server.file(id).root.record(1).id, 'the list again');
  expect(await shown()).toEqual({ crumbs: ['shop.json', 'orders'], name: 1, records: 4 });
  expect([session.place, file.disk]).toEqual([place, null]);
  expect(notices).not.toContain(records.partGone);
});

it.each<[string, Members, string[], (string | number)[]]>([
  ['no list has its name', [['users', USERS]], ['shop.json'], []],
  ['its name has a number now', [['orders', 5]], ['shop.json'], []],
  ['a key on the way to it is gone', [['limits', { low: 1 }]], ['shop.json', 'limits'], ['of']],
  ['it was in an item, and another one can be there', TURNED, ['shop.json', 'orders'], [1, 'lines']],
])('the nearest one around it takes its place: %s', async (_, members, crumbs, inside) => {
  const { server, session, file, id, notices, zoom, shown } = await open();
  await zoom(crumbs[1] ?? 'orders', ...inside);
  server.rewrite(id, documentOf(members));
  await session.reload(file);
  await until(() => notices.includes(records.partGone), 'the notice');
  expect((await shown()).crumbs).toEqual(crumbs);
  expect(file.places.every(({ lost }) => !lost)).toBe(true);
});

it('the way to an object in an object is one of names', async () => {
  const { server, session, file, id, notices, zoom, shown } = await open();
  await zoom('limits', 'of');
  server.rewrite(id, documentOf([['limits', { more: { x: 1 }, ...LIMITS }], ...TURNED.slice(0, 2)]));
  await session.reload(file);
  expect(await shown()).toMatchObject({ crumbs: ['shop.json', 'limits', 'of'], name: 0 });
  expect(notices).not.toContain(records.partGone);
});

it('of two with one name the last one counts, as everywhere', async () => {
  const { server, session, file, id, zoom, shown } = await open();
  await zoom('orders');
  server.rewrite(
    id,
    documentOf([
      ['orders', [1]],
      ['orders', [5, 6]],
    ]),
  );
  await session.reload(file);
  expect(await shown()).toEqual({ crumbs: ['shop.json', 'orders'], name: 1, records: 2 });
});

it('a list that nobody looks at keeps its filter, and no other list gets it', async () => {
  const { server, session, file, id, zoom, shown } = await open();
  const orders = await zoom('orders');
  await session.setFilter('n > 1');
  session.zoomTo([]);
  server.rewrite(id, documentOf(TURNED));
  await session.reload(file);
  // At once: the server has not answered yet where `orders` is.
  const users = await zoom('users');
  expect(users).not.toBe(orders);
  expect([users.path, users.filter]).not.toContain(orders.filter);
  await settle();
  expect(orders.lost).toBeNull();
  expect(await zoom('orders')).toBe(orders);
  expect(orders.filter?.text).toBe('n > 1');
  expect((await shown()).name).toBe(1);
});

it('one that was opened again before it was found stays as it is', async () => {
  const { server, backend, session, file, id, zoom } = await open();
  const before = await zoom('orders');
  session.zoomTo([]);
  server.rewrite(id, documentOf(TURNED));
  backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
  await session.reload(file);
  const now = await zoom('orders');
  expect(now).not.toBe(before);
  backend.release();
  await settle();
  expect(session.place).toBe(now);
  expect(file.places).not.toContain(before);
  expect(file.knownPlace(now.path)).toBe(now);
});

it('the file is read again while a list is being looked for', async () => {
  const { server, backend, session, file, id, zoom, shown } = await open();
  const place = await zoom('orders');
  server.rewrite(id, documentOf(TURNED));
  // The first question is answered by the file of then, and the answer comes late.
  const old = server.file(id).root.record(0).id;
  backend.reply = (message) => (message.op === 'container.named' ? { container: [`${old}`] } : undefined);
  const first = session.reload(file);
  server.rewrite(id, documentOf([['a', 1], ['b', 2], ...TURNED]));
  const second = session.reload(file);
  backend.reply = () => undefined;
  await Promise.all([first, second]);
  expect(await shown()).toEqual({ crumbs: ['shop.json', 'orders'], name: 3, records: 4 });
  expect(session.place).toBe(place);
});

it('what cannot be found out is said, and is asked for again', async () => {
  const { server, backend, session, file, id, zoom, shown } = await open();
  const place = await zoom('orders');
  server.rewrite(id, documentOf(TURNED));
  backend.reply = ({ op }) => (op === 'container.named' ? failure('read_failed') : undefined);
  await session.reload(file);
  await until(() => place.failed !== null, 'the fault');
  expect([session.place, place.windows, place.failed?.code]).toEqual([place, null, 'read_failed']);
  // The session keeps its own places as long as this tab does not know them.
  expect(viewOf([file], file).places).toEqual([]);
  // Nothing is made for the list that stands there now.
  await expect(session.createIndex(['n'])).rejects.toMatchObject({ code: 'container_gone' });
  backend.reply = () => undefined;
  session.tryAgain();
  expect(await shown()).toEqual({ crumbs: ['shop.json', 'orders'], name: 1, records: 4 });
  expect(viewOf([file], file).places.map(({ container }) => container)).toEqual([place.path]);
});

it('up from a list that is being looked for leads to the file', async () => {
  const { server, backend, session, file, id, zoom, shown } = await open();
  await zoom('limits', 'of');
  server.rewrite(id, documentOf(TURNED));
  backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
  await session.reload(file);
  session.up();
  expect((await shown()).crumbs).toEqual(['shop.json']);
  backend.release();
  await settle();
  expect((await shown()).crumbs).toEqual(['shop.json']);
});

it('a list without a name is given up', async () => {
  const { server, backend, session, file, id, notices, shown } = await open();
  // As from a session, before its name was read.
  session.zoomTo([server.file(id).root.record(0).id]);
  file.setLabel(file.place.path, records.unnumbered, true);
  server.rewrite(id, documentOf(TURNED));
  await session.reload(file);
  await until(() => notices.includes(records.partGone), 'the notice');
  expect((await shown()).crumbs).toEqual(['shop.json']);
  // A number is no name to look for.
  expect(backend.count('container.named')).toBe(0);
});

it('a name that comes too late is given to no other list', async () => {
  const { server, backend, session, file, id, shown } = await open();
  const at = server.file(id).root.record(0).id;
  // Of the list on the screen only the id is known, and its name is on its way.
  const sent = backend.sent.length;
  backend.keepsBack = (message) => 'members' in message;
  session.zoomTo([at]);
  await until(() => Boolean(session.place?.windows), 'the list');
  expect(backend.sent.slice(sent).filter(({ op }) => op === 'profile.get')).toHaveLength(2);
  server.rewrite(id, documentOf(TURNED));
  await session.reload(file);
  await shown();
  backend.letIn();
  await settle();
  expect(server.file(id).root.record(0)).toMatchObject({ key: 'users', id: at });
  expect(file.hasLabel([at])).toBe(false);
});

describe('what is asked about a list for a filter or a query', () => {
  const questions = ['analyze', 'query.analyze', 'stages.get'] as const;
  type Answered = { completions?: readonly { label: string }[] } | null;
  const asks: [string, (session: Session) => Promise<unknown>][] = [
    ['the words of a filter', (session) => session.analyze('n', 1)],
    ['a list under a box', (session) => session.complete('', 0)],
    ['a query', (session) => session.analyzeQuery('', 0, 'jsonl')],
  ];

  it.each(asks)('waits until the list is found: %s', async (_, ask) => {
    const { server, backend, session, file, id, zoom } = await open();
    const place = await zoom('orders');
    server.rewrite(id, documentOf(TURNED));
    backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
    await session.reload(file);
    const sent = backend.sent.length;
    const answer = ask(session);
    await settle();
    expect(askedAt(backend.sent.slice(sent))).toEqual([]);
    backend.release();
    expect(await answer).not.toBeNull();
    const now = server.file(id).root.record(1).id;
    expect(place.path).toEqual([now]);
    for (const path of askedAt(backend.sent.slice(sent))) expect(path).toEqual([now]);
  });

  it.each(asks)('is asked once more when the file was read again before the answer: %s', async (_, ask) => {
    const { server, backend, session, file, id, zoom } = await open();
    await zoom('orders');
    backend.reply = ({ op }) => (questions.some((one) => one === op) ? 'hold' : undefined);
    const answer = ask(session) as Promise<Answered>;
    server.rewrite(id, documentOf(TURNED));
    await session.reload(file);
    await settle();
    backend.release();
    expect(await answer).not.toBeNull();
    const asked = backend.sent.filter(({ op }) => questions.some((one) => one === op));
    expect(askedAt(asked).at(-1)).toEqual([server.file(id).root.record(1).id]);
  });

  it('a refusal from before the reload does not count', async () => {
    const { server, backend, session, file, id, zoom } = await open();
    await zoom('orders');
    backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
    const answer = session.analyze('n', 1);
    await settle();
    backend.reply = () => undefined;
    server.rewrite(id, documentOf(TURNED));
    await session.reload(file);
    await settle();
    backend.push({ re: backend.requests('analyze')[0]?.id, ...failure('container_gone') });
    expect(await answer).not.toBeNull();
  });

  it.each([
    ['analyze', (session: Session, text: string) => session.analyze(text, text.length)],
    ['query.analyze', (session: Session, text: string) => session.analyzeQuery(text, text.length, 'jsonl')],
  ] as const)('an old question is not sent again behind a newer one: %s', async (op, ask) => {
    const { server, backend, session, file, id, zoom } = await open();
    await zoom('orders');
    backend.keepsBack = (message) => 'tokens' in message;
    const old = ask(session, 'n');
    await settle();
    server.rewrite(id, documentOf(TURNED));
    await session.reload(file);
    await settle();
    const now = ask(session, 'n > 1');
    await settle();
    backend.letIn();
    expect([await old, (await now) !== null]).toEqual([null, true]);
    expect(backend.requests(op).map(({ text }) => text)).toEqual(['n', 'n > 1']);
  });

  it('a list that is gone meanwhile is not asked about again', async () => {
    const { server, backend, session, file, id, zoom, shown } = await open();
    const place = await zoom('limits', 'of');
    backend.keepsBack = (message) => 'tokens' in message;
    const answer = session.analyze('day', 3);
    await settle();
    server.rewrite(
      id,
      documentOf([
        ['a', 1],
        ['limits', { low: 1 }],
      ]),
    );
    await session.reload(file);
    expect((await shown()).crumbs).toEqual(['shop.json', 'limits']);
    // It was found, and only then its last step was not there.
    expect(place.lost).toBeNull();
    backend.letIn();
    expect(await answer).toBeNull();
    expect(backend.count('analyze')).toBe(1);
  });

  it('a draft that got no answer has one when the list is found', async () => {
    const { server, backend, session, file, id, zoom } = await open();
    const place = await zoom('orders');
    server.rewrite(id, documentOf(TURNED));
    backend.reply = ({ op }) => (op === 'container.named' ? failure('read_failed') : undefined);
    await session.reload(file);
    await until(() => place.failed !== null, 'the fault');
    const draft = session.draftOf(place);
    await draft.setText('n > 2');
    expect(draft.answer).toBeNull();
    backend.reply = () => undefined;
    session.tryAgain();
    await until(() => draft.answer !== null, 'the answer');
  });

  it('has no answer when the list is given up', async () => {
    const { server, backend, session, file, id, zoom } = await open();
    await zoom('orders');
    server.rewrite(id, documentOf([['users', USERS]]));
    backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
    await session.reload(file);
    const answer = session.analyze('n', 1);
    backend.release();
    expect(await answer).toBeNull();
  });
});

describe('the menu with the lists', () => {
  const items = () => [...document.querySelectorAll<HTMLElement>('.zoom-lists .item')];
  const names = () => items().map((item) => item.querySelector('.text')?.textContent);
  const withBar = async (members = BEFORE) => {
    const shown = await open(members);
    buildLayout(document.body);
    mountSearchBar(shown.session, { isOpen: false } as FilterPopup);
    shown.session.emit('place');
    await until(() => !$('zoom-into').hidden, 'the lists');
    return shown;
  };

  it.each(['this tab', 'another tab'])('goes when %s reads the file again', async (who) => {
    const { server, session, file, id } = await withBar();
    $('zoom-into').click();
    expect(names()).toEqual(['orders', 'users', 'limits']);
    const reader = who === 'this tab' ? { session, file } : await tab(server);
    server.rewrite(id, documentOf(TURNED));
    await reader.session.reload(reader.file);
    await settle();
    expect(items()).toEqual([]);
    await until(() => !$('zoom-into').hidden, 'the lists again');
    $('zoom-into').click();
    expect(names()).toEqual(['users', 'orders', 'limits']);
  });

  it('is not there after a save until the new lists are', async () => {
    const names = ['aa', 'bb', 'cc', 'dd'];
    const { server, backend, session, file, id } = await withBar(names.map((name) => [name, [name]]));
    const idOf = (at: number) => server.file(id).root.record(at).id;
    // Then each list stands where the one before it was.
    await session.changes.add({ kind: 'delete', container: [], id: idOf(0) });
    backend.keepsBack = (message) => 'members' in message;
    const view = session.place?.windows;
    await session.changes.save(file);
    await until(() => Boolean(session.place?.windows) && session.place?.windows !== view, 'the new file');
    await settle();
    expect($('zoom-into').hidden).toBe(true);
    backend.letIn();
    await settle();
    $('zoom-into').click();
    items()
      .find((item) => item.textContent?.startsWith('bb'))
      ?.click();
    expect(server.file(id).root.record(0).key).toBe('bb');
    expect(session.place?.path).toEqual([idOf(0)]);
  });

  it.each(['this tab', 'another tab'])('is not there until the new lists are: %s', async (who) => {
    const { server, backend, session, file, id } = await withBar();
    const reader = who === 'this tab' ? { session, file } : await tab(server);
    server.rewrite(id, documentOf(TURNED));
    backend.keepsBack = (message) => 'members' in message;
    await reader.session.reload(reader.file);
    await settle();
    expect($('zoom-into').hidden).toBe(true);
    backend.letIn();
    await settle();
    $('zoom-into').click();
    items()[1]?.click();
    await until(() => Boolean(session.place?.path.length && session.place.windows), 'the list');
    expect(session.place?.path).toEqual([server.file(id).root.record(1).id]);
    expect(session.place?.crumbs.at(-1)?.label).toBe('orders');
  });
});

describe('while lists are looked for', () => {
  /** Holds the questions where a list is, over a reload. */
  const lost = async () => {
    const shown = await open();
    const orders = await shown.zoom('orders');
    shown.server.rewrite(shown.id, documentOf(TURNED));
    shown.backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
    await shown.session.reload(shown.file);
    await settle();
    expect(orders.lost).not.toBeNull();
    return { ...shown, orders };
  };

  it.each(['this tab', 'another tab'])(
    'an answer from before the next reload does not count: %s',
    async (who) => {
      const { server, backend, session, file, id, zoom, shown } = await open();
      const reader = who === 'this tab' ? { session, file } : await tab(server);
      const place = await zoom('orders');
      let isFirst = true;
      backend.keepsBack = (message) => {
        const isKept = isFirst && 're' in message && 'container' in message;
        if (isKept) isFirst = false;
        return isKept;
      };
      const more: Members = [['more', [7, 8]]];
      server.rewrite(id, documentOf([...TURNED, ...more]));
      await reader.session.reload(reader.file);
      await settle();
      expect(isFirst).toBe(false);
      // Now `users` stands where `orders` was in the file between them.
      server.rewrite(id, documentOf([['a', 1], ['users', USERS], ...more, ...TURNED.slice(1)]));
      await reader.session.reload(reader.file);
      await settle();
      expect(file.info.moved).toBe(2);
      backend.letIn();
      await settle();
      expect(await shown()).toEqual({ crumbs: ['shop.json', 'orders'], name: 3, records: 4 });
      expect([session.place, place.lost]).toEqual([place, null]);
    },
  );

  it('nor does a fault from before the next reload', async () => {
    const { server, backend, session, file, id, zoom, shown } = await open();
    const place = await zoom('orders');
    backend.reply = ({ op }) => (op === 'container.named' ? failure('read_failed') : undefined);
    backend.keepsBack = (message) => 'code' in message && message.code === 'read_failed';
    server.rewrite(id, documentOf(TURNED));
    await session.reload(file);
    await settle();
    server.rewrite(id, documentOf([['a', 1], ...TURNED]));
    await session.reload(file);
    backend.reply = () => undefined;
    let hasFailed = false;
    session.on('place', () => {
      hasFailed ||= place.failed !== null;
    });
    backend.letIn();
    expect(await shown()).toEqual({ crumbs: ['shop.json', 'orders'], name: 2, records: 4 });
    expect(hasFailed).toBe(false);
  });

  it('the breadcrumb has the names of before, and leads only to the file', async () => {
    const { orders } = await lost();
    expect(orders.crumbs).toEqual([
      { label: 'shop.json', path: [] },
      { label: 'orders', path: [] },
    ]);
  });

  it('up leads to the file, also when another list stands there now', async () => {
    const { server, backend, session, file, id, zoom, shown } = await open([['a', { of: { x: 1 } }]]);
    await zoom('a', 'of');
    server.rewrite(id, documentOf([['b', [1]]]));
    backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
    await session.reload(file);
    session.up();
    expect(session.place?.path).toEqual([]);
    expect((await shown()).crumbs).toEqual(['shop.json']);
  });

  it('a save leaves them alone, and is asked for no id of before', async () => {
    const { file, orders } = await lost();
    const old = String(orders.path[0]);
    expect(file.placeAt([], 2).kept()).not.toContain(old);
    const { gone } = file.moveTo([], 2);
    expect(gone).not.toContain(orders);
    expect([file.places.includes(orders), orders.lost?.name]).toEqual([true, 'orders']);
  });

  it('the fields that come late are not taken for those of now', async () => {
    const { server, backend, session, file, id, zoom } = await open();
    backend.keepsBack = (message) => 'fields' in message;
    const place = await zoom('orders');
    server.rewrite(id, documentOf(TURNED));
    backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
    await session.reload(file);
    await settle();
    backend.letIn();
    await settle();
    expect([place.lost?.name, place.profile]).toEqual(['orders', null]);
    backend.release();
    await until(() => place.profile !== null, 'the fields of now');
    expect(place.profile?.fields.map(({ path }) => path)).toContain('n');
  });

  it('a name of before stands on no list of now', async () => {
    const { file, orders } = await lost();
    expect(file.hasLabel(orders.path)).toBe(false);
  });

  it('of two places for one list the one that was looked at last stays', async () => {
    const { server, backend, session, file, id, orders, zoom } = await lost();
    const now = await zoom('orders');
    server.rewrite(id, documentOf([['a', 1], ...TURNED]));
    await session.reload(file);
    const dropView = vi.spyOn(orders, 'dropView');
    backend.release();
    await until(() => Boolean(session.place?.windows), 'the list');
    await settle();
    expect(dropView).toHaveBeenCalled();
    expect(session.place).toBe(now);
    expect(file.places).not.toContain(orders);
  });
});

it.each(['this tab', 'another tab'])('lists that nobody looks at are found at once: %s', async (who) => {
  const { server, backend, session, file, id, zoom } = await open();
  // As over a WebSocket: the answer to the reload is read before the list of the files comes.
  backend.inTurns = true;
  const reader = who === 'this tab' ? { session, file } : await tab(server);
  const orders = await zoom('orders');
  session.zoomTo([]);
  await settle();
  server.rewrite(id, documentOf(TURNED));
  await reader.session.reload(reader.file);
  await until(() => orders.lost === null, 'the list');
  await until(() => orders.path[0] === server.file(id).root.record(1).id, 'its place');
});

it('another tab reads the file again: the view and the editor of before are gone at once', async () => {
  const { server, session, file, id, notices } = await open();
  const other = await tab(server);
  const place = file.placeAt([], 2);
  session.changes.openEditor(server.file(id).root.record(0).id, '[1]', false);
  expect(place.editor).not.toBeNull();
  const before = place.windows;
  const seen: unknown[] = [];
  session.on('disk', () => seen.push([place.windows === before, place.editor]));
  server.rewrite(id, documentOf(TURNED));
  await until(() => file.disk !== null, 'the banner');
  seen.length = 0;
  await other.session.reload(other.file);
  await until(() => seen.length > 0, 'the news');
  expect(seen[0]).toEqual([false, null]);
  expect(notices).toContain(editing.draftLost);
});

it('the session is told where a list is that nobody looks at', async () => {
  const state: SessionView = { active: '/shop.json', places: [] };
  const work = { name: 'work', files: ['/shop.json'], view: state, state: 'open' as const };
  const server = new DemoServer({ samples: [documentOf(BEFORE)], sessions: [work] });
  const { backend, session, file, id, zoom } = await tab(server);
  const orders = await zoom('orders');
  await session.setFilter('n > 1');
  session.zoomTo([]);
  await settle();
  const visible = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
  /** Leaving the page sends what the session does not know yet. */
  const leave = async () => {
    document.dispatchEvent(new Event('visibilitychange'));
    await settle();
    return backend
      .requests('session.save')
      .at(-1)
      ?.view.places.map(({ container }) => container);
  };
  expect(await leave()).toContainEqual(orders.path);
  server.rewrite(id, documentOf(TURNED));
  backend.reply = ({ op }) => (op === 'container.named' ? 'hold' : undefined);
  await session.reload(file);
  await settle();
  await leave();
  const sent = backend.count('session.save');
  backend.release();
  await until(() => orders.lost === null, 'the list');
  expect(await leave()).toContainEqual([server.file(id).root.record(1).id]);
  expect(backend.count('session.save')).toBe(sent + 1);
  visible.mockRestore();
});
