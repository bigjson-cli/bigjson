// The tree of stages without a server: chains, the order of the rows, and labels.
import { expect, it } from 'vitest';
import type { Stage, StageId } from '../src/protocol/index.ts';
import { belowOf, chainOf, counterpartOf, labelOf, rowsOf, wayTo } from '../src/stages.ts';
import * as stageTexts from '../src/texts/stages.ts';

const stage = (id: StageId, parent: StageId | null, text: string, more: Partial<Stage> = {}): Stage => ({
  ...{ id, text },
  ...(parent !== null && { parent }),
  ...more,
});
const rest = { rest: true };
const ids = (stages: readonly Stage[]) => stages.map(({ id }) => id);
const at = (stages: readonly Stage[], id: StageId) => stages.find((one) => one.id === id) as Stage;

/** The tree of design spec, section 8b, with one stage more below the rest. */
const TREE: Stage[] = [
  stage(1, null, 'level == "error"', { name: 'errors' }),
  stage(2, 1, 'service == "pay"'),
  stage(3, 1, 'service == "auth"'),
  stage(4, 2, 'msg contains "timeout"', { name: 'timeouts' }),
  stage(5, 2, 'msg contains "timeout"', rest),
  stage(6, 5, 'n > 1'),
  stage(7, 5, 'n > 1', { ...rest, name: 'small' }),
];

it('a chain goes from the top down', () => {
  expect(ids(wayTo(TREE, 6))).toEqual([1, 2, 5, 6]);
  expect(chainOf(TREE, 6)).toEqual([
    { text: 'level == "error"' },
    { text: 'service == "pay"' },
    { text: 'msg contains "timeout"', rest: true },
    { text: 'n > 1' },
  ]);
  expect(chainOf(TREE, null)).toEqual([]);
  expect(chainOf(TREE, 99)).toEqual([]);
});

it('a rest stands below its counterpart', () => {
  // Made in this order: A, B, the rest of A; and one below each.
  const made = [
    stage(1, null, 'a'),
    stage(2, null, 'b'),
    stage(3, null, 'a', rest),
    stage(4, 3, 'c'),
    stage(5, 1, 'd'),
    stage(6, 5, 'e'),
    stage(7, 2, 'a', rest),
  ];
  expect(rowsOf(made).map(({ stage, level, hasChildren }) => [stage.id, level, hasChildren])).toEqual([
    [1, 1, true],
    [5, 2, true],
    [6, 3, false],
    [3, 1, true],
    [4, 2, false],
    [2, 1, true],
    // That of another parent is no counterpart.
    [7, 2, false],
  ]);
  // Its counterpart was made later.
  const later = [stage(1, null, 'a', rest), stage(2, null, 'b'), stage(3, null, 'a')];
  expect(rowsOf(later).map(({ stage }) => stage.id)).toEqual([3, 1, 2]);
  expect(rowsOf([])).toEqual([]);

  expect(counterpartOf(made, at(made, 1))?.id).toBe(3);
  expect(counterpartOf(made, at(made, 3))?.id).toBe(1);
  expect(counterpartOf(made, at(made, 7))).toBeNull();
  expect(counterpartOf(made, at(made, 2))).toBeNull();
});

it('what is below a stage', () => {
  expect(ids(belowOf(TREE, 2))).toEqual([4, 5, 6, 7]);
  expect(ids(belowOf(TREE, 1))).toEqual([2, 3, 4, 5, 6, 7]);
  expect(belowOf(TREE, 6)).toEqual([]);
  expect(belowOf(TREE, 99)).toEqual([]);
});

it('a stage has a label', () => {
  const label = (id: StageId, isInTree?: boolean, stages = TREE) => labelOf(stages, at(stages, id), isInTree);
  expect([label(1), label(1, true)]).toEqual(['errors', 'errors']);
  expect([label(2), label(2, true)]).toEqual(['service == "pay"', 'service == "pay"']);
  // A rest: in the chain, and in the tree below its counterpart.
  expect([label(5), label(5, true)]).toEqual([stageTexts.restOf('timeouts'), stageTexts.theRest]);
  expect([label(7), label(7, true)]).toEqual(['small', 'small']);
  // Its counterpart has no name, or is gone.
  const unnamed = [stage(1, null, 'a'), stage(2, null, 'a', rest), stage(3, null, 'b', rest)];
  expect([label(2, false, unnamed), label(2, true, unnamed)]).toEqual([
    stageTexts.restOf('a'),
    stageTexts.theRest,
  ]);
  expect([label(3, false, unnamed), label(3, true, unnamed)]).toEqual([
    stageTexts.restOf('b'),
    stageTexts.restOf('b'),
  ]);
});
