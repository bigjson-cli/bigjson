// The query language of the demo server, part 3: the values, and what every part of a query
// does with them (Queries reference, sections 4, 6 and 14).
//
// A value of a record is not made with `JSON.parse`: its digits, its escapes, the order of
// its members and a name that occurs twice stay as they are written.
import { FORMATS } from '../evaluate.ts';
import { QUERY_STEPS, QUERY_VALUE_DEPTH } from '../limits.ts';
import { utf8Length } from '../text.ts';
import { wellFormed } from './lexer.ts';
import { Double, doubleOf, type NumberValue, numberOf, orderOfNumbers, writeNumber } from './number.ts';
import type { Kind } from './parser.ts';

/** A number of a record. */
export class WrittenNumber {
  readonly written: string;
  #value: NumberValue | undefined;
  constructor(written: string) {
    this.written = written;
  }
  read(budget: Budget): NumberValue {
    if (this.#value === undefined) {
      budget.read(this.written);
      this.#value = numberOf(this.written);
    }
    return this.#value;
  }
}

/** A text of a record that has escapes. Any other one is a string, and written the same. */
export class WrittenText {
  readonly written: string;
  #text: string | undefined;
  constructor(written: string) {
    this.written = written;
  }
  read(budget: Budget): string {
    if (this.#text === undefined) {
      budget.read(this.written);
      this.#text = decode(this.written);
    }
    return this.#text;
  }
}

const decode = (written: string): string => wellFormed(JSON.parse(written) as string);

/** A list. `written` is there when it is one of the record. */
export class List {
  readonly items: readonly Value[];
  readonly written: string | undefined;
  /** How many made lists and objects are around each other, this one included. */
  readonly depth: number;

  constructor(items: readonly Value[], written?: string) {
    this.items = items;
    this.written = written;
    this.depth = written === undefined ? depthAround(items) : 0;
  }
}

/** An object. The names keep their first place, and have their last value. */
export class Members {
  readonly members: ReadonlyMap<string, Value>;
  readonly written: string | undefined;
  readonly depth: number;

  constructor(members: ReadonlyMap<string, Value>, written?: string) {
    this.members = members;
    this.written = written;
    this.depth = written === undefined ? depthAround(members.values()) : 0;
  }
}

/** `undefined` is a value that is not there. */
export type Value =
  undefined | null | boolean | string | NumberValue | WrittenNumber | WrittenText | List | Members;

/** The same without the way it is written. */
export type Plain = Exclude<Value, WrittenNumber | WrittenText>;

function depthAround(values: Iterable<Value>): number {
  let inner = 0;
  for (const value of values) {
    if (value instanceof List || value instanceof Members) inner = Math.max(inner, value.depth);
  }
  if (inner >= QUERY_VALUE_DEPTH) throw new Stop();
  return inner + 1;
}

// ------------------------------------------------------------------ limits

/** Thrown when a record breaks a limit. */
export class Stop extends Error {}

/** Texts from this length on are remembered with their characters. */
const LONG_TEXT = 256;
/** Most characters that are remembered. */
const KNOWN_CHARACTERS = 4_000_000;

/** The work on one record: the steps that are left for it (Queries reference, 14.1). */
export class Budget {
  #left = QUERY_STEPS;
  /** The characters of long texts, or `null` when each is one unit: `r.s[i]` for each `i`. */
  readonly #characters = new Map<string, string[] | null>();
  #known = 0;

  spend(steps: number): void {
    this.#left -= steps;
    if (this.#left < 0) throw new Stop();
  }

  /** For a text that is read through. */
  read(text: string): void {
    this.spend(Math.ceil(text.length / 1024));
  }

  /** The characters of a text. `null`: they are its units. */
  charactersOf(text: string): string[] | null {
    if (text.length < LONG_TEXT) return PAIR.test(text) ? Array.from(text) : null;
    let characters = this.#characters.get(text);
    if (characters === undefined) {
      this.read(text);
      characters = PAIR.test(text) ? Array.from(text) : null;
      this.#known += text.length;
      if (this.#known > KNOWN_CHARACTERS) {
        this.#characters.clear();
        this.#known = text.length;
      }
      this.#characters.set(text, characters);
    }
    return characters;
  }

  /** For a text that will be made. Ask before: it can be larger than the memory. */
  make(length: number): void {
    this.spend(Math.ceil(length / 32));
  }
}

// ----------------------------------------------------------------- reading

/** What a value is, whatever way it is written. */
export function plain(value: Value, budget: Budget): Plain {
  return value instanceof WrittenNumber || value instanceof WrittenText ? value.read(budget) : value;
}

export const isNumber = (value: Value): value is NumberValue =>
  typeof value === 'bigint' || value instanceof Double;

/** Not there, `null`, `false`, 0 and `""`. */
export function isEmpty(value: Value, budget: Budget): boolean {
  const read = plain(value, budget);
  if (isNumber(read)) return doubleOf(read) === 0;
  return read === undefined || read === null || read === false || read === '';
}

/** Where the text ends whose first quote is at a place. */
function endOfText(json: string, at: number): number {
  for (let from = at + 1; ; ) {
    const quote = json.indexOf('"', from);
    let slashes = quote;
    while (json[slashes - 1] === '\\') slashes -= 1;
    if ((quote - slashes) % 2 === 0) return quote + 1;
    from = quote + 1;
  }
}

/** Valid JSON without the white space outside of its texts. */
function compact(json: string): string {
  if (!/[ \t\r\n]/.test(json)) return json;
  const parts: string[] = [];
  for (let at = 0; at < json.length; ) {
    const quote = json.indexOf('"', at);
    const between = quote < 0 ? json.length : quote;
    parts.push(json.slice(at, between).replace(/[ \t\r\n]+/g, ''));
    at = quote < 0 ? json.length : endOfText(json, quote);
    parts.push(json.slice(between, at));
  }
  return parts.join('');
}

const LITERAL = /[^,\]}]+/y;

/** Reads JSON. `null`: the text is not one valid value. */
export function readJson(json: string): { value: Value } | null {
  try {
    JSON.parse(json);
  } catch {
    return null;
  }
  return { value: buildValue(compact(json)) };
}

/** The value of valid JSON without white space. Lists can be 100,000 deep, so it is a loop. */
function buildValue(json: string): Value {
  interface Open {
    start: number;
    items: Value[];
    members: Map<string, Value> | null;
    name: string | null;
  }
  const open: Open[] = [];
  for (let at = 0; ; ) {
    const char = json[at];
    const around = open.at(-1);
    let value: Value;
    if (char === ',') {
      at += 1;
      continue;
    }
    if (char === '[' || char === '{') {
      open.push({ start: at, items: [], members: char === '{' ? new Map() : null, name: null });
      at += 1;
      continue;
    }
    if (char === ']' || char === '}') {
      const { start, items, members } = open.pop() as Open;
      at += 1;
      const written = json.slice(start, at);
      value = members ? new Members(members, written) : new List(items, written);
    } else if (char === '"') {
      const end = endOfText(json, at);
      const written = json.slice(at, end);
      const hasEscape = written.includes('\\');
      at = end;
      if (around?.members && around.name === null) {
        around.name = hasEscape ? decode(written) : written.slice(1, -1);
        at += 1; // the colon
        continue;
      }
      value = hasEscape ? new WrittenText(written) : written.slice(1, -1);
    } else {
      LITERAL.lastIndex = at;
      const written = LITERAL.exec(json)?.[0] as string;
      at += written.length;
      value = literalOf(written);
    }
    const outer = open.at(-1);
    if (!outer) return value;
    if (outer.members) outer.members.set(outer.name as string, value);
    else outer.items.push(value);
    outer.name = null;
  }
}

function literalOf(written: string): Value {
  if (written === 'null') return null;
  if (written === 'true' || written === 'false') return written === 'true';
  return new WrittenNumber(written);
}

// --------------------------------------------------------------- comparing

/** `==`: the same kind and the same value, lists and objects by their content. */
export function isEqual(left: Value, right: Value, budget: Budget): boolean {
  const pairs: [Value, Value][] = [[left, right]];
  for (let pair = pairs.pop(); pair; pair = pairs.pop()) {
    budget.spend(1);
    const [a, b] = [plain(pair[0], budget), plain(pair[1], budget)];
    if (typeof a === 'string') budget.read(a);
    if (a === b) continue;
    if (isNumber(a) && isNumber(b)) {
      if (orderOfNumbers(a, b) !== 0) return false;
    } else if (a instanceof List && b instanceof List) {
      if (a.items.length !== b.items.length) return false;
      for (const [at, item] of a.items.entries()) pairs.push([item, b.items[at]]);
    } else if (a instanceof Members && b instanceof Members) {
      if (a.members.size !== b.members.size) return false;
      for (const [name, value] of a.members) {
        if (!b.members.has(name)) return false;
        pairs.push([value, b.members.get(name)]);
      }
    } else {
      return false;
    }
  }
  return true;
}

/** Below, at or above zero; `undefined` for two values without an order. */
export function orderOf(left: Value, right: Value, budget: Budget): number | undefined {
  const [a, b] = [plain(left, budget), plain(right, budget)];
  if (isNumber(a) && isNumber(b)) return orderOfNumbers(a, b);
  if (typeof a !== 'string' || typeof b !== 'string') return undefined;
  budget.read(a);
  budget.read(b);
  return orderOfTexts(a, b);
}

const PAIR = /[\u{10000}-\u{10ffff}]/u;

/** So many units are compared at once. */
const PIECE = 4_096;

/** By code points: a half of a pair comes behind U+E000 to U+FFFF. */
function orderOfTexts(a: string, b: string): number {
  if (a === b) return 0;
  let at = 0;
  while (a.slice(at, at + PIECE) === b.slice(at, at + PIECE)) at += PIECE;
  while (a[at] === b[at]) at += 1;
  // The end of a text comes before everything.
  if (at >= a.length || at >= b.length) return a.length - b.length;
  return rankOf(a.charCodeAt(at)) - rankOf(b.charCodeAt(at));
}

function rankOf(unit: number): number {
  if (unit < 0xd800) return unit;
  return unit < 0xe000 ? unit + 0x2000 : unit - 0x800;
}

// -------------------------------------------------------------- characters

/** How many characters a text has. */
export const lengthOf = (text: string, budget: Budget): number =>
  budget.charactersOf(text)?.length ?? text.length;

/** The characters from a place up to another one. Both are in the text. */
export const partOf = (text: string, from: number, to: number, budget: Budget): string =>
  budget.charactersOf(text)?.slice(from, to).join('') ?? text.slice(from, to);

// ------------------------------------------------------------ writing JSON

/** A piece of JSON with its size in UTF-8. */
export interface Json {
  text: string;
  bytes: number;
}

const jsonOf = (text: string): Json => ({
  text,
  bytes: /[\u0080-\uffff]/.test(text) ? utf8Length(text) : text.length,
});

/**
 * Writes values as compact JSON. A list or an object is written once, however often it
 * stands in a value: one that holds itself twice, forty times over, is as quick as a small one.
 */
export class JsonWriter {
  readonly #missing: string | null;
  readonly #most: number;
  readonly #budget: Budget;
  readonly #known = new Map<List | Members, Json>();

  /**
   * `missing`: the JSON of a value that is not there. With `null` a member is left out, and
   * an item is `null`. A text of more than `most` bytes breaks a limit.
   */
  constructor(missing: string | null, most: number, budget: Budget) {
    this.#missing = missing;
    this.#most = most;
    this.#budget = budget;
  }

  write(value: Value): Json {
    if (value === undefined) return jsonOf(this.#missing ?? 'null');
    if (value instanceof List || value instanceof Members) {
      let json = this.#known.get(value);
      if (!json) {
        json = value.written === undefined ? this.#join(value) : jsonOf(value.written);
        this.#known.set(value, json);
      }
      return this.#checked(json);
    }
    if (value instanceof WrittenNumber || value instanceof WrittenText) {
      return this.#checked(jsonOf(value.written));
    }
    if (isNumber(value)) return jsonOf(writeNumber(value));
    // Before its escapes are looked for: a made text can be very long.
    if (typeof value === 'string' && value.length > this.#most) throw new Stop();
    return this.#checked(jsonOf(JSON.stringify(value)));
  }

  #checked(json: Json): Json {
    if (json.bytes > this.#most) throw new Stop();
    return json;
  }

  #join(value: List | Members): Json {
    const isList = value instanceof List;
    let text = isList ? '[' : '{';
    let bytes = 2;
    const add = (piece: Json) => {
      const comma = text.length > 1 ? ',' : '';
      text += comma + piece.text;
      bytes += comma.length + piece.bytes;
      if (bytes > this.#most) throw new Stop();
    };
    if (isList) {
      this.#budget.spend(value.items.length);
      for (const item of value.items) add(this.write(item));
    } else {
      this.#budget.spend(value.members.size);
      for (const [name, member] of value.members) {
        if (member === undefined && this.#missing === null) continue;
        const [before, json] = [jsonOf(`${JSON.stringify(name)}:`), this.write(member)];
        add({ text: before.text + json.text, bytes: before.bytes + json.bytes });
      }
    }
    return { text: text + (isList ? ']' : '}'), bytes };
  }
}

// ------------------------------------------------------------------- kinds

/** Whether the day of a date such as `2026-02-28` is in the calendar. */
function hasDay(date: string): boolean {
  const [year = 0, month = 0, day = 0] = date.split('-').map(Number);
  const isLeap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
  const days = month === 2 ? (isLeap ? 29 : 28) : [4, 6, 9, 11].includes(month) ? 30 : 31;
  return day <= days;
}

const has = (format: string, text: string): boolean => FORMATS[format]?.(text) === true;
const ZONE = /(?:[Zz]|[+-](?:[01][0-9]|2[0-3]):[0-5][0-9])$/;
const IPV4 =
  /^(?:(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])$/;

/** The formats that the program reads more strictly than the preview (Conditions, 14.7 and 14.8). */
const STRICT: { [K in Kind]?: (text: string) => boolean } = {
  date: (text) => has('date', text) && hasDay(text),
  'date-time': (text) => has('date-time', text) && hasDay(text.slice(0, 10)) && ZONE.test(text),
  ipv4: (text) => IPV4.test(text),
};

/** Whether a value is of a kind. `json` writes a made list as `JSON.stringify` would. */
export function isOfKind(value: Value, kind: Kind, json: JsonWriter, budget: Budget): boolean {
  const read = plain(value, budget);
  switch (kind) {
    case 'string':
      return typeof read === 'string';
    case 'number':
      return isNumber(read);
    case 'integer':
      return typeof read === 'bigint' || (read instanceof Double && read.isWhole);
    case 'boolean':
      return typeof read === 'boolean';
    case 'null':
      return read === null;
    case 'array':
      return read instanceof List;
    case 'object':
      return read instanceof Members;
    case 'empty':
      if (read instanceof List) return read.items.length === 0;
      if (!(read instanceof Members)) return read === '';
      for (const member of read.members.values()) {
        budget.spend(1);
        if (member !== undefined) return false;
      }
      return true;
    case 'unique': {
      if (!(read instanceof List)) return false;
      const written = read.written === undefined ? readJson(json.write(read).text)?.value : read;
      return isUnique((written as List).items, budget);
    }
    default:
      if (typeof read !== 'string') return false;
      // As for a text that is made: `json` reads all of it, and more slowly than a search.
      budget.make(read.length);
      return STRICT[kind]?.(read) ?? has(kind, read);
  }
}

/** Whether no two items are equal. Only those are compared that can be. */
function isUnique(items: readonly Value[], budget: Budget): boolean {
  const alike = new Map<string, Value[]>();
  for (const item of items) {
    const key = contentOf(item, budget);
    const others = alike.get(key) ?? [];
    if (others.some((other) => isEqual(item, other, budget))) return false;
    others.push(item);
    alike.set(key, others);
  }
  return true;
}

/** A text that is the same for all values that are equal. Of whole numbers it has the double. */
function contentOf(value: Value, budget: Budget): string {
  const parts: string[] = [];
  /** What is left to write, the next one at the end. Not a call for each level: see `buildValue`. */
  const rest: ({ text: string } | { value: Value })[] = [{ value }];
  for (let next = rest.pop(); next; next = rest.pop()) {
    if ('text' in next) {
      parts.push(next.text);
      continue;
    }
    budget.spend(1);
    const read = plain(next.value, budget);
    if (read instanceof List) {
      parts.push('[');
      rest.push({ text: ']' });
      for (const item of read.items.toReversed()) rest.push({ text: ',' }, { value: item });
    } else if (read instanceof Members) {
      parts.push('{');
      rest.push({ text: '}' });
      const members = [...read.members].sort(([a], [b]) => (a < b ? 1 : -1));
      for (const [name, member] of members) {
        rest.push({ text: ',' }, { value: member }, { text: `${JSON.stringify(name)}:` });
      }
    } else if (typeof read === 'string') {
      budget.make(read.length);
      parts.push(JSON.stringify(read));
    } else {
      parts.push(isNumber(read) ? String(doubleOf(read)) : String(read));
    }
  }
  return parts.join('');
}
