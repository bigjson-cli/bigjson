// The query language of the demo server, part 3: the values, what every part of a query does
// with them, and the steps that this takes (Queries reference, sections 4, 6 and 14).
//
// A value of a record is not made with `JSON.parse`: its digits, its escapes, the order of
// its members and a name that occurs twice stay as they are written.
//
// The steps are those of the program (`crates/bigjson-core/src/query/run/`), so that a record
// breaks the limit in both or in none. The program counts bytes, tells a text that is a part of
// the record from one that it has made, and reads the JSON of a list again each time. So do the
// numbers here, whatever the demo really does. What differs stands in the reference, 14.1.
import { FORMATS } from '../evaluate.ts';
import { QUERY_STEPS, QUERY_VALUE_DEPTH } from '../limits.ts';
import { utf8Length } from '../text.ts';
import { wellFormed } from './lexer.ts';
import { Double, doubleOf, type NumberValue, numberOf, orderOfNumbers, writeNumber } from './number.ts';
import type { Kind } from './parser.ts';

const KIB = 1024;
/** What the program scans in one go: CHUNK_BYTES. */
const CHUNK_BYTES = 4 * KIB * KIB;

/** The size of a text in UTF-8. */
export const bytesOf = (text: string): number =>
  /[\u0080-\uffff]/.test(text) ? utf8Length(text) : text.length;

// ------------------------------------------------------------------ limits

/** Thrown when a record breaks a limit. */
export class Stop extends Error {}

/** The work on one record: the steps that are left for it (Queries reference, 14.1). */
export class Budget {
  #used = 0;

  /** The steps so far. */
  get used(): number {
    return this.#used;
  }

  spend(steps: number): void {
    this.#used += steps;
    if (this.#used > QUERY_STEPS) throw new Stop();
  }

  /** For a text or JSON that is read through. */
  read(bytes: number): void {
    this.spend(Math.ceil(bytes / KIB));
  }

  /** For a text that will be made. Ask before: it can be larger than the memory. */
  make(bytes: number): void {
    this.spend(Math.ceil(bytes / 32));
  }

  /** For a text that is compared, as `Watch::scans` counts it. */
  scan(bytes: number): void {
    this.spend(scanOf(bytes));
  }
}

const scanOf = (bytes: number): number => Math.floor(Math.min(bytes, CHUNK_BYTES) / KIB) + 1;

// ------------------------------------------------------------------ values

/**
 * Who has the bytes of a text. `record`: the record or the query, so a part of it is handed on
 * and not copied. `made`: a value of its own, which is copied whenever it is handed on. `new`:
 * it was made just now for whoever asked, who can keep it.
 */
type Holder = 'record' | 'made' | 'new';

/** A text, but for one that stands in JSON. */
export class Text {
  readonly text: string;
  readonly holder: Holder;
  #bytes: number | undefined;
  #characters: string[] | null | undefined;

  constructor(text: string, holder: Holder) {
    this.text = text;
    this.holder = holder;
  }

  get bytes(): number {
    this.#bytes ??= bytesOf(this.text);
    return this.#bytes;
  }

  /** The characters. `null`: they are the units of the text. */
  get #all(): string[] | null {
    if (this.#characters === undefined)
      this.#characters = PAIR.test(this.text) ? Array.from(this.text) : null;
    return this.#characters;
  }

  /** How many characters it has. */
  get length(): number {
    return this.#all?.length ?? this.text.length;
  }

  characters(): readonly string[] {
    return this.#all ?? this.text.split('');
  }

  /** The characters from a place up to another one, as a text. */
  slice(from: number, to: number): string {
    return this.#all?.slice(from, to).join('') ?? this.text.slice(from, to);
  }

  /** A part of it as a value. */
  part(text: string, budget: Budget): Text {
    if (this.holder === 'record') return new Text(text, 'record');
    const part = new Text(text, 'made');
    budget.make(part.bytes);
    return part;
  }

  /** The text itself as a value. */
  kept(budget: Budget): Text {
    if (this.holder === 'record') return this;
    if (this.holder === 'made') budget.make(this.bytes);
    // Not `this`: from now on it is one that is copied.
    return this.holder === 'made' ? this : new Text(this.text, 'made');
  }
}

/** A text for whoever asked for it. */
export const newText = (text: string): Text => new Text(text, 'new');

/** A number as JSON has it. */
export class WrittenNumber {
  readonly written: string;
  #value: NumberValue | undefined;

  constructor(written: string) {
    this.written = written;
  }

  read(budget: Budget): NumberValue {
    budget.read(this.written.length);
    this.#value ??= numberOf(this.written);
    return this.#value;
  }
}

/**
 * `true`, `false` or `null` as JSON has it. It is that value, but writing it goes over JSON of the
 * record, which takes steps.
 */
export class WrittenWord {
  readonly value: boolean | null;
  constructor(value: boolean | null) {
    this.value = value;
  }
}
const WORDS: Record<string, WrittenWord> = {
  true: new WrittenWord(true),
  false: new WrittenWord(false),
  null: new WrittenWord(null),
};

/** A text as JSON has it, with its quotes. */
export class WrittenText {
  readonly written: string;
  /** Its size in UTF-8. */
  readonly bytes: number;
  /** Whether it stands in a text that `JSON.parse` has read, and not in the record. */
  readonly #isParsed: boolean;
  #text: Text | undefined;

  constructor(written: string, isParsed: boolean) {
    this.written = written;
    this.bytes = bytesOf(written);
    this.#isParsed = isParsed;
  }

  read(budget: Budget): Text {
    budget.read(this.bytes);
    if (!this.#text) {
      const hasEscape = this.written.includes('\\');
      const text = hasEscape ? wellFormed(JSON.parse(this.written) as string) : this.written.slice(1, -1);
      this.#text = new Text(text, hasEscape ? 'new' : this.#isParsed ? 'made' : 'record');
    }
    if (this.#text.holder === 'new') budget.make(this.#text.bytes);
    return this.#text;
  }
}

/** The JSON of a list or an object: a piece of a longer text, with the white space in it. */
class Source {
  readonly #json: string;
  readonly #start: number;
  readonly #end: number;
  /** Its size in UTF-8. */
  readonly bytes: number;
  /** The signs, names and values in it, each a step when two texts are compared. */
  readonly pieces: number;
  #compact: Json | undefined;

  constructor(json: string, start: number, end: number, bytes: number, pieces: number) {
    this.#json = json;
    this.#start = start;
    this.#end = end;
    this.bytes = bytes;
    this.pieces = pieces;
  }

  /** As it stands in the text. */
  get text(): string {
    return this.#json.slice(this.#start, this.#end);
  }

  /** Without white space. */
  get compact(): Json {
    this.#compact ??= jsonOf(compact(this.text));
    return this.#compact;
  }

  /** Whether there is nothing but white space in it, and the bytes up to the first other sign. */
  get isEmpty(): { isEmpty: boolean; blanks: number } {
    let at = this.#start + 1;
    while (/[ \t\r\n]/.test(this.#json[at] as string)) at += 1;
    return { isEmpty: at === this.#end - 1, blanks: at - this.#start - 1 };
  }
}

/** A list or an object as JSON has it. */
abstract class Written {
  readonly source: Source;
  /** Where each value in it ends, in bytes from its start. */
  readonly ends: readonly number[];

  constructor(source: Source, ends: readonly number[]) {
    this.source = source;
    this.ends = ends;
  }

  /**
   * Counts going over the first `count` children, or over all of them. So many of them are one
   * step: one for a method, 8 for an access such as `[i]`, `.name` or `length`.
   */
  pass(budget: Budget, each: 1 | 8, count = Number.POSITIVE_INFINITY): void {
    const isWhole = count > this.ends.length;
    const children = isWhole ? this.ends.length : count;
    const end = isWhole ? this.source.bytes : (this.ends[count - 1] ?? 0);
    budget.spend(Math.ceil(children / each) + Math.ceil(end / KIB));
  }
}

export class WrittenList extends Written {
  readonly items: readonly Value[];

  constructor(source: Source, ends: readonly number[], items: readonly Value[]) {
    super(source, ends);
    this.items = items;
  }
}

/** A member as JSON has it. */
interface WrittenMember {
  name: WrittenText;
  value: Value;
}

export class WrittenObject extends Written {
  /** All of them, also when a name comes twice. */
  readonly members: readonly WrittenMember[];
  #places: Map<string, number> | undefined;

  constructor(source: Source, ends: readonly number[], members: readonly WrittenMember[]) {
    super(source, ends);
    this.members = members;
  }

  /** The place of the first member with a name, or of the last one. */
  placeOf(name: string, which: 'first' | 'last'): number | undefined {
    if (!this.#places) {
      this.#places = new Map();
      for (const [at, { name }] of this.members.entries()) this.#places.set(plainText(name), at);
    }
    const last = this.#places.get(name);
    if (last === undefined || which === 'last') return last;
    return this.members.findIndex((member) => plainText(member.name) === name);
  }
}

/** A list that was made. */
export class List {
  readonly items: readonly Value[];
  /** How many made lists and objects are around each other, this one included. */
  readonly depth: number;
  /** Whether somebody else has it too, so that its items are copied and not taken. */
  isShared = false;

  constructor(items: readonly Value[]) {
    this.items = items;
    this.depth = depthAround(items);
  }
}

/** A member of an object that was made. */
export interface Member {
  name: Text;
  value: Value;
}

/** An object that was made. The names keep their first place, and have their last value. */
export class Members {
  readonly members: readonly Member[];
  readonly depth: number;
  isShared = false;
  #places: Map<string, number> | undefined;

  /** Each name stands once in `members`. */
  constructor(members: readonly Member[]) {
    this.members = members;
    this.depth = depthAround(members.map(({ value }) => value));
  }

  /** `undefined`: there is no such member, or its value is not there. */
  get(name: string): Value {
    return this.members[this.#placeOf(name)]?.value;
  }

  has(name: string): boolean {
    return this.#placeOf(name) >= 0;
  }

  #placeOf(name: string): number {
    if (this.members.length <= 8) return this.members.findIndex((member) => member.name.text === name);
    this.#places ??= new Map(this.members.map((member, at) => [member.name.text, at]));
    return this.#places.get(name) ?? -1;
  }
}

/** `undefined` is a value that is not there. */
export type Value =
  | undefined
  | null
  | boolean
  | NumberValue
  | WrittenNumber
  | WrittenWord
  | Text
  | WrittenText
  | List
  | WrittenList
  | Members
  | WrittenObject;

function depthAround(values: Iterable<Value>): number {
  let inner = 0;
  for (const value of values) {
    if (value instanceof List || value instanceof Members) inner = Math.max(inner, value.depth);
  }
  if (inner >= QUERY_VALUE_DEPTH) throw new Stop();
  return inner + 1;
}

/** A value that somebody else holds: a name of the query, or a part of one. */
export class Ref {
  readonly value: Value;
  constructor(value: Value) {
    this.value = value;
  }
}

/** What a part of a query gives. */
export type Got = Value | Ref;

/** The value itself, as it is held. */
export const held = (got: Got): Value => (got instanceof Ref ? got.value : got);

/** A value of which nobody needs to know that JSON has the word. */
export type Plain = Exclude<Value, WrittenWord>;
export const plain = (value: Value): Plain => (value instanceof WrittenWord ? value.value : value);

/** A value for somebody who only looks at it. */
export const look = (got: Got): Plain => plain(held(got));

/** A value that is held elsewhere. Of most kinds a copy costs nothing, so it is all the same. */
export const refTo = (value: Value): Got =>
  value instanceof List || value instanceof Members || (value instanceof Text && value.holder !== 'record')
    ? new Ref(value)
    : value;

/** A value once more. Lists and objects share their parts, a made text does not. */
export function copy(value: Value, budget: Budget): Value {
  if (value instanceof Text && value.holder !== 'record') budget.make(value.bytes);
  if (value instanceof List || value instanceof Members) value.isShared = true;
  return value;
}

/** The value for somebody who keeps it. */
export const keep = (got: Got, budget: Budget): Value => (got instanceof Ref ? copy(got.value, budget) : got);

/** A value inside of another one. */
export const inside = (around: Got, value: Value, budget: Budget): Got =>
  around instanceof Ref ? refTo(value) : copy(value, budget);

// ----------------------------------------------------------------- reading

export type AnyList = List | WrittenList;
export const isList = (value: Value): value is AnyList =>
  value instanceof List || value instanceof WrittenList;

export type AnyObject = Members | WrittenObject;
export const isObject = (value: Value): value is AnyObject =>
  value instanceof Members || value instanceof WrittenObject;

export const isText = (value: Value): value is Text | WrittenText =>
  value instanceof Text || value instanceof WrittenText;

const isExact = (value: Value): value is NumberValue => typeof value === 'bigint' || value instanceof Double;
export const isNumber = (value: Value): value is NumberValue | WrittenNumber =>
  isExact(value) || value instanceof WrittenNumber;

/** The number of a value, or nothing for another kind. */
export function numberIn(value: Value, budget: Budget): NumberValue | undefined {
  if (value instanceof WrittenNumber) return value.read(budget);
  return isExact(value) ? value : undefined;
}

/** The text of a value, or nothing for another kind. */
export function textIn(value: Value, budget: Budget): Text | undefined {
  if (value instanceof WrittenText) return value.read(budget);
  return value instanceof Text ? value : undefined;
}

/** The same, when its steps are counted elsewhere. */
const plainText = (value: WrittenText): string => value.read(new Budget()).text;

/** Not there, `null`, `false`, 0 and `""`. */
export function isEmpty(value: Plain, budget: Budget): boolean {
  if (value instanceof WrittenText) return value.written.length === 2;
  if (value instanceof Text) return value.text === '';
  const number = numberIn(value, budget);
  if (number !== undefined) return doubleOf(number) === 0;
  return value === undefined || value === null || value === false;
}

/** The items of a list, all of them. What they cost is counted. */
export function* itemsOf(list: AnyList, budget: Budget): Generator<Value> {
  if (list instanceof List) {
    for (const item of list.items) {
      budget.spend(1);
      yield item;
    }
    return;
  }
  let read = 0;
  for (const [at, item] of list.items.entries()) {
    const now = Math.ceil((list.ends[at] as number) / KIB);
    budget.spend(1 + now - read);
    read = now;
    yield item;
  }
  budget.spend(Math.ceil(list.source.bytes / KIB) - read);
}

/** Appends the items of a list to another one. Not with `push(...items)`: it can be longer than the stack. */
export function addItems(made: Value[], got: Got, budget: Budget): void {
  const list = look(got);
  if (list instanceof WrittenList) {
    list.pass(budget, 1);
    for (const item of list.items) made.push(item);
  } else if (list instanceof List) {
    budget.spend(list.items.length);
    const isTaken = !(got instanceof Ref) && !list.isShared;
    for (const item of list.items) made.push(isTaken ? item : copy(item, budget));
  }
}

/** How many items a list has, for a method. */
export function countItems(list: AnyList, budget: Budget): number {
  if (list instanceof WrittenList) list.pass(budget, 1);
  return list.items.length;
}

/** The members of an object, each name once and at its first place, with its last value. */
export function membersOf(object: AnyObject, budget: Budget): Member[] {
  if (object instanceof Members) {
    budget.spend(2 * object.members.length);
    return object.members.map(({ name, value }) => ({
      name: copy(name, budget) as Text,
      value: copy(value, budget),
    }));
  }
  object.pass(budget, 1);
  budget.spend(object.members.length);
  const found = object.members.map(({ name, value }) => ({ name: name.read(budget).kept(budget), value }));
  return eachOnce(found, budget);
}

/** With how many others a name is compared when so many are sorted. */
const othersInSorting = (count: number): number => Math.floor(Math.log2(Math.max(count, 1))) + 1;

function compareNames(members: readonly Member[], others: number, budget: Budget): void {
  const bytes = members.reduce((sum, { name }) => sum + name.bytes, 0);
  budget.read(bytes * others);
}

/** So many names are compared one with the other. More are sorted. */
const FEW_NAMES = 16;

/** Keeps each name at its first place, with its last value. */
export function eachOnce(members: Member[], budget: Budget): Member[] {
  const { length } = members;
  if (length < 2) return members;
  compareNames(members, length <= FEW_NAMES ? Math.ceil(length / 2) : othersInSorting(length), budget);
  const once = new Map<string, Member>();
  for (const member of members) {
    const first = once.get(member.name.text);
    once.set(member.name.text, first ? { name: first.name, value: member.value } : member);
  }
  return once.size === length ? members : [...once.values()];
}

/** Counts looking for a name among those of a made object. Only those of its length are read. */
function compareName(name: Text, { members }: Members, budget: Budget): void {
  if (name.bytes * members.length < KIB) return;
  const alike = members.filter((member) => member.name.bytes === name.bytes);
  budget.read(name.bytes * alike.length);
}

/** `v.name` */
export function memberOf(got: Got, name: Text, budget: Budget): Got {
  const value = look(got);
  if (value instanceof Members) {
    budget.spend(Math.floor(value.members.length / 64));
    compareName(name, value, budget);
    return inside(got, value.get(name.text), budget);
  }
  if (value instanceof WrittenObject) {
    value.pass(budget, 8);
    const place = value.placeOf(name.text, 'last');
    return place === undefined ? undefined : value.members[place]?.value;
  }
  if (name.text !== 'length') return undefined;
  if (value instanceof WrittenList) value.pass(budget, 8);
  if (isList(value)) return BigInt(value.items.length);
  const text = textIn(value, budget);
  if (!text) return undefined;
  budget.read(text.bytes);
  return BigInt(text.length);
}

/** The item at a place of a list, or the character at one of a text. */
export function itemOf(got: Got, place: number, budget: Budget): Got {
  const value = look(got);
  if (value instanceof List) return inside(got, value.items[place], budget);
  if (value instanceof WrittenList) {
    value.pass(budget, 8, place + 1);
    return value.items[place];
  }
  const text = textIn(value, budget);
  if (!text) return undefined;
  // A character has at most four bytes.
  budget.read(Math.min(text.bytes, place * 4));
  const character = text.slice(place, place + 1);
  return character === '' ? undefined : text.part(character, budget);
}

/** `name in v` */
export function hasMember(value: Value, name: Text, budget: Budget): boolean {
  if (value instanceof Members) {
    budget.spend(value.members.length);
    compareName(name, value, budget);
    return value.has(name.text);
  }
  if (!(value instanceof WrittenObject)) return false;
  const place = value.placeOf(name.text, 'first');
  value.pass(budget, 1, place === undefined ? undefined : place + 1);
  return place !== undefined;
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

const LITERAL = /[^,\]} \t\r\n]+/y;
const BETWEEN = /[ \t\r\n,:]*/y;

/**
 * Reads JSON. `null`: the text is not one valid value.
 *
 * @param isParsed  it is a text that the query has made, and no part of the record
 */
export function readJson(json: string, isParsed = false): { value: Value } | null {
  try {
    JSON.parse(json);
  } catch {
    return null;
  }
  return { value: buildValue(json, isParsed) };
}

/** The value of valid JSON. Lists can be 100,000 deep, so it is a loop. */
function buildValue(json: string, isParsed: boolean): Value {
  interface Open {
    /** Where it starts, in units and in bytes. */
    start: number;
    startByte: number;
    items: Value[];
    ends: number[];
    /** Of an object. */
    members: WrittenMember[] | null;
    name: WrittenText | null;
    pieces: number;
  }
  const open: Open[] = [];
  /** So many bytes more than units stand before the place. */
  let more = 0;
  for (let at = 0; ; ) {
    BETWEEN.lastIndex = at;
    at += BETWEEN.exec(json)?.[0].length ?? 0;
    const char = json[at];
    const around = open.at(-1);
    let value: Value;
    let pieces = 1;
    if (char === '[' || char === '{') {
      const members = char === '{' ? [] : null;
      open.push({ start: at, startByte: at + more, items: [], ends: [], members, name: null, pieces: 2 });
      at += 1;
      continue;
    }
    if (char === ']' || char === '}') {
      const { start, startByte, items, ends, members, pieces: inner } = open.pop() as Open;
      at += 1;
      pieces = inner;
      const source = new Source(json, start, at, at + more - startByte, pieces);
      value = members ? new WrittenObject(source, ends, members) : new WrittenList(source, ends, items);
    } else if (char === '"') {
      const end = endOfText(json, at);
      const text = new WrittenText(json.slice(at, end), isParsed);
      more += text.bytes - (end - at);
      at = end;
      pieces += scanOf(text.bytes);
      if (around?.members && around.name === null) {
        around.name = text;
        around.pieces += pieces;
        continue;
      }
      value = text;
    } else {
      LITERAL.lastIndex = at;
      const written = LITERAL.exec(json)?.[0] as string;
      at += written.length;
      value = literalOf(written);
    }
    const outer = open.at(-1);
    if (!outer) return value;
    if (outer.members) outer.members.push({ name: outer.name as WrittenText, value });
    else outer.items.push(value);
    outer.ends.push(at + more - outer.startByte);
    outer.pieces += pieces;
    outer.name = null;
  }
}

function literalOf(written: string): Value {
  return WORDS[written] ?? new WrittenNumber(written);
}

// --------------------------------------------------------------- comparing

const isMade = (value: Value): value is List | Members => value instanceof List || value instanceof Members;

/** For a text beyond the part that a scan counts itself. */
const readBeyond = (bytes: number, budget: Budget): void => budget.read(Math.max(bytes - CHUNK_BYTES, 0));

/** `==`: the same kind and the same value, lists and objects by their content. */
export function isEqual(left: Value, right: Value, budget: Budget): boolean {
  const pairs: [Value, Value][] = [];
  if (!isEqualSoFar(left, right, pairs, budget)) return false;
  for (let pair = pairs.pop(); pair; pair = pairs.pop()) {
    budget.spend(1);
    if (!isEqualSoFar(...pair, pairs, budget)) return false;
  }
  return true;
}

/** Whether two values are equal as long as all pairs are that it adds. The last pair comes first. */
function isEqualSoFar(one: Value, other: Value, pairs: [Value, Value][], budget: Budget): boolean {
  const [a, b] = [plain(one), plain(other)];
  if (a === b && (a === undefined || isMade(a))) return true;
  if (isNumber(a) && isNumber(b)) {
    const [first, second] = [numberIn(a, budget), numberIn(b, budget)];
    return orderOfNumbers(first as NumberValue, second as NumberValue) === 0;
  }
  if (isText(a) && isText(b)) {
    const [first, second] = [comparedText(a, budget), comparedText(b, budget)];
    if (first.bytes !== second.bytes) return false;
    budget.scan(first.bytes);
    return first.text === second.text;
  }
  if (isList(a) && isList(b)) {
    if (areWritten(a, b, budget)) return isEqualWritten(a, b, budget);
    const [count, other] = [countToCompare(a, budget), countToCompare(b, budget)];
    if (count !== other) return false;
    for (let at = count - 1; at >= 0; at--) pairs.push([a.items[at], b.items[at]]);
    return true;
  }
  if (isObject(a) && isObject(b)) {
    if (areWritten(a, b, budget)) return isEqualWritten(a, b, budget);
    const [first, second] = [namedOf(a, budget), namedOf(b, budget)];
    if (first.length !== second.length) return false;
    for (const members of [first, second]) {
      compareNames(members, othersInSorting(members.length), budget);
      members.sort((one, other) => orderOfTexts(one.name.text, other.name.text));
    }
    for (const [at, { name, value }] of first.entries()) {
      const other = second[at] as Member;
      if (name.text !== other.name.text) return false;
      pairs.push([value, other.value]);
    }
    return true;
  }
  return a === b;
}

function comparedText(value: Text | WrittenText, budget: Budget): Text {
  const text = textIn(value, budget) as Text;
  readBeyond(text.bytes, budget);
  return text;
}

/** Reads those of two lists or objects that are written, and says whether both are. */
function areWritten(a: AnyList | AnyObject, b: AnyList | AnyObject, budget: Budget): boolean {
  for (const value of [a, b]) if (value instanceof Written) budget.read(value.source.bytes);
  return a instanceof Written && b instanceof Written;
}

function countToCompare(list: AnyList, budget: Budget): number {
  if (list instanceof WrittenList) list.pass(budget, 1);
  else budget.spend(list.items.length);
  return list.items.length;
}

function namedOf(object: AnyObject, budget: Budget): Member[] {
  if (object instanceof WrittenObject) return membersOf(object, budget);
  budget.spend(object.members.length);
  return [...object.members];
}

/** The pieces of a value, or only its first one. */
const piecesOf = (value: Value, isAll = true): number => {
  if (value instanceof Written) return isAll ? value.source.pieces : 1;
  return value instanceof WrittenText ? 1 + scanOf(value.bytes) : 1;
};

/** The JSON of a value that is written. */
function writtenAs(value: Value): Json {
  if (value instanceof Written) return value.source;
  if (value instanceof WrittenText) return { text: value.written, bytes: value.bytes };
  const text = value instanceof WrittenNumber ? value.written : String(plain(value));
  return { text, bytes: text.length };
}

/** Two values that are written, by their content. An object is read to its end before it is compared. */
function isEqualWritten(a: Value, b: Value, budget: Budget): boolean {
  const [first, second] = [writtenAs(a), writtenAs(b)];
  if (first.bytes === second.bytes) {
    budget.scan(first.bytes);
    if (first.text === second.text) return true;
  }
  /** `isCounted`: it lies in an object, whose pieces are counted. */
  const pairs: { a: Value; b: Value; isCounted: boolean }[] = [
    // Behind the last piece both are asked once more.
    { a: null, b: null, isCounted: false },
    { a, b, isCounted: false },
  ];
  for (let pair = pairs.pop(); pair; pair = pairs.pop()) {
    const { a, b, isCounted } = pair;
    if (a instanceof WrittenList && b instanceof WrittenList) {
      // The signs that open them.
      if (!isCounted) budget.spend(2);
      const { length } = a.items;
      const least = Math.min(length, b.items.length);
      // Then those that close them. One that is longer shows it there.
      pairs.push({ a: null, b: length === b.items.length ? null : false, isCounted });
      for (let at = least - 1; at >= 0; at--) pairs.push({ a: a.items[at], b: b.items[at], isCounted });
    } else if (a instanceof WrittenObject && b instanceof WrittenObject) {
      if (!isCounted) budget.spend(a.source.pieces + b.source.pieces);
      const [first, second] = [lastOfEach(a), lastOfEach(b)];
      if (first.size !== second.size) return false;
      for (const [name, value] of first) {
        if (!second.has(name)) return false;
        pairs.push({ a: value, b: second.get(name), isCounted: true });
      }
    } else {
      if (!isCounted) budget.spend(piecesOf(a, false) + piecesOf(b, false));
      if (!isSameScalar(a, b)) return false;
    }
  }
  return true;
}

function isSameScalar(a: Value, b: Value): boolean {
  if (a instanceof WrittenText && b instanceof WrittenText) {
    if (a.written === b.written) return true;
    const hasEscape = a.written.includes('\\') || b.written.includes('\\');
    return hasEscape && plainText(a) === plainText(b);
  }
  if (a instanceof WrittenNumber && b instanceof WrittenNumber) {
    return a.written === b.written || orderOfNumbers(numberOf(a.written), numberOf(b.written)) === 0;
  }
  return plain(a) === plain(b);
}

function lastOfEach({ members }: WrittenObject): Map<string, Value> {
  return new Map(members.map(({ name, value }) => [plainText(name), value]));
}

/** Below, at or above zero; `undefined` for two values without an order. */
export function orderOf(a: Value, b: Value, budget: Budget): number | undefined {
  if (isNumber(a) && isNumber(b)) {
    const [first, second] = [numberIn(a, budget), numberIn(b, budget)];
    return orderOfNumbers(first as NumberValue, second as NumberValue);
  }
  if (!isText(a) || !isText(b)) return undefined;
  const [first, second] = [comparedText(a, budget), comparedText(b, budget)];
  budget.scan(first.bytes);
  return orderOfTexts(first.text, second.text);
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

// ------------------------------------------------------------ writing JSON

/** A piece of JSON with its size in UTF-8. */
export interface Json {
  text: string;
  bytes: number;
}

const jsonOf = (text: string): Json => ({ text, bytes: bytesOf(text) });

/**
 * The JSON of a value as `JSON.stringify` gives it, whatever the settings of the export are.
 * `undefined` for a value that is not there.
 */
export function jsonText(value: Value, budget: Budget): Text | undefined {
  budget.spend(stepsToWrite(value));
  // No text that a query makes can be larger: it takes a step for each 32 bytes.
  const most = (QUERY_STEPS - budget.used) * 32;
  if (value === undefined) return undefined;
  const text = newText(new JsonWriter(null, most).write(value).text);
  budget.make(text.bytes);
  return text;
}

/** The JSON of a value for a condition. What stands in the record is not written anew. */
export function jsonFor(value: Value, budget: Budget): string | undefined {
  if (value instanceof Written) return value.source.text;
  if (value instanceof WrittenText || value instanceof WrittenNumber) return value.written;
  if (value instanceof WrittenWord) return String(value.value);
  return jsonText(value, budget)?.text;
}

/**
 * The steps for going over a value to write it: its items and members, those of a shared part as
 * often as a text has them, and the JSON in it that is handed on, with its white space.
 */
function stepsToWrite(value: Value): number {
  const known = new Map<Value, { parts: number; json: number }>();
  let seen = 0;
  /** It calls itself for the levels of a made value, of which there are at most 1,000. */
  const sizeOf = (one: Value): { parts: number; json: number } => {
    if (one instanceof Written) return { parts: 0, json: one.source.bytes };
    if (one instanceof WrittenText) return { parts: 0, json: one.bytes };
    if (one instanceof WrittenNumber) return { parts: 0, json: one.written.length };
    if (one instanceof WrittenWord) return { parts: 0, json: String(one.value).length };
    if (!isMade(one)) return { parts: 0, json: 0 };
    let size = known.get(one);
    if (!size) {
      size = { parts: 0, json: 0 };
      const values = one instanceof List ? one.items : one.members.map((member) => member.value);
      for (const part of values) {
        seen += 1;
        if (part === undefined && one instanceof Members) continue;
        const { parts, json } = sizeOf(part);
        size.parts += parts + 1;
        size.json += json;
      }
      known.set(one, size);
    }
    return size;
  };
  const { parts, json } = sizeOf(value);
  return Math.max(parts, seen) + Math.ceil(json / KIB);
}

/**
 * Writes values as compact JSON. A list or an object is written once, however often it
 * stands in a value: one that holds itself twice, forty times over, is as quick as a small one.
 */
export class JsonWriter {
  readonly #missing: string | null;
  readonly #most: number;
  readonly #known = new Map<List | Members, Json>();

  /**
   * `missing`: the JSON of a value that is not there. With `null` a member is left out, and
   * an item is `null`. A text of more than `most` bytes breaks a limit.
   */
  constructor(missing: string | null, most: number) {
    this.#missing = missing;
    this.#most = most;
  }

  write(value: Value): Json {
    if (value === undefined) return jsonOf(this.#missing ?? 'null');
    if (isMade(value)) {
      let json = this.#known.get(value);
      if (!json) {
        json = this.#join(value);
        this.#known.set(value, json);
      }
      return this.#checked(json);
    }
    if (value instanceof Written) return this.#checked(value.source.compact);
    if (value instanceof WrittenText) return this.#checked({ text: value.written, bytes: value.bytes });
    if (value instanceof WrittenNumber) return this.#checked(jsonOf(value.written));
    if (isExact(value)) return jsonOf(writeNumber(value));
    if (!(value instanceof Text)) return jsonOf(String(plain(value)));
    // Before its escapes are looked for: a made text can be very long.
    if (value.text.length > this.#most) throw new Stop();
    return this.#checked(jsonOf(JSON.stringify(value.text)));
  }

  #checked(json: Json): Json {
    if (json.bytes > this.#most) throw new Stop();
    return json;
  }

  #join(value: List | Members): Json {
    const isMadeList = value instanceof List;
    let text = isMadeList ? '[' : '{';
    let bytes = 2;
    const add = (piece: Json) => {
      const comma = text.length > 1 ? ',' : '';
      text += comma + piece.text;
      bytes += comma.length + piece.bytes;
      if (bytes > this.#most) throw new Stop();
    };
    if (isMadeList) {
      for (const item of value.items) add(this.write(item));
    } else {
      for (const { name, value: member } of value.members) {
        if (member === undefined && this.#missing === null) continue;
        const [before, json] = [jsonOf(`${JSON.stringify(name.text)}:`), this.write(member)];
        add({ text: before.text + json.text, bytes: before.bytes + json.bytes });
      }
    }
    return { text: text + (isMadeList ? ']' : '}'), bytes };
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

/** Whether a value is of a kind. */
export function isOfKind(value: Plain, kind: Kind, budget: Budget): boolean {
  switch (kind) {
    case 'string':
      return isText(value);
    case 'number':
      return isNumber(value);
    case 'integer': {
      const number = numberIn(value, budget);
      return typeof number === 'bigint' || (number instanceof Double && number.isWhole);
    }
    case 'boolean':
      return typeof value === 'boolean';
    case 'null':
      return value === null;
    case 'array':
      return isList(value);
    case 'object':
      return isObject(value);
    case 'empty':
      return isEmptyKind(value, budget);
    case 'unique': {
      if (!isList(value)) return false;
      // A made list is judged as `JSON.stringify` would write it.
      const text = value instanceof List ? jsonText(value, budget)?.text : undefined;
      const list = (text === undefined ? value : readJson(text, true)?.value) as WrittenList;
      budget.read(list.source.bytes);
      list.pass(budget, 1);
      budget.scan(list.source.bytes);
      return isUnique(list.items, budget);
    }
    default: {
      if (!isText(value)) return false;
      const { text, bytes } = comparedText(value, budget);
      // As for a text that is made: `json` reads all of it, and more slowly than a search.
      budget.make(bytes);
      return STRICT[kind]?.(text) ?? has(kind, text);
    }
  }
}

function isEmptyKind(value: Value, budget: Budget): boolean {
  if (value instanceof Text) return value.text === '';
  if (value instanceof WrittenText) return value.written.length === 2;
  if (value instanceof List) return value.items.length === 0;
  if (value instanceof Written) {
    const { isEmpty, blanks } = value.source.isEmpty;
    budget.read(blanks);
    return isEmpty;
  }
  if (!(value instanceof Members)) return false;
  budget.spend(value.members.length);
  return value.members.every((member) => member.value === undefined);
}

/** Whether no two items are equal. Only those are compared that can be. All of them are written. */
function isUnique(items: readonly Value[], budget: Budget): boolean {
  const alike = new Map<string, Value[]>();
  for (const item of items) {
    budget.spend(piecesOf(item));
    const key = contentOf(item);
    const others = alike.get(key) ?? [];
    for (const other of others) {
      budget.spend(1);
      if (isEqualWritten(item, other, budget)) return false;
    }
    others.push(item);
    alike.set(key, others);
  }
  return true;
}

/** A text that is the same for all values that are equal. Of whole numbers it has the double. */
function contentOf(value: Value): string {
  const parts: string[] = [];
  /** What is left to write, the next one at the end. Not a call for each level: see `buildValue`. */
  const rest: ({ text: string } | { value: Value })[] = [{ value }];
  for (let next = rest.pop(); next; next = rest.pop()) {
    if ('text' in next) {
      parts.push(next.text);
      continue;
    }
    const one = next.value;
    if (one instanceof WrittenList) {
      parts.push('[');
      rest.push({ text: ']' });
      for (const item of one.items.toReversed()) rest.push({ text: ',' }, { value: item });
    } else if (one instanceof WrittenObject) {
      parts.push('{');
      rest.push({ text: '}' });
      const members = [...lastOfEach(one)].sort(([a], [b]) => (a < b ? 1 : -1));
      for (const [name, member] of members) {
        rest.push({ text: ',' }, { value: member }, { text: `${JSON.stringify(name)}:` });
      }
    } else if (one instanceof WrittenText) {
      parts.push(JSON.stringify(plainText(one)));
    } else {
      parts.push(one instanceof WrittenNumber ? String(doubleOf(numberOf(one.written))) : String(plain(one)));
    }
  }
  return parts.join('');
}
