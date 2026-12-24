// The window cache on a file that grows at any moment: between a request and its
// answer, between two parts of an answer, and before the page is told. The server
// here is a model of a few lines, so that thousands of orders can be tried.
import { expect, it } from 'vitest';
import type { Client, WindowListener, WindowPart } from '../src/client.ts';
import type { Direction, IndexProgress, Limits, ViewRecord, ViewWindow } from '../src/protocol/index.ts';
import { Windows } from '../src/windows.ts';

/** More of them than in every run of the tests: `BIGJSON_RUNS=20000 npx vitest run test/windows-growth.test.ts`. */
const RUNS = Number(process.env.BIGJSON_RUNS ?? 3_000);
const FIRST = Number(process.env.BIGJSON_SEED ?? 1);
const COUNT = 3;

/** The same numbers for the same seed. */
function randomFrom(seed: number): (below: number) => number {
  let state = seed * 2654435761;
  return (below) => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), state | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) % below;
  };
}

interface Line {
  at: number;
  text: string;
  /** Its line end is written, so it does not change any more. */
  isWhole: boolean;
}
interface Request {
  fields: Omit<ViewWindow, 'op'>;
  on: WindowListener;
  /** `null`: the server has not looked at it yet. */
  parts: WindowPart[] | null;
}

class Model {
  readonly lines: Line[] = [];
  readonly requests: Request[] = [];
  readonly events: IndexProgress[] = [];
  readonly random: (below: number) => number;
  readonly isFiltered: boolean;
  isIndexed: boolean;
  tell: (event: IndexProgress) => void = () => {};

  constructor(seed: number) {
    this.random = randomFrom(seed);
    this.isFiltered = this.random(4) > 0;
    this.isIndexed = this.random(3) > 0;
    this.#write(this.random(6));
  }

  get size(): number {
    const last = this.lines.at(-1);
    return last ? last.at + last.text.length + Number(last.isWhole) : 0;
  }
  /** `m` makes a line a match, and `x` takes that away again. */
  matches({ text }: Line): boolean {
    return !this.isFiltered || (text.includes('m') && !text.includes('x'));
  }
  #word(): string {
    return ['a', 'a', 'am', 'm', 'ax', 'xm'][this.random(6)] as string;
  }
  #write(count: number): void {
    for (let i = 0; i < count; i++) {
      const last = this.lines.at(-1);
      if (last) last.isWhole = true;
      this.lines.push({ at: this.size, text: `l${this.#word()}`, isWhole: true });
    }
    const last = this.lines.at(-1);
    if (last && count > 0) last.isWhole = this.random(2) === 0;
  }

  /** Text is added to the file. The page is told later. */
  grow(): void {
    const last = this.lines.at(-1);
    if (last && !last.isWhole && this.random(3) > 0) {
      last.text += this.#word();
      last.isWhole = this.random(2) === 0;
    }
    this.#write(this.random(3));
    if (this.isIndexed || this.random(2) === 0) this.finish();
  }
  finish(): void {
    this.isIndexed = true;
    const facts = { bytes: this.size, records: this.lines.length, done: true };
    this.events.push({ file: 1, container: [], ...facts });
  }

  #answer({ from, dir, count, inclusive }: Request['fields']): WindowPart[] {
    const { lines } = this;
    let at = lines.length - 1;
    if ('id' in from) at = lines.findIndex((line) => String(line.at) === from.id);
    else if ('fraction' in from) {
      const found = lines.findIndex((line) => line.at >= Math.floor(from.fraction * this.size));
      if (found >= 0) at = found;
    }
    if (!inclusive) at += dir;
    const records: ViewRecord[] = [];
    for (; at >= 0 && at < lines.length && records.length < count; at += dir) {
      const line = lines[at] as Line;
      if (!this.matches(line)) continue;
      records.push({
        ...{ id: String(line.at), at: line.at, bytes: line.text.length, valid: true, text: line.text },
        number: this.isIndexed ? at + 1 : null,
      });
    }
    const isAtEnd = at < 0 || at >= lines.length;
    // Under a filter the server need not look further than `count` to say that this is the end.
    const isTold = isAtEnd && (records.length < count || !this.isFiltered || this.random(2) === 0);
    const inOrder = (some: ViewRecord[]) => (dir === 1 ? some : some.toReversed());
    const part = (some: ViewRecord[], end: WindowPart['end']) => ({
      ...{ records: inOrder(some), end, checked: 1, rev: 0 },
    });
    if (!this.isFiltered || this.random(2) === 0) return [part(records, isTold ? 'end' : null)];
    const first = this.random(records.length + 1);
    const rest = records.slice(first);
    // Without records the end is never `null`.
    if (rest.length === 0 && !isTold) return [part(records, null)];
    return [part(records.slice(0, first), 'pending'), part(rest, isTold ? 'end' : null)];
  }

  /** The server or the connection does one thing. `false`: there is nothing left to do. */
  step(): boolean {
    const what = this.random(this.requests.length + Number(this.events.length > 0));
    const request = this.requests[what];
    if (!request) {
      const event = this.events.shift();
      if (event) this.tell(event);
      return event !== undefined;
    }
    if (!request.parts) {
      request.parts = this.#answer(request.fields);
      return true;
    }
    const part = request.parts.shift();
    if (request.parts.length === 0) this.requests.splice(this.requests.indexOf(request), 1);
    if (part) request.on.part(part);
    return true;
  }

  client(): Client {
    return {
      window: (fields: Request['fields'], on: WindowListener) => {
        const request: Request = { fields, on, parts: null };
        this.requests.push(request);
        return () => {
          const at = this.requests.indexOf(request);
          if (at >= 0) this.requests.splice(at, 1);
        };
      },
      on: (_: string, listener: (event: IndexProgress) => void) => {
        this.tell = listener;
        return () => {};
      },
      onState: () => () => {},
      request: async () => ({}),
    } as unknown as Client;
  }
}

/**
 * One run. Gives what is wrong at its end, or `null`. With `isStopping` the user also
 * stops the search, searches on and moves, at times of their own, so that the orders
 * of a run without it stay as they are.
 */
function run(seed: number, isStopping = false): string | null {
  const user = randomFrom(seed + 7);
  const model = new Model(seed);
  const { random } = model;
  const records = model.isIndexed ? model.lines.length : null;
  const end = model.isIndexed ? model.size : null;
  const view = { id: 1, kind: 'list', records, start: 0, end } as const;
  const last = { fraction: 0, size: model.size };
  const limits = { windowRecords: COUNT } as Limits;
  const windows = new Windows(model.client(), 1, [], view, limits, last, model.isFiltered);
  const cached = () => model.lines.map(({ at }) => String(at)).filter((id) => windows.record(id));
  const direction = (): Direction => (random(2) === 0 ? 1 : -1);

  for (let i = random(40); i >= 0; i--) {
    if (isStopping) {
      const act = user(10);
      if (act < 2) windows.stopSearching();
      else if (act === 2) windows.searchOn();
      else if (act === 3) windows.moved();
    }
    const what = random(10);
    const known = cached();
    if (what === 0) {
      windows.seek({ fraction: random(5) / 4 }, direction(), () => {});
    } else if (what === 1) {
      const line = model.lines[random(Math.max(1, model.lines.length))];
      if (line) windows.seek({ id: String(line.at) }, direction(), () => {});
    } else if (what < 4 && known.length > 0) {
      windows.next(known[random(known.length)] as string, direction());
    } else if (what === 4) {
      model.grow();
    } else {
      model.step();
    }
  }

  // Now the file stays as it is, and everything arrives.
  windows.searchOn();
  if (!model.isIndexed) model.finish();
  const settle = () => {
    for (let i = 0; i < 1_000; i++) if (!model.step()) return true;
    return false;
  };
  if (!settle()) return 'it asks for ever';
  // As the data view does it: from a record that is there, and by a search only without one.
  for (let tries = 0; cached().length === 0 && tries < 3; tries++) {
    windows.seek({ fraction: 0 }, 1, () => {});
    if (!settle()) return 'it searches for ever';
  }
  const start = cached()[random(Math.max(1, cached().length))];
  const seen: string[] = start === undefined ? [] : [start];
  for (const dir of [1, -1] as const) {
    for (let id = start, waits = 0; id !== undefined; ) {
      const next = windows.next(id, dir);
      if (next === 'end') break;
      if (next === 'pending') {
        waits += 1;
        if (waits > 100 || !settle()) return `no end towards ${dir}`;
        continue;
      }
      if (dir === 1) seen.push(next.id);
      else seen.unshift(next.id);
      if (seen.length > model.lines.length) return 'a record is there twice';
      id = next.id;
    }
  }
  const shown = seen.map((id) => `${id}:${windows.record(id)?.text}:${windows.record(id)?.number}`);
  const wanted = model.lines.flatMap((line, at) =>
    model.matches(line) ? [`${line.at}:${line.text}:${at + 1}`] : [],
  );
  return shown.join() === wanted.join() ? null : `shown ${shown.join()}, in the file ${wanted.join()}`;
}

it('a file that grows at any moment is shown as it is', () => {
  const wrong: string[] = [];
  for (let seed = FIRST; seed < FIRST + RUNS; seed++) {
    const fault = run(seed);
    if (fault) wrong.push(`${seed}: ${fault}`);
  }
  expect(wrong.slice(0, 5), `${wrong.length} of ${RUNS} runs`).toEqual([]);
}, 120_000);

// Rare orders: a search ends while the end is being read again, and takes its place.
it.each([158_484, 1_021_908, 1_033_957, 1_094_641, 1_143_123, 2_128_599])('the order %i', (seed) => {
  expect(run(seed)).toBeNull();
});

it('a file that grows while the search is stopped and taken up again is shown as it is', () => {
  const wrong: string[] = [];
  for (let seed = FIRST; seed < FIRST + RUNS; seed++) {
    const fault = run(seed, true);
    if (fault) wrong.push(`${seed}: ${fault}`);
  }
  expect(wrong.slice(0, 5), `${wrong.length} of ${RUNS} runs`).toEqual([]);
}, 120_000);
