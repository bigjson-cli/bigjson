// `tally.*`: how many records of many files match, without a view of each.
import type { FileCount, FileId, TallyId, ViewKind } from '../../protocol/index.ts';
import * as terminal from '../../texts/terminal.ts';
import type { Condition } from '../evaluate.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { TALLY_FILES, TALLY_FILES_AT_ONCE } from '../limits.ts';
import type { KeySet } from '../overlay.ts';
import { Count } from '../passes.ts';
import type { DemoServer, DemoTab } from '../server.ts';
import { conditionOf, forLists } from '../stages.ts';

/** Each tab has one. */
const tallies = new WeakMap<DemoTab, Tally>();

const unreadable = (reason: string) => new Refusal('bad_request', terminal.messageUnreadable(reason));

export default {
  'tally.open': ({ files, spec }, { id, server, tab, afterAnswer }) => {
    if (spec.mode !== 'filter') throw new Refusal('internal', terminal.notYet);
    // not a text: no page of ours asks for it
    if (files.length > TALLY_FILES) throw unreadable('a tally names too many files');
    const condition = conditionOf(spec.text, spec.within ?? []);
    const ofLists = conditionOf(spec.text, forLists(spec.within ?? []));
    // not a text: no page of ours asks for it
    if (!condition || !ofLists) throw unreadable('a tally without a filter');
    const before = tallies.get(tab);
    // This one has waited longer than a newer one: that one wins, as in the program.
    if (before && before.id > id) return { tally: id };
    before?.end();
    const wanted = files.map(({ file }) => file);
    const tally = new Tally(id, wanted, { object: condition, list: ofLists }, server, tab);
    tallies.set(tab, tally);
    afterAnswer(() => tally.start());
    return { tally: id };
  },

  'tally.close': ({ tally: id }, { tab }) => {
    const tally = tallies.get(tab);
    // It may have ended already: the page cannot know that.
    if (tally?.id === id) tally.end();
    return {};
  },
} satisfies Handlers;

/** What is known of a file. */
interface Counted {
  /** `null`: its turn has not come, or it cannot be counted. */
  count: Count | null;
  state: 'waiting' | 'counting' | 'done';
}

class Tally {
  readonly id: TallyId;
  readonly #conditions: Record<ViewKind, Condition>;
  readonly #server: DemoServer;
  readonly #tab: DemoTab;
  /** In the order in which they are counted. */
  readonly #files: Map<FileId, Counted>;
  /** Those that are at work. */
  readonly #running = new Set<Count>();
  /** What the page is not told yet: of each file the newest. */
  readonly #news = new Map<FileId, FileCount>();
  #timer: ReturnType<typeof setTimeout> | undefined;
  #toldAt = Number.NEGATIVE_INFINITY;
  #hasToldDone = false;
  #isOver = false;

  constructor(
    id: TallyId,
    files: readonly FileId[],
    conditions: Record<ViewKind, Condition>,
    server: DemoServer,
    tab: DemoTab,
  ) {
    this.id = id;
    this.#conditions = conditions;
    this.#server = server;
    this.#tab = tab;
    this.#files = new Map(files.map((file) => [file, { count: null, state: 'waiting' }]));
  }

  start(): void {
    if (this.#isOver) return;
    this.#server.pending.followers.add(this.#follow);
    this.#goOn();
    this.#tellSoon();
  }

  end(): void {
    this.#isOver = true;
    this.#server.pending.followers.delete(this.#follow);
  }

  /** Nobody ends the tally of a tab that is closed. */
  get #isEnded(): boolean {
    if (!this.#isOver && !this.#server.tabs.has(this.#tab)) this.end();
    return this.#isOver;
  }

  readonly #follow = (id: FileId, touched: KeySet | null): (() => void) | undefined => {
    const file = this.#files.get(id);
    if (this.#isEnded || !file) return;
    if (touched) return file.count?.follow(touched);
    if (file.count) this.#running.delete(file.count);
    this.#news.delete(id);
    // What it finds from now on is of the records before.
    Object.assign(file, { count: null, state: 'waiting' });
    if (!this.#server.has(id)) this.#files.delete(id);
    // Who tells of it is not through with the file.
    setTimeout(() => {
      this.#goOn();
      this.#tellSoon();
    });
    return;
  };

  /** Counts the next files, as many as may be at work. */
  #goOn(): void {
    if (this.#isEnded) return;
    for (const [id, file] of this.#files) {
      if (this.#running.size >= TALLY_FILES_AT_ONCE) return;
      if (file.state === 'waiting') this.#begin(id, file);
    }
  }

  #begin(id: FileId, file: Counted): void {
    const open = this.#server.has(id) ? this.#server.file(id) : null;
    if (!open) {
      file.state = 'done';
      this.#news.set(id, { file: id, rev: 0, matched: 0, bytes: 0, checked: 0, done: true, failed: true });
      return;
    }
    file.state = 'counting';
    const { pending, pace } = this.#server;
    const count = new Count(
      () => pending.rowsOf(open, []),
      this.#conditions[open.root.kind],
      this.#server.index(open, [], open.root),
      pace,
      // After a save or a reload another one counts the file.
      () => !this.#isEnded && file.count === count,
      ({ matched, checked, done }) => {
        file.state = done ? 'done' : 'counting';
        this.#news.set(id, { file: id, rev: open.rev, matched, bytes: count.bytes, checked, done });
        this.#tellSoon();
      },
    );
    file.count = count;
    this.#running.add(count);
    void this.#run(count);
  }

  async #run(count: Count): Promise<void> {
    await count.run();
    // Many small files are done at once, and others wait for their turn, too.
    await new Promise((resolve) => setTimeout(resolve));
    this.#running.delete(count);
    this.#goOn();
    this.#tellSoon();
  }

  #tellSoon(): void {
    if (this.#isEnded || this.#timer !== undefined) return;
    this.#timer = setTimeout(() => {
      this.#timer = undefined;
      this.#tell();
    }, this.#server.pace.waitToTell(this.#toldAt));
  }

  #tell(): void {
    if (this.#isEnded) return;
    const done = [...this.#files.values()].every(({ state }) => state === 'done');
    const counts = [...this.#news.values()];
    if (counts.length === 0 && (!done || this.#hasToldDone)) return;
    this.#news.clear();
    this.#hasToldDone = done;
    this.#toldAt = performance.now();
    this.#tab.send({ ev: 'tally.counts', tally: this.id, counts, done });
  }
}
