// The order of the steps over several files, and a small model of the program beside it: files with
// what can be taken back and brought back in each.
import { describe, expect, it } from 'vitest';
import { FileSteps, type StepKind } from '../src/filesteps.ts';

const can = (id: number, undoable: boolean, redoable = false) => ({ id, undoable, redoable });

describe('by hand', () => {
  const made = (steps: FileSteps, ...files: number[]) => {
    for (const file of files) steps.taken(steps.begin(file));
  };

  it('a step has its place from the moment when it is sent', () => {
    const steps = new FileSteps();
    const slow = steps.begin(1);
    made(steps, 2);
    // Until the answer nobody counts on it.
    expect(steps.next('undo', [can(1, false), can(2, true)])).toBe(2);
    steps.taken(slow);
    steps.walked('undo', 2);
    expect(steps.next('undo', [can(1, true), can(2, false)])).toBe(1);
  });

  it('one that was refused is none', () => {
    const steps = new FileSteps();
    made(steps, 1);
    steps.dropped(steps.begin(2));
    // What is undoable in the other file is of somebody else.
    expect(steps.next('undo', [can(1, true), can(2, true)])).toBe(1);
  });

  it('a file out of view is passed over, and its step stays', () => {
    const steps = new FileSteps();
    made(steps, 1, 2, 1);
    expect(steps.next('undo', [can(2, true)])).toBe(2);
    steps.walked('undo', 2);
    expect(steps.next('undo', [can(2, false, true)])).toBeNull();
    expect(steps.next('undo', [can(1, true), can(2, false, true)])).toBe(1);
  });

  it('a new step drops what could be brought back in its file, and there only', () => {
    const steps = new FileSteps();
    made(steps, 1, 2);
    steps.walked('undo', 2);
    steps.walked('undo', 1);
    made(steps, 1);
    expect(steps.next('redo', [can(1, true), can(2, false, true)])).toBe(2);
    expect(steps.next('redo', [can(1, true)])).toBeNull();
  });

  it('nor is it brought back in the old order when another tab has taken the new step back', () => {
    const steps = new FileSteps();
    made(steps, 1, 2);
    steps.walked('undo', 2);
    steps.walked('undo', 1);
    made(steps, 1);
    expect(steps.next('redo', [can(1, false, true), can(2, false, true)])).toBe(2);
  });

  it('what another tab has made on top of ours goes before it, and all else of theirs at last', () => {
    const steps = new FileSteps();
    made(steps, 3, 1);
    steps.madeElsewhere(1);
    steps.madeElsewhere(2);
    const order: (number | null)[] = [];
    const left = new Map([
      [1, 2],
      [2, 1],
      [3, 1],
    ]);
    for (;;) {
      const next = steps.next(
        'undo',
        [1, 2, 3].map((id) => can(id, (left.get(id) ?? 0) > 0)),
      );
      order.push(next);
      if (next === null) break;
      left.set(next, (left.get(next) ?? 0) - 1);
      steps.walked('undo', next);
    }
    expect(order).toEqual([1, 1, 3, 2, null]);
  });

  it('a file that was saved has no steps', () => {
    const steps = new FileSteps();
    made(steps, 1, 2, 2);
    steps.walked('undo', 2);
    steps.forget(2);
    expect(steps.next('undo', [can(1, true), can(2, false)])).toBe(1);
    expect(steps.next('redo', [can(1, true), can(2, false)])).toBeNull();
  });
});

// ------------------------------------------------------------------ random runs

/** A step in the model. `acted`: when this tab had to do with it last; `null`: never. */
interface Real {
  readonly uid: number;
  acted: number | null;
}
interface RealFile {
  readonly id: number;
  done: Real[];
  undone: Real[];
}

const RUNS = 500;
const LENGTH = 60;

/** The same numbers in each run of the tests. */
function numbers(seed: number): (below: number) => number {
  let state = (seed + 1) * 2_654_435_761;
  return (below) => {
    state = (Math.imul(state ^ (state >>> 15), 2_246_822_519) + 0x9e3779b9) | 0;
    return ((state ^ (state >>> 13)) >>> 0) % below;
  };
}

/** What the order has to be: the newest step that this tab had to do with, else the first file with one. */
function wanted(kind: StepKind, files: readonly RealFile[]): number | null {
  const stack = (file: RealFile) => (kind === 'undo' ? file.done : file.undone);
  const known = files.flatMap((file) =>
    stack(file).flatMap(({ acted }) => (acted === null ? [] : [{ id: file.id, acted }])),
  );
  known.sort((one, other) => other.acted - one.acted);
  return known[0]?.id ?? files.find((file) => stack(file).length > 0)?.id ?? null;
}

/** `others`: another tab makes changes; with `undoes` it takes some back, which nobody here can place. */
function play(seed: number, others: boolean, undoes: boolean): void {
  const random = numbers(seed);
  const steps = new FileSteps();
  const files: RealFile[] = [1, 2, 3].map((id) => ({ id, done: [], undone: [] }));
  let inView = files;
  let clock = 0;
  const one = () => files[random(3)] as RealFile;
  const add = (file: RealFile, isOwn: boolean) => {
    clock += 1;
    file.undone = [];
    file.done.push({ uid: clock, acted: isOwn ? clock : null });
  };
  const own = (file: RealFile) => {
    const step = steps.begin(file.id);
    add(file, true);
    steps.taken(step);
  };
  const walk = (kind: StepKind) => {
    const states = inView.map(({ id, done, undone }) => can(id, done.length > 0, undone.length > 0));
    const next = steps.next(kind, states);
    const should = wanted(kind, inView);
    // With steps that others have taken back the order can be another one, but there is always one.
    if (undoes) expect(next === null).toBe(should === null);
    else expect(next).toBe(should);
    const file = inView.find(({ id }) => id === next);
    if (!file) return;
    const [from, to] = kind === 'undo' ? [file.done, file.undone] : [file.undone, file.done];
    const step = from.pop();
    // It is never sent to a file that has none.
    expect(step).toBeDefined();
    clock += 1;
    to.push({ ...(step as Real), acted: clock });
    steps.walked(kind, file.id);
  };
  const uids = () => files.map(({ done }) => done.map(({ uid }) => uid));

  for (let turn = 0; turn < LENGTH; turn++) {
    const what = random(12);
    if (what < 4) own(one());
    else if (what < 7) walk('undo');
    else if (what < 9) walk('redo');
    else if (what === 9) {
      // A save, or the changes are discarded: that is a step itself.
      const file = one();
      if (random(2) === 0) {
        Object.assign(file, { done: [], undone: [] });
        steps.forget(file.id);
      } else for (const each of inView) if (each.done.length > 0) own(each);
    } else if (what === 10) {
      const chosen = files.filter(() => random(3) > 0);
      inView = chosen.length > 0 ? chosen : files;
    } else if (others) {
      const file = one();
      const taken = undoes && random(2) === 0 ? file.done.pop() : undefined;
      if (taken) file.undone.push({ ...taken, acted: null });
      else {
        add(file, false);
        steps.madeElsewhere(file.id);
      }
    }
  }
  // All the way back and forth again: each step once, and each file is as it was.
  inView = files;
  for (let left = files.flatMap(({ undone }) => undone).length; left > 0; left--) walk('redo');
  const before = uids();
  const count = before.flat().length;
  for (let left = count; left > 0; left--) walk('undo');
  expect(uids()).toEqual([[], [], []]);
  for (let left = count; left > 0; left--) walk('redo');
  expect(uids()).toEqual(before);
}

it.each([
  ['this tab alone', false, false],
  ['another tab makes changes, too', true, false],
  ['another tab takes some back, too', true, true],
])(`${RUNS} random runs: %s`, (_, others, undoes) => {
  for (let seed = 0; seed < RUNS; seed++) {
    try {
      play(seed, others, undoes);
    } catch (error) {
      throw new Error(`Run ${seed}`, { cause: error });
    }
  }
});
