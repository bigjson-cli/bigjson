// The made-up places of the sample records must fit together as in a real file.
import { describe, expect, it } from 'vitest';
import { type Container, layOut, wholeText } from '../src/demo/containers.ts';
import { SAMPLE_FILES } from '../src/demo/data.ts';
import { utf8Length } from '../src/demo/text.ts';

const files = SAMPLE_FILES.map((sample) => ({ name: sample.name, sample, ...layOut(sample) }));

function rootOf(name: string): Container {
  const file = files.find((other) => other.name === name);
  if (!file) throw new Error(name);
  return file.root;
}

const orders = rootOf('orders.json').record(2).inside() as Container;
const longLists: [string, Container, number][] = [
  ['events-2026-12.jsonl', rootOf('events-2026-12.jsonl'), 1],
  ['orders in orders.json', orders, 6],
  ['users.jsonl', rootOf('users.jsonl'), 1],
  ['clickstream-2026.jsonl', rootOf('clickstream-2026.jsonl'), 1],
];

it.each(files)('$name has nearly the size of its label', ({ sample, size }) => {
  const [number, unit] = sample.sizeLabel.split(' ');
  const label = Number(number) * (unit === 'GB' ? 1e9 : 1e6);
  expect(Math.abs(size / label - 1)).toBeLessThan(0.01);
});

describe.each(longLists)('%s', (_, list, gap) => {
  const runs = [0, Math.floor(list.count / 2), list.count - 200];

  it.each(runs)('records follow each other from %i on', (from) => {
    for (let i = from; i < from + 199; i++) {
      const record = list.record(i);
      const next = list.record(i + 1);
      expect(record.id).toBe(String(record.at));
      expect(record.bytes).toBe(utf8Length(record.text));
      const free = next.at - (record.at + record.bytes);
      if (gap === 1) expect(free).toBe(1);
      else expect(free).toBeGreaterThanOrEqual(gap);
    }
  });

  it('starts and ends with its first and last record', () => {
    const first = list.record(0);
    const last = list.record(list.count - 1);
    expect(first.at).toBe(gap === 1 ? list.start : list.start + 6);
    if (gap === 1) expect(last.at + last.bytes + 1).toBe(list.end);
    else expect(last.at + last.bytes).toBeLessThan(list.end);
  });

  it('finds a record by its offset', () => {
    for (const i of [0, 1, 63, 64, 65, list.count - 1]) {
      const { at } = list.record(i);
      expect(list.indexFrom(at)).toBe(i);
      expect(list.indexFrom(at + 1)).toBe(i + 1);
    }
    expect(list.indexFrom(list.end)).toBe(list.count);
  });
});

describe('orders.json', () => {
  const root = rootOf('orders.json');

  it('has its members where the text of the file would have them', () => {
    const [date, meta, list] = [root.record(0), root.record(1), root.record(2)];
    const start = [
      '{',
      `  "generated_at": ${date.text},`,
      `  "meta": ${meta.text},`,
      '  "orders": [',
      `    ${orders.record(0).text}`,
    ].join('\n');
    expect(start.indexOf('"generated_at"')).toBe(date.at);
    expect(start.indexOf('"meta"')).toBe(meta.at);
    expect(start.indexOf('"orders"')).toBe(list.at);
    expect(start.indexOf('[')).toBe(orders.start);
    expect(start.indexOf('{"id"')).toBe(orders.record(0).at);
    expect(list.bytes).toBe(orders.end - orders.start);
    expect(root.end).toBe(orders.end + 2); // a line end and `}`
  });

  it('has the whole text of a list for whoever reads it', () => {
    expect(wholeText(root.record(1))).toBe(root.record(1).text);
    // Above 64 MiB nobody does.
    expect(wholeText(root.record(2))).toBeNull();
    const sample = SAMPLE_FILES.find(({ name }) => name === 'orders.json');
    if (!Array.isArray(sample?.content)) throw new Error('no document');
    const content = sample.content.map((member) =>
      typeof member.value === 'string' ? member : { ...member, value: { ...member.value, count: 200 } },
    );
    const list = layOut({ ...sample, content }).root.record(2);
    const text = wholeText(list) ?? '';
    expect(text.startsWith(list.text)).toBe(true);
    expect(utf8Length(text)).toBe(list.bytes);
    expect(JSON.parse(text)).toHaveLength(200);
  });

  it('has containers inside its records', () => {
    const order = orders.record(5);
    const lines = order.inside()?.record(6).inside();
    expect(order.inside()?.kind).toBe('object');
    expect(order.inside()?.record(6).key).toBe('lines');
    expect(lines?.kind).toBe('list');
    const offset = order.text.indexOf('"lines":');
    const before = utf8Length(order.text.slice(0, offset));
    expect(order.inside()?.record(6).at).toBe(order.at + before);
    expect(lines?.start).toBe(order.at + before + '"lines":'.length);
    expect(root.record(0).inside()).toBeNull();
  });
});

it('a text is as long as its bytes in UTF-8', () => {
  const texts = [
    '',
    'plain',
    'é',
    'ß€',
    '\u{1f600}',
    'a\u{1f600}b',
    '\ud83d',
    '\ude00x',
    '\ud83d\ud83d\ude00',
    '\0\x7f\x80\u07ff\u0800\uffff',
  ];
  for (const text of texts) expect(utf8Length(text)).toBe(new TextEncoder().encode(text).length);
});
