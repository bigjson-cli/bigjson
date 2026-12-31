// The forms of the messages. The program reads no message in which a field is missing or has a
// value of another kind, and says so before it looks at anything else.
import type { Op } from '../transport.ts';

type Check = (value: unknown) => boolean;
type Fields = Record<string, Check>;

const text: Check = (value) => typeof value === 'string';
const flag: Check = (value) => typeof value === 'boolean';
const real: Check = (value) => typeof value === 'number';
const whole: Check = (value) => Number.isInteger(value);
const count: Check = (value) => whole(value) && (value as number) >= 0;
const anything: Check = () => true;
const oneOf =
  (...all: unknown[]): Check =>
  (value) =>
    all.includes(value);
const either =
  (...checks: Check[]): Check =>
  (value) =>
    checks.some((check) => check(value));
const listOf =
  (check: Check): Check =>
  (value) =>
    Array.isArray(value) && value.every(check);
/** It can be left out, and then has a value of its own. */
const absentOr = (check: Check): Check => either(oneOf(undefined), check);
/** It can be `null`, too. */
const maybe = (check: Check): Check => either(oneOf(undefined, null), check);
/** It must be there. */
const orNull = (check: Check): Check => either(oneOf(null), check);

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
/** The first field that is wrong. */
const wrongOf = (fields: Fields, value: Record<string, unknown>): string | undefined =>
  Object.keys(fields).find((name) => !fields[name]?.(value[name]));
const object =
  (fields: Fields): Check =>
  (value) =>
    isObject(value) && wrongOf(fields, value) === undefined;
/** Its field `tag` says which fields it has. */
const tagged =
  (tag: string, kinds: Record<string, Fields>): Check =>
  (value) => {
    const kind = isObject(value) ? value[tag] : undefined;
    return typeof kind === 'string' && Object.hasOwn(kinds, kind) && object(kinds[kind] as Fields)(value);
  };
/** It has one of these fields, and nothing else. */
const single =
  (fields: Fields): Check =>
  (value) => {
    const [name, ...more] = isObject(value) ? Object.keys(value) : [];
    if (name === undefined || more.length > 0 || !Object.hasOwn(fields, name)) return false;
    return fields[name]?.((value as Record<string, unknown>)[name]) ?? false;
  };

const path = listOf(either(text, count));
const inFile = { file: count };
const inList = { file: count, container: path };
const as = maybe(oneOf('jsonl', 'json'));
const format = oneOf('jsonl', 'json', 'csv', 'tsv');
const searchIn = maybe(single({ path: text, key: text }));
const within = listOf(object({ text, rest: absentOr(flag), search: absentOr(flag), in: searchIn }));
const spec = tagged('mode', {
  filter: { text, within: absentOr(within) },
  schema: { schema: text, show: oneOf('violations', 'matches'), kind: maybe(text), within: absentOr(within) },
});
const more = absentOr(listOf(count));
const query = { query: maybe(text), missing: maybe(either(oneOf('omit'), single({ value: text }))) };

const action = tagged('op', {
  set: { path: text, text },
  remove: { path: text },
  rename: { path: text, to: text },
  delete: {},
});
const record = { container: path, id: text };
const change = tagged('kind', {
  set: { ...record, path, text },
  rename: { ...record, path, to: text, nth: maybe(count) },
  replace: { ...record, text },
  insert: { container: path, after: orNull(text), text },
  duplicate: record,
  delete: record,
  bulk: { view: count, action },
});
const stageChange = tagged('kind', {
  add: { parent: maybe(count), text, rest: absentOr(flag) },
  edit: { stage: count, text },
  rename: { stage: count, name: maybe(text) },
  delete: { stage: count },
});

const anchor = maybe(object({ id: text, line: count, px: real }));
const stage = {
  id: count,
  parent: maybe(count),
  name: maybe(text),
  text,
  rest: absentOr(flag),
  anchor,
  fraction: real,
};
const place = {
  ...{ file: text, container: path, filter: maybe(text), search: maybe(text), query: maybe(text) },
  ...{ searchIn, anchor, fraction: real },
  ...{ stages: absentOr(listOf(object(stage))), stage: maybe(count) },
};

const entry = object({ text, starred: flag });
const nothing = object({});
const depth = maybe((value) => count(value) && (value as number) < 2 ** 32);
const PREFS: Fields = {
  ...{ theme: oneOf('dark', 'light'), wrap: flag, colours: flag, depth },
  filterView: oneOf('code', 'tree'),
  ...{ historyUse: text, historyStar: entry, historyClear: nothing },
  ...{ queryUse: text, queryStar: entry, queryClear: nothing },
};

const SHAPES: Record<Op, Fields> = {
  hello: {},
  'prefs.get': {},
  'prefs.set': { key: oneOf(...Object.keys(PREFS)), value: anything },
  'fs.list': { path: text, all: flag },
  'fs.complete': { prefix: text },
  'fs.recent': {},
  'fs.locate': { name: text, size: count, mtime: whole, head: maybe(text), tail: maybe(text) },
  'file.open': { path: text, as },
  'file.close': { ...inFile, drop: maybe(count) },
  'file.show': inFile,
  'file.reload': { ...inFile, drop: maybe(count), as },
  'view.open': {
    ...inList,
    spec: orNull(spec),
  },
  'view.window': {
    ...{ view: count, from: single({ id: text, fraction: real, number: count }) },
    ...{ dir: oneOf(1, -1), count, inclusive: flag, whole: absentOr(flag) },
  },
  'view.hint': { view: count, anchor: orNull(text), keep: absentOr(listOf(text)), focus: absentOr(flag) },
  'view.close': { view: count },
  'tally.open': { files: listOf(object({ ...inFile, schema: maybe(text) })), spec },
  'tally.close': { tally: count },
  'record.get': { ...inList, record: text, path: absentOr(path), full: absentOr(flag) },
  'profile.get': { ...inList, more },
  analyze: { ...inList, more, text, cursor: count, tree: absentOr(flag) },
  export: {
    more,
    ...{ view: count, format, path: maybe(text), overwrite: absentOr(flag), ...query },
    ...{ guard: maybe(flag), excel: absentOr(flag) },
  },
  'query.analyze': { ...inList, text, cursor: count, format: maybe(format) },
  'export.preview': { view: count, format, ...query, guard: maybe(flag) },
  cancel: { target: count },
  'session.list': {},
  'session.open': { session: orNull(text), force: absentOr(flag) },
  'session.create': { name: text, files: oneOf('current', 'none'), force: absentOr(flag) },
  'session.rename': { session: text, name: text },
  'session.duplicate': { session: text, name: text },
  'session.delete': { session: text },
  'session.save': {
    session: maybe(text),
    view: object({
      ...{ active: maybe(text), places: listOf(object(place)) },
      ...{
        chosen: absentOr(listOf(text)),
        wanted: maybe(object({ search: absentOr(text), searchIn, filter: absentOr(text) })),
      },
    }),
  },
  'session.mend': { files: listOf(text), how: oneOf('open', 'move', 'remove'), path: maybe(text) },
  'index.list': inList,
  'index.create': { ...inList, fields: listOf(text) },
  'index.rebuild': { ...inFile, drop: maybe(count) },
  'index.stop': inList,
  'index.delete': { ...inList, fields: listOf(text) },
  'stages.get': inList,
  'stages.change': { ...inList, change: stageChange },
  'stages.text': { within },
  'storage.get': {},
  'storage.clear': { what: oneOf('cache', 'copies', 'unused') },
  'change.add': { ...inFile, change, rev: maybe(count) },
  'change.undo': { ...inFile, seq: maybe(count) },
  'change.redo': inFile,
  'change.discard': inFile,
  'change.revert': { ...inFile, seq: count, rev: maybe(count) },
  'change.list': { ...inFile, before: maybe(count) },
  'changes.export': inFile,
  'bulk.preview': { view: count, action },
  'container.find': { ...inList, record: text, path, rev: maybe(count) },
  'container.named': { ...inFile, name: text },
  save: { ...inFile, force: absentOr(flag) },
  'save.as': { ...inFile, path: text, overwrite: absentOr(flag) },
  'schema.infer': inList,
};

/** Half of a surrogate pair that stands alone, in the way in which `JSON.stringify` writes it. */
const hasHalfPair = (value: unknown): boolean => {
  if (typeof value === 'string') return /\p{Surrogate}/u.test(value);
  return typeof value === 'object' && value !== null && Object.entries(value).flat().some(hasHalfPair);
};

/** What is wrong with the form of a request, in the words of a library. `null`: nothing. */
export function faultIn(message: { op: string }): string | null {
  const { op } = message;
  if (!Object.hasOwn(SHAPES, op)) {
    return `unknown variant \`${op}\``; // not a text: the words of a library
  }
  const fields = message as unknown as Record<string, unknown>;
  let wrong = wrongOf(SHAPES[op as Op], fields);
  if (op === 'prefs.set') wrong ??= PREFS[fields.key as string]?.(fields.value) ? undefined : 'value';
  if (wrong !== undefined) return `\`${wrong}\``;
  // not a text: the words of a library
  return hasHalfPair(message) ? 'lone surrogate' : null;
}
