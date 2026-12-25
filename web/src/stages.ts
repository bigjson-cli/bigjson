// The stages of a container: the tree as the server has it, and what the user can do
// with it. The tab knows which stage it shows; the tree is shared by all tabs.
import { type Client, RequestError } from './client.ts';
import type { Anchor, Place, TabPlace } from './files.ts';
import type { ContainerPath, FileId, Stage, StageChange, StageFilter, StageId } from './protocol/index.ts';
import type { Windows } from './windows.ts';

/** `null` is the top: all records of the container. */
export type Shown = StageId | null;

/** Where a stage was left. */
export interface Left {
  anchor: Anchor | null;
  fraction: number;
}

/** What the actions need of the session. `Session` makes one; nobody else does. */
export interface StageHost {
  readonly client: Client;
  /** The place on the screen. */
  readonly place: TabPlace | null;
  /** The place of a container of an open file, if the tab knows it. */
  placeOf(file: FileId, container: ContainerPath): TabPlace | null;
  /**
   * Opens the view of a stage at the place where it was left, with an empty bar. The stage
   * that is on the screen is opened again as it is, with the filter in the bar: its chain
   * may be another one now. `false`: the old view stays.
   */
  open(place: TabPlace, stage: Shown): Promise<boolean>;
  /** `Session.enterFilter`. */
  enterFilter(text: string): Promise<boolean>;
  /** Tells `stages`, and what else hangs on them. */
  changed(place: TabPlace): void;
  /** The user did something here: only then the tab saves what it shows. */
  moved(): void;
  tell(message: string): void;
  copyText(text: string | Promise<string>): Promise<void>;
}

/** The stages from the top to this one. Empty for the top, and for one that is not there. */
export function wayTo(stages: readonly Stage[], shown: Shown): Stage[] {
  const known = new Map(stages.map((stage) => [stage.id, stage]));
  const way: Stage[] = [];
  let stage = shown === null ? undefined : known.get(shown);
  // The server puts a parent before its children, so this ends.
  while (stage && way.length < stages.length) {
    way.unshift(stage);
    stage = stage.parent === undefined ? undefined : known.get(stage.parent);
  }
  return way;
}

/** `within` of a view that shows this stage. */
export const chainOf = (stages: readonly Stage[], shown: Shown): StageFilter[] =>
  wayTo(stages, shown).map(({ text, rest }) => ({ text, ...(rest && { rest }) }));

/**
 * All conditions of the view on the screen as they were written, one below the other: to look
 * for the names of fields in. The comma ends an operand, so that a pattern at the start of the
 * next one is not read as a division.
 */
export const conditionsOf = ({ stages, stage, filter }: Place): string =>
  [...wayTo(stages, stage).map(({ text }) => text), filter?.text ?? ''].join('\n,\n');

/** A row of the tree. */
export interface StageRow {
  stage: Stage;
  /** From 1. */
  level: number;
  hasChildren: boolean;
}

const isRest = ({ rest }: Stage) => rest ?? false;
/** Two stages with one key have the same parent and the same filter. */
const filterKey = ({ parent, text }: Stage) => `${parent ?? 0} ${text}`;

/** Each stage before those below it. A rest comes directly after its counterpart. */
export function rowsOf(stages: readonly Stage[]): StageRow[] {
  /** What lies directly in each stage. A stage and its rest are together, where the first of them is. */
  const inside = new Map<Shown, Map<string, Stage[]>>();
  for (const stage of stages) {
    const parent = stage.parent ?? null;
    let pairs = inside.get(parent);
    if (!pairs) {
      pairs = new Map();
      inside.set(parent, pairs);
    }
    const pair = pairs.get(filterKey(stage));
    if (!pair) pairs.set(filterKey(stage), [stage]);
    else if (isRest(stage)) pair.push(stage);
    else pair.unshift(stage);
  }
  const rows: StageRow[] = [];
  const add = (parent: Shown, level: number) => {
    for (const stage of [...(inside.get(parent)?.values() ?? [])].flat()) {
      rows.push({ stage, level, hasChildren: inside.has(stage.id) });
      add(stage.id, level + 1);
    }
  };
  add(null, 1);
  return rows;
}

/** The stage of which this is the rest, or the rest of this stage. */
export function counterpartOf(stages: readonly Stage[], stage: Stage): Stage | null {
  const key = filterKey(stage);
  return stages.find((other) => isRest(other) !== isRest(stage) && filterKey(other) === key) ?? null;
}

/** All stages below one. */
export function belowOf(stages: readonly Stage[], id: StageId): Stage[] {
  // A parent stands before its children.
  const all = new Set([id]);
  return stages.filter((stage) => {
    if (stage.parent === undefined || !all.has(stage.parent)) return false;
    all.add(stage.id);
    return true;
  });
}

/** Its name, or its filter, or `the rest of …`. In the tree, `the rest` below its counterpart. */
export function labelOf(stages: readonly Stage[], stage: Stage, isInTree = false): string {
  if (stage.name !== undefined) return stage.name;
  if (!isRest(stage)) return stage.text;
  const counterpart = counterpartOf(stages, stage);
  if (counterpart && isInTree) return 'the rest';
  return `the rest of ${counterpart?.name ?? stage.text}`;
}

const STAGE_GONE = 'This stage is no longer there';
const EDITED_ELSEWHERE = 'The filter of this stage was changed in another tab';
const FILE_CHANGED = 'The stages of this list are gone: the file has changed.';
/** While a filter of the user is on its way, it is looked for its end so many milliseconds apart. */
const LOOK_AGAIN = 20;
/** So much of a label stands in a message. */
const LABEL_MAX = 60;

const asError = (error: unknown): RequestError =>
  error instanceof RequestError ? error : new RequestError('internal', String(error));
const isIn = (stages: readonly Stage[], shown: Shown): boolean =>
  shown === null || stages.some(({ id }) => id === shown);
const isSameChain = (one: readonly Stage[], other: readonly Stage[], shown: Shown): boolean =>
  JSON.stringify(chainOf(one, shown)) === JSON.stringify(chainOf(other, shown));
/** The stage above one that is gone, or the next one up that is still there. */
const nearest = (before: readonly Stage[], stages: readonly Stage[], gone: Shown): Shown =>
  wayTo(before, gone).findLast(({ id }) => isIn(stages, id))?.id ?? null;
const short = (label: string): string =>
  label.length > LABEL_MAX ? `${label.slice(0, LABEL_MAX).trimEnd()}…` : label;

/** Where a tree comes from: a change of this tab, one of another tab, or the question for it. */
type Origin = 'here' | 'event' | 'question';

/**
 * What the page can do with stages. None of these rejects: what fails is told.
 *
 * The server changes a tree and tells of it in one order, and answers and events come over one
 * connection. So each tree is taken when it comes, and the last one is the newest. After each
 * `await` an action looks again at the tree, and at where the user is.
 */
export class Stages {
  readonly #host: StageHost;
  /** The newest action that leads somewhere. An older one leaves the user where he is. */
  #way: symbol | null = null;
  /** Views that were opened with another chain than that of the tree. */
  readonly #outdated = new WeakSet<Windows>();
  /** The newest view that was asked for here and has not come yet, for each place. */
  readonly #openings = new WeakMap<TabPlace, Request>();
  /** The bar of a place when the user has set out for another stage, until he is there. */
  readonly #bars = new WeakMap<TabPlace, Bar>();
  /** Who waits to replace the old records of a place. */
  readonly #replacing = new WeakMap<TabPlace, { isUntried: boolean }>();
  /**
   * What this tab has asked for, as long as it has not heard what became of that: stages to
   * delete, and stages with their new filter. The answer can be lost with the connection.
   */
  readonly #removing = new WeakMap<TabPlace, Set<StageId>>();
  readonly #changing = new WeakMap<TabPlace, { id: StageId; text: string }>();
  /** How often each file has changed on the disk, … */
  readonly #changes = new Map<FileId, number>();
  /** … and how often it had when the counts of a place were noted. */
  readonly #countedAfter = new WeakMap<Place, number>();

  constructor(host: StageHost) {
    this.#host = host;
    host.client.on('file.changed', ({ file, what }) => {
      if (what !== 'gone') this.#changes.set(file, (this.#changes.get(file) ?? 0) + 1);
    });
  }

  // ------------------------------------------------------- the tree of the server

  /** Asks for the tree, when the place does not have the one of the server. */
  async load(place: TabPlace): Promise<void> {
    if (place.areStagesKnown) return;
    place.areStagesKnown = true;
    // The file was read again, or may have been.
    place.stageCounts.clear();
    try {
      const { stages } = await this.#host.client.request('stages.get', listOf(place));
      const followed = this.#isOpen(place) ? this.#take(place, stages, 'question') : null;
      // What became of them is known now.
      this.#removing.delete(place);
      this.#changing.delete(place);
      await followed;
    } catch {
      // It is asked for again when the place is shown. What is wrong with the list, the view tells.
      place.areStagesKnown = false;
    }
  }

  /** Takes a tree of the server. The stage on the screen follows when it has changed. */
  take(place: TabPlace, stages: readonly Stage[]): void {
    void this.#take(place, stages, 'event');
  }

  /**
   * Resolves when the view that follows is open, or when none has to. `typedSince`: what the
   * user has typed since this tab asked for its change.
   */
  async #take(place: TabPlace, stages: readonly Stage[], from: Origin, typedSince = ''): Promise<void> {
    const before = place.stages;
    if (JSON.stringify(stages) === JSON.stringify(before)) return;
    place.stages = stages;
    for (const id of place.stageCounts.keys()) {
      if (!isSameChain(before, stages, id)) place.stageCounts.delete(id);
    }
    for (const id of place.left.keys()) if (!isIn(stages, id)) place.left.delete(id);
    const { opening, windows } = place;
    if (windows && !isSameChain(before, stages, place.stage)) {
      this.#outdated.add(windows);
      place.stopCount();
    }
    this.#editedElsewhere(place, before, from);
    /** Another stage is on its way: its text is for the bar there, and nobody stays here. */
    const isLeaving = opening !== null && opening.stage !== place.stage;
    /** The stage that is shown, or will be. */
    const shown = opening ? opening.stage : place.stage;
    const isThere = isIn(stages, shown);
    /** The bar of a stage that is gone is left, but not what the user has typed there. */
    const typed = from === 'here' ? typedSince : typedIn(place, before);
    if (!isThere && from !== 'here') this.#tellGone(place, before, shown, from);
    if (!isIn(stages, place.stage)) {
      this.#leaveGone(place, nearest(before, stages, place.stage), isLeaving ? place.draft : typed);
    }
    this.#markOld(place);
    const isDone = isThere && isSameChain(before, stages, shown);
    // What is on its way was asked for elsewhere, and nobody here hears how it ends.
    if (isDone && !this.#openings.has(place)) void this.#replaceOld(place, true);
    this.#host.changed(place);
    if (isDone) return;
    await this.#follow(place, isThere ? shown : nearest(before, stages, shown));
  }

  /**
   * At once, and not when the view of the stage above is there: that one can fail or be
   * called back, and a stage that is gone has an empty chain, so the next filter would look
   * through all records. The bar keeps `draft`.
   */
  #leaveGone(place: TabPlace, stage: Shown, draft: string): void {
    const { stage: gone, refused } = place;
    place.goTo(stage);
    place.left.delete(gone);
    place.filter = stage === null ? null : { text: '', highlights: [], unindexed: [] };
    place.draft = draft;
    if (draft !== '') place.refused = refused;
    const bar = this.#bars.get(place);
    if (bar) bar.applied = '';
  }

  /** Shows the stage that a new tree leaves. */
  async #follow(place: TabPlace, stage: Shown): Promise<void> {
    const { windows, opening, failed } = place;
    if (stage === place.stage && this.#hasRecords(place)) {
      place.opening = null;
    } else if (!windows && !opening && !failed) {
      return; // it is opened when somebody looks at it
    } else if (!(await this.#open(place, stage))) {
      return;
    }
    this.#host.changed(place);
  }

  /**
   * `StageHost.open`. When it ends without this view, records of another chain do not pass for
   * right. `bar`: how the bar was when the user asked for this.
   */
  #open(place: TabPlace, stage: Shown, bar = this.#bars.get(place) ?? barOf(place)): Promise<boolean> {
    return this.#ask(place, stage, bar, false);
  }

  #ask(place: TabPlace, stage: Shown, bar: Bar, isRepeat: boolean): Promise<boolean> {
    const request = { stage, isOpen: Promise.resolve(false) };
    this.#openings.set(place, request);
    request.isOpen = this.#asked(place, request, bar, isRepeat);
    return request.isOpen;
  }

  async #asked(place: TabPlace, request: Request, bar: Bar, isRepeat: boolean): Promise<boolean> {
    const { stage } = request;
    const { refused } = place;
    const draft = plain(place.draft);
    const isElsewhere = stage !== place.stage;
    /** What the bar of this view has. */
    const text = isElsewhere ? '' : (place.filter?.text ?? '');
    let opened: Promise<boolean>;
    if (isElsewhere) {
      if (isEnteredSince(place, bar)) bar.draft = null;
      if (draft === bar.draft && this.#bars.get(place) !== bar) place.draft = marked(draft);
      this.#bars.set(place, bar);
      // The session empties the bar of the next stage, unless its text is another one than now.
      // What was typed before this view was asked for would go, too. So it sees another one now.
      const now = place.draft;
      place.draft = marked(now);
      opened = this.#host.open(place, stage);
      place.draft = now;
    } else {
      opened = this.#host.open(place, stage);
    }
    const isOpen = await opened;
    const newest = this.#openings.get(place);
    if (newest !== request) {
      // The newer one has it in hand. It can be for the same stage, after a change of the tree.
      if (newest?.stage === stage) return newest.isOpen;
      return isOpen || (!newest && !place.opening && place.stage === stage && this.#hasRecords(place));
    }
    this.#openings.delete(place);
    this.#bars.delete(place);
    if (isOpen) {
      if (!isElsewhere) return true;
      bar.isTyped = !isUntouched(place);
      if (!bar.isTyped) place.draft = '';
      this.#host.changed(place);
      return true;
    }
    place.draft = plain(place.draft);
    // Was it this view that failed, or did something of the user take its place? That can be
    // refused or called back. A refusal of the text that was asked for here is a failure.
    const isOther = place.draft.trim() !== text;
    const isReplaced =
      isElsewhere ||
      place.opening !== null ||
      place.draft !== draft ||
      // The same text can have been entered and called back: nobody tells. So once more.
      (isOther && (place.refused !== refused || !isRepeat));
    void this.#replaceOld(place, isReplaced);
    return false;
  }

  /**
   * Waits until nothing is on its way. Are the records still those of another chain, it opens
   * the right ones; when just that has failed, "Try again" stands in their place.
   */
  async #replaceOld(place: TabPlace, isUntried: boolean): Promise<void> {
    const waiting = this.#replacing.get(place);
    if (waiting) {
      waiting.isUntried ||= isUntried;
      return;
    }
    const own = { isUntried };
    this.#replacing.set(place, own);
    while (place.opening) await new Promise((resolve) => setTimeout(resolve, LOOK_AGAIN));
    this.#replacing.delete(place);
    // Without a connection all views are gone, and are opened again when it is back.
    const { client } = this.#host;
    if (!place.windows || this.#hasRecords(place) || client.state !== 'open' || !this.#isOpen(place)) return;
    if (own.isUntried) {
      await this.#ask(place, place.stage, barOf(place), true);
    } else {
      place.isBroken = true;
      this.#host.changed(place);
    }
  }

  /**
   * The view on the screen has another chain than the place. It counts as one that was
   * stopped before it found anything: so its number is not taken for that of the stage, nobody
   * exports its records, and the next `Enter`, "Try again" and coming back to the list open the
   * right one.
   */
  #markOld(place: TabPlace): void {
    if (!place.windows || this.#hasRecords(place) || !place.count) return;
    place.count = { ...place.count, matched: 0, done: false, cancelled: true };
  }

  /** Another tab has changed the filter that is edited here. That change must not get lost without a word. */
  #editedElsewhere(place: TabPlace, before: readonly Stage[], from: Origin): void {
    const { editing, stages } = place;
    const old = before.find(({ id }) => id === editing);
    const now = stages.find(({ id }) => id === editing);
    if (from === 'here' || !old || !now || old.text === now.text) return;
    const own = this.#changing.get(place);
    if (own?.id === editing && own.text === now.text) {
      // It was this tab, and the answer was lost with the connection: the edit is done.
      place.editing = null;
      place.refused = null;
      if (place.draft.trim() === now.text) place.draft = '';
      return;
    }
    // What the user has typed stays; the filter as it was makes room.
    if (place.draft.trim() === old.text) {
      place.draft = now.text;
      place.refused = null;
    }
    if (place === this.#host.place) this.#host.tell(EDITED_ELSEWHERE);
  }

  #tellGone(place: TabPlace, before: readonly Stage[], shown: Shown, from: Origin): void {
    const gone = before.find(({ id }) => id === shown);
    if (!gone || place !== this.#host.place) return;
    // This tab has deleted it itself.
    const own = this.#removing.get(place);
    if (wayTo(before, shown).some(({ id }) => own?.has(id))) return;
    const isAll = from === 'question' && place.stages.length === 0;
    const label = short(labelOf(before, gone));
    this.#host.tell(isAll ? FILE_CHANGED : `The stage ${label} was deleted in another tab`);
  }

  // ----------------------------------------------------------------- the actions

  /** Makes the text of the bar a stage and shows that. `false`: nothing is there to make one of. */
  async next(): Promise<boolean> {
    const { place } = this.#host;
    if (!place || place.editing !== null || place.draft.trim() === '') return false;
    const way = this.#newWay();
    const entered = plain(place.draft);
    if (place.isDraft) {
      if (!(await this.#host.enterFilter(entered)) || !this.#isOn(way, place)) return false;
    } else if (place.opening && place.opening.stage !== place.stage) {
      return false; // this text is left behind
    }
    const { stage: parent } = place;
    const text = place.filter?.text ?? '';
    if (text === '') return false;
    this.#host.moved();
    let stage: StageId | undefined;
    try {
      const add: StageChange = { kind: 'add', ...(parent !== null && { parent }), text };
      ({ stage } = await this.#change(place, add));
    } catch (error) {
      this.#tellError(error);
      return false;
    }
    if (stage === undefined || !this.#isOn(way, place)) return true;
    // Somewhere else, or with another filter: the stage is there, and the user stays.
    if (place.stage !== parent || place.filter?.text !== text) return true;
    if (place.opening || !this.#hasRecords(place)) {
      await this.#open(place, stage, { ...barOf(place), draft: entered });
      return true;
    }
    // The records are the same ones. So the view, the top line, the folds and the count stay.
    place.left.set(parent, { anchor: place.anchor, fraction: place.fraction });
    place.stage = stage;
    place.filter = { ...place.filter, text: '' };
    place.refused = null;
    if (place.draft === entered) place.draft = '';
    this.counted(place);
    this.#host.changed(place);
    return true;
  }

  /** Shows a stage of the container on the screen as it was left. */
  async show(stage: Shown): Promise<void> {
    const place = this.#placeOf(stage);
    if (!place) return;
    this.#newWay();
    await this.#goTo(place, stage);
  }

  /** Shows the counterpart of a stage, and makes it if it is not there. */
  async showRest(id: StageId): Promise<void> {
    const place = this.#placeOf(id);
    const stage = place?.stages.find((one) => one.id === id);
    if (!place || !stage) return;
    const way = this.#newWay();
    const bar = barOf(place);
    let rest = counterpartOf(place.stages, stage)?.id;
    if (rest === undefined) {
      const { parent, text } = stage;
      const add: StageChange = {
        kind: 'add',
        ...(parent !== undefined && { parent }),
        text,
        ...(!isRest(stage) && { rest: true }),
      };
      try {
        ({ stage: rest } = await this.#change(place, add));
      } catch (error) {
        this.#tellError(error);
      }
    }
    if (rest === undefined || !this.#isOn(way, place)) return;
    await this.#goTo(place, rest, bar);
  }

  /** Shows a stage and puts its filter into the bar. The next `Enter` changes the stage. */
  async edit(id: StageId): Promise<void> {
    const place = this.#placeOf(id);
    if (!place || place.editing === id) return;
    const way = this.#newWay();
    const bar = barOf(place);
    if (!(await this.#goTo(place, id, bar)) || !this.#isOn(way, place)) return;
    const stage = place.stages.find((one) => one.id === id);
    if (!stage || place.stage !== id) return;
    place.editing = id;
    // What was typed since stands there already, also when that is nothing.
    if (!bar.isTyped && place.draft === '') place.draft = stage.text;
    place.refused = null;
    this.#host.changed(place);
  }

  /** The bar is empty again. */
  stopEditing(): void {
    const { place } = this.#host;
    if (!place || place.editing === null) return;
    place.editing = null;
    place.draft = '';
    place.refused = null;
    this.#host.changed(place);
  }

  /** `Enter` while a stage is edited. `false`: it was refused, and `place.refused` says why. */
  async applyEdit(place: TabPlace, text: string): Promise<boolean> {
    const { editing, draft } = place;
    if (editing === null) return false;
    this.#changing.set(place, { id: editing, text });
    try {
      const { followed } = await this.#change(place, { kind: 'edit', stage: editing, text });
      this.#changing.delete(place);
      if (place.editing === editing) {
        place.editing = null;
        place.refused = null;
        // What was typed since stays, and is a filter in the stage now.
        if (place.draft === draft) place.draft = '';
        this.#host.changed(place);
      }
      await followed;
      return true;
    } catch (error) {
      const { code, message, span } = asError(error);
      if (code !== 'disconnected') this.#changing.delete(place);
      if (code !== 'filter' && code !== 'regex' && code !== 'stage_refused') {
        this.#tellError(error);
      } else if (place.editing === editing && place.draft.trim() === text) {
        const at = place.draft.indexOf(text);
        place.refused = span ? { message, start: at + span.start, end: at + span.end } : { message };
      }
      this.#host.changed(place);
      return false;
    }
  }

  /** An empty name takes it away. Rejects with a `RequestError`, for the dialog. */
  async rename(id: StageId, name: string): Promise<void> {
    const { place } = this.#host;
    if (!place) return;
    this.#host.moved();
    const wanted = name.trim();
    await this.#change(place, { kind: 'rename', stage: id, ...(wanted && { name: wanted }) });
  }

  /** With all stages below it. When one of them is on the screen, the stage above is shown. */
  async remove(id: StageId): Promise<void> {
    const place = this.#placeOf(id);
    if (!place) return;
    const own = this.#removing.get(place) ?? new Set();
    this.#removing.set(place, own.add(id));
    try {
      const { followed } = await this.#change(place, { kind: 'delete', stage: id });
      own.delete(id);
      await followed;
    } catch (error) {
      if (asError(error).code !== 'disconnected') own.delete(id);
      this.#tellError(error);
    }
  }

  /** Copies the chain down to this stage as one condition. Call it inside the click. */
  async copyAsFilter(id: StageId): Promise<void> {
    const { client, place } = this.#host;
    const within = chainOf(place?.stages ?? [], id);
    if (within.length === 0) {
      this.#host.tell(STAGE_GONE);
      return;
    }
    await this.#host.copyText(client.request('stages.text', { within }).then(({ text }) => text));
  }

  /** The place on the screen, for something that the user does with one of its stages. */
  #placeOf(stage: Shown): TabPlace | null {
    const { place } = this.#host;
    if (!place) return null;
    this.#host.moved();
    if (isIn(place.stages, stage)) return place;
    this.#host.tell(STAGE_GONE);
    return null;
  }

  /** One step of this tab. The tree of the answer is there, and `followed` ends with its view. */
  async #change(place: TabPlace, change: StageChange): Promise<{ stage?: StageId; followed: Promise<void> }> {
    const bar = barOf(place);
    const { stages, stage } = await this.#host.client.request('stages.change', {
      ...listOf(place),
      change,
    });
    place.stageChanges += 1;
    const followed = this.#isOpen(place)
      ? this.#take(place, stages, 'here', typedAfter(place, bar))
      : Promise.resolve();
    return { ...(stage !== undefined && { stage }), followed };
  }

  /**
   * Shows a stage with an empty bar, or with what was typed since `bar`. `false`: it is not
   * there, or another view was asked for.
   */
  async #goTo(place: TabPlace, stage: Shown, bar = barOf(place)): Promise<boolean> {
    if (stage !== place.stage) return this.#open(place, stage, bar);
    if (place.editing !== null) this.stopEditing();
    // A way to another stage ends here, also when there is no view yet.
    if (place.opening && place.opening.stage !== stage) {
      place.opening = null;
      this.#host.changed(place);
    }
    if (place.filter?.text || place.draft !== '') {
      const emptied = this.#host.enterFilter('');
      place.draft = marked('');
      const isDone = await emptied;
      bar.isTyped = !isUntouched(place);
      if (!bar.isTyped) place.draft = '';
      if (!isDone) return false;
    }
    // `enterFilter` has opened a view when it had to, and with the chain of now.
    return this.#hasRecords(place) || this.#open(place, stage);
  }

  #newWay(): symbol {
    this.#way = Symbol('way');
    return this.#way;
  }

  /** The user has not gone anywhere else since. */
  #isOn(way: symbol, place: TabPlace): boolean {
    return this.#way === way && this.#host.place === place;
  }

  /** Its file is open, and the list is still in it. */
  #isOpen(place: TabPlace): boolean {
    return this.#host.placeOf(place.file.info.id, place.path) === place;
  }

  /** There is a view, and it was opened with the chain of the tree. */
  #hasRecords({ windows }: Place): boolean {
    return windows !== null && !this.#outdated.has(windows);
  }

  /** `bad_request` is a fault of the page: the client has logged it. */
  #tellError(error: unknown): void {
    const { code, message } = asError(error);
    if (code !== 'bad_request') this.#host.tell(message);
  }

  // ------------------------------------------------------------------ the counts

  /** The place has a new count, with its stage and filter. Called before anybody is told. */
  counted(place: TabPlace): void {
    this.#forgetOldCounts(place);
    this.#markOld(place);
    const matched = this.#countOnScreen(place);
    if (matched !== null && place.stage !== null) place.stageCounts.set(place.stage, matched);
  }

  /** The records of a stage. `null`: not counted since it, or the file, has changed. */
  countOf(place: Place, stage: Shown): number | null {
    if (stage === null) return place.indexed === 1 ? place.found : null;
    this.#forgetOldCounts(place);
    const matched = stage === place.stage ? this.#countOnScreen(place) : null;
    return matched ?? (place as TabPlace).stageCounts.get(stage) ?? null;
  }

  /** The records of the stage on the screen, when its view has counted all of them. */
  #countOnScreen(place: Place): number | null {
    const { filter, count, path, found } = place;
    if (filter?.text !== '' || !count?.done || !this.#hasRecords(place)) return null;
    // A file that has grown has more records than were counted. A list inside does not grow.
    return path.length > 0 || count.total === found ? count.matched : null;
  }

  #forgetOldCounts(place: Place): void {
    const changes = this.#changes.get(place.file.info.id) ?? 0;
    if ((this.#countedAfter.get(place) ?? 0) === changes) return;
    this.#countedAfter.set(place, changes);
    (place as TabPlace).stageCounts.clear();
  }
}

/** The container of a place, as the requests name it. */
const listOf = ({ file, path }: TabPlace) => ({ file: file.info.id, container: path });

/** A view that was asked for here. */
interface Request {
  readonly stage: Shown;
  /** Whether it, or a newer one of the same stage, is there. */
  isOpen: Promise<boolean>;
}

/** What stands in the bar, what is applied there and what is on its way, before an action waits. */
interface Bar {
  /** `null`: whatever stands there was entered since. */
  draft: string | null;
  applied: string;
  readonly opening: TabPlace['opening'];
  /** At the end: the user has typed since, or has emptied the bar. */
  isTyped: boolean;
}
const barOf = ({ draft, filter, opening }: TabPlace): Bar => ({
  ...{ draft: plain(draft), applied: filter?.text ?? '', opening },
  isTyped: false,
});
/**
 * A text with a line end at its end stands in the bar as long as nobody has typed there. An
 * input leaves line ends out, so it shows the text alone, and what is typed never has one.
 */
const marked = (draft: string): string => `${draft}\n`;
const plain = (draft: string): string => draft.replace(/\n+$/, '');
const isUntouched = ({ draft }: TabPlace): boolean => draft.endsWith('\n');

/** Whether the user has pressed `Enter` since, also when the text is the same. */
function isEnteredSince({ draft, filter, opening }: TabPlace, before: Bar): boolean {
  if ((filter?.text ?? '') !== before.applied) return true;
  return (
    opening !== null && opening !== before.opening && opening.text !== '' && opening.text === draft.trim()
  );
}

/** What the user has typed, or entered, since. */
const typedAfter = (place: TabPlace, before: Bar): string =>
  plain(place.draft) !== before.draft || isEnteredSince(place, before) ? plain(place.draft) : '';

/** What stands in the bar, unless it is the unchanged filter of the stage that is edited. */
function typedIn({ draft, editing }: TabPlace, stages: readonly Stage[]): string {
  const edited = stages.find(({ id }) => id === editing);
  return draft.trim() === edited?.text ? '' : draft;
}
