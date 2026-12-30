// The demo server and the program over many files: their counts, their fields, and one export.
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { FileCount, FileId, ViewSpec } from '../src/protocol/index.ts';
import * as terminal from '../src/texts/terminal.ts';
import { demo, type Name, program, RECORDS, Refused, type Server, type Tab } from './servers.ts';

/**
 * What the program does not answer yet. When it does, `the program does not know these yet` fails:
 * take the name out here, and the tests of it run.
 */
const NOT_YET: readonly ('tally' | 'profile' | 'analyze' | 'export')[] = [
  'tally',
  'profile',
  'analyze',
  'export',
];
const on = (what: (typeof NOT_YET)[number]) => it.skipIf(NOT_YET.includes(what));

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

const NAMES: readonly Name[] = ['events', 'orders', 'users'];
const openAll = async (tab: Tab): Promise<FileId[]> => {
  const files: FileId[] = [];
  for (const name of NAMES) files.push(await tab.open(name));
  return files;
};
const filter = (text: string): ViewSpec => ({ mode: 'filter', text });
const codeOf = async (request: Promise<unknown>): Promise<string | null> => {
  try {
    await request;
    return null;
  } catch (error) {
    if (error instanceof Refused) return error.code;
    throw error;
  }
};

/** The last count of each file, in the order of the files. The sizes are those of other files. */
async function talliedOf(tab: Tab, files: FileId[], spec: ViewSpec) {
  const mark = tab.mark();
  const { tally } = await tab.ask('tally.open', { files: files.map((file) => ({ file })), spec });
  const last = new Map<FileId, FileCount>();
  await tab.after(mark, 'the end of the tally', (message) => {
    if (!('ev' in message) || message.ev !== 'tally.counts' || message.tally !== tally) return false;
    for (const count of message.counts) last.set(count.file, count);
    return message.done;
  });
  return files.map((file) => {
    const { matched, checked, done, failed = false, bytes } = last.get(file) as FileCount;
    return { matched, checked, done, failed, hasBytes: bytes > 0 };
  });
}

describe('many files', () => {
  it('the program does not know these yet', async () => {
    const { tab } = servers[1] as Server;
    const [events = 0, , users = 0] = await openAll(tab);
    const [view, second] = [await tab.view(events, []), await tab.view(users, [])];
    const messages: Record<(typeof NOT_YET)[number], () => Promise<unknown>> = {
      tally: () => tab.ask('tally.open', { files: [{ file: events }], spec: filter('level == "error"') }),
      profile: () => tab.ask('profile.get', { file: events, container: [], more: [users] }),
      analyze: () => tab.ask('analyze', { file: events, container: [], more: [users], text: '', cursor: 0 }),
      export: () => tab.ask('export', { view: view.id, more: [second.id], format: 'jsonl' }),
    };
    for (const name of NOT_YET) {
      const refused = await messages[name]().catch((error: Refused) => error);
      expect(refused, name).toMatchObject({ code: 'internal', message: terminal.notYet });
    }
  });

  on('tally')('a tally is equal', async () => {
    for (const text of ['level == "error"', '$line > 1990', 'exists(user) or exists(email)', 'n == 1']) {
      const counts = await same(async (tab) => talliedOf(tab, await openAll(tab), filter(text)));
      expect(counts.map(({ checked }) => checked)).toEqual([RECORDS, 0, RECORDS]);
      expect(counts.map(({ failed }) => failed)).toEqual([false, true, false]);
    }
  });

  on('tally')('a tally with a search is equal', async () => {
    for (const [search, text] of [
      ['ERROR', ''],
      ['a', 'level == "info" or missing(level)'],
    ] as const) {
      const spec: ViewSpec = { mode: 'filter', text, within: [{ text: search, search: true }] };
      const counts = await same(async (tab) => talliedOf(tab, await openAll(tab), spec));
      expect(counts[0]?.matched).toBeGreaterThan(0);
    }
  });

  on('tally')('the refusals of a tally are equal', async () => {
    const refusals = await same(async (tab) => {
      const files = (await openAll(tab)).map((file) => ({ file }));
      const many = Array.from({ length: 501 }, () => ({ file: files[0]?.file ?? 0 }));
      return [
        await codeOf(tab.ask('tally.open', { files, spec: filter('level ==') })),
        await codeOf(tab.ask('tally.open', { files, spec: filter('  ') })),
        await codeOf(tab.ask('tally.open', { files: many, spec: filter('level == "error"') })),
        await codeOf(tab.ask('tally.close', { tally: 0 })),
      ];
    });
    expect(refusals).toEqual(['filter', 'bad_request', 'bad_request', null]);
  });

  on('profile')('the fields of several files are equal', async () => {
    const fields = await same(async (tab) => {
      const [events = 0, , users = 0] = await openAll(tab);
      const profile = await tab.ask('profile.get', { file: events, container: [], more: [users] });
      // The samples are not the same records, so a rare field can be in one of them alone.
      return profile.fields.filter(({ presence }) => presence > 0.05).map(({ path }) => path);
    });
    expect(fields).toContain('level');
    expect(fields).toContain('email');
  });

  on('analyze')('the fields that are offered for several files are equal', async () => {
    const offered = await same(async (tab) => {
      const [events = 0, , users = 0] = await openAll(tab);
      const fields = { file: events, container: [], more: [users] };
      const labels: string[] = [];
      for (const text of ['lev', 'ema', 'level == "er']) {
        const { completions } = await tab.ask('analyze', { ...fields, text, cursor: text.length });
        labels.push(...completions.slice(0, 1).map(({ label }) => label));
      }
      return labels;
    });
    expect(offered).toEqual(['level', 'email', '"error"']);
  });

  on('export')('an export of several views is equal', async () => {
    const answers = await same(async (tab) => {
      const [events = 0, , users = 0] = await openAll(tab);
      const first = await tab.filtered(events, [], 'level == "error"');
      const second = await tab.view(users, []);
      const views = { view: first.id, more: [second.id] };
      const counts: unknown[] = [];
      for (const format of ['jsonl', 'json', 'csv', 'tsv'] as const) {
        const { records, skipped, failed } = await tab.ask('export', { ...views, format });
        counts.push({ records, skipped, failed });
      }
      return [
        ...counts,
        await codeOf(tab.ask('export', { view: first.id, more: [first.id], format: 'jsonl' })),
        await codeOf(tab.ask('export', { view: first.id, more: [999_999], format: 'jsonl' })),
      ];
    });
    expect(answers.slice(4)).toEqual(['bad_request', 'not_open']);
  });
});
