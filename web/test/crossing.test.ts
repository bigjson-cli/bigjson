// @vitest-environment happy-dom
// Two tabs, and lines of equal length: when one tab saves or has the file read again, each id leads
// to another record. What the other tab does then reaches the record that its user has seen, or none.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Container } from '../src/demo/containers.ts';
import { DemoServer } from '../src/demo/server.ts';
import type { LineRef } from '../src/files.ts';
import type { ChangeEntry, RecordId } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { connect, type TestTab } from './connect.ts';
import { drawn, fileOf, giveSizes, type Shown, showView } from './view.ts';

const ends: (() => void)[] = [];
beforeEach(() => {
  giveSizes();
  // The demo answers in a turn of its own. A thousand histories have too many of them for a timer.
  const later = setTimeout;
  const soon = (run: () => void, delay = 0) => (delay > 0 ? later(run, delay) : setImmediate(run));
  vi.stubGlobal('setTimeout', soon);
});
afterEach(() => {
  for (const end of ends.splice(0)) end();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Numbers that look random and are the same in every run. */
function dice(seed: number): (below: number) => number {
  let state = (seed * 0x9e37_79b1) >>> 0;
  return (below) => {
    state = (Math.imul(state, 1_103_515_245) + 12_345) >>> 0;
    return (state >>> 8) % below;
  };
}

const COUNT = 6;
/** Each line has the same length, and a number that no other one ever had. */
const line = (k: number) => JSON.stringify({ k: 100_000 + k, l: [0], v: 'aaaaaaaaa' });
let made = 0;
const fresh = () => Array.from({ length: COUNT }, () => line(++made));
const nameOf = (text: string): number => (JSON.parse(text) as { k: number }).k;

/** From now on another program has written the file whenever it is read again. */
function writeBeforeReading(server: DemoServer): void {
  const { pending } = server;
  const forget = pending.forget.bind(pending);
  const drop = pending.mayBeDropped.bind(pending);
  // The first thing that a reload does, and it can be refused.
  pending.mayBeDropped = (file, rev) => {
    drop(file, rev);
    pending.forget = (id) => {
      pending.forget = forget;
      write(server);
      forget(id);
    };
  };
}

function write(server: DemoServer): void {
  const root: Container = new DemoServer({ samples: [fileOf(fresh())], sessions: [] }).file(1).root;
  const file = server.file(1);
  Object.assign(file, { root, info: { ...file.info, size: root.end } });
}

/** The record that has an id now. `null`: none has. */
function nowAt(server: DemoServer, id: RecordId): number | null {
  const rows = server.pending.rowsOf(server.file(1), []);
  const cursor = rows.find(id);
  const row = cursor && rows.rowAt(cursor);
  return row ? nameOf(row.record.text) : null;
}

/** Each save of the demo lies on top of the one before it, and reads through all of them. */
const MOST_SAVES = 5;
let saves = 0;

/** What another tab does with the file. */
async function anotherTab(server: DemoServer, tab: TestTab, roll: (below: number) => number) {
  const { rev, changes } = await tab.ask('change.list', { file: 1 });
  const { root } = server.file(1);
  const id = root.record(roll(root.count)).id;
  const kind = roll(5);
  if (kind === 0 || saves === MOST_SAVES) {
    saves = 0;
    // Somebody can have changed something meanwhile.
    await tab.ask('file.reload', { file: 1, drop: rev }).catch(() => {});
  } else if (kind < 3 && changes.length > 0) {
    saves += 1;
    await tab.ask('save', { file: 1 });
  } else if (roll(2) === 0 && root.count > 3) {
    await tab.ask('change.add', { file: 1, change: { kind: 'delete', container: [], id } }).catch(() => {});
  } else if (root.count < 12) {
    const text = line(++made);
    await tab.ask('change.add', { file: 1, change: { kind: 'insert', container: [], after: null, text } });
  }
}

it('nothing reaches another record on the demo server', async () => {
  const HISTORIES = 1_000;
  const server = new DemoServer({ samples: [fileOf(fresh())] });
  writeBeforeReading(server);
  const [tab, other] = [connect(server), connect(server)];
  ends.push(
    () => tab.transport.close(),
    () => other.transport.close(),
  );
  let [done, refused] = [0, 0];
  for (let seed = 1; seed <= HISTORIES; seed++) {
    const roll = dice(seed);
    const pick = <T>(all: readonly T[]): T => all[roll(all.length)] as T;
    const records: { id: RecordId; name: number; rev: number }[] = [];
    const entries: { entry: ChangeEntry; rev: number }[] = [];
    const reach = async (what: string, send: () => Promise<unknown>, isRight: () => boolean) => {
      // Looked at before: a change can take the record away.
      const right = isRight();
      try {
        await send();
        expect(right, `seed ${seed}: ${what}`).toBe(true);
        done += 1;
      } catch (error) {
        const { code } = error as { code?: string };
        if (code === undefined) throw error;
        refused += 1;
      }
    };
    for (let step = 0; step < 12; step++) {
      const kind = roll(9);
      if (kind < 2) {
        const { view } = await tab.ask('view.open', { file: 1, container: [], spec: null });
        const fields = { view: view.id, from: { fraction: 0 }, dir: 1, count: 50, inclusive: true } as const;
        const answer = await tab.ask('view.window', fields);
        for (const { id, text } of answer.records) records.push({ id, name: nameOf(text), rev: answer.rev });
        await tab.ask('view.close', { view: view.id });
      } else if (kind === 2) {
        const { changes, rev } = await tab.ask('change.list', { file: 1 });
        for (const entry of changes) entries.push({ entry, rev });
      } else if (kind < 5) {
        await anotherTab(server, other, roll);
      } else if (kind === 5 && entries.length > 0) {
        const { entry, rev } = pick(entries);
        const isThere = () =>
          server.pending.list(server.file(1)).changes.some((one) => {
            const [a, b] = [
              { ...one, rests: false },
              { ...entry, rests: false },
            ];
            return JSON.stringify(a) === JSON.stringify(b);
          });
        await reach('a revert', () => tab.ask('change.revert', { file: 1, seq: entry.seq, rev }), isThere);
      } else if (records.length > 0) {
        const { id, name, rev } = pick(records);
        const of = { container: [], id };
        const isRight = () => nowAt(server, id) === name;
        if (kind < 8) {
          const change = { kind: 'set' as const, ...of, path: ['l'], text: String(roll(99)) };
          await reach('an edit', () => tab.ask('change.add', { file: 1, change, rev }), isRight);
        } else {
          const fields = { file: 1, container: [], record: id, path: [], rev };
          await reach('a zoom', () => tab.ask('container.find', fields), isRight);
        }
      }
    }
    tab.events.length = 0;
    other.events.length = 0;
  }
  expect(done).toBeGreaterThan(HISTORIES);
  expect(refused).toBeGreaterThan(HISTORIES / 2);
}, 60_000);

/** The page of a user, and another tab. All that the page asks for is looked at when it arrives. */
async function twoTabs() {
  const page: Shown = await showView({ samples: [fileOf(fresh())] });
  await drawn(page);
  const { session } = page;
  const { server } = page.backend;
  writeBeforeReading(server);
  const other = connect(server);
  ends.push(
    () => page.client.close(),
    () => other.transport.close(),
  );
  const seen = { refused: 0, done: 0, wrong: [] as string[] };
  /** The record that the user means with the next question for a path. */
  const meant: { zoom: number | null } = { zoom: null };
  // Looked at in the moment in which it is done: a text says for which record it was meant.
  const { pending } = server;
  const [add, find, check] = [pending.add, pending.find, pending.checkSeen].map((run) =>
    run.bind(pending),
  ) as [typeof pending.add, typeof pending.find, typeof pending.checkSeen];
  const note = (id: RecordId, name: number | null) => {
    if (nowAt(server, id) !== name) seen.wrong.push(`${id} is ${nowAt(server, id)}, and not ${name}`);
    seen.done += 1;
  };
  pending.checkSeen = (file, rev) => {
    try {
      check(file, rev);
    } catch (error) {
      seen.refused += 1;
      throw error;
    }
  };
  pending.add = (file, change, view) => {
    const isOfPage = (change.kind === 'set' || change.kind === 'replace') && change.text.includes('"for"');
    if (isOfPage) note(change.id, (JSON.parse(change.text) as { for: number }).for);
    return add(file, change, view);
  };
  pending.find = (file, container, record, path) => {
    note(record, meant.zoom);
    return find(file, container, record, path);
  };
  return { ...page, server, session, other, seen, meant };
}

const turns = async (count: number) => {
  for (let turn = 0; turn < count; turn++) await new Promise((resolve) => setTimeout(resolve));
};

it('nothing reaches another record from the page', async () => {
  const HISTORIES = 1_000;
  const { session, server, other, seen, meant } = await twoTabs();
  const { changes } = session;
  let sent = 0;
  for (let seed = 1; seed <= HISTORIES; seed++) {
    const roll = dice(seed);
    const now = () => session.place?.windows;
    await until(() => now()?.isOutdated === false && !now()?.isEmpty, `the rows, seed ${seed}`);
    const { root } = server.file(1);
    const shown = Array.from({ length: root.count }, (_, at) => root.record(at).id)
      .flatMap((id) => now()?.record(id) ?? [])
      .filter(({ state }) => state === undefined);
    const record = shown[roll(Math.max(1, shown.length))];
    if (!record) {
      await anotherTab(server, other, roll); // all that are left are marked deleted
      await turns(3);
      continue;
    }
    // The user has a menu, or an editor, open on it.
    const name = nameOf(record.text);
    const ref: LineRef = changes.seen({ id: record.id, key: '[]', path: [], kind: 'compact' });
    const isEditor = roll(4) === 0;
    const text = JSON.stringify({ k: name, for: name });
    if (isEditor) changes.openEditor(record.id, text, false);
    for (let more = roll(3); more > 0; more--) {
      const work = anotherTab(server, other, roll);
      if (roll(2) === 0) await work;
      await turns(roll(4));
    }
    const { editor } = session.place ?? {};
    if (isEditor) {
      // It has the new id after a save, and is closed when the file was read again.
      if (editor?.id) {
        sent += 1;
        const { id } = editor;
        void changes.add({ kind: 'replace', container: [], id, text: editor.text });
      }
    } else if (roll(3) === 0) {
      meant.zoom = name;
      void changes.find(ref.id, [], ref.rev);
    } else {
      sent += 1;
      void changes.add({ kind: 'set', container: [], id: ref.id, path: ['l'], text }, ref);
    }
    await turns(3);
    changes.closeEditor();
    expect(seen.wrong, `seed ${seed}`).toEqual([]);
  }
  expect(sent).toBeGreaterThan(HISTORIES / 2);
  expect(seen.done).toBeGreaterThan(HISTORIES / 4);
  expect(seen.refused).toBeGreaterThan(HISTORIES / 20);
}, 100_000);
