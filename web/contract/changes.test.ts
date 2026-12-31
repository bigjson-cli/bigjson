// The same changes, steps and refusals to the demo server and to the real program (design
// spec, sections 10 to 12). The program reads the files of the demo, byte for byte, so ids,
// places and sizes are equal, too.
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { layOut, wholeText } from '../src/demo/containers.ts';
import type { SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import type {
  Anchor,
  BulkAction,
  Change,
  FileId,
  SaveAnswer,
  ServerEvent,
  StageFilter,
  ViewRecord,
} from '../src/protocol/index.ts';
import type { Fields, Op } from '../src/transport.ts';
import { demo, program, Refused, type Server, type Tab } from './servers.ts';

// ------------------------------------------------------------------- the files

/** The folder of the files in the demo. */
const DEMO_FOLDER = '/data/';

/** A list of texts. Each takes the bytes of the longest one, so blanks stand behind the others. */
const listOf = (texts: readonly string[], gap: number, reasons: Record<number, string> = {}) => ({
  count: texts.length,
  recordBytes: Math.max(1, ...texts.map((text) => Buffer.byteLength(text))) + gap,
  make: (at: number) => {
    const [text = '', reason] = [texts[at], reasons[at]];
    return (reason ? { text, valid: false, reason } : { text, valid: true }) as { text: string; valid: true };
  },
});
const linesOf = (name: string, texts: readonly string[], reasons?: Record<number, string>): SampleFile => ({
  ...{ dir: DEMO_FOLDER, name, kind: 'jsonl', sizeLabel: '' },
  content: listOf(texts, 1, reasons),
});
const documentOf = (name: string, members: Record<string, string | readonly string[]>): SampleFile => ({
  ...{ dir: DEMO_FOLDER, name, kind: 'json', sizeLabel: '' },
  content: Object.entries(members).map(([key, value]) => ({
    key,
    value: typeof value === 'string' ? value : listOf(value, 6),
  })),
});

/** The bytes of a sample, from the records of the demo at their places. */
function bytesOf(sample: SampleFile): Buffer {
  const { size, root } = layOut(sample);
  const bytes = Buffer.alloc(size, ' ');
  const isLines = sample.kind === 'jsonl';
  if (!isLines) {
    bytes.write('{\n');
    bytes.write('\n}\n', size - 3);
  }
  for (let index = 0; index < root.count; index++) {
    const record = root.record(index);
    const text = wholeText(record) ?? '';
    const end = index < root.count - 1 ? ',\n' : '';
    bytes.write(isLines ? `${text}\n` : `${JSON.stringify(record.key)}: ${text}${end}`, record.at);
  }
  return bytes;
}

/**
 * Arrays and objects with one more item or member at their ends, so that all are of one size.
 * Between the items of its lists the demo fills up with blanks what an item is shorter than the
 * others. They belong to no record, and a new one takes them over in the program alone.
 */
function evened(texts: readonly string[]): string[] {
  const size = Math.max(...texts.map((text) => Buffer.byteLength(text))) + 12;
  return texts.map((text) => {
    const [body, end] = [text.slice(0, -1), text.slice(-1)];
    const start = `${body},${end === '}' ? '"z":' : ''}"`;
    return `${start}${'-'.repeat(size - Buffer.byteLength(start) - 2)}"${end}`;
  });
}

const LINES = [
  '{"n":0,"tag":"a","items":[{"p":1},{"p":2},{"p":3}]}',
  '{"n": 1, "tag": "b", "o": {"x": 1}}',
  '{"n":2,"tag":"a","items":[]}',
  '[ 1 , 2]',
  '{"n":4,"tag":"c","a":1,"a":2}',
  '{"n":',
];
const lines = linesOf('lines.jsonl', LINES, { 5: 'the value is not complete' });
const orders = documentOf('orders.json', {
  ...{ made: '"today"', meta: '{\n    "count": 3\n  }', rows: evened(LINES.slice(0, 5)), 'k k': '5' },
});

// ----------------------------------------------------------------- two servers

/** What a server said to a request. */
type Said = Record<string, unknown>;

interface Side {
  tab: Tab;
  isDemo: boolean;
  /** The same with the folder of the demo in each path, and without what differs in each run. */
  plain(value: unknown): Said;
  /** The path of a file in the folder of the files. */
  pathOf(name: string): string;
  open(name: string): Promise<FileId>;
  /** The answer, or the code and the sentence of the refusal. */
  ask<O extends Op>(op: O, fields: Fields<O>): Promise<Said>;
  /** A request that no page sends. */
  askWrong(op: string, fields: object): Promise<Said>;
  /** All records of a container as they look now, or the refusal. */
  look(file: FileId, container?: readonly (string | number)[], text?: string): Promise<unknown>;
}

const LIBRARY = 'The message cannot be read: ';

function sideOf(server: Server, folder: string, isDemo: boolean): Side {
  const { tab } = server;
  /** Paths begin with the folder, which is another one in each server. */
  const plain = (value: unknown): Said =>
    JSON.parse(
      JSON.stringify(value).replaceAll(JSON.stringify(folder.slice(0, -1)).slice(1, -1), '/data'),
      (key, one) => (key === 're' || key === 'elapsed' ? undefined : one),
    ) as Said;
  const refusalOf = (error: unknown): Said => {
    if (!(error instanceof Refused)) throw error;
    const { code, message, span } = error;
    // What stands behind the colon are words of a library.
    const isOfLibrary = code === 'bad_request' && message.startsWith(LIBRARY);
    return plain({ code, message: isOfLibrary ? LIBRARY : message, ...(span ? { span } : {}) });
  };
  const askWrong = async (op: string, fields: object) => {
    try {
      return plain(await tab.ask(op as Op, fields as never));
    } catch (error) {
      return refusalOf(error);
    }
  };
  return {
    ...{ tab, isDemo, plain, askWrong },
    pathOf: (name) => folder + name,
    open: async (name) => (await server.openPath?.(folder + name)) ?? 0,
    ask: (op, fields) => askWrong(op, fields),
    look: async (file, container = [], text) => {
      const spec = text === undefined ? null : { mode: 'filter' as const, text };
      try {
        const { view } = await tab.ask('view.open', { file, container: [...container], spec });
        const { records } = await tab.window(view.id, { fraction: 0 }, 1, 500);
        await tab.ask('view.close', { view: view.id });
        return plain(records);
      } catch (error) {
        return refusalOf(error);
      }
    },
  };
}

/** The demo and the program, each with these files. */
async function onBoth<T>(
  samples: readonly SampleFile[],
  run: (sides: readonly [Side, Side]) => Promise<T>,
  options: Omit<DemoOptions, 'samples'> = {},
): Promise<T> {
  // The program says where a link leads to, and the temporary folder of a Mac lies behind one.
  const parent = await realpath(await mkdtemp(join(tmpdir(), 'bigjson-changes-')));
  // It has the name of the one in the demo, which some sentences say.
  const folder = join(parent, 'data', '/');
  const servers: Server[] = [];
  try {
    await mkdir(folder);
    for (const sample of samples) await writeFile(folder + sample.name, bytesOf(sample));
    const [ofDemo, ofProgram] = [demo(options, [...samples]), await program()];
    servers.push(ofDemo, ofProgram);
    const sides = [sideOf(ofDemo, DEMO_FOLDER, true), sideOf(ofProgram, folder, false)] as const;
    for (const { tab } of sides) {
      await tab.ask('hello', {});
      // So that the files of a test have the same ids.
      for (const name of ['events', 'users', 'orders'] as const) await tab.open(name);
    }
    return await run(sides);
  } finally {
    await Promise.all(servers.map((server) => server.stop()));
    await rm(parent, { recursive: true, force: true, maxRetries: 5 });
  }
}

/** Does the same on both, and compares what it gives. `about` says what was done when they differ. */
async function compare<T>(
  sides: readonly [Side, Side],
  ask: (side: Side) => Promise<T>,
  about = '',
): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(sides.map(ask));
  expect(ofDemo, about).toEqual(ofProgram);
  return ofProgram as T;
}

/**
 * A step on both. Which records may look different after a bulk change each server finds out in its
 * own way: some more are never wrong, nor is `null` for "any record". So with `isBulk` they are not
 * compared: `checkTouched` looks whether one is missing. After a single change both name the same
 * ones, and `null` is wrong when the other one can name them.
 */
async function compareStep<T extends { told?: { touched: unknown } }>(
  sides: readonly [Side, Side],
  ask: (side: Side) => Promise<T>,
  about = '',
  isBulk = false,
): Promise<T> {
  const asked = Promise.all(sides.map(ask));
  const [ofDemo, ofProgram] = await asked.catch((error: Error) => {
    error.message += ` after ${about}`;
    throw error;
  });
  if (ofDemo?.told && ofProgram?.told && isBulk) {
    ofDemo.told.touched = ofProgram.told.touched;
  }
  expect(ofDemo, about).toEqual(ofProgram);
  return ofProgram as T;
}

/** Each record that looks different after a step is named, or `touched` is `null`. */
function checkTouched(
  before: unknown,
  after: unknown,
  touched: readonly string[] | null,
  about: string,
): void {
  if (touched === null) return;
  const looks = (rows: unknown) =>
    new Map(Array.isArray(rows) ? (rows as ViewRecord[]).map((row) => [row.id, JSON.stringify(row)]) : []);
  const [old, now] = [looks(before), looks(after)];
  const other = [...new Set([...old.keys(), ...now.keys()])].filter((id) => old.get(id) !== now.get(id));
  expect(touched, about).toEqual(expect.arrayContaining(other));
}

const same = <T>(samples: readonly SampleFile[], ask: (side: Side) => Promise<T>): Promise<T> =>
  onBoth(samples, (sides) => compare(sides, ask));

type Path = readonly (string | number)[];

/** One after the other: a tab knows the parts of a window by the number of its last request. */
async function inTurn<T, R>(all: readonly T[], ask: (one: T) => Promise<R>): Promise<R[]> {
  const given: R[] = [];
  for (const one of all) given.push(await ask(one));
  return given;
}

/** The ids of the records of a container. */
const idsIn = async (side: Side, file: FileId, container: Path = []) =>
  ((await side.look(file, container)) as ViewRecord[]).map(({ id }) => id);

// ----------------------------------------------------------------------- steps

/** A view with a filter that a test holds open. */
interface Watched {
  file: FileId;
  view: number;
}

const watch = async (side: Side, file: FileId, container: Path, text: string, within?: StageFilter[]) => {
  const mark = side.tab.mark();
  const spec = { mode: 'filter' as const, text, ...(within && { within }) };
  const { view } = await side.tab.ask('view.open', { file, container: [...container], spec });
  await countAfter(side, mark, view.id);
  return { file, view: view.id };
};

const countAfter = (side: Side, mark: number, view: number) =>
  side.tab.after(
    mark,
    `count of view ${view}`,
    (one) => 'ev' in one && one.ev === 'view.count' && one.view === view && one.done,
  );

/** What a view lists, from the first record and from the last one. */
async function listedIn(side: Side, view: number) {
  const listed: unknown[] = [];
  for (const [fraction, dir] of [
    [0, 1],
    [1, -1],
  ] as const) {
    try {
      listed.push(side.plain((await side.tab.window(view, { fraction }, dir, 500)).records));
    } catch (error) {
      if (!(error instanceof Refused)) throw error;
      listed.push(error.code);
    }
  }
  return listed;
}

/**
 * Makes one step, and waits until each view has followed it. Gives the answer, what all tabs are
 * told, the counts and what the views list.
 */
async function step<O extends Op>(
  side: Side,
  op: O,
  fields: Fields<O> & { file: FileId },
  views: Watched[] = [],
) {
  const { file } = fields;
  const { tab } = side;
  const before = await tab.ask('change.list', { file });
  const mark = tab.mark();
  const answer = await side.ask(op, fields);
  const list = await tab.ask('change.list', { file });
  if (list.rev === before.rev) return { answer, list: side.plain(list) };
  const told = await tab.after(
    mark,
    `changes.updated ${list.rev}`,
    (one) => 'ev' in one && one.ev === 'changes.updated' && one.file === file && one.rev === list.rev,
  );
  if (!('ev' in told) || told.ev !== 'changes.updated') throw new Error('unreachable');
  const here = views.filter((one) => one.file === file);
  const counts = await Promise.all(here.map(({ view }) => countAfter(side, mark, view)));
  return {
    answer,
    list: side.plain(list),
    told: { ...told, touched: told.touched?.toSorted() ?? null },
    // Each server has numbers of its own for the views.
    counts: counts.map((count) => side.plain({ ...count, view: 0 })),
    listed: await inTurn(here, ({ view }) => listedIn(side, view)),
  };
}

// ----------------------------------------------------------------------- tests

describe('requests that no page sends', () => {
  it('a message with a wrong form is refused before anything else', async () => {
    const said = await same([lines], async (side) => {
      const file = await side.open('lines.jsonl');
      const { view } = await side.tab.ask('view.open', { file, container: [], spec: null });
      const at = { file, container: [] };
      const change = { container: [], id: '0' };
      const window = { view: view.id, from: { number: 1 }, dir: 1, count: 2, inclusive: true };
      const wrong: [string, object][] = [
        ['nonsense', {}],
        ['view.open', { ...at, spec: { mode: 'schema', schema: '{}', show: 'nonsense' } }],
        ['view.open', { ...at, spec: { mode: 'other' } }],
        ['view.open', { ...at, spec: { mode: 'filter' } }],
        ['view.open', { file, container: 'x', spec: null }],
        ['view.open', at],
        ['view.open', { ...at, file: 'x', spec: null }],
        ...[
          { number: -1 },
          { number: 1.5 },
          {},
          { fraction: 'x' },
          { id: 5 },
          { number: 1, id: '0' },
          null,
          'x',
        ].map((from): [string, object] => ['view.window', { ...window, from }]),
        ['view.window', { ...window, dir: 2 }],
        ['view.window', { ...window, count: -2 }],
        ['view.window', { ...window, inclusive: undefined }],
        // Before it is looked for.
        ['view.window', { ...window, view: 9_999, from: { number: -1 } }],
        ['container.find', { ...at, file: 99 }],
        ['container.find', { ...at, path: [] }],
        ['container.named', { file, name: 5 }],
        ['view.hint', { view: view.id }],
        ['session.mend', { files: ['/x'], how: 'bad' }],
        ['session.open', {}],
        ['session.create', { name: 'x', files: 'zz' }],
        ['session.create', { name: 3, files: 'none' }],
        ['file.open', { path: side.pathOf('lines.jsonl'), as: 'zz' }],
        ['file.reload', { file, as: 'zz' }],
        ...[
          { kind: 'nope' },
          { kind: 'set', ...change },
          { kind: 'delete', container: [], id: 5 },
          { kind: 'rename', ...change, path: ['n'], to: 'b', nth: -1 },
          { kind: 'bulk', view: view.id, action: { op: 'nope' } },
          // Half of a pair that stands alone is no text.
          { kind: 'set', ...change, path: ['tag'], text: '"\ud800"' },
          { kind: 'rename', ...change, path: ['tag'], to: '\ud800' },
          { kind: 'insert', container: [], after: null, text: '"\udc00x"' },
        ].map((change): [string, object] => ['change.add', { file, change }]),
        ['change.revert', { file, seq: -1 }],
        ...(
          [
            ['theme', 'blue'],
            ['theme', null],
            ['wrap', 1],
            ['depth', 'x'],
            ['depth', -1],
            ['depth', 1.5],
            ['depth', 9_999_999_999],
            ['colours', null],
            ['zzz', 3],
            ['history', []],
            ['historyUse', 3],
            ['historyStar', { text: 'a' }],
            ['historyStar', null],
            ['historyClear', null],
            ['historyClear', undefined],
            ['queryUse', null],
          ] as const
        ).map(([key, value]): [string, object] => ['prefs.set', { key, value }]),
      ];
      const said: [string, Said][] = [];
      for (const [op, fields] of wrong)
        said.push([JSON.stringify(side.plain([op, fields])), await side.askWrong(op, fields)]);
      // Nothing of it has reached the preferences.
      return { said, prefs: await side.ask('prefs.get', {}), list: await side.ask('change.list', { file }) };
    });
    for (const [asked, { code }] of said.said) expect(code, asked).toBe('bad_request');
  });
});

// -------------------------------------------------------------- the five of the plan

/** New texts for a value or a record. */
const TEXTS = {
  ...{
    number: ' 9 ',
    list: '[1,2, 3]',
    lines: '{"a" :[1,\n 2 ]}',
    wide: '{"a" : 1}',
    half: String.raw`"\ud800"`,
  },
  ...{ fault: '{', empty: '', two: '1 2', mark: '\ufeff1' },
};

describe('the demo server and the program', () => {
  it('each request goes round', async () => {
    await onBoth([lines, orders], async (sides) => {
      const files = await compare(sides, async (side) => [
        await side.open('lines.jsonl'),
        await side.open('orders.json'),
      ]);
      const [first = 0, second = 0] = files;
      const at = await compare(sides, (side) => idsIn(side, first));
      const of = await compare(sides, (side) => idsIn(side, second));
      const items = await compare(sides, (side) => idsIn(side, first, [at[0] as string, 'items']));
      const rows = await compare(sides, (side) => idsIn(side, second, [of[2] as string]));
      // A page changes only what it has seen.
      const views = await compare(sides, async (side) => [
        await watch(side, first, [], 'n < 3'),
        await watch(side, first, [], '', [{ text: 'tag == "a"', rest: true }]),
        await watch(side, second, [of[2] as string], 'len(.) > 0'),
      ]);
      const inLine = (index: number, more: object) => ({ container: [], id: at[index] ?? '', ...more });
      const inOrders = (index: number, more: object) => ({ container: [], id: of[index] ?? '', ...more });
      const inItems = { container: [at[0], 'items'] };
      const inRows = { container: [of[2]] };
      const set = (more: object) => ({ kind: 'set', ...more });
      const rename = (more: object) => ({ kind: 'rename', ...more });
      const replace = (more: object) => ({ kind: 'replace', ...more });
      const insert = (more: object) => ({ kind: 'insert', container: [], ...more });
      const kinds = (more: object) => [
        { kind: 'duplicate', ...more },
        { kind: 'delete', ...more },
      ];
      const inFirst: object[] = [
        // Only a bulk change adds a member that is not there.
        set(inLine(0, { path: ['new'], text: '1' })),
        ...[
          ['o', 'y'],
          ['zz', 'y'],
          ['o', 'x'],
        ].map((path) => set(inLine(1, { path, text: '1' }))),
        set(inLine(2, { path: ['items', 0], text: '1' })),
        ...[[2], ['a'], [0], [1], []].flatMap((path) =>
          Object.values(TEXTS).map((text) => set(inLine(3, { path, text }))),
        ),
        ...Object.values(TEXTS).flatMap((text) => [
          replace(inLine(3, { text })),
          replace(inLine(5, { text })),
          insert({ after: null, text }),
          insert({ after: at[1], text }),
          insert({ after: at[5], text }),
        ]),
        replace(inLine(3, { text: '[1,2]' })),
        ...['zz', '5', `${at[0]}+7`].map((after) => insert({ after, text: '1' })),
        // Members with one name.
        set(inLine(4, { path: ['a'], text: '5' })),
        ...[undefined, 1, 2, 3, 0].map((nth) => rename(inLine(4, { path: ['a'], to: 'b', nth }))),
        ...['n', 'a', 'x\n"\\'].map((to) => rename(inLine(4, { path: ['a'], to }))),
        ...[['items', 0], [], ['zz'], ['zz', 'y'], ['tag', 'y'], ['items']].map((path) =>
          rename(inLine(0, { path, to: 'w' })),
        ),
        ...[1, 5].flatMap((index) => kinds(inLine(index, {}))),
        set(inLine(5, { path: ['n'], text: '1' })),
        rename(inLine(5, { path: ['n'], to: 'm' })),
        ...['7', 'abc', '0+7', 'start+1'].flatMap((id) => kinds({ container: [], id })),
        { kind: 'delete', container: ['zz'], id: '0' },
        { kind: 'delete', container: [at[0], 'n'], id: '0' },
        { kind: 'delete', container: [at[0], 'items'], id: 'zz' },
        set({ container: ['abc'], id: 'x', path: [], text: '{' }),
        // The path is looked at before the text.
        set(inLine(0, { path: ['zz'], text: '{' })),
        // A list inside of a record.
        ...kinds({ ...inItems, id: items[1] }),
        ...[null, items[1]].map((after) => insert({ ...inItems, after, text: '{ "p": 5}' })),
        ...[['p'], []].map((path) => set({ ...inItems, id: items[1], path, text: '{"q" :8}' })),
        insert({ container: [at[2], 'items'], after: null, text: '5' }),
        insert({ container: [at[0]], after: null, text: '5' }),
      ];
      const inSecond: object[] = [
        ...Object.values(TEXTS).flatMap((text) => [
          set(inOrders(0, { path: [], text })),
          set(inOrders(1, { path: ['count'], text })),
          replace(inOrders(1, { text })),
          set(inOrders(2, { path: [1, 'n'], text })),
          set(inOrders(2, { path: [1], text })),
          set({ ...inRows, id: rows[1], path: ['o'], text }),
        ]),
        ...['x', 'meta', 'made'].map((to) => rename(inOrders(0, { path: [], to }))),
        ...[1, 2].map((nth) => rename(inOrders(0, { path: [], to: 'x', nth }))),
        rename(inOrders(2, { path: [1, 'n'], to: 'x' })),
        rename(inOrders(2, { path: [1], to: 'x' })),
        set(inOrders(2, { path: [99], text: '7' })),
        insert({ after: null, text: '1' }),
        ...[0, 2].flatMap((index) => kinds(inOrders(index, {}))),
        ...kinds({ ...inRows, id: rows[1] }),
      ];
      const told = new Set<unknown>();
      for (const [file, changes, inside] of [
        [
          first,
          inFirst,
          [
            [at[0], 'items'],
            [at[2], 'items'],
          ],
        ],
        [second, inSecond, [[of[2]], [of[2], 0, 'items']]],
      ] as const) {
        for (const change of changes) {
          const about = JSON.stringify(change);
          const { answer } = await compareStep(
            sides,
            async (side) => ({
              ...(await step(side, 'change.add', { file, change: change as Change }, views)),
              looks: await inTurn([[], ...inside], (path) => side.look(file, path as Path)),
              found: await inTurn([['items'], ['w'], ['items', 1], [0, 'items'], []], (path) =>
                side.ask('container.find', {
                  file,
                  container: [],
                  record: (file === first ? at[0] : of[2]) ?? '',
                  path,
                }),
              ),
            }),
            about,
          );
          told.add(answer.code);
          if (answer.seq)
            await compareStep(
              sides,
              (side) => step(side, 'change.undo', { file }, views),
              `undo of ${about}`,
            );
        }
      }
      expect(told).toEqual(new Set([undefined, 'bad_id', 'change_refused', 'container_gone', 'exists']));
    });
  });

  it('a list is found by its name', async () => {
    await onBoth([lines, orders], async (sides) => {
      for (const { name, content } of [lines, orders]) {
        const file = await compare(sides, (side) => side.open(name));
        const names = Array.isArray(content) ? content.map(({ key }) => key) : ['n', 'items'];
        const found = await compare(sides, (side) =>
          inTurn([...names, 'nothing', ''], (key) => side.ask('container.named', { file, name: key })),
        );
        const isDocument = Array.isArray(content);
        expect(found.some((answer) => 'container' in (answer as object))).toBe(isDocument);
      }
    });
  });

  it('each step is told to all views', async () => {
    await onBoth([lines], async (sides) => {
      const file = await compare(sides, (side) => side.open('lines.jsonl'));
      const at = await compare(sides, (side) => idsIn(side, file));
      const views = await compare(sides, async (side) => [
        await watch(side, file, [], 'n < 3'),
        await watch(side, file, [], 'tag == "a"'),
        await watch(side, file, [], '', [{ text: 'tag == "a"', rest: true }]),
        await watch(side, file, [at[0] as string, 'items'], '$line < 3'),
      ]);
      const [under = 0, tagged = 0, rest = 0, inside = 0] = views.map(({ view }) => view);
      const go = (op: 'change.undo' | 'change.redo' | 'change.discard') =>
        compareStep(sides, (side) => step(side, op, { file }, views), op, true);
      const add = (change: object) =>
        compareStep(
          sides,
          (side) => step(side, 'change.add', { file, change: change as Change }, views),
          JSON.stringify(change),
          true,
        );
      const revert = (seq: number) =>
        compareStep(
          sides,
          (side) => step(side, 'change.revert', { file, seq }, views),
          `revert ${seq}`,
          true,
        );
      const bulk = (view: number, action: BulkAction) => add({ kind: 'bulk', view, action });
      const inLine = (index: number, more: object) => ({ container: [], id: at[index], ...more });

      await add({ kind: 'set', ...inLine(0, { path: ['n'], text: '9' }) });
      await add({ kind: 'set', ...inLine(1, { path: ['tag'], text: '"a"' }) });
      // It never matched, so it is not kept.
      await add({ kind: 'insert', container: [], after: at[1], text: '{"n":7,"tag":"z"}' });
      const { answer } = await add({
        kind: 'insert',
        container: [],
        after: at[1],
        text: '{"n":1,"tag":"a"}',
      });
      const id = answer.id as string;
      await add({ kind: 'set', container: [], id, path: ['n'], text: '50' });
      await add({ kind: 'delete', ...inLine(2, {}) });
      await add({ kind: 'delete', container: [], id });
      for (const op of ['change.undo', 'change.undo', 'change.redo'] as const) await go(op);
      await bulk(tagged, { op: 'set', path: 'tag', text: '"b"' });
      await bulk(under, { op: 'set', path: 'zz.y', text: '1' });
      await bulk(under, { op: 'set', path: 'new', text: ' {"a" : 1} ' });
      await bulk(under, { op: 'set', path: 'line', text: '{"a" :\n 1}' });
      await bulk(under, { op: 'rename', path: 'n', to: 'tag' });
      await bulk(under, { op: 'remove', path: 'nothing' });
      await bulk(rest, { op: 'delete' });
      await bulk(rest, { op: 'delete' });
      await revert(1);
      await revert(3);
      await revert(9_999);
      for (const op of [
        'change.discard',
        'change.discard',
        'change.undo',
        'change.redo',
        'change.redo',
      ] as const)
        await go(op);
      // Reverting the only change ends what is kept, as "Discard all" does.
      const only = await add({ kind: 'set', ...inLine(0, { path: ['n'], text: '9' }) });
      await revert(only.answer.seq as number);
      // The list on the screen goes with the record around it, and comes back.
      for (const change of [
        { kind: 'delete', ...inLine(0, {}) },
        { kind: 'replace', ...inLine(0, { text: '7' }) },
      ]) {
        await add(change);
        await bulk(inside, { op: 'set', path: 'p', text: '1' });
        await compare(sides, (side) =>
          side.ask('view.open', { file, container: [at[0] as string, 'items'], spec: null }),
        );
        await go('change.undo');
      }
      // Wrong actions, and views that cannot be used.
      const all = await compare(sides, async (side) => {
        const { view } = await side.tab.ask('view.open', { file, container: [], spec: null });
        return view.id;
      });
      const actions: BulkAction[] = [
        ...[' 5 ', '{"a":\n1}', '{'].map((text): BulkAction => ({ op: 'set', path: 'items[].p', text })),
        ...['o.x', 'a..b', ''].map((path): BulkAction => ({ op: 'set', path, text: '1' })),
        ...['tag', 'items', '[]', '[0]', '$line'].map((path): BulkAction => ({ op: 'remove', path })),
        ...['items[]', '', 'tag'].map((path): BulkAction => ({ op: 'rename', path, to: 'n' })),
        { op: 'delete' },
      ];
      for (const view of [under, tagged, rest, inside, all, 9_999]) {
        for (const action of actions) {
          const about = JSON.stringify([view, action]);
          await compare(sides, (side) => side.ask('bulk.preview', { view, action }), about);
          const { answer } = await bulk(view, action);
          if (answer.seq) await go('change.undo');
        }
      }
      // A window from a new record that is not there any more starts beside it.
      for (const [from, dir] of [`${at[0]}+99`, 'start+99', '5+1'].flatMap(
        (from) =>
          [
            [from, 1],
            [from, -1],
          ] as const,
      )) {
        const fields = { view: all, from: { id: from }, dir, count: 2, inclusive: true };
        await compare(sides, (side) => side.ask('view.window', fields), JSON.stringify(fields));
      }
      // The page asks for the profile again after a bulk change, and hears that it is another one.
      await compare(sides, async (side) => {
        const mark = side.tab.mark();
        await step(
          side,
          'change.add',
          { file, change: { kind: 'bulk', view: under, action: { op: 'delete' } } },
          views,
        );
        await side.tab.after(
          mark,
          'profile',
          (one) => 'ev' in one && one.ev === 'profile.ready' && one.file === file,
        );
      });
    });
  });

  /** The first change is taken back: the text of the bulk change comes to another member with the name. */
  it('an edit never goes to another member', async () => {
    type Made =
      ['delete', number] | ['rename', number, string] | ['set', Path, string] | ['bulk', BulkAction];
    const all = (path: string, text: string): Made => ['bulk', { op: 'set', path, text }];
    const twice: Made[] = [
      ['delete', 0],
      ['rename', 1, 'n'],
    ];
    const added: Made[] = [
      ['bulk', { op: 'remove', path: 'n' }],
      ['rename', 0, 'n'],
    ];
    const histories: [line: string, steps: Made[], after: string, rests: boolean][] = [
      ['{"n":1,"o":{}}', [...twice, all('n', 'null'), ['set', ['n'], '9']], '{"n":null,"o":9}', false],
      [
        '{"n":1,"o":{}}',
        [...twice, all('n', '{"x":1}'), ['set', ['n', 'x'], '9']],
        '{"n":{"x":1},"o":{}}',
        true,
      ],
      [
        '{"n":1,"o":{}}',
        [...twice, all('n', '{"x":1}'), all('n.y', '{"z":2}'), ['set', ['n', 'y', 'z'], '9']],
        '{"n":{"x":1,"y":{"z":2}},"o":{}}',
        true,
      ],
      [
        '{"n":0,"o":{}}',
        [...twice, all('n', '1'), all('n', 'null'), ['set', ['n'], '9']],
        '{"n":null,"o":9}',
        false,
      ],
      // The text that was there goes on being the value.
      [
        '{"a":{"b":1}}',
        [['set', ['a'], '{}'], all('a.b', '2'), ['set', ['a', 'b'], '3']],
        '{"a":{"b":3}}',
        false,
      ],
      [
        '{"c":1}',
        [['rename', 0, 'p'], all('p', '{"m":1}'), ['set', ['p', 'm'], '5']],
        '{"c":1,"p":{"m":5}}',
        false,
      ],
      [
        '{"c":1}',
        [['rename', 0, 'p'], all('p', '0'), all('p', '{"m":1}'), ['set', ['p', 'm'], '5']],
        '{"c":1,"p":{"m":5}}',
        false,
      ],
      [
        '{"p":1}',
        [['bulk', { op: 'remove', path: 'p' }], all('p', '0'), all('p', '{"m":1}'), ['set', ['p', 'm'], '5']],
        '{"p":{"m":5}}',
        false,
      ],
    ];
    // The other member is one that an earlier bulk change has added: the second change is taken back.
    const second: typeof histories = [
      [
        '{"o":{}}',
        [all('n', '0'), ...added, all('n', 'null'), ['set', ['n'], '9']],
        '{"o":9,"n":null}',
        false,
      ],
      [
        '{"o":{}}',
        [all('n', '0'), ...added, all('n', '{"x":1}'), ['set', ['n', 'x'], '9']],
        '{"o":{},"n":{"x":1}}',
        true,
      ],
    ];
    // The text was a new member, and then it takes the place of a value that a bulk change has brought.
    second.push([
      '{"o":0}',
      [all('o', '{"n":1}'), all('o', '{}'), all('o.n', '2'), ['set', ['o', 'n'], '5']],
      '{"o":{"n":5}}',
      false,
    ]);
    // Each bulk change gives the item one more name, and the program keeps not all of very many.
    const many: typeof histories = [
      [
        '{"l":[0]}',
        [
          ...['1', '2', '3', '4', '{"n":1}', '{}'].map((text) => all('l[0]', text)),
          all('l[0].n', '2'),
          ['set', ['l', 0, 'n'], '5'],
        ],
        '{"l":[{"n":5}]}',
        false,
      ],
    ];
    const cases = [
      ...histories.map((one) => [0, ...one] as const),
      ...second.map((one) => [1, ...one] as const),
      ...many.map((one) => [5, ...one] as const),
    ];
    const samples = cases.map(([, line], at) => linesOf(`members-${at}.jsonl`, [line]));
    await onBoth(samples, async (sides) => {
      for (const [at, [back, , steps, after, rests]] of cases.entries()) {
        const said = await compare(
          sides,
          async (side) => {
            const file = await side.open(`members-${at}.jsonl`);
            const members = await idsIn(side, file, ['0']);
            const { view } = await watch(side, file, [], 'n or not n');
            const seqs: number[] = [];
            for (const [kind, what, to] of steps) {
              const of = typeof what === 'number' && { container: ['0'], id: members[what] };
              const change = {
                ...{ delete: { kind, ...of }, rename: { kind, ...of, path: [], to } },
                ...{ set: { kind, container: [], id: '0', path: what, text: to } },
                ...{ bulk: { kind, view, action: what } },
              }[kind];
              const { answer } = await step(side, 'change.add', { file, change: change as Change }, [
                { file, view },
              ]);
              seqs.push(answer.seq as number);
            }
            await step(side, 'change.revert', { file, seq: seqs[back] as number });
            const { changes } = await side.tab.ask('change.list', { file });
            const [row] = (await side.look(file)) as ViewRecord[];
            // What rests is left out of the file.
            await side.tab.ask('save', { file });
            const [saved] = (await side.look(file)) as ViewRecord[];
            return {
              text: row?.text,
              saved: saved?.text,
              rests: changes.filter((one) => one.rests).map(({ seq }) => seq === seqs.at(-1)),
            };
          },
          JSON.stringify(steps),
        );
        expect(said, JSON.stringify(steps)).toEqual({
          text: after,
          saved: after,
          rests: rests ? [true] : [],
        });
      }
    });
  });

  /** More with `BIGJSON_RANDOM`: that many times as many seeds. `_FROM`: those of so many rounds later. */
  const TIMES = Number(process.env.BIGJSON_RANDOM ?? 1);
  const FROM = Number(process.env.BIGJSON_RANDOM_FROM ?? 0);
  it('200 random steps', { timeout: 300_000 * TIMES }, async () => {
    for (let round = 0; round < TIMES; round++) await randomSteps(SEEDS * (FROM + round), randomRun);
  });

  it('a saved file is the same', { timeout: 60_000 * TIMES }, async () => {
    for (let round = 0; round < TIMES; round++) {
      await randomSteps(SEEDS * (FROM + round), async (sides, sample, seed) => {
        const file = await compare(sides, (side) => side.open(sample.name));
        const roll = dice(seed + 55_555);
        // The second save is one of what the first one has made.
        for (let saves = 0; saves < 3; saves++) {
          const steps = await randomRound(sides, { ...{ file, sample, seed, roll }, steps: 12 });
          const about = `seed ${seed}, save ${saves}, after\n${steps.join('\n')}`;
          const to = saves === 1 ? `new-${seed}` : null;
          const text = await savedAlike(sides, { file, sample, roll, to }, about);
          // And it is what it is said to be.
          for (const one of sample.kind === 'json' ? [text] : text.trimEnd().split('\n')) {
            if (one !== '') JSON.parse(one);
          }
        }
      });
    }
  });

  it('what leaves the server', async () => {
    const closed = linesOf('closed.jsonl', ['1', '2']);
    const other = linesOf('other.jsonl', ['{"n":1}']);
    await onBoth([lines, orders, other, closed], async (sides) => {
      const [first = 0, second = 0, third = 0] = await compare(sides, async (side) => [
        await side.open('lines.jsonl'),
        await side.open('orders.json'),
        await side.open('other.jsonl'),
      ]);
      await compare(sides, async (side) => side.ask('file.close', { file: await side.open('closed.jsonl') }));
      /** What each server answers, and what all tabs hear of it but for the counts. */
      const same = <O extends Op>(op: O, fields: (side: Side) => Fields<O>) =>
        compare(sides, (side) => side.ask(op, fields(side)), JSON.stringify([op, fields(sides[0])]));
      const seen = () =>
        compare(sides, async (side) => {
          for (const file of [first, second, third]) {
            await side.ask('view.open', { file, container: [], spec: null });
          }
          return null;
        });
      await seen();
      const [zero = '', one = ''] = await compare(sides, (side) => idsIn(side, first));
      const remove = { file: first, change: { kind: 'delete', container: [], id: one } as Change };

      // The demo makes no file. What is in it the tests of the program say.
      await compare(sides, async (side) => {
        const { download, code } = await side.ask('changes.export', { file: first });
        return [typeof download, code];
      });
      await same('changes.export', () => ({ file: 99 }));

      // With changes an index is not built again, whether or not there is a session.
      await same('change.add', () => remove);
      await same('index.rebuild', () => ({ file: first }));
      await same('index.rebuild', () => ({ file: first, drop: 0 }));
      await compare(sides, async (side) => {
        const { code } = await side.ask('session.create', { name: 'one', files: 'current' });
        return code;
      });
      await same('index.rebuild', () => ({ file: first }));
      await same('index.rebuild', () => ({ file: 99 }));

      // A list that is not there, not a list, deleted, or in no open file.
      for (const [container, record, path] of [
        [[], zero, ['items']],
        [[], zero, ['tag']],
        [[], zero, ['no', 1]],
        [[], one, ['o']],
        [[], '7', []],
        [[], 'x', []],
        [['x'], '1', []],
        [[zero, 'items'], zero, []],
      ] as const) {
        await same('container.find', () => ({
          ...{ file: first, container: [...container], record, path: [...path] },
        }));
      }
      await same('container.find', () => ({ file: 99, container: [], record: zero, path: [] }));

      const own = async (side: Side) => (await side.tab.ask('session.list', {})).folder;
      const [ofDemo, ofProgram] = await Promise.all(sides.map(own));
      const folderOf = ({ isDemo }: Side) => (isDemo ? ofDemo : ofProgram) as string;
      const NAMES = ['', '.', '/', 'none/x.jsonl'];
      const IN_FOLDER = ['', '.', 'none/x.jsonl', 'other.jsonl', 'lines.jsonl', 'closed.jsonl', '..'];
      const targets = (side: Side) => [...NAMES, ...IN_FOLDER.map(side.pathOf), side.pathOf('').slice(0, -1)];
      const views = await Promise.all(
        sides.map(
          async ({ tab }) => (await tab.ask('view.open', { file: first, container: [], spec: null })).view.id,
        ),
      );
      for (const at of targets(sides[0]).keys()) {
        for (const overwrite of [false, true]) {
          const to = (side: Side) => ({ path: targets(side)[at] as string, overwrite });
          // The path of a closed file is free with `overwrite`: see below.
          if (overwrite && to(sides[0]).path.endsWith('closed.jsonl')) continue;
          await same('save.as', (side) => ({ file: first, ...to(side) }));
          await same('export', (side) => ({
            ...{ view: views[side.isDemo ? 0 : 1] as number, format: 'jsonl', ...to(side) },
          }));
        }
      }
      await same('save.as', () => ({ file: 99, path: '/x', overwrite: true }));
      // Where bigjson keeps its own files nothing is saved, and nothing exported.
      await compare(sides, (side) =>
        side.ask('save.as', { file: first, path: `${folderOf(side)}/x.jsonl`, overwrite: true }),
      );
      await compare(sides, (side) => {
        const view = views[side.isDemo ? 0 : 1] as number;
        return side.ask('export', {
          view,
          format: 'jsonl',
          path: `${folderOf(side)}/x.jsonl`,
          overwrite: true,
        });
      });
      // Nothing of all this has changed anything.
      await same('change.list', () => ({ file: first }));

      const roll = dice(1);
      await savedAlike(sides, { file: first, sample: lines, roll, to: 'new.jsonl' }, 'a new path');
      await seen();
      await same('save.as', (side) => ({
        ...{ file: second, path: side.pathOf('new.jsonl'), overwrite: true },
      }));
      // The path of before is free again, but something is there.
      await same('save.as', (side) => ({
        ...{ file: second, path: side.pathOf('lines.jsonl'), overwrite: false },
      }));
      await same('change.add', () => ({
        ...{ file: third, change: { kind: 'insert', container: [], after: null, text: '7' } as Change },
      }));
      await savedAlike(
        sides,
        { file: third, sample: other, roll, to: 'closed.jsonl', overwrite: true },
        'an existing path',
      );
    });
  });

  it('what would be lost is asked for', async () => {
    await onBoth([lines, orders], async (sides) => {
      const [first = 0, second = 0] = await compare(sides, async (side) => [
        await side.open('lines.jsonl'),
        await side.open('orders.json'),
      ]);
      const same = <O extends Op>(op: O, fields: Fields<O>) =>
        compare(
          sides,
          async (side) => {
            const answer = await side.ask(op, fields);
            // Each server makes its own ids for sessions.
            return answer.session
              ? { ...answer, session: { ...(answer.session as object), id: '' } }
              : answer;
          },
          JSON.stringify([op, fields]),
        );
      const files = () =>
        compare(sides, async (side) => {
          const { files, session } = await side.ask('hello', {});
          // The samples of the demo that are open from the start are others than the files of the program.
          const own = (files as { id: number; name: string; pending: number }[]).filter(
            ({ id }) => id >= first,
          );
          return [
            own.map(({ name, pending }) => [name, pending]),
            (session as { name: string } | null)?.name,
          ];
        });
      const see = () =>
        compare(sides, async ({ tab }) => {
          for (const file of [first, second]) await tab.ask('view.open', { file, container: [], spec: null });
        });
      const insert = async (file: FileId) => {
        const change: Change =
          file === first
            ? { kind: 'insert', container: [], after: null, text: '1' }
            : { kind: 'set', container: [], id: '4', path: [], text: '1' };
        await same('change.add', { file, change });
        return sides[1].tab.ask('change.list', { file }).then(({ rev }) => rev);
      };
      const make = (name: string, force = false) => same('session.create', { name, files: 'none', force });

      await see();
      const rev = await insert(first);
      for (const op of ['file.close', 'file.reload', 'index.rebuild'] as const) {
        for (const drop of [undefined, rev - 1, rev + 1]) {
          expect((await same(op, { file: first, ...(drop !== undefined && { drop }) })).code).toBe('busy');
        }
      }
      // Leaving: the yes of a tab that was asked nothing, one that is too old, and the right one.
      expect((await make('a', true)).code).toBe('busy');
      await insert(second);
      expect((await make('a', true)).code).toBe('busy');
      await insert(first);
      expect((await make('a', true)).code).toBe('busy');
      expect((await make('a')).code).toBe('busy');
      await same('session.open', { session: 'no', force: true });
      // A session of the files that are open closes none, and is another one than the question was about.
      await same('session.create', { name: 'open', files: 'current' });
      await files();
      expect((await make('a', true)).code).toBe('busy');
      await files();
      expect((await make('a', true)).code).toBeUndefined();
      await files();

      // Reading again, closing and the last switch, each with a yes to what is there.
      const [again = 0] = await compare(sides, async (side) => [await side.open('lines.jsonl')]);
      const change: Change = { kind: 'insert', container: [], after: null, text: '1' };
      for (const op of ['file.reload', 'file.close'] as const) {
        await compare(sides, async ({ tab }) => {
          await tab.ask('view.open', { file: again, container: [], spec: null });
        });
        await same('change.add', { file: again, change });
        const drop = (await sides[1].tab.ask('change.list', { file: again })).rev;
        const answer = await compare(sides, async (side) => {
          const { file, code } = await side.ask(op, { file: again, drop });
          return [code, (file as { pending: number } | undefined)?.pending];
        });
        expect(answer).toEqual([undefined, op === 'file.reload' ? 0 : undefined]);
        await files();
      }
    });
  });
});

// ---------------------------------------------------------------------- a save

/** An event of a server. */
const isEvent = <E extends ServerEvent['ev']>(message: object, ev: E): message is ServerEvent & { ev: E } =>
  'ev' in message && message.ev === ev;

/** The bytes of a file: those that the program has written, and in the demo its records at their places. */
async function textOf(side: Side, { file, sample }: { file: FileId; sample: SampleFile }, path: string) {
  if (!side.isDemo) return readFile(path, 'utf8');
  const { files } = await side.tab.ask('hello', {});
  const bytes = Buffer.alloc(files.find(({ id }) => id === file)?.size ?? 0, ' ');
  const rows = (await side.look(file)) as ViewRecord[];
  const isLines = sample.kind === 'jsonl';
  if (!isLines) {
    bytes.write(rows.length > 0 ? '{\n' : '{}\n');
    if (rows.length > 0) bytes.write('\n}\n', bytes.length - 3);
  }
  for (const [index, { id, at, key }] of rows.entries()) {
    const { text } = await side.ask('record.get', { file, container: [], record: id, full: true });
    const end = index < rows.length - 1 ? ',\n' : '';
    bytes.write(isLines ? `${text}\n` : `${JSON.stringify(key)}: ${text}${end}`, at);
  }
  return bytes.toString();
}

/** Saves on both, with some views open, and compares what is said, told and written. Gives the text. */
async function savedAlike(
  sides: readonly [Side, Side],
  what: { file: FileId; sample: SampleFile; roll: Roll; to: string | null; overwrite?: boolean },
  about: string,
): Promise<string> {
  const { file, sample, roll, to, overwrite = false } = what;
  const paths = await compare(sides, async (side) => {
    const rows = (await side.look(file)) as ViewRecord[];
    // What is in a broken record only the program lists. No page asks for it.
    const sound = rows.filter(({ valid }) => valid);
    const lists = await inTurn(sound, async ({ id }) => {
      const inside = await side.look(file, [id]);
      return Array.isArray(inside) ? [[id]] : [];
    });
    return [[], ...lists.flat()] as Path[];
  });
  const [some, other] = [roll(1_000), roll(1_000)];
  const { text } = await compare(
    sides,
    async (side) => {
      const { tab } = side;
      const views = await inTurn([...paths, ...paths], async (path) => {
        const ids = await idsIn(side, file, path);
        const { view } = await tab.ask('view.open', { file, container: [...path], spec: null });
        const [anchor = null, keep] = [ids[some % Math.max(1, ids.length)], [...ids.slice(other % 7), 'no']];
        await tab.ask('view.hint', { view: view.id, anchor, keep });
        return view.id;
      });
      const { changes } = await tab.ask('change.list', { file });
      const mark = tab.mark();
      const path = to === null ? undefined : side.pathOf(to);
      const answer = path
        ? await tab.ask('save.as', { file, path, overwrite })
        : await tab.ask('save', { file });
      const first = await tab.after(mark, 'a save', (one) => isEvent(one, 'save.progress'));
      const last = await tab.after(
        mark,
        'the end of a save',
        (one) => isEvent(one, 'save.progress') && one.done,
      );
      if (path || changes.length > 0) {
        await tab.after(mark, 'the files', (one) => isEvent(one, 'files.updated'));
      }
      const { records } = answer.file;
      if (records === null) {
        const isIndexed = (one: object) =>
          isEvent(one, 'index.progress') && one.file === file && one.done && one.container.length === 0;
        await tab.after(mark, 'the index', isIndexed);
      }
      // The numbers of the views are those of each server.
      const inOrder = (anchors: readonly Anchor[] = []) =>
        anchors.map((one) => ({ ...one, view: views.indexOf(one.view) }));
      return side.plain({
        // A document of the program is indexed again after a save.
        file: { ...answer.file, records: null },
        size: 'identity' in answer && (answer as SaveAnswer).identity.size,
        anchors: 'anchors' in answer && inOrder((answer as SaveAnswer).anchors),
        // The program joins events that a slow tab has not heard yet, so the first can be the last.
        begins: isEvent(first, 'save.progress') && (first.done || first.written === 0),
        told: { ...last, ...('anchors' in last && { anchors: inOrder(last.anchors) }) },
        order: tab.order(mark, ['files.updated']).slice(0, 2),
        looks: await inTurn([[], ...paths], (path) => side.look(file, path)),
        list: await side.ask('change.list', { file }),
        text: await textOf(side, { file, sample }, answer.file.path),
      });
    },
    about,
  );
  return `${text}`;
}

// ---------------------------------------------------------------- random steps

const SEEDS = 20;
const STEPS = 200;

type Run = (sides: readonly [Side, Side], sample: SampleFile, seed: number) => Promise<void>;
/** Whole numbers below a limit. */
type Roll = (limit: number) => number;

/** Whole numbers below a limit, from a seed. */
function dice(seed: number): Roll {
  let state = Math.imul(seed + 1, 0x9e3779b1);
  return (limit) => {
    state = Math.imul(state ^ (state >>> 15), 0x2c1b3c6d) + 0x6d2b79f5;
    return ((state ^ (state >>> 13)) >>> 0) % limit;
  };
}

/** Every way into a value, and some that lead nowhere. */
function waysInto(value: unknown, path: (string | number)[] = []): (string | number)[][] {
  if (typeof value !== 'object' || value === null) return [path];
  const steps = Array.isArray(value) ? [...value.keys()] : Object.keys(value);
  const inside = steps.flatMap((step) =>
    waysInto((value as Record<string | number, unknown>)[step], [...path, step]),
  );
  return [path, ...inside, [...path, 'no'], [...path, steps.length]];
}

/** A list of lines, a document with a long list, and an object. */
function randomFile(seed: number, roll: Roll): SampleFile {
  const text = (n: number) =>
    [
      `{"n": ${n}, "tag": "${'abc'[n % 3]}", "items": [{"p": 1}, {"p": 2,"q": 0}, 3], "o": {"x": ${n}}}`,
      `{"n":${n},"tag":"é","a":1,"a":{"b":[]}}`,
      `[${n}, "x", [1,2]]`,
      `{"n":${n},"o":{}, "items":[ ]}`,
    ][roll(4)] as string;
  const texts = Array.from({ length: 6 + roll(6) }, (_, n) => text(n));
  const name = `random-${seed}`;
  if (seed % 3 === 0) return linesOf(`${name}.jsonl`, texts);
  const list = evened(texts.map((one, n) => `{"n":${n},"v":${one}}`));
  if (seed % 3 === 1)
    return documentOf(`${name}.json`, {
      first: '1',
      list,
      last: '{\n    "l": [\n      1,\n      2\n    ]\n  }',
    });
  return documentOf(`${name}.json`, Object.fromEntries(texts.map((one, n) => [`k${n}`, one])));
}

/** Some at once, and each server for a few alone: a tab looks through all that it has heard. */
async function randomSteps(from: number, run: Run): Promise<void> {
  const groups = Array.from({ length: SEEDS / 2 }, (_, at) => [from + 2 * at, from + 2 * at + 1]);
  const runners = Array.from({ length: 4 }, async () => {
    for (let seeds = groups.shift(); seeds; seeds = groups.shift()) await randomGroup(seeds, run);
  });
  await Promise.all(runners);
}

async function randomGroup(seeds: readonly number[], run: Run): Promise<void> {
  const samples = seeds.map((seed) => randomFile(seed, dice(seed)));
  await onBoth(samples, async (sides) => {
    for (const [at, seed] of seeds.entries()) await run(sides, samples[at] as SampleFile, seed);
  });
}

/**
 * Records without the ways to what was changed in them. When items of one list go and others come,
 * the program works out one difference from the file, and the demo adds up its steps: it can name the
 * list where the program names the new item.
 */
const withoutWays = <T>(value: T): T =>
  JSON.parse(JSON.stringify(value), (key, one) => (key === 'changed' ? undefined : one)) as T;

const randomRun: Run = async (sides, sample, seed) => {
  const file = await compare(sides, (side) => side.open(sample.name));
  await randomRound(sides, { ...{ file, sample, seed }, roll: dice(seed + 77_777), steps: STEPS });
};

/** So many steps in a file as it is now. Gives them, to be told when something differs. */
async function randomRound(
  sides: readonly [Side, Side],
  about: { file: FileId; sample: SampleFile; seed: number; roll: Roll; steps: number },
): Promise<string[]> {
  const { file, seed, roll, steps } = about;
  const { kind } = about.sample;
  const pick = <T>(all: readonly T[]): T => all[roll(all.length)] as T;
  const top = await compare(sides, (side) => idsIn(side, file));
  const isList = seed % 3 === 1;
  /** The containers in which the steps are made, by their paths in the file. */
  const containers: Path[] = [[]];
  if (kind === 'jsonl') containers.push([top[0] ?? '', 'items'], [top[1] ?? '', 'o'], [top[2] ?? '', 2]);
  else if (isList) containers.push([top[1] ?? ''], [top[1] ?? '', 0, 'v'], [top[2] ?? '', 'l']);
  else containers.push([top[0] ?? '', 'items'], [top[1] ?? '']);
  const there: Path[] = [];
  for (const path of containers) {
    const found = await compare(sides, (side) => side.look(file, path));
    if (Array.isArray(found)) there.push(path);
  }
  const main = isList && there.includes(containers[1] as Path) ? (containers[1] as Path) : [];
  const views = async (side: Side) => [
    await watch(side, file, main, main.length > 0 ? 'v.n < 5 or len(v) == 3' : 'n < 5 or len(.) == 3'),
    await watch(side, file, main, '', [
      { text: main.length > 0 ? 'v.tag == "a"' : 'tag == "a"', rest: true },
    ]),
  ];
  // Each server has numbers of its own for them.
  const [ofDemo, ofProgram] = await Promise.all(sides.map(views));
  const viewsOf = ({ isDemo }: Side) => (isDemo ? ofDemo : ofProgram) as Watched[];
  const seqs: number[] = [];
  const PATHS = ['n', 'v.n', 'tag', 'items[].p', 'o.x', 'v.items', 'a', 'new', 'o.new', '.', '[1]'];
  const VALUES = [...Object.values(TEXTS), '7', '"text"', '[1, 2]', '{"p":9,"q":[{}]}', 'null', '"é"'];

  /** The next step, by what the last one has left. */
  const next = async (): Promise<[Op, object]> => {
    const kindOfStep = roll(20);
    if (kindOfStep === 0) return ['change.undo', {}];
    if (kindOfStep === 1) return ['change.redo', {}];
    if (kindOfStep === 2) return ['change.revert', { seq: seqs.length > 0 ? pick(seqs) : 1 }];
    if (kindOfStep === 3) return roll(6) === 0 ? ['change.discard', {}] : ['change.undo', {}];
    if (kindOfStep < 7) {
      const path = pick(PATHS);
      const action = pick<BulkAction>([
        { op: 'set', path, text: pick(VALUES) },
        { op: 'remove', path },
        { op: 'rename', path, to: pick(['tag', 'm', 'x']) },
        { op: 'delete' },
      ]);
      return ['change.add', { change: { kind: 'bulk', view: roll(2), action } }];
    }
    const container = pick(there);
    const rows = await sides[1].look(file, container);
    if (!Array.isArray(rows)) return ['change.undo', {}];
    const row = rows.length > 0 ? (pick(rows) as ViewRecord) : null;
    const [id, text] = [row?.id ?? '7', pick(VALUES)];
    let ways: (string | number)[][] = [[], ['n']];
    try {
      ways = waysInto(JSON.parse(row?.text ?? ''));
    } catch {
      // It is broken, or cut.
    }
    const path = pick(ways);
    const kinds = [
      ...[1, 2, 3].map(() => ({ kind: 'set', id, path, text })),
      ...[1, 2].map(() => ({ kind: 'rename', id, path, to: pick(['tag', 'm', 'a b', 'n']) })),
      { kind: 'rename', id, path, to: pick(['a', 'z']), nth: 1 + roll(2) },
      { kind: 'replace', id, text },
      ...[1, 2].map(() => ({ kind: 'insert', after: roll(4) === 0 ? null : id, text })),
      { kind: 'duplicate', id },
      ...[1, 2].map(() => ({ kind: 'delete', id })),
    ];
    return ['change.add', { change: { container, ...pick(kinds) } }];
  };

  // What a record looks like in both, when they differ.
  const explain = async () => {
    const texts = await Promise.all(
      sides.map(async (side) => {
        const rows = await side.look(file);
        if (!Array.isArray(rows)) return new Map([['refused', JSON.stringify(rows)]]);
        const all = await inTurn(rows as ViewRecord[], async ({ id: record }) => {
          const { text } = await side.ask('record.get', { file, container: [], record });
          return [record, `${text}`] as const;
        });
        return new Map(all);
      }),
    );
    const [ofDemo, ofProgram] = texts;
    return [...(ofDemo ?? [])]
      .filter(([id, text]) => ofProgram?.get(id) !== text)
      .map(
        ([id, text]) =>
          `${id}\n  demo    ${JSON.stringify(text)}\n  program ${JSON.stringify(ofProgram?.get(id))}`,
      )
      .join('\n');
  };
  const looks = sides.map(() => [[], main].map((): unknown => null));
  const done: string[] = [];
  for (let count = 0; count < steps; count++) {
    const [op, fields] = await next();
    done.push(`${op} ${JSON.stringify(fields)}`);
    const about = `seed ${seed}, step ${count}:\n${done.slice(-6).join('\n')}`;
    const compared = compareStep(
      sides,
      async (side) => {
        const own = structuredClone(fields) as { change?: Change };
        if (own.change?.kind === 'bulk') own.change.view = viewsOf(side)[own.change.view]?.view ?? 0;
        const made = await step(
          side,
          op as 'change.add',
          { file, ...own } as Fields<'change.add'>,
          viewsOf(side),
        );
        const old = looks[side.isDemo ? 0 : 1] as unknown[];
        for (const [at, path] of [[], main].entries()) {
          const now = await side.look(file, path);
          if (made.told && old[at] !== null) checkTouched(old[at], now, made.told.touched, about);
          old[at] = now;
        }
        return withoutWays({ ...made, looks: await inTurn(there, (path) => side.look(file, path)) });
      },
      about,
      true,
    );
    const { answer } = await compared.catch(async (error: Error) => {
      error.message += `\n${await explain()}`;
      throw error;
    });
    if (typeof answer.seq === 'number' && answer.seq > 0) seqs.push(answer.seq);
  }
  return done;
}
