// The fields and the counts of several files together, from the demo server and from the program,
// over files that are the same byte for byte. Some of them are one object.
//
// Two things are not compared here, because the demo has no such file or the program is too quick:
// a file that cannot be read, and a profile that is taken before all indexes are there. They are in
// the tests of `files/profiles/common.rs`, `tests/requests.rs` and `demo-tally.test.ts`.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, expect, it } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { Change, FileCount, FileId, SearchIn, ViewSpec } from '../src/protocol/index.ts';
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

const keys = (count: number, make: (at: number) => unknown) =>
  Object.fromEntries(Array.from({ length: count }, (_, at) => [`key${at}`, make(at)]));
/** Documents that are one object. Their keys are their records. */
const OBJECTS: Record<string, Record<string, unknown>> = {
  d: { total: 3, first: { n: 1, level: 'error' }, 'é "total"': [{ n: 2 }], last: 'a total' },
  one: { only: { n: 7 } },
  lists: { pairs: [[1, 2], [3]], empty: [] },
  many: keys(1_000, (n) => ({ level: 'info', n })),
  more: keys(1_001, (n) => ({ size: n % 2, user: { id: 1 } })),
};
/** As the demo lays it out. */
const documentOf = (members: Record<string, unknown>) => {
  const lines = Object.entries(members).map(
    ([key, value]) => `  ${JSON.stringify(key)}: ${JSON.stringify(value)}`,
  );
  return `{\n${lines.join(',\n')}\n}\n`;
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
  for (const [name, members] of Object.entries(OBJECTS)) {
    const content = Object.entries(members).map(([key, value]) => ({ key, value: JSON.stringify(value) }));
    samples.push({ dir: DEMO_FOLDER, name: `${name}.json`, kind: 'json', sizeLabel: '', content });
    await writeFile(`${folder}${name}.json`, documentOf(members));
  }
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

/** Runs the same requests against both, each with these files open, and compares. */
async function sameOf<T>(names: string[], ask: (tab: Tab, files: FileId[]) => Promise<T>): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(
    servers.map(async ({ tab, server, folder }) => {
      const ids: FileId[] = [];
      for (const name of names) {
        const path = `${folder}${name}.${name in OBJECTS ? 'json' : 'jsonl'}`;
        ids.push((await server.openPath?.(path)) ?? 0);
      }
      return ask(tab, ids);
    }),
  );
  expect(ofDemo).toEqual(ofProgram);
  return ofProgram as T;
}

/** The last count of each file, in the order of the files, after `work` or a new tally. */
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
    const { matched, checked, bytes, done, failed = false } = last.get(file) as FileCount;
    return { matched, checked, bytes, done, failed };
  });
}

/** Runs the same requests against both, each with the three files open, and compares. */
const same = <T>(ask: (tab: Tab, a: FileId, b: FileId, c: FileId) => Promise<T>): Promise<T> =>
  sameOf(['a', 'b', 'c'], (tab, [a = 0, b = 0, c = 0]) => ask(tab, a, b, c));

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
    const more = (count: number) => Array.from({ length: count }, (_, at) => 90_000 + at);
    return [
      await codeOf(tab.ask('profile.get', { file: a, container: ['0', 'user'], more: [b] })),
      await codeOf(fieldsOf(tab, [a, ...more(499)])),
      await codeOf(fieldsOf(tab, [a, ...more(500)])),
      await codeOf(fieldsOf(tab, more(2))),
      await codeOf(offersOf(tab, [a, ...more(500)], 'l')),
      await codeOf(offersOf(tab, [90_000, a], 'l')),
    ];
  });
  expect(codes).toEqual([
    ...['bad_request', null, 'bad_request', 'not_open'],
    ...['bad_request', 'not_open'],
  ]);
});

it('the values of the keys of an object are its records', async () => {
  const ofAll = async (tab: Tab, files: FileId[]) => {
    const { members, ...profile } = await tab.ask('profile.get', {
      ...{ file: files[0] ?? 0, container: [], more: files.slice(1) },
    });
    expect(members).toBeUndefined();
    const { fields, sampled, whole } = profile;
    return { fields: fields.map(({ path, presence, types }) => ({ path, presence, types })), sampled, whole };
  };
  const beside = await sameOf(['c', 'd'], ofAll);
  expect(beside).toMatchObject({ sampled: 7, whole: true });
  expect(pathsOf(beside)).toEqual(['size', 'tags', 'tags[]', 'n', 'level', '.[].n']);
  const before = await sameOf(['d', 'c'], ofAll);
  expect(pathsOf(before)).toEqual(['n', 'level', '.[].n', 'size', 'tags', 'tags[]']);
  expect(await sameOf(['a', 'one'], ofAll)).toMatchObject({ sampled: 65 });
  expect(await sameOf(['a', 'many'], ofAll)).toMatchObject({ sampled: 1_064, whole: true });
  expect(await sameOf(['more', 'a'], ofAll)).toMatchObject({ sampled: 1_065, whole: true });
});

it('the names of an object are offered beside a list', async () => {
  for (const names of [
    ['c', 'd'],
    ['d', 'c'],
  ]) {
    const labels = await sameOf(names, async (tab, files) => {
      await fieldsOf(tab, files);
      const found: (string | undefined)[] = [];
      for (const text of ['$ke', 'siz', 'lev']) found.push((await offersOf(tab, files, text))[0]?.label);
      return found;
    });
    expect(labels).toEqual(['$key', 'size', 'level']);
  }
});

it('every field that is listed is read in a filter, also one of the items of a record that is a list', async () => {
  const read = await sameOf(['c', 'd', 'lists'], async (tab, [file = 0, ...more]) => {
    const { fields } = await tab.ask('profile.get', { file, container: [], more });
    const errors: unknown[] = [];
    for (const { path } of fields) {
      for (const text of [`${path} == 2`, `missing(${path})`]) {
        const { error } = await tab.ask('analyze', { file, container: [], more, text, cursor: 0 });
        if (error) errors.push([text, error]);
      }
    }
    return [fields.map(({ path }) => path).toSorted(), errors];
  });
  const paths = ['.[].n', '.[][]', 'level', 'n', 'size', 'tags'];
  expect(read).toEqual([expect.arrayContaining(paths), []]);
  // Behind the dot of the record the completion goes on as before.
  const offered = await sameOf(['c', 'd', 'lists'], async (tab, [file = 0, ...more]) => {
    const labels: string[][] = [];
    for (const text of ['.[', '.[].', 'n']) {
      const cursor = text.length;
      const { completions } = await tab.ask('analyze', { file, container: [], more, text, cursor });
      labels.push(completions.filter(({ kind }) => kind === 'field').map(({ label }) => label));
    }
    return labels;
  });
  expect(offered[1]).toContain('.[].n');
  // What is typed to its end is not offered again.
  expect(offered[2]?.[0]).toBe('.[].n');
});

it('the keys of an object are counted with the records of a list', async () => {
  const names = ['a', 'd', 'one', 'many', 'more'];
  const countsOf = (text: string, search?: string) =>
    sameOf(names, (tab, files) =>
      talliedOf(tab, files, {
        ...{ mode: 'filter', text },
        ...(search !== undefined && { within: [{ text: search, search: true }] }),
      }),
    );
  const numbers = await countsOf('n >= 1');
  expect(numbers.map(({ checked }) => checked)).toEqual([64, 4, 1, 1_000, 1_001]);
  expect(numbers.map(({ matched }) => matched)).toEqual([63, 1, 1, 999, 0]);
  expect(numbers.every(({ done, failed }) => done && !failed)).toBe(true);
  // Two by their names, and the last one by its value.
  expect((await countsOf('', 'TOTAL'))[1]).toMatchObject({ matched: 3, checked: 4 });
  expect((await countsOf('', 'key99')).map(({ matched }) => matched)).toEqual([0, 0, 0, 11, 11]);
  expect((await countsOf('$key == "last"'))[1]).toMatchObject({ matched: 1 });
  expect((await countsOf('missing(n)', 'first'))[1]).toMatchObject({ matched: 0, bytes: 0 });
});

it('a search in the value of a key looks in the field of that name in a list', async () => {
  const matched = (place: SearchIn, search: string) =>
    sameOf(['a', 'd', 'one'], async (tab, files) => {
      const within = [{ text: search, search: true, in: place }];
      return (await talliedOf(tab, files, { mode: 'filter', text: '', within })).map(
        ({ matched }) => matched,
      );
    });
  expect(await matched({ key: 'level' }, 'ERR')).toEqual([9, 0, 0]);
  expect(await matched({ key: 'first' }, 'ERR')).toEqual([0, 1, 0]);
  expect(await matched({ key: 'é "total"' }, '2')).toEqual([0, 1, 0]);
  // A path stays one in both.
  expect(await matched({ path: 'level' }, 'ERR')).toEqual([9, 1, 0]);
});

it('the keys of an object are counted as they look now', async () => {
  const spec: ViewSpec = { mode: 'filter', text: '', within: [{ text: 'total', search: true }] };
  const matched = await sameOf(['a', 'd'], async (tab, files) => {
    const [, file = 0] = files;
    const view = await tab.view(file, []);
    const { records } = await tab.ask('view.window', {
      view: view.id,
      from: { fraction: 0 },
      dir: 1,
      count: 4,
      inclusive: true,
    });
    const idAt = (at: number) => records[at]?.id ?? '';
    const steps: Change[] = [
      { kind: 'rename', container: [], id: idAt(0), path: [], to: 'sum' },
      { kind: 'set', container: [], id: idAt(1), path: ['level'], text: '"total"' },
      { kind: 'delete', container: [], id: idAt(3) },
    ];
    const counts = [await talliedOf(tab, files, spec)];
    for (const change of steps) {
      await tab.ask('change.add', { file, change });
      counts.push(await talliedOf(tab, files, spec));
    }
    for (const _ of steps) await tab.ask('change.undo', { file });
    counts.push(await talliedOf(tab, files, spec));
    return counts.map(([, count]) => count);
  });
  expect(matched.map((count) => count?.matched)).toEqual([3, 2, 3, 2, 3]);
  expect(matched.map((count) => count?.checked)).toEqual([4, 4, 4, 3, 4]);
  expect(matched[4]).toEqual(matched[0]);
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
