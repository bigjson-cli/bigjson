// The search in one value of each record: the demo server and the program say the same.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, expect, it } from 'vitest';
import type { SampleFile, SampleMember } from '../src/demo/data.ts';
import type { FileId, SearchIn, StageFilter } from '../src/protocol/index.ts';
import { randomFrom } from '../test/queries/filters.ts';
import { fileOf } from '../test/view.ts';
import { demo, program, Refused, type Server, type Tab } from './servers.ts';

const LINES = [
  '{"colour":"Dark red","title":"cup","stock":{"berlin":12,"rome":3}}',
  '{"colour":"blue","title":"red","stock":{"berlin":3}}',
  String.raw`{"colour":"r\u0065d","items":[{"title":"a"},{"title":"red \"cup\""}]}`,
  String.raw`{"title":null,"stock":["red",[12,"\n"]],"colour":{"red":true}}`,
  '{"colour":"old red","n":1.50,"colour":"new"}',
  '{"items":[1,2,{"title":["red"]}],"n":1e3}',
  '[{"title":"red"},"cup"]',
  '"red"',
  '{}',
];
const BROKEN = '{"colour":"red","n":}';
const MEMBERS: SampleMember[] = [
  { key: 'red', value: '{"title":"cup","n":12}' },
  { key: 'cup', value: String.raw`{"title":"r\u0065d","items":[{"title":"x"}]}` },
  { key: 'a.b', value: '["red",{"title":"cup"}]' },
  { key: 'é"', value: 'null' },
  { key: 'n', value: '12.50' },
  { key: 'title', value: '"red cup"' },
];

let folder = '';
let servers: Server[] = [];
let ids: { lines: FileId; members: FileId }[] = [];

beforeAll(async () => {
  folder = await mkdtemp(join(tmpdir(), 'bigjson-search-in-'));
  const [lines, members] = ['lines.jsonl', 'members.json'];
  const listed = fileOf([...LINES, BROKEN]);
  if (Array.isArray(listed.content)) throw new Error('it has lines');
  const { make } = listed.content;
  const broken = { text: BROKEN, valid: false, reason: 'unexpected character' } as const;
  const samples: SampleFile[] = [
    {
      ...{ ...listed, dir: `${folder}/`, name: lines },
      content: { ...listed.content, make: (at) => (at === LINES.length ? broken : make(at)) },
    },
    { dir: `${folder}/`, name: members, kind: 'json', sizeLabel: '1 KB', content: MEMBERS },
  ];
  const written = MEMBERS.map(({ key, value }) => `${JSON.stringify(key)}: ${value}`);
  await writeFile(join(folder, lines), `${[...LINES, BROKEN].join('\n')}\n`);
  await writeFile(join(folder, members), `{${written.join(', ')}}`);
  servers = [demo({}, samples), await program()];
  ids = await Promise.all(
    servers.map(async ({ tab, openPath }) => {
      const { files } = await tab.ask('hello', {});
      const idOf = async (name: string) => {
        const path = join(folder, name);
        const id = files.find((file) => file.path === path)?.id ?? (await openPath?.(path));
        if (id === undefined) throw new Error(`${name} is not open`);
        return id;
      };
      return { lines: await idOf(lines), members: await idOf(members) };
    }),
  );
});
afterAll(async () => {
  await Promise.all(servers.map((server) => server.stop()));
  await rm(folder, { recursive: true, force: true });
});

/** Runs the same requests against both, and checks that they answer the same. */
async function same<T>(ask: (tab: Tab, file: { lines: FileId; members: FileId }) => Promise<T>): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(
    servers.map(({ tab }, at) => ask(tab, ids[at] as { lines: FileId; members: FileId })),
  );
  expect(ofProgram).toEqual(ofDemo);
  return ofProgram as T;
}

/** The records that a chain finds, by their places, and what is counted of them. */
async function look(tab: Tab, file: FileId, within: StageFilter[], text = '') {
  const { view } = await tab.ask('view.open', {
    ...{ file, container: [], spec: { mode: 'filter', text, within } },
  });
  const { matched, checked, broken, skipped } = await tab.counted(view.id);
  const { records } = await tab.window(view.id, { fraction: 0 }, 1, 50);
  await tab.ask('view.close', { view: view.id });
  const found = records.map(({ number, key, text }) => ({ number, key, text: text.trim() }));
  return { found, matched, checked, broken, skipped, highlights: view.highlights };
}

const search = (text: string, place: SearchIn): StageFilter => ({ text, search: true, in: place });

it('finds the same in each value', async () => {
  const numbers = async (path: string, text: string, filter = '') => {
    const { found } = await same((tab, { lines }) => look(tab, lines, [search(text, { path })], filter));
    return found.map(({ number }) => number);
  };
  expect(await numbers('colour', 'RED')).toEqual([1, 3, 4]);
  expect(await numbers('colour', String.raw`\U0065`)).toEqual([3]);
  expect(await numbers('colour', 'colour')).toEqual([]);
  expect(await numbers('items[*].title', 'red')).toEqual([3, 6]);
  expect(await numbers('items[*].title', '"cup"')).toEqual([3]);
  expect(await numbers('stock', 'berlin')).toEqual([1, 2]);
  expect(await numbers('stock.berlin', '3')).toEqual([2]);
  expect(await numbers('n', '1.50')).toEqual([5]);
  expect(await numbers('n', '1E3')).toEqual([6]);
  expect(await numbers('title', 'nul')).toEqual([4]);
  expect(await numbers('.', 'red')).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
  expect(await numbers('nowhere', 'red')).toEqual([]);
  // A search and a filter together.
  expect(await numbers('colour', 'red', 'exists(items)')).toEqual([3]);
});

it('finds the same in the members of an object', async () => {
  const keys = async (within: StageFilter[]) => {
    const { found } = await same((tab, { members }) => look(tab, members, within));
    return found.map(({ key }) => key);
  };
  expect(await keys([search('red', { path: 'title' })])).toEqual(['cup']);
  expect(await keys([search('CUP', { key: 'red' })])).toEqual(['red']);
  expect(await keys([search('red', { key: 'red' })])).toEqual([]);
  expect(await keys([search('red', { key: 'a.b' })])).toEqual(['a.b']);
  expect(await keys([search('nul', { key: 'é"' })])).toEqual(['é"']);
  expect(await keys([search('red', { key: 'Red' })])).toEqual([]);
  // In the whole record, the key counts.
  expect(await keys([{ text: 'RED', search: true }])).toEqual(['red', 'cup', 'a.b', 'title']);
  // An item of a list has no key.
  const ofLines = await same((tab, { lines }) => look(tab, lines, [search('red', { key: 'colour' })]));
  expect(ofLines.matched).toBe(0);
});

it('500 random searches have the same records', { timeout: 120_000 }, async () => {
  const random = randomFrom(Number(process.env.BIGJSON_SEED ?? 20_261_231));
  const of = <T>(all: readonly T[]): T => all[Math.floor(random() * all.length)] as T;
  const paths = [
    ...['colour', 'title', 'stock', 'stock.berlin', 'stock[*]', 'stock[-1]', 'stock[1][*]', 'items'],
    ...['items[*]', 'items[*].title', 'items[-1].title[0]', 'n', '.', '.[0].title', '.[*]', 'colour.red'],
  ];
  const texts = [
    'red',
    'RED',
    'cup',
    '1',
    '2',
    '1.5',
    '"',
    'e',
    '\n',
    '\\',
    '\\u',
    'nul',
    'tr',
    '[',
    'title',
  ];
  const filters = ['', '', 'exists(items)', '$valid', 'n > 1', '"cup"'];
  const keys = [...MEMBERS.map(({ key }) => key), 'none'];
  let found = 0;
  for (let at = 0; at < 500; at++) {
    const place = random() < 0.8 ? { path: of(paths) } : { key: of(keys) };
    const [within, filter] = [[search(of(texts), place)], of(filters)];
    if (random() < 0.3)
      within.push(random() < 0.5 ? { text: of(texts), search: true } : { text: of(filters) });
    const chain = within.filter(({ text }) => text.trim() !== '');
    const isLines = random() < 0.6;
    if (chain.length === 0 && filter === '') continue;
    const { matched } = await same(async (tab, { lines, members }) => ({
      ...{ chain, filter },
      ...(await look(tab, isLines ? lines : members, chain, filter)),
    }));
    if (matched > 0) found += 1;
  }
  expect(found).toBeGreaterThan(80);
});

it('is refused in the same way', async () => {
  const refused = (within: StageFilter[]) =>
    same(async (tab, { lines: file }) => {
      const spec = { mode: 'filter', text: '', within } as const;
      const error = await tab.ask('view.open', { file, container: [], spec }).catch((error) => error);
      if (!(error instanceof Refused)) throw new Error('it was not refused');
      const { code, message, span } = error;
      return { code, message, span };
    });
  for (const path of [
    '',
    ' ',
    'a ==',
    'a..b',
    '"x"',
    '$key',
    '$record.a',
    'len(a)',
    '(a)',
    '😀 é ==',
    '/(/',
  ]) {
    expect((await refused([{ text: 'a' }, search('x', { path })])).code).toBe('filter');
  }
  const long = 'k'.repeat(1024 * 1024);
  expect((await refused([search('x', { path: long })])).code).toBe('filter');
  expect((await refused([search('x', { key: long })])).code).toBe('filter');
  expect((await refused([{ text: 'a', in: { path: 'a' } }])).code).toBe('bad_request');
  // The words of the program are those of a library then.
  for (const odd of [{}, 'a', { path: 1 }, { path: 'a', key: 'b' }]) {
    const within = [{ text: 'x', search: true, in: odd as SearchIn }];
    const { code } = await same(async (tab, { lines: file }) => {
      const spec = { mode: 'filter', text: '', within } as const;
      const error = await tab.ask('view.open', { file, container: [], spec }).catch((error) => error);
      return { code: (error as Refused).code };
    });
    expect(code).toBe('bad_request');
  }
});

/** The last test: it changes the file. */
it('sees a new value and a new key', async () => {
  const states = await same(async (tab, { members: file }) => {
    const { view } = await tab.ask('view.open', { file, container: [], spec: null });
    const { records } = await tab.window(view.id, { fraction: 0 }, 1, 50);
    const idOf = (name: string) => records.find(({ key }) => key === name)?.id ?? '';
    const keys = async (text: string, place: SearchIn) => {
      const { found } = await look(tab, file, [search(text, place)]);
      return found.map(({ key }) => key);
    };
    const change = { container: [] };
    await tab.ask('change.add', {
      ...{ file, change: { kind: 'set', ...change, id: idOf('red'), path: ['title'], text: '"Glass"' } },
    });
    await tab.ask('change.add', {
      ...{ file, change: { kind: 'rename', ...change, id: idOf('cup'), path: [], to: 'pot' } },
    });
    return [
      await keys('glass', { path: 'title' }),
      await keys('cup', { path: 'title' }),
      await keys('glass', { key: 'red' }),
      await keys('red', { key: 'pot' }),
      await keys('red', { key: 'cup' }),
    ];
  });
  expect(states).toEqual([['red'], [], ['red'], ['pot'], []]);
});
