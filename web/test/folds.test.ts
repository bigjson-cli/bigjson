import { expect, it } from 'vitest';
import { FoldState as PreviewFolds } from '../../design/mockup/js/lines.js';
import { FoldState, keyOf } from '../src/folds.ts';
import type { ValuePath } from '../src/protocol/index.ts';

const RECORDS = ['0', '560'];
const PATHS: ValuePath[] = [[], ['user'], ['items'], ['items', 0], ['items', 0, 'tags']];

it('folds as in the preview', () => {
  const ours = new FoldState();
  const preview = new PreviewFolds();
  const answers = (folds: Pick<FoldState, 'isOpen' | 'isFull'>) =>
    RECORDS.flatMap((id) => PATHS.map((path) => [folds.isOpen(id, path), folds.isFull(id, path)]));
  const both = (change: (folds: FoldState) => void) => {
    change(ours);
    change(preview as unknown as FoldState);
    expect(answers(ours)).toEqual(answers(preview as unknown as FoldState));
  };

  both(() => {});
  expect([ours.depth, ours.expanded]).toEqual([2, false]);
  both((folds) => folds.setOpen('0', [], true));
  both((folds) => folds.setOpen('0', ['items', 0], true));
  both((folds) => folds.setOpen('0', ['user'], false));
  both((folds) => folds.openFully('560'));
  expect(ours.isOpen('560', ['items', 0, 'tags'])).toBe(true);
  both((folds) => folds.setOpen('560', ['items'], false));
  both((folds) => folds.showInFull('560', ['user']));

  both((folds) => folds.setAll(true));
  expect(ours.isOpen('0', ['user'])).toBe(true); // what was closed by hand is forgotten
  expect(ours.isFull('560', ['user'])).toBe(true); // what is shown in full is not
  both((folds) => folds.setAll(true, 1));
  both((folds) => folds.setAll(true, Number.POSITIVE_INFINITY));
  both((folds) => folds.setAll(false));
  expect([ours.depth, ours.expanded]).toEqual([Number.POSITIVE_INFINITY, false]);
});

it('the key of a path is its JSON text', () => {
  expect(keyOf(['a', 0])).toBe('["a",0]');
});

it('knows whether any record is open', () => {
  const folds = new FoldState();
  expect(folds.isAnyOpen).toBe(false);
  // A level inside of a record that is closed cannot be seen.
  folds.setOpen('1', ['a'], true);
  expect(folds.isAnyOpen).toBe(false);
  folds.setOpen('1', [], true);
  expect(folds.isAnyOpen).toBe(true);
  folds.setOpen('1', [], false);
  expect(folds.isAnyOpen).toBe(false);
  folds.openFully('2');
  expect(folds.isAnyOpen).toBe(true);
  folds.setOpen('2', [], false);
  expect(folds.isAnyOpen).toBe(false);
  folds.setAll(true, 1);
  expect(folds.isAnyOpen).toBe(true);
  // The others are open still.
  folds.setOpen('3', [], false);
  expect(folds.isAnyOpen).toBe(true);
  folds.setAll(false);
  expect(folds.isAnyOpen).toBe(false);
});

it('each change that can give a record other lines is told', () => {
  const folds = new FoldState();
  const seen = new Set([folds.changeOf('a')]);
  const changes = [
    () => folds.setOpen('a', [], true),
    () => folds.showInFull('a', ['text']),
    () => folds.openFully('a'),
    () => folds.setAll(true, 3),
    () => folds.setAll(true, 3),
  ];
  for (const change of changes) {
    change();
    expect(seen).not.toContain(folds.changeOf('a'));
    seen.add(folds.changeOf('a'));
  }
  // That of another record says nothing of this one.
  const before = folds.changeOf('a');
  folds.setOpen('b', [], true);
  expect(folds.changeOf('a')).toBe(before);
});
