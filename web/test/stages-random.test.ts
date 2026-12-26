// @vitest-environment happy-dom
// Random steps on stages, in a page and in a second tab of the demo server, with the answers
// in every order that the program can give them. After each step at which nothing is on its
// way, the page must show what the tree of the server says.
//
// `BIGJSON_STAGE_RUNS=5000` makes more runs; `BIGJSON_STAGE_SEED=7` only that one, and tells its steps.
import { afterEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { Condition } from '../src/demo/evaluate.ts';
import { DemoServer, Stepper } from '../src/demo/server.ts';
import { conditionOf } from '../src/demo/stages.ts';
import type { Place, TabPlace } from '../src/files.ts';
import type { RequestMessage, Stage, StageChange, ViewSpec } from '../src/protocol/index.ts';
import { Session } from '../src/session.ts';
import { chainOf } from '../src/stages.ts';
import type { ServerMessage } from '../src/transport.ts';
import { failure, TestBackend, testClient } from './backend.ts';
import { connect } from './connect.ts';
import { fileOf } from './view.ts';

const { env } = process;
const RUNS = Number(env.BIGJSON_STAGE_RUNS ?? 800);
const ONLY = env.BIGJSON_STAGE_SEED === undefined ? null : Number(env.BIGJSON_STAGE_SEED);
/** These steps are no answer to the question what is to stand in the bar. */
const KEEPS_BAR = /^(elsewhere|rename|count|the next|reload|lose|other|try|write)/;
/** So many runs wait for their timers together. */
const TOGETHER = 200;

const RECORDS = Array.from({ length: 24 }, (_, n) => ({ n, odd: n % 2 === 1 }));
const file = (name: string): SampleFile => ({
  ...fileOf(RECORDS.map((record) => JSON.stringify(record))),
  name,
});
const FILES = [file('one.jsonl'), file('two.jsonl')];
/** The last two are typing errors. */
const TEXTS = ['odd == true', 'n > 5', 'n > 11', 'n < 20', 'not odd', '"1"', 'n >', '(n'];

/** Two of these are too much for a chain: 100 regular expressions, and 1 MiB for all stages. */
const LARGE = [
  new Array(60).fill('/1/').join(' or '),
  new Array(45).fill('/[0-9]/').join(' or '),
  `n >= 0 or "${'x'.repeat(600_000)}"`,
];
/** How a text stands in the list of steps. */
const short = (text: string) => (text.length > 40 ? `${text.slice(0, 12)}… (${text.length})` : text);

/** The numbers of the records that a condition finds. */
const found = (condition: Condition | null): string =>
  RECORDS.flatMap((value, at) => {
    const raw = JSON.stringify(value);
    const record = { state: 'valid' as const, value, raw, line: at + 1, bytes: raw.length };
    return condition === null || condition.test(record) ? [at] : [];
  }).join();

/** All links of a view. A filter that has become a stage keeps its view, so the bar is the last link. */
const chainKey = (spec: ViewSpec | null): string =>
  JSON.stringify(
    spec?.mode === 'filter' ? [...(spec.within ?? []), ...(spec.text ? [{ text: spec.text }] : [])] : [],
  );
const sizeOf = (numbers: string): number => numbers.split(',').filter(Boolean).length;

const turn = () => new Promise((resolve) => setTimeout(resolve));

/** The page, and the answers that are on their way to it. */
class Run {
  readonly steps: string[] = [];
  /** Records are counted when a step says so. */
  readonly counting = new Stepper();
  readonly server = new DemoServer({
    ...{ samples: FILES, sessions: [] },
    filtering: { records: 7, step: this.counting },
  });
  readonly backend = new TestBackend(this.server);
  readonly session = new Session(testClient(this.backend));
  readonly other = connect(this.server);
  /** Those of `view.open` can come in any order; answers and events about trees keep theirs. */
  views: ServerMessage[] = [];
  trees: ServerMessage[] = [];
  readonly #ops = new Map<number, string>();
  readonly #answered = new Set<number>();
  /** What each view was asked for with. */
  readonly #specs = new Map<number, ViewSpec | null>();
  readonly #chains = new Map<number, string>();
  /** So many of the next views are not opened. */
  failing = 0;
  /** One was not opened since the records were right. */
  #hasFailed = false;
  /** Texts that nobody else types. */
  #typed = 100;
  /** What the user has typed last, until he does something else with the bar. */
  #bar: { place: TabPlace; text: string } | null = null;
  /** The filter that was entered last, until the user does something else with the bar. */
  #entered: { place: TabPlace; text: string } | null = null;
  #notices = 0;
  /** So many requests may be sent until the end of this step. */
  #budget = 100;
  /** A listener has seen a line end in the bar. */
  #ends = false;
  /** All that anybody may see in a bar. */
  readonly #texts = new Set(['', ...TEXTS, ...LARGE]);
  /** Requests of a connection that is lost get no answer. */
  #from = 0;
  #seed: number;
  #running = 0;

  constructor(seed: number) {
    this.session.on('notice', () => {
      this.#notices += 1;
    });
    // Whoever listens sees the bar, also while a view is on its way.
    for (const topic of ['filter', 'stages', 'place'])
      this.session.on(topic, () => this.place && this.session.active && this.lookAt(this.place));
    // The first numbers of seeds that lie side by side would be alike.
    this.#seed = (seed * 7_919 + 104_729) % 2_147_483_647;
    this.backend.reply = (message: RequestMessage) => {
      const { id, op } = message;
      this.#ops.set(id, op);
      if (op !== 'view.open') return undefined;
      this.#specs.set(id, message.spec);
      if (this.failing === 0) return undefined;
      this.failing -= 1;
      this.#hasFailed = true;
      this.#answered.add(id);
      return failure('internal', 'Broken.');
    };
    this.backend.keepsBack = (message) => {
      const re = 're' in message ? message.re : undefined;
      if (re !== undefined) this.#answered.add(re);
      const op = this.#ops.get(re ?? -1);
      if (re !== undefined && 'view' in message && typeof message.view === 'object') {
        this.#chains.set(message.view.id, chainKey(this.#specs.get(re) ?? null));
      }
      // A typing error is no failure of a view: the bar tells it.
      const isTypo =
        'span' in message && !('link' in message) && !String(message.message).includes('more than');
      if (op === 'view.open' && 'ev' in message && !isTypo) this.#hasFailed = true;
      if (op === 'view.open') this.views.push(message);
      else if (op?.startsWith('stages.') || ('ev' in message && message.ev === 'stages.updated'))
        this.trees.push(message);
      else return false;
      return true;
    };
  }

  random(below: number): number {
    this.#seed = (this.#seed * 48_271) % 2_147_483_647;
    return this.#seed % below;
  }

  one<T>(all: readonly T[]): T {
    return all[this.random(all.length)] as T;
  }

  /** Something that ends later. None of these may reject. */
  run(work: Promise<unknown>): void {
    this.#running += 1;
    void work.finally(() => {
      this.#running -= 1;
    });
  }

  get place(): TabPlace {
    return this.session.place as TabPlace;
  }
  tree(place = this.place): readonly Stage[] {
    return this.server.stages.get(this.server.file(place.file.info.id), place.path);
  }

  lose(): void {
    this.#from = this.backend.sent.length;
    this.views = [];
    this.trees = [];
    this.backend.lose();
  }

  /** Waits until everything that is not held back here has come. */
  async quiet(): Promise<void> {
    const isBusy = () =>
      this.session.client.state !== 'open' ||
      this.backend.sent.slice(this.#from).some(({ id }) => !this.#answered.has(id));
    for (let still = 0, turns = 0; still < 2; turns++) {
      if (turns > 50_000) throw new Error('something is never answered');
      if (this.backend.sent.length > this.#budget) throw new Error('the page asks without end');
      await turn();
      still = isBusy() ? 0 : still + 1;
    }
  }

  async give(from: ServerMessage[], at = 0): Promise<void> {
    const [message] = from.splice(at, 1);
    if (message) this.backend.push(message);
    await this.quiet();
  }

  async giveAll(): Promise<void> {
    await this.quiet();
    while (this.views.length + this.trees.length > 0) {
      const isView = this.views.length > 0 && (this.trees.length === 0 || this.random(2) === 0);
      if (isView) await this.give(this.views, this.random(this.views.length));
      else await this.give(this.trees);
    }
  }

  typeAndNext(text: string): void {
    this.session.draftFilter(text);
    this.run(this.session.stages.next());
  }

  async countAll(): Promise<void> {
    for (let steps = 0; steps < 6; steps++) {
      this.counting.next();
      await this.quiet();
    }
  }

  async change(change: StageChange): Promise<void> {
    const { id } = this.place.file.info;
    await this.other.ask('stages.change', { file: id, container: [], change }).catch(() => {});
  }

  lookAt({ draft }: TabPlace): void {
    if (draft.includes('\n')) this.#ends = true;
  }

  /** Nobody finds a character in the bar that no user has typed. */
  checkText(place: Place): void {
    expect(this.#ends, 'a line end in the bar').toBe(false);
    const { draft } = place;
    const isKnown =
      this.#texts.has(draft) || /^n < \d+$/.test(draft) || place.stages.some(({ text }) => text === draft);
    expect(isKnown, `the bar has ${JSON.stringify(short(draft))}`).toBe(true);
  }

  /** What must hold at every moment. */
  checkStage(): void {
    // "Next stage" can have made a stage of what was entered. Then it is the filter of that.
    const { place: at, text: entered } = this.#entered ?? {};
    if (at?.stages.some(({ id, text }) => id === at.stage && text === entered)) this.#entered = null;
    for (const { place } of this.session.files) {
      const isThere = place.stage === null || place.stages.some(({ id }) => id === place.stage);
      expect(isThere, 'the stage is in the tree of the page').toBe(true);
      expect(place.editing === null || place.editing === place.stage, 'what is edited is shown').toBe(true);
      this.checkText(place);
    }
  }

  /** The views of the page on the server. */
  openViews() {
    const all = [...this.server.tabs].flatMap((tab) => [...tab.views.values()]);
    return new Map(all.map((view) => [view.id, view]));
  }

  /** The view on the screen has the chain of the place, and the filter of its bar. */
  isRight(): boolean {
    const { windows, filter, stages, stage } = this.place;
    const spec = { mode: 'filter' as const, text: filter?.text ?? '', within: chainOf(stages, stage) };
    return windows !== null && this.#chains.get(windows.view.id) === chainKey(spec);
  }

  /** The page looks a few milliseconds later whether old records are to be replaced. */
  async settled(): Promise<void> {
    const isOld = () => this.place.windows !== null && !this.isRight() && !this.place.isBroken;
    for (let rounds = 0; isOld() || this.place.opening; rounds++) {
      if (rounds > 400) throw new Error('old records stay without a word');
      await turn();
      await this.giveAll();
    }
  }

  /** The bar holds what the user has typed last, also when that is nothing. */
  checkBar(): void {
    if (this.#bar) expect(this.#bar.place.draft, 'the bar').toBe(this.#bar.text);
    if (!this.#entered || this.#notices > 0) return;
    const { place, text } = this.#entered;
    expect([place.draft.trim(), place.filter?.text], 'what was entered').toContain(text);
    // The bar shows what is applied, or what the user has typed since.
    if (place.filter?.text === text) expect(place.draft.trim(), 'the bar of what was applied').toBe(text);
  }

  /** What must hold when nothing is on its way. */
  async check(): Promise<void> {
    await this.settled();
    await this.checkRest();
    this.checkStage();
    this.checkBar();
    const { place } = this;
    expect(place.opening, 'no view is being opened').toBeNull();
    expect(this.#running, 'every action has ended').toBe(0);
    expect(place.stages, 'the tree').toEqual(this.tree());
    const all = this.openViews();
    const known = this.session.files.flatMap(({ places }) => places.map(({ windows }) => windows?.view.id));
    const open = known.filter((id) => id !== undefined && all.has(id));
    expect([...all.keys()].toSorted(), 'no view is left open').toEqual(open.toSorted());

    const { windows, filter } = place;
    if (!windows) {
      expect(place.failed, 'why there are no records').not.toBeNull();
      return;
    }
    const within = chainOf(place.stages, place.stage);
    const text = filter?.text ?? '';
    const isRight = this.isRight();
    // After a failure the filter can be the old one again: then "Try again" stands over the right records.
    const isFault = place.isBroken && !(isRight && this.#hasFailed);
    expect(isRight || place.isBroken, 'old records say what they are').toBe(true);
    expect(isRight && isFault, 'right records are no fault').toBe(false);
    if (place.isBroken) {
      expect(this.#hasFailed, 'a view has failed').toBe(true);
      expect(place.count, 'an old count').toMatchObject({ matched: 0, cancelled: true });
      return;
    }
    this.#hasFailed = false;
    // Another tab has read the file again, and the page hears of it with the next event.
    if (!all.has(windows.view.id)) return;
    const wanted = found(conditionOf(text, within));
    expect(found(all.get(windows.view.id)?.filter ?? null), 'the records').toBe(wanted);
    if (filter) {
      expect(place.count?.matched, 'the count').toBeLessThanOrEqual(sizeOf(wanted));
      if (place.count?.done) expect(place.count.matched, 'the whole count').toBe(sizeOf(wanted));
    } else {
      expect(place.count, 'the count').toBeNull();
    }
    for (const { id } of place.stages) {
      const count = this.session.stages.countOf(place, id);
      if (count === null) continue;
      expect(count, `the count of ${id}`).toBe(sizeOf(found(conditionOf('', chainOf(place.stages, id)))));
    }
  }

  newText(): string {
    this.#typed += 1;
    return `n < ${this.#typed}`;
  }

  /** The user types, and nothing is applied. */
  write(text: string): void {
    // An input leaves line ends out, and says nothing when its text is the same.
    if (text === this.place.draft.replaceAll('\n', '')) return;
    this.steps.push(`(${text})`);
    this.session.draftFilter(text);
    this.#bar = { place: this.place, text };
    this.#entered = null;
  }

  /**
   * Once all is in, the page asks for nothing by itself, but for the right records in place of
   * old ones: also in a list that is not on the screen, and once more after a failure.
   */
  async checkRest(): Promise<void> {
    const count = () => this.backend.count('view.open') + this.backend.count('stages.get');
    for (let round = 0; ; round++) {
      const before = count();
      await new Promise((resolve) => setTimeout(resolve, 45)); // the page looks 20 ms apart
      if (count() === before) return;
      expect(round, 'requests that nobody has asked for').toBeLessThan(2);
      await this.giveAll();
      await this.settled();
    }
  }

  /**
   * A change of the tree on the way asks for a second view, and that one comes first. The user
   * goes on in the stage, while the action still waits for the older view.
   */
  async goOnAfterNewer(): Promise<void> {
    await this.giveAll();
    await this.settled();
    const { session, place } = this;
    const other = this.one(place.stages.filter(({ id }) => id !== place.stage));
    if (!other || place.isBroken) return;
    const isEdit = this.random(3) > 0;
    this.steps.push(`${isEdit ? 'edit' : 'show'} ${other.id}, the newer view first`);
    this.run(isEdit ? session.stages.edit(other.id) : session.stages.show(other.id));
    await this.quiet();
    const top = other.parent ?? other.id;
    await this.change({ kind: 'edit', stage: top, text: this.newText() });
    await this.quiet();
    await this.give(this.trees);
    if (this.views.length < 2) return;
    await this.give(this.views, this.views.length - 1);
    if (this.random(2) === 0) {
      this.write(this.newText());
      if (this.random(3) === 0) this.write('');
    } else if (place.stage === other.id && place.editing === null) {
      const text = this.newText();
      this.steps.push(`enter ${text}`);
      this.#bar = null;
      this.run(session.enterFilter(text));
      this.#entered = { place, text };
      this.#notices = 0;
    }
    await this.giveAll();
    await this.settled();
    this.checkBar();
  }

  /** "Next stage" empties the bar, and there is nothing to make a second stage of. */
  async makeOne(): Promise<void> {
    await this.giveAll();
    await this.settled();
    const { session, place } = this;
    const text = this.random(3) === 0 && place.filter?.text ? place.filter.text : this.newText();
    this.steps.push(`apply ${short(text)}, next twice`);
    this.run(session.setFilter(text));
    await this.giveAll();
    if (place.editing !== null || place.filter?.text !== text || place.draft !== text || place.isBroken)
      return;
    const isMade = session.stages.next();
    this.run(isMade);
    await this.giveAll();
    // The chain is too long, or the stage below cannot be opened.
    if (!(await isMade) || place.isBroken || this.#hasFailed) return;
    expect([place.draft, place.filter?.text], 'the bar after the next stage').toEqual(['', '']);
    const stages = this.tree().length;
    expect(await session.stages.next(), 'nothing is left to make one of').toBe(false);
    await this.giveAll();
    expect(this.tree(), 'one stage').toHaveLength(stages);
  }

  /** A filter in the bar, and then another tab makes the chain above it too much. */
  async makeTooMuch(): Promise<void> {
    await this.giveAll();
    await this.settled();
    const { session } = this;
    const [sixty, fortyFive, long] = LARGE as [string, string, string];
    const [below, above] = this.random(10) === 0 ? [this.newText(), long] : [fortyFive, sixty];
    const [id] = this.tree().map((stage) => stage.id);
    if (id === undefined) return;
    this.run(session.stages.show(this.one(this.tree()).id));
    await this.giveAll();
    this.run(session.setFilter(below));
    await this.giveAll();
    this.steps.push(`${short(below)} in the bar, elsewhere: edit ${id} ${short(above)}`);
    await this.change({ kind: 'edit', stage: id, text: above });
    if (above === long) await this.change({ kind: 'add', parent: id, text: `${long} or true` });
    await this.giveAll();
  }

  /** Types while an action waits for its answers. The text must stand in the bar at the end. */
  async typeDuring(name: string, run: () => Promise<unknown>): Promise<void> {
    await this.giveAll();
    await this.settled();
    if (this.random(2) === 0) this.write(this.newText());
    const { draft: old } = this.place;
    this.steps.push(name);
    this.#bar = null; // the action is free to empty the bar of before
    this.run(run().catch(() => {}));
    await turn(); // nobody types in the same turn as the click
    if (this.random(2) === 0) {
      await this.quiet();
      await this.give(this.random(2) === 0 ? this.views : this.trees);
    }
    if (this.random(3) === 0) this.write(this.newText());
    this.write(this.random(4) === 0 ? '' : this.newText());
    if (this.random(3) === 0) this.write(old); // another text, and the old one back
    // Another tab, while the view is on its way.
    const id = this.one(this.tree())?.id;
    if (id !== undefined && this.random(2) === 0) {
      const text = this.one(TEXTS);
      const isEdit = this.random(3) > 0;
      this.steps.push(isEdit ? `elsewhere: edit ${id} ${text}` : `elsewhere: remove ${id}`);
      await this.change(isEdit ? { kind: 'edit', stage: id, text } : { kind: 'delete', stage: id });
      await this.quiet();
    }
    await this.giveAll();
    await this.settled();
    this.checkBar();
  }

  /** One step. Its name goes into the message when a check fails. */
  async step(): Promise<void> {
    const { session, place } = this;
    const { stages } = session;
    const text =
      this.random(12) === 0 ? (LARGE[this.random(8) === 0 ? 2 : this.random(2)] as string) : this.one(TEXTS);
    const label = short(text);
    const id = this.one(this.tree())?.id ?? 1;
    const known = this.one(place.stages)?.id ?? null;
    const steps: [string, () => unknown][] = [
      [`show ${known}`, () => this.run(stages.show(known))],
      ['show top', () => this.run(stages.show(null))],
      [`rest ${known}`, () => known !== null && this.run(stages.showRest(known))],
      ['next', () => this.run(stages.next())],
      [`type ${label}, next`, () => this.typeAndNext(text)],
      [`filter ${label}`, () => this.run(session.setFilter(text))],
      [`enter ${label}`, () => this.run(session.enterFilter(text))],
      ['clear', () => this.run(session.setFilter(''))],
      [`edit ${known}`, () => known !== null && this.run(stages.edit(known))],
      [`remove ${known}`, () => known !== null && this.run(stages.remove(known))],
      ['remove what is shown', () => place.stage !== null && this.run(stages.remove(place.stage))],
      [`rename ${known}`, () => known !== null && this.run(stages.rename(known, 'x').catch(() => {}))],
      ['Esc', () => session.callBackFilter()],
      ['Esc', () => session.callBackFilter()],
      ...(['write', 'write', 'write nothing'] as const).map((name): [string, () => unknown] => [
        name,
        () => this.write(name === 'write' ? this.newText() : ''),
      ]),
      ['try again', () => session.tryAgain()],
      ['count', () => this.counting.next()],
      ['count', () => this.counting.next()],
      ['count all', () => this.countAll()],
      ['make one', () => this.makeOne()],
      ['make one', () => this.makeOne()],
      ['too much', () => this.makeTooMuch()],
      ['go on', () => this.goOnAfterNewer()],
      ['go on', () => this.goOnAfterNewer()],
      ['the next view fails', () => (this.failing = 1 + this.random(2))],
      ['during next', () => this.typeDuring('next', () => stages.next())],
      [`during edit ${known}`, () => known !== null && this.typeDuring('edit', () => stages.edit(known))],
      [`during rest ${known}`, () => known !== null && this.typeDuring('rest', () => stages.showRest(known))],
      [
        `during remove ${known}`,
        () => known !== null && this.typeDuring('remove', () => stages.remove(known)),
      ],
      [`during show ${known}`, () => this.typeDuring('show', () => stages.show(known))],
      [
        `elsewhere: remove ${place.stage ?? id}`,
        () => this.change({ kind: 'delete', stage: place.stage ?? id }),
      ],
      [`elsewhere: remove ${id}`, () => this.change({ kind: 'delete', stage: id })],
      [`elsewhere: edit ${id} ${label}`, () => this.change({ kind: 'edit', stage: id, text })],
      [`elsewhere: add ${label}`, () => this.change({ kind: 'add', parent: id, text })],
      [`elsewhere: rename ${id}`, () => this.change({ kind: 'rename', stage: id, name: label })],
      ...(this.random(4) === 0
        ? ([
            ['reload', () => this.run(session.reload(place.file))],
            ['elsewhere: reload', () => this.other.ask('file.reload', { file: place.file.info.id })],
            ['lose', () => this.lose()],
            ['other file', () => session.activate(this.one(session.files))],
          ] as [string, () => unknown][])
        : []),
    ];
    const [name, run] = this.one(steps);
    this.steps.push(name);
    this.#budget = this.backend.sent.length + 100;
    if (!KEEPS_BAR.test(name)) {
      this.#bar = null;
      this.#entered = null;
    }
    const isEntered = /^(filter|enter) /.test(name) && place.editing === null;
    await run();
    if (isEntered) {
      this.#entered = { place, text };
      this.#notices = 0;
    }
    await this.quiet();
    this.checkStage();
    for (let answers = this.random(4); answers > 0; answers--) {
      const isView = this.random(2) === 0;
      this.steps.push(isView ? '< a view' : '< a tree');
      if (isView) await this.give(this.views, this.random(Math.max(1, this.views.length)));
      else await this.give(this.trees);
      this.checkStage();
    }
    if (this.views.length + this.trees.length === 0) await this.check();
  }

  async all(): Promise<void> {
    try {
      const started = this.session.start();
      await this.quiet();
      await this.giveAll();
      await started;
      await this.change({ kind: 'add', text: 'odd == true' });
      await this.change({ kind: 'add', parent: 1, text: 'n > 5' });
      await this.giveAll();
      await this.check();
      for (let step = 14 + this.random(12); step > 0; step--) await this.step();
      this.steps.push('< all');
      await this.giveAll();
      await this.check();
      await this.countAll();
      await this.check();
    } finally {
      this.session.client.close();
      this.other.transport.close();
    }
  }
}

const rejected: unknown[] = [];
const noteRejected = (reason: unknown) => rejected.push(reason);
afterEach(() => {
  process.off('unhandledRejection', noteRejected);
  vi.restoreAllMocks();
});

it('random steps leave the page at what the tree says', async () => {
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
}, 600_000);
