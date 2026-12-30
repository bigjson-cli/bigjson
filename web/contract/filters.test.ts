// Filters as trees and the search of the page: the demo server and the program say the same.
import { readFileSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { generate } from '../e2e/program.ts';
import type { SampleFile } from '../src/demo/data.ts';
import type { StageFilter } from '../src/protocol/index.ts';
import { randomFilter, randomFrom, randomSearch } from '../test/queries/filters.ts';
import { fileOf } from '../test/view.ts';
import { demo, program, RECORDS, Refused, type Server, type Tab } from './servers.ts';

/** Records in which the escapes of JSON count, and some that are none. */
const ODD = [
  ...[String.raw`{"a":"caf\u00e9 \ud83d\ude00!","b":"x\ny"}`, '{"a":"CAFÉ 😀!","b":"x y"}'],
  ...[String.raw`{"a":"\ud83dx","b":"\/x/"}`, String.raw`{"a":"C:\\new","b":"say \"hi\""}`],
  ...[String.raw`"a\nb"`, '{"a":"straße","b":"SS ſ K"}', '[1234, null, true]', '{}'],
];
const BROKEN = String.raw`{"a":"\u12 \q\n\U`;

let folder = '';
let servers: Server[] = [];
/** The numbers of the two files in each server: the generated events, and the odd records. */
let ids: { events: number; odd: number }[] = [];

function oddFile(path: string): SampleFile {
  const file = fileOf([...ODD, BROKEN]);
  if (Array.isArray(file.content)) throw new Error('it has lines');
  const { make } = file.content;
  const broken = { text: BROKEN, valid: false, reason: 'escape that JSON does not allow' } as const;
  return {
    ...{ ...file, dir: `${folder}/`, name: path.slice(folder.length + 1) },
    content: { ...file.content, make: (at) => (at === ODD.length ? broken : make(at)) },
  };
}

beforeAll(async () => {
  folder = await mkdtemp(join(tmpdir(), 'bigjson-filters-'));
  const path = join(folder, 'odd.jsonl');
  await writeFile(path, `${[...ODD, BROKEN].join('\n')}\n`);
  servers = [demo({}, [oddFile(path)]), await program()];
  ids = await Promise.all(
    servers.map(async ({ tab, openPath }) => {
      const events = await tab.open('events');
      const { files } = await tab.ask('hello', {});
      const odd = files.find((file) => file.path === path)?.id ?? (await openPath?.(path));
      if (odd === undefined) throw new Error('the odd records are not open');
      return { events, odd };
    }),
  );
});
afterAll(async () => {
  await Promise.all(servers.map((server) => server.stop()));
  await rm(folder, { recursive: true, force: true });
});

/** Runs the same requests against both, and checks that they answer the same. */
async function same<T>(ask: (tab: Tab, file: { events: number; odd: number }) => Promise<T>): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(
    servers.map(({ tab }, at) => ask(tab, ids[at] as { events: number; odd: number })),
  );
  expect(ofProgram).toEqual(ofDemo);
  return ofProgram as T;
}

/** What a view on a file has. The time that a count took is its own. */
async function look(tab: Tab, file: number, text: string, within: StageFilter[]) {
  const { view } = await tab.ask('view.open', {
    file,
    container: [],
    spec: { mode: 'filter', text, within },
  });
  const { matched, checked, broken, skipped } = await tab.counted(view.id);
  const { records, end } = await tab.window(view.id, { fraction: 0 }, 1, 50);
  await tab.ask('view.close', { view: view.id });
  const numbers = records.map(({ number }) => number);
  return { numbers, end, matched, checked, broken, skipped, highlights: view.highlights };
}

it('a file says what it holds', async () => {
  const { holds } = await same(async (tab, { odd }) => {
    await tab.open('orders');
    const { files } = await tab.ask('hello', {});
    const [, extension] = /\.(\w+)$/.exec(files.find(({ id }) => id === odd)?.name ?? '') ?? [];
    return { extension, holds: files.map(({ holds }) => holds).toSorted() };
  });
  expect(new Set(holds)).toEqual(new Set(['list', 'object']));
});

describe('the tree of a filter', () => {
  it('10,000 random filters have the same', { timeout: 180_000 }, async () => {
    const random = randomFrom(Number(process.env.BIGJSON_SEED ?? 20_261_230));
    const texts = Array.from({ length: 10_000 }, () => randomFilter(random));
    texts.push(String.raw`a in ["\ud83d\ud83d\ude00", "x\ude00"]`);
    let trees = 0;
    await same(async (tab, { odd }) => {
      const answers = [];
      for (const text of texts) {
        // One after the other: a newer one ends the older ones of its tab.
        const answer = await tab.ask('analyze', { file: odd, container: [], text, cursor: 0, tree: true });
        const { tree, error } = answer;
        answers.push({ text, tree, error });
      }
      trees = answers.filter(({ tree }) => tree).length;
      return answers;
    });
    expect(trees).toBeGreaterThan(9_000);
  });
});

describe('the search', () => {
  it('200 random searches have the same records and marks', { timeout: 180_000 }, async () => {
    const random = randomFrom(Number(process.env.BIGJSON_SEED ?? 20_261_230));
    const lines = readFileSync(generate('events.jsonl', { records: RECORDS }), 'utf8').split('\n');
    const filters = ['', '', 'level == "error"', 'latency_ms > 100 and "a"', 'not $valid'];
    let found = 0;
    for (let at = 0; at < 200; at++) {
      const isOdd = at % 2 === 1;
      const text = randomSearch(random, isOdd ? [...ODD, BROKEN] : lines);
      const filter = filters[at % filters.length] as string;
      if (text.trim() === '') continue;
      const { matched } = await same(async (tab, { events, odd }) => ({
        text,
        ...(await look(tab, isOdd ? odd : events, filter, [{ text, search: true }])),
      }));
      if (matched > 0) found += 1;
    }
    expect(found).toBeGreaterThan(80);
  });

  it('the escapes, the blanks and the refusals are read in the same way', async () => {
    for (const text of [
      ...['é 😀', 'É 😀', 'X\nY', '\ufffdx', '/x/', 'c:\\NEW', 'say "HI"', '"a\nb"', '\\u12 q\n\\u', 'ss'],
      ...['STRASSE', 'k', 's', '\\u00E9', '  ', ' x', 'a.c'],
      // Digits: letters have two cases, and the program refuses so many of them for their size.
      '7'.repeat(256 * 1024),
    ]) {
      const within = [{ text, search: true }];
      if (text.trim() === '') {
        const spec = { mode: 'filter', text: '', within } as const;
        // Blanks alone are no search: nothing is counted.
        const { numbers, highlights } = await same(async (tab, { odd }) => {
          const { view } = await tab.ask('view.open', { file: odd, container: [], spec });
          const { records } = await tab.window(view.id, { fraction: 0 }, 1, 50);
          // The places are those of a made-up file in the demo.
          return { numbers: records.map(({ number }) => number), highlights: view.highlights };
        });
        expect([numbers.length, highlights]).toEqual([ODD.length + 1, undefined]);
      } else await same(async (tab, { odd }) => ({ text, ...(await look(tab, odd, '', within)) }));
    }
    const refused = async (tab: Tab, file: number, within: StageFilter[]) => {
      const spec = { mode: 'filter', text: '', within } as const;
      const error = await tab.ask('view.open', { file, container: [], spec }).catch((error) => error);
      if (!(error instanceof Refused)) throw new Error('it was not refused');
      const { code, message, span } = error;
      return { code, message, span };
    };
    const tooLong = { text: 'x'.repeat(256 * 1024 + 1), search: true };
    for (const within of [
      [tooLong],
      [{ text: '.'.repeat(128 * 1024 + 1), search: true }],
      [{ text: 'a' }, tooLong],
      [{ text: ' ', search: true }, { text: 'a ==' }],
      Array(21).fill({ text: 'x', search: true }),
    ]) {
      await same((tab, { odd }) => refused(tab, odd, within));
    }
    const { code } = await same(async (tab) => {
      const ask = tab.ask('stages.text', { within: [{ text: 'x', search: true }] });
      const { code, message } = await ask.then(
        () => ({ code: '', message: '' }),
        (error: Refused) => error,
      );
      return { code, message };
    });
    expect(code).toBe('bad_request');
  });
});

it('one change is taken back by its number', async () => {
  await same(async (tab, { odd: file }) => {
    const undo = (seq: number) =>
      tab.ask('change.undo', { file, seq }).then(
        () => 'done',
        ({ code, message }: Refused) => ({ code, message }),
      );
    // Blanks alone are no search, also in the list of changes.
    const within = [' ', 'A'].map((text) => ({ text, search: true }));
    const { view } = await tab.ask('view.open', {
      ...{ file, container: [], spec: { mode: 'filter', text: 'exists(b)', within } },
    });
    await tab.counted(view.id);
    const action = { op: 'remove', path: 'b' } as const;
    const { seq } = await tab.ask('change.add', { file, change: { kind: 'bulk', view: view.id, action } });
    const records = await tab.window(view.id, { fraction: 0 }, 1, 50);
    const told = [seq, await undo(seq + 1), await undo(0), await undo(seq), await undo(seq)];
    await tab.ask('change.redo', { file });
    const [{ id = '' } = {}] = records.records;
    const later = await tab.ask('change.add', { file, change: { kind: 'delete', container: [], id } });
    told.push(await undo(seq), later.seq, await undo(later.seq), await undo(seq));
    const { changes, rev } = await tab.ask('change.list', { file });
    return { told, changes, rev, texts: records.records.map(({ text }) => text) };
  });
});

/** The last test: it closes the files. */
it('a session keeps the files in view, and what narrows them, when they fit the rest', async () => {
  const names = (paths: readonly string[] = []) =>
    paths.map((path) => /events|users/.exec(path)?.[0] ?? path);
  const seen = await same(async (tab) => {
    const made = await tab.ask('session.create', { name: 'work', files: 'current', force: true });
    const session = made.session?.id ?? '';
    const { files } = await tab.ask('hello', {});
    const [events, users] = ['events', 'users'].map(
      (name) => files.find((file) => file.name.includes(name))?.path ?? '',
    ) as [string, string];
    const facts = async () => {
      const view = (await tab.ask('hello', {})).session?.view;
      const places = view?.places.map(({ file, filter, search }) => ({
        file: names([file]),
        filter,
        search,
      }));
      return { chosen: names(view?.chosen), wanted: view?.wanted, places };
    };
    const place = { file: users, container: [], filter: 'a == 1', search: 'only here', fraction: 0 };
    const view = { active: users, places: [place], chosen: [events, users] };
    const told = [];
    for (const [chosen, wanted] of [
      [view.chosen, { search: ' X', filter: 'a == 1' }],
      [[users, '/nowhere.jsonl', events, users], { search: '', filter: 'a == 1' }],
      // Another filter than the shown file has: it gets this one. Not the shown file, and nothing.
      [view.chosen, { search: 'x', filter: 'a == 2' }],
      [[events], { filter: 'a == 1' }],
      [[], undefined],
    ] as const) {
      const sent = { ...view, chosen: [...chosen], ...(wanted && { wanted }) };
      await tab.ask('session.save', { session, view: sent });
      const saved = await facts();
      await tab.ask('session.open', { session: null, force: true });
      await tab.ask('session.open', { session, force: true });
      told.push({ saved, opened: await facts() });
    }
    // The shown file is closed without a word of the page: the next one gets the filter of all.
    const sent = { ...view, wanted: { search: 'x', filter: 'a == 1' } };
    await tab.ask('session.save', { session, view: sent });
    const { files: open } = await tab.ask('hello', {});
    await tab.ask('file.close', { file: open.find(({ path }) => path === users)?.id ?? -1 });
    const saved = await facts();
    await tab.ask('session.open', { session: null, force: true });
    await tab.ask('session.open', { session, force: true });
    told.push({ saved, opened: await facts() });
    return told;
  });
  expect(seen.map(({ opened }) => opened.chosen.length)).toEqual([2, 2, 2, 0, 0, 1]);
});
