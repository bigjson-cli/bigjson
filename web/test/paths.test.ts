import { describe, expect, it } from 'vitest';
import { nameAmong, pathInside, pathText, suggestedName } from '../src/paths.ts';
import type { ContainerPath, ValuePath, ViewKind, ViewRecord } from '../src/protocol/index.ts';

const record = (fields: Partial<ViewRecord>): ViewRecord => ({
  id: '8421376',
  at: 8_421_376,
  number: 6,
  bytes: 10,
  valid: true,
  text: '{}',
  ...fields,
});

describe('a path inside a record', () => {
  it.each<[string, ContainerPath, ViewKind, ViewRecord, ContainerPath | null]>([
    ['of the file', [], 'list', record({ number: null }), ['8421376', 'items', 3]],
    ['of a list', ['12', 'orders'], 'list', record({}), ['12', 'orders', 5, 'items', 3]],
    ['of an object', ['12'], 'object', record({ key: 'a b' }), ['12', 'a b', 'items', 3]],
    ['of a list, without its number', ['12'], 'list', record({ number: null, estimate: 6 }), null],
    ['of an object, without its key', ['12'], 'object', record({}), null],
  ])('%s', (_, path, kind, from, expected) => {
    expect(pathInside(path, kind, from, ['items', 3])).toEqual(expected);
  });
});

describe('a path as text', () => {
  it.each<[ValuePath, string]>([
    [['user', 'email'], 'user.email'],
    [['items', 0], 'items[0]'],
    [['user-agent'], '."user-agent"'],
    [['a"b'], '."a\\"b"'],
    [['headers', 'user-agent', 'and'], 'headers."user-agent".and'],
    [['And'], '.And'],
    [['true', 'x'], '.true.x'],
    [['2fa'], '."2fa"'],
    [[], '.'],
  ])('%j', (steps, text) => {
    expect(pathText(steps)).toBe(text);
  });
});

it('the name says what it is', () => {
  // As the server calls a download: the last extension is cut, whatever it is.
  const files: [string, string][] = [
    ['events.jsonl', 'events'],
    ['events.log', 'events'],
    ['a.b.json', 'a.b'],
    ['Data.NDJSON', 'Data'],
    ['data', 'data'],
    ['.hidden', '.hidden'],
  ];
  for (const [name, stem] of files) {
    for (const format of ['jsonl', 'json', 'csv', 'tsv'] as const) {
      expect(suggestedName(name, format, true)).toBe(`${stem}.filtered.${format}`);
      expect(suggestedName(name, format, false)).toBe(`${stem}.export.${format}`);
    }
  }
});

it('the name of a file is told from the same name in another folder', () => {
  const files = (...paths: string[]) =>
    paths.map((path) => ({ info: { path, name: path.slice(path.search(/[^\\/]*$/)) } }));
  const names = (...paths: string[]) => {
    const open = files(...paths);
    return open.map((file) => nameAmong(file, open));
  };
  expect(names('/a/u.jsonl', '/b/v.jsonl')).toEqual(['u.jsonl', 'v.jsonl']);
  expect(names('/a/u.jsonl', '/b/u.jsonl', '/b/v.jsonl')).toEqual(['a/u.jsonl', 'b/u.jsonl', 'v.jsonl']);
  expect(names('/a/x/u.jsonl', '/b/x/u.jsonl')).toEqual(['a/x/u.jsonl', 'b/x/u.jsonl']);
  // One lies above the other.
  expect(names('/u.jsonl', '/x/u.jsonl', '/a/x/u.jsonl')).toEqual(['/u.jsonl', '/x/u.jsonl', 'a/x/u.jsonl']);
  expect(names('C:\\a\\u.jsonl', 'C:\\b\\u.jsonl')).toEqual(['a\\u.jsonl', 'b\\u.jsonl']);
  // A copy has a name of its own.
  const copies = ['/c/1', '/c/2'].map((path) => ({ info: { path, name: 'stdin' } }));
  expect(copies.map((file) => nameAmong(file, copies))).toEqual(['stdin', 'stdin']);
});
