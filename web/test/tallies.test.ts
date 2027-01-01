// What the page asks of `tally.open`, and what it says of the counts that come.
import { beforeEach, describe, expect, it } from 'vitest';
import { TALLY_FILES_MAX } from '../src/limits.ts';
import type { FileCount, FileId } from '../src/protocol/index.ts';
import { type Countable, KEPT_FILTERS, Tallies, type TallyHost } from '../src/tallies.ts';

const file = (id: FileId, more: Partial<Countable> = {}): Countable => ({
  ...{ id, rev: 0, reading: '' },
  ...more,
});
const count = (id: FileId, matched: number, more: Partial<FileCount> = {}): FileCount => ({
  ...{ file: id, rev: 0, matched, bytes: matched * 10, checked: 100, done: true },
  ...more,
});

/** The server, as far as it numbers the tallies. It answers when the test says so. */
class Host implements TallyHost {
  readonly asked: FileId[][] = [];
  readonly closed: number[] = [];
  readonly #answers: ((tally: number | null) => void)[] = [];
  changes = 0;

  open(files: readonly FileId[]): Promise<number | null> {
    this.asked.push([...files]);
    return new Promise((resolve) => this.#answers.push(resolve));
  }
  close(tally: number): void {
    this.closed.push(tally);
  }
  changed(): void {
    this.changes += 1;
  }
  /** The first request has the number 1. */
  async answer(at: number, tally: number | null = at): Promise<void> {
    this.#answers[at - 1]?.(tally);
    await new Promise((resolve) => setTimeout(resolve));
  }
}

const THREE = [file(1), file(2), file(3)];
let host: Host;
let tallies: Tallies;

beforeEach(() => {
  host = new Host();
  tallies = new Tallies(host);
});

/** `look`, and the answer to its request. */
async function begin(key: string, files: readonly Countable[], inView: readonly FileId[]): Promise<void> {
  tallies.look(key, files, inView);
  await host.answer(host.asked.length);
}
const tell = (tally: number, ...counts: FileCount[]) => tallies.told({ tally, counts, done: false });

describe('what a file says', () => {
  it('nothing while nothing narrows the list', () => {
    tallies.look(null, THREE, [1]);
    expect(host.asked).toEqual([]);
    expect([tallies.of(1), tallies.all]).toEqual([null, null]);
  });

  it('counting, with what was found so far, then its matches and their size', async () => {
    await begin('a', THREE, [1]);
    expect(tallies.of(1)).toEqual({ is: 'counting', matched: 0 });
    tell(1, count(1, 4, { done: false }));
    expect(tallies.of(1)).toEqual({ is: 'counting', matched: 4 });
    tell(1, count(1, 7));
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 7, bytes: 70 });
    expect(tallies.of(9)).toBeNull();
    expect(host.changes).toBeGreaterThan(1);
  });

  it('that it cannot be counted', async () => {
    await begin('a', [file(1, { rev: 5 })], [1]);
    // The program says 0 for the change state then.
    tell(1, count(1, 0, { failed: true }));
    expect(tallies.of(1)).toEqual({ is: 'failed' });
  });
});

describe('all files has the sums', () => {
  it('until all are known it is counting', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 5), count(2, 6));
    expect(tallies.all).toEqual({ is: 'counting', matched: 11 });
    tell(1, count(3, 0));
    expect(tallies.all).toEqual({ is: 'known', matched: 11, bytes: 110 });
  });

  it('of the files that can be counted', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 5), count(2, 0, { failed: true }), count(3, 1));
    expect(tallies.all).toEqual({ is: 'known', matched: 6, bytes: 60 });
  });

  it('when none can be counted, and when there is no file', async () => {
    await begin('a', [file(1), file(2)], [1]);
    tell(1, count(1, 0, { failed: true }), count(2, 0, { failed: true }));
    expect(tallies.all).toEqual({ is: 'failed' });
    tallies.look('a', [], []);
    expect(tallies.all).toBeNull();
  });
});

describe('the files in view are counted first', () => {
  it('in the order of the list, and then the others', () => {
    tallies.look('a', [file(1), file(2), file(3), file(4), file(5)], [5, 3]);
    expect(host.asked).toEqual([[3, 5, 1, 2, 4]]);
  });

  it('from the one at the top on, and then back from it', () => {
    tallies.look('a', [file(1), file(2), file(3), file(4), file(5)], [1, 2, 3, 5], 3);
    expect(host.asked).toEqual([[3, 5, 2, 1, 4]]);
  });

  it('wherever one is, of more than 500 files the same ones', () => {
    const files = Array.from({ length: 600 }, (_, at) => file(at + 1));
    const ids = files.map(({ id }) => id);
    tallies.look('a', files, ids, 400);
    expect(host.asked[0]?.toSorted((a, b) => a - b)).toEqual(ids.slice(0, 500));
    expect(host.asked[0]?.slice(0, 2)).toEqual([400, 401]);
    tallies.look('b', files, ids, 550);
    expect(host.asked[1]).toEqual(ids.slice(0, 500).toReversed());
  });

  it('a file that comes into view goes before those that are not', async () => {
    const files = [file(1), file(2), file(3), file(4)];
    await begin('a', files, [1]);
    tell(1, count(1, 5));
    tallies.look('a', files, [1, 4]);
    expect(host.asked.at(-1)).toEqual([4, 2, 3]);
  });

  it('but not when it is being counted, or none waits before it', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 5), count(3, 1, { done: false }));
    tallies.look('a', THREE, [3]);
    tallies.look('a', THREE, [1]);
    tallies.look('a', THREE, [2]);
    tallies.look('a', THREE, [1, 2, 3]);
    expect(host.asked).toHaveLength(1);
  });
});

describe('counts are kept', () => {
  it('of a filter, another one, and the first again', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1), count(2, 2), count(3, 3));
    await begin('b', THREE, [1]);
    expect(tallies.of(1)).toEqual({ is: 'counting', matched: 0 });
    tallies.look('a', THREE, [1]);
    expect(host.asked).toHaveLength(2);
    expect(tallies.all).toEqual({ is: 'known', matched: 6, bytes: 60 });
    // Nobody waits for the other one any more.
    expect(host.closed).toEqual([2]);
  });

  it('of the files that were done, when a tally was ended', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1), count(2, 2, { done: false }));
    await begin('b', THREE, [1]);
    tallies.look('a', THREE, [1]);
    expect(host.asked.at(-1)).toEqual([2, 3]);
  });

  it('when files are chosen, and for a file that is opened', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1), count(2, 2), count(3, 3));
    tallies.look('a', THREE, [1, 2, 3]);
    expect(host.asked).toHaveLength(1);
    tallies.look('a', [...THREE, file(4)], [4]);
    expect(host.asked.at(-1)).toEqual([4]);
    expect(tallies.of(2)).toEqual({ is: 'known', matched: 2, bytes: 20 });
  });

  it('not of a file that was closed', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1), count(2, 2), count(3, 3));
    tallies.look('a', [file(1), file(3)], [1]);
    expect(tallies.of(2)).toBeNull();
    expect(tallies.all).toEqual({ is: 'known', matched: 4, bytes: 40 });
    // Its last count can still be on its way.
    tell(1, count(2, 2), count(3, 8));
    expect(tallies.of(3)).toEqual({ is: 'known', matched: 8, bytes: 80 });
    tallies.look('a', THREE, [1]);
    expect(host.asked.at(-1)).toEqual([2]);
  });

  it(`of the last ${KEPT_FILTERS} filters`, async () => {
    const one = [file(1)];
    for (let at = 0; at < KEPT_FILTERS; at++) {
      await begin(`${at}`, one, [1]);
      tell(at + 1, count(1, at));
    }
    tallies.look('0', one, [1]); // now it is the newest
    expect(host.asked).toHaveLength(KEPT_FILTERS);
    await begin('more', one, [1]);
    tallies.look('0', one, [1]);
    tallies.look('2', one, [1]);
    expect(host.asked).toHaveLength(KEPT_FILTERS + 1);
    tallies.look('1', one, [1]);
    expect(host.asked).toHaveLength(KEPT_FILTERS + 2);
  });
});

describe('a file that changes', () => {
  it('is told anew by the tally that has it', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1), count(2, 2), count(3, 3));
    const changed = [file(1), file(2, { rev: 1 }), file(3)];
    tallies.look('a', changed, [1]);
    expect(host.asked).toHaveLength(1);
    expect(tallies.of(2)).toEqual({ is: 'counting', matched: 0 });
    tell(1, count(2, 9)); // of the state before
    expect(tallies.of(2)?.is).toBe('counting');
    tell(1, count(2, 4, { rev: 1 }));
    expect(tallies.of(2)).toEqual({ is: 'known', matched: 4, bytes: 40 });
  });

  it('whose number the page does not know: that of the program only rises', async () => {
    await begin('a', [file(1)], [1]);
    // Another tab has changed it, or it was read again: no news tells this tab the number.
    tell(1, count(1, 4, { rev: 1 }));
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 4, bytes: 40 });
    tallies.look('a', [file(1, { rev: 1 })], [1]);
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 4, bytes: 40 });
  });

  it('is counted alone when no tally has it', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1), count(2, 2), count(3, 3));
    await begin('b', THREE, [1]);
    tell(2, count(1, 1), count(2, 2), count(3, 3));
    tallies.look('a', THREE, [1]);
    tallies.look('a', [file(1), file(2, { rev: 1 }), file(3)], [1]);
    expect(host.asked.slice(2)).toEqual([[2]]);
  });

  it('or was read again, or has grown', async () => {
    await begin('a', [file(1, { reading: '0 100' })], [1]);
    tell(1, count(1, 1));
    tallies.look('a', [file(1, { reading: '0 120' })], [1]);
    expect(tallies.of(1)).toEqual({ is: 'counting', matched: 0 });
    tell(1, count(1, 2));
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 2, bytes: 20 });
  });
});

describe('more than a tally takes', () => {
  const many = Array.from({ length: TALLY_FILES_MAX + 1 }, (_, at) => file(at + 1));
  const last = many.length;

  it('the first ones are asked for, those in view before all others', () => {
    tallies.look('a', many, [last]);
    expect(host.asked[0]).toHaveLength(TALLY_FILES_MAX);
    expect(host.asked[0]?.[0]).toBe(last);
  });

  it('the one that is left stays open, and with it the sum', async () => {
    await begin('a', many, [1]);
    tell(1, ...many.slice(0, -1).map(({ id }) => count(id, 1)));
    tallies.look('a', many, [1]);
    expect(host.asked).toHaveLength(1);
    // Nobody counts it, so nobody has to wait for it.
    expect(tallies.of(last)).toEqual({ is: 'unknown', matched: 0 });
    expect(tallies.all).toEqual({ is: 'unknown', matched: TALLY_FILES_MAX });
    tallies.look('a', many, [last]);
    expect(host.asked.at(-1)).toEqual([last]);
  });
});

describe('a count is on its way only when somebody counts', () => {
  it('from the question on, and until the file has its count', async () => {
    tallies.look('a', THREE, [1]);
    expect(tallies.of(3)?.is).toBe('counting');
    await host.answer(1);
    expect(tallies.of(3)?.is).toBe('counting');
    tell(1, count(1, 1), count(2, 2), count(3, 3));
    expect(tallies.all?.is).toBe('known');
  });

  it('a refused tally ends the one before, whose counts are of the old filter', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1));
    tallies.look('b', THREE, [1]);
    const { changes } = host;
    await host.answer(2, null);
    expect(host.changes).toBe(changes + 1);
    // The program goes on with the old one.
    tell(1, count(2, 9), count(3, 9));
    expect(tallies.of(2)).toEqual({ is: 'failed' });
    expect(host.closed).toEqual([1]);
    // Another filter is asked for as ever, and the first one has what it knew.
    await begin('c', THREE, [1]);
    tell(3, count(2, 4));
    expect(tallies.of(2)).toEqual({ is: 'known', matched: 4, bytes: 40 });
    tallies.look('a', THREE, [1]);
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 1, bytes: 10 });
  });

  it('a file of which the end tells nothing is not waited for', async () => {
    await begin('a', THREE, [1]);
    tallies.told({ tally: 1, counts: [count(1, 1), count(2, 2, { done: false })], done: true });
    expect(tallies.of(2)).toEqual({ is: 'unknown', matched: 2 });
    expect(tallies.of(3)).toEqual({ is: 'unknown', matched: 0 });
    // A change of a file that has its count is followed, also after the end.
    const changed = [file(1, { rev: 1 }), file(2), file(3)];
    tallies.look('a', changed, [1]);
    expect(tallies.of(1)?.is).toBe('counting');
    tell(1, count(1, 5, { rev: 1, done: false }));
    expect(tallies.of(1)).toEqual({ is: 'counting', matched: 5 });
    tell(1, count(1, 5, { rev: 1 }));
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 5, bytes: 50 });
  });

  it('one that is closed in the middle does not hold up the sum', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 1), count(2, 2, { done: false }));
    tallies.look('a', [file(1), file(3)], [1]);
    tallies.told({ tally: 1, counts: [count(3, 3)], done: true });
    expect(tallies.all).toEqual({ is: 'known', matched: 4, bytes: 40 });
  });

  it('a lost connection: nobody counts until it is back', async () => {
    await begin('a', THREE, [1]);
    tallies.lost();
    expect(tallies.of(1)?.is).toBe('unknown');
  });
});

describe('answers and events in another order', () => {
  it('an event of the tally before does not count', async () => {
    await begin('a', THREE, [1]);
    await begin('b', THREE, [1]);
    tell(1, count(1, 5));
    expect(tallies.of(1)).toEqual({ is: 'counting', matched: 0 });
  });

  it('an event before the answer counts', async () => {
    tallies.look('a', THREE, [1]);
    tell(7, count(1, 5));
    tell(6, count(1, 9));
    expect(tallies.of(1)?.is).toBe('counting');
    await host.answer(1, 7);
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 5, bytes: 50 });
  });

  it('an answer that nobody waits for any more closes its tally only when no other one was asked for', async () => {
    tallies.look('a', THREE, [1]);
    tallies.look(null, THREE, [1]);
    await host.answer(1);
    expect(host.closed).toEqual([1]);
    tallies.look('b', THREE, [1]);
    tallies.look('c', THREE, [1]);
    await host.answer(2);
    await host.answer(3);
    // The server has ended it with the newer one.
    expect(host.closed).toEqual([1]);
    tell(2, count(1, 9));
    tell(3, count(1, 5));
    expect(tallies.of(1)).toEqual({ is: 'known', matched: 5, bytes: 50 });
  });

  it('a refused request is not sent again and again', async () => {
    tallies.look('a', THREE, [1]);
    await host.answer(1, null);
    tallies.look('a', THREE, [1]);
    expect(host.asked).toHaveLength(1);
    // Nothing comes any more, and that is said.
    expect([tallies.of(1), tallies.all]).toEqual([{ is: 'failed' }, { is: 'failed' }]);
    // And there is nothing to close when nobody waits for it any more.
    tallies.look('b', THREE, [1]);
    tallies.look(null, THREE, [1]);
    await host.answer(2, null);
    expect(host.closed).toEqual([]);
  });

  it('after a lost connection what is not known is asked for again', async () => {
    await begin('a', THREE, [1]);
    tell(1, count(1, 5));
    tallies.lost();
    tallies.look('a', THREE, [1]);
    expect(host.asked.at(-1)).toEqual([2, 3]);
    expect(host.closed).toEqual([]);
  });

  it('an answer from before the lost connection is none', async () => {
    tallies.look('a', THREE, [1]);
    tallies.lost();
    await host.answer(1);
    expect(host.closed).toEqual([]);
    tell(1, count(1, 5));
    expect(tallies.of(1)?.is).toBe('unknown');
  });
});

// A program with one tally, whose messages come late but in their order. When all of them are here,
// every row must say what is true, and nothing may be left open.
it('random steps end with the right counts', async () => {
  let seed = 11;
  const random = (below: number) => {
    seed = (seed * 48_271) % 2_147_483_647;
    return seed % below;
  };
  for (let run = 0; run < 150; run++) {
    const messages: (() => void)[] = [];
    let files: Countable[] = [file(1), file(2), file(3), file(4)];
    let [next, tally, requests] = [5, 0, 0];
    let key: string | null = 'a';
    let inView: FileId[] = [1];
    let left: FileId[] = [];
    let followed = new Set<FileId>();
    let counted = '';
    const truth = ({ id, rev, reading }: Countable, of: string) =>
      id * 7 + rev * 3 + Number(reading) + of.charCodeAt(0);
    const countOne = () => {
      const id = left.shift();
      const one = files.find((known) => known.id === id);
      if (!one) return;
      const [now, at] = [tally, count(one.id, truth(one, counted), { rev: one.rev })];
      messages.push(() => tallies.told({ tally: now, counts: [at], done: left.length === 0 }));
    };
    const tallies: Tallies = new Tallies({
      open: (ids) => {
        requests += 1;
        tally = requests;
        [left, followed, counted] = [[...ids], new Set(ids), key as string];
        const now = tally;
        return new Promise((resolve) => messages.push(() => resolve(now)));
      },
      close: (id) => {
        if (id !== tally) return;
        [tally, left, followed] = [0, [], new Set()];
      },
      changed: () => {},
    });
    const look = () => tallies.look(key, files, inView);
    const deliver = async () => {
      messages.shift()?.();
      await Promise.resolve();
      await Promise.resolve();
    };
    look();
    for (let step = 0; step < 40; step++) {
      const at = random(files.length);
      const what = random(8);
      if (what === 0) key = [null, 'a', 'b', 'c'][random(4)] as string | null;
      if (what === 1) inView = files.filter(() => random(2) === 0).map(({ id }) => id);
      if (what === 2) files = [...files, file(next++)];
      if (what === 3 && files.length > 1) files = files.filter((_, other) => other !== at);
      if (what === 4 || what === 5) {
        const old = files[at] as Countable;
        const more = what === 4 ? { rev: old.rev + 1 } : { reading: `${Number(old.reading) + 1}` };
        files = files.with(at, { ...old, ...more });
        if (followed.has(old.id) && !left.includes(old.id)) left.push(old.id);
      }
      if (what < 6) look();
      else if (random(2)) countOne();
      else await deliver();
    }
    look();
    for (let round = 0; round < 500 && (left.length > 0 || messages.length > 0); round++) {
      countOne();
      await deliver();
    }
    for (const one of files) {
      const says = tallies.of(one.id);
      if (key === null) expect(says).toBeNull();
      else expect(says, `run ${run}`).toMatchObject({ is: 'known', matched: truth(one, key) });
    }
  }
});
