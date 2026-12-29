// @vitest-environment happy-dom
// Random clicks and keys on the chain, the tree, their menus and dialogs, typing in the bar,
// a second tab, answers in every order that the program can give them, lost connections,
// another file and another width. Whenever nothing is on its way, the chain and the tree
// show what the session knows.
//
// A page serves some runs one after the other: making one costs more than a run. Between
// them it has no stage, an empty bar, nothing open and the wide window.
//
// `BIGJSON_PAGE_RUNS=5000` makes more runs; `BIGJSON_PAGE_SEED=17` only those of the page of
// that run, up to it, and tells their steps.
import { afterEach, expect, it, vi } from 'vitest';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { $ } from '../src/dom.ts';
import type { TabPlace } from '../src/files.ts';
import { formatCount } from '../src/format.ts';
import { resetLayers } from '../src/layers.ts';
import { buildLayout } from '../src/layout.ts';
import { mountPanels } from '../src/panels.ts';
import type { RequestMessage, Stage, StageChange, StageId } from '../src/protocol/index.ts';
import { Session } from '../src/session.ts';
import { belowOf, chainOf, labelOf, rowsOf, wayTo } from '../src/stages.ts';
import * as stageTexts from '../src/texts/stages.ts';
import type { ServerMessage } from '../src/transport.ts';
import { TestBackend, testClient } from './backend.ts';
import { connect } from './connect.ts';
import { setWidth } from './panels-page.ts';
import { fileOf, giveSizes } from './view.ts';

const { env } = process;
const RUNS = Number(env.BIGJSON_PAGE_RUNS ?? 300);
const ONLY = env.BIGJSON_PAGE_SEED === undefined ? null : Number(env.BIGJSON_PAGE_SEED);
/** So many runs on one page, each of so many steps. */
const TOGETHER = 20;
const STEPS = 10;

const file = (name: string): SampleFile => ({
  ...fileOf(Array.from({ length: 8 }, (_, n) => JSON.stringify({ n, odd: n % 2 === 1 }))),
  name,
});
const FILES = [file('one.jsonl'), file('two.jsonl')];
/** The last one is a typing error. A tree that a run starts with is a chain of the first ones. */
const TEXTS = ['odd == true', 'n > 1', 'n > 2', 'n < 7', 'n >= 0', 'not odd', 'n >'];
const KEYS = [
  ...['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'Enter', ' '],
  ...['F2', 'e', 'Delete', 'Delete', 'ContextMenu', 'F10', 'Escape', 't', 'n'],
];

afterEach(() => {
  setWidth(1024);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const tick = () => vi.advanceTimersByTimeAsync(1);

/** A page, the second tab, and what is on its way to the page. */
class Run {
  readonly steps: string[] = [];
  readonly server = new DemoServer({ samples: FILES, sessions: [] });
  readonly backend = new TestBackend(this.server);
  readonly session = new Session(testClient(this.backend));
  readonly other = connect(this.server);
  /** Those of `view.open` can come in any order; answers and events about trees keep theirs. */
  views: ServerMessage[] = [];
  trees: ServerMessage[] = [];
  isHeld = false;
  /** The row that the menu or dialog that is open was asked for on, and its chain then. */
  about: { stage: StageId | null; chain: string } | null = null;
  /** That of the row that is being acted on, and what was open before. */
  #row: Run['about'] = null;
  #open: Element | null = null;
  /** The user has said `Delete` to the question, and no request has followed yet. */
  isAnswered = false;
  wasInside = false;
  readonly faults: string[] = [];
  readonly #ops = new Map<number, string>();
  readonly #answered = new Set<number>();
  /** Requests of a connection that is lost get no answer. */
  #from = 0;
  #seed = 0;

  constructor() {
    this.#watchTargets();
    this.backend.reply = (message: RequestMessage) => {
      this.#ops.set(message.id, message.op);
      if (message.op === 'stages.change' && message.change.kind === 'delete') {
        const below = belowOf(this.place.stages, message.change.stage).length;
        if (below > 0 && !this.isAnswered)
          this.faults.push(`deleted with ${below} below, and nobody was asked`);
        this.isAnswered = false;
      }
      return undefined;
    };
    this.backend.keepsBack = (message) => {
      const re = 're' in message ? message.re : undefined;
      if (re !== undefined) this.#answered.add(re);
      if (!this.isHeld) return false;
      const op = this.#ops.get(re ?? -1);
      if (op === 'view.open') this.views.push(message);
      else if (op?.startsWith('stages.') || ('ev' in message && message.ev === 'stages.updated'))
        this.trees.push(message);
      else return false;
      return true;
    };
  }

  async start(): Promise<void> {
    buildLayout(document.body);
    this.session.attach(mountDataView($('viewport'), this.session));
    mountPanels(this.session);
    const started = this.session.start();
    for (let turn = 0; turn < 20; turn++) await tick();
    await started;
  }

  /**
   * An action is about the stage of the row on which it was asked for, and no other one. It
   * is looked at where the tree hands it on: not each of them sends a request.
   */
  #watchTargets(): void {
    const { stages } = this.session;
    const hand = <A extends unknown[]>(name: string, action: (...args: A) => Promise<unknown>) => {
      return (...args: A): Promise<never> => {
        // `show` is also that of the chain, which has no row.
        const wanted = name === 'show' ? this.#row?.stage : (this.#row ?? this.about)?.stage;
        if (wanted !== undefined && args[0] !== wanted)
          this.faults.push(`${name} of stage ${args[0]}, asked on the row of stage ${wanted}`);
        return action.apply(stages, args) as Promise<never>;
      };
    };
    stages.show = hand('show', stages.show);
    stages.showRest = hand('showRest', stages.showRest);
    stages.edit = hand('edit', stages.edit);
    stages.rename = hand('rename', stages.rename);
    stages.remove = hand('remove', stages.remove);
    stages.copyAsFilter = hand('copyAsFilter', stages.copyAsFilter);
  }

  seed(seed: number): void {
    // The first numbers of seeds that lie side by side would be alike.
    this.#seed = (seed * 7_919 + 104_729) % 2_147_483_647;
  }

  /** Back to no stage, an empty bar, nothing open and the wide window. */
  async reset(): Promise<void> {
    await this.quiet();
    resetLayers();
    setWidth(1024);
    for (const { info } of this.session.files) {
      for (const { id, parent } of this.server.stages.get(this.server.file(info.id), [])) {
        if (parent === undefined) await this.ask(info.id, { kind: 'delete', stage: id });
      }
    }
    await this.quiet();
    this.session.stages.stopEditing();
    void this.session.setFilter('');
    await this.quiet();
    Object.assign(this, { about: null, isAnswered: false, wasInside: false });
    this.faults.length = 0;
    this.steps.length = 0;
  }

  /** The second tab changes a tree. */
  async ask(file: number, change: StageChange, container: TabPlace['path'] = []): Promise<void> {
    void this.other.ask('stages.change', { file, container, change }).catch(() => {});
    await tick();
  }

  /** Most runs start with a tree, so that there is something deep to walk in. */
  async prepare(): Promise<void> {
    if (this.random(4) === 0) return;
    const file = this.place.file.info.id;
    let parent: StageId | undefined;
    for (const text of TEXTS.slice(0, 1 + this.random(5))) {
      const change: StageChange = { kind: 'add', text, ...(parent !== undefined && { parent }) };
      const added = this.other.ask('stages.change', { file, container: [], change });
      if (this.random(4) === 0) await this.ask(file, { ...change, rest: true });
      await tick();
      parent = (await added).stage;
    }
    await this.quiet();
    if (parent !== undefined && this.random(3) > 0) void this.session.stages.show(parent);
    await this.quiet();
    this.steps.push('(a tree is there)');
  }

  random(below: number): number {
    this.#seed = (this.#seed * 48_271) % 2_147_483_647;
    return this.#seed % below;
  }

  one<T>(all: readonly T[]): T {
    return all[this.random(all.length)] as T;
  }

  get place(): TabPlace {
    return this.session.place as TabPlace;
  }

  async deliver(from: ServerMessage[], at: number): Promise<void> {
    const [message] = from.splice(at, 1);
    if (message) this.backend.push(message);
    await tick();
  }

  lose(): void {
    this.#from = this.backend.sent.length;
    this.views = [];
    this.trees = [];
    this.backend.lose();
  }

  /** Lets everything come that was held, and waits for the answer to every request. */
  async quiet(): Promise<void> {
    this.isHeld = false;
    for (const message of [...this.trees.splice(0), ...this.views.splice(0)]) this.backend.push(message);
    const isBusy = () =>
      this.session.client.state !== 'open' ||
      this.backend.sent.slice(this.#from).some(({ id }) => !this.#answered.has(id));
    for (let still = 0, turns = 0; still < 3; turns++) {
      if (turns > 500)
        throw new Error(`Something is never answered after:\n${this.steps.slice(-12).join('\n')}`);
      // A lost connection comes back after a pause.
      await vi.advanceTimersByTimeAsync(this.session.client.state === 'open' ? 1 : 500);
      still = isBusy() ? 0 : still + 1;
    }
  }

  // --------------------------------------------------------- what a user does

  static readonly all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];

  /** What floats is the body's own child: looking through the whole page each time is slow. */
  static floating(test: (element: Element) => boolean): HTMLElement | null {
    for (const element of document.body.children) if (test(element)) return element as HTMLElement;
    return null;
  }

  dialog(): HTMLElement | null {
    return Run.floating((element) => element.tagName === 'DIALOG');
  }

  menu(label: string): HTMLElement | null {
    return Run.floating((element) => element.getAttribute('aria-label') === label);
  }

  parts(): HTMLElement[] {
    const list = $('stage-chain').firstElementChild as Element;
    return [...list.children].filter((one) => one.tagName === 'BUTTON') as HTMLElement[];
  }

  rows(): HTMLElement[] {
    return [...$('stage-tree').children] as HTMLElement[];
  }

  /** A press with the pointer: it closes what lies elsewhere, and focuses what it hits. */
  press(element: HTMLElement): void {
    if (element.hasAttribute('disabled') || !element.isConnected) return;
    element.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    element.closest<HTMLElement>('button, li, input')?.focus();
    this.answer(element);
    element.click();
  }

  answer(element: Element): void {
    if (element.matches('dialog footer button') && element.textContent === 'Delete') this.isAnswered = true;
  }

  /** A key, with what a browser does by itself when nobody takes it. */
  key(name: string, init: KeyboardEventInit = {}): void {
    const dialog = this.dialog();
    // Outside of a modal dialog nothing can have the focus.
    if (dialog && !dialog.contains(document.activeElement)) dialog.querySelector('button')?.focus();
    const target = (document.activeElement ?? document.body) as HTMLElement;
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    if (event.defaultPrevented || name !== 'Enter' || !target.isConnected) return;
    const pressed =
      target.tagName === 'BUTTON'
        ? target
        : target.matches('dialog input')
          ? dialog?.querySelector<HTMLElement>('footer button[type="submit"]')
          : null;
    if (!pressed || pressed.hasAttribute('disabled')) return;
    this.answer(pressed);
    pressed.click();
  }

  /** Notes the row that is about to be acted on. */
  noteRow(element: Element | null | undefined): void {
    if (element === null) this.#row = null;
    const row = element?.closest<HTMLElement>('#stage-tree li');
    if (!row) return;
    const stage = row.dataset.stage === 'null' ? null : (Number(row.dataset.stage) as StageId);
    this.#row = { stage, chain: JSON.stringify(chainOf(this.place.stages, stage)) };
  }

  /** A menu or a dialog that has come from a row is about it. From a menu: about its row. */
  noteOpened(): void {
    const open = this.dialog() ?? this.menu('More');
    if (open && open !== this.#open && this.#row) this.about = this.#row;
    this.#open = open;
    this.#row = null;
  }

  async step(): Promise<void> {
    const tell = (what: string) => this.steps.push(what);
    const what = this.random(20);
    const dialog = this.dialog();
    if (dialog && what < 9) {
      const button = this.one([...dialog.querySelectorAll<HTMLElement>('button')]);
      const field = dialog.querySelector('input');
      if (field && this.random(2)) {
        field.value = this.one(['x', 'y', '', 'z'.repeat(70)]);
        tell(`name ${field.value.length}`);
      }
      tell(`dialog ${button.textContent}`);
      this.press(button);
      if (this.random(4) === 0) this.press(button);
    } else if (this.menu('More') && what < 9) {
      // A menu is open for a short while only, so it is used more often than not.
      const item = this.one([...(this.menu('More') as HTMLElement).querySelectorAll<HTMLElement>('.item')]);
      tell(`menu ${item.textContent}`);
      this.press(item);
    } else if (what < 3) {
      if (dialog) return;
      const input = $('query') as HTMLInputElement;
      input.focus();
      input.value = this.one(TEXTS);
      input.dispatchEvent(new InputEvent('input', { bubbles: true }));
      const then = this.random(6);
      tell(`type ${input.value}, then ${then}`);
      if (then < 3) this.key('Enter', { ctrlKey: true });
      if (then === 0) this.key('Enter', { ctrlKey: true, repeat: true });
      if (then === 3) this.key('Enter');
      if (then === 4) this.press($('next-stage'));
    } else if (what < 4) {
      tell('Escape in the bar');
      if (dialog) return;
      $('query').focus();
      this.key('Escape');
    } else if (what < 6) {
      const parts = [...this.parts(), $('next-stage')];
      if (dialog || parts.length === 0) return;
      // The button `…` is there less often than the others, so it is preferred.
      const more = parts.find((one) => one.classList.contains('chain-more'));
      this.noteRow(null);
      const part = more && this.random(2) ? more : this.one(parts);
      tell(`click ${part.textContent}`);
      this.press(part);
      if (this.random(4) === 0) {
        tell('held Enter');
        this.key('Enter', { repeat: true });
      }
    } else if (what < 9) {
      const rows = this.rows();
      // A closed sidebar is not on the screen.
      if (dialog || rows.length === 0 || $('main').classList.contains('no-side')) return;
      const row = this.one(rows);
      const part = this.one([
        row,
        row,
        row.querySelector('.more'),
        row.querySelector('.twist'),
      ]) as HTMLElement;
      tell(`click ${part.className} of ${row.textContent}`);
      // Several choices in a row, so that chance alone would seldom make them: it is asked
      // for here in one step, on any row but that of all records.
      if (row.dataset.stage !== 'null' && this.random(4) === 0) {
        tell(`and the rest of it`);
        this.noteRow(row);
        this.press(row.querySelector('.more') as HTMLElement);
        this.noteOpened();
        const items = [...(this.menu('More')?.querySelectorAll<HTMLElement>('.item') ?? [])];
        const rest = items.find((one) => one.textContent === stageTexts.showRest);
        if (rest) this.press(rest);
      } else if (this.random(3) === 0) row.focus();
      else {
        this.noteRow(row);
        this.press(part);
      }
    } else if (what < 13) {
      const rows = this.rows();
      const isFree = !dialog && !Run.floating((one) => one.classList.contains('popover'));
      if (isFree && rows.length > 0 && !$('main').classList.contains('no-side') && this.random(2)) {
        this.one(rows).focus();
      }
      const name = this.one(KEYS);
      const isHeld = this.random(4) === 0;
      tell(`key ${name}${isHeld ? ' and held' : ''}`);
      this.noteRow(document.activeElement);
      this.key(name, name === 'F10' ? { shiftKey: true } : {});
      if (isHeld) {
        // As with a real held key, answers come in between. But only the arrows move on.
        const sent = () => this.backend.count('stages.change');
        await tick();
        const before = sent();
        for (let n = 0; n < 3; n++) {
          this.key(name, { repeat: true, shiftKey: name === 'F10' });
          await tick();
        }
        if (sent() !== before) this.faults.push(`a held ${name} changed a tree`);
      } else if (this.random(6) === 0) {
        tell(`${name} again`);
        this.noteRow(document.activeElement);
        this.key(name);
      }
    } else if (what < 14) {
      const items = Run.all('.popover [role="menuitem"]');
      if (items.length === 0) return;
      const item = this.one(items);
      tell(`menu ${item.textContent}`);
      this.press(item);
    } else if (what < 16) {
      await this.otherTab(tell);
    } else if (what < 17) {
      this.isHeld = this.random(3) > 0;
      tell(this.isHeld ? 'hold answers' : 'answer at once');
    } else if (what < 18) {
      const from = this.random(2) ? this.views : this.trees;
      const at = from === this.views ? this.random(Math.max(1, from.length)) : 0;
      tell(`deliver ${from === this.views ? `view ${at}` : 'tree'}`);
      await this.deliver(from, at);
    } else if (what < 19) {
      const which = this.random(4);
      if (which === 0) {
        tell('the connection is lost');
        this.lose();
      } else if (which === 1) {
        tell('the file has grown');
        this.backend.push({ ev: 'file.changed', file: this.place.file.info.id, what: 'grown' });
      } else if (which === 2 && !dialog) {
        const next = this.one(this.session.files);
        tell(`to ${next.info.name}`);
        this.session.activate(next);
      }
    } else {
      const width = this.one([600, 1024]);
      tell(`width ${width}`);
      setWidth(width);
    }
  }

  async otherTab(tell: (what: string) => void): Promise<void> {
    const open = this.session.files;
    if (this.random(25) === 0 && open.length > 0) {
      const gone = this.one(open).info;
      tell(`the other tab closes ${gone.name}`);
      void this.other.ask('file.close', { file: gone.id }).catch(() => {});
      return;
    }
    const { file: shown, path } = this.place;
    // This tab may have closed it, and the page may not have heard of it yet.
    if (!this.server.files.some(({ id }) => id === shown.info.id)) return;
    const tree = this.server.stages.get(this.server.file(shown.info.id), path);
    const id = tree.length > 0 ? this.one(tree).id : null;
    const parent = id !== null && this.random(3) > 0 ? { parent: id } : {};
    const add: StageChange = { kind: 'add', ...parent, text: this.one(TEXTS.slice(0, -1)) };
    const change: StageChange =
      id === null
        ? add
        : this.one<StageChange>([
            add,
            add,
            { kind: 'delete', stage: id },
            { kind: 'edit', stage: id, text: this.one(TEXTS.slice(0, -1)) },
            { kind: 'rename', stage: id, ...(this.random(3) > 0 && { name: this.one(['a', 'b']) }) },
          ]);
    tell(`the other tab: ${JSON.stringify(change)}`);
    await this.ask(shown.info.id, change, path);
  }

  // ------------------------------------------------------------- what must be

  check(): void {
    const wrong = (what: string) => this.faults.push(what);
    const place = this.session.place as TabPlace | null;
    const stages: readonly Stage[] = place?.stages ?? [];
    const textOf = (stage: StageId | null) => {
      const count = place ? this.session.stages.countOf(place, stage) : null;
      return count === null ? '…' : formatCount(count);
    };

    const parts = place
      ? [null, ...wayTo(stages, place.stage)].map((one) => ({
          label: one ? labelOf(stages, one) : 'All records',
          count: textOf(one?.id ?? null),
        }))
      : [];
    const buttons = this.parts();
    const isShort = buttons.some((one) => one.classList.contains('chain-more'));
    const chain = stages.length === 0 ? [] : isShort ? [parts[0], ...parts.slice(1).slice(-2)] : parts;
    const drawn = $('stage-chain').hidden
      ? []
      : buttons
          .filter((one) => !one.classList.contains('chain-more'))
          .map((part) => ({
            label: part.querySelector('.label')?.textContent,
            count: part.querySelector('.count')?.textContent,
          }));
    expectSame(drawn, chain, 'the chain', wrong);
    const current = buttons.filter((one) => one.hasAttribute('aria-current'));
    if (chain.length > 0 && (current.length !== 1 || current[0] !== buttons.at(-1)))
      wrong('the current part of the chain');

    const middle = this.menu('Stages between');
    if (middle) {
      const items = [...middle.querySelectorAll('.item')].map((item) => ({
        label: item.querySelector('.text')?.textContent,
        count: item.querySelector('.hint')?.textContent,
      }));
      expectSame(items, isShort ? parts.slice(1, -2) : [], 'the menu of the middle parts', wrong);
    }

    if ($('stages-panel').hidden !== (stages.length === 0)) wrong('whether the tree is there');
    const rows = this.rows();
    if (stages.length > 0 && place) {
      const isShut = (stage: StageId | null) =>
        rows.find((row) => row.dataset.stage === String(stage))?.getAttribute('aria-expanded') === 'false';
      const known = [
        { stage: null, level: 1, label: 'All records', above: [] as (StageId | null)[] },
        ...rowsOf(stages).map(({ stage, level }) => ({
          stage: stage.id as StageId | null,
          level: level + 1,
          label: labelOf(stages, stage, true),
          above: [
            null,
            ...wayTo(stages, stage.id)
              .slice(0, -1)
              .map(({ id }) => id),
          ],
        })),
      ];
      const open = known.filter(({ above }) => !above.some(isShut));
      expectSame(
        rows.map((row) => [
          row.dataset.stage,
          row.getAttribute('aria-level'),
          row.querySelector('.label')?.textContent,
          row.querySelector('.count')?.textContent,
          row.getAttribute('aria-current'),
        ]),
        open.map(({ stage, level, label }) => [
          String(stage),
          String(level),
          label,
          textOf(stage),
          stage === place.stage ? 'true' : null,
        ]),
        'the rows of the tree',
        wrong,
      );
      if (rows.filter((row) => row.tabIndex === 0).length !== 1) wrong('one row in the tab order');
    } else if (rows.length > 0) wrong('rows without stages');

    const focused = document.activeElement;
    const isSeen =
      focused !== null &&
      focused !== document.body &&
      focused.isConnected &&
      !focused.closest('[hidden]') &&
      !(focused.closest('.sidebar') && $('main').classList.contains('no-side'));
    if (this.wasInside && !this.dialog() && !isSeen)
      wrong(`the focus is on ${focused?.outerHTML.slice(0, 90)}`);
    this.wasInside = false;

    const isAboutRow = this.dialog() !== null || this.menu('More') !== null;
    if (!isAboutRow) return;
    const about = this.about;
    const isThere =
      about !== null &&
      (about.stage === null ? stages.length > 0 : stages.some(({ id }) => id === about.stage)) &&
      JSON.stringify(chainOf(stages, about.stage)) === about.chain;
    if (!isThere) wrong('a menu or a dialog is open for a stage that is not there as it was');
  }

  isInside(): boolean {
    return (
      document.activeElement?.closest('#stage-chain, #stage-tree, #next-stage, .popover, dialog') !== null
    );
  }

  stop(): void {
    this.session.client.close();
    this.other.transport.close();
    resetLayers();
  }
}

function expectSame(got: unknown, wanted: unknown, what: string, wrong: (what: string) => void): void {
  const [a, b] = [JSON.stringify(got), JSON.stringify(wanted)];
  if (a !== b) wrong(`${what}: ${a} and not ${b}`);
}

it('the chain and the tree show what the session knows, whatever is done', async () => {
  const errors = vi.spyOn(console, 'error');
  giveSizes();
  // Nothing is laid out here: every part of the chain is 100px wide, and the chain 300px or 500px.
  const widthOf = vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get');
  widthOf.mockImplementation(function (this: HTMLElement) {
    if (this.id !== 'stage-chain') return 800;
    return window.innerWidth < 900 ? 300 : 500;
  });
  vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(function (this: HTMLElement) {
    return this.querySelectorAll('button').length * 100;
  });
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
  const last = ONLY ?? RUNS;
  let run: Run | null = null;
  for (let seed = ONLY === null ? 1 : ONLY - ((ONLY - 1) % TOGETHER); seed <= last; seed++) {
    const isNew = run === null || (seed - 1) % TOGETHER === 0 || run.session.files.length < FILES.length;
    if (isNew) {
      run?.stop();
      setWidth(1024);
      run = new Run();
      await run.start();
    }
    const page = run as Run;
    if (!isNew) await page.reset();
    page.seed(seed);
    await page.prepare();
    for (let step = 0; step < STEPS && page.faults.length === 0; step++) {
      if (!page.session.place) break; // both files are closed
      page.wasInside ||= page.isInside();
      await page.step();
      page.noteOpened();
      page.wasInside ||= page.isInside();
      // Sometimes the next step comes before anything is answered.
      if (page.random(3) > 0) await tick();
      if (page.random(4) === 0) {
        await page.quiet();
        page.check();
        if (page.faults.length === 0) page.steps.push('-- all is answered');
      }
    }
    if (page.faults.length === 0 && page.session.place) {
      await page.quiet();
      page.check();
    }
    if (ONLY !== null) console.log(`== run ${seed}\n${page.steps.join('\n')}`);
    expect(page.faults, `run ${seed}:\n${page.steps.slice(-25).join('\n')}`).toEqual([]);
  }
  run?.stop();
  expect(errors).not.toHaveBeenCalled();
}, 300_000);
