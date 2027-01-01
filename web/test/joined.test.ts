// The joined list on models of files: see `joined.ts` beside this file.
import { describe, expect, it } from 'vitest';
import { Joined } from '../src/joined.ts';
import { UI_FILES_AHEAD, UI_VIEWS_KEPT } from '../src/limits.ts';
import { placeBehind, splitKey } from '../src/rowkey.ts';
import { data } from '../src/text.ts';
import * as records from '../src/texts/records.ts';
import { BROKEN, type FakeFile, type FakeSource, keysOf, type List, listOf, randomFrom } from './joined.ts';

/** More of them than in every run of the tests: `BIGJSON_RUNS=20000 npx vitest run test/joined.test.ts`. */
const RUNS = Number(process.env.BIGJSON_RUNS ?? 3_000);
const FIRST = Number(process.env.BIGJSON_SEED ?? 1);

const TOP = { fraction: 0 };
const END = { fraction: 1 };
const file = ({ files }: List, at: number) => files[at] as FakeFile;
const source = (list: List, at: number) => file(list, at).source as FakeSource;
const opened = ({ files }: List) => files.flatMap(({ opened }, at) => (opened > 0 ? [at] : []));

describe('every record once and in order', () => {
  it('down and up', () => {
    const list = listOf([4, 1, 12, 7]);
    const all = keysOf(list.files);
    expect(all).toHaveLength(24);
    expect(list.find(TOP)).toBe(all[0]);
    expect(list.walk('f0/0', 1)).toEqual(all);
    expect(list.walk('f3/6', -1)).toEqual(all.toReversed());
  });

  it('200 files, random matches', () => {
    const random = randomFrom(7);
    const list = listOf(Array.from({ length: 200 }, () => Math.max(0, random(12) - 6)));
    const all = keysOf(list.files);
    expect(list.find(TOP)).toBe(all[0]);
    expect(list.walk(all[0] as string, 1)).toEqual(all);
    expect(list.find(END, -1)).toBe(all.at(-1));
    expect(list.walk(all.at(-1) as string, -1)).toEqual(all.toReversed());
  });

  it('every answer comes in any order, files fail, are counted, closed, and jumps cross the looks ahead', () => {
    /** These have found something once. */
    const known = RUNS > 1 ? [4034, 11729] : [];
    for (const seed of [...known, ...Array.from({ length: RUNS }, (_, i) => FIRST + i)]) {
      try {
        tryOne(seed);
      } catch (error) {
        throw new Error(`BIGJSON_SEED=${seed} BIGJSON_RUNS=1`, { cause: error });
      }
    }
  }, 60_000);

  function tryOne(seed: number): void {
    const random = randomFrom(seed);
    const list = listOf(
      Array.from({ length: 1 + random(12) }, () => Math.max(0, random(12) - 4)),
      (files) => {
        for (const one of files) {
          const kind = random(12);
          one.isUnreadable = kind === 0;
          one.isRefused = kind === 1;
          one.isCounting = random(3) === 0;
          one.isKnownEmpty = one.ids.length === 0 && random(2) === 0;
          if (kind === 2) one.brokenFrom = random(9);
          if (kind === 3) one.failsBeside = 1;
        }
      },
    );
    const { world, files, joined } = list;
    world.pick = random;
    for (const one of files) {
      if (!one.isCounting) continue;
      world.later(() => {
        one.isCounting = false;
        one.isEmpty = one.ids.length === 0 && !one.isRefused && !one.isUnreadable;
        one.tell();
      });
    }
    let all = keysOf(files);
    const shaky = new Set(files.filter(({ failsBeside }) => failsBeside > 0));
    let at: string | null | undefined;
    /** An edit, or the file is read again. Its count comes later. */
    const edit = () => {
      const one = files[random(files.length)] as FakeFile;
      one.isKnownEmpty = false;
      one.isEmpty = false;
      one.isCounting = random(2) === 0;
      if (random(2) === 0) one.close();
      one.become(random(3) * random(4));
      all = keysOf(files);
      if (!one.isCounting) return;
      world.later(() => {
        one.isCounting = false;
        one.isEmpty = one.ids.length === 0 && !one.isRefused && !one.isUnreadable;
        one.tell();
      });
    };
    const jump = () => {
      const isDown = random(2) === 0;
      joined.seek({ fraction: random(11) / 10 }, isDown ? 1 : -1, (key) => {
        at = key;
      });
    };
    jump();
    for (let step = 0; step < 40; step++) {
      const kind = random(11);
      if (kind === 0) jump();
      else if (kind === 1) joined.moved();
      else if (kind === 2) joined.stopSeek();
      else if (kind === 3) files[random(files.length)]?.close();
      else if (kind === 10) edit();
      else if (kind < 7 || !at || !joined.has(at)) world.step();
      else {
        const dir = random(2) === 0 ? 1 : -1;
        const next = joined.next(at, dir);
        const isWhole = files.every((one) => one.brokenFrom === Infinity && one.failsBeside <= 0);
        if (next !== 'pending' && next !== 'end' && !isWhole) at = next;
        else if (next !== 'pending' && next !== 'end' && !/[a-z]$/.test(at) && !/[a-z]$/.test(next)) {
          // Nothing between the two is left out without a reason: it can only be a file that fails.
          expect(all.indexOf(next) - all.indexOf(at)).toBe(dir);
          at = next;
        }
        if (joined.has(at)) joined.look(at, at, dir);
      }
    }
    const broken = files.filter((one) => one.brokenFrom !== Infinity || shaky.has(one));
    const isWhole = (key: string) =>
      !/[a-z]$/.test(key) && !broken.some((one) => one.key === splitKey(key).file);
    const start = list.find(TOP);
    if (start) {
      // Whatever fails, the list goes on: all of the other files, and of these what is there, in order.
      const walked = list.walk(start, 1);
      expect(walked.filter(isWhole)).toEqual(all.filter(isWhole));
      const some = walked.filter((key) => !/[a-z]$/.test(key));
      expect(some).toEqual(all.filter((key) => some.includes(key)));
      const last = walked.at(-1) as string;
      expect(list.walk(last, -1).filter(isWhole)).toEqual(all.filter(isWhole).toReversed());
    }
    // The disk is mended. What had failed comes back when the user has moved.
    for (const one of broken) one.brokenFrom = Infinity;
    for (const one of files) one.failsBeside = 0;
    for (let i = 0; i < 3; i++) {
      joined.moved();
      const top = list.find(TOP);
      if (top) list.walk(list.walk(top, 1).at(-1) as string, -1);
      world.run();
    }
    const first = list.find(TOP);
    if (all.length === 0) {
      // Nobody is called when something has failed.
      expect(first).toBe(files.some(({ isUnreadable }) => isUnreadable) ? undefined : null);
      expect(joined.seeking).toBe(false);
      return;
    }
    expect(first).toBe(all[0]);
    expect(list.walk(all[0] as string, 1)).toEqual(all);
    expect(list.find(END, -1)).toBe(all.at(-1));
    expect(list.walk(all.at(-1) as string, -1)).toEqual(all.toReversed());
  }
});

describe('borders', () => {
  it('empty files at the start, in the middle and at the end are passed over', () => {
    const list = listOf([0, 0, 2, 0, 0, 3, 0]);
    expect(list.find(TOP)).toBe('f2/0');
    expect(list.walk('f2/0', 1)).toEqual(keysOf(list.files));
    expect(list.find(END, -1)).toBe('f5/2');
    expect(list.walk('f5/2', -1)).toEqual(keysOf(list.files).toReversed());
  });

  it('no view is opened for a file that is known to have nothing', () => {
    const list = listOf([2, 0, 0, 2], (files) => {
      for (const one of files.slice(1, 3)) one.isEmpty = true;
    });
    list.find(TOP);
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
    expect(opened(list)).toEqual([0, 3]);
  });

  it('all are empty', () => {
    const list = listOf([0, 0, 0]);
    expect(list.find({ fraction: 0.5 })).toBeNull();
    expect(list.joined.seeking).toBe(false);
    // Each was asked once: a source looks both ways by itself.
    expect(list.files.map(({ seeks }) => seeks)).toEqual([1, 1, 1]);
    for (const one of list.files) one.isKnownEmpty = true;
    expect(list.joined.isEmpty).toBe(true);
  });

  it('a list without files', () => {
    const list = listOf([]);
    expect(list.find(TOP)).toBeNull();
    expect(list.joined.isEmpty).toBe(true);
  });

  it('turning at a border needs nothing', () => {
    const list = listOf([4, 4]);
    list.find(END, -1);
    expect(list.walk('f1/3', -1)).toHaveLength(8);
    list.world.run();
    const { seeks } = file(list, 1);
    // Coming from below, nobody has looked for the first record of the second file.
    expect(list.joined.next('f0/3', 1)).toBe('f1/0');
    expect(file(list, 1).seeks).toBe(seeks);
  });

  it('the first record is that of the first file which has something', () => {
    const list = listOf([0, 2, 2]);
    list.find(TOP);
    list.walk('f1/0', 1);
    expect(list.joined.isFirstRecord('f1/0')).toBe(true);
    expect(list.joined.isFirstRecord('f1/1')).toBe(false);
    expect(list.joined.isFirstRecord('f2/0')).toBe(false);
  });

  it('what a border asked for in vain is asked again when the user moves', () => {
    const list = listOf([2, 2]);
    list.find(TOP);
    file(list, 1).failsBeside = 1;
    // Nobody knows whether something stands above the first one, and a row says so.
    expect(list.walk('f0/0', 1)).toEqual(['f0/0', 'f0/1', 'f1/above', 'f1/0', 'f1/1']);
    list.joined.moved();
    list.joined.next('f0/1', 1);
    list.world.run();
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('a move takes no rows away behind an empty file', () => {
    const list = listOf([2, 0, 2]);
    file(list, 1).isKnownEmpty = true;
    list.find(TOP);
    list.walk('f0/0', 1);
    list.joined.moved();
    expect(list.joined.next('f0/1', 1)).toBe('f2/0');
  });

  it('an answer that is there at once is no news', () => {
    const list = listOf([2, 0, 2], (files) => {
      (files[1] as FakeFile).isRefused = true;
    });
    list.find(TOP);
    list.walk('f0/0', 1);
    list.joined.changed();
    const calls = list.calls();
    expect(list.joined.next('f0/1', 1)).toBe('f1/');
    expect(list.calls()).toBe(calls);
  });
});

describe('files open ahead', () => {
  it('as many as the limit says, on the side to which the view moves', () => {
    const list = listOf(Array.from({ length: 40 }, () => 2));
    list.find({ fraction: 0.5 });
    list.joined.look('f20/0', 'f20/1', 1);
    list.world.run();
    expect(UI_FILES_AHEAD).toBe(8);
    expect(opened(list)).toEqual(Array.from({ length: 9 }, (_, i) => 20 + i));
    list.joined.look('f20/0', 'f20/1', -1);
    list.world.run();
    expect(opened(list)).toEqual(Array.from({ length: 17 }, (_, i) => 12 + i));
  });

  it('their first records are there when one comes to the border', () => {
    const list = listOf([2, 2, 2]);
    list.find(TOP);
    for (let i = 0; i < 3; i++) {
      list.joined.next('f0/1', 1);
      list.joined.look('f0/0', 'f0/1', 1);
      list.world.run();
    }
    expect(list.joined.next('f0/1', 1)).toBe('f1/0');
    expect(file(list, 2).seeks).toBe(1);
  });

  it('as many when many files are on the screen, or the rows would come one by one', () => {
    const list = listOf(Array.from({ length: 60 }, () => 1));
    list.find(TOP);
    list.walk('f0/0', 1);
    const ahead = (shown: number) => {
      for (let i = 0; i < 2; i++) list.joined.look('f0/0', `f${shown - 1}/0`, 1);
      return list.files.filter((one) => list.joined.needs(one)).length - shown;
    };
    expect(UI_VIEWS_KEPT).toBe(24);
    expect([10, 16, 17, 20, 24, 40].map(ahead)).toEqual([8, 8, 8, 8, 8, 8]);
  });

  it('at an end of the list those on the other side, when nothing here is looked for any more', () => {
    const list = listOf(Array.from({ length: 40 }, () => 1));
    list.find(END, -1);
    const look = () => list.joined.look('f39/0', 'f39/0', 1);
    look();
    list.world.run();
    // The last file can still have more.
    expect(opened(list)).toEqual([39]);
    source(list, 39).ended = { 1: true, [-1]: false };
    look();
    list.world.run();
    expect(opened(list)).toEqual([39]);
    source(list, 39).ended = { 1: true, [-1]: true };
    look();
    list.world.run();
    expect(opened(list)).toEqual(Array.from({ length: 9 }, (_, i) => 31 + i));
    const other = listOf(Array.from({ length: 40 }, () => 1));
    other.find(TOP);
    other.walk('f0/0', 1);
    for (const one of other.files.slice(0, 2)) one.close();
    other.joined.look('f2/0', 'f4/0', -1);
    // The two above are on their way: first these.
    const needs = () => other.files.flatMap((one, at) => (other.joined.needs(one) ? [at] : []));
    expect(needs()).toEqual([0, 1, 2, 3, 4]);
    other.world.run();
    other.joined.look('f2/0', 'f4/0', -1);
    other.world.run();
    for (const at of [0, 1]) source(other, at).ended = { 1: true, [-1]: true };
    for (let i = 0; i < 2; i++) other.joined.look('f2/0', 'f4/0', -1);
    expect(needs()).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  });

  it('the file to which a jump has led is needed until it is drawn', () => {
    const list = listOf(Array.from({ length: 40 }, () => 1));
    list.find(TOP);
    for (let i = 0; i < 2; i++) list.joined.look('f0/0', 'f0/0', 1);
    let found = '';
    list.joined.seek(END, -1, (id) => {
      found = id ?? '';
    });
    list.world.run();
    expect(found).toBe('f39/0');
    expect(list.joined.needs(file(list, 39))).toBe(true);
    // Until the next frame a look can still be one at the rows from before.
    for (let i = 0; i < 2; i++) list.joined.look('f0/0', 'f0/0', 1);
    expect(list.joined.needs(file(list, 39))).toBe(true);
    list.joined.look('f39/0', 'f39/0', 1);
    for (let i = 0; i < 2; i++) list.joined.look('f0/0', 'f0/0', 1);
    expect(list.joined.needs(file(list, 39))).toBe(false);
  });

  it('a file with nothing between two others is not needed', () => {
    const list = listOf([1, 0, 1]);
    list.find(TOP);
    list.walk('f0/0', 1);
    for (let i = 0; i < 2; i++) list.joined.look('f0/0', 'f2/0', 1);
    expect(list.files.map((one) => list.joined.needs(one))).toEqual([true, false, true]);
  });

  it('a file whose records are not here is not told what is on the screen', () => {
    const list = listOf([1, 2, 1]);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).close();
    file(list, 1).open();
    list.world.run();
    const { length } = source(list, 2).looks;
    list.joined.look('f0/0', 'f2/0', 1);
    expect(source(list, 1).looks).toEqual([]);
    expect(source(list, 2).looks).toHaveLength(length + 1);
  });

  it('says which files it needs', () => {
    const list = listOf(Array.from({ length: 30 }, () => 1));
    const needed = () => list.files.flatMap((one, at) => (list.joined.needs(one) ? [at] : []));
    list.joined.seek({ fraction: 0.5 }, 1, () => {});
    expect(needed()).toEqual([15]);
    list.world.run();
    expect(needed()).toEqual([15]); // it is not on the screen yet
    list.joined.next('f15/0', -1);
    list.world.run();
    list.joined.next('f15/0', -1);
    expect(needed()).toEqual([14, 15]);
    for (let i = 0; i < 2; i++) list.joined.look('f15/0', 'f15/0', 1);
    expect(needed()).toEqual([15, 16, 17, 18, 19, 20, 21, 22, 23]);
  });

  it('files with nothing do not count', () => {
    const list = listOf(
      Array.from({ length: 40 }, () => 2),
      (files) => {
        for (const one of files.slice(1, 31)) one.isEmpty = true;
      },
    );
    list.find(TOP);
    list.joined.look('f0/0', 'f0/1', 1);
    list.world.run();
    expect(opened(list)).toEqual([0, 31, 32, 33, 34, 35, 36, 37, 38]);
  });

  it('each source is told what of it is on the screen', () => {
    const list = listOf([3, 2, 3]);
    list.find(TOP);
    list.walk('f0/0', 1);
    list.joined.look('f0/2', 'f2/1', 1);
    expect(list.files.map(({ source }) => source?.looks.at(-1))).toEqual([
      ['2', '2', 1],
      ['0', '1', 1],
      ['0', '1', 1],
    ]);
  });
});

describe('it waits for the counts', () => {
  const held = (count: number) =>
    listOf(
      Array.from({ length: count }, (_, at) => (at === count - 1 ? 1 : 0)),
      (files) => {
        for (const one of files) one.isCounting = true;
      },
    );

  it('500 files, of which only the last one has something', () => {
    const list = held(500);
    expect(list.find(TOP)).toBeUndefined();
    expect(opened(list)).toEqual([0]);
    let found: string | null | undefined;
    list.joined.seek(TOP, 1, (key) => {
      found = key;
    });
    list.world.run();
    for (const one of list.files) {
      one.isCounting = false;
      one.isEmpty = one.ids.length === 0;
      list.joined.changed();
    }
    list.world.run();
    expect(found).toBe('f499/0');
    expect(opened(list)).toEqual([0, 499]);
  });

  it('a border opens the next file, also when nobody looks ahead', () => {
    const list = listOf([2, 0, 2], (files) => {
      for (const one of files.slice(1)) one.isCounting = true;
    });
    list.find(TOP);
    list.joined.next('f0/1', 1);
    list.world.run();
    list.joined.next('f0/1', 1);
    list.world.run();
    expect(opened(list)).toEqual([0, 1]);
  });

  it('looking ahead opens the next file, also when no border is there', () => {
    const list = listOf([9, 2, 2], (files) => {
      for (const one of files.slice(1)) one.isCounting = true;
    });
    list.find(TOP);
    list.joined.look('f0/0', 'f0/1', 1);
    list.world.run();
    expect(opened(list)).toEqual([0, 1]);
  });

  it('a file that is open is read, however long it is counted', () => {
    const list = listOf([2, 0, 2]);
    list.find(END, -1);
    list.find(TOP);
    file(list, 2).isCounting = true;
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('at a border only the next file is opened', () => {
    const list = listOf([2, 0, 0, 2], (files) => {
      for (const one of files.slice(1)) one.isCounting = true;
    });
    list.find(TOP);
    list.joined.look('f0/0', 'f0/1', 1);
    expect(() => list.walk('f0/0', 1)).toThrow('waits for ever');
    expect(opened(list)).toEqual([0, 1]);
    for (const one of list.files) one.isCounting = false;
    list.joined.changed();
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('forty files without a match, when nobody counts', () => {
    const list = listOf(Array.from({ length: 40 }, () => 0));
    // The page keeps 24 views: the one that was opened first is closed.
    const views: FakeFile[] = [];
    for (const one of list.files) {
      one.tell = () => {
        if (one.source && !views.includes(one)) views.push(one);
        if (views.length > 24) views.shift()?.close();
        list.joined.changed();
      };
    }
    const all = () => list.files.reduce((sum, { opened }) => sum + opened, 0);
    expect(list.find({ fraction: 0.5 })).toBeNull();
    expect(all()).toBeLessThanOrEqual(80);
    // The scroller looks again when something has changed. The views that were closed stay so.
    const before = all();
    for (let i = 0; i < 5; i++) expect(list.find(TOP)).toBeNull();
    expect(all() - before).toBeLessThanOrEqual(1);
  });

  it('a file in which nothing was found is asked again when it is another one', () => {
    const list = listOf([1, 0, 1]);
    list.find(TOP);
    list.walk('f0/0', 1);
    const grown = file(list, 1);
    grown.close();
    list.joined.changed();
    expect(list.joined.next('f0/0', 1)).toBe('f2/0');
    grown.ids.push('0');
    grown.bytes += 10;
    list.joined.changed();
    expect(list.walk('f0/0', 1)).toEqual(['f0/0', 'f1/0', 'f2/0']);
  });

  it('nothing is remembered of a file in which something was found since', () => {
    for (const find of ['border', 'jump']) {
      const list = listOf([1, 0, 1]);
      const middle = file(list, 1);
      list.find(TOP);
      list.walk('f0/0', 1);
      middle.ids.push('0');
      source(list, 1).grown();
      if (find === 'border') list.walk('f0/0', 1);
      else {
        list.joined.seekFile(1, () => {});
        list.world.run();
      }
      middle.close();
      expect(list.walk('f0/0', 1)).toEqual(['f0/0', 'f1/0', 'f2/0']);
    }
  });

  it('a source that knows at once that it has nothing', () => {
    const list = listOf([0, 1]);
    file(list, 0).open();
    list.world.run();
    source(list, 0).ended = { 1: true, [-1]: true };
    expect(list.find(TOP)).toBe('f1/0');
    file(list, 0).close();
    list.joined.moved();
    list.joined.next('f1/0', -1);
    list.world.run();
    expect(list.joined.next('f1/0', -1)).toBe('end');
    expect(file(list, 0).opened).toBe(1);
  });

  it('a list of files that are closed, or were never opened, is empty', () => {
    const list = listOf([0, 0], (files) => {
      (files[0] as FakeFile).isEmpty = true;
    });
    list.find(TOP);
    expect(list.joined.isEmpty).toBe(false);
    file(list, 1).close();
    expect(list.joined.isEmpty).toBe(true);
  });

  it('a source that has something now is asked again, and an empty one is not', () => {
    const list = listOf([1, 0, 1]);
    const middle = file(list, 1);
    middle.isKnownEmpty = true;
    list.find(TOP);
    list.walk('f0/0', 1);
    const { seeks } = middle;
    list.joined.changed();
    expect(list.joined.next('f0/0', 1)).toBe('f2/0');
    expect(middle.seeks).toBe(seeks);
    middle.isKnownEmpty = false;
    middle.ids.push('0');
    source(list, 1).grown();
    expect(list.walk('f0/0', 1)).toEqual(['f0/0', 'f1/0', 'f2/0']);
  });
});

describe('a file that cannot be read has one row that says why', () => {
  const broken = (counts: number[], ...which: number[]) =>
    listOf(counts, (files) => {
      for (const at of which) (files[at] as FakeFile).isUnreadable = true;
    });

  it('in the middle, as the first and as the last, two together and all, from above and from below', () => {
    for (const which of [[1], [0], [2], [0, 1], [1, 2], [0, 1, 2]]) {
      for (const isDown of [true, false]) {
        const list = broken([2, 2, 2], ...which);
        const all = keysOf(list.files);
        expect(all).toHaveLength(6 - which.length);
        if (isDown) {
          expect(list.find(TOP)).toBe(all[0]);
          expect(list.walk(all[0] as string, 1)).toEqual(all);
        } else {
          expect(list.find(END, -1)).toBe(all.at(-1));
        }
        expect(list.walk(all.at(-1) as string, -1)).toEqual(all.toReversed());
        expect(list.walk(all[0] as string, 1)).toEqual(all);
      }
    }
  });

  it('its row', () => {
    const list = broken([2, 2, 2], 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    const { joined } = list;
    const [line] = joined.lines('f1/unread');
    expect(line).toMatchObject({ id: 'f1/unread', kind: 'waiting', reason: BROKEN });
    expect(() => joined.draw(line as never)).toThrow('for the host');
    expect(joined.has('f1/unread')).toBe(true);
    expect(joined.has('f0/unread')).toBe(false);
    expect(joined.lines('f0/unread')).toEqual([]);
    expect(joined.next('f0/unread', -1)).toBe('pending');
    expect(joined.record('f1/unread')).toBeNull();
    expect(joined.digits(new Set(['f1/unread']))).toBe(3);
    // It stands for the whole file.
    expect(joined.fraction('f1/unread', 0)).toBeCloseTo(1 / 3);
    expect(joined.fraction('f1/unread', 1)).toBeCloseTo(2 / 3);
    expect(joined.isEmpty).toBe(false);
    joined.look('f1/unread', 'f2/1', 1);
    expect(source(list, 1).looks).toEqual([]);
    expect(source(list, 2).looks.at(-1)).toEqual(['0', '1', 1]);
  });

  it('it is asked once until the user moves, and nobody goes on before the answer', () => {
    for (const dir of [1, -1] as const) {
      const list = broken([2, 2, 2], 1);
      const [first, beside, far] = dir === 1 ? ['f0/0', 'f0/1', 'f2/0'] : ['f2/1', 'f2/0', 'f0/1'];
      list.find(dir === 1 ? TOP : END, dir);
      list.walk(first as string, dir);
      const [line] = list.joined.lines('f1/unread');
      const { seeks } = file(list, 1);
      list.joined.next('f1/unread', dir);
      list.joined.look('f1/unread', 'f1/unread', dir); // a frame
      list.joined.next('f1/unread', dir);
      expect(file(list, 1).seeks).toBe(seeks);
      for (const more of [1, 2]) {
        list.joined.moved();
        for (let i = 0; i < 2; i++) expect(list.joined.next(beside as string, dir)).toBe('f1/unread');
        // What stands behind it stays drawn, and the place waits.
        expect(list.joined.next('f1/unread', dir)).toBe(far);
        expect(list.joined.waits('f1/unread', dir)).toBe(true);
        // Back to where one came from there is nothing to wait for.
        expect(list.joined.next('f1/unread', dir === 1 ? -1 : 1)).toBe(beside);
        expect(list.joined.waits('f1/unread', dir === 1 ? -1 : 1)).toBe(false);
        expect(file(list, 1).seeks).toBe(seeks + more);
        list.world.run();
        expect(list.joined.next('f1/unread', dir)).toBe(far);
        expect(list.joined.waits('f1/unread', dir)).toBe(false);
      }
      expect(list.joined.lines('f1/unread')[0]).toBe(line);
    }
  });

  it('its records take the place of the row when it can be read again', () => {
    // From above the first ones, from below the last ones. The row is at the top, or below it.
    for (const dir of [1, -1] as const) {
      for (const isTop of [true, false]) {
        const list = broken([2, 9, 2], 1);
        const [first, beside] = dir === 1 ? ['f0/0', 'f0/1'] : ['f2/1', 'f2/0'];
        const there = dir === 1 ? ['f1/0', 'f1/1', 'f1/2'] : ['f1/8', 'f1/7', 'f1/6'];
        list.find(dir === 1 ? TOP : END, dir);
        list.walk(first as string, dir);
        list.joined.moved();
        expect(list.joined.next(beside as string, dir)).toBe('f1/unread');
        list.joined.look(isTop ? 'f1/unread' : 'f0/1', 'f2/0', dir);
        // Once more it fails, also when one looks from the other side: the row is as it was met.
        list.joined.next(isTop ? 'f1/unread' : 'f0/1', isTop ? dir : 1);
        list.world.run();
        expect(list.joined.next('f0/1', 1)).toBe('f1/unread');
        file(list, 1).isUnreadable = false;
        list.joined.moved();
        list.joined.next('f1/unread', dir);
        list.world.run();
        expect(list.joined.has('f1/unread')).toBe(isTop);
        if (isTop) {
          expect(list.joined.next('f1/unread', dir === 1 ? -1 : 1)).toBe(beside);
          list.joined.next('f1/unread', dir); // does anything stand before it?
          list.world.run();
          expect(list.joined.next('f1/unread', dir)).toBe(there[0]);
        }
        expect(list.walk(beside as string, dir).slice(1, 4)).toEqual(there);
        expect(list.joined.has('f1/unread')).toBe(false);
        // Who came from below keeps what stands below.
        expect(list.held).toEqual(dir === -1 && !isTop ? ['f2/0'] : []);
      }
    }
  });

  it('something stands behind the last row above until the first record is certain', () => {
    const list = broken([2, 9, 2], 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    list.joined.look('f0/0', 'f2/1', 1);
    file(list, 1).isUnreadable = false;
    list.joined.moved();
    const seen = [list.joined.next('f0/1', 1)];
    while (list.world.step()) seen.push(list.joined.next('f0/1', 1));
    expect(new Set(seen)).toEqual(new Set(['f1/unread', 'f1/0']));
  });

  it('a row that was met from below is asked for the last records, also by whoever looks from above', () => {
    const list = broken([2, 9, 2], 1);
    list.find(END, -1);
    list.walk('f2/1', -1);
    list.joined.moved();
    list.joined.next('f2/0', -1);
    list.world.run();
    list.joined.look('f0/1', 'f2/0', 1);
    const asked: unknown[] = [];
    source(list, 1).seek = (from, dir) => asked.push([from, dir]);
    list.joined.moved();
    list.joined.next('f0/1', 1);
    expect(asked).toEqual([[END, -1]]);
  });

  it('a row that has left the screen is met anew, from either side', () => {
    const list = broken([2, 9, 2], 1);
    list.find(END, -1);
    list.walk('f2/1', -1);
    file(list, 1).isUnreadable = false;
    list.joined.moved();
    list.joined.look('f0/0', 'f0/1', 1);
    for (let i = 0; i < 2; i++) {
      list.joined.next('f0/1', 1);
      list.world.run();
    }
    expect(list.joined.next('f0/1', 1)).toBe('f1/0');
  });

  it('it has nothing after all', () => {
    const list = broken([2, 0, 2], 1);
    list.find(TOP);
    expect(list.walk('f0/0', 1)).toContain('f1/unread');
    file(list, 1).isUnreadable = false;
    list.joined.moved();
    list.joined.next('f0/1', 1);
    list.world.run();
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('an answer for the side below that comes at once is none for the side above', () => {
    const list = broken([2, 9, 2], 1);
    list.find(END, -1);
    list.walk('f2/1', -1);
    list.joined.moved();
    expect(list.joined.next('f2/0', -1)).toBe('f1/unread');
    list.world.run();
    list.joined.look('f0/1', 'f2/0', 1);
    list.joined.moved();
    source(list, 1).seek = (_from, _dir, found) => found('8');
    source(list, 1).has = () => true;
    source(list, 1).next = () => 'end';
    expect(list.joined.next('f0/1', 1)).toBe('f1/unread');
  });

  it('every file is empty, and one could not be read for a while', () => {
    const list = broken([0, 0, 0], 1);
    expect(list.find(TOP)).toBe('f1/unread');
    list.joined.look('f1/unread', 'f1/unread', 1);
    file(list, 1).isUnreadable = false;
    list.joined.moved();
    list.joined.next('f1/unread', 1);
    list.world.run();
    expect(list.joined.has('f1/unread')).toBe(false);
    expect(list.find(TOP)).toBeNull();
  });

  it('an empty file that fails once when that is known already', () => {
    const list = listOf([0], ([one]) => {
      (one as FakeFile).isKnownEmpty = true;
    });
    expect(list.find(TOP)).toBeNull();
    source(list, 0).ended = { 1: false, [-1]: false }; // it asks the server again
    file(list, 0).isUnreadable = true;
    expect(list.find(END, -1)).toBe('f0/unread');
    list.joined.look('f0/unread', 'f0/unread', -1);
    file(list, 0).isUnreadable = false;
    list.joined.moved();
    list.joined.next('f0/unread', -1);
    list.world.run();
    expect(list.joined.has('f0/unread')).toBe(false);
  });

  it('rows that are here are asked for again too, when what was to renew them has failed', () => {
    const list = listOf([2, 5, 2]);
    list.find(TOP);
    list.walk('f0/0', 1);
    const retried: number[] = [];
    list.files.forEach((_, at) => {
      source(list, at).retry = () => retried.push(at);
    });
    source(list, 1).failure = (dir) => (dir === 1 ? BROKEN : null);
    list.joined.moved();
    expect(retried).toEqual([1]);
  });

  it('a jump into it ends at its row, and tries the file again', () => {
    const list = broken([2, 2, 2], 1);
    expect(list.find({ fraction: 0.5 })).toBe('f1/unread');
    expect(list.find({ fraction: 0.5 }, -1)).toBe('f1/unread');
    expect(list.find({ id: 'f1/unread' })).toBe('f1/unread');
    expect(file(list, 1).seeks).toBe(3);
    // No server knows such an id: it is a jump to the start of the file.
    const asked: unknown[] = [];
    source(list, 1).seek = (from) => asked.push(from);
    list.joined.seek({ id: 'f1/unread' }, 1, () => {});
    expect(asked).toEqual([TOP]);
    Reflect.deleteProperty(source(list, 1), 'seek');
    file(list, 1).isUnreadable = false;
    expect(list.find({ id: 'f1/unread' })).toBe('f1/0');
    list.joined.look('f1/0', 'f1/1', 1);
    expect(list.joined.has('f1/unread')).toBe(false);
  });

  it('after a jump to another file it is tried again', () => {
    const list = broken([2, 2, 2], 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).isUnreadable = false;
    list.find(TOP);
    list.joined.next('f0/1', 1);
    list.world.run();
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('the newest reason', () => {
    const list = broken([2, 2, 2], 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).why = data('The disk is gone.');
    list.joined.moved();
    list.joined.next('f0/1', 1);
    list.world.run();
    expect(list.joined.lines('f1/unread')[0]?.reason).toBe('The disk is gone.');
  });

  it('nothing is asked while the user has stopped the search', () => {
    const list = broken([2, 2, 2], 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    const { seeks } = file(list, 1);
    list.joined.moved();
    source(list, 2).stopSearching();
    expect(list.joined.next('f0/1', 1)).toBe('f1/unread');
    expect(file(list, 1).seeks).toBe(seeks);
    list.joined.moved();
    list.joined.next('f0/1', 1);
    expect(file(list, 1).seeks).toBe(seeks + 1);
  });

  it('a view that has gone is no fault: it is passed over until there is another one', () => {
    const list = broken([2, 2, 2], 1);
    const gone = file(list, 1);
    gone.why = null;
    list.find(TOP);
    expect(list.walk('f0/0', 1)).toEqual(['f0/0', 'f0/1', 'f2/0', 'f2/1']);
    expect(list.joined.has('f1/unread')).toBe(false);
    expect(list.find({ fraction: 0.5 })).toBe('f2/0');
    gone.isUnreadable = false;
    gone.close();
    gone.open();
    list.world.run();
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('when all views have gone nobody is told that there is nothing', () => {
    const list = broken([2, 2], 0, 1);
    for (const one of list.files) one.why = null;
    expect(list.find(TOP)).toBeUndefined();
    expect(list.joined.seeking).toBe(false);
    expect(list.joined.isEmpty).toBe(false);
  });
});

describe('a file that can be read only in part', () => {
  const partly = (counts: number[], from: number, ...which: number[]) =>
    listOf(counts, (files) => {
      for (const at of which) (files[at] as FakeFile).brokenFrom = from;
    });

  it('what is there, a row that says why there is no more, and the next file', () => {
    for (const [counts, at] of [
      [[4, 9, 4], 1],
      [[9, 4], 0],
      [[4, 9], 1],
    ] as const) {
      const list = partly([...counts], 6, at);
      const expected = list.files.flatMap(({ key, keys }, i) =>
        i === at ? [...keys.slice(0, 6), `${key}/below`] : keys,
      );
      list.find(TOP);
      expect(list.walk('f0/0', 1)).toEqual(expected);
      expect(list.walk(expected.at(-1) as string, -1)).toEqual(expected.toReversed());
      const gap = `f${at}/below`;
      const [line] = list.joined.lines(gap);
      expect(line).toMatchObject({ id: gap, kind: 'waiting', reason: BROKEN });
      expect(list.joined.lines(gap)).toBe(list.joined.lines(gap));
      expect(list.joined.has(gap)).toBe(true);
      expect(list.joined.has(`f${at}/above`)).toBe(false);
      expect(list.joined.record(gap)).toBeNull();
      expect(list.joined.isFirstRecord(gap)).toBe(false);
      expect(list.joined.digits(new Set([gap]))).toBe(3);
      expect(() => list.joined.draw(line as never)).toThrow('for the host');
      const lines = list.joined.lines(gap);
      expect(list.joined.next(`f${at}/5`, 1)).toBe(gap);
      expect(list.joined.lines(gap)).toBe(lines);
    }
  });

  it('its row has the newest reason', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).why = data('The disk is gone.');
    expect(list.joined.next('f1/5', 1)).toBe('f1/below');
    expect(list.joined.lines('f1/below')[0]?.reason).toBe('The disk is gone.');
  });

  it('its row goes with its view', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).brokenFrom = Infinity;
    file(list, 1).close();
    file(list, 1).open();
    list.world.run();
    expect(list.find({ id: 'f1/5' })).toBe('f1/5');
    expect(list.joined.has('f1/below')).toBe(false);
  });

  it('its row goes when the records before it are no longer here', () => {
    const list = listOf([4, 60, 4]);
    list.find({ id: 'f1/0' });
    file(list, 1).failsBeside = 1;
    list.joined.next('f1/2', 1);
    list.world.run();
    expect(list.joined.next('f1/2', 1)).toBe('f1/below');
    expect(list.find({ fraction: 0.5 })).toBe('f1/30');
    expect(list.joined.has('f1/below')).toBe(false);
  });

  it('from below its end is not there, and a row says so', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(END, -1);
    const up = ['f2/3', 'f2/2', 'f2/1', 'f2/0', 'f1/unread', 'f0/3', 'f0/2', 'f0/1', 'f0/0'];
    expect(list.walk('f2/3', -1)).toEqual(up);
    // From above one sees what can be read, as soon as it is here, and from then on from below too.
    expect(list.joined.next('f0/3', 1)).toBe('f1/unread');
    list.world.run();
    const down = list.walk('f0/0', 1);
    expect(down.slice(4, 11)).toEqual(['f1/0', 'f1/1', 'f1/2', 'f1/3', 'f1/4', 'f1/5', 'f1/below']);
    expect(list.walk('f2/3', -1)).toEqual(down.toReversed());
  });

  it('all can be asked again at once', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    expect(source(list, 1).failure(1)).toBe(BROKEN);
    expect(list.joined.failure()).toBeNull();
    list.joined.retry();
    expect(source(list, 1).failure(1)).toBeNull();
  });

  it('two side by side', () => {
    const list = partly([4, 9, 9, 4], 6, 1, 2);
    list.find(TOP);
    const walked = list.walk('f0/0', 1);
    expect(walked.slice(9, 12)).toEqual(['f1/5', 'f1/below', 'f2/0']);
    expect(walked.slice(17, 19)).toEqual(['f2/below', 'f3/0']);
    expect(list.walk('f3/3', -1)).toEqual(walked.toReversed());
  });

  it('it is asked again when the user moves, and its row stays meanwhile', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    list.world.run();
    list.joined.next('f1/5', 1);
    expect(list.world.tasks).toHaveLength(0);
    list.joined.moved();
    expect(list.joined.next('f1/5', 1)).toBe('f1/below');
    expect(list.world.tasks).toHaveLength(1);
    list.world.run();
    expect(list.joined.next('f1/5', 1)).toBe('f1/below');
    expect(list.world.tasks).toHaveLength(0);
    file(list, 1).brokenFrom = Infinity;
    list.joined.moved();
    list.joined.next('f1/5', 1);
    list.world.run();
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('from below it is asked again too', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    expect(list.joined.next('f2/0', -1)).toBe('f1/below');
    file(list, 1).brokenFrom = Infinity;
    list.joined.moved();
    expect(list.joined.next('f2/0', -1)).toBe('f1/below');
    list.world.run();
    expect(list.walk('f2/0', -1)).toEqual(keysOf(list.files).toReversed().slice(3));
  });

  it('what stands behind the row stays drawn, and the place waits until it is asked again', () => {
    for (const way of [1, -1] as const) {
      const list = listOf([4, 60, 4]);
      list.find({ id: way === 1 ? 'f1/0' : 'f1/59' }, way);
      file(list, 1).failsBeside = 1;
      const [inside, row] = way === 1 ? ['f1/2', 'f1/below'] : ['f1/57', 'f1/above'];
      list.joined.next(inside, way);
      list.world.run();
      expect(list.joined.next(inside, way)).toBe(row);
      for (let i = 0; i < 4; i++) {
        list.joined.next(row, way); // the file behind is opened
        list.world.run();
      }
      const behind = way === 1 ? 'f2/0' : 'f0/3';
      expect(list.joined.next(row, way)).toBe(behind);
      expect(list.joined.waits(row, way)).toBe(false);
      list.joined.moved();
      expect(list.joined.next(inside, way)).toBe(row);
      expect(list.joined.next(row, way)).toBe(behind);
      expect(list.joined.waits(row, way)).toBe(true);
      expect(list.joined.waits(row, way === 1 ? -1 : 1)).toBe(false);
      expect(list.joined.waits(inside, way)).toBe(false);
      list.world.run();
      expect(list.walk(inside, way).slice(1, 3)).toEqual(way === 1 ? ['f1/3', 'f1/4'] : ['f1/56', 'f1/55']);
      // Who came from below keeps the record below the row.
      expect(list.held).toEqual(way === 1 ? [] : ['f1/57']);
    }
  });

  it('met from above, the first records take the place of the row above a gap', () => {
    const list = listOf([4, 60, 4]);
    list.find({ id: 'f1/59' }, -1);
    file(list, 1).failsBeside = 1;
    list.joined.next('f1/57', -1);
    list.world.run();
    expect(list.joined.next('f1/57', -1)).toBe('f1/above');
    for (let i = 0; i < 4; i++) {
      list.joined.next('f1/above', -1);
      list.world.run();
    }
    list.joined.look('f0/2', 'f0/3', 1); // the row has left the screen
    expect(list.joined.next('f0/3', 1)).toBe('f1/above');
    list.joined.look('f0/3', 'f1/58', 1);
    list.joined.moved();
    const seen = [list.joined.next('f0/3', 1)];
    const behind = [list.joined.next('f1/above', 1)];
    while (list.world.step()) {
      list.joined.look('f0/3', 'f1/58', 1); // a frame
      const next = list.joined.next('f0/3', 1);
      seen.push(next);
      // Until the first records have taken the place of the last ones here.
      if (next === 'f1/above' && list.joined.has('f1/57')) behind.push(list.joined.next(next, 1));
    }
    expect(new Set(seen)).toEqual(new Set(['f1/above', 'f1/0']));
    expect(behind).not.toContain('pending');
    expect(list.held).toEqual([]);
  });

  it('met from below, the last records take the place of the row', () => {
    for (const isTop of [true, false]) {
      const list = partly([4, 20, 4], 6, 1);
      list.find(TOP);
      list.walk('f0/0', 1);
      list.joined.look('f2/0', 'f2/3', -1);
      expect(list.joined.next('f2/0', -1)).toBe('f1/below');
      list.joined.look(isTop ? 'f1/below' : 'f1/5', 'f2/1', -1);
      file(list, 1).why = data('The disk is gone.');
      list.joined.moved();
      expect(list.joined.next('f1/5', 1)).toBe('f1/below');
      list.world.run();
      expect(list.joined.next('f1/5', 1)).toBe('f1/below');
      expect(list.joined.lines('f1/below')[0]?.reason).toBe('The disk is gone.');
      file(list, 1).brokenFrom = Infinity;
      list.joined.moved();
      expect(list.joined.next('f1/5', 1)).toBe('f1/below');
      expect(list.joined.waits('f1/below', -1)).toBe(true);
      expect(list.joined.next('f1/below', 1)).toBe('f2/0');
      list.world.run();
      expect(list.held).toEqual(isTop ? [] : ['f2/0']);
      if (isTop) expect(list.joined.next('f1/below', 1)).toBe('f2/0');
      expect(list.walk(isTop ? 'f1/below' : 'f2/0', -1).slice(1, 4)).toEqual(['f1/19', 'f1/18', 'f1/17']);
    }
  });

  it('a row at the top stays when the rest is read, and the rest follows it', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).brokenFrom = Infinity;
    list.joined.look('f1/below', 'f1/below', 1);
    list.joined.moved();
    list.joined.next('f1/below', 1);
    list.world.run();
    expect(list.joined.has('f1/below')).toBe(true);
    expect(list.joined.next('f1/below', -1)).toBe('f1/5');
    expect(list.walk('f1/below', 1).slice(0, 4)).toEqual(['f1/below', 'f1/6', 'f1/7', 'f1/8']);
    list.joined.look('f1/6', 'f1/8', 1);
    expect(list.joined.has('f1/below')).toBe(false);
    expect(list.joined.next('f1/below', 1)).toBe('pending');
    expect(list.joined.lines('f1/below')).toEqual([]);
  });

  it('the source is told of the record before the row', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    list.joined.look('f0/3', 'f1/below', 1);
    expect(source(list, 1).looks.at(-1)).toEqual(['0', '5', 1]);
    list.joined.look('f0/3', 'f2/1', 1);
    expect(source(list, 1).looks.at(-1)).toEqual(['0', '5', 1]);
    list.joined.look('f1/below', 'f2/1', 1);
    expect(source(list, 1).looks.at(-1)).toEqual(['5', '5', 1]);
  });

  it('its row stands where records are missing in a list that counts lines', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    const { rows, isWhole } = list.joined.listed();
    expect(isWhole).toBe(false);
    expect(rows.slice(8, 13)).toEqual(['f1/4', 'f1/5', 'f1/below', 'f2/0', 'f2/1']);
    expect(list.joined.size('f1/below')).toBe(1);
    // A file of which nothing can be read has one row.
    const other = listOf([2, 3, 2], ([, file]) => {
      (file as FakeFile).isUnreadable = true;
    });
    other.find(TOP);
    other.walk('f0/0', 1);
    expect(other.joined.listed()).toEqual({
      rows: ['f0/0', 'f0/1', 'f1/unread', 'f2/0', 'f2/1'],
      isWhole: false,
      isComing: false,
    });
    expect(other.joined.size('f1/unread')).toBe(1);
  });

  it('its row stands for all that is missing, on the scrollbar too', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    const keys = list.walk('f0/0', 1);
    const places = keys.flatMap((key) => [0, 1].map((share) => list.joined.fraction(key, share)));
    expect(places).toEqual(places.toSorted((a, b) => a - b));
    expect(list.joined.fraction('f1/below', 0)).toBeCloseTo((1 + 6 / 9) / 3);
    expect(list.joined.fraction('f1/below', 1)).toBeCloseTo(2 / 3);
    // One that is not there any more, at either end.
    expect(list.joined.fraction('f1/above', 0)).toBeCloseTo(1 / 3);
    expect(list.joined.fraction('f2/below', 0)).toBe(1);
  });

  it('a list that is made anew finds the place of the row', () => {
    const list = partly([4, 9, 4], 6, 1);
    expect(list.find({ id: 'f1/above' })).toBe('f1/0');
    list.walk('f1/0', 1);
    expect(list.find({ id: 'f1/below' })).toBe('f1/5');
  });

  it('a file that is read again is asked at once', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).brokenFrom = Infinity;
    file(list, 1).become(9);
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
    file(list, 1).isUnreadable = true;
    file(list, 1).become(9);
    expect(list.walk('f0/0', 1)).toHaveLength(9);
    file(list, 1).isUnreadable = false;
    file(list, 1).become(9);
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('when the far end cannot be read, the records of the near one stay, and a row stands behind them', () => {
    for (const dir of [1, -1] as const) {
      const list = listOf([2, 20, 2]);
      // The records at one end of the file are here. Then it is replaced, and nothing more is read of it.
      const [near, first, far, back] = dir === 1 ? [TOP, 'f0/0', END, 'f2/1'] : [END, 'f2/1', TOP, 'f0/0'];
      list.find(near as typeof TOP, dir);
      const seen: string[] = [first as string];
      while (!seen.at(-1)?.startsWith('f1')) {
        const next = list.joined.next(seen.at(-1) as string, dir);
        if (next === 'pending') list.world.run();
        else seen.push(next);
      }
      list.world.run();
      file(list, 1).isUnreadable = true;
      expect(list.find(far as typeof TOP, dir === 1 ? -1 : 1)).toBe(back);
      const up = list.walk(back as string, dir === 1 ? -1 : 1);
      const row = dir === 1 ? 'f1/below' : 'f1/above';
      expect(up).toContain(row);
      expect(up.filter((key) => key.startsWith('f1')).length).toBeGreaterThan(3);
      expect(up.at(-1)).toBe(first);
      // The way back is the same one.
      expect(list.walk(first as string, dir)).toEqual(up.toReversed());
      expect(list.joined.lines(row)[0]).toMatchObject({ reason: BROKEN });
      // It can be read again: all of it is there, from both sides.
      file(list, 1).isUnreadable = false;
      list.joined.moved();
      list.world.run();
      list.joined.look(first as string, first as string, dir);
      const all = keysOf(list.files);
      const isDown = dir === -1;
      list.walk(back as string, isDown ? 1 : -1);
      list.joined.look(back as string, back as string, isDown ? 1 : -1);
      list.joined.changed();
      expect(list.walk('f0/0', 1)).toEqual(all);
      expect(list.walk('f2/1', -1)).toEqual(all.toReversed());
    }
  });

  /** The first records of the middle file are here, and the end of it is not known. */
  const begun = (count = 20) => {
    const list = listOf([2, count, 2]);
    list.find({ id: 'f1/0' });
    expect(list.joined.next('f1/0', -1)).toBe('pending');
    list.world.run();
    list.joined.next('f1/0', -1);
    list.world.run();
    return list;
  };

  it('a jump beyond the records that are here ends behind the last of them, and is told', () => {
    const list = begun();
    file(list, 1).isUnreadable = true;
    expect(list.find({ fraction: 0.6 })).toBe('f1/below');
    expect(list.told).toEqual([BROKEN]);
    expect(list.joined.has('f1/2')).toBe(true);
    expect(list.joined.next('f1/below', -1)).toMatch(/^f1\/\d+$/);
  });

  it('only a jump is told, and not what is read ahead', () => {
    const list = listOf([2, 2, 2], (files) => {
      (files[1] as FakeFile).isUnreadable = true;
    });
    list.find(TOP);
    list.walk('f0/0', 1);
    expect(list.told).toEqual([]);
    expect(list.find({ id: 'f1/0' })).toBe('f1/unread');
    expect(list.told).toEqual([BROKEN]);
  });

  it('when all its records are here no row stands behind the last one', () => {
    const list = begun(3);
    list.joined.next('f1/2', 1);
    list.world.run();
    expect(source(list, 1).next('f1/2'.slice(3), 1)).toBe('end');
    file(list, 1).isUnreadable = true;
    expect(list.find({ fraction: 0.5 })).toBe('f1/unread');
    expect(list.joined.lines('f1/unread')[0]).toMatchObject({ reason: BROKEN });
  });

  it('it is not taken for one with nothing, also when its view is closed', () => {
    const list = begun();
    const middle = file(list, 1);
    const { ids } = middle;
    // For a while it has nothing, and nobody is told that it is another file.
    middle.ids = [];
    source(list, 1).here = [0, 0];
    list.find(END, -1);
    expect(list.walk('f2/1', -1)).toEqual(['f2/1', 'f2/0', 'f0/1', 'f0/0']);
    middle.ids = ids;
    source(list, 1).here = [0, 3];
    source(list, 1).ended = { 1: false, [-1]: true };
    middle.isUnreadable = true;
    list.joined.changed();
    expect(list.walk('f2/1', -1)).toContain('f1/below');
    middle.isUnreadable = false;
    middle.close();
    expect(list.joined.next('f2/0', -1)).toBe('pending');
    list.world.run();
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('the row for the whole file becomes the one behind its records under the user', () => {
    const list = listOf([2, 20, 2], (files) => {
      (files[1] as FakeFile).brokenFrom = 6;
    });
    const { joined, world } = list;
    list.find(END, -1);
    while (joined.next('f2/0', -1) === 'pending') world.run();
    expect(joined.next('f2/0', -1)).toBe('f1/unread');
    joined.look('f1/unread', 'f2/1', -1);
    // Its first records come, and once more its end does not.
    list.find({ id: 'f1/0' });
    joined.next('f1/0', -1);
    world.run();
    joined.next('f1/0', -1);
    joined.moved();
    joined.next('f1/unread', -1);
    world.run();
    joined.next('f1/unread', -1);
    world.run();
    // One row, under both names, with the records above it.
    expect(joined.has('f1/unread')).toBe(true);
    expect(joined.has('f1/below')).toBe(true);
    expect(joined.lines('f1/unread')).toBe(joined.lines('f1/below'));
    expect(joined.next('f1/unread', -1)).toMatch(/^f1\/\d+$/);
    // It is the first one on the screen, and stays there when the rest is read.
    joined.look('f1/unread', 'f2/1', 1);
    file(list, 1).brokenFrom = Number.POSITIVE_INFINITY;
    joined.moved();
    const last = (joined.next('f1/unread', -1) as string).slice(3);
    source(list, 1).next(last, 1);
    world.run();
    expect(joined.has('f1/unread')).toBe(true);
  });

  it('a search into the part that fails ends at the row that says why', () => {
    const list = partly([4, 9, 4], 6, 1);
    list.find(TOP);
    const walked = list.walk('f0/0', 1);
    expect(list.find({ fraction: 0.65 })).toBe('f1/below');
    expect(list.walk('f0/0', 1)).toEqual(walked);
    expect(list.walk('f2/3', -1)).toEqual(walked.toReversed());
  });
});

describe('a closed file in which nothing was found gets a match', () => {
  const start = () => {
    const list = listOf([1, 0, 1]);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).close();
    expect(list.joined.next('f0/0', 1)).toBe('f2/0');
    return { list, middle: file(list, 1) };
  };
  const all = ['f0/0', 'f1/0', 'f2/0'];

  it('by an edit that leaves its size', () => {
    const { list, middle } = start();
    middle.become(1);
    expect(list.walk('f0/0', 1)).toEqual(all);
  });

  it('it is counted again meanwhile, or was known to be empty', () => {
    for (const field of ['isCounting', 'isEmpty'] as const) {
      const { list, middle } = start();
      middle.ids = ['0'];
      middle[field] = true;
      list.joined.changed();
      middle[field] = false;
      list.joined.changed();
      expect(list.walk('f0/0', 1)).toEqual(all);
    }
  });

  it('while the search that finds nothing is on its way', () => {
    for (const way of ['border', 'jump']) {
      const list = listOf([1, 0, 1]);
      const middle = file(list, 1);
      list.find(TOP);
      list.joined.next('f0/0', 1);
      middle.open();
      list.world.run();
      if (way === 'jump') list.joined.seekFile(1, () => {});
      else list.joined.next('f0/0', 1);
      expect(source(list, 1).seeking).toBe(true);
      middle.reading = 'another';
      list.world.run();
      middle.ids = ['0'];
      middle.close();
      expect(list.walk('f0/0', 1)).toEqual(all);
    }
  });
});

describe('a file that cannot be opened', () => {
  const refused = (counts: number[], at: number) =>
    listOf(counts, (files) => {
      (files[at] as FakeFile).isRefused = true;
    });

  it('one row says why, and the others are there', () => {
    const list = refused([2, 5, 2], 1);
    list.find(TOP);
    expect(list.walk('f0/0', 1)).toEqual(['f0/0', 'f0/1', 'f1/', 'f2/0', 'f2/1']);
    const [line] = list.joined.lines('f1/');
    expect(line).toMatchObject({ id: 'f1/', kind: 'waiting', reason: 'gone' });
    expect(list.joined.lines('f1/')).toBe(list.joined.lines('f1/'));
    expect(list.joined.record('f1/')).toBeNull();
    file(list, 1).failed = data('locked');
    expect(list.joined.lines('f1/')[0]?.reason).toBe('locked');
  });

  it('its view is opened after all', () => {
    const list = refused([2, 2], 1);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).isRefused = false;
    file(list, 1).open();
    list.world.run();
    expect(list.walk('f0/0', 1)).toEqual(['f0/0', 'f0/1', 'f1/0', 'f1/1']);
  });

  it('alone', () => {
    const list = refused([3], 0);
    expect(list.find(TOP)).toBe('f0/');
    expect(list.walk('f0/', 1)).toEqual(['f0/']);
    expect(list.joined.isEmpty).toBe(false);
  });

  it('the host draws its row', () => {
    const list = refused([3], 0);
    list.find(TOP);
    expect(() => list.joined.draw(list.joined.lines('f0/')[0] as never)).toThrow('for the host');
  });
});

describe('jumps', () => {
  it('a jump goes before a look ahead', () => {
    const list = listOf([3, 3, 3]);
    list.find(TOP);
    list.joined.look('f0/0', 'f0/2', 1); // asks for the views of the others
    let found: string | null | undefined;
    list.joined.seek(END, -1, (key) => {
      found = key;
    });
    while (found === undefined && list.world.step()) list.joined.look('f0/0', 'f0/2', 1);
    expect(found).toBe('f2/2');
  });

  it('a new search is not taken for a failed one when the old one is stopped', () => {
    const list = listOf([3, 3]);
    list.find(TOP);
    list.walk('f0/0', 1);
    // As the scroller does: a search that is no longer there has failed.
    const seen: boolean[] = [];
    for (const one of list.files) {
      one.tell = () => {
        list.joined.changed();
        seen.push(list.joined.seeking);
      };
    }
    let found: string | null = '';
    list.joined.seek(TOP, 1, () => {
      found = 'the old one';
    });
    list.joined.seek(END, -1, (key) => {
      found = key;
    });
    expect(seen).toEqual([true]);
    list.world.run();
    expect(found).toBe('f1/2');
  });

  it('to a record of a file', () => {
    const list = listOf([3, 3]);
    expect(list.find({ id: 'f1/1' })).toBe('f1/1');
    expect(list.joined.placeOf('f1/1')).toBe(1);
    expect(list.joined.placeOf('f9/1')).toBe(-1);
    expect(() => list.joined.seek({ id: 'f9/1' }, 1, () => {})).toThrow('not in the list');
    expect(() => list.joined.seek({ id: '1' }, 1, () => {})).toThrow('not in the list');
    expect(() => list.joined.seek({ number: 1 }, 1, () => {})).toThrow('one file');
  });

  it('to the start of a file, and behind the last one', () => {
    const list = listOf([3, 0, 3]);
    const go = (at: number) => {
      let found: string | null | undefined;
      list.joined.seekFile(at, (key) => {
        found = key;
      });
      list.world.run();
      return found;
    };
    expect(go(2)).toBe('f2/0');
    expect(go(1)).toBe('f2/0');
    expect(go(3)).toBe('f2/2');
  });

  it('a search that is stopped finds nothing any more', () => {
    const list = listOf([3]);
    let calls = 0;
    list.joined.seek(TOP, 1, () => {
      calls += 1;
    });
    expect(list.joined.seeking).toBe(true);
    list.world.step(); // the view
    expect(source(list, 0).seeking).toBe(true);
    list.joined.stopSeek();
    expect(list.joined.seeking).toBe(false);
    expect(source(list, 0).seeking).toBe(false);
    list.world.run();
    expect(calls).toBe(0);
  });

  it('a late answer to an old search counts for nothing', () => {
    const list = listOf([3, 3]);
    list.find(TOP);
    const late: ((id: string | null) => void)[] = [];
    const slow = source(list, 0);
    const seek = slow.seek.bind(slow);
    slow.seek = (from, dir, found) => {
      late.push(found);
      seek(from, dir, () => {});
    };
    const found: (string | null)[] = [];
    list.joined.seek(TOP, 1, (key) => found.push(key));
    list.joined.seek(END, -1, (key) => found.push(key));
    for (const answer of late) answer('0');
    list.world.run();
    expect(found).toEqual(['f1/2']);
  });

  it('of two answers to one search only the first counts', () => {
    for (const isAtOnce of [true, false]) {
      const list = listOf([0, 2, 2], (files) => {
        for (const one of files) one.open();
      });
      list.world.run();
      const first = source(list, 0);
      const answers: (() => void)[] = [];
      first.seek = (_from, _dir, found) => {
        if (isAtOnce) found(null);
        else answers.push(() => found(null));
        answers.push(() => found(null));
      };
      const found: (string | null)[] = [];
      list.joined.seek(TOP, 1, (key) => found.push(key));
      for (const answer of answers) answer();
      list.world.run();
      expect(found).toEqual(['f1/0']);
      expect(file(list, 1).seeks).toBe(1);
    }
  });

  it('nor does one to an old look ahead', () => {
    const list = listOf([3, 3]);
    list.find(TOP);
    list.joined.next('f0/2', 1);
    file(list, 1).open();
    list.world.run();
    const next = source(list, 1);
    const late: ((id: string | null) => void)[] = [];
    next.seek = (_from, _dir, found) => late.push(found);
    list.joined.look('f0/0', 'f0/2', 1);
    list.joined.seek(END, -1, () => {}); // in the same file
    expect(late).toHaveLength(2);
    late[1]?.('2');
    late[0]?.(null);
    Reflect.deleteProperty(next, 'seek');
    expect(list.joined.next('f0/2', 1)).toBe('pending'); // and not the end
    expect(list.find({ id: 'f0/0' })).toBe('f0/0');
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('a jump into a file in which nothing was found opens it again', () => {
    const list = listOf([1, 0, 1]);
    list.find(TOP);
    list.walk('f0/0', 1);
    file(list, 1).close();
    list.joined.seekFile(1, () => {});
    list.world.run();
    expect(file(list, 1).opened).toBe(2);
    list.joined.seekFile(0, () => {});
    list.world.run();
    expect(file(list, 1).opened).toBe(2);
  });

  it('the view of the file is closed while it is searched', () => {
    const list = listOf([3]);
    let found: string | null | undefined;
    list.joined.seek(TOP, 1, (key) => {
      found = key;
    });
    list.world.step();
    file(list, 0).close();
    list.world.run();
    expect(found).toBe('f0/0');
    expect(file(list, 0).opened).toBe(2);
  });
});

describe('the user stops the search', () => {
  it('its file is not passed over afterwards, and nothing else is looked for', () => {
    const list = listOf([2, 2, 2]);
    list.find(TOP);
    list.joined.look('f0/0', 'f0/1', 1);
    list.world.step();
    list.world.step(); // the views are open
    list.joined.look('f0/0', 'f0/1', 1);
    expect(source(list, 1).seeking).toBe(true);
    list.world.pick = (below) => below - 1; // the third file answers, and the second does not yet
    list.world.step();
    list.joined.look('f0/0', 'f0/1', 1);
    list.world.step();
    source(list, 1).stopSearching();
    const seeks = () => list.files.map((one) => one.seeks);
    const before = seeks();
    expect(list.joined.stopped).toBe(true);
    expect(list.joined.note).toBe('');
    expect(list.joined.next('f0/1', 1)).toBe('pending');
    list.joined.look('f0/0', 'f0/1', 1);
    list.world.run();
    expect(seeks()).toEqual(before);
    list.joined.moved();
    list.joined.changed();
    expect(list.joined.next('f0/1', 1)).toBe('pending');
    expect(list.walk('f0/0', 1)).toEqual(keysOf(list.files));
  });

  it('no view is opened then', () => {
    const list = listOf([2, 2]);
    list.find(TOP);
    expect(list.joined.next('f0/1', 1)).toBe('pending'); // is there more in the first file?
    list.world.run();
    source(list, 0).stopSearching();
    expect(list.joined.next('f0/1', 1)).toBe('pending');
    list.world.run();
    expect(opened(list)).toEqual([0]);
  });

  it('a stopped jump is over, and the next one takes everything up', () => {
    const list = listOf([2, 2]);
    list.find(TOP);
    list.joined.seek(END, -1, () => {});
    list.world.step();
    source(list, 1).stopSearching();
    expect(list.joined.seeking).toBe(false);
    expect(list.joined.stopped).toBe(true);
    expect(list.find(TOP)).toBe('f0/0');
    expect(list.joined.stopped).toBe(false);
  });
});

describe('the thumb', () => {
  it('is over the bytes of all files, and never goes back', () => {
    const list = listOf([4, 4, 4], (files) => {
      for (const [at, bytes] of [1_000, 1_000_000_000, 0].entries()) (files[at] as FakeFile).bytes = bytes;
    });
    list.find(TOP);
    const places = list
      .walk('f0/0', 1)
      .flatMap((key) => [0, 0.5, 1].map((s) => list.joined.fraction(key, s)));
    expect(places).toEqual(places.toSorted((a, b) => a - b));
    expect(places[0]).toBe(0);
    expect(places.at(-1)).toBe(1);
    expect(list.joined.fraction('f1/2', 0)).toBeCloseTo(0.5, 5);
    expect(list.joined.fraction('f9/0', 0)).toBe(0);
    expect(list.find({ fraction: 0.5 })).toBe('f1/1');
  });

  it('files without a byte', () => {
    const list = listOf([1, 1], (files) => {
      for (const one of files) one.bytes = 0;
    });
    expect(list.find(TOP)).toBe('f0/0');
    expect(list.find(END, -1)).toBe('f1/0');
    expect(list.joined.fraction('f1/0', 0)).toBe(0.5);
  });

  it('follows a file that grows', () => {
    const list = listOf([4, 4]);
    list.find(TOP);
    list.walk('f0/0', 1);
    expect(list.joined.fraction('f1/0', 0)).toBe(0.5);
    file(list, 0).bytes = 300;
    list.joined.changed();
    expect(list.joined.fraction('f1/0', 0)).toBe(0.75);
  });
});

it('a file grows: its new records stand before the next file', () => {
  const list = listOf([2, 2]);
  list.find(TOP);
  list.walk('f0/0', 1);
  list.walk('f1/1', -1);
  file(list, 0).ids.push('2', '3');
  source(list, 0).grown();
  expect(list.joined.has('f1/0')).toBe(true);
  expect(list.walk('f1/1', -1)).toEqual(['f1/1', 'f1/0', 'f0/3', 'f0/2', 'f0/1', 'f0/0']);
});

it('what is said of all files together', () => {
  const list = listOf([2, 12]);
  list.joined.seek(TOP, 1, () => {});
  expect(list.joined.note).toBe(records.searching);
  list.world.run();
  list.walk('f0/0', 1);
  expect(list.joined.isPartly).toBe(false);
  source(list, 1).isPartly = true;
  expect(list.joined.isPartly).toBe(true);
  source(list, 0).note = data('one');
  source(list, 1).note = data('two');
  expect(list.joined.note).toBe('one');
  list.joined.seek(END, -1, () => {});
  expect(list.joined.note).toBe('two'); // that of the one that is waited for
  list.joined.stopSeek();
  expect(list.joined.note).toBe('one');
  source(list, 1).seek(TOP, 1, () => {});
  expect(list.joined.note).toBe('two');
  source(list, 0).seek(TOP, 1, () => {});
  expect(list.joined.note).toBe('one');
  list.joined.seek(END, -1, () => {});
  expect(list.joined.note).toBe('two');
});

it('the numbers never need less room than before', () => {
  const list = listOf([1, 1]);
  file(list, 0).ids = ['12345'];
  list.find(TOP);
  list.walk('f0/12345', 1);
  expect(list.joined.digits(new Set(['f1/0']))).toBe(3);
  expect(list.joined.digits(new Set(['f0/12345', 'f1/0']))).toBe(5);
  expect(list.joined.digits(new Set(['f1/0']))).toBe(5);
});

describe('the place stays when the files in view change', () => {
  /** The list with other files, from the record at the top on, as the data view will make it. */
  function change({ files, world }: List, top: string, now: FakeFile[]): string | null | undefined {
    const joined = new Joined(now, { changed: () => {}, length: () => null, draw: () => null as never });
    for (const one of files) one.tell = () => joined.changed();
    let found: string | null | undefined;
    const take = (key: string | null) => {
      found = key;
    };
    if (joined.placeOf(top) >= 0) joined.seek({ id: top }, 1, take);
    else {
      const keys = (list: FakeFile[]) => list.map(({ key }) => key);
      joined.seekFile(placeBehind(splitKey(top).file, keys(files), keys(now)), take);
    }
    world.run();
    return found;
  }
  const start = () => {
    const list = listOf([2, 3, 2, 4]);
    list.find(TOP);
    list.walk('f0/0', 1);
    return { list, files: list.files as [FakeFile, FakeFile, FakeFile, FakeFile] };
  };

  it('files above it are taken out, or stand in another order', () => {
    const { list, files } = start();
    const [a, b, c, d] = files;
    expect(change(list, 'f2/1', [c, d])).toBe('f2/1');
    expect(change(list, 'f2/1', [d, c, b, a])).toBe('f2/1');
  });

  it('its file is taken out', () => {
    const { list, files } = start();
    const [a, b, c, d] = files;
    expect(change(list, 'f1/2', [a, c, d])).toBe('f2/0');
    expect(change(list, 'f1/2', [a, d])).toBe('f3/0');
    expect(change(list, 'f3/2', [a, b])).toBe('f1/2');
  });
});
