// The same requests to the demo server and to the real program, on files that
// hold the same data. The tests of the page run against the demo server, so where
// the two differ, the page is tested against the wrong thing.
//
// Not compared are ids, `at` and `bytes`: the demo gives every record the same
// room in a file that does not exist.
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type {
  ContainerPath,
  FileId,
  RecordGetAnswer,
  ValuePath,
  ViewRecord,
  WindowFrom,
} from '../src/protocol/index.ts';
import { demo, type Name, program, RECORDS, Refused, type Server, type Tab } from './servers.ts';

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
