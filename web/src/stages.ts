// The stages of a container: the tree as the server has it, and what the user can do
// with it. The tab knows which stage it shows; the tree is shared by all tabs.
import type { Client } from './client.ts';
import type { Anchor, Place, TabPlace } from './files.ts';
import type { ContainerPath, FileId, Stage, StageFilter, StageId } from './protocol/index.ts';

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

/** What the page can do with stages. None of these rejects: what fails is told. */
export class Stages {
  readonly #host: StageHost;

  constructor(host: StageHost) {
    this.#host = host;
  }

  /** Asks for the tree, when the place does not have the one of the server. */
  async load(_place: TabPlace): Promise<void> {}

  /** Takes a tree of the server. The stage on the screen follows when it has changed. */
  take(_place: TabPlace, _stages: readonly Stage[]): void {}

  /** Makes the text of the bar a stage and shows that. `false`: nothing is there to make one of. */
  async next(): Promise<boolean> {
    return this.#host.place !== null && false;
  }

  /** Shows a stage of the container on the screen as it was left. */
  async show(_stage: Shown): Promise<void> {}

  /** Shows the counterpart of a stage, and makes it if it is not there. */
  async showRest(_id: StageId): Promise<void> {}

  /** Shows a stage and puts its filter into the bar. The next `Enter` changes the stage. */
  async edit(_id: StageId): Promise<void> {}

  /** The bar is empty again. */
  stopEditing(): void {}

  /** `Enter` while a stage is edited. `false`: it was refused, and `place.refused` says why. */
  async applyEdit(_place: TabPlace, _text: string): Promise<boolean> {
    return false;
  }

  /** An empty name takes it away. Rejects with a `RequestError`, for the dialog. */
  async rename(_id: StageId, _name: string): Promise<void> {}

  /** With all stages below it. When one of them is on the screen, the stage above is shown. */
  async remove(_id: StageId): Promise<void> {}

  /** Copies the chain down to this stage as one condition. Call it inside the click. */
  async copyAsFilter(_id: StageId): Promise<void> {}

  /** The place has a new count, with its stage and filter. Called before anybody is told. */
  counted(_place: TabPlace): void {}

  /** The records of a stage. `null`: not counted since it, or the file, has changed. */
  countOf(_place: Place, _stage: Shown): number | null {
    return null;
  }
}
