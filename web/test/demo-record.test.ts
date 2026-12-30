// `record.get` and `view.hint` of the demo server.
import { beforeEach, expect, it } from 'vitest';
import type { SampleFile, SampleRecord } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { utf8Length } from '../src/demo/text.ts';
import type { Outline, RecordGet, RecordGetAnswer, ViewRecord } from '../src/protocol/index.ts';
import { data } from '../src/text.ts';
import * as files from '../src/texts/files.ts';
import { connect, type TestTab } from './connect.ts';

const KIB = 1024;
const MIB = 1024 * KIB;
const list = JSON.stringify(Array.from({ length: 3_000 }, (_, i) => `${i}`.padEnd(100, '.')));
const long = JSON.stringify('é'.repeat(MIB));
const RECORDS: SampleRecord[] = [
  { text: `{"a":{"b":"x\\"y"},"c":[1,2]}`, valid: true },
  { text: '{"a":"cut', valid: false, reason: 'the value is not complete' },
  { text: `{"id":7,"list":${list},"small":[1],"long":${long}}`, valid: true },
  { text: `{"text":"${'x'.repeat(2 * MIB)}`, valid: false, reason: 'the value is not complete' },
  { text: `"${'x'.repeat(17 * MIB)}"`, valid: true },
];
// Blanks fill the room that a list leaves. Here it leaves next to none.
const bytes = RECORDS.reduce((sum, { text }) => sum + utf8Length(text) + 1, 0);
const sample: SampleFile = {
  dir: '/',
  name: 'odd.jsonl',
  kind: 'jsonl',
  sizeLabel: '',
  content: {
    count: RECORDS.length,
    recordBytes: (bytes + 1) / RECORDS.length,
    make: (index) => RECORDS[index] as SampleRecord,
  },
};

let tab: TestTab;
let records: ViewRecord[];
const start = async (server: DemoServer, file = 1) => {
  tab = connect(server);
  const { view } = await tab.ask('view.open', { file, container: [], spec: null });
  records = (
    await tab.ask('view.window', { view: view.id, from: { fraction: 0 }, dir: 1, count: 9, inclusive: true })
  ).records;
  return view;
};
beforeEach(() => start(new DemoServer({ samples: [sample] })));

const get = (index: number, fields: Partial<RecordGet> = {}): Promise<RecordGetAnswer> =>
  tab.ask('record.get', { file: 1, container: [], record: records[index]?.id ?? '', ...fields });
const textOf = (answer: RecordGetAnswer) => ('text' in answer ? answer.text : null);

/** The text of an outline, with the text of each stub in its place. */
async function joined(index: number, outline: Outline): Promise<string> {
  let text = '';
  for (const part of outline.parts) {
    text += typeof part === 'string' ? part : textOf(await get(index, { path: part.path, full: true }));
  }
  return text;
}

it('a record opens', async () => {
  const whole = await get(0);
  expect(whole).toMatchObject({ rev: 0, valid: true, bytes: records[0]?.bytes });
  expect(textOf(whole)?.trimEnd()).toBe(RECORDS[0]?.text);
  expect(whole).not.toHaveProperty('cut');
  expect(await get(0, { path: ['a', 'b'] })).toMatchObject({ text: '"x\\"y"', bytes: 6, valid: true });
  expect(await get(0, { path: ['c', 1] })).toMatchObject({ text: '2' });
  expect(await get(1)).toMatchObject({
    text: '{"a":"cut',
    valid: false,
    reason: 'the value is not complete',
  });
  for (const wrong of [{ record: '5' }, { path: ['a', 'x'] }, { path: ['c', 2] }, { path: ['a', 'b', 0] }]) {
    await expect(get(0, wrong), JSON.stringify(wrong)).rejects.toMatchObject({ code: 'bad_id' });
  }
  await expect(get(0, { container: ['5'] })).rejects.toMatchObject({ code: 'container_gone' });
});

it('a large record opens in parts', async () => {
  expect(records[2]).toMatchObject({ valid: null, cut: true });
  const answer = await get(2);
  expect(answer).toMatchObject({ valid: true, bytes: records[2]?.bytes });
  if (!('outline' in answer)) throw new Error('no outline');
  const stubs = answer.outline.parts.filter((part) => typeof part !== 'string');
  expect(stubs).toEqual([
    { path: ['list'], kind: 'array', bytes: utf8Length(list), children: 3_000 },
    { path: ['long'], kind: 'string', bytes: utf8Length(long), children: null },
  ]);
  expect(answer.outline.cut).toBe(false);
  expect((await joined(2, answer.outline)).trimEnd()).toBe(RECORDS[2]?.text);

  expect(await get(2, { path: ['list'] })).toMatchObject({ text: list, bytes: utf8Length(list) });
  const beginning = await get(2, { path: ['long'] });
  expect(beginning).toMatchObject({ cut: true, bytes: utf8Length(long) });
  expect(utf8Length(textOf(beginning) ?? '')).toBeLessThanOrEqual(4 * KIB);
});

it('a large broken record shows its beginning', async () => {
  const answer = await get(3);
  expect(answer).toMatchObject({ cut: true, valid: false, reason: 'the value is not complete' });
  expect(textOf(answer)).toBe(RECORDS[3]?.text.slice(0, 4 * KIB));
});

it('an outline of too many members is cut after a whole one', async () => {
  await start(new DemoServer(), 2);
  const orders = { file: 2, record: records[2]?.id ?? '' };
  const answer = await get(2, orders);
  if (!('outline' in answer)) throw new Error('no outline');
  expect(answer.outline.cut).toBe(true);
  const text = answer.outline.parts.join('');
  expect(utf8Length(text)).toBeLessThanOrEqual(MIB);
  expect(utf8Length(text)).toBeGreaterThan(MIB - 10 * KIB);
  expect(JSON.parse(`${text}]`)[0]).toMatchObject({ id: 700_000 });
  expect(await get(2, { ...orders, path: [249_999, 'id'] })).toMatchObject({ text: '949999' });
});

it('a copy has a limit', async () => {
  const answer = await get(2, { full: true });
  expect(textOf(answer)?.trimEnd()).toBe(RECORDS[2]?.text);
  const refused = await get(4, { full: true }).catch((error) => error);
  expect(refused).toMatchObject({
    code: 'too_large',
    message: files.tooLarge(data('17.8 MB'), data('16.8 MB')),
  });
});

it('cancel stops a record', async () => {
  await start(new DemoServer({ samples: [sample], delay: ({ op }) => (op === 'record.get' ? 1_000 : 0) }));
  const stopped = expect(get(0)).rejects.toMatchObject({ code: 'cancelled' });
  await tab.ask('cancel', { target: tab.lastId() });
  await stopped;
});

it('a hint is taken for an open view only', async () => {
  const view = await start(new DemoServer({ samples: [sample] }));
  const hint = { anchor: records[0]?.id ?? null, focus: true };
  expect(await tab.ask('view.hint', { view: view.id, ...hint })).toEqual({ re: tab.lastId() });
  await expect(tab.ask('view.hint', { view: 99, ...hint })).rejects.toMatchObject({ code: 'not_open' });
});
