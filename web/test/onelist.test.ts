// @vitest-environment happy-dom
// Several files in view as one list, in the data view, with the session and the demo server.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import type { FileTab } from '../src/files.ts';
import type { FileId } from '../src/protocol/index.ts';
import { findValue } from '../src/rowactions.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { fileOf, giveSizes, LINE, type Shown, showView } from './view.ts';

let open: Shown[] = [];
beforeEach(giveSizes);
afterEach(() => {
  for (const { client } of open) client.close();
  open = [];
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** File `a`, `b`, … with so many records `{"f":"a","n":0}`. They have the same ids in each. */
const samplesOf = (counts: readonly number[]): SampleFile[] =>
  counts.map((count, at) => {
    const name = String.fromCharCode(97 + at);
    const texts = Array.from({ length: count }, (_, n) => `{"f":"${name}","n":${n}}`);
    return { ...fileOf(texts), name: `${name}.jsonl` };
  });

async function show(counts: readonly number[], options: DemoOptions = {}): Promise<Shown> {
  const shown = await showView({ samples: samplesOf(counts), ...options });
  open.push(shown);
  await settle();
  return shown;
}
const file = ({ session }: Shown, name: string) =>
  session.files.find(({ info }) => info.name === `${name}.jsonl`) as FileTab;
const idsOf = (shown: Shown, names: string): FileId[] => [...names].map((name) => file(shown, name).info.id);

/** Puts files in view, as the boxes in the list of files do. */
async function choose(shown: Shown, names: string, last = names[0] as string): Promise<void> {
  const files = idsOf(shown, names);
  shown.session.choose({ files, before: null, last: file(shown, last).info.id });
  await settle();
}
/** `a0`, `a1`, … for the rows on the screen. */
const rowsOf = (shown: Shown) =>
  shown.texts().map((text) => {
    const [, name, n] = /"f":\s*"(\w)".*"n":\s*(\d+)/.exec(text) ?? [];
    return name ? `${name}${n}` : text;
  });
const expected = (...counts: [string, number][]) =>
  counts.flatMap(([name, count]) => Array.from({ length: count }, (_, n) => `${name}${n}`));

it('the records of the files stand one behind the other', async () => {
  const shown = await show([3, 0, 4, 2]);
  await choose(shown, 'abcd');
  expect(rowsOf(shown)).toEqual(expected(['a', 3], ['c', 4], ['d', 2]));
});

it('one goes through all of them, and the place is that of the first row', async () => {
  const shown = await show([30, 30, 30]);
  await choose(shown, 'abc');
  const all = expected(['a', 30], ['b', 30], ['c', 30]);
  const seen = new Set(rowsOf(shown));
  for (let i = 0; i < 40 && !rowsOf(shown).includes('c29'); i++) {
    shown.wheel(3 * LINE);
    await settle();
    const rows = rowsOf(shown);
    const at = all.indexOf(rows[0] as string);
    expect(rows).toEqual(all.slice(at, at + rows.length));
    expect(shown.session.active?.info.name).toBe(`${rows[0]?.[0]}.jsonl`);
    for (const row of rows) seen.add(row);
  }
  expect([...seen]).toEqual(all);
});

it('a filter is about all files', async () => {
  const shown = await show([30, 30, 30]);
  await choose(shown, 'abc');
  await shown.session.setFilter('n >= 28');
  await settle();
  expect(rowsOf(shown)).toEqual(['a28', 'a29', 'b28', 'b29', 'c28', 'c29']);
  await shown.session.setFilter('');
  await settle();
  expect(rowsOf(shown).length).toBeGreaterThan(20);
});

it('what is done with a line is done in its file, also when others have the same id', async () => {
  const shown = await show([2, 2, 2]);
  await choose(shown, 'abc');
  const line = shown.line(2);
  expect(line).toMatchObject({ file: file(shown, 'b').info.id, id: shown.line(0).id });
  expect(shown.session.placeOf(line)?.file).toBe(file(shown, 'b'));
  shown.session.toggleFold({ ...line, kind: 'compact' });
  await settle();
  expect(
    shown
      .texts()
      .slice(0, 5)
      .map((text) => text.trim()),
  ).toEqual([
    expect.stringContaining('"f":"a","n":0'),
    expect.stringContaining('"f":"a","n":1'),
    expect.stringContaining('2 keys'),
    expect.stringContaining('"f":"b","n":1'),
    expect.stringContaining('"f":"c","n":0'),
  ]);
  const copied = vi.spyOn(shown.session, 'copyText').mockResolvedValue();
  await shown.session.copyValue(line.id, ['f'], 'json', line.file);
  expect(await copied.mock.calls[0]?.[0]).toBe('"b"');
});

it('the place stays when files come and go', async () => {
  const shown = await show([30, 30, 30]);
  await choose(shown, 'b');
  shown.wheel(5 * LINE);
  await settle();
  expect(rowsOf(shown)[0]).toBe('b5');
  await choose(shown, 'ab', 'a');
  expect(rowsOf(shown)[0]).toBe('b5');
  await choose(shown, 'abc', 'c');
  expect(rowsOf(shown)[0]).toBe('b5');
  // Its file goes: the next one begins.
  await choose(shown, 'ac', 'a');
  expect(rowsOf(shown)[0]).toBe('c0');
});

it('one file alone is as before', async () => {
  const shown = await show([5, 5]);
  await choose(shown, 'ab');
  await choose(shown, 'b');
  expect(rowsOf(shown)).toEqual(expected(['b', 5]));
  expect(shown.line(0).file).toBeUndefined();
});

it('of many files only the next ones are opened', async () => {
  const shown = await show(Array.from({ length: 26 }, () => 30));
  await choose(shown, 'abcdefghijklmnopqrstuvwxyz');
  await until(() => shown.rows().length > 20, 'the rows');
  await settle();
  const opened = shown.session.files.filter(({ place }) => place.windows).length;
  expect(opened).toBeGreaterThan(1);
  expect(opened).toBeLessThanOrEqual(10);
});

it('no record is edited while several files are one list, and with one file it is as before', async () => {
  const shown = await show([2, 2]);
  await choose(shown, 'ab');
  expect(shown.session.canEditRows).toBe(false);
  expect(shown.session.canEdit).toBe(true); // what was changed can still be saved
  await choose(shown, 'b');
  expect(shown.session.canEditRows).toBe(true);
});

it('what is known of a value is that of its own file', async () => {
  const shown = await show([2, 2]);
  await choose(shown, 'ab');
  const { value } = findValue(shown.session, shown.line(2), ['f']);
  expect(value).toMatchObject({ is: 'text', text: '"b"' });
});

it('show in context stays at the line, in its file', async () => {
  const shown = await show([30, 30]);
  await choose(shown, 'ab');
  await shown.session.setFilter('n == 20');
  await settle();
  expect(rowsOf(shown)).toEqual(['a20', 'b20']);
  await shown.session.showInContext(shown.line(1));
  await settle();
  expect(rowsOf(shown)).toContain('b20');
  expect(rowsOf(shown).length).toBeGreaterThan(10);
});
