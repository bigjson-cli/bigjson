// The field profile of a sample container, as `profile.get` answers it: a small
// stand-in for `crates/bigjson-core/src/profile.rs`.
import { pathText } from '../paths.ts';
import type {
  Field,
  Member,
  ProfileGetAnswer,
  Suggestion,
  SuggestionGroup,
  TypeShare,
  ValueType,
} from '../protocol/index.ts';
import { type DemoRecord, wholeText } from './containers.ts';
import { FORMATS } from './evaluate.ts';
import type { DemoRow, DemoRows } from './overlay.ts';

/** So many places are looked at in a list that is not read whole. The real server takes 200. */
const PLACES = 20;
/** A list with at most so many records is read whole. Several lists share them, by their bytes … */
const SAMPLE_RECORDS = 2_000;
/** … and each has so many at least. */
const LEAST_RECORDS = 20;
const MAX_DISTINCT = 50;
const TOP_VALUES = 12;
/** A format counts when so many of the field's texts fit it. */
const FORMAT_SHARE = 0.9;
/** An object with more members than this is profiled like a list: LISTED_MEMBERS_MAX. */
export const LISTED_MEMBERS_MAX = 1_000;

/** Those that a profile looks for. */
const PROFILE_FORMATS = ['email', 'uuid', 'date-time', 'url', 'int'];

/** The step of a path that stands for every item of an array. */
const ITEMS = Symbol('[]');
type Name = string | typeof ITEMS;

class Node {
  seen = 0;
  readonly types = new Map<ValueType, number>();
  readonly children = new Map<Name, Node>();
  /** `null` once there are too many different values. */
  distinct: Map<string, number> | null = new Map();
  readonly numbers: number[] = [];
  strings = 0;
  /** Empty texts, arrays and objects. */
  empty = 0;
  readonly formats = new Map<string, number>();

  child(name: Name): Node {
    let node = this.children.get(name);
    if (!node) {
      node = new Node();
      this.children.set(name, node);
    }
    return node;
  }

  add(value: unknown): void {
    this.seen += 1;
    const type = typeOf(value);
    this.types.set(type, (this.types.get(type) ?? 0) + 1);
    if (value === '' || (typeof value === 'object' && value && Object.keys(value).length === 0))
      this.empty += 1;
    if (type === 'object') {
      for (const [key, inside] of Object.entries(value as object)) this.child(key).add(inside);
    } else if (type === 'array') {
      for (const item of value as unknown[]) this.child(ITEMS).add(item);
    } else {
      this.#addScalar(value as string | number | boolean | null);
    }
  }

  #addScalar(value: string | number | boolean | null): void {
    if (typeof value === 'number') this.numbers.push(value);
    if (typeof value === 'string') {
      this.strings += 1;
      for (const name of PROFILE_FORMATS) {
        if (FORMATS[name]?.(value)) this.formats.set(name, (this.formats.get(name) ?? 0) + 1);
      }
    }
    if (!this.distinct) return;
    const text = JSON.stringify(value);
    this.distinct.set(text, (this.distinct.get(text) ?? 0) + 1);
    if (this.distinct.size > MAX_DISTINCT) this.distinct = null;
  }
}

function typeOf(value: unknown): ValueType {
  if (value === null) return 'null';
  if (Array.isArray(value)) return 'array';
  if (typeof value === 'number') return Number.isInteger(value) ? 'integer' : 'number';
  return typeof value as 'string' | 'boolean' | 'object';
}

/** The positions of the records of the sample, of the first `count` records: `most` at the most. */
function positions(count: number, most = SAMPLE_RECORDS): number[] {
  if (count <= most) return Array.from({ length: count }, (_, i) => i);
  const together = Math.floor(most / PLACES);
  const step = (count - together) / (PLACES - 1);
  return Array.from({ length: PLACES }, (_, place) => Math.floor(place * step)).flatMap((start) =>
    Array.from({ length: together }, (_, i) => start + i),
  );
}

function treeOf(records: DemoRecord[]): Node {
  const root = new Node();
  for (const record of records) {
    // A broken record has no value, and a very large one is not read.
    const text = record.valid === false ? null : wholeText(record);
    if (text !== null) root.add(JSON.parse(text));
  }
  return root;
}

/** The records at some positions as they look now, with the new ones that follow them. */
function rowsAt(rows: DemoRows, indexes: readonly number[]): DemoRow[] {
  const newRows = (index: number) => rows.newsAfter(index).flatMap((id) => rows.newRow(id) ?? []);
  const found = indexes.flatMap((index) => [rows.at(index), ...newRows(index)]);
  return [...newRows(-1), ...found].filter(({ state }) => state !== 'deleted');
}

/** A list, and how many of its records are known so far. */
export interface KnownList {
  rows: DemoRows;
  count: number;
}

/** @param count  how many records of the container are known so far */
export const profileList = (rows: DemoRows, count: number): ProfileGetAnswer =>
  profileLists([{ rows, count }]);

/** One profile of the records of several lists. A field that only a later one has comes behind. */
export function profileLists(lists: readonly KnownList[]): ProfileGetAnswer {
  const sizeOf = ({ rows: { container } }: KnownList) => container.end - container.start;
  const bytes = lists.reduce((sum, list) => sum + sizeOf(list), 0);
  // As one list: when all of them fit, all are read.
  const fits = lists.reduce((sum, { count }) => sum + count, 0) <= SAMPLE_RECORDS;
  let isWhole = true;
  const sample = lists.flatMap((list) => {
    const { rows, count } = list;
    const share = Math.floor((SAMPLE_RECORDS * sizeOf(list)) / Math.max(1, bytes));
    const indexes = positions(count, fits ? SAMPLE_RECORDS : Math.max(LEAST_RECORDS, share));
    isWhole &&= indexes.length === rows.container.count;
    return rowsAt(rows, indexes).map(({ record }) => record);
  });
  const root = treeOf(sample);
  return {
    fields: fieldsOf(root, [], Math.max(1, root.seen)),
    suggestions: suggestionsOf(root, sample),
    sampled: sample.length,
    whole: isWhole,
  };
}

/** An object with few members: they are reported one by one. */
export function profileObject(rows: DemoRows): ProfileGetAnswer {
  const all = rowsAt(rows, positions(rows.container.count));
  const records = all.map(({ record }) => record);
  return {
    fields: [],
    members: all.map(memberOf),
    suggestions: suggestionsOf(treeOf(records), records),
    sampled: records.length,
    whole: true,
  };
}

function memberOf({ id, record }: DemoRow): Member {
  const inside = record.inside();
  const start = record.text.trimStart()[0];
  const type: ValueType =
    start === '{' ? 'object' : start === '[' ? 'array' : typeOf(JSON.parse(record.text) as unknown);
  return { id, key: record.key ?? '', type, children: inside ? inside.count : null };
}

/** Depth first. `items[]` itself is left out when it only holds other fields. */
function fieldsOf(node: Node, names: Name[], records: number): Field[] {
  const fields: Field[] = [];
  const inArray = names.includes(ITEMS);
  // Inside arrays a share per record means little: it is a share of the objects around.
  const around = node.types.get('object') ?? node.seen;
  for (const [name, child] of node.children) {
    const path: Name[] = [...names, name];
    if (name !== ITEMS || child.children.size === 0) {
      const base = name === ITEMS ? child.seen : inArray ? around : records;
      // The value of an item is counted for its list, so it can have a share above 1.
      const lists = node.types.get('array') ?? 1;
      fields.push(fieldOf(child, path, base, name === ITEMS ? lists : base));
    }
    fields.push(...fieldsOf(child, path, records));
  }
  return fields;
}

/** As a condition reads it, which has the dot of the record itself before a bracket. */
function pathOf(names: Name[]): string {
  return names.reduce<string>((text, name) => {
    if (name === ITEMS) return `${text || '.'}[]`;
    const step = pathText([name]);
    return text && !step.startsWith('.') ? `${text}.${step}` : text + step;
  }, '');
}

/** `base`: what the field is a share of. `valueBase`: the same for each of its values. */
function fieldOf(node: Node, names: Name[], base: number, valueBase: number): Field {
  const top = [...(node.distinct ?? [])]
    .sort((a, b) => b[1] - a[1])
    .slice(0, TOP_VALUES)
    .map(([value, count]) => ({ value, share: count / valueBase }));
  const best = [...node.formats].sort((a, b) => b[1] - a[1])[0];
  const share = best && node.strings ? best[1] / node.strings : 0;
  const numbers = node.numbers.toSorted((a, b) => a - b);
  const at = (q: number) => String(numbers[Math.min(numbers.length - 1, Math.floor(q * numbers.length))]);
  return {
    path: pathOf(names),
    inArray: names.includes(ITEMS),
    presence: Math.min(1, node.seen / base),
    types: typeShares(node),
    top,
    ...(numbers.length > 0 && { numbers: { min: at(0), median: at(0.5), p95: at(0.95), max: at(1) } }),
    ...(best && share >= FORMAT_SHARE && { format: { name: best[0], share } }),
  };
}

function typeShares(node: Node): TypeShare[] {
  const counts = new Map(node.types);
  const fractions = counts.get('number');
  // 12 and 12.5 are one type.
  if (fractions !== undefined) {
    counts.set('number', fractions + (counts.get('integer') ?? 0));
    counts.delete('integer');
  }
  return [...counts].sort((a, b) => b[1] - a[1]).map(([type, count]) => ({ type, share: count / node.seen }));
}

// ------------------------------------------------------------- suggestions
// The rules of `profile.js` of the approved preview (UI reference, section 5).

const GROUPS = [
  'values',
  'missing',
  'types',
  'formats',
  'numbers',
  'empties',
  'broken',
  'large',
] satisfies SuggestionGroup[];
const VALUES_PER_FIELD = 4;
/** In more records than this share, and in less than the rest, a field counts as missing in some. */
const RARE = 0.005;

/** The conditions worth trying, by group. A share is that of the sampled records that match. */
function suggestionsOf(root: Node, sample: DemoRecord[]): Suggestion[] {
  const found: Suggestion[] = [];
  const add = (group: SuggestionGroup, text: string, matches: number, field: string | null) => {
    if (matches > 0) found.push({ group, text, share: matches / sample.length, field });
  };
  suggestInside(root, [], root.seen, add);
  add('broken', '$valid == false', sample.filter(({ valid }) => valid === false).length, null);
  if (sample.length > 100) {
    const sizes = sample.map(({ bytes }) => bytes).toSorted((a, b) => a - b);
    const limit = sizes[Math.floor(0.99 * sizes.length)] ?? 0;
    add('large', `$bytes > ${limit}`, sizes.filter((size) => size > limit).length, null);
  }
  return GROUPS.flatMap((group) => found.filter((suggestion) => suggestion.group === group));
}

type Add = (group: SuggestionGroup, text: string, matches: number, field: string) => void;

/** Fields inside arrays get none. */
function suggestInside(node: Node, names: Name[], records: number, add: Add): void {
  for (const [name, child] of node.children) {
    if (name === ITEMS) continue;
    const path = [...names, name];
    const field = pathOf(path);
    suggestFor(child, name, field, records, (group, text, matches) => add(group, text, matches, field));
    suggestInside(child, path, records, add);
  }
}

function suggestFor(
  node: Node,
  name: string,
  path: string,
  records: number,
  add: (group: SuggestionGroup, text: string, matches: number) => void,
): void {
  const { distinct, seen, strings, empty, numbers } = node;
  if (distinct && distinct.size > 1 && distinct.size <= TOP_VALUES) {
    const rarestFirst = [...distinct]
      .filter(([value]) => value !== 'null' && value !== '""' && value.length <= 60)
      .toSorted((a, b) => a[1] - b[1]);
    for (const [value, count] of rarestFirst.slice(0, VALUES_PER_FIELD))
      add('values', `${path} == ${value}`, count);
  }
  const presence = seen / records;
  if (presence > RARE && presence < 1 - RARE) add('missing', `missing(${path})`, records - seen);
  const [, ...others] = typeShares(node).filter(({ type }) => type !== 'null');
  for (const { type, share } of others) {
    // not a text: a filter
    add('types', `${path} is ${type === 'integer' ? 'number' : type}`, Math.round(share * seen));
  }
  const [best] = [...node.formats].toSorted((a, b) => b[1] - a[1]);
  if (best && others.length === 0 && best[1] >= FORMAT_SHARE * strings && best[1] < strings) {
    // not a text: a filter
    add('formats', `not (${path} is ${best[0]})`, records - best[1]);
  }
  if (numbers.length > 0 && distinct === null && !/(^|_)id$/.test(name)) {
    const sorted = numbers.toSorted((a, b) => a - b);
    const p95 = sorted[Math.floor(0.95 * sorted.length)] ?? 0;
    add('numbers', `${path} > ${p95}`, numbers.filter((n) => n > p95).length);
    add('numbers', `${path} == 0`, numbers.filter((n) => n === 0).length);
    add('numbers', `${path} < 0`, numbers.filter((n) => n < 0).length);
  }
  add('empties', `${path} == null`, node.types.get('null') ?? 0);
  if (node.types.has('array')) add('empties', `len(${path}) == 0`, empty);
  else if (strings > 0) add('empties', `${path} == ""`, empty);
}
