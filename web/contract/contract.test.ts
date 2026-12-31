// The same requests to the demo server and to the real program, on files that
// hold the same data. The tests of the page run against the demo server, so where
// the two differ, the page is tested against the wrong thing.
//
// A refusal is compared with its sentence, not only its code.
//
// Not compared are ids, `at` and `bytes`: the demo gives every record the same
// room in a file that does not exist.
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import { suggestedName } from '../src/paths.ts';
import type {
  ContainerIndexes,
  ContainerPath,
  FileId,
  HistoryEntry,
  OpenFile,
  OpenSession,
  RecordGetAnswer,
  StageChange,
  ValuePath,
  ViewRecord,
  WindowFrom,
} from '../src/protocol/index.ts';
import * as filters from '../src/texts/filters.ts';
import * as sessions from '../src/texts/sessions.ts';
import * as terminal from '../src/texts/terminal.ts';
import {
  demo,
  type Name,
  ODD_SESSIONS,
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

/** A code and its sentence. `null`: it was not refused. */
type Refusal = { code: string; message: string } | null;
const wordsOf = ({ code, message }: Refused) => ({ code, message });
const refusalOf = async (request: Promise<unknown>): Promise<Refusal> => {
  try {
    await request;
    return null;
  } catch (error) {
    if (error instanceof Refused) return wordsOf(error);
    throw error;
  }
};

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

  it('refused filters have the same sentence and span', async () => {
    for (const text of ['level ==', '(a == 1', 'a matches /(/']) {
      const refused = await same(async (tab) => {
        const file = await tab.open('events');
        try {
          await tab.filtered(file, [], text);
        } catch (error) {
          if (error instanceof Refused) return { ...wordsOf(error), span: error.span };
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

  it('each sentence about a filter is equal', async () => {
    const texts = [
      ...['', ' or a', '"a', '"\\q"', 'a matches /a', 'a matches /(/', 'a matches /a/q', '#', '(a', 'a)'],
      ...['a cntains 1', 'a zzzzzz 1', 'a == 1 b', 'a == 1 "b"', 'a contains /b/', 'a matches "b"'],
      ...['a is', 'a is not', 'a is numbr', 'a is zzzzzz', 'a in 5', 'a in [b]', 'a == 2026-13-01'],
      ...['$foo', 'a ==', 'lenn(a)', 'zzzzzz(a)', 'len(a, b)', 'exists(5)', 'a.', 'a[b]'],
      '('.repeat(201),
    ];
    const errors = await same(async (tab) => {
      const file = await tab.open('events');
      const errors = [];
      for (const text of texts) {
        errors.push((await tab.ask('analyze', { file, container: [], text, cursor: 0 })).error);
      }
      return errors;
    });
    // Without the empty text, which is no mistake. Two have the same mistake each.
    const sentences = errors.flatMap((error) => (error ? [error.message] : []));
    expect(sentences).toHaveLength(texts.length - 1);
    expect(new Set(sentences).size).toBeGreaterThan(25);
  });

  it('what explains an offer is equal', async () => {
    const texts = ['', '$', 'level ', 'latency_ms ', '$raw ', '$valid == ', 'level == 1 a', 'level == 1 o'];
    const explained = await same(async (tab) => {
      const file = await tab.open('events');
      await tab.view(file, []);
      const all = [];
      // One after the other: a newer one ends an older one.
      for (const text of texts) {
        all.push(await tab.ask('analyze', { file, container: [], text, cursor: text.length }));
      }
      const orders = await tab.open('orders');
      await tab.view(orders, []);
      all.push(await tab.ask('analyze', { file: orders, container: [], text: '$k', cursor: 2 }));
      // Of a field it has a share too, and of its values nothing else.
      return all.flatMap(({ completions }) =>
        completions
          .filter(({ kind, label }) => kind !== 'field' && (kind !== 'value' || /^(true|false)$/.test(label)))
          .map(({ label, detail }) => ({ label, detail })),
      );
    });
    expect(new Set(explained.map(({ detail }) => detail)).size).toBeGreaterThanOrEqual(28);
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
  { events, options = {} }: { events?: string; options?: DemoOptions } = {},
): Promise<T> {
  const own = [demo(options), await program(events)];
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

  it('refused names have the same sentence', async () => {
    const codes = await pair(async (tab) => {
      const create = (name: string) =>
        refusalOf(tab.ask('session.create', { name, files: 'none', force: true }));
      const codes: Refusal[] = [];
      for (const name of ['a/b', 'a\\b', '', '   ', 'x'.repeat(65), 'a\nb']) codes.push(await create(name));
      codes.push(
        await create('there'),
        await create('there'),
        await create('THERE'),
        await create(' There '),
      );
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
    const badName = { code: 'bad_name', message: sessions.nameLength(64) };
    expect(codes.slice(0, 3)).toEqual([badName, badName, badName]);
    expect(codes.slice(6, 10)).toEqual([
      null,
      { code: 'exists', message: sessions.nameTaken('there') },
      { code: 'exists', message: sessions.nameTaken('THERE') },
      { code: 'exists', message: sessions.nameTaken('There') },
    ]);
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
  async function onLargeEvents<T>(
    ask: (tab: Tab, file: FileId) => Promise<T>,
    options: DemoOptions = {},
  ): Promise<T> {
    const folder = await mkdtemp(join(tmpdir(), 'bigjson-large-'));
    try {
      const events = paddedEvents(folder);
      const run = async (tab: Tab) => {
        const file = await tab.open('events');
        // A tab hears of indexes only with a view.
        await tab.view(file, []);
        return ask(tab, file);
      };
      return await pair(run, { events, options: { ...options, indexableFrom: 1 } });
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
    const noSession = { code: 'no_session', message: sessions.noneOpen };
    const noField = { code: 'index_refused', message: filters.expectedFieldPath };
    expect(steps.slice(0, 5)).toEqual(['session', noSession, noSession, null, noField]);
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

  /** What a page gets that asks for something wrong: one request for each reason. */
  it('every refusal has the same words', async () => {
    const LARGE = `"${'x'.repeat(17 * 1024 * 1024)}"`;
    const large: SampleFile = {
      ...{ dir: '/large/', name: 'large.jsonl', kind: 'jsonl', sizeLabel: '' },
      content: { count: 1, recordBytes: LARGE.length + 1, make: () => ({ text: LARGE, valid: true }) },
    };
    const folder = await mkdtemp(join(tmpdir(), 'bigjson-refusals-'));
    await writeFile(join(folder, large.name), `${LARGE}\n`);
    const own = [demo({ sessions: ODD_SESSIONS ?? [] }, [large]), await program()];
    try {
      const paths = [`${large.dir}${large.name}`, join(folder, large.name)];
      const [ofDemo, ofProgram] = await Promise.all(
        own.map((server, at) => refusalsOf(server, paths[at] ?? '')),
      );
      // Some systems, such as macOS, take no notice of a slash after the name of a file. There
      // the program finds the file, and says what it is.
      const isSlashIgnored = await realpath(`${paths[1]}/`).then(
        () => true,
        () => false,
      );
      const expected = {
        ...ofDemo,
        ...(isSlashIgnored && {
          'a file with a slash as a folder': { code: 'not_found', message: '<file>/ is not a folder' },
        }),
      };
      expect(ofProgram).toEqual(expected);
      const codes = Object.entries(ofProgram ?? {}).map(([what, refusal]) => `${what}: ${refusal?.code}`);
      expect(codes).toEqual(REFUSALS);
    } finally {
      await Promise.all(own.map((server) => server.stop()));
      await rm(folder, { recursive: true, force: true });
    }
  });

  it('every refusal of a large file has the same words', async () => {
    const refused = await onLargeEvents(
      async (tab, file) => {
        const { id: view } = await tab.view(file, []);
        const [first] = (await window(tab, view, { number: 1 }, 1, 1)).records;
        const create = (fields: string[], container: ContainerPath = []) =>
          refusalOf(tab.ask('index.create', { file, container, fields }));
        // The program needs much longer for a query on 300 MiB than for the next two messages.
        const query = '$.map(r => ({ a: r.msg, b: r.items, c: r.user }))';
        const stopped = refusalOf(tab.ask('export', { view, format: 'jsonl', query }));
        const target = tab.lastId();
        const running = await refusalOf(tab.ask('session.create', { name: 'next', files: 'none' }));
        await tab.ask('cancel', { target });
        const refused = {
          running,
          stopped: await stopped,
          withoutSession: await create(['level']),
          inside: await create(['id'], [first?.id ?? '', 'user']),
        };
        await tab.ask('session.create', { name: 'work', files: 'current' });
        const many = Array.from({ length: 17 }, (_, n) => `f${n}`);
        return { ...refused, noField: await create(['level ==']), tooMany: await create(many) };
        // The demo does not know that one of its exports runs: an option says it.
      },
      { exporting: true },
    );
    expect(Object.values(refused).map((one) => one?.code)).toEqual([
      ...['busy', 'cancelled', 'no_session', 'index_refused', 'index_refused', 'index_refused'],
    ]);
  });
});

/**
 * What is asked for in `refusalsOf`, and the code of the answer. A code that is missing here is
 * one that the demo never gives (`no_permission`, `encoding`, `read_failed`, …) or one of the
 * changes and saves of phase 3.
 */
const REFUSALS = [
  'a path that is not there: not_found',
  'a folder as a file: is_folder',
  'a folder with a slash: is_folder',
  'a folder that is not there: not_found',
  'a folder with a slash that is not there: not_found',
  'a file as a folder: not_found',
  'a file with a slash as a folder: not_found',
  'the first folder as a file: is_folder',
  'a file that is not open: not_open',
  'a file to show that is not open: not_open',
  'a view that is not open: not_open',
  'a record that is gone: bad_id',
  'a place that is gone: bad_id',
  'a value that is gone: bad_id',
  'a list that is gone: container_gone',
  'a value that is too large to copy: too_large',
  'a filter: filter',
  'a filter with a word that is close: filter',
  'a filter that is too long: filter',
  'a pattern: regex',
  'a flag of a pattern: regex',
  'too many patterns: regex',
  'too many patterns in a chain: regex',
  'a query: query',
  'a query without columns: query',
  'a query that is too long: query',
  'a value for what is missing: bad_request',
  'a full history of filters: filter',
  'a full history of queries: query',
  'a target that exists: exists',
  'the source as target: write_failed',
  'an index of a small file: index_refused',
  'an index inside a line: index_refused',
  'a stage without a filter: filter',
  'a stage that is gone: stage_refused',
  'a stage of a list that is gone: container_gone',
  'a stage that is there: stage_refused',
  'the name of a stage: bad_name',
  'too many stages: stage_refused',
  'a chain that is too deep: stage_refused',
  'a chain that is too long: filter',
  'a chain that is too long for a filter: filter',
  'stages that are too long: stage_refused',
  'no session to save: no_session',
  'no session to mend: no_session',
  'a request without a field: bad_request',
  'a request without a name: bad_request',
  'a field with a wrong value: bad_request',
  'a preference that is not there: bad_request',
  'a session with a bad name: bad_name',
  'a session that is there: exists',
  'a session that is not there: not_found',
  'a session that is open: busy',
  'a file that is not missing: not_found',
  'a move of two files: bad_request',
  'a session that is open elsewhere: session_busy',
  'a session that is damaged: session_damaged',
];

/** Asks for all of `REFUSALS`, in their order. `large` is a file with one large record. */
async function refusalsOf(server: Server, large: string): Promise<Record<string, Refusal>> {
  const { tab } = server;
  const places = await server.places();
  const found: Record<string, Refusal> = {};
  /** Notes a refusal, with the names of this server taken out. */
  const note = async (what: string, request: Promise<unknown>, own: Record<string, string> = {}) => {
    const refusal = await refusalOf(request);
    let message = refusal?.message ?? '';
    for (const [name, value] of Object.entries(own)) message = message.replaceAll(value, `<${name}>`);
    found[what] = refusal && { ...refusal, message };
  };
  /** The same for a message that cannot be read: the reason is that of a library. */
  const noteUnread = async (what: string, request: Promise<unknown>) => {
    await note(what, request);
    const envelope = terminal.messageUnreadable('');
    const refusal = found[what];
    if (refusal?.message.startsWith(envelope)) found[what] = { ...refusal, message: envelope };
  };
  await tab.ask('hello', {});
  const file = await tab.open('events');
  const { id: view } = await tab.view(file, []);
  const [first] = (await window(tab, view, { number: 1 }, 1, 1)).records;
  const record = { file, container: [], record: first?.id ?? '' };
  const spec = (text: string, within: string[] = []) =>
    tab.ask('view.open', {
      ...{ file, container: [] },
      spec: { mode: 'filter', text, ...(within.length > 0 && { within: within.map((text) => ({ text })) }) },
    });
  const exported = (fields: object) => tab.ask('export', { view, format: 'jsonl', ...fields });

  await note('a path that is not there', tab.ask('file.open', { path: '/no/such/file.jsonl' }));
  await note('a folder as a file', tab.ask('file.open', { path: places.folder }), { folder: places.folder });
  await note('a folder with a slash', tab.ask('file.open', { path: `${places.folder}/` }), {
    folder: places.folder,
  });
  await note('a folder that is not there', tab.ask('fs.list', { path: '/no/such', all: false }));
  await note(
    'a folder with a slash that is not there',
    tab.ask('fs.list', { path: '/no/such/', all: false }),
  );
  await note('a file as a folder', tab.ask('fs.list', { path: places.file, all: false }), {
    file: places.file,
  });
  await note('a file with a slash as a folder', tab.ask('fs.list', { path: `${places.file}/`, all: false }), {
    file: places.file,
  });
  await note('the first folder as a file', tab.ask('file.open', { path: '/' }));
  await note('a file that is not open', tab.ask('view.open', { file: 999_999, container: [], spec: null }));
  await note('a file to show that is not open', tab.ask('file.show', { file: 999_999 }));
  await note('a view that is not open', window(tab, 999_999, { fraction: 0 }, 1, 1));

  // No record starts inside the first line.
  await note('a record that is gone', tab.ask('record.get', { ...record, record: '2' }));
  await note('a place that is gone', window(tab, view, { id: '2' }, 1, 1));
  // With signs that a sentence cannot show as they are.
  const ODD_NAME = 'a "b\\c"\u202e\t\n\0\u001b\u00a0e\u0301\u3164 é😀\'';
  await note('a value that is gone', tab.ask('record.get', { ...record, path: ['user', ODD_NAME, 3] }), {
    id: `${record.record} →`,
  });
  await note('a list that is gone', tab.view(file, [record.record, 'status']));
  const one = (await server.openPath?.(large)) ?? 0;
  await note(
    'a value that is too large to copy',
    tab.ask('record.get', { file: one, container: [], record: '0', full: true }),
  );
  await tab.ask('file.close', { file: one });

  const patterns = (count: number) => Array(count).fill('/a/').join(' or ');
  const text = (bytes: number) => `"${'x'.repeat(bytes - 2)}"`;
  const MIB = 1024 * 1024;
  await note('a filter', spec('level =='));
  await note('a filter with a word that is close', spec('lenn(level) == 1'));
  await note('a filter that is too long', spec(text(MIB + 1)));
  await note('a pattern', spec('level matches /(/'));
  await note('a flag of a pattern', spec('level matches /a/q'));
  await note('too many patterns', spec(patterns(101)));
  await note('too many patterns in a chain', spec(patterns(60), [patterns(60)]));
  await note('a query', exported({ query: '$.map(r => ' }));
  await note('a query without columns', exported({ format: 'csv', query: '$.map(r => r.level)' }));
  await note('a query that is too long', exported({ query: `$.map(r => ${text(MIB)})` }));
  await note(
    'a value for what is missing',
    exported({ format: 'csv', query: '$.map(r => ({a: r.a}))', missing: { value: 'abc' } }),
  );
  /** Uses and stars texts until there is no room for one more. */
  const fill = async (use: 'historyUse' | 'queryUse', star: 'historyStar' | 'queryStar', make: Make) => {
    for (let n = 0; n < 40; n++) {
      const value = make(n);
      await tab.ask('prefs.set', { key: use, value });
      await tab.ask('prefs.set', { key: star, value: { text: value, starred: true } });
    }
  };
  type Make = (n: number) => string;
  await note(
    'a full history of filters',
    fill('historyUse', 'historyStar', (n) => `${n} == ${text(900_000)}`),
  );
  await note(
    'a full history of queries',
    fill('queryUse', 'queryStar', (n) => `$.map(r => ${n} + ${text(200_000)})`),
  );

  const target = join(places.folder, 'out.jsonl');
  await exported({ path: target });
  await note('a target that exists', exported({ path: target }));
  const { files } = await tab.ask('hello', {});
  const source = files.find(({ id }) => id === file);
  await note('the source as target', exported({ path: source?.path, overwrite: true }), {
    source: source?.name ?? '',
  });
  const index = (container: ContainerPath) => tab.ask('index.create', { file, container, fields: ['id'] });
  await note('an index of a small file', index([]));
  await note('an index inside a line', index([record.record, 'user']));

  const change = (change: StageChange) => tab.ask('stages.change', { file, container: [], change });
  const add = async (text: string) => (await change({ kind: 'add', text })).stage ?? 0;
  await note('a stage without a filter', add(' '));
  await note('a stage that is gone', change({ kind: 'delete', stage: 999 }));
  await note(
    'a stage of a list that is gone',
    tab.ask('stages.change', {
      ...{ file, container: [record.record, 'status'] },
      change: { kind: 'add', text: 'a == 1' },
    }),
  );
  await add('a == 1');
  const stage = await add('a == 2');
  await note('a stage that is there', change({ kind: 'edit', stage, text: 'a == 1' }));
  await note('the name of a stage', change({ kind: 'rename', stage, name: 'x'.repeat(65) }));
  await note(
    'too many stages',
    (async () => {
      for (let n = 0; n <= 500; n++) await add(`b == ${n}`);
    })(),
  );
  const chain = (texts: string[]) => tab.ask('stages.text', { within: texts.map((text) => ({ text })) });
  await note('a chain that is too deep', chain(Array(21).fill('a == 1')));
  await note('a chain that is too long', chain([text(600_000), text(600_000)]));
  await note(
    'a chain that is too long for a filter',
    tab.ask('stages.text', { within: [{ text: `a == 1 or ${text(600_000)}`, rest: true }] }),
  );
  await tab.ask('stages.change', { file, container: [], change: { kind: 'delete', stage } });
  await change({ kind: 'edit', stage: 1, text: text(600_000) });
  await note('stages that are too long', add(text(600_001)));

  await note('no session to save', tab.ask('session.save', { view: { active: null, places: [] } }));
  await note('no session to mend', tab.ask('session.mend', { files: [], how: 'open' }));
  await noteUnread('a request without a field', tab.ask('session.open', {} as never));
  await noteUnread('a request without a name', tab.ask(undefined as never, {} as never));
  await noteUnread('a field with a wrong value', window(tab, view, { fraction: 0 }, 5 as never, 1));
  await noteUnread('a preference that is not there', tab.ask('prefs.set', { key: 'foo', value: 1 } as never));

  // What makes sessions comes last: it changes what is open.
  const odd = await server.oddSessions();
  const create = (name: string) => tab.ask('session.create', { name, files: 'none', force: true });
  await note('a session with a bad name', create('a/b'));
  const { session } = await create('there');
  await note('a session that is there', create('THERE'));
  await note('a session that is not there', tab.ask('session.open', { session: 'nobody-00000000' }));
  await note('a session that is open', tab.ask('session.delete', { session: session?.id ?? '' }));
  const mend = (files: string[]) => tab.ask('session.mend', { files, how: 'move', path: '/c.jsonl' });
  await note('a file that is not missing', mend(['/a.jsonl']));
  // The reason is ours, so it is compared too.
  await note('a move of two files', mend(['/a.jsonl', '/b.jsonl']));
  const open = (session: string) => tab.ask('session.open', { session, force: true });
  await note('a session that is open elsewhere', open(odd.elsewhere));
  await note('a session that is damaged', open(odd.damaged), { id: odd.damaged });
  return found;
}
