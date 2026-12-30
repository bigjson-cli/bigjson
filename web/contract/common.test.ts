// The fields of several files together, from the demo server and from the program, over files that
// are the same byte for byte.
//
// Two things are not compared here, because the demo has no such file or the program is too quick:
// a file that cannot be read, and a profile that is taken before all indexes are there. They are in
// the tests of `files/profiles/common.rs`, `tests/requests.rs` and `demo-tally.test.ts`.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { FileId } from '../src/protocol/index.ts';
import { demo, program, Refused, type Server, type Tab } from './servers.ts';

const DEMO_FOLDER = '/data/';

/** Lines of one length, as the demo lays them out. */
function texts(count: number, make: (at: number) => object): string[] {
  const all = Array.from({ length: count }, (_, at) => JSON.stringify(make(at)));
  const length = Math.max(...all.map((text) => text.length));
  return all.map((text) => text.padEnd(length));
}
/** 0 once, 1 three times, 2 five times: each value has a frequency of its own. The two servers put
 * values that are as frequent as each other in different orders, also for one file. */
const skewed = (n: number) => Math.floor(Math.sqrt(n));
const LEVELS = ['error', 'warn', 'info'];
const FILES: Record<string, string[]> = {
  a: texts(64, (n) => ({ level: LEVELS[Math.floor(skewed(n) / 3)], n, user: { id: skewed(n) } })),
  b: texts(140, (n) => ({
    ...(n % 5 === 0 && { mail: `m${n}@example.com` }),
    ...{ level: 'debug', user: { name: 'x' } },
  })),
  c: texts(3, (n) => ({ size: n < 2 ? 0 : 2.5, tags: ['t'] })),
};

let servers: { tab: Tab; server: Server; folder: string }[] = [];
let folder = '';
beforeAll(async () => {
  folder = join(await mkdtemp(join(tmpdir(), 'bigjson-common-')), '/');
  const samples = Object.entries(FILES).map(([name, lines]): SampleFile => {
    const recordBytes = (lines[0]?.length ?? 0) + 1;
    const make = (at: number) => ({ text: lines[at] ?? '', valid: true as const });
    const content = { count: lines.length, recordBytes, make };
    return { dir: DEMO_FOLDER, name: `${name}.jsonl`, kind: 'jsonl', sizeLabel: '', content };
  });
  for (const [name, lines] of Object.entries(FILES)) {
    await writeFile(`${folder}${name}.jsonl`, `${lines.join('\n')}\n`);
  }
  const [ofDemo, ofProgram] = [demo({}, samples), await program()];
  servers = [
    { server: ofDemo, tab: ofDemo.tab, folder: DEMO_FOLDER },
    { server: ofProgram, tab: ofProgram.tab, folder },
  ];
});
afterAll(async () => {
  await Promise.all(servers.map(({ server }) => server.stop()));
  await rm(folder, { recursive: true, force: true, maxRetries: 5 });
});

/** Runs the same requests against both, each with the three files open, and compares. */
async function same<T>(ask: (tab: Tab, a: FileId, b: FileId, c: FileId) => Promise<T>): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(
    servers.map(async ({ tab, server, folder }) => {
      const ids: FileId[] = [];
      for (const name of ['a', 'b', 'c']) {
        ids.push((await server.openPath?.(`${folder}${name}.jsonl`)) ?? 0);
      }
      const [a = 0, b = 0, c = 0] = ids;
      return ask(tab, a, b, c);
    }),
  );
  expect(ofDemo).toEqual(ofProgram);
  return ofProgram as T;
}

const fieldsOf = async (tab: Tab, [file = 0, ...more]: FileId[]) => {
  const { fields, suggestions, sampled, whole } = await tab.ask('profile.get', { file, container: [], more });
  return { fields, suggestions, sampled, whole };
};
const offersOf = async (tab: Tab, [file = 0, ...more]: FileId[], text: string) => {
  const fields = { file, container: [], more, text, cursor: text.length };
  return (await tab.ask('analyze', fields)).completions;
};
const pathsOf = ({ fields }: { fields: { path: string }[] }) => fields.map(({ path }) => path);
const codeOf = (request: Promise<unknown>) =>
  request.then(
    () => null,
    (error: unknown) => (error instanceof Refused ? error.code : Promise.reject(error)),
  );

it('the first file says which fields come first', async () => {
  const forward = await same((tab, a, b, c) => fieldsOf(tab, [a, b, c]));
  expect(forward).toMatchObject({ sampled: 207, whole: true });
  expect(pathsOf(forward).slice(0, 3)).toEqual(['level', 'n', 'user']);
  const backward = await same((tab, a, b, c) => fieldsOf(tab, [c, b, a]));
  expect(pathsOf(backward).slice(0, 2)).toEqual(['size', 'tags']);
  const twice = await same((tab, a, b, c) => fieldsOf(tab, [a, b, a, c, b]));
  expect(twice).toEqual(forward);
});

it('no key makes a common profile', async () => {
  const [before, after] = await same(async (tab, a, b, c) => {
    const before = await offersOf(tab, [a, c, b], 'siz');
    await fieldsOf(tab, [a, c, b]);
    return [before, await offersOf(tab, [a, c, b], 'siz')];
  });
  const labels = (offers: typeof before) => offers?.map(({ label }) => label);
  expect(labels(before)).not.toContain('size');
  expect(labels(after)).toContain('size');
  await same((tab, a, b, c) => offersOf(tab, [a, c, b], 'level == '));
});

it('requests that no page sends are refused alike', async () => {
  const codes = await same(async (tab, a, b) => {
    const { file: orders } = { file: await tab.open('orders') };
    const more = (count: number) => Array.from({ length: count }, (_, at) => 90_000 + at);
    return [
      await codeOf(fieldsOf(tab, [a, orders])),
      await codeOf(tab.ask('profile.get', { file: a, container: ['0', 'user'], more: [b] })),
      await codeOf(fieldsOf(tab, [a, ...more(499)])),
      await codeOf(fieldsOf(tab, [a, ...more(500)])),
      await codeOf(fieldsOf(tab, more(2))),
      await codeOf(offersOf(tab, [a, orders], 'l')),
      await codeOf(offersOf(tab, [a, ...more(500)], 'l')),
      await codeOf(offersOf(tab, [90_000, a], 'l')),
    ];
  });
  expect(codes).toEqual([
    ...['bad_request', 'bad_request', null, 'bad_request', 'not_open'],
    ...['bad_request', 'bad_request', 'not_open'],
  ]);
});

it('a bulk change in one of the files is seen', async () => {
  const [changed, undone] = await same(async (tab, a, b, c) => {
    const { view } = await tab.ask('view.open', {
      ...{ file: b, container: [], spec: { mode: 'filter', text: 'exists(mail)' } },
    });
    await tab.counted(view.id);
    const action = { op: 'rename', path: 'mail', to: 'address' } as const;
    await tab.ask('change.add', { file: b, change: { kind: 'bulk', view: view.id, action } });
    const changed = await fieldsOf(tab, [a, b, c]);
    await tab.ask('change.undo', { file: b });
    return [changed, await fieldsOf(tab, [a, b, c])];
  });
  expect(pathsOf(changed as never)).toContain('address');
  expect(pathsOf(changed as never)).not.toContain('mail');
  expect(pathsOf(undone as never)).toContain('mail');
});

it('a file that is closed is left out', async () => {
  const [one, none] = await same(async (tab, a, b, c) => {
    await tab.ask('file.close', { file: b });
    const one = await fieldsOf(tab, [b, a, c]);
    await tab.ask('file.close', { file: a });
    await tab.ask('file.close', { file: c });
    return [one, await codeOf(fieldsOf(tab, [a, b, c]))];
  });
  expect(one).toMatchObject({ sampled: 67, whole: true });
  expect(none).toBe('not_open');
});
