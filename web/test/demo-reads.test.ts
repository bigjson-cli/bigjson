// What the demo server finds out about a condition without testing it, for each form
// of one filter syntax: the fields that it reads, what a record that is not read says,
// and the rest of a stage.
import { describe, expect, it } from 'vitest';
import { compile, type Tested } from '../src/demo/evaluate.ts';
import { fieldsOf, readField } from '../src/demo/fieldindexes.ts';
import { TESTED_BYTES } from '../src/demo/limits.ts';
import { DemoServer } from '../src/demo/server.ts';
import { conditionOf, joinedText } from '../src/demo/stages.ts';
import { utf8Length } from '../src/demo/text.ts';
import { until } from './backend.ts';
import { connect } from './connect.ts';
import { fileOf } from './view.ts';

const read = (text: string) => {
  const { fields, isWhole } = fieldsOf(text);
  return [fields.map((names) => names.join('.')), isWhole];
};

describe('the fields that a condition reads', () => {
  it.each<[string, string[], boolean]>([
    ['$record.user == 1', ['user'], false],
    ['any(items, owner == $record.user)', ['items', 'user'], false],
    ['any(items, any(tags, . == $record.user.id))', ['items', 'user.id'], false],
    ['any(items, $record == 1)', ['items'], true],
    ['any(items, $record[0] == 1)', ['items'], true],
    ['any(items, $raw contains "x")', ['items'], true],
    ['any(items, "x" and $index == 1 and $name == "a")', ['items'], false],
    ['sum(items, price * $record.rate) > 1', ['items', 'rate'], false],
    ['a + b * -c == 1', ['a', 'b', 'c'], false],
    ['json(payload).status == 500', ['payload'], false],
    ['any(json(p).items, . == $record.q)', ['p', 'q'], false],
    ['any(items, json(. + $record.z).a)', ['items', 'z'], false],
    ['number(a) + len(text(b)) > 1', ['a', 'b'], false],
    ['.[0] == 1', [], true],
  ])('%s', (text, fields, isWhole) => {
    expect(read(text)).toEqual([fields, isWhole]);
  });

  it('a field to index is one of the record itself', () => {
    expect(readField('user.email')).toEqual(['user', 'email']);
    for (const text of ['$record.user', 'json(a).b', '.[0]', '-a']) expect(() => readField(text)).toThrow();
  });
});

const tested = (raw: string, state: 'read' | 'large'): Tested => {
  const facts = { line: 1, bytes: utf8Length(raw), raw };
  if (state === 'large') return { ...facts, state: 'large' };
  try {
    return { ...facts, state: 'valid', value: JSON.parse(raw) as unknown };
  } catch {
    return { ...facts, state: 'broken' };
  }
};

describe('a record that is not read', () => {
  const forms = [
    '$record.a == 1',
    'any(items, owner == $record.user)',
    'any(items, $index == 0)',
    'any(o, $name == "a")',
    'sum(a, x) > 1',
    'number(a) == 1',
    'text(a) == "1"',
    'json(a).b == 1',
    'exists(.[0])',
    'a + $line == 2',
    'sum(a, $line) + $bytes > 0',
  ];

  it.each(forms)('%s is unknown, also with not', (condition) => {
    for (const text of [condition, `not (${condition})`]) {
      expect(compile(text).test(tested('{"a":', 'read'))).toBeNull();
      expect(compile(text).test(tested('{"a":1}', 'large'))).toBeNull();
    }
  });

  it('the steps behind json read nothing of the record', () => {
    expect(compile('missing(json($raw).a)').test(tested('{', 'read'))).toBe(true);
    expect(compile('missing(json($raw).a)').test(tested('{}', 'large'))).toBeNull();
    expect(compile('json("1") == 1').test(tested('{', 'read'))).toBe(true);
  });

  it.each(['$line + 1 == 2', '-$bytes < 0'])('%s is known', (condition) => {
    expect(compile(condition).test(tested('{', 'read'))).toBe(true);
    expect(compile(condition).test(tested('{}', 'large'))).toBe(true);
  });
});

describe('the rest of a stage', () => {
  const records = [
    tested('{"a":1,"items":[{"x":1}]}', 'read'),
    tested('{"a":2,"p":"{\\"b\\":1}"}', 'read'),
    tested('{"a":', 'read'),
    // One that is too large has more bytes than are tested.
    { ...tested('{"a":1}', 'large'), bytes: TESTED_BYTES + 1 },
  ];

  it.each([
    '$record.a == 1',
    'any(items, x == $record.a and $index == 0)',
    '(a + 1) * 2 > 5',
    'a - 1 == 0 and $line == 1',
    'sum(items, x) == 1 or $bytes < 0',
    'json(p).b == 1 and $bytes > 0',
    'json($raw).a == 1',
    'number(a) == 1 or not (-a < 0)',
  ])('of %s is what the link says', (text) => {
    const within = [{ text, rest: true }];
    const links = conditionOf('', within);
    const asOne = compile(joinedText(within));
    for (const record of records) {
      // The copy says false where the link cannot say.
      expect([record.raw, asOne.test(record) === true]).toEqual([record.raw, links?.test(record) === true]);
    }
  });
});

describe('what the rest of a stage still asks', () => {
  const rest = (text: string) => joinedText([{ text, rest: true }]);

  it('takes `$index` for no place of the record', () => {
    expect(rest('any(json("[1]"), $index == 0)')).toContain(`$bytes > ${TESTED_BYTES}`);
    expect(rest('any(json("[1]"), $line == 0)')).not.toContain(`$bytes > ${TESTED_BYTES}`);
  });

  it('takes the steps behind `json` for no path', () => {
    expect(rest('json($raw).a == 1')).not.toContain('$valid');
    expect(rest('json(p).a == 1')).toContain('$valid == false');
  });
});

describe('the pass over the records', () => {
  const lines = [
    '{"user":"u","items":[{"owner":"u","price":2}],"o":{"b":1,"1":2},"p":"{\\"a\\":1}"}',
    '{"user":"u","items":[{"owner":"v","price":5}],"o":{},"p":"no"}',
    '{"user":"v","items":[],"o":{"1":2},"p":"{\\"a\\":2}"}',
  ];

  it.each<[string, number]>([
    ['any(items, owner == $record.user)', 1],
    ['any(o, $name == "1" and $index == 1)', 1],
    ['sum(items, price * 2) == 10', 1],
    ['json(p).a >= 1', 2],
    ['number(text(len(items))) == 0', 1],
  ])('counts %s', async (text, matched) => {
    const tab = connect(new DemoServer({ samples: [fileOf(lines)] }));
    await tab.ask('view.open', { file: 1, container: [], spec: { mode: 'filter', text } });
    await until(() => tab.events.some((event) => event.ev === 'view.count' && event.done), 'the count');
    expect(tab.events.findLast((event) => event.ev === 'view.count')).toMatchObject({ matched, broken: 0 });
    tab.transport.close();
  });
});
