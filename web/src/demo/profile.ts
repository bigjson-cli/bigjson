// The field profile of a sample container, as `profile.get` answers it: a small
// stand-in for `crates/bigjson-core/src/profile.rs`.
import { pathText } from '../paths.ts';
import type { Field, Member, ProfileGetAnswer, TypeShare, ValueType } from '../protocol/index.ts';
import type { Container, DemoRecord } from './containers.ts';

/** A list with at most so many records is read whole. Otherwise so many places … */
const PLACES = 20;
/** … with so many records each. The real server takes 200 places. */
const PLACE_RECORDS = 100;
const MAX_DISTINCT = 50;
const TOP_VALUES = 12;
/** A format counts when so many of the field's texts fit it. */
const FORMAT_SHARE = 0.9;
/** An object with more members than this is profiled like a list: LISTED_MEMBERS_MAX. */
export const LISTED_MEMBERS_MAX = 1_000;

const FORMATS: Record<string, RegExp> = {
  email: /^[^\s@]+@[^\s@]+\.[^\s@]+$/,
  uuid: /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i,
  'date-time': /^\d{4}-\d\d-\d\dT\d\d:\d\d(:\d\d(\.\d+)?)?(Z|[+-]\d\d:\d\d)$/,
  url: /^https?:\/\/\S+$/,
  int: /^-?\d+$/,
};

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
      for (const [name, pattern] of Object.entries(FORMATS)) {
        if (pattern.test(value)) this.formats.set(name, (this.formats.get(name) ?? 0) + 1);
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

/** The positions of the records of the sample, of the first `count` records. */
function positions(count: number): number[] {
  if (count <= PLACES * PLACE_RECORDS) return Array.from({ length: count }, (_, i) => i);
  const step = (count - PLACE_RECORDS) / (PLACES - 1);
  return Array.from({ length: PLACES }, (_, place) => Math.floor(place * step)).flatMap((start) =>
    Array.from({ length: PLACE_RECORDS }, (_, i) => start + i),
  );
}

/** @param count  how many records of the container are known so far */
export function profileList(container: Container, count: number): ProfileGetAnswer {
  const root = new Node();
  const sample = positions(count);
  for (const position of sample) {
    const record = container.record(position);
    // A broken record has no value, and of a very large one only the start is here.
    if (record.valid === true) root.add(JSON.parse(record.text));
  }
  return {
    fields: fieldsOf(root, [], Math.max(1, root.seen)),
    suggestions: [],
    sampled: sample.length,
    whole: sample.length === container.count,
  };
}

/** An object with few members: they are reported one by one. */
export function profileObject(container: Container): ProfileGetAnswer {
  return {
    fields: [],
    members: Array.from({ length: container.count }, (_, i) => memberOf(container.record(i))),
    suggestions: [],
    sampled: container.count,
    whole: true,
  };
}

function memberOf(record: DemoRecord): Member {
  const inside = record.inside();
  const start = record.text.trimStart()[0];
  const type: ValueType =
    start === '{' ? 'object' : start === '[' ? 'array' : typeOf(JSON.parse(record.text) as unknown);
  return { id: record.id, key: record.key ?? '', type, children: inside ? inside.count : null };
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
      fields.push(fieldOf(child, path, base));
    }
    fields.push(...fieldsOf(child, path, records));
  }
  return fields;
}

function pathOf(names: Name[]): string {
  return names.reduce<string>((text, name) => {
    if (name === ITEMS) return `${text}[]`;
    const step = pathText([name]);
    return text && !step.startsWith('.') ? `${text}.${step}` : text + step;
  }, '');
}

function fieldOf(node: Node, names: Name[], base: number): Field {
  const top = [...(node.distinct ?? [])]
    .sort((a, b) => b[1] - a[1])
    .slice(0, TOP_VALUES)
    .map(([value, count]) => ({ value, share: Math.min(1, count / base) }));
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
