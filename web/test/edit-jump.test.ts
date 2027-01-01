// @vitest-environment happy-dom
// A jump right after an edit. An edited row keeps its place on the screen while its record is read again,
// but what the user has asked for since counts more: also when no frame has shown it yet.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { FileTab, LineRef } from '../src/files.ts';
import { failure } from './backend.ts';
import { connect, settle } from './connect.ts';
import { fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const sample = (name: string, count: number): SampleFile => ({
  ...fileOf(Array.from({ length: count }, (_, n) => `{"f":"${name}","n":${n},"in":{"a":[1,2,3]}}`)),
  name: `${name}.jsonl`,
});
const file = ({ session }: Shown, name: string) =>
  session.files.find(({ info }) => info.name === `${name}.jsonl`) as FileTab;

/** `count` records in each file, all of them in view. */
async function show(names: readonly string[], count: number): Promise<Shown> {
  const shown = await showView({ samples: names.map((name) => sample(name, count)) });
  open.push(shown);
  await settle();
  const ids = shown.session.files.map(({ info }) => info.id);
  if (names.length > 1) shown.session.choose({ files: ids, before: null, last: null });
  await settle();
  return shown;
}

/** No frame is drawn while `run` is at work, and then one. */
async function withoutFrames(run: () => Promise<void>): Promise<void> {
  const frames: (() => void)[] = [];
  vi.stubGlobal('requestAnimationFrame', (frame: () => void) => frames.push(frame));
  await run();
  vi.stubGlobal('requestAnimationFrame', (frame: () => void) => setTimeout(frame));
  for (const frame of frames) frame();
  await settle();
}

/** Another text for a value in the line, as a field gives it when it closes. */
const edit = ({ session }: Shown, line: LineRef, text = '-7') =>
  void session.changes.add({ kind: 'set', container: [], id: line.id, path: ['n'], text }, line);

/** What the news of the edit does just before the frame that is to show the jump. */
const RACES = {
  'its rows are read again with the answer to the jump': async (shown: Shown, line: LineRef, jump: Jump) => {
    shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
    edit(shown, line);
    await settle();
    await withoutFrames(async () => {
      jump(shown);
      await settle();
      shown.backend.release();
      await settle();
    });
  },
  'its rows come after the answer to the jump': async (shown: Shown, line: LineRef, jump: Jump) => {
    shown.backend.reply = (request) =>
      request.op === 'view.window' && 'id' in request.from ? 'hold' : undefined;
    edit(shown, line);
    await settle();
    await withoutFrames(async () => {
      jump(shown);
      await settle();
      shown.backend.release();
      await settle();
    });
  },
  'it is told after the answer to the jump': async (shown: Shown, line: LineRef, jump: Jump) => {
    shown.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
    edit(shown, line);
    await settle();
    await withoutFrames(async () => {
      jump(shown);
      await settle();
      shown.backend.release();
      await settle();
    });
  },
};

type Jump = (shown: Shown) => void;
const JUMPS: Record<string, Jump> = {
  End: (shown) => void shown.key('End'),
  Home: (shown) => void shown.key('Home'),
  'a number': ({ session }) => session.goTo({ number: 110 }),
  'a place on the scrollbar': ({ session }) => session.goTo({ fraction: 0.8 }),
  'a record of the drawer': (shown) => void shown.session.goToRecord([], '0', shown.session.files.at(-1)),
  'a page': (shown) => void shown.key('PageDown'),
  'the wheel': (shown) => void shown.wheel(20 * LINE),
  'the wheel, upwards': (shown) => void shown.wheel(-20 * LINE),
};

const placeOf = (shown: Shown) => {
  const { file: of, anchor } = shown.place();
  return { file: of.info.name, anchor: { ...anchor }, first: shown.texts()[0], last: shown.texts().at(-1) };
};

describe.each([
  [['a'], 150],
  [['a'], 900],
  [['a', 'b'], 150],
  [['a', 'b'], 900],
])('with the files %s of %i records', (names, count) => {
  describe.each(Object.entries(RACES))('%s', (_, race) => {
    it.each(Object.entries(JUMPS))('%s', async (_what, jump) => {
      const shown = await show(names, count);
      const start = async () => {
        shown.session.goTo({ fraction: 0.4 });
        await settle();
      };
      await start();
      const before = placeOf(shown);
      jump(shown);
      await settle();
      const there = placeOf(shown);
      expect(there).not.toEqual(before);
      await start();
      expect(placeOf(shown)).toEqual(before);
      await race(shown, shown.line(3), jump);
      expect(placeOf(shown)).toEqual(there);
      expect(shown.session.changedFiles.inView).toHaveLength(1);
    });
  });
});

/** The top record gets more lines, and with it the line is another one: what is above it grows. */
async function growsAbove(shown: Shown, line: LineRef): Promise<void> {
  const { id } = shown.line(0);
  const info = file(shown, 'a').info;
  const other = connect(shown.backend.server);
  shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
  const text = JSON.stringify(Object.fromEntries(Array.from({ length: 30 }, (_, n) => [`k${n}`, n])));
  await other.ask('change.add', { file: info.id, change: { kind: 'replace', container: [], id, text } });
  edit(shown, line);
  await settle();
  shown.backend.release();
  await settle();
}

describe('an edited row keeps its place', () => {
  const refilter = async ({ session }: Shown) => {
    void session.setFilter('n >= 20');
    await settle();
  };
  const BEFORE: Record<string, (shown: Shown) => Promise<void> | void> = {
    'without a jump': () => {},
    'after a jump': async (shown) => {
      shown.key('End');
      await settle();
      shown.session.goTo({ number: 31 });
    },
    'after the wheel': (shown) => void shown.wheel(7 * LINE),
    'after a place on the scrollbar': ({ session }) => session.goTo({ fraction: 0.3 }),
    'after a record of the drawer': async (shown) => {
      void shown.session.goToRecord([], shown.line(8).id);
    },
    'after the wheel behind a jump that no frame has shown': (shown) =>
      withoutFrames(async () => {
        shown.key('Home');
        await settle();
        shown.wheel(7 * LINE);
      }),
    'after a second jump': (shown) =>
      withoutFrames(async () => {
        shown.key('End');
        await settle();
        shown.key('Home');
        await settle();
      }),
    'after a jump that fails': async (shown) => {
      shown.backend.reply = ({ op }) => (op === 'view.window' ? failure('internal') : undefined);
      shown.session.goTo({ number: 700 });
      await settle();
      shown.backend.release();
    },
    'after a jump that is given up': async (shown) => {
      shown.backend.reply = ({ op }) => (op === 'view.window' ? 'hold' : undefined);
      shown.session.goTo({ number: 700 });
      await settle();
      shown.wheel(3 * LINE);
      await settle();
      shown.backend.release();
    },
    'after another view that takes the place of a jump': (shown) =>
      withoutFrames(async () => {
        shown.key('End');
        await settle();
        await refilter(shown);
      }),
    'after the file was read again': (shown) =>
      withoutFrames(async () => {
        shown.key('Home');
        await settle();
        await shown.client.request('file.reload', { file: file(shown, 'a').info.id });
        await settle();
      }),
  };
  it.each(Object.entries(BEFORE))('%s', async (_, before) => {
    const shown = await show(['a'], 900);
    shown.session.goTo({ number: 50 });
    await settle();
    await before(shown);
    await settle();
    shown.session.toggleFold(shown.line(0));
    await settle();
    const line = shown.line(9);
    const y = shown.y(line);
    await growsAbove(shown, line);
    expect(shown.texts().join()).toContain('-7');
    expect(shown.y(line)).toBe(y);
    expect(shown.texts()[0]).toMatch(/"k\d+"/); // and not the line that was at the top
  });

  it('a line that is folded after the jump stays, too', async () => {
    const shown = await show(['a'], 900);
    shown.session.goTo({ number: 50 });
    await settle();
    const line = shown.line(4);
    const y = shown.y(line);
    await withoutFrames(async () => {
      shown.session.goTo({ number: 80 });
      await settle();
      shown.session.toggleFold(line);
    });
    expect(shown.y(line)).toBe(y);
  });
});

it('the record of "Show in context" stays when the news of the edit comes', async () => {
  const shown = await show(['a'], 900);
  void shown.session.setFilter('n % 3 == 0');
  await settle();
  shown.session.goTo({ fraction: 0.5 });
  await settle();
  const [line, held] = [shown.line(2), shown.line(9)];
  shown.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
  edit(shown, line);
  await settle();
  const y = shown.y(held);
  await withoutFrames(async () => {
    void shown.session.showInContext(held);
    await settle();
    shown.backend.release();
    await settle();
  });
  expect(shown.y(held)).toBe(y);
});

it('a place on the scrollbar whose lines come behind the news of the edit is found', async () => {
  const places = [];
  for (const isEdited of [false, true]) {
    // Of a list as short as this one all records are asked for, and the second part waits.
    const shown = await showView({ samples: [sample('a', 390)] }, {}, (backend) => {
      backend.reply = (request) =>
        request.op === 'view.window' && 'id' in request.from ? 'hold' : undefined;
    });
    open.push(shown);
    await settle();
    // With it a share of the lines is another place than the same share of the bytes.
    shown.session.toggleFold(shown.line(1));
    await settle();
    shown.backend.keepsBack = (message) => 'ev' in message && message.ev === 'changes.updated';
    if (isEdited) edit(shown, shown.line(0));
    await settle();
    shown.session.goTo({ fraction: 0.8 });
    await settle();
    const near = shown.texts()[0];
    shown.backend.letIn();
    await settle();
    shown.backend.release();
    await settle();
    places.push([near, shown.texts()[0]]);
  }
  expect(places[0]?.[0]).not.toBe(places[0]?.[1]);
  expect(places[1]).toEqual(places[0]);
});

it('End leads to the last record also when one comes with the news of the edit', async () => {
  const shown = await show(['a'], 900);
  const other = connect(shown.backend.server);
  const { id: of } = file(shown, 'a').info;
  shown.key('End');
  await settle();
  const after = shown.line(shown.rows().length - 1).id;
  shown.session.goTo({ number: 50 });
  await settle();
  shown.backend.reply = ({ op }) => (op === 'change.add' ? 'hold' : undefined);
  edit(shown, shown.line(3));
  await settle();
  await withoutFrames(async () => {
    shown.key('End');
    await settle();
    shown.backend.release();
    await settle();
    await other.ask('change.add', {
      file: of,
      change: { kind: 'insert', container: [], after, text: '{"last":1}' },
    });
    await settle();
  });
  expect(shown.texts().at(-1)).toContain('"last"');
  expect(shown.y(shown.line(shown.rows().length - 1))).toBe(19 * LINE);
});
