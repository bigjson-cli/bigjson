import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RequestError } from '../src/client.ts';
import { CHOICE_REST, CommonFields, isSameProfile } from '../src/commonfields.ts';
import type { SampleFile } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { TALLY_FILES_MAX } from '../src/limits.ts';
import type { FileId, ProfileGetAnswer } from '../src/protocol/index.ts';
import { data } from '../src/text.ts';
import { connect } from './connect.ts';

const profileOf = (sampled: number): ProfileGetAnswer =>
  ({ fields: [], suggestions: [], sampled, whole: true }) as unknown as ProfileGetAnswer;

const WHY = data('why');

/** Requests that the test answers itself. */
class Host {
  readonly asked: {
    files: readonly FileId[];
    signal: AbortSignal;
    answer(profile: ProfileGetAnswer): void;
    refuse(code?: 'changed' | 'disconnected'): void;
  }[] = [];
  changes = 0;
  readonly fields = new CommonFields({
    get: (files, signal) =>
      new Promise((resolve, reject) => {
        this.asked.push({
          files,
          signal,
          answer: resolve,
          refuse: (code = 'changed') => reject(new RequestError(code, WHY)),
        });
      }),
    changed: () => {
      this.changes += 1;
    },
  });
}

const rest = (time = CHOICE_REST) => vi.advanceTimersByTimeAsync(time);
let host: Host;
beforeEach(() => {
  vi.useFakeTimers();
  host = new Host();
});
afterEach(() => {
  vi.useRealTimers();
});

it('one file has its own profile', async () => {
  host.fields.look([]);
  host.fields.look([1]);
  host.fields.heard(1);
  host.fields.again();
  await rest();
  expect([host.asked.length, host.changes, host.fields.shown]).toEqual([0, 0, null]);
  expect([host.fields.files, host.fields.isWanted]).toEqual([[], false]);
});

it('the fields of a choice are asked for once it rests', async () => {
  host.fields.look([1, 2]);
  await rest(CHOICE_REST - 1);
  host.fields.look([1, 2, 3]);
  expect([host.fields.files, host.fields.isWanted]).toEqual([[1, 2, 3], true]);
  await rest(CHOICE_REST - 1);
  expect(host.asked).toHaveLength(0);
  await rest(1);
  expect(host.asked.map(({ files }) => files)).toEqual([[1, 2, 3]]);
  host.asked[0]?.answer(profileOf(7));
  await rest(0);
  expect(host.fields.shown).toEqual({ files: [1, 2, 3], profile: profileOf(7) });
  expect(host.changes).toBe(1);
  // The same choice again is none.
  host.fields.look([1, 2, 3]);
  await rest();
  expect(host.asked).toHaveLength(1);
  // The first file says which fields come first.
  host.fields.look([3, 2, 1]);
  await rest();
  expect(host.asked).toHaveLength(2);
});

it('an answer for the choice before is dropped', async () => {
  host.fields.look([1, 2]);
  await rest();
  host.asked[0]?.answer(profileOf(1));
  await rest(0);
  host.fields.look([1, 3]);
  await rest();
  host.fields.look([2, 3]);
  // The program stops: nobody waits for it.
  expect(host.asked[1]?.signal.aborted).toBe(true);
  host.asked[1]?.answer(profileOf(2));
  await rest(0);
  // Until the new ones are there, those before are shown, with their files.
  expect(host.fields.shown).toEqual({ files: [1, 2], profile: profileOf(1) });
  await rest();
  host.asked[2]?.answer(profileOf(3));
  await rest(0);
  expect(host.fields.shown).toEqual({ files: [2, 3], profile: profileOf(3) });
  // With one file there is nothing in common.
  host.fields.look([2]);
  expect([host.fields.shown, host.changes]).toEqual([null, 3]);
});

it('news of a file ask again', async () => {
  host.fields.look([1, 2]);
  await rest();
  // While a request is on its way it goes on, and another one follows.
  host.fields.heard(1);
  host.fields.heard(2);
  expect(host.asked[0]?.signal.aborted).toBe(false);
  await rest();
  expect(host.asked).toHaveLength(1);
  host.asked[0]?.answer(profileOf(1));
  await rest(0);
  expect(host.fields.shown?.profile.sampled).toBe(1);
  await rest();
  expect(host.asked).toHaveLength(2);
  host.asked[1]?.answer(profileOf(2));
  await rest();
  expect(host.asked).toHaveLength(2);
  // Of a file that is not in view nobody asks.
  host.fields.heard(3);
  await rest();
  expect(host.asked).toHaveLength(2);
  // News that come all the time do not put it off.
  for (let at = 0; at < 4; at++) {
    host.fields.heard(1);
    await rest(CHOICE_REST / 4);
  }
  expect(host.asked).toHaveLength(3);
});

it('a refusal leaves what is there', async () => {
  host.fields.look([1, 2]);
  await rest();
  host.asked[0]?.answer(profileOf(1));
  await rest(0);
  host.fields.heard(1);
  await rest();
  host.asked[1]?.refuse();
  await rest();
  expect([host.asked.length, host.fields.shown?.profile.sampled]).toEqual([2, 1]);
  host.fields.heard(1);
  await rest();
  expect(host.asked).toHaveLength(3);
});

it('a refusal of another choice leaves no fields of the one before', async () => {
  host.fields.look([1, 2]);
  await rest();
  host.asked[0]?.answer(profileOf(1));
  await rest(0);
  host.fields.look([3, 4]);
  await rest();
  expect(host.fields.shown?.files).toEqual([1, 2]);
  host.asked[1]?.refuse();
  await rest(0);
  expect([host.fields.shown, host.fields.refused, host.changes]).toEqual([null, WHY, 2]);
  // A connection that is lost is no refusal.
  host.fields.heard(3);
  await rest();
  host.asked[2]?.refuse('disconnected');
  await rest(0);
  expect(host.changes).toBe(2);
  // One of them can be read again.
  host.fields.heard(3);
  await rest();
  host.asked[3]?.answer(profileOf(5));
  await rest(0);
  expect(host.fields.shown).toEqual({ files: [3, 4], profile: profileOf(5) });
  expect([host.fields.refused, host.changes]).toEqual([null, 3]);
  // The next choice was not refused.
  host.fields.heard(3);
  await rest();
  host.asked[4]?.refuse();
  await rest(0);
  expect(host.fields.refused).toBe(WHY);
  host.fields.look([1, 2]);
  expect(host.fields.refused).toBeNull();
});

it('a new connection asks again', async () => {
  host.fields.look([1, 2]);
  await rest();
  host.fields.again();
  expect(host.asked[0]?.signal.aborted).toBe(true);
  await rest();
  expect(host.asked).toHaveLength(2);
  host.fields.stop();
  host.asked[1]?.answer(profileOf(1));
  await rest();
  expect([host.asked.length, host.fields.shown]).toEqual([2, null]);
});

it('no more files are named than the program takes', async () => {
  host.fields.look(Array.from({ length: TALLY_FILES_MAX + 1 }, (_, at) => at + 1));
  await rest();
  expect(host.asked[0]?.files).toHaveLength(TALLY_FILES_MAX);
  expect(host.fields.files).toHaveLength(TALLY_FILES_MAX);
});

it('a profile is the same only when it says the same of every field', () => {
  const field = { path: 'n', inArray: false, presence: 1, types: [{ type: 'integer', share: 1 }] };
  const numbers = { min: '1', median: '2', p95: '3', max: '3' };
  const of = (more: object = {}, own: object = {}) =>
    ({
      ...profileOf(9),
      fields: [{ ...field, top: [{ value: '1', share: 0.5 }], numbers, ...own }],
      suggestions: [{ group: 'values', text: 'n == 1', share: 0.5, field: 'n' }],
      ...more,
    }) as ProfileGetAnswer;
  // The number of the request is no part of what it says.
  expect(isSameProfile(of({ re: 1 }), of({ re: 2 }))).toBe(true);
  for (const other of [
    of({ sampled: 8 }),
    of({ whole: false }),
    of({ partly: true }),
    of({ fields: [] }),
    of({ suggestions: [] }),
    of({}, { path: 'm' }),
    of({}, { presence: 0.5 }),
    of({}, { types: [{ type: 'string', share: 1 }] }),
    of({}, { top: [{ value: '2', share: 0.5 }] }),
    of({}, { numbers: { ...numbers, max: '4' } }),
  ]) {
    expect(isSameProfile(of(), other)).toBe(false);
  }
});

it('the demo gives the fields and their offers', async () => {
  vi.useRealTimers();
  const sample = (name: string, text: string): SampleFile => ({
    ...{ dir: '/', name, kind: 'jsonl', sizeLabel: '' },
    content: { count: 4, recordBytes: text.length + 1, make: () => ({ text, valid: true }) },
  });
  const samples = [sample('a.jsonl', '{"level":1}'), sample('b.jsonl', '{"color":2}')];
  const tab = connect(new DemoServer({ samples }));
  const shown = await new Promise<CommonFields>((resolve) => {
    const fields: CommonFields = new CommonFields({
      get: ([file = 0, ...more]) => tab.ask('profile.get', { file, container: [], more }),
      changed: () => resolve(fields),
    });
    fields.look([1, 2]);
  });
  const shares = shown.shown?.profile.fields.map(({ path, presence }) => [path, presence]);
  expect(shares).toEqual([
    ['level', 0.5],
    ['color', 0.5],
  ]);
  const fields = { file: 1, container: [], more: shown.files.slice(1), text: 'col', cursor: 3 };
  expect((await tab.ask('analyze', fields)).completions[0]?.label).toBe('color');
});
