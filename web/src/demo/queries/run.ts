// The query language of the demo server, part 4: tree -> outputs of a record (Queries
// reference, sections 5 to 10), and a whole export (sections 12 to 14).

import * as exportDialog from '../../texts/export_dialog.ts';
import * as exporting from '../../texts/exporting.ts';
import * as queries from '../../texts/queries.ts';
import type { Fields } from '../../transport.ts';
import { FORMATS, Kept, testOf } from '../evaluate.ts';
import { Refusal } from '../handler.ts';
import { QUERY_BYTES, QUERY_OUTPUT_BYTES, TESTED_BYTES } from '../limits.ts';
import { utf8Length } from '../text.ts';
import { QueryError } from './lexer.ts';
import {
  calculate,
  calculated,
  Double,
  doubleOf,
  type NumberValue,
  negate,
  numberOf,
  orderOfNumbers,
  positionOf,
  type Sign,
  writeNumber,
} from './number.ts';
import {
  type Arrow,
  type AskName,
  type Comparison,
  type Condition,
  type EachName,
  type FunctionName,
  isAll,
  type Link,
  type MethodName,
  type Node,
  parse,
  type Step,
} from './parser.ts';
import { type Column, cellOf, columnsOf, headOf, LINE_ENDS, rowOf, type TableForm } from './table.ts';
import {
  addItems,
  Budget,
  bytesOf,
  copy,
  countItems,
  eachOnce,
  type Got,
  hasMember,
  held,
  isEmpty,
  isEqual,
  isList,
  isNumber,
  isObject,
  isOfKind,
  itemOf,
  itemsOf,
  type Json,
  JsonWriter,
  jsonFor,
  jsonText,
  keep,
  List,
  look,
  type Member,
  Members,
  memberOf,
  membersOf,
  newText,
  numberIn,
  orderOf,
  type Plain,
  plain,
  readJson,
  refTo,
  Stop,
  Text,
  textIn,
  type Value,
  WrittenNumber,
} from './values.ts';

/** A record as the demo has it. */
export interface QueryRecord {
  text: string;
  /** A record that is not in the file has none. */
  number?: number;
  key?: string;
}

/** What the functions of a query work with, for one record. */
interface Context {
  record: QueryRecord;
  /** The size of the record. */
  bytes: bigint;
  /** The values of the names that hold, from the outside. */
  names: Got[];
  /** The record itself, as conditions get it. */
  whole: Shared;
  /** For the place of a name: its value, as the conditions got it that asked last. */
  shared: Map<number, Shared>;
  budget: Budget;
}
/** A value of which many conditions need the JSON. */
interface Shared {
  value: Value;
  json: string | Kept | undefined;
}
type Run = (context: Context) => Got;

const contextOf = (record: QueryRecord, bytes: number, value: Value, budget: Budget): Context => ({
  ...{ record, bytes: BigInt(bytes), names: [], budget },
  ...{ whole: { value, json: new Kept(record.text) }, shared: new Map() },
});

const heldText = (text: string): Text => new Text(text, 'record');

// ------------------------------------------------------------------- nodes

/**
 * Makes a function of a node. It calls itself only for the levels of the text.
 *
 * @param isRecord  the first name is the record itself, and not what a step has made of it
 */
function build(node: Node, isRecord: boolean): Run {
  const run = buildNode(node, isRecord);
  return (context) => {
    context.budget.spend(1);
    return run(context);
  };
}

function buildNode(node: Node, isRecord: boolean): Run {
  const inner = (one: Node) => build(one, isRecord);
  switch (node.type) {
    case 'undefined':
      return () => undefined;
    case 'null':
      return () => null;
    case 'boolean':
    case 'number': {
      const { value } = node;
      return () => value;
    }
    case 'text': {
      const value = heldText(node.value);
      return () => value;
    }
    case 'line':
      return ({ record }) => (record.number === undefined ? undefined : BigInt(record.number));
    case 'key':
      return ({ record }) => (record.key === undefined ? undefined : heldText(record.key));
    case 'bytes':
      return ({ bytes }) => bytes;
    case 'name': {
      const { place } = node;
      return ({ names }) => names[place];
    }
    case 'template': {
      const parts = node.parts.map((part) => (typeof part === 'string' ? heldText(part) : inner(part)));
      return (context) => buildText(parts, context);
    }
    case 'list': {
      const items = node.items.map(({ isSpread, value }) => ({ isSpread, value: inner(value) }));
      return (context) => buildList(items, context);
    }
    case 'object':
      return buildObject(node.members, isRecord);
    case 'chain':
      return buildChain(node.of, node.links, isRecord);
    case 'not': {
      const of = inner(node.of);
      return (context) => isEmpty(look(of(context)), context.budget);
    }
    case 'negative': {
      const of = inner(node.of);
      return (context) => {
        const number = numberIn(look(of(context)), context.budget);
        return number === undefined ? undefined : negate(number);
      };
    }
    case 'calculation': {
      const first = inner(node.first);
      const more = node.more.map(({ sign, value }) => ({ sign, value: inner(value) }));
      return (context) => {
        let result = first(context);
        for (const { sign, value } of more) {
          const other = look(value(context));
          context.budget.spend(1);
          result = calculateValues(sign, result, other, context.budget);
        }
        return result;
      };
    }
    case 'comparison': {
      const [left, right] = [inner(node.left), inner(node.right)];
      const { operator } = node;
      const isEquality = operator === '==' || operator === '!=';
      // Only the word `undefined` asks whether a value is there.
      const isAsked = [node.left, node.right].some(({ type }) => type === 'undefined');
      const test =
        isEquality && !isAsked ? ofThose(COMPARISONS[operator], operator === '!=') : COMPARISONS[operator];
      return (context) => {
        const one = look(left(context));
        return test(one, look(right(context)), context.budget);
      };
    }
    case 'and':
      return buildRow(node.items.map(inner), (value, { budget }) => isEmpty(value, budget));
    case 'or':
      return buildRow(node.items.map(inner), (value, { budget }) => !isEmpty(value, budget));
    case 'else':
      return buildRow(node.items.map(inner), (value) => value !== undefined && value !== null);
    case 'choice': {
      const [condition, yes, no] = [inner(node.condition), inner(node.yes), inner(node.no)];
      return (context) => (isEmpty(look(condition(context)), context.budget) ? no(context) : yes(context));
    }
    case 'call': {
      const args = node.args.map(inner);
      const call = FUNCTIONS[node.name];
      return (context) =>
        call(
          args.map((arg) => arg(context)),
          context.budget,
        );
    }
    case 'is': {
      const { kind } = node;
      const value = inner(node.value);
      return (context) => isOfKind(look(value(context)), kind, context.budget);
    }
    case 'test': {
      const { pattern } = node;
      const value = inner(node.value);
      return (context) => {
        const text = textIn(look(value(context)), context.budget);
        if (!text) return false;
        context.budget.read(text.bytes);
        return search(pattern, text.text);
      };
    }
  }
}

/** V8 can compile a pattern anew while it searches, and find it too large then. */
function search(pattern: RegExp, text: string): boolean {
  try {
    return pattern.test(text);
  } catch (error) {
    throw error instanceof SyntaxError ? new Stop() : error;
  }
}

/** `a && b && c` and the like: the first value that decides, or the last one. */
function buildRow(items: readonly Run[], decides: (value: Plain, context: Context) => boolean): Run {
  return (context) => {
    let got: Got;
    for (const item of items) {
      got = item(context);
      if (decides(look(got), context)) break;
    }
    return got;
  };
}

function buildText(parts: readonly (Text | Run)[], context: Context): Text | undefined {
  const { budget } = context;
  let made = '';
  for (const part of parts) {
    const text = part instanceof Text ? part : asText(look(part(context)), budget);
    if (text === undefined) return undefined;
    budget.make(text.bytes);
    made += text.text;
  }
  return new Text(made, 'made');
}

function buildList(items: readonly { isSpread: boolean; value: Run }[], context: Context): List {
  const made: Value[] = [];
  for (const { isSpread, value } of items) {
    const got = value(context);
    if (!isSpread) made.push(keep(got, context.budget));
    else addItems(made, got, context.budget);
  }
  return new List(made);
}

function buildObject(
  members: readonly { name?: string; value: Node }[],
  isRecord: boolean,
): (context: Context) => Members {
  const parts = members.map(({ name, value }) => ({
    name: name === undefined ? undefined : heldText(name),
    value: build(value, isRecord),
  }));
  const names = new Set(members.map(({ name }) => name));
  /** The text tells that no name comes twice, so none is compared. */
  const isPlain = names.size === members.length && !names.has(undefined);
  return (context) => {
    const { budget } = context;
    const made: Member[] = [];
    for (const { name, value } of parts) {
      const got = value(context);
      const object = look(got);
      if (name) made.push({ name, value: keep(got, budget) });
      else if (isObject(object)) for (const member of membersOf(object, budget)) made.push(member);
    }
    return new Members(isPlain ? made : eachOnce(made, budget));
  };
}

/** A value as `String` gives it. */
function asText(value: Plain, budget: Budget): Text | undefined {
  if (value === null || typeof value === 'boolean') return heldText(String(value));
  if (value instanceof WrittenNumber) return new Text(value.written, 'made');
  if (isNumber(value)) return newText(writeNumber(value));
  return textIn(value, budget) ?? (value === undefined ? undefined : jsonText(value, budget));
}

function calculateValues(sign: Sign, left: Got, right: Value, budget: Budget): Value {
  const one = look(left);
  const number = numberIn(one, budget);
  if (number !== undefined) {
    const other = numberIn(right, budget);
    return other === undefined ? undefined : calculate(sign, number, other);
  }
  if (sign !== '+') return undefined;
  const end = textIn(right, budget);
  const start = end && textIn(one, budget);
  if (!start) return undefined;
  // A long sum of texts goes on in the memory of its first part.
  const goesOn = left instanceof Text && left.holder !== 'record';
  budget.make(goesOn ? end.bytes : start.bytes + end.bytes);
  return new Text(start.text + end.text, 'made');
}

type Compare = (left: Value, right: Value, budget: Budget) => boolean;
const ordered =
  (fits: (order: number) => boolean): Compare =>
  (left, right, budget) => {
    const order = orderOf(left, right, budget);
    return order !== undefined && fits(order);
  };

/** What is not there equals nothing, not even another value that is not there. */
const ofThose =
  (compare: Compare, otherwise: boolean): Compare =>
  (left, right, budget) =>
    left === undefined || right === undefined ? otherwise : compare(left, right, budget);

const COMPARISONS: Record<Comparison, Compare> = {
  '==': isEqual,
  '!=': (left, right, budget) => !isEqual(left, right, budget),
  '<': ordered((order) => order < 0),
  '<=': ordered((order) => order <= 0),
  '>': ordered((order) => order > 0),
  '>=': ordered((order) => order >= 0),
  in: (left, right, budget) => {
    const name = textIn(left, budget);
    return name !== undefined && hasMember(right, name, budget);
  },
};

// ------------------------------------------------------------------- links

type RunLink = (got: Got, context: Context) => Got;

function buildChain(of: Node, links: readonly Link[], isRecord: boolean): Run {
  const first = build(of, isRecord);
  const all = links.map((link) => buildLink(link, isRecord));
  const follow = (got: Got, from: number, context: Context): Got => {
    let value = got;
    for (let at = from; at < all.length; at++) {
      context.budget.spend(1);
      value = (all[at] as RunLink)(value, context);
    }
    return value;
  };
  const isOfRecord = isRecord && of.type === 'name' && of.place === 0;
  const steps = isOfRecord ? pickedSteps(links) : [];
  if (steps.length === 0) return (context) => follow(first(context), 0, context);

  // The program finds all fields of the record that the text names in one walk, before it runs.
  // So they cost what their links are, and not what stands before them in the record.
  const pick = (value: Value, most: number): Value => {
    let picked = value;
    for (const step of steps.slice(0, most)) {
      if (typeof step === 'number') picked = isList(picked) ? picked.items[step] : undefined;
      else picked = isObject(picked) ? held(memberOf(picked, step, new Budget())) : undefined;
    }
    return picked;
  };
  // A position can also mean a character of a text. Then the links are followed from there.
  const position = steps.findIndex((step) => typeof step === 'number');
  return (context) => {
    context.budget.spend(1 + steps.length);
    const record = look(context.names[0]);
    const value = pick(record, steps.length);
    if (value !== undefined || position < 0) return follow(value, steps.length, context);
    return follow(pick(record, position), position, context);
  };
}

/** The members and places at the start of a chain that the text fixes. */
function pickedSteps(links: readonly Link[]): (Text | number)[] {
  const steps: (Text | number)[] = [];
  for (const link of links) {
    if (link.type === 'member' && link.name !== 'length') {
      steps.push(heldText(link.name));
    } else if (link.type === 'at' && link.position.type === 'number') {
      const place = positionOf(link.position.value);
      if (place === undefined || place < 0) break;
      steps.push(place);
    } else {
      break;
    }
  }
  return steps;
}

function buildLink(link: Link, isRecord: boolean): RunLink {
  switch (link.type) {
    case 'member': {
      const name = heldText(link.name);
      return (got, { budget }) => memberOf(got, name, budget);
    }
    case 'at': {
      const position = build(link.position, isRecord);
      return (got, context) => valueAt(got, look(position(context)), context.budget);
    }
    case 'method': {
      const args = link.args.map((arg) => build(arg, isRecord));
      const [ofList, ofText] = [LIST_METHODS[link.name], TEXT_METHODS[link.name]];
      return (got, context) => {
        const { budget } = context;
        // All arguments are worked out, also when nothing fits.
        const given = args.map((arg) => arg(context));
        if (isList(look(got))) return ofList?.(got, given, budget);
        const text = textIn(look(got), budget);
        if (!text) return undefined;
        budget.read(text.bytes);
        return ofText?.(text, given.map(look), budget);
      };
    }
    case 'each': {
      const call = buildFunction(link.function, isRecord);
      const method = EACH[link.name];
      return (got, context) => {
        const list = look(got);
        if (!isList(list)) return undefined;
        const ask = (item: Value, at: number) => call([refTo(item), BigInt(at)], context);
        return method(itemsOf(list, context.budget), ask, context.budget);
      };
    }
    case 'ask': {
      const ask = buildCondition(link.condition, 'item');
      const method = ASK[link.name];
      return (got, context) => {
        const list = look(got);
        if (!isList(list)) return undefined;
        let at = 0;
        return method(itemsOf(list, context.budget), (item) => ask(item, context, at++), context.budget);
      };
    }
    case 'reduce': {
      const call = buildFunction(link.function, isRecord);
      const initial = link.initial && build(link.initial, isRecord);
      return (got, context) => {
        const list = look(got);
        if (!isList(list)) return undefined;
        const { budget } = context;
        let result: Value = initial ? keep(initial(context), budget) : undefined;
        let at = 0;
        for (const item of itemsOf(list, budget)) {
          result =
            at === 0 && !initial
              ? copy(item, budget)
              : keep(call([refTo(result), refTo(item), BigInt(at)], context), budget);
          at += 1;
        }
        return result;
      };
    }
  }
}

/** An arrow function. It gets a value for each name that it could have. */
function buildFunction(
  { first, names, body }: Arrow,
  isRecord: boolean,
): (values: Got[], context: Context) => Got {
  const run = build(body, isRecord);
  return (values, context) => {
    for (let at = 0; at < names; at++) context.names[first + at] = values[at];
    return run(context);
  };
}

// -------------------------------------------------------------- conditions

/** `at`: the place of the value in its list. A step has none. */
type Ask = (value: Value, context: Context, at?: number) => boolean;

/** @param search  a text alone looks at the text of the record, or at the value as an item */
function buildCondition({ reading, names }: Condition, search: 'record' | 'item'): Ask {
  const test = testOf(reading);
  return (value, context, index) => {
    const { record, bytes, whole, budget } = context;
    try {
      return test({
        value: value === whole.value ? whole.json : jsonFor(value, budget),
        search,
        record: {
          ...{ line: record.number, bytes: Number(bytes), raw: record.text, key: record.key },
          value: whole.json as Kept,
        },
        ...(index !== undefined && { index }),
        name: (name) => jsonOfName(names.get(name) as number, context),
        budget,
      });
    } catch (error) {
      // See `search`.
      throw error instanceof SyntaxError ? new Stop() : error;
    }
  };
}

/** The value of a name. All conditions that find the same one there share its JSON. */
function jsonOfName(place: number, { names, whole, shared, budget }: Context): string | Kept | undefined {
  const value = held(names[place]);
  if (value === whole.value) return whole.json;
  let last = shared.get(place);
  if (!last || last.value !== value) {
    const json = jsonFor(value, budget);
    last = { value, json: json === undefined ? undefined : new Kept(json) };
    shared.set(place, last);
  }
  return last.json;
}

/** `v[x]` */
function valueAt(got: Got, position: Value, budget: Budget): Got {
  const name = textIn(position, budget);
  if (name) return memberOf(got, name, budget);
  const place = placeOf(position, budget);
  if (place === undefined || place < 0 || isObject(look(got))) return undefined;
  return itemOf(got, place, budget);
}

function placeOf(value: Value, budget: Budget): number | undefined {
  const number = numberIn(value, budget);
  return number === undefined ? undefined : positionOf(number);
}

const EACH: Record<
  EachName,
  (items: Iterable<Value>, call: (item: Value, at: number) => Got, budget: Budget) => Got
> = {
  map: (items, call, budget) => {
    const made: Value[] = [];
    for (const item of items) made.push(keep(call(item, made.length), budget));
    return new List(made);
  },
  flatMap: (items, call, budget) => {
    const made: Value[] = [];
    let at = 0;
    for (const item of items) {
      const got = call(item, at++);
      if (isList(look(got))) addItems(made, got, budget);
      else made.push(keep(got, budget));
    }
    return new List(made);
  },
};

const ASK: Record<
  AskName,
  (items: Iterable<Value>, isKept: (item: Value) => boolean, budget: Budget) => Got
> = {
  filter: (items, isKept, budget) => {
    const made: Value[] = [];
    for (const item of items) if (isKept(item)) made.push(copy(item, budget));
    return new List(made);
  },
  some: (items, isKept) => {
    for (const item of items) if (isKept(item)) return true;
    return false;
  },
  every: (items, isKept) => {
    for (const item of items) if (!isKept(item)) return false;
    return true;
  },
  find: (items, isKept, budget) => {
    for (const item of items) if (isKept(item)) return copy(item, budget);
    return undefined;
  },
};

// ---------------------------------------------------------------- methods

/** The places from which and up to which `slice` takes, or nothing. */
function rangeOf(length: number, args: readonly Value[], budget: Budget): [number, number] | undefined {
  const cut = (place: number) => Math.min(Math.max(place < 0 ? length + place : place, 0), length);
  const range: [number, number] = [0, length];
  for (const [at, arg] of args.entries()) {
    const place = placeOf(arg, budget);
    if (place === undefined) return undefined;
    range[at] = cut(place);
  }
  return [range[0], Math.max(...range)];
}

/** Methods of a list. The first argument is one. */
const LIST_METHODS: { [N in MethodName]?: (got: Got, args: Got[], budget: Budget) => Got } = {
  includes: (got, [wanted], budget) => {
    const other = look(wanted);
    for (const item of itemsOf(look(got) as List, budget)) if (isEqual(item, other, budget)) return true;
    return false;
  },
  at: (got, [position], budget) => {
    const place = placeOf(look(position), budget);
    if (place === undefined) return undefined;
    const at = place < 0 ? countItems(look(got) as List, budget) + place : place;
    return at < 0 ? undefined : itemOf(got, at, budget);
  },
  slice: (got, args, budget) => {
    const list = look(got) as List;
    const range = rangeOf(countItems(list, budget), args.map(look), budget);
    if (!range) return undefined;
    const [from, to] = range;
    if (list instanceof List) {
      budget.spend(to - from);
      return new List(list.items.slice(from, to).map((item) => copy(item, budget)));
    }
    const made: Value[] = [];
    if (from < to) {
      let at = 0;
      for (const item of itemsOf(list, budget)) {
        if (at >= from) made.push(item);
        at += 1;
        if (at === to) break;
      }
    }
    return new List(made);
  },
  concat: (got, args, budget) => {
    const made: Value[] = [];
    addItems(made, got, budget);
    for (const arg of args) {
      if (isList(look(arg))) addItems(made, arg, budget);
      else made.push(keep(arg, budget));
    }
    return new List(made);
  },
  join: (got, args, budget) => {
    // An argument can be given and not be there.
    const between = args.length > 0 ? textIn(look(args[0]), budget) : heldText(',');
    if (!between) return undefined;
    const texts: string[] = [];
    for (const item of itemsOf(look(got) as List, budget)) {
      if (texts.length > 0) budget.make(between.bytes);
      const value = plain(item);
      const text = value === null ? undefined : asText(value, budget);
      if (text) budget.make(text.bytes);
      texts.push(text?.text ?? '');
    }
    return new Text(texts.join(between.text), 'made');
  },
};

type TextMethod = (text: Text, args: Value[], budget: Budget) => Value;

/** A method whose arguments are texts. */
const ofTexts =
  (method: (text: Text, args: Text[], budget: Budget) => Value): TextMethod =>
  (text, args, budget) => {
    const texts: Text[] = [];
    for (const arg of args) {
      const one = textIn(arg, budget);
      if (!one) return undefined;
      texts.push(one);
    }
    return method(text, texts, budget);
  };

/** How often a text has another one that is not empty. */
function countOf(text: string, part: string): number {
  let count = 0;
  for (let at = text.indexOf(part); at >= 0; at = text.indexOf(part, at + part.length)) count += 1;
  return count;
}

const changed = (change: (text: string) => string): TextMethod =>
  ofTexts((text, _, budget) => {
    budget.make(text.bytes);
    const made = new Text(change(text.text), 'made');
    // Some letters get longer.
    budget.make(Math.max(made.bytes - text.bytes, 0));
    return made;
  });

/** Methods of a text. Reading it is counted already. */
const TEXT_METHODS: { [N in MethodName]?: TextMethod } = {
  includes: ofTexts((text, [part], budget) => {
    if (!part || part.bytes > text.bytes) return false;
    // The search gets ready for all of it first.
    budget.read(part.bytes);
    return text.text.includes(part.text);
  }),
  at: (text, [position], budget) => {
    const place = placeOf(position, budget);
    if (place === undefined) return undefined;
    const from = place < 0 ? text.length + place : place;
    const character = from < 0 ? '' : text.slice(from, from + 1);
    return character === '' ? undefined : text.part(character, budget);
  },
  slice: (text, args, budget) => {
    const range = rangeOf(text.length, args, budget);
    return range && text.part(text.slice(...range), budget);
  },
  startsWith: ofTexts((text, [start]) => text.text.startsWith(start?.text ?? '')),
  endsWith: ofTexts((text, [end]) => text.text.endsWith(end?.text ?? '')),
  toLowerCase: changed((text) => text.toLowerCase()),
  toUpperCase: changed((text) => text.toUpperCase()),
  trim: ofTexts((text, _, budget) => {
    const trimmed = text.text.trim();
    return trimmed.length === text.text.length ? text.kept(budget) : text.part(trimmed, budget);
  }),
  split: ofTexts((text, [between], budget) => {
    if (!between || between.bytes > text.bytes) return new List([text.part(text.text, budget)]);
    budget.read(between.bytes);
    const isByCharacter = between.text === '';
    // Counted before: there can be more parts than there is memory for.
    budget.spend(isByCharacter ? text.length : countOf(text.text, between.text) + 1);
    const parts = isByCharacter ? text.characters() : text.text.split(between.text);
    return new List(parts.map((part) => text.part(part, budget)));
  }),
  replaceAll: ofTexts((text, [part, other], budget) => {
    if (!part || !other) return undefined;
    if (part.bytes > text.bytes) {
      budget.make(text.bytes);
      return new Text(text.text, 'made');
    }
    budget.read(part.bytes);
    // An empty text stands before each character and at the end.
    const count = part.text === '' ? text.length + 1 : countOf(text.text, part.text);
    budget.spend(count);
    budget.make(text.bytes + count * (other.bytes - part.bytes));
    if (part.text !== '') return new Text(text.text.split(part.text).join(other.text), 'made');
    const characters = text.characters().map((char) => char + other.text);
    return new Text(other.text + characters.join(''), 'made');
  }),
  padStart: (text, args, budget) => {
    const wanted = placeOf(args[0], budget);
    const fill = args.length > 1 ? textIn(args[1], budget) : heldText(' ');
    if (wanted === undefined || !fill) return undefined;
    const lacks = wanted - text.length;
    if (lacks <= 0 || fill.text === '') return text.kept(budget);
    budget.read(fill.bytes);
    const whole = Math.floor(lacks / fill.length);
    const rest = fill.slice(0, lacks % fill.length);
    budget.make(whole * fill.bytes + bytesOf(rest) + text.bytes);
    return new Text(fill.text.repeat(whole) + rest + text.text, 'made');
  },
};

// --------------------------------------------------------------- functions

type Call = (args: Got[], budget: Budget) => Got;

const ofObject =
  (make: (members: Member[], budget: Budget) => Value[]): Call =>
  ([got], budget) => {
    const object = look(got);
    return isObject(object) ? new List(make(membersOf(object, budget), budget)) : undefined;
  };

const ofNumber =
  (exact: (number: bigint) => bigint, change: (number: number) => number): Call =>
  ([got], budget) => {
    const number = numberIn(look(got), budget);
    if (typeof number === 'bigint') return exact(number);
    return number instanceof Double ? calculated(change(number.value)) : undefined;
  };
const rounded = (round: (number: number) => number): Call => ofNumber((number) => number, round);

const ofNumbers =
  (isBetter: (order: number) => boolean): Call =>
  (args, budget) => {
    const numbers = args.map((arg) => numberIn(look(arg), budget));
    let best: NumberValue | undefined;
    for (const number of numbers) {
      if (number === undefined) return undefined;
      if (best === undefined || isBetter(orderOfNumbers(number, best))) best = number;
    }
    return typeof best === 'bigint' ? best : calculated(doubleOf(best as Double));
  };

const FUNCTIONS: Record<FunctionName, Call> = {
  Number: ([got], budget) => {
    const value = look(got);
    if (typeof value === 'boolean') return value ? 1n : 0n;
    if (isNumber(value)) return value;
    const read = textIn(value, budget);
    if (!read) return undefined;
    // Each digit counts, so this is slower than a search.
    budget.make(read.bytes);
    const text = read.text.trim();
    const number = FORMATS.numeric?.(text) ? numberOf(text) : undefined;
    return number !== undefined && !Number.isFinite(doubleOf(number)) ? undefined : number;
  },
  String: ([got], budget) => asText(look(got), budget)?.kept(budget),
  'Object.keys': ofObject((members) => members.map(({ name }) => name)),
  'Object.values': ofObject((members) => members.map(({ value }) => value)),
  'Object.entries': ofObject((members, budget) => {
    // A list with two items for each.
    budget.spend(2 * members.length);
    return members.map(({ name, value }) => new List([name, value]));
  }),
  'Object.fromEntries': ([got], budget) => {
    const list = look(got);
    if (!isList(list)) return undefined;
    const made: Member[] = [];
    for (const item of itemsOf(list, budget)) {
      if (!isList(item)) return undefined;
      const entry = refTo(item);
      const name = textIn(look(itemOf(entry, 0, budget)), budget)?.kept(budget);
      if (!name) return undefined;
      budget.spend(1);
      made.push({ name, value: keep(itemOf(entry, 1, budget), budget) });
    }
    return new Members(eachOnce(made, budget));
  },
  'JSON.parse': ([got], budget) => {
    const text = textIn(look(got), budget);
    if (!text) return undefined;
    // More than for a search: each value in it is made.
    budget.spend(Math.ceil(text.bytes / 16));
    // The program copies one that it has made.
    if (text.holder !== 'record') budget.spend(1);
    return readJson(text.text, text.holder !== 'record')?.value;
  },
  'JSON.stringify': ([got], budget) => jsonText(held(got), budget)?.kept(budget),
  'Array.isArray': ([got]) => isList(look(got)),
  'Math.floor': rounded(Math.floor),
  'Math.ceil': rounded(Math.ceil),
  'Math.round': rounded(Math.round),
  'Math.trunc': rounded(Math.trunc),
  'Math.abs': ofNumber((number) => (number < 0n ? -number : number), Math.abs),
  'Math.min': ofNumbers((order) => order < 0),
  'Math.max': ofNumbers((order) => order > 0),
};

// ------------------------------------------------------------------- steps

/** The outputs of a value that goes into a step. */
function buildSteps(steps: readonly Step[]): (record: Value, context: Context) => Value[] {
  // Behind a step that is no filter the name is another value.
  const made = steps.findIndex(({ name }) => name !== 'filter');
  const calls = steps.map((step, at) => {
    const isRecord = made < 0 || at <= made;
    return step.name === 'filter'
      ? { name: step.name, ask: buildCondition(step.condition, isRecord ? 'record' : 'item') }
      : { name: step.name, call: buildFunction(step.function, isRecord) };
  });
  return (record, context) => {
    const { budget } = context;
    let values = [record];
    for (const step of calls) {
      const next: Value[] = [];
      for (const value of values) {
        budget.spend(1);
        if (step.name === 'filter') {
          if (step.ask(value, context)) next.push(value);
          continue;
        }
        const got = step.call([refTo(value)], context);
        if (step.name === 'flatMap' && isList(look(got))) {
          addItems(next, got, budget);
        } else {
          next.push(keep(got, budget));
        }
      }
      values = next;
    }
    return values;
  };
}

// ----------------------------------------------------------------- exports

/** What an export and its preview have in common. */
export type ExportSettings = Omit<Fields<'export'>, 'view' | 'path' | 'overwrite'>;

/** What becomes of a record: its outputs, or why it has none. */
export type Outcome = string[] | 'broken' | 'failed';

/** An export whose query was read. */
export interface OpenExport {
  /** Of a table. */
  readonly columns: readonly Column[] | null;
  /** The outputs of a record as they are written, without what stands between them. */
  outputsOf(record: QueryRecord): Outcome;
  /** The text of an export with these outputs. */
  textOf(outputs: readonly string[]): string;
}

/**
 * Throws a `QueryError` when the query cannot be read, or gives no columns for a table, and then a
 * `Refusal` when what stands for values that are not there is no JSON.
 */
export function openExport(settings: ExportSettings): OpenExport {
  const { format, query = '', missing = 'omit', guard = true, excel = false } = settings;
  if (isAll(query)) {
    if (missing !== 'omit') missingOf(missing.value);
    return openWithoutQuery(format);
  }
  const steps = parse(query);
  const columns = format === 'csv' || format === 'tsv' ? columnsOf(steps) : null;
  const run = buildSteps(steps);
  const other = missing === 'omit' ? null : missingOf(missing.value);
  const isOmitted = other === null;

  if (columns === null || format === 'json' || format === 'jsonl') {
    const outputsOf = (record: QueryRecord) =>
      runOn(record, run, other?.json ?? null, (output, json) =>
        output === undefined && isOmitted ? null : json.write(output),
      );
    return { columns: null, outputsOf, textOf: format === 'json' ? asArray : asLines };
  }

  const form: TableForm = { format, columns, isGuarded: guard, missing: '' };
  if (other) {
    const json = new JsonWriter(null, QUERY_OUTPUT_BYTES);
    form.missing = cellOf(other.value, { ...form, isGuarded: false }, json);
  }
  const end = LINE_ENDS[format];
  const head = `${excel ? '\ufeff' : ''}${headOf(form)}${end}`;
  return {
    columns,
    outputsOf: (record) =>
      runOn(record, run, other?.json ?? null, (output, json, most) => {
        if (output === undefined && isOmitted) return null;
        const text = rowOf(output, form, json, most);
        return { text, bytes: utf8Length(text) };
      }),
    textOf: (outputs) => head + outputs.map((output) => output + end).join(''),
  };
}

const asLines = (outputs: readonly string[]): string => outputs.map((output) => `${output}\n`).join('');
const asArray = (outputs: readonly string[]): string =>
  outputs.length > 0 ? `[\n${outputs.join(',\n')}\n]\n` : '[]\n';

/** The records as they are written. */
function openWithoutQuery(format: ExportSettings['format']): OpenExport {
  if (format === 'jsonl') {
    return { columns: null, outputsOf: ({ text }) => [text.replaceAll('\n', ' ')], textOf: asLines };
  }
  if (format === 'json') {
    const outputsOf = ({ text }: QueryRecord): Outcome => (readJson(text) ? [text] : 'broken');
    return { columns: null, outputsOf, textOf: asArray };
  }
  // Whoever knows the profile makes a query of it first.
  throw new QueryError(queries.fieldsUnknown);
}

/** The value that stands for one that is not there. */
function missingOf(text: string): { value: Value; json: string } {
  if (utf8Length(text) > QUERY_BYTES) throw new Refusal('bad_request', exporting.valueTooLong);
  const read = readJson(text);
  if (!read) throw new Refusal('bad_request', exportDialog.notJson);
  const json = new JsonWriter(null, QUERY_OUTPUT_BYTES).write(read.value).text;
  return { value: read.value, json };
}

/** Writes an output. `null`: it is left out. `most`: the characters that are left. */
type Write = (output: Value, json: JsonWriter, most: number) => Json | null;

function runOn(
  record: QueryRecord,
  run: (record: Value, context: Context) => Value[],
  missing: string | null,
  write: Write,
): Outcome {
  if (record.text.length > TESTED_BYTES) return 'failed';
  const bytes = utf8Length(record.text);
  if (bytes > TESTED_BYTES) return 'failed';
  const read = readJson(record.text);
  if (!read) return 'broken';
  try {
    const budget = new Budget();
    budget.read(bytes);
    const outputs = run(read.value, contextOf(record, bytes, read.value, budget));
    const writer = new JsonWriter(missing, QUERY_OUTPUT_BYTES);
    const texts: string[] = [];
    let left = QUERY_OUTPUT_BYTES;
    for (const output of outputs) {
      const written = write(output, writer, left);
      if (!written) continue;
      left -= written.bytes;
      if (left < 0) return 'failed';
      texts.push(written.text);
    }
    return texts;
  } catch (error) {
    if (error instanceof Stop || hasNoRoom(error)) return 'failed';
    throw error;
  }
}

/**
 * Whether the browser had no room for a text or a list, or no stack for a search. That is a limit
 * too, although the program has another one (see `readPattern`). Firefox has an error of its own
 * for the stack.
 */
const hasNoRoom = (error: unknown): boolean =>
  error instanceof RangeError || (error instanceof Error && error.name === 'InternalError');

/** The steps that a query takes for a record, for the tests. Throws a `Stop` above the limit. */
export function stepsOf(query: string, text: string): number {
  const budget = new Budget();
  const bytes = utf8Length(text);
  budget.read(bytes);
  const { value } = readJson(text) ?? {};
  const record = { text, number: 1 };
  buildSteps(parse(query))(value, contextOf(record, bytes, value, budget));
  return budget.used;
}

/** A whole export, in memory. */
export interface Written {
  text: string;
  /** The outputs. */
  records: number;
  /** Broken records. */
  skipped: number;
  /** Records that were too large, or broke a limit. */
  failed: number;
  /** The number of the first one. */
  firstFailed?: number;
}

/** Throws a `QueryError` (`code: 'query'`) when the query does not parse. */
export function write(records: Iterable<QueryRecord>, settings: ExportSettings): Written {
  const { outputsOf, textOf: whole } = openExport(settings);
  const outputs: string[] = [];
  let skipped = 0;
  let failed = 0;
  let firstFailed: number | undefined;
  for (const record of records) {
    const outcome = outputsOf(record);
    if (outcome === 'broken') {
      skipped += 1;
    } else if (outcome === 'failed') {
      failed += 1;
      firstFailed ??= record.number;
    } else {
      for (const output of outcome) outputs.push(output);
    }
  }
  const text = whole(outputs);
  return {
    text,
    records: outputs.length,
    skipped,
    failed,
    ...(firstFailed !== undefined && { firstFailed }),
  };
}
