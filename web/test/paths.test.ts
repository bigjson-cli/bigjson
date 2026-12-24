import { describe, expect, it } from 'vitest';
import { pathInside, pathText, suggestedName } from '../src/paths.ts';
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

describe('the name of an export', () => {
  // As the server calls a download: the last extension is cut, whatever it is.
  it.each([
    ['events.jsonl', 'events.filtered.jsonl'],
    ['events.log', 'events.filtered.jsonl'],
    ['a.b.json', 'a.b.filtered.jsonl'],
    ['Data.NDJSON', 'Data.filtered.jsonl'],
    ['data', 'data.filtered.jsonl'],
    ['.hidden', '.hidden.filtered.jsonl'],
  ])('%s', (name, suggested) => {
    expect(suggestedName(name)).toBe(suggested);
  });
});
