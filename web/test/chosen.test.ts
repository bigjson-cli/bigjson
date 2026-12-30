// The choice of files against the table of the design of the simple view, section 7, and against
// the script of its preview.
import { describe, expect, it } from 'vitest';
import {
  allInView,
  type Chosen,
  type Listed,
  listChanged,
  NONE,
  toggle,
  touched,
  viewAll,
  viewOnly,
  viewRange,
} from '../src/chosen.ts';

const lists = (...ids: number[]): Listed[] => ids.map((id) => ({ id, isList: true }));
const FIVE = lists(1, 2, 3, 4, 5);
/** 3 is one object. */
const WITH_OBJECT = FIVE.map((file) => ({ ...file, isList: file.id !== 3 }));
const chosen = (files: number[], before: number[] | null = null, last: number | null = null): Chosen => ({
  files,
  before,
  last,
});

describe('what a click does', () => {
  it('on a file: only it, and back', () => {
    const one = viewOnly(chosen([1, 2, 4], null, 1), 2);
    expect(one).toEqual(chosen([2], [1, 2, 4], 2));
    expect(viewOnly(one, 2)).toEqual(chosen([1, 2, 4], null, 2));
  });

  it('on another file than the one in view alone: only it, and back to the one before', () => {
    const other = viewOnly(chosen([1], [1, 2], 1), 4);
    expect(other).toEqual(chosen([4], [1], 4));
    expect(viewOnly(other, 4)).toEqual(chosen([1], null, 4));
  });

  it('on the one in view alone, with nothing before: nothing changes', () => {
    const now = chosen([2], null, 2);
    expect(viewOnly(now, 2)).toBe(now);
  });

  it('on a file while nothing is in view: no way back to nothing', () => {
    expect(viewOnly(NONE, 2)).toEqual(chosen([2], null, 2));
  });

  it('on a box: added in the order of the list, and taken out', () => {
    const two = toggle(chosen([4], [1, 2], 4), 2, FIVE);
    expect(two).toEqual(chosen([2, 4], null, 2));
    expect(toggle(two as Chosen, 2, FIVE)).toEqual(chosen([4], null, 2));
  });

  it('on All files: all, and back', () => {
    const all = viewAll(chosen([2, 4], null, 4), FIVE);
    expect(all).toEqual(chosen([1, 2, 3, 4, 5], [2, 4], 4));
    expect(viewAll(all, FIVE)).toEqual(chosen([2, 4], null, 4));
  });

  it('on All files when all came into view one by one: the last clicked one alone', () => {
    expect(viewAll(chosen([1, 2, 3, 4, 5], null, 4), FIVE)).toEqual(chosen([4], null, 4));
    // Nobody has clicked, or it is no list: the first one.
    expect(viewAll(chosen([1, 2, 3, 4, 5]), FIVE).files).toEqual([1]);
    expect(viewAll(chosen([1, 2, 4, 5], null, 3), WITH_OBJECT).files).toEqual([1]);
  });

  it('on All files when that is one file, or nothing is in view', () => {
    const one = chosen([1], null, 1);
    expect(viewAll(one, lists(1))).toBe(one);
    expect(viewAll(NONE, FIVE)).toEqual(chosen([1, 2, 3, 4, 5]));
  });

  it('with Shift: every file from the last clicked one is added, in both directions', () => {
    expect(viewRange(chosen([1, 2], null, 2), 4, FIVE)).toEqual(chosen([1, 2, 3, 4], null, 2));
    expect(viewRange(chosen([5], [1], 5), 3, FIVE)).toEqual(chosen([3, 4, 5], null, 5));
    expect(viewRange(chosen([1]), 4, FIVE)).toEqual(chosen([1, 4], null, 4));
  });

  it('with Shift, and nothing is added: the way back stays', () => {
    const now = chosen([2], [1, 2, 3], 2);
    expect(viewRange(now, 2, FIVE)).toBe(now);
  });
});

it('one file always stays', () => {
  const now = chosen([2], null, 1);
  expect(toggle(now, 2, FIVE)).toBeNull();
  // It was the last click all the same.
  expect(viewRange(touched(now, 2), 4, FIVE).files).toEqual([2, 3, 4]);
});

describe('a file that is one object', () => {
  it('cannot be added, and is viewed alone', () => {
    expect(toggle(chosen([1]), 3, WITH_OBJECT)).toBeNull();
    const alone = viewOnly(chosen([1, 2], null, 1), 3);
    expect(alone.files).toEqual([3]);
    expect(viewOnly(alone, 3).files).toEqual([1, 2]);
  });

  it('is not one of all files', () => {
    const all = viewAll(chosen([3], null, 3), WITH_OBJECT);
    expect(all).toEqual(chosen([1, 2, 4, 5], [3], 3));
    expect(viewAll(all, WITH_OBJECT).files).toEqual([3]);
  });

  it('is passed over by a range, and leaves when another one comes', () => {
    expect(viewRange(chosen([2], null, 2), 4, WITH_OBJECT).files).toEqual([2, 4]);
    expect(viewRange(chosen([3], null, 3), 4, WITH_OBJECT).files).toEqual([4]);
    expect(toggle(chosen([3], null, 3), 1, WITH_OBJECT)?.files).toEqual([1]);
    const alone = chosen([3], null, 3);
    expect(viewRange(alone, 3, WITH_OBJECT)).toBe(alone);
  });

  it('when every file is one: All files does nothing', () => {
    const objects = lists(1, 2).map(({ id }) => ({ id, isList: false }));
    const now = chosen([1]);
    expect(viewAll(now, objects)).toBe(now);
    expect(allInView(now, objects)).toBe(false);
  });
});

it('the box of All files', () => {
  expect(allInView(chosen([1, 2, 3, 4, 5]), FIVE)).toBe(true);
  expect(allInView(chosen([1, 2, 4, 5]), WITH_OBJECT)).toBe(true);
  expect(allInView(chosen([1, 2]), FIVE)).toBe('mixed');
  expect(allInView(chosen([1]), FIVE)).toBe(false);
  expect(allInView(chosen([3]), WITH_OBJECT)).toBe(false);
  expect(allInView(NONE, [])).toBe(false);
});

describe('files come and go', () => {
  it('a new file changes nothing', () => {
    expect(listChanged(chosen([2], [1, 2], 2), lists(1, 2, 6), 6)).toEqual(chosen([2], [1, 2], 2));
  });

  it('a closed file leaves the view and the way back', () => {
    expect(listChanged(chosen([2, 4], [1, 4], 4), lists(1, 2, 3, 5), 1)).toEqual(chosen([2], [1], null));
  });

  it('a way back that is empty, or leads nowhere, goes', () => {
    expect(listChanged(chosen([2], [1], 2), lists(2, 3), 3).before).toBeNull();
    expect(listChanged(chosen([2], [1, 2], 2), lists(2, 3), 3).before).toBeNull();
  });

  it('the last one in view is closed: the next one comes', () => {
    expect(listChanged(chosen([2], [1, 3], 2), lists(1, 3), 3)).toEqual(chosen([3], null, 3));
  });

  it('all are closed, and one is opened', () => {
    expect(listChanged(chosen([2], null, 2), [], null)).toEqual(NONE);
    expect(listChanged(NONE, lists(7), 7)).toEqual(chosen([7], null, 7));
  });

  it('another order of the list is that of the view', () => {
    const now = listChanged(chosen([1, 2, 4], [1, 5]), lists(5, 4, 2, 1), null);
    expect(now).toEqual(chosen([4, 2, 1], [5, 1]));
  });

  it('a file that has become one object is not joined with others', () => {
    expect(listChanged(chosen([2, 3, 4], [1, 3]), WITH_OBJECT, null)).toEqual(chosen([2, 4], [1]));
    expect(listChanged(chosen([3], [1, 2]), WITH_OBJECT, null)).toEqual(chosen([3], [1, 2]));
    const objects = lists(1, 2).map(({ id }) => ({ id, isList: false }));
    expect(listChanged(chosen([1, 2]), objects, null).files).toEqual([1]);
  });
});

// The functions `look`, `pickOnly`, `toggle`, `pickAll` and `range` of `design/parts/SimpleView.html`,
// without what they draw. One line is changed: see `pickOnly`.
class Preview {
  seen = new Set([0]);
  before: Set<number> | null = null;
  anchor = 0;
  readonly #count: number;

  constructor(count: number) {
    this.#count = count;
  }

  #look(next: Iterable<number>, keep = false): void {
    const files = new Set([...next].sort((a, b) => a - b));
    if (!files.size || [...files].join() === [...this.seen].join()) return;
    this.before = keep ? new Set(this.seen) : null;
    this.seen = files;
  }
  pickOnly(i: number): void {
    this.anchor = i;
    if (this.seen.size === 1 && this.seen.has(i)) {
      if (this.before) this.#look(this.before);
      // In the preview the last argument is `seen.size > 1`: it forgets a single file.
    } else this.#look([i], true);
  }
  toggle(i: number): boolean {
    this.anchor = i;
    const files = new Set(this.seen);
    if (files.has(i)) {
      if (files.size === 1) return false;
      files.delete(i);
    } else files.add(i);
    this.#look(files);
    return true;
  }
  pickAll(): void {
    if (this.seen.size === this.#count) this.#look(this.before ?? [this.anchor]);
    else this.#look(Array(this.#count).keys(), true);
  }
  range(i: number): void {
    const [from, to] = [this.anchor, i].sort((a, b) => a - b) as [number, number];
    const files = new Set(this.seen);
    for (let at = from; at <= to; at++) files.add(at);
    this.#look(files);
  }
}

it('random clicks do what the preview does', () => {
  let seed = 7;
  const random = (below: number) => {
    seed = (seed * 48_271) % 2_147_483_647;
    return seed % below;
  };
  for (let run = 0; run < 400; run++) {
    const count = 2 + random(6);
    const listed = lists(...Array(count).keys());
    const preview = new Preview(count);
    let now = chosen([0], null, 0);
    const steps: string[] = [];
    for (let step = 0; step < 40; step++) {
      const id = random(count);
      const what = random(4);
      steps.push(`${['only', 'box', 'all', 'shift'][what]} ${id}`);
      if (what === 0) {
        preview.pickOnly(id);
        now = viewOnly(now, id);
      } else if (what === 1) {
        const next = toggle(now, id, listed);
        expect(preview.toggle(id), steps.join(', ')).toBe(next !== null);
        now = next ?? touched(now, id);
      } else if (what === 2) {
        preview.pickAll();
        now = viewAll(now, listed);
      } else {
        preview.range(id);
        now = viewRange(now, id, listed);
      }
      const { seen, before, anchor } = preview;
      expect(now, steps.join(', ')).toEqual(chosen([...seen], before && [...before], anchor));
    }
  }
});
