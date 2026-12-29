// @vitest-environment happy-dom
// Random changes in two tabs, with the answers and events in every order that the program can
// give them. When nothing is on its way, both tabs must show what a new tab shows.
//
// The server of the changes, the views and the saves is a model of a few lines in this file; all
// else is answered by the demo server. What the hub of the program tells comes in one order in
// each tab, but the answers to steps can come before or after the events. Windows, texts and
// lists are read at any time, and come at any time after that.
//
// `BIGJSON_CHANGE_RUNS=3000` makes more runs; `BIGJSON_CHANGE_SEED=7` only that one, and tells its steps.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Client } from '../src/client.ts';
import { mountDataView } from '../src/dataview.ts';
import { DemoServer } from '../src/demo/server.ts';
import type { LineRef, TabFile } from '../src/files.ts';
import type {
  Change,
  ChangeEntry,
  ErrorCode,
  RecordId,
  RequestMessage,
  ViewId,
  ViewRecord,
} from '../src/protocol/index.ts';
import { Session } from '../src/session.ts';
import { failure, TestBackend, testClient } from './backend.ts';
import { endTimers, fileOf, LINE } from './view.ts';

const { env } = process;
const RUNS = Number(env.BIGJSON_CHANGE_RUNS ?? 60);
const ONLY = env.BIGJSON_CHANGE_SEED === undefined ? null : Number(env.BIGJSON_CHANGE_SEED);
/** So many runs wait for their timers together. */
const TOGETHER = 50;
const RECORDS = 60;
const SCREEN = 10;
/** Most records in a window. */
const WINDOW = 14;

const turn = () => new Promise((resolve) => setTimeout(resolve));

/** A record, whatever its id is at the moment. */
interface Row {
  uid: number;
  id: RecordId;
  at: number;
  number: number | null;
  text: string;
  state?: 'edited' | 'inserted' | 'deleted';
}
interface Made {
  seq: number;
  kind: 'set' | 'insert' | 'delete';
  id: RecordId;
  after?: RecordId | null;
  text: string;
}
interface Tab {
  backend: TestBackend;
  client: Client;
  session: Session;
  host: HTMLElement;
  views: Map<ViewId, { anchor: RecordId | null; keep: RecordId[] }>;
  /** From the hub, in one order. */
  told: object[];
  /** Answers to steps and saves. They can overtake what was told, and be overtaken. */
  answers: object[];
  /** Questions that nobody has looked at yet, and answers to them. */
  asked: RequestMessage[];
  read: object[];
}

class Run {
  readonly steps: string[] = [];
  readonly tabs: Tab[] = [];
  readonly server = new DemoServer({
    samples: [fileOf(Array.from({ length: RECORDS }, (_, n) => this.#text(n)))],
    sessions: [],
  });
  #base: Row[] = [];
  rows: Row[] = [];
  rev = 0;
  changes: Made[] = [];
  #undo: Made[][] = [];
  #redo: Made[][] = [];
  /** The tab and the request of the save that runs. */
  #saving: { tab: Tab; id: number } | null = null;
  #lastSeq = 0;
  #lastUid = 0;
  #lastView = 100;
  readonly #stops: (() => void)[] = [];
  /** Of the demo server. */
  readonly #open = new Set<string>();
  #seed: number;

  constructor(seed: number) {
    this.#seed = (seed * 7_919 + 104_729) % 2_147_483_647;
    // The changes are those of this model.
    this.server.pending.count = () => this.changes.length;
    this.#setBase(
      Array.from({ length: RECORDS }, (_, n) => ({ uid: this.#newUid(), text: this.#text(n) })) as Row[],
    );
  }

  random(below: number): number {
    this.#seed = (this.#seed * 48_271) % 2_147_483_647;
    return this.#seed % below;
  }
  one<T>(all: readonly T[]): T {
    return all[this.random(all.length)] as T;
  }
  #text(n: number): string {
    return JSON.stringify({ n, list: [n, n + 1] });
  }
  #newUid(): number {
    this.#lastUid += 1;
    return this.#lastUid;
  }

  // ---------------------------------------------------------------- the server

  #setBase(rows: Row[]): void {
    let at = 0;
    this.#base = rows.map(({ uid, text }, index) => {
      const row = { uid, id: `${at}`, at, number: index + 1, text };
      at += text.length + 1;
      return row;
    });
    this.rows = this.#base;
  }
  get size(): number {
    return this.#base.reduce((sum, { text }) => sum + text.length + 1, 0);
  }

  /** The records as these changes make them. One whose record is not there has no effect. */
  #fold(changes: readonly Made[], uids: ReadonlyMap<RecordId, number>): Row[] {
    let rows = [...this.#base];
    for (const { kind, id, after, text } of changes) {
      if (kind === 'insert') {
        const place = rows.findIndex((row) => row.id === after);
        if (after !== null && place < 0) continue;
        const row: Row = {
          ...{ uid: uids.get(id) ?? this.#newUid(), id, at: rows[place]?.at ?? 0 },
          ...{ number: null, text, state: 'inserted' as const },
        };
        rows = rows.toSpliced(place + 1, 0, row);
        continue;
      }
      rows = rows.map((row) => {
        if (row.id !== id || row.state === 'deleted') return row;
        if (kind === 'delete') return { ...row, state: 'deleted' };
        return { ...row, text, state: row.state ?? 'edited' };
      });
    }
    return rows;
  }

  /** One step: another list of changes. Tells all tabs. */
  #take(changes: Made[]): void {
    const before = new Map(this.rows.map((row) => [row.id, row]));
    const uids = new Map(this.rows.map(({ id, uid }) => [id, uid]));
    this.changes = changes;
    this.rows = this.#fold(changes, uids);
    this.rev += 1;
    const after = new Map(this.rows.map((row) => [row.id, row]));
    const isOther = (id: RecordId) => JSON.stringify(before.get(id)) !== JSON.stringify(after.get(id));
    const all = [...new Set([...before.keys(), ...after.keys()])].filter(isOther);
    // Now and then nobody knows which ones.
    const touched = this.random(5) === 0 ? null : all;
    this.#tellAll({
      ...{ ev: 'changes.updated', file: 1, count: changes.length, rev: this.rev, touched },
      ...{ undoable: this.#undo.length > 0, redoable: this.#redo.length > 0 },
    });
    this.#tellFiles();
  }
  #tellAll(message: object): void {
    for (const tab of this.tabs) tab.told.push(message);
  }
  #tellFiles(): void {
    const facts = { size: this.size, records: this.#base.length };
    this.server.file(1).info = { ...this.server.file(1).info, ...facts };
    this.#tellAll({ ev: 'files.updated', files: this.server.files });
  }

  /** Every request that this model answers. `false`: the demo server does. */
  receive(tab: Tab, message: RequestMessage): boolean {
    const answer = (content: object) => void tab.answers.push({ re: message.id, ...content });
    const refuse = (code: ErrorCode) => answer(failure(code));
    switch (message.op) {
      case 'view.open':
      case 'view.window':
      case 'record.get':
      case 'change.list':
        tab.asked.push(message);
        return true;
      case 'view.hint': {
        const view = tab.views.get(message.view);
        if (view) Object.assign(view, { anchor: message.anchor, keep: message.keep ?? view.keep });
        tab.read.push({ re: message.id, ...(view ? {} : failure('not_open')) });
        return true;
      }
      case 'view.close':
        tab.views.delete(message.view);
        answer({});
        return true;
      case 'save':
        if (this.#saving) {
          refuse('saving');
        } else {
          this.#saving = { tab, id: message.id };
          // A small file is saved before anything is told.
          if (this.random(2) === 0) {
            this.#tellAll({ ev: 'save.progress', file: 1, written: 1, total: 4, done: false });
          }
        }
        return true;
      case 'change.add':
      case 'change.undo':
      case 'change.redo':
      case 'change.discard':
      case 'change.revert':
        if (this.#saving) refuse('saving');
        else this.#step(message, answer, refuse);
        return true;
      default:
        return false;
    }
  }

  #step(message: RequestMessage, answer: (content: object) => void, refuse: (code: ErrorCode) => void): void {
    const push = (changes: Made[]) => {
      this.#undo.push(this.changes);
      this.#redo = [];
      this.#take(changes);
    };
    const walk = (from: Made[][], to: Made[][]) => {
      answer({});
      const changes = from.pop();
      if (!changes) return;
      to.push(this.changes);
      this.#take(changes);
    };
    if (message.op === 'change.undo') walk(this.#undo, this.#redo);
    else if (message.op === 'change.redo') walk(this.#redo, this.#undo);
    else if (message.op === 'change.discard') {
      answer({});
      if (this.changes.length > 0) push([]);
    } else if (message.op === 'change.revert') {
      const rest = this.changes.filter(({ seq }) => seq !== message.seq);
      if (rest.length === this.changes.length) {
        refuse('change_refused');
        return;
      }
      answer({});
      push(rest);
    } else if (message.op === 'change.add') {
      const { change } = message;
      const target = change.kind === 'insert' ? change.after : 'id' in change ? change.id : null;
      const row = this.rows.find(({ id }) => id === target);
      if (target !== null && !row) {
        refuse('bad_id');
        return;
      }
      if (row?.state === 'deleted' && change.kind !== 'insert') {
        refuse('change_refused');
        return;
      }
      if (change.kind === 'set' && change.text === row?.text) {
        answer({ seq: 0 });
        return;
      }
      this.#lastSeq += 1;
      const seq = this.#lastSeq;
      const text = 'text' in change ? change.text : '';
      const isInsert = change.kind === 'insert';
      const id = isInsert ? `${(target ?? 'start').split('+')[0]}+${seq}` : (target ?? '');
      answer({ seq, ...(isInsert && { id }) });
      push([...this.changes, { seq, kind: change.kind as Made['kind'], id, after: target, text }]);
    }
  }

  /** The save that runs ends. */
  #endSave(): void {
    if (!this.#saving) return;
    const { tab, id } = this.#saving;
    this.#saving = null;
    const progress = { ev: 'save.progress', file: 1, written: 4, total: 4, done: true };
    if (this.random(4) === 0) {
      this.steps.push('< the save fails');
      tab.answers.push({ re: id, ...failure('write_failed') });
      this.#tellAll({ ...progress, failed: true });
      return;
    }
    this.steps.push('< the save ends');
    if (this.changes.length === 0) {
      tab.answers.push({ re: id, file: this.server.files[0], identity: {}, anchors: [] });
      this.#tellAll({ ...progress, failed: true });
      return;
    }
    const before = this.rows;
    this.#setBase(before.filter(({ state }) => state !== 'deleted'));
    const ids = new Map(this.#base.map((row) => [row.uid, row.id]));
    const moved = (id: RecordId | null) => ids.get(before.find((row) => row.id === id)?.uid ?? -1);
    /** Of the record, or of the next one that is left, or of the one before. */
    const beside = (id: RecordId | null): RecordId | null => {
      const at = before.findIndex((row) => row.id === id);
      if (at < 0) return null;
      const isLeft = ({ state }: Row) => state !== 'deleted';
      const row = before.slice(at).find(isLeft) ?? before.slice(0, at).findLast(isLeft);
      return moved(row?.id ?? null) ?? null;
    };
    const anchorsOf = ({ views }: Tab) =>
      [...views].map(([view, { anchor, keep }]) => {
        const pairs = keep.flatMap((id) => (moved(id) === undefined ? [] : [[id, moved(id)]]));
        return { view, container: [], anchor: beside(anchor), ids: Object.fromEntries(pairs) };
      });
    this.changes = [];
    this.#undo = [];
    this.#redo = [];
    this.rev += 1;
    tab.answers.push({ re: id, file: this.server.files[0], identity: {}, anchors: anchorsOf(tab) });
    for (const one of this.tabs) one.told.push({ ...progress, anchors: anchorsOf(one) });
    for (const one of this.tabs) one.views.clear();
    this.#tellFiles();
  }

  #answerTo(tab: Tab, message: RequestMessage): object {
    const { rows, rev } = this;
    if (message.op === 'view.open') {
      this.#lastView += 1;
      tab.views.set(this.#lastView, { anchor: null, keep: [] });
      const facts = { records: this.#base.length, start: 0, end: this.size };
      return { view: { id: this.#lastView, kind: 'list', ...facts } };
    }
    if (message.op === 'change.list') {
      const older = this.changes.filter(({ seq }) => message.before === undefined || seq < message.before);
      const some = older.slice(-3);
      const changes = some.map(({ seq, kind, id, text }) => ({
        ...{ seq, kind, container: [], id, number: null, after: text },
        ...(kind === 'set' && { before: '', path: [] }),
      })) as ChangeEntry[];
      return {
        ...{ changes, rev, undoable: this.#undo.length > 0, redoable: this.#redo.length > 0 },
        ...(older.length > some.length && { older: older.length - some.length }),
      };
    }
    if (message.op === 'record.get') {
      const row = rows.find(({ id }) => id === message.record);
      return row ? { rev, text: row.text, bytes: row.text.length, valid: true } : failure('bad_id');
    }
    if (message.op !== 'view.window') throw new Error(message.op);
    if (!tab.views.has(message.view)) return failure('not_open');
    const { from, dir, inclusive } = message;
    let at = rows.length - 1;
    if ('id' in from) at = rows.findIndex(({ id }) => id === from.id);
    else if ('number' in from) at = rows.findIndex(({ number }) => number === from.number);
    else {
      const found = rows.findIndex((row) => row.at >= Math.floor(from.fraction * this.size));
      if (found >= 0) at = found;
    }
    if (at < 0) return failure('bad_id');
    if (!inclusive) at += dir;
    // An answer has at most 4 MiB, so it can be shorter than what was asked for.
    const count = this.random(4) === 0 ? 1 + this.random(message.count) : message.count;
    const [first, last] = dir === 1 ? [at, at + count] : [Math.max(0, at + 1 - count), at + 1];
    const records = rows.slice(first, last).map((row) => this.recordOf(row));
    const isEnd = dir === 1 ? last >= rows.length : first === 0;
    return { records, end: isEnd ? 'end' : null, checked: 0, rev };
  }

  recordOf({ id, at, number, text, state }: Row): ViewRecord {
    return { ...{ id, at, number, bytes: text.length, valid: true }, ...(state && { state }), text };
  }

  // ------------------------------------------------------------------ the tabs

  async addTab(): Promise<Tab> {
    const backend = new TestBackend(this.server);
    const client = testClient(backend);
    client.onState((state) => {
      if (state === 'open') Object.assign(client.hello?.limits as object, { windowRecords: WINDOW });
    });
    const host = document.createElement('div');
    document.body.append(host);
    const { made: session, stop } = listeningOf(() => {
      const page = new Session(client);
      page.attach(mountDataView(host, page));
      return page;
    });
    this.#stops.push(stop);
    const tab: Tab = {
      ...{ backend, client, session, host, views: new Map() },
      ...{ told: [], answers: [], asked: [], read: [] },
    };
    const name = this.tabs.length;
    backend.reply = (message) => {
      if (this.receive(tab, message)) return 'hold';
      this.#open.add(`${name} ${message.id}`);
      return undefined;
    };
    backend.keepsBack = (message) => {
      if ('re' in message) this.#open.delete(`${name} ${message.re}`);
      // Its views and its files are those of this model.
      return 'ev' in message && message.ev !== 'error';
    };
    this.tabs.push(tab);
    const started = session.start();
    await this.quiet();
    await started;
    return tab;
  }

  fileOf({ session }: Tab): TabFile {
    return session.active as TabFile;
  }

  /** One thing arrives somewhere. `false`: nothing is on its way. */
  deliver(): boolean {
    const ways: (() => void)[] = [];
    for (const { backend, told, answers, read } of this.tabs) {
      const push = (from: object[], at = 0) => backend.push(from.splice(at, 1)[0] as object);
      if (told.length > 0) ways.push(() => push(told));
      if (answers.length > 0) ways.push(() => push(answers));
      if (read.length > 0) ways.push(() => push(read, this.random(read.length)));
    }
    for (const tab of this.tabs) {
      if (tab.asked.length === 0) continue;
      ways.push(() => {
        const [message] = tab.asked.splice(this.random(tab.asked.length), 1);
        if (message) tab.read.push({ re: message.id, ...this.#answerTo(tab, message) });
      });
    }
    if (ways.length === 0) return false;
    this.one(ways)();
    return true;
  }

  /** Until nothing is on its way. A save that runs goes on. */
  async quiet(): Promise<void> {
    for (let still = 0, turns = 0; still < 4; turns++) {
      if (turns > 5_000) throw new Error('the page asks without end');
      await turn();
      if (this.deliver() || this.#open.size > 0) still = 0;
      else still += 1;
    }
  }

  /** The uids of the rows on the screen. */
  screenOf({ session, host }: Tab): number[] {
    const rows = [...host.querySelectorAll<HTMLElement>('.flow .row')];
    const ids = rows.map((row) => session.view.lineAt(row)?.id);
    return [...new Set(ids)].map((id) => this.rows.find((row) => row.id === id)?.uid ?? -1);
  }

  /** The tab shows what the server has. */
  checkTab(tab: Tab): void {
    const file = this.fileOf(tab);
    const { place, pending } = file;
    const { windows } = place;
    if (!windows) throw new Error('there is no view');
    expect(tab.session.client.state).toBe('open');
    expect(windows.isOutdated, 'old records').toBe(false);
    expect(pending, 'the numbers').toMatchObject({
      ...{ count: this.changes.length, saving: null },
    });
    // After a save nobody tells the new state: it is known with the next change.
    if (this.changes.length > 0) {
      expect(pending).toMatchObject({ rev: this.rev, undoable: this.#undo.length > 0 });
      expect(pending.redoable).toBe(this.#redo.length > 0);
    }
    const cached = this.rows.filter(({ id }) => windows.record(id));
    expect(cached.length, 'records').toBeGreaterThan(0);
    for (const row of cached) expect(windows.record(row.id)).toEqual(this.recordOf(row));
    const start = this.rows.indexOf(cached[0] as Row);
    expect(this.rows.slice(start, start + cached.length), 'a gap').toEqual(cached);
    const screen = this.screenOf(tab);
    const top = this.rows.findIndex(({ uid }) => uid === screen[0]);
    expect(top, 'the top row').toBeGreaterThanOrEqual(0);
    expect(screen).toEqual(this.rows.slice(top, top + screen.length).map(({ uid }) => uid));
    // Texts as well: a row that was not drawn again shows the old one.
    for (const row of tab.host.querySelectorAll<HTMLElement>('.flow .row')) {
      const line = tab.session.view.lineAt(row) as LineRef;
      if (line.kind !== 'compact') continue;
      const { text } = this.rows.find(({ id }) => id === line.id) as Row;
      expect(row.querySelector('.code')?.textContent?.replace(/\s/g, '')).toContain(text);
    }
    if (place.editor?.id) expect(this.rows.some(({ id }) => id === place.editor?.id)).toBe(true);
  }

  // ----------------------------------------------------------------- the steps

  /** A record that the tab sees. */
  seen({ session }: Tab): RecordId | null {
    const { windows, anchor } = session.place ?? {};
    let id = anchor?.id ?? null;
    for (let steps = this.random(SCREEN); id !== null && steps > 0; steps--) {
      const next = windows?.record(id) ? windows.next(id, 1) : 'end';
      if (typeof next === 'string') break;
      id = next.id;
    }
    return id;
  }

  step(): void {
    const tab = this.one(this.tabs);
    const { session } = tab;
    const { changes } = session;
    const file = this.fileOf(tab);
    const name = this.tabs.indexOf(tab);
    const id = this.seen(tab);
    const pin: LineRef | undefined =
      id !== null && this.random(2) === 0 ? { id, key: '[]', path: [], kind: 'compact' } : undefined;
    const add = (change: Partial<Change>) =>
      void changes.add({ container: [], ...change } as Change, pin).then((made) => {
        if (made === undefined) throw new Error('no id');
      });
    const text = JSON.stringify({ n: 1_000 + this.random(9_000), list: [1] });
    const { entries } = file.pending;
    const ways: [string, () => void][] = [
      [`set ${id}`, () => id !== null && add({ kind: 'set', id, path: [], text })],
      [`set ${id}`, () => id !== null && add({ kind: 'set', id, path: [], text })],
      [`insert after ${id}`, () => add({ kind: 'insert', after: id, text })],
      ['insert at the start', () => add({ kind: 'insert', after: null, text })],
      [`delete ${id}`, () => id !== null && add({ kind: 'delete', id })],
      [`restore ${id}`, () => id !== null && void changes.restore(id)],
      ['undo', () => void changes.undo()],
      ['redo', () => void changes.redo()],
      ['discard', () => void changes.discard()],
      ['list', () => void changes.list(file)],
      ['more', () => void changes.list(file, true)],
      ['revert', () => entries?.length && void changes.revert(this.one(entries).seq)],
      ['save', () => void changes.save(file).catch(() => {})],
      ['the save ends', () => this.#endSave()],
      ['the save ends', () => this.#endSave()],
      ['go to', () => session.goTo({ fraction: this.random(10) / 10 })],
      ['last', () => session.goTo('last')],
      [`fold ${id}`, () => id !== null && session.toggleFold({ id, key: '[]', path: [], kind: 'compact' })],
      [`edit ${id}`, () => id !== null && changes.openEditor(id, 'typed', false)],
      ['reload', () => this.random(3) === 0 && this.#reload()],
    ];
    const [what, run] = this.one(ways);
    this.steps.push(`${name}: ${what}`);
    run();
  }

  /** Another program asks for it: all tabs hear only that nothing is pending any more. */
  #reload(): void {
    if (this.#saving) return;
    this.steps.push('< it was read again');
    this.changes = [];
    this.#undo = [];
    this.#redo = [];
    this.rows = this.#base;
    this.rev += 1;
    for (const { views } of this.tabs) views.clear();
    this.#tellFiles();
  }

  /** The records on the top, what is unfolded and what is edited are the same after a save. */
  async saveInPeace(): Promise<void> {
    const [tab, other] = this.random(2) === 0 ? this.tabs : this.tabs.toReversed();
    if (!tab || !other) return;
    void tab.session.changes.add({ kind: 'insert', container: [], after: null, text: '{"new":1}' });
    const folded = this.seen(other);
    if (folded !== null) other.session.toggleFold({ id: folded, key: '[]', path: [], kind: 'compact' });
    await this.quiet();
    const isTold = ({ session, views }: Tab) =>
      views.size > 0 && session.place?.windows?.told === session.place?.anchor?.id;
    const isKept = () =>
      folded === null || [...other.views.values()].some(({ keep }) => keep.includes(folded));
    for (let turns = 0; !this.tabs.every(isTold) || !isKept(); turns++) {
      if (turns > 2_000) throw new Error('the server does not hear what is on the screen');
      await turn();
      await this.quiet();
    }
    for (const one of this.tabs) this.checkTab(one);
    const isOpen = (id: RecordId | undefined) =>
      id !== undefined && this.fileOf(other).place.folds.isOpen(id, []);
    const uid = this.rows.find(({ id }) => id === folded)?.uid;
    const wasOpen = isOpen(folded ?? undefined);
    const tops = this.tabs.map((one) => this.screenOf(one)[0]);
    const isLeft = tops.map((top) => this.rows.find((row) => row.uid === top)?.state !== 'deleted');
    this.steps.push('save in peace');
    void tab.session.changes.save(this.fileOf(tab)).catch(() => {});
    await this.quiet();
    this.#endSave();
    await this.quiet();
    if (this.changes.length > 0) return; // it has failed
    this.tabs.forEach((one, index) => {
      this.checkTab(one);
      const screen = this.screenOf(one);
      // At the end of a list that has become shorter, there are more above.
      const isAtEnd = screen.includes(this.rows.at(-1)?.uid ?? -1);
      if (isLeft[index] && !isAtEnd) expect(screen[0], 'the record at the top').toBe(tops[index]);
    });
    const now = this.rows.find((row) => row.uid === uid)?.id;
    if (now !== undefined) expect(isOpen(now), 'what was unfolded').toBe(wasOpen);
  }

  async all(): Promise<void> {
    try {
      await this.addTab();
      await this.addTab();
      for (const tab of this.tabs) this.checkTab(tab);
      for (let rounds = 0; rounds < 3; rounds++) {
        for (let steps = 4 + this.random(10); steps > 0; steps--) {
          this.step();
          for (let news = this.random(6); news > 0; news--) {
            await turn();
            this.deliver();
          }
        }
        this.steps.push('< all');
        await this.quiet();
        this.#endSave();
        await this.quiet();
        for (const tab of this.tabs) this.checkTab(tab);
        await this.saveInPeace();
      }
      // What a new tab shows.
      const [tab] = this.tabs as [Tab];
      tab.session.goTo('first');
      await this.quiet();
      const other = await this.addTab();
      this.checkTab(other);
      const [old, made] = [this.fileOf(tab), this.fileOf(other)];
      expect(made.pending.count).toBe(old.pending.count);
      const texts = ({ host }: Tab) => [...host.querySelectorAll('.flow .row')].map((row) => row.textContent);
      old.place.folds.setAll(false);
      tab.session.changes.closeEditor(); // it has a row of its own, and the new tab has none
      tab.session.foldAll(false);
      await this.quiet();
      expect(texts(tab)).toEqual(texts(other));
    } finally {
      for (const { client, host } of this.tabs) {
        client.close();
        host.remove();
      }
      for (const stop of this.#stops) stop();
    }
  }
}

const rejected: unknown[] = [];
const noteRejected = (reason: unknown) => rejected.push(reason);

/** Runs in the order in which they were noted, when the test is over. */
const undos: (() => void)[] = [];
function replace(on: object, name: string, description: PropertyDescriptor): void {
  const before = Object.getOwnPropertyDescriptor(on, name);
  Object.defineProperty(on, name, { configurable: true, ...description });
  undos.push(() => {
    if (before) Object.defineProperty(on, name, before);
    else Reflect.deleteProperty(on, name);
  });
}
/** The sizes of `giveSizes`. A spy keeps every element that it was asked about, and here there are millions. */
function giveSizes(): void {
  const { prototype } = HTMLElement;
  const box = { top: 0, left: 0, width: 800, height: LINE };
  replace(prototype, 'clientHeight', { get: () => SCREEN * LINE });
  replace(prototype, 'clientWidth', { get: () => box.width });
  replace(prototype, 'getBoundingClientRect', { value: () => box });
  vi.stubGlobal('requestAnimationFrame', (run: () => void) => setTimeout(run));
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe(): void {}
    },
  );
}
/** A page listens as long as it is open. These end with their run. */
function listeningOf<T>(work: () => T): { made: T; stop: () => void } {
  const stops: (() => void)[] = [];
  const before = [window, document].map((target) => {
    const own = target.addEventListener;
    target.addEventListener = (...all: Parameters<typeof own>) => {
      own.apply(target, all);
      stops.push(() => target.removeEventListener(all[0], all[1], all[2] as EventListenerOptions));
    };
    return () => {
      target.addEventListener = own;
    };
  });
  try {
    return { made: work(), stop: () => stops.forEach((stop) => void stop()) };
  } finally {
    for (const back of before) back();
  }
}
beforeEach(() => {
  endTimers();
  giveSizes();
});
afterEach(() => {
  process.off('unhandledRejection', noteRejected);
  vi.unstubAllGlobals();
  for (const undo of undos.splice(0)) undo();
  vi.restoreAllMocks();
});

it('random changes in two tabs leave both at what a new tab shows', async () => {
  process.on('unhandledRejection', noteRejected);
  const failures: string[] = [];
  const seeds = ONLY === null ? Array.from({ length: RUNS }, (_, seed) => seed) : [ONLY];
  for (let at = 0; at < seeds.length; at += TOGETHER) {
    await Promise.all(
      seeds.slice(at, at + TOGETHER).map(async (seed) => {
        const run = new Run(seed);
        try {
          await run.all();
        } catch (error) {
          failures.push(`seed ${seed}: ${run.steps.join('; ')}\n${String(error).slice(0, 600)}`);
        }
        if (ONLY !== null) console.log(run.steps.join('\n'));
      }),
    );
  }
  expect(failures.length, failures.slice(0, 3).join('\n\n')).toBe(0);
  expect(rejected).toEqual([]);
  // Each wait ends after a number of turns, so no run hangs, however slow the machine is.
}, 0);
