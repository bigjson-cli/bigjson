// The stages that a list had before. A session keeps their trees, and nobody changes one here: the
// way to a stage can become a filter again.
import { shownText } from './format.ts';
import type { Stage, StageFilter, StageId } from './protocol/index.ts';
import * as texts from './texts/stages.ts';

/** The stages from the top to this one. Empty for the top, and for one that is not there. */
export function wayTo(stages: readonly Stage[], shown: StageId | null): Stage[] {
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

/** The filters on the way to this stage, for `stages.text`. */
export const chainOf = (stages: readonly Stage[], shown: StageId | null): StageFilter[] =>
  wayTo(stages, shown).map(({ text, rest }) => ({ text, ...(rest && { rest }) }));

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
  const inside = new Map<StageId | null, Map<string, Stage[]>>();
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
  const add = (parent: StageId | null, level: number) => {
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

/** Its name, or its filter, or `the rest of …`. */
export function labelOf(stages: readonly Stage[], stage: Stage): string {
  if (stage.name !== undefined) return stage.name;
  if (!isRest(stage)) return stage.text;
  const counterpart = counterpartOf(stages, stage);
  return texts.restOf(counterpart?.name ?? stage.text);
}

/** A name of marks and spaces alone would be an empty place that nobody can see or click. */
const isBlankName = ({ name }: Stage): boolean =>
  name !== undefined && !/[^\s\p{Default_Ignorable_Code_Point}]/u.test(name);

const unnamed = (stage: Stage): Stage => {
  if (!isBlankName(stage)) return stage;
  const { name: _, ...others } = stage;
  return others;
};

/**
 * `labelOf` as it stands on the page. A name with nothing to see counts as no name, here
 * only: the stage keeps it.
 */
export function shownLabel(stages: readonly Stage[], stage: Stage, length: number): string {
  const seen = stages.some(isBlankName) ? stages.map(unnamed) : stages;
  return shownText(labelOf(seen, unnamed(stage)), length);
}
