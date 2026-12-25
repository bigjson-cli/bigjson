// The same requests to the demo server and to the real program, on files that
// hold the same data. The tests of the page run against the demo server, so where
// the two differ, the page is tested against the wrong thing.
//
// Not compared are ids, `at` and `bytes`: the demo gives every record the same
// room in a file that does not exist.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { suggestedName } from '../src/paths.ts';
import type {
  ContainerIndexes,
  ContainerPath,
  FileId,
  HistoryEntry,
  OpenFile,
  OpenSession,
  RecordGetAnswer,
  ValuePath,
  ViewRecord,
  WindowFrom,
} from '../src/protocol/index.ts';
import {
  demo,
  type Name,
  paddedEvents,
  program,
  RECORDS,
  Refused,
  type Server,
  type Tab,
} from './servers.ts';

let servers: Server[] = [];
beforeAll(async () => {
  servers = [demo(), await program()];
});
afterAll(async () => {
  await Promise.all(servers.map((server) => server.stop()));
});

/** Runs the same requests against both, and checks that they answer the same. */
async function same<T>(ask: (tab: Tab) => Promise<T>): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(servers.map((server) => ask(server.tab)));
  expect(ofProgram).toEqual(ofDemo);
  return ofProgram as T;
}

const textOf = (answer: RecordGetAnswer) => ('text' in answer ? answer.text.trimEnd() : 'an outline');

const facts = ({ text, valid, reason, number, key }: ViewRecord) => ({ text, valid, reason, number, key });

/** The path of the long list of `orders.json`: the id of the member is the server's own. */
async function ordersOf(tab: Tab, file: FileId): Promise<ContainerPath> {
  const view = await tab.view(file, []);
  const { records } = await window(tab, view.id, { fraction: 0 }, 1, 10);
  const member = records.find(({ key }) => key === 'orders');
  if (!member) throw new Error('No member `orders`');
  return [member.id];
}

const window = (tab: Tab, view: number, from: WindowFrom, dir: 1 | -1, count: number) =>
  tab.ask('view.window', { view, from, dir, count, inclusive: true });

/** The three containers with many records. */
const LISTS: Name[] = ['events', 'users', 'orders'];

async function listOf(tab: Tab, name: Name) {
  const file = await tab.open(name);
  const container = name === 'orders' ? await ordersOf(tab, file) : [];
  return { file, container, view: await tab.view(file, container) };
}

/** The conditions that both know, over each of the two files. */
const CONDITIONS: Record<'events' | 'orders', string[]> = {
  events: [
    'level == "error"',
    'latency_ms > 500',
    'status in [500, 502, 503]',
    'msg contains "timed out"',
    'msg icontains "TIMED" or msg matches /time(d)? ?out/i',
    'path startswith "/v1/orders"',
    'missing(trace_id) and latency_ms is int',
    'tags contains "beta" or not (level == "info")',
    'any(items, price > 20 and qty >= 2)',
    '$valid == false or $line > 1990',
  ],
  orders: [
    'status == "paid"',
    'total > 100',
    'customer.country == "JP"',
    'lines[*].qty >= 3',
    'count(lines, qty > 1) >= 2',
    'customer.name startswith "K"',
    'shipping.method in ["express"] and notes == null',
    '"Osaka"',
    'exists(shipping.address.zip) and total is number',
    'created_at >= 2026-01-02',
  ],
};

/** A filtered view of the records of a file. */
async function filteredList(tab: Tab, name: 'events' | 'orders', text: string) {
  const file = await tab.open(name);
  const container = name === 'orders' ? await ordersOf(tab, file) : [];
  // The index is done, so that numbers are exact.
  await tab.view(file, container);
  return tab.filtered(file, container, text);
}

describe('the demo server and the program', () => {
  it('the first and last windows are equal', async () => {
    for (const name of LISTS) {
      for (const [fraction, dir] of [
        [0, 1],
        [1, -1],
      ] as const) {
        const answer = await same(async (tab) => {
          const { view } = await listOf(tab, name);
          const { records, end } = await window(tab, view.id, { fraction }, dir, 200);
          return { records: records.map(facts), end };
        });
        expect(answer.records, name).toHaveLength(200);
      }
    }
  });

  it('windows by number are equal', async () => {
    for (const number of [1, 1_000, RECORDS, 9_999]) {
      const records = await same(async (tab) => {
        const { view } = await listOf(tab, 'events');
        const { records } = await window(tab, view.id, { number }, 1, 5);
        return records.map(facts);
      });
      expect(records[0]?.number).toBe(Math.min(number, RECORDS));
    }
  });

  it('zoom into orders is equal', async () => {
    const container = async (tab: Tab, deeper: ValuePath) => {
      const file = await tab.open('orders');
      const view = await tab.view(file, [...(await ordersOf(tab, file)), ...deeper]);
      const { records, end } = await window(tab, view.id, { fraction: 0 }, 1, 200);
      return { kind: view.kind, count: view.records, texts: records.map(({ text }) => text), end };
    };
    const orders = await same((tab) => container(tab, []));
    expect(orders.count).toBe(RECORDS);
    const lines = await same((tab) => container(tab, [0, 'lines']));
    expect(lines.kind).toBe('list');
    expect(lines.texts.length).toBeGreaterThan(0);
  });

  it('an opened record is equal', async () => {
    const values: Record<Name, ValuePath> = { events: ['user'], users: ['flags'], orders: ['customer'] };
    for (const name of LISTS) {
      const texts = await same(async (tab) => {
        const { file, container, view } = await listOf(tab, name);
        const texts: string[] = [];
        for (let number = 1; number <= RECORDS; number += RECORDS / 20) {
          const [record] = (await window(tab, view.id, { number }, 1, 1)).records;
          if (!record) throw new Error(`No record ${number}`);
          const fields = { file, container, record: record.id };
          const opened = await tab.ask('record.get', fields);
          texts.push(textOf(opened));
          // A broken record has no values.
          if (record.valid === false) continue;
          const value = await tab.ask('record.get', { ...fields, path: values[name] });
          texts.push(textOf(value));
        }
        return texts;
      });
      expect(texts.length, name).toBeGreaterThanOrEqual(20);
    }
  });

  it('refusals have the same code', async () => {
    const code = (ask: (tab: Tab) => Promise<unknown>) =>
      same(async (tab) => {
        try {
          await ask(tab);
          return 'no refusal';
        } catch (error) {
          if (error instanceof Refused) return error.code;
          throw error;
        }
      });

    expect(await code((tab) => window(tab, 999_999, { fraction: 0 }, 1, 1))).toBe('not_open');
    expect(
      await code(async (tab) => {
        const { file, view } = await listOf(tab, 'events');
        const [first] = (await window(tab, view.id, { number: 1 }, 1, 1)).records;
        return tab.view(file, [first?.id ?? '', 'status']);
      }),
    ).toBe('container_gone');
    expect(
      await code(async (tab) => {
        const file = await tab.open('events');
        // No record starts inside the first line.
        return tab.ask('record.get', { file, container: [], record: '1' });
      }),
    ).toBe('bad_id');
    expect(await code((tab) => tab.ask('file.open', { path: '/no/such/file.jsonl' }))).toBe('not_found');
  });

  it('filtered windows are equal', async () => {
    for (const name of ['events', 'orders'] as const) {
      let found = 0;
      for (const text of CONDITIONS[name]) {
        for (const [fraction, dir] of [
          [0, 1],
          [1, -1],
        ] as const) {
          const answer = await same(async (tab) => {
            const view = await filteredList(tab, name, text);
            const { records, end } = await tab.window(view.id, { fraction }, dir, 50);
            return { records: records.map(facts), end };
          });
          found += answer.records.length;
        }
      }
      expect(found, `records found in ${name}`).toBeGreaterThan(100);
    }
  });

  it('the last count is equal', async () => {
    for (const name of ['events', 'orders'] as const) {
      let matching = 0;
      for (const text of CONDITIONS[name]) {
        const count = await same(async (tab) => {
          const view = await filteredList(tab, name, text);
          const { matched, total, broken } = await tab.counted(view.id);
          return { matched, total, broken };
        });
        expect(count.total, text).toBe(RECORDS);
        matching += count.matched;
      }
      expect(matching, `matches in ${name}`).toBeGreaterThan(100);
    }
  });

  it('refused filters have the same code and span', async () => {
    for (const text of ['level ==', '(a == 1', 'a matches /(/']) {
      const refused = await same(async (tab) => {
        const file = await tab.open('events');
        try {
          await tab.filtered(file, [], text);
        } catch (error) {
          if (error instanceof Refused) return { code: error.code, span: error.span };
          throw error;
        }
        return null;
      });
      expect(refused?.span, text).toBeDefined();
    }
  });

  it('an analysis is equal', async () => {
    const texts: [string, number][] = [
      ['', 0],
      ['lev', 3],
      ['level == ', 9],
      ['level == "err', 13],
      ['latency_ms > 500 and ', 21],
      ['user.', 5],
      ['not (level == "info")', 4],
      ['status in [500, ', 16],
      ['msg matches /a+/i', 17],
      ['level == ', 3],
    ];
    for (const [text, cursor] of texts) {
      const answer = await same(async (tab) => {
        const file = await tab.open('events');
        await tab.view(file, []);
        const { tokens, error, completions } = await tab.ask('analyze', {
          file,
          container: [],
          text,
          cursor,
        });
        return { tokens, error, labels: completions.map(({ label }) => label) };
      });
      expect(answer.tokens.length, text).toBeGreaterThanOrEqual(text ? 1 : 0);
    }
  });

  it('suggestions are of the same groups', async () => {
    const texts = await same(async (tab) => {
      const file = await tab.open('users');
      await tab.view(file, []);
      const { suggestions } = await tab.ask('profile.get', { file, container: [] });
      const of = (wanted: string) =>
        suggestions
          .filter(({ group }) => group === wanted)
          .map(({ text }) => text)
          .sort();
      return { values: of('values'), missing: of('missing') };
    });
    expect(texts.values.length).toBeGreaterThan(0);
    expect(texts.missing.length).toBeGreaterThan(0);
  });

  it('the history is equal', async () => {
    const history = (ask: (tab: Tab) => Promise<unknown>) =>
      same(async (tab) => {
        await ask(tab);
        return (await tab.ask('prefs.get', {})).history;
      });
    const use = (value: string) => (tab: Tab) => tab.ask('prefs.set', { key: 'historyUse', value });
    await history(async (tab) => {
      await tab.ask('prefs.set', { key: 'historyClear', value: {} });
      for (const text of ['a == 1', 'b == 2', 'c == 3', 'a == 1']) await use(text)(tab);
    });
    const starred = await history((tab) =>
      tab.ask('prefs.set', { key: 'historyStar', value: { text: 'b == 2', starred: true } }),
    );
    expect(starred).toContainEqual({ text: 'b == 2', starred: true });
    const cleared = await history((tab) => tab.ask('prefs.set', { key: 'historyClear', value: {} }));
    expect(cleared).toEqual([{ text: 'b == 2', starred: true }]);
  });

  it('a download has the name that the page suggests', async () => {
    const program = servers[1];
    if (!program?.openPath || !program.downloadName) throw new Error('unreachable');
    const folder = await mkdtemp(join(tmpdir(), 'bigjson-names-'));
    try {
      for (const name of ['events.log', 'a.b.jsonl', 'data', '.hidden', 'Data.NDJSON']) {
        const path = join(folder, name);
        await writeFile(path, '{"a":1}\n');
        const file = await program.openPath(path);
        const view = await program.tab.filtered(file, [], 'a == 1');
        const answer = await program.tab.ask('export', { view: view.id, format: 'jsonl' });
        if (!('download' in answer)) throw new Error('No download');
        const stored = await program.downloadName(answer.download);
        expect(stored, name).toBe(suggestedName(name, 'jsonl', true));
      }
    } finally {
      await rm(folder, { recursive: true, force: true });
    }
  });

  it('the profile has the same fields and types', async () => {
    const fields = await same(async (tab) => {
      const file = await tab.open('users');
      await tab.view(file, []);
      const { fields, whole } = await tab.ask('profile.get', { file, container: [] });
      expect(whole).toBe(true);
      return Object.fromEntries(
        fields.map(({ path, types }) => [path, types.map(({ type }) => type).sort()]),
      );
    });
    expect(Object.keys(fields)).toContain('flags.beta');
  });
});

// ------------------------------------------------- sessions and field indexes

/** The same on a pair of servers of its own: a session changes what is open for all. */
async function pair<T>(
  ask: (tab: Tab) => Promise<T>,
  { events, indexableFrom }: { events?: string; indexableFrom?: number } = {},
): Promise<T> {
  const own = [demo(indexableFrom === undefined ? {} : { indexableFrom }), await program(events)];
  try {
    // Both have the same files open, and a tab hears of nothing before its `hello`.
    const [ofDemo, ofProgram] = await Promise.all(
      own.map(async ({ tab }) => {
        await tab.ask('hello', {});
        for (const name of ['events', 'users', 'orders'] as const) await tab.open(name);
        return ask(tab);
      }),
    );
    expect(ofProgram).toEqual(ofDemo);
    return ofProgram as T;
  } finally {
    await Promise.all(own.map((server) => server.stop()));
  }
}

const refusalOf = async (request: Promise<unknown>): Promise<string> => {
  try {
    await request;
    return 'no refusal';
  } catch (error) {
    if (error instanceof Refused) return error.code;
    throw error;
  }
};

/** The servers give the same sample another file name. */
const nameOf = (path: string | null): string | null =>
  /(events|users|orders)[^\\/]*$/.exec(path ?? '')?.[1] ?? path;

/** A session without what is each server's own: its id and the folders of the files. */
const sessionFacts = (session: OpenSession | null) =>
  session && {
    name: session.name,
    missing: session.missing.map(({ name, why }) => ({ name: nameOf(name), why })),
    changed: session.changed,
    view: {
      active: nameOf(session.view.active),
      places: session.view.places.map(({ file, container, filter, fraction }) => ({
        ...{ file: nameOf(file), container, filter, fraction },
      })),
    },
  };

const fileFacts = (files: readonly OpenFile[]) =>
  files.map(({ name, kind, records, input }) => ({ name: nameOf(name), kind, records, input }));

describe('sessions and indexes', () => {
  it('a session goes round', async () => {
    const answer = await pair(async (tab) => {
      const seen: unknown[] = [];
      const events = ['files.updated', 'session.updated'];
      /** Asks for a session, and waits for its event. */
      const ask = async (request: () => Promise<{ session: OpenSession | null }>) => {
        const mark = tab.mark();
        const { session } = await request();
        const event = await tab.after(mark, 'session.updated', (message) => {
          return 'ev' in message && message.ev === 'session.updated';
        });
        // The next answer comes after everything that belongs to this one.
        const { files, session: now } = await tab.ask('hello', {});
        // Files that are not indexed yet have no number of records.
        for (const file of files) if (file.records === null) await tab.indexed(file.id, []);
        const { files: indexed } = await tab.ask('hello', {});
        seen.push({
          answer: sessionFacts(session),
          event: 'ev' in event && event.ev === 'session.updated' ? sessionFacts(event.session) : null,
          hello: sessionFacts(now ?? null),
          files: fileFacts(indexed),
          order: tab.order(mark, events).slice(0, 3),
        });
        return session;
      };
      const made = await ask(() => tab.ask('session.create', { name: 'work', files: 'current' }));
      const { files } = await tab.ask('hello', {});
      const [events_, users] = files;
      if (!made || !events_ || !users) throw new Error('No session, or no files');
      await tab.ask('session.save', {
        session: made.id,
        view: {
          active: users.path,
          places: [
            { file: users.path, container: [], fraction: 0.25 },
            { file: events_.path, container: [], filter: 'level == "error"', fraction: 0.5 },
          ],
        },
      });
      await ask(() => tab.ask('session.open', { session: null }));
      await ask(() => tab.ask('session.open', { session: made.id }));
      return seen as { files: unknown[]; order: string[]; answer: { view: { active: string } } | null }[];
    });
    expect(answer.map(({ files }) => files.length)).toEqual([3, 0, 3]);
    expect(answer[2]?.answer?.view.active).toMatch(/users/);
    for (const { order } of answer) expect(order).toEqual(['answer', 'files.updated', 'session.updated']);
  });

  it('refused names have the same code', async () => {
    const codes = await pair(async (tab) => {
      const create = (name: string) =>
        refusalOf(tab.ask('session.create', { name, files: 'none', force: true }));
      const codes: string[] = [];
      for (const name of ['a/b', 'a\\b', '', '   ', 'x'.repeat(65), 'a\nb']) codes.push(await create(name));
      codes.push(await create('there'), await create('there'), await create('THERE'));
      const { sessions } = await tab.ask('session.list', {});
      const session = sessions[0]?.id ?? '';
      codes.push(await create('second'));
      for (const name of ['a/b', '', 'second', 'There']) {
        codes.push(await refusalOf(tab.ask('session.rename', { session, name })));
      }
      codes.push(await refusalOf(tab.ask('session.duplicate', { session, name: 'second' })));
      codes.push(await refusalOf(tab.ask('session.open', { session: 'nobody-00000000' })));
      return codes;
    });
    expect(codes.slice(0, 3)).toEqual(['bad_name', 'bad_name', 'bad_name']);
    expect(codes.slice(6, 9)).toEqual(['no refusal', 'exists', 'exists']);
  });

  /** Paths, states and shares of the indexes on fields, once all of them `are` so. */
  async function indexesThat(tab: Tab, file: FileId, are: (indexes: ContainerIndexes) => boolean) {
    for (;;) {
      const mark = tab.mark();
      const now = await tab.ask('index.list', { file, container: [] });
      if (are(now)) return now.fields.map(({ path, state, share }) => ({ path, state, share }));
      await tab.after(mark, 'index.updated', (message) => 'ev' in message && message.ev === 'index.updated');
    }
  }
  const areReady = ({ fields }: ContainerIndexes) =>
    fields.length > 0 && fields.every(({ state }) => state === 'ready');

  /** On the one file here that is large enough for indexes on fields. */
  async function onLargeEvents<T>(ask: (tab: Tab, file: FileId) => Promise<T>): Promise<T> {
    const folder = await mkdtemp(join(tmpdir(), 'bigjson-large-'));
    try {
      const events = paddedEvents(folder);
      const run = async (tab: Tab) => {
        const file = await tab.open('events');
        // A tab hears of indexes only with a view.
        await tab.view(file, []);
        return ask(tab, file);
      };
      return await pair(run, { events, indexableFrom: 1 });
    } finally {
      await rm(folder, { recursive: true, force: true });
    }
  }

  it('an index goes round', async () => {
    const steps = await onLargeEvents(async (tab, file) => {
      const refused = async () => (await tab.ask('index.list', { file, container: [] })).refused ?? null;
      const create = (fields: string[]) => tab.ask('index.create', { file, container: [], fields });
      const steps: unknown[] = [
        await refused(),
        await refusalOf(create(['level'])),
        await refusalOf(tab.ask('index.rebuild', { file })),
      ];
      await tab.ask('session.create', { name: 'work', files: 'current' });
      steps.push(await refused(), await refusalOf(create(['level ==', 'ts'])));
      await create(['level', 'user.id']);
      steps.push(await indexesThat(tab, file, areReady));
      await tab.ask('index.rebuild', { file });
      // The views are gone with the old file.
      await tab.view(file, []);
      steps.push(await indexesThat(tab, file, areReady));
      await tab.ask('index.delete', { file, container: [], fields: ['level'] });
      steps.push(await indexesThat(tab, file, ({ fields }) => fields.length === 1));
      await tab.ask('index.delete', { file, container: [], fields: ['user.id'] });
      steps.push(await indexesThat(tab, file, ({ fields }) => fields.length === 0));
      return steps;
    });
    expect(steps.slice(0, 5)).toEqual(['session', 'no_session', 'no_session', null, 'index_refused']);
    expect(steps[5]).toEqual([
      { path: 'level', state: 'ready', share: 1 },
      { path: 'user.id', state: 'ready', share: 1 },
    ]);
  });

  it('filters agree with an index', async () => {
    const answers = new Map<Tab, number[]>();
    const counts = await onLargeEvents(async (tab, file) => {
      await tab.ask('session.create', { name: 'work', files: 'current' });
      const fields = ['level', 'latency_ms', 'status', 'msg', 'path', 'trace_id', 'tags', 'items'];
      await tab.ask('index.create', { file, container: [], fields });
      await indexesThat(tab, file, areReady);
      const counts = [];
      const shares: number[] = [];
      for (const text of CONDITIONS.events) {
        const view = await tab.filtered(file, [], text);
        const { matched, total, broken, fromIndex } = await tab.counted(view.id);
        const { records, end } = await tab.window(view.id, { fraction: 0 }, 1, 50);
        counts.push({ text, matched, total, broken, end, records: records.map(facts) });
        shares.push(fromIndex ?? 0);
      }
      answers.set(tab, shares);
      return counts;
    });
    // The last chunk is never kept, so this is not 1. The last filter reads no field.
    const helped = CONDITIONS.events.map((text) => !text.startsWith('$valid'));
    expect(answers.size).toBe(2);
    for (const shares of answers.values()) expect(shares.map((share) => share > 0.9)).toEqual(helped);
    // As without an index.
    for (const { text, ...count } of counts) {
      const { matched, total, broken } = await same(async (tab) => {
        const view = await filteredList(tab, 'events', text);
        const { matched, total, broken } = await tab.counted(view.id);
        return { matched, total, broken };
      });
      expect(count, text).toMatchObject({ matched, total, broken });
    }
    expect(counts.reduce((sum, { matched }) => sum + matched, 0)).toBeGreaterThan(100);
  });

  it('the history belongs to the session', async () => {
    const histories = await pair(async (tab) => {
      const histories: HistoryEntry[][] = [];
      const note = async () => histories.push((await tab.ask('prefs.get', {})).history);
      const use = (value: string) => tab.ask('prefs.set', { key: 'historyUse', value });
      const star = (text: string) =>
        tab.ask('prefs.set', { key: 'historyStar', value: { text, starred: true } });
      const create = async (name: string) =>
        (await tab.ask('session.create', { name, files: 'none', force: true })).session?.id ?? '';
      for (const text of ['a == 1', 'b == 2']) await use(text);
      await star('a == 1');
      await note();
      const first = await create('first');
      await note();
      await use('c == 3');
      await star('c == 3');
      await use('d == 4');
      await note();
      await create('second');
      await note();
      await use('e == 5');
      await note();
      await tab.ask('session.open', { session: first });
      await note();
      await tab.ask('session.open', { session: null });
      await note();
      return histories.map((history) => history.map(({ text, starred }) => `${starred ? '*' : ''}${text}`));
    });
    expect(histories).toEqual([
      ['b == 2', '*a == 1'],
      ['*a == 1'],
      ['d == 4', '*c == 3', '*a == 1'],
      ['*c == 3', '*a == 1'],
      ['e == 5', '*c == 3', '*a == 1'],
      ['d == 4', '*c == 3', '*a == 1'],
      ['b == 2', '*a == 1'],
    ]);
  });
});
