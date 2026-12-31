// The same requests about stages to the demo server and to the real program (design spec,
// section 8b). What is each server's own is left out: ids of records and paths of files.
import { readdirSync, readFileSync } from 'node:fs';
import { mkdir, mkdtemp, realpath, rename, rm, writeFile } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { startProgram } from '../e2e/program.ts';
import { DemoServer } from '../src/demo/server.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import { TabFile, type TabPlace } from '../src/files.ts';
import type {
  Answers,
  ContainerPath,
  FileId,
  OpenSession,
  SessionPlace,
  SessionView,
  Stage,
  StageChange,
  StageFilter,
  StagesAnswer,
  ViewOpenAnswer,
  ViewRecord,
} from '../src/protocol/index.ts';
import { placesFor, SESSION_VIEW_MAX_BYTES, viewOf } from '../src/savestate.ts';
import type { Fields, Op, ServerMessage } from '../src/transport.ts';
import { demo, program, RECORDS, Refused, type Server, type Tab } from './servers.ts';

let servers: Server[] = [];
beforeAll(async () => {
  servers = [demo(), await program()];
});
afterAll(async () => {
  await Promise.all(servers.map((server) => server.stop()));
});

/** Runs the same requests against two servers, and checks that they answer the same. */
async function sameOn<T>(pair: readonly Server[], ask: (tab: Tab) => Promise<T>): Promise<T> {
  const [ofDemo, ofProgram] = await Promise.all(pair.map((server) => ask(server.tab)));
  expect(ofProgram).toEqual(ofDemo);
  return ofProgram as T;
}

const same = <T>(ask: (tab: Tab) => Promise<T>): Promise<T> => sameOn(servers, ask);

/** On servers of its own: a session changes what is open for all. */
async function pair<T>(ask: (tab: Tab) => Promise<T>): Promise<T> {
  const own = [demo(), await program()];
  try {
    return await sameOn(own, async (tab) => {
      await tab.ask('hello', {});
      for (const name of ['events', 'users', 'orders'] as const) await tab.open(name);
      return ask(tab);
    });
  } finally {
    await Promise.all(own.map((server) => server.stop()));
  }
}

/** Why a request was refused. `Refused` does not know the number of the wrong stage. */
interface Refusal {
  code: string;
  /** Not for a filter that does not parse: only its place is compared. */
  message?: string;
  span?: unknown;
  link?: number | undefined;
}

/** The answer, or why there is none. */
async function answerOf<T>(tab: Tab, request: () => Promise<T>): Promise<T | Refusal> {
  const mark = tab.mark();
  try {
    return await request();
  } catch (error) {
    if (!(error instanceof Refused)) throw error;
    const told = await tab.after(mark, 'refusal', (one) => 'ev' in one && one.ev === 'error');
    if (!('ev' in told) || told.ev !== 'error') throw new Error('unreachable');
    const { code, message, span, link } = told;
    // What the page says of it is its own.
    if (code === 'container_gone') return { code };
    return { code, ...(span ? { span } : { message }), link };
  }
}

const change = (tab: Tab, file: FileId, container: ContainerPath, step: StageChange) =>
  answerOf(tab, async (): Promise<Omit<StagesAnswer, 're'>> => {
    const { stage, stages } = await tab.ask('stages.change', { file, container, change: step });
    return { ...(stage !== undefined && { stage }), stages };
  });

const treeOf = async (tab: Tab, file: FileId, container: ContainerPath): Promise<Stage[]> =>
  (await tab.ask('stages.get', { file, container })).stages;

/** Takes all stages of a list away. */
async function clear(tab: Tab, file: FileId, container: ContainerPath): Promise<void> {
  for (const { id, parent } of await treeOf(tab, file, container)) {
    if (parent === undefined) await change(tab, file, container, { kind: 'delete', stage: id });
  }
}

/** The path of the long list of `orders.json`: the id of the member is the server's own. */
async function ordersOf(tab: Tab, file: FileId): Promise<ContainerPath> {
  const view = await tab.view(file, []);
  const { records } = await tab.window(view.id, { fraction: 0 }, 1, 10);
  const member = records.find(({ key }) => key === 'orders');
  if (!member) throw new Error('No member `orders`');
  return [member.id];
}

const openChain = async (
  tab: Tab,
  file: FileId,
  container: ContainerPath,
  within: StageFilter[],
  text = '',
): Promise<ViewOpenAnswer['view']> =>
  (await tab.ask('view.open', { file, container, spec: { mode: 'filter', text, within } })).view;

const facts = ({ text, valid, reason, number }: ViewRecord) => ({ text, valid, reason, number });

/** What `trim` and "white space" mean to one language and not to the other. */
const ODD_BLANKS = ['\u0085', '\ufeff', '\u00a0', '\u2028', '\u000b', '\u200b', '\u180e'];

describe('stages in the demo server and in the program', () => {
  /** The ids go on in a tree as long as its file is open, so each test has a list of its own. */
  it('a tree goes round', async () => {
    const answers = await pair(async (tab) => {
      const file = await tab.open('events');
      const answers: unknown[] = [];
      const step = async (one: StageChange, container: ContainerPath = []) => {
        answers.push(await change(tab, file, container, one));
      };
      answers.push(await treeOf(tab, file, []));
      await step({ kind: 'add', text: ' level == "error" ' });
      await step({ kind: 'add', text: 'service == "pay"', parent: 1 });
      await step({ kind: 'add', text: 'level == "error"', rest: true });
      // It is there already.
      await step({ kind: 'add', text: 'level == "error"' });
      await step({ kind: 'rename', stage: 1, name: '  errors  ' });
      await step({ kind: 'rename', stage: 2, name: 'x'.repeat(64) });
      // Both of them, and nothing in the second.
      await step({ kind: 'edit', stage: 3, text: 'level == "warn"' });
      await step({ kind: 'edit', stage: 1, text: 'level == "warn" ' });
      await step({ kind: 'rename', stage: 1 });
      await step({ kind: 'rename', stage: 1, name: '   ' });
      await step({ kind: 'add', text: 'status > 200', parent: 3 });
      const before = await treeOf(tab, file, []);
      // Refused.
      await step({ kind: 'add', text: 'level ==' });
      await step({ kind: 'add', text: '  level ==' });
      await step({ kind: 'add', text: 'msg matches /(/' });
      await step({ kind: 'add', text: '' });
      await step({ kind: 'add', text: ' \t\n' });
      await step({ kind: 'add', text: 'status > 1', parent: 99 });
      await step({ kind: 'add', text: 'status ==', parent: 99 });
      await step({ kind: 'edit', stage: 99, text: 'status > 1' });
      await step({ kind: 'edit', stage: 1, text: '' });
      await step({ kind: 'edit', stage: 1, text: 'status in [' });
      await step({ kind: 'rename', stage: 99, name: 'a' });
      await step({ kind: 'delete', stage: 99 });
      await step({ kind: 'rename', stage: 1, name: 'x'.repeat(65) });
      await step({ kind: 'rename', stage: 1, name: 'a\nb' });
      await step({ kind: 'add', text: 'a == 1', parent: 1 });
      await step({ kind: 'edit', stage: 5, text: 'service == "pay"' });
      await step({ kind: 'delete', stage: 5 });
      expect(await treeOf(tab, file, [])).toEqual(before);
      // Nothing is made in a list that is not there.
      for (const container of [['999999999'], ['0', 'nothing']]) {
        answers.push(await treeOf(tab, file, container));
        await step({ kind: 'add', text: 'a == 1' }, container);
        await step({ kind: 'delete', stage: 1 }, container);
      }
      // As deep as it goes: the second stage is at the second place.
      let parent = 2;
      for (let depth = 3; depth <= 21; depth++) {
        const answer = await change(tab, file, [], { kind: 'add', text: `n > ${depth}`, parent });
        answers.push(answer);
        if ('stage' in answer) parent = answer.stage ?? 0;
      }
      await step({ kind: 'delete', stage: 2 });
      await step({ kind: 'delete', stage: 1 });
      await step({ kind: 'add', text: 'a == 1' });
      return answers as (Partial<Refusal> & Partial<StagesAnswer>)[];
    });
    const codes = answers.map(({ code }) => code).filter((code) => code !== undefined);
    expect(new Set(codes)).toEqual(
      new Set(['filter', 'regex', 'stage_refused', 'bad_name', 'container_gone']),
    );
    expect(codes.length).toBeGreaterThan(18);
    // 5 stages, one that went, 18 below the second one, and the last.
    expect(answers.at(-1)?.stage).toBe(24);
  });

  it('random steps give the same tree', async () => {
    // A small generator with a fixed seed, so that both servers get the same.
    const steps = () => {
      let state = 7;
      const below = (limit: number) => {
        state = (state * 48_271) % 2_147_483_647;
        return state % limit;
      };
      return Array.from({ length: 300 }, (): StageChange => {
        const [id, rest] = [1 + below(40), below(3) === 0];
        const text = ['a == 1', ' a == 1', 'b > 2', 'c', '"x"', 'not d', 'a ==', ' '][below(8)] ?? '';
        const kind = below(10);
        if (kind < 6)
          return { kind: 'add', text, ...(below(3) > 0 && { parent: id }), ...(rest && { rest }) };
        if (kind < 8) return { kind: 'edit', stage: id, text };
        if (kind < 9)
          return { kind: 'rename', stage: id, name: ['one', '', ' two ', 'a\tb'][below(4)] ?? '' };
        return { kind: 'delete', stage: id };
      });
    };
    const answers = await same(async (tab) => {
      const file = await tab.open('users');
      const answers: unknown[] = [];
      for (const step of steps()) answers.push({ step, answer: await change(tab, file, [], step) });
      await clear(tab, file, []);
      return answers as { answer: object }[];
    });
    const worked = answers.filter(({ answer }) => 'stages' in answer).length;
    expect(worked).toBeGreaterThan(50);
    expect(answers.length - worked).toBeGreaterThan(50);
  });

  it('blanks are those of the program', async () => {
    const answers = await same(async (tab) => {
      const file = await tab.open('events');
      const answers: unknown[] = [];
      for (const blank of ODD_BLANKS) {
        const spec = { mode: 'filter' as const, text: blank };
        const isAll = async (within: StageFilter[]) => {
          const { view } = await tab.ask('view.open', { file, container: [], spec: { ...spec, within } });
          return within.length === 0 ? view.records : (await tab.counted(view.id)).matched;
        };
        const name = JSON.stringify(blank);
        answers.push([name, 'bar', await answerOf(tab, () => isAll([]))]);
        answers.push([name, 'bar of a stage', await answerOf(tab, () => isAll([{ text: 'status > 300' }]))]);
        for (const text of [blank, `${blank}a == 1${blank}`]) {
          const added = await change(tab, file, [], { kind: 'add', text });
          answers.push([name, 'add', 'stages' in added ? added.stages.map((one) => one.text) : added]);
          await clear(tab, file, []);
        }
        const added = await change(tab, file, [], { kind: 'add', text: 'a == 1' });
        const stage = 'stage' in added ? (added.stage ?? 0) : 0;
        for (const wanted of [blank, `${blank}a${blank}`, `a${blank}b`]) {
          const named = await change(tab, file, [], { kind: 'rename', stage, name: wanted });
          answers.push([name, 'rename', 'stages' in named ? named.stages.map((one) => one.name) : named]);
        }
        await clear(tab, file, []);
      }
      return answers;
    });
    expect(answers).toHaveLength(ODD_BLANKS.length * 7);
  });

  /** Conditions of which each keeps a good part of `events`, broken lines included. */
  const LINKS = [
    'level != "debug"',
    'latency_ms > 100',
    'status in [500, 502, 503]',
    '"timed"',
    'missing(trace_id)',
    '$line > 200',
    'any(items, price > 20)',
    'msg icontains "o" or $valid == false',
    'not (level == "info")',
    'tags contains "beta" or $bytes > 150',
  ];
  /** 20 chains of 1 to 4 stages, some of them a rest. */
  const CHAINS = Array.from({ length: 20 }, (_, number): StageFilter[] =>
    Array.from({ length: 1 + (number % 4) }, (_, depth) => {
      const text = LINKS[(number * 3 + depth * 7) % LINKS.length] ?? '';
      return { text, ...((number + depth) % 3 === 1 && { rest: true }) };
    }),
  );

  it('a chain has the same records', async () => {
    const found: number[] = [];
    for (const within of CHAINS) {
      const answer = await same(async (tab) => {
        const file = await tab.open('events');
        const answers = [];
        // With an empty bar, and with a filter in it.
        for (const text of ['', 'status >= 200']) {
          const { id, highlights } = await openChain(tab, file, [], within, text);
          const { matched, total, broken, skipped } = await tab.counted(id);
          const top = await tab.window(id, { fraction: 0 }, 1, 60);
          const end = await tab.window(id, { fraction: 1 }, -1, 60);
          const windows = [top, end].map((one) => ({ records: one.records.map(facts), end: one.end }));
          answers.push({ matched, total, broken, skipped, windows, highlights });
          await tab.ask('view.close', { view: id });
        }
        return answers;
      });
      expect(answer[0]?.total).toBe(RECORDS);
      found.push(answer[0]?.matched ?? 0);
    }
    // Neither none nor all of them.
    expect(found.filter((matched) => matched > 0 && matched < RECORDS).length).toBeGreaterThan(15);
  });

  it('a stage and its rest make up the parent', async () => {
    const counts = await same(async (tab) => {
      const file = await tab.open('events');
      const count = async (within: StageFilter[]) =>
        within.length === 0
          ? RECORDS
          : (await tab.counted((await openChain(tab, file, [], within)).id)).matched;
      const counts: number[][] = [];
      for (const within of CHAINS) {
        const [above, { text = '' } = {}] = [within.slice(0, -1), within.at(-1)];
        const [one, rest] = [
          await count([...above, { text }]),
          await count([...above, { text, rest: true }]),
        ];
        counts.push([await count(above), one, rest]);
      }
      return counts;
    });
    for (const [parent = 0, one = 0, rest = 0] of counts) expect(one + rest).toBe(parent);
    expect(counts.filter(([, one = 0, rest = 0]) => one > 0 && rest > 0).length).toBeGreaterThan(10);
  });

  it('a chain is copied as the same text', async () => {
    for (const within of CHAINS) {
      const copy = await same(async (tab) => {
        const file = await tab.open('events');
        const { text } = await tab.ask('stages.text', { within });
        const views = [await openChain(tab, file, [], within), await tab.filtered(file, [], text)];
        const counts = [];
        for (const { id } of views) {
          const { matched, broken } = await tab.counted(id);
          counts.push({ matched, broken });
          await tab.ask('view.close', { view: id });
        }
        return { text, counts };
      });
      expect(copy.counts[1], copy.text).toEqual(copy.counts[0]);
    }
  });

  it('the wrong link is named', async () => {
    const good: StageFilter = { text: 'level == "error"' };
    const rest: StageFilter = { text: 'a ==', rest: true };
    const patterns = (count: number) => Array.from({ length: count }, () => 'msg matches /a/').join(' or ');
    const cases: [within: StageFilter[], text: string, link: number | undefined][] = [
      [[good], 'level ==', undefined],
      [[{ text: 'level ==' }, good], '', 0],
      [[good, rest, good], '', 1],
      [[good, good, { text: 'msg matches /(/' }], 'status > 1', 2],
      // The first of two.
      [[good, rest, { text: ')' }], ')', 1],
      [[{ text: patterns(60) }, { text: patterns(50), rest: true }], '', 1],
      [[{ text: patterns(60) }], patterns(41), undefined],
      [[good, { text: '' }], '', 1],
      [Array.from({ length: 21 }, () => good), '', undefined],
      [[{ text: `"${'x'.repeat(600_000)}"` }, { text: `"${'y'.repeat(600_000)}"` }], '', undefined],
    ];
    for (const [within, text, link] of cases) {
      const [ofView, ofCopy] = await same(async (tab) => {
        const file = await tab.open('events');
        const short = async (request: () => Promise<unknown>) => answerOf(tab, request);
        return [
          (await short(() => openChain(tab, file, [], within, text))) as Refusal,
          // The copy has no bar.
          (await short(async () => (await tab.ask('stages.text', { within })).text)) as Refusal,
        ] as const;
      });
      const shown = `${within.length} stages, ${text.slice(0, 20)}`;
      expect(ofView.code, shown).toMatch(/^(filter|regex|stage_refused)$/);
      expect(ofView.link, shown).toBe(link);
      if (link !== undefined) expect(ofCopy, shown).toEqual(ofView);
    }
    const ofNothing = await same((tab) => answerOf(tab, () => tab.ask('stages.text', { within: [] })));
    expect(ofNothing).toEqual({ code: 'filter', message: 'A stage needs a filter' });
  });

  it('a list inside a file has its own stages', async () => {
    await same(async (tab) => {
      const file = await tab.open('orders');
      const orders = await ordersOf(tab, file);
      const view = await tab.view(file, orders);
      const [first] = (await tab.window(view.id, { number: 1 }, 1, 1)).records;
      const inside = [...orders, 0, 'lines'];
      const seen: unknown[] = [];
      const lists: [ContainerPath, string][] = [
        [[], '$line > 1'],
        [orders, 'status == "paid"'],
        [inside, 'qty >= 2'],
      ];
      for (const [container, text] of lists) {
        seen.push(await change(tab, file, container, { kind: 'add', text }));
        seen.push(await change(tab, file, container, { kind: 'add', text, rest: true }));
      }
      for (const [container, text] of lists) {
        seen.push(await treeOf(tab, file, container));
        const counts = [];
        for (const rest of [false, true]) {
          const { id } = await openChain(tab, file, container, [{ text, ...(rest && { rest }) }]);
          counts.push((await tab.counted(id)).matched);
        }
        seen.push(counts);
      }
      for (const [container] of lists) await clear(tab, file, container);
      expect(first).toBeDefined();
      return seen;
    });
  });
});

// ------------------------------------------------------------------ a named session

/** The servers give the same sample another file name. */
const nameOf = (path: string | null): string | null =>
  /(events|users|orders)[^\\/]*$/.exec(path ?? '')?.[1] ?? path;

/** The view of a session without the ids of records, which are each server's own. */
const viewFacts = (session: OpenSession | null) =>
  session && {
    name: session.name,
    active: nameOf(session.view.active),
    places: session.view.places.map(({ file, container, anchor, stages, ...place }) => ({
      ...place,
      file: nameOf(file),
      container: container.map((step, at) => (at === 0 ? 'a member' : step)),
      anchor: anchor && { line: anchor.line, px: anchor.px },
      ...(stages && {
        stages: stages.map(({ anchor, ...stage }) => ({
          ...stage,
          anchor: anchor && { line: anchor.line, px: anchor.px },
        })),
      }),
    })),
  };

describe('stages in a named session', () => {
  it('a session keeps the tree', async () => {
    const answer = await pair(async (tab) => {
      const { session: made } = await tab.ask('session.create', { name: 'work', files: 'current' });
      if (!made) throw new Error('No session');
      const { files } = await tab.ask('hello', {});
      const [events, orders] = ['events', 'orders'].map((name) => {
        const file = files.find((one) => nameOf(one.path) === name);
        if (!file) throw new Error(`No file ${name}`);
        return file;
      });
      if (!events || !orders) throw new Error('unreachable');
      const list = await ordersOf(tab, orders.id);
      const add = (
        file: FileId,
        container: ContainerPath,
        step: Omit<StageChange & { kind: 'add' }, 'kind'>,
      ) => change(tab, file, container, { kind: 'add', ...step });
      await add(events.id, [], { text: 'level == "error"' });
      await add(events.id, [], { text: 'status > 300', parent: 1 });
      await add(events.id, [], { text: 'status > 300', parent: 1, rest: true });
      await change(tab, events.id, [], { kind: 'rename', stage: 2, name: 'high' });
      await add(orders.id, list, { text: 'status == "paid"' });
      await add(orders.id, list, { text: 'status == "paid"', rest: true });

      const seen: unknown[] = [];
      const save = async (shown: number, isBehind: boolean) => {
        const places = await Promise.all(
          (
            [
              [events, []],
              [orders, list],
            ] as const
          ).map(async ([file, container]) => {
            const view = await tab.view(file.id, [...container]);
            const [first] = (await tab.window(view.id, { number: 1 }, 1, 1)).records;
            const anchor = { id: first?.id ?? '', line: 2, px: 1.5 };
            const stages = (await treeOf(tab, file.id, [...container])).map((stage) => ({
              ...stage,
              anchor,
              fraction: stage.id / 4,
            }));
            // A tab that has not heard of a change names an older tree.
            const told = isBehind ? stages.map((stage) => ({ ...stage, name: 'old', text: 'old' })) : stages;
            const gone = { id: 77, text: 'a stage that is gone', fraction: 0 };
            return {
              ...{ file: file.path, container: [...container], filter: 'a == 1', anchor, fraction: 0.5 },
              ...{ stages: isBehind ? [...told, gone] : told, stage: shown },
            };
          }),
        );
        await tab.ask('session.save', { session: made.id, view: { active: orders.path, places } });
        seen.push(viewFacts((await tab.ask('hello', {})).session ?? null));
      };
      await save(2, false);
      await save(2, true);
      // The stage on the screen is not there.
      await save(9, false);
      await save(2, false);

      // Left, and opened again.
      await tab.ask('session.open', { session: null });
      const { session } = await tab.ask('session.open', { session: made.id });
      seen.push(viewFacts(session));
      const { files: now } = await tab.ask('hello', {});
      for (const file of now) {
        if (file.records === null) await tab.indexed(file.id, []);
        const container = nameOf(file.path) === 'orders' ? await ordersOf(tab, file.id) : [];
        seen.push([nameOf(file.path), await treeOf(tab, file.id, container)]);
        // The ids go on.
        if (nameOf(file.path) === 'users') continue;
        seen.push(await change(tab, file.id, container, { kind: 'add', text: 'a == 1' }));
      }
      // A copy of the session, and one that is made from the open files, have them, too.
      for (const how of ['copy', 'made']) {
        if (how === 'copy') await tab.ask('session.duplicate', { session: made.id, name: how });
        else await tab.ask('session.create', { name: how, files: 'current' });
        const { sessions } = await tab.ask('session.list', {});
        const id = sessions.find(({ name }) => name === how)?.id ?? '';
        const opened = how === 'copy' ? (await tab.ask('session.open', { session: id })).session : null;
        seen.push(viewFacts(opened ?? (await tab.ask('hello', {})).session ?? null));
      }
      return seen as { places: { stages?: Stage[]; stage?: number }[] }[];
    });
    const [first, behind, , , opened] = answer;
    expect(first?.places.map(({ stages }) => stages?.length)).toEqual([3, 2]);
    expect(first?.places.map(({ stage }) => stage)).toEqual([2, 2]);
    expect(behind).toEqual(first);
    expect(opened).toEqual(first);
  });

  it('a tree of a page alone is made sound', async () => {
    const answer = await pair(async (tab) => {
      const { session } = await tab.ask('session.create', { name: 'work', files: 'current' });
      const users = await tab.open('users');
      const { files } = await tab.ask('hello', {});
      const file = files.find(({ id }) => id === users)?.path ?? '';
      const names = ['  odd  ', '\u0085one\u0085', '\ufefftwo', '  ', 'a\tb', 'x'.repeat(64), 'x'.repeat(65)];
      const stages = names.map((name, at) => ({ id: at + 1, name, text: ` a == ${at} `, fraction: 0.25 }));
      const more = [
        { id: 1, text: 'twice', fraction: 0.25 },
        { id: 20, parent: 99, text: 'nowhere', fraction: 0 },
        { id: 21, text: 'a == 1', fraction: 0 },
        { id: 22, text: ' ', fraction: 0 },
        { id: 23, parent: 1, text: 'below', fraction: 0 },
      ];
      const place = { file, container: [], fraction: 0.5, stages: [...stages, ...more], stage: 20 };
      await tab.ask('session.save', { session: session?.id ?? '', view: { active: file, places: [place] } });
      const { session: now } = await tab.ask('hello', {});
      return [viewFacts(now ?? null)?.places, await treeOf(tab, users, [])] as const;
    });
    expect(answer[1].map(({ name }) => name)).toEqual([
      ...['odd', 'one', '\ufefftwo', undefined, undefined, 'x'.repeat(64), undefined, undefined],
    ]);
  });

  /** What the saved state on the disk has: each file with how many of its lists have stages. */
  function onDisk(folder: string, name = 'work'): Map<string, number> {
    const sessions = join(folder, 'data', 'sessions');
    const counts = new Map<string, number>();
    for (const id of readdirSync(sessions)) {
      const path = join(sessions, id, 'session.jsonl');
      const text = readFileSync(path, 'utf8');
      const state = JSON.parse(text.slice(0, text.indexOf('\n'))) as SavedState;
      if (state.name === name)
        for (const [file, trees] of treesIn(state.view.places)) counts.set(file, trees);
    }
    return counts;
  }
  interface SavedState {
    name: string;
    view: { places: { file: string; stages?: { text: string }[] }[] };
  }
  /** Of a message, only those with their filters: one without them, the page has to ask for. */
  const treesIn = (places: readonly { file: string; stages?: { text: string }[] }[]): Map<string, number> => {
    const counts = new Map<string, number>();
    for (const { file, stages } of places) {
      const name = /[^/\\]+$/.exec(file)?.[0] ?? file;
      if (stages?.[0]?.text) counts.set(name, (counts.get(name) ?? 0) + 1);
    }
    return counts;
  };
  /** Documents of lists, `l0` and so on, and the path of each list. */
  const NAMES = Array.from({ length: 10 }, (_, at) => `l${at}`);
  const DOCUMENT = JSON.stringify(Object.fromEntries(NAMES.map((name) => [name, [1]])));
  const LISTS = NAMES.map((name): ContainerPath => [String(DOCUMENT.indexOf(`"${name}"`))]);
  /** 1 MiB, of which each character takes `factor` bytes in JSON. */
  const LARGE = { 1: `a ==${' '.repeat(1024 * 1024 - 100)}1`, 6: `a ==${'\v'.repeat(1024 * 1024 - 100)}1` };
  const sum = (counts: ReadonlyMap<string, number>) =>
    [...counts.values()].reduce((all, one) => all + one, 0);

  /** A program on these files, with a session. It is stopped, and its folder deleted, at the end. */
  async function inSession(
    names: readonly string[],
    work: (place: {
      folder: string;
      tab: () => Promise<Listener>;
      /** Ends it, by a crash or not, and starts it again without files. */
      again: (how?: 'stop' | 'kill') => Promise<void>;
    }) => Promise<void>,
  ): Promise<void> {
    const folder = await mkdtemp(join(tmpdir(), 'bigjson-trees-'));
    const files = names.map((name) => join(folder, name));
    for (const path of files) await writeFile(path, DOCUMENT);
    const args = ['--session', 'work'];
    let running = await startProgram({ data: folder, args, files });
    const open: Listener[] = [];
    const close = () => {
      for (const tab of open.splice(0)) tab.close();
    };
    try {
      await work({
        folder,
        tab: async () => {
          const tab = await connect(running.url);
          open.push(tab);
          return tab;
        },
        again: async (how = 'stop') => {
          close();
          await running[how]();
          running = await startProgram({ data: folder, args });
        },
      });
    } finally {
      close();
      await running.stop();
      await rm(folder, { recursive: true, force: true, maxRetries: 5 });
    }
  }
  const filesOf = async (tab: Listener) => {
    const { files, session } = await tab.ask('hello', {});
    const id = (name: string) => files.find((file) => file.path.endsWith(name))?.id ?? 0;
    const path = (name: string) => files.find((file) => file.path.endsWith(name))?.path ?? '';
    return { files, session, id, path, sent: treesIn(session?.view.places ?? []) };
  };
  const addTo = (tab: Listener, file: FileId, container: ContainerPath, text: string) =>
    tab.ask('stages.change', { file, container, change: { kind: 'add', text } });
  /** Every tree that the server has of these files. */
  const inServer = async (tab: Listener) => {
    const counts = new Map<string, number>();
    for (const file of (await filesOf(tab)).files) {
      for (const container of [[], ...LISTS]) {
        const { stages } = await tab.ask('stages.get', { file: file.id, container });
        if (stages.length > 0) counts.set(file.name, (counts.get(file.name) ?? 0) + 1);
      }
    }
    return counts;
  };

  // Only for the program: the demo has no messages that could be too large.
  it('no stage is lost because a message is too small', async () => {
    const small = Array.from({ length: 5 }, (_, at) => `small${at}.json`);
    await inSession(['large.json', ...small], async ({ folder, tab, again }) => {
      const all = new Map([['large.json', 9], ...small.map((name) => [name, 1] as const)]);
      let page = await tab();
      const first = await filesOf(page);
      const text = LARGE[6];
      for (const list of LISTS.slice(0, 9)) await addTo(page, first.id('large.json'), list, text);
      for (const name of small) await addTo(page, first.id(name), [], 'a == 1');
      const active = first.path('small4.json');
      const place = { file: active, container: [], fraction: 0.5 };
      // Nobody can ask for a filter, so it is told, wherever the file stands.
      const filtered = {
        file: first.path('small0.json'),
        container: LISTS[3] ?? [],
        filter: 'a > 7',
        fraction: 0,
      };
      const save = () => page.ask('session.save', { view: { active, places: [place] } });
      await page.ask('session.save', { view: { active, places: [place, filtered] } });
      const { session: told } = await filesOf(page);
      expect(told?.view.places.map(({ filter }) => filter)).toContain('a > 7');
      /** The page is told as much as there is room for, the file on the screen always. */
      const check = async (what: string) => {
        const { sent } = await filesOf(page);
        expect(sent.get('small4.json'), what).toBe(1);
        expect(sent.get('large.json'), what).toBe(6);
        expect(await inServer(page), what).toEqual(all);
      };
      await check('at first');
      await again();
      page = await tab();
      await check('after a new start');
      await save();
      await again();
      expect(onDisk(folder)).toEqual(all);
      page = await tab();

      // Left, and opened again; the same one once more; and nothing that was not there is told.
      const { session } = await filesOf(page);
      const id = session?.id ?? '';
      await page.ask('session.open', { session: null });
      const opened = await page.ask('session.open', { session: id });
      expect(treesIn(opened.session?.view.places ?? []).get('small4.json')).toBe(1);
      const same = await page.ask('session.open', { session: id });
      expect(same.session?.view.places.length).toBe(opened.session?.view.places.length);
      await check('after it was left');

      await page.ask('session.duplicate', { session: id, name: 'copy' });
      expect(onDisk(folder, 'copy')).toEqual(all);
      await page.ask('session.create', { name: 'made', files: 'current' });
      await check('in a session from the open files');
      expect(onDisk(folder, 'made')).toEqual(all);

      // Reasons that a page is told of the session: a file that is not there, and is taken out.
      const gone = first.path('small0.json');
      await page.ask('session.open', { session: null });
      await rm(gone);
      const { session: held } = await page.ask('session.open', { session: id });
      expect(held?.missing.map(({ path }) => path)).toEqual([gone]);
      expect(onDisk(folder)).toEqual(all);
      await page.ask('session.mend', { files: [gone], how: 'remove' });
      all.delete('small0.json');
      await check('without one file');

      // Closing a file takes its stages away, and only those.
      await page.ask('file.close', { file: (await filesOf(page)).id('small1.json') });
      await page.ask('file.open', { path: first.path('small4.json').replace('small4', 'small1') });
      all.delete('small1.json');
      await check('without the stages of another');
      await save();
      await again();
      expect(onDisk(folder)).toEqual(all);
      expect(page.told.filter((message) => 'ev' in message && message.ev === 'error')).toEqual([]);
    });
    // It reads 54 MiB at each of its starts.
  }, 180_000);

  it('a state that this page could not have saved is opened whole', async () => {
    // As a bigjson without any such limit has written it: 36 trees and ten small ones.
    const large = ['one.json', 'two.json', 'three.json', 'four.json'];
    const small = Array.from({ length: 10 }, (_, at) => `small${at}.json`);
    await inSession([...large, ...small], async ({ folder, tab, again }) => {
      const page = await tab();
      const { id, path } = await filesOf(page);
      for (const name of large)
        for (const list of LISTS.slice(0, 9)) await addTo(page, id(name), list, LARGE[1]);
      for (const name of small) await addTo(page, id(name), [], 'a == 1');
      const active = path('small9.json');
      // In each list the user was at a stage, with a filter in the bar.
      const at = (name: string, container: ContainerPath): SessionPlace => {
        const anchor = { id: container[0] as string, line: 0, px: 1.5 };
        const stages = [{ id: 1, text: 'the server knows it', anchor, fraction: 0.5 }];
        return {
          file: path(name),
          container,
          filter: `a > ${name.length}`,
          anchor,
          fraction: 0.5,
          stages,
          stage: 1,
        };
      };
      const inLists = large.flatMap((name) => LISTS.slice(0, 9).map((list) => at(name, list)));
      const view = { active, places: [{ file: active, container: [], fraction: 0.5 }, ...inLists] };
      await page.ask('session.save', { view });
      await again();
      expect(sum(onDisk(folder))).toBe(46);
      const next = await tab();
      const { sent, files, session } = await filesOf(next);
      /** All but the filters of the stages. */
      const placesOf = (told: SessionView | undefined) =>
        (told?.places ?? [])
          .filter(({ container }) => container.length > 0)
          .map((place) => ({ ...place, stages: place.stages?.map((stage) => ({ ...stage, text: '' })) }));
      expect(placesOf(session?.view)).toEqual(placesOf(view));
      expect(sent.get('small9.json')).toBe(1);
      // As many as there is room for: a message takes 40 MiB.
      expect(sum(sent)).toBeGreaterThan(38);
      // A page that has looked at nothing says all of it again.
      const tabs = files.map((info) => {
        const file = new TabFile(info, 2);
        file.restore(session ? placesFor(session.view, info.path) : [], 2);
        return file;
      });
      const shown = tabs.find(({ info }) => info.path === active) ?? null;
      await next.ask('session.save', { view: viewOf(tabs, shown) });
      await again();
      expect(sum(onDisk(folder))).toBe(46);
      const { session: last } = await filesOf(await tab());
      expect(placesOf(last?.view)).toEqual(placesOf(view));
    });
  });

  it('a project that moves to a longer path keeps its stages', async () => {
    // The program says where a link leads to, and the temporary folder of a Mac lies behind one.
    const folder = await realpath(await mkdtemp(join(tmpdir(), 'bigjson-moved-')));
    const start = (project: string, files: string[] = []) =>
      startProgram({
        data: join(folder, 'run'),
        args: ['--session-dir', join(project, 'sessions'), '--session', 'work'],
        files,
      });
    const [short, long] = [join(folder, 'p'), join(folder, 'p'.repeat(200))];
    await mkdir(short);
    const names = ['big.json', 'small.json'];
    for (const name of names) await writeFile(join(short, name), DOCUMENT);
    let running = await start(
      short,
      names.map((name) => join(short, name)),
    );
    try {
      let tab = await connect(running.url);
      const { id, path } = await filesOf(tab);
      for (const list of LISTS.slice(0, 7)) await addTo(tab, id('big.json'), list, LARGE[6]);
      await addTo(tab, id('small.json'), [], 'a == 1');
      const active = path('small.json');
      await tab.ask('session.save', {
        view: { active, places: [{ file: active, container: [], fraction: 0.5 }] },
      });
      tab.close();
      await running.stop();
      await rename(short, long);
      running = await start(long);
      tab = await connect(running.url);
      const { sent, files } = await filesOf(tab);
      expect(files.every((file) => file.path.startsWith(long))).toBe(true);
      expect(sent.get('small.json')).toBe(1);
      expect(sum(await inServer(tab))).toBe(8);
      tab.close();
    } finally {
      await running.stop();
      await rm(folder, { recursive: true, force: true, maxRetries: 5 });
    }
  });

  it('what a page saves at its limit is taken', async () => {
    await inSession(['big.json', 'small.json'], async ({ folder, tab, again }) => {
      const page = await tab();
      const { files } = await filesOf(page);
      const tabs = files.map((info) => {
        const file = new TabFile(info, 2);
        for (const container of info.name === 'big.json' ? LISTS : [[]]) {
          const place = file.placeAt(container, 2);
          file.place = place;
          Object.assign(place, { fraction: 0.5, query: '$' });
        }
        return file;
      });
      const [big, small] = tabs;
      if (!big || !small) throw new Error('No files');
      const text = (length: number) => ({ text: 'a'.repeat(length), highlights: [], unindexed: [] });
      const total = (active: TabFile) => Buffer.byteLength(JSON.stringify(viewOf(tabs, active)));
      // To the byte: the last of the characters is one too many for the whole file.
      // The file itself has no filter of its own: it is that of the files in view.
      const inside = big.places.filter(({ path }) => path.length > 0);
      const lists = inside.length;
      const share = Math.floor(SESSION_VIEW_MAX_BYTES / inside.length);
      for (const place of inside) (place as TabPlace).filter = text(share - 1_000);
      const last = inside[0] as TabPlace;
      let length = share - 1_000;
      const isWhole = () => viewOf(tabs, small).places.length === lists + 1;
      for (let step = 1 << 16; step >= 1; step /= 2) {
        last.filter = text(length + step);
        if (isWhole()) length += step;
      }
      last.filter = text(length);
      expect(isWhole()).toBe(true);
      expect(SESSION_VIEW_MAX_BYTES - total(small)).toBeLessThan(200);
      const view = viewOf(tabs, small);
      await page.ask('session.save', { session: (await filesOf(page)).session?.id ?? '', view });
      const { session } = await page.ask('hello', {});
      expect(session?.view.places.length).toBe(lists + 1);
      await again();
      const { session: now } = await (await tab()).ask('hello', {});
      expect(now?.view.places.length).toBe(lists + 1);
      expect(now?.view.active).toBe(small.info.path);
      expect(folder).toBeDefined();
    });
  });
});

// ------------------------------------------------------------------------- two tabs

/** Longer than any answer takes. */
const WAIT_TIME_MAX = 30_000;

/** A tab that notes what it is told. */
interface Listener {
  readonly told: ServerMessage[];
  ask<O extends Op>(op: O, fields: Fields<O>): Promise<Answers[O]>;
  close(): void;
}

function listenerOf(
  send: (message: object) => void,
  listen: (take: (message: ServerMessage) => void) => void,
  close: () => void,
): Listener {
  const told: ServerMessage[] = [];
  const waiting = new Map<number, (message: ServerMessage) => void>();
  listen((message) => {
    const re = 're' in message ? message.re : undefined;
    const answered = typeof re === 'number' ? waiting.get(re) : undefined;
    if (answered && typeof re === 'number') {
      waiting.delete(re);
      answered(message);
    } else {
      told.push(message);
    }
  });
  let last = 0;
  const ask = <O extends Op>(op: O, fields: Fields<O>): Promise<Answers[O]> => {
    last += 1;
    const id = last;
    return new Promise((resolve, reject) => {
      const late = () => reject(new Error(`No answer to ${op} within ${WAIT_TIME_MAX} ms`));
      const timer = setTimeout(late, WAIT_TIME_MAX);
      waiting.set(id, (message) => {
        clearTimeout(timer);
        if ('ev' in message) reject(new Error(`${op} was refused: ${JSON.stringify(message).slice(0, 300)}`));
        else resolve(message as unknown as Answers[O]);
      });
      send({ id, op, ...fields });
    });
  };
  return { told, ask, close };
}

/** The page is answered with the cookie that the socket needs. Each call is another tab. */
async function connect(url: string): Promise<Listener> {
  const cookie = await new Promise<string>((resolve, reject) => {
    const request = http.get(url, { agent: false, timeout: WAIT_TIME_MAX }, (response) => {
      response.resume();
      resolve(response.headers['set-cookie']?.[0]?.split(';')[0] ?? '');
    });
    request.on('timeout', () => request.destroy(new Error('No answer')));
    request.on('error', reject);
  });
  const { host, origin } = new URL(url);
  // The types are those of a browser, which has no option for headers.
  const Socket = WebSocket as unknown as new (url: string, init: object) => WebSocket;
  const socket = new Socket(`ws://${host}/ws`, { headers: { cookie, origin } });
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('No connection')), WAIT_TIME_MAX);
    socket.onopen = () => {
      clearTimeout(timer);
      resolve();
    };
    socket.onerror = () => reject(new Error('The connection was refused'));
  });
  return listenerOf(
    (message) => socket.send(JSON.stringify(message)),
    (take) => {
      socket.onmessage = ({ data }) => take(JSON.parse(String(data)) as ServerMessage);
    },
    () => socket.close(),
  );
}

describe('two tabs', () => {
  it('a second tab hears the same', async () => {
    const steps: StageChange[] = [
      { kind: 'add', text: 'a == 1' },
      { kind: 'add', text: 'b == 1', parent: 1 },
      { kind: 'add', text: 'a == 1', rest: true },
      // It is there already.
      { kind: 'add', text: 'a == 1' },
      { kind: 'rename', stage: 1, name: 'ones' },
      { kind: 'rename', stage: 1, name: 'ones' },
      { kind: 'edit', stage: 3, text: 'a == 2' },
      { kind: 'edit', stage: 1, text: ' a == 2' },
      { kind: 'delete', stage: 1 },
    ];
    /** What each of two tabs has heard at the end, when they take turns. */
    const heard = async (tabs: [Listener, Listener]) => {
      let file = 0;
      for (const tab of tabs) file = (await tab.ask('hello', {})).files[0]?.id ?? 0;
      for (const [at, step] of steps.entries()) {
        await tabs[at % 2]?.ask('stages.change', { file, container: [], change: step });
      }
      const all: unknown[] = [];
      for (const tab of tabs) {
        // The answer comes after all that was told before it.
        await tab.ask('stages.get', { file, container: [] });
        const events = tab.told.flatMap((message) =>
          'ev' in message && message.ev === 'stages.updated'
            ? [{ container: message.container, isIt: message.file === file, stages: message.stages }]
            : [],
        );
        all.push(events);
        tab.close();
      }
      return all as { stages: Stage[] }[][];
    };
    const server = new DemoServer({ sessions: [] });
    const demoTab = () => {
      const transport = createDemoTransport(server);
      const send = (message: object) => transport.send(message as Parameters<typeof transport.send>[0]);
      return listenerOf(
        send,
        (take) => transport.onMessage(take),
        () => transport.close(),
      );
    };
    const ofDemo = await heard([demoTab(), demoTab()]);

    const folder = await mkdtemp(join(tmpdir(), 'bigjson-tabs-'));
    const path = join(folder, 'a.jsonl');
    await writeFile(path, '{"a":1}\n');
    const running = await startProgram({ data: folder, files: [path] });
    let ofProgram: { stages: Stage[] }[][];
    try {
      ofProgram = await heard([await connect(running.url), await connect(running.url)]);
    } finally {
      await running.stop();
      await rm(folder, { recursive: true, force: true });
    }
    expect(ofProgram).toEqual(ofDemo);
    // Six steps have changed something; each tab hears of those of the other one only.
    expect(ofProgram.map((events) => events.length)).toEqual([1, 5]);
    expect(ofProgram[1]?.at(-1)?.stages.map(({ id }) => id)).toEqual([3]);
  });
});
