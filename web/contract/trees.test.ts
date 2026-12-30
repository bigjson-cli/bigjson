// Filters through the tree of the popup and back: what the page writes from the tree of the server
// is the same filter there, in the demo server and in the program.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { levelOf, writtenOf } from '../src/filtertext.ts';
import type { FileId } from '../src/protocol/index.ts';
import { cases } from '../test/filters.ts';
import { randomFilter, randomFrom, shapeOf } from '../test/queries/filters.ts';
import { fileOf } from '../test/view.ts';
import { demo, program, type Server, type Tab } from './servers.ts';

/** Records in which the names and the values of the random filters stand, and some that miss them. */
const RECORDS = [
  '{"a":1,"b":"x","tags":["a","x"],"msg":"a and b","é":true,"𝒳":null,"_x1":2.5}',
  '{"a":"x","b":1,"tags":[],"msg":"","and":0,"not":"a","true":false,"len":-1}',
  '{"a":{"a":1,"b":"x","and":null},"b":{"b":[1,2,3]},"tags":"a","a b":"x"}',
  String.raw`{"a":[0,1,-2],"b":[{"a":"x"},{"a":1}],"tags":[{"a":1}],"msg":"\u00e9😀","😀":"(" }`,
  '{"a":null,"b":"2026-12-15","tags":["x"],"msg":"{\\"c\\":[1]}","é":"a","_x1":"100"}',
  '{"a":true,"b":"2026-12-15T10:00:00Z","msg":"A|B","𝒳":{"𝒳":1}}',
  ...['{}', '[1,"x",null]', '"x"', '0', 'null'],
];
const BROKEN = '{"a":1,"b":"x"';

let folder = '';
let servers: { tab: Tab; file: FileId; stop: Server['stop'] }[] = [];

beforeAll(async () => {
  folder = await mkdtemp(join(tmpdir(), 'bigjson-trees-'));
  const path = join(folder, 'records.jsonl');
  await writeFile(path, `${[...RECORDS, BROKEN].join('\n')}\n`);
  const made = fileOf([...RECORDS, BROKEN]);
  if (Array.isArray(made.content)) throw new Error('it has lines');
  const { make } = made.content;
  const broken = { text: BROKEN, valid: false, reason: 'the value is not complete' } as const;
  const sample: SampleFile = {
    ...{ ...made, dir: `${folder}/`, name: 'records.jsonl' },
    content: { ...made.content, make: (at) => (at === RECORDS.length ? broken : make(at)) },
  };
  servers = await Promise.all(
    [demo({}, [sample]), await program()].map(async ({ tab, openPath, stop }) => {
      const { files } = await tab.ask('hello', {});
      const file = files.find((one) => one.path === path)?.id ?? (await openPath?.(path));
      if (file === undefined) throw new Error('the records are not open');
      return { tab, file, stop };
    }),
  );
});
afterAll(async () => {
  await Promise.all(servers.map((server) => server.stop()));
  await rm(folder, { recursive: true, force: true });
});

type Asked = (typeof servers)[number];

function analyze({ tab, file }: Asked, text: string) {
  return tab.ask('analyze', { file, container: [], text, cursor: 0, tree: true });
}

/** The numbers of the records that a filter lists. */
async function listed({ tab, file }: Asked, text: string): Promise<(number | null | undefined)[]> {
  const view = await tab.filtered(file, [], text);
  const { records, end } = await tab.window(view.id, { fraction: 0 }, 1, 50);
  await tab.ask('view.close', { view: view.id });
  if (end !== 'end') throw new Error(`${text}: the window ends with ${end}`);
  return records.map(({ number }) => number);
}

it('every tree of the cases', async () => {
  const expected = cases.map(({ condition, tree }) => [condition, tree]);
  expect(expected.filter(([, tree]) => tree !== null)).toHaveLength(435);
  for (const server of servers) {
    const found: [string, string | null][] = [];
    for (const { condition } of cases) {
      const { tree } = await analyze(server, condition);
      found.push([condition, tree ? shapeOf(tree) : null]);
    }
    expect(found).toEqual(expected);
  }
});

it('random filters through the tree and back', { timeout: 600_000 }, async () => {
  const random = randomFrom(Number(process.env.BIGJSON_SEED ?? 20_261_231));
  const known = cases.filter(({ tree }) => tree !== null).map(({ condition }) => condition);
  const texts = [...known, ...Array.from({ length: 10_000 }, () => randomFilter(random))];
  const answers = await Promise.all(
    servers.map(async (server) => {
      let [trees, some] = [0, 0];
      const all: unknown[] = [];
      for (const text of texts) {
        const { tree } = await analyze(server, text);
        if (!tree) continue;
        trees += 1;
        const written = writtenOf(levelOf(tree));
        const again = await analyze(server, written);
        expect(again.tree && shapeOf(again.tree), `${text}\n-> ${written}`).toBe(shapeOf(tree));
        const before = await listed(server, text);
        expect(await listed(server, written), `${text}\n-> ${written}`).toEqual(before);
        if (before.length > 0 && before.length <= RECORDS.length) some += 1;
        all.push([text, before]);
      }
      // Filters that list nothing, or everything, would show little.
      return { trees, some, all };
    }),
  );
  const [ofDemo, ofProgram] = answers;
  const differs = ofProgram?.all.flatMap((one, at) =>
    JSON.stringify(one) === JSON.stringify(ofDemo?.all[at]) ? [] : [{ demo: ofDemo?.all[at], program: one }],
  );
  // The first ones alone: all of them would fill the screen.
  expect(differs?.slice(0, 5)).toEqual([]);
  expect(ofProgram?.all).toHaveLength(ofDemo?.all.length ?? 0);
  expect(ofProgram?.trees).toBeGreaterThan(9_400);
  expect(ofProgram?.some).toBeGreaterThan(2_500);
});
