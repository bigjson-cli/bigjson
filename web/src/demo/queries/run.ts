// The query language of the demo server, part 4: tree -> outputs of a record (Queries
// reference, sections 5 to 10), and a whole export (sections 12 to 14).
import type { Fields } from '../../transport.ts';
import { FORMATS } from '../evaluate.ts';
import { Refusal } from '../handler.ts';
import { QUERY_OUTPUT_BYTES, QUERY_STEPS } from '../limits.ts';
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
} from './number.ts';
import {
  type Arrow,
  type Comparison,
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
  Budget,
  isEmpty,
  isEqual,
  isNumber,
  isOfKind,
  type Json,
  JsonWriter,
  List,
  lengthOf,
  Members,
  orderOf,
  type Plain,
  partOf,
  plain,
  readJson,
  Stop,
  type Value,
  WrittenNumber,
} from './values.ts';

/** A record above this size is not read: TESTED_RECORD_MAX_BYTES of the program. */
const RECORD_BYTES = 64 * 1024 * 1024;

/** A record as the demo has it. */
export interface QueryRecord {
  text: string;
  number: number;
  key?: string;
}

/** What the functions of a query work with, for one record. */
interface Context {
  record: QueryRecord;
  /** The size of the record. */
  bytes: bigint;
  /** The values of the names that hold, from the outside. */
  names: Value[];
  budget: Budget;
  /** Writes as `JSON.stringify` does, whatever the settings of the export. */
  json: JsonWriter;
}
type Run = (context: Context) => Value;

// ------------------------------------------------------------------- nodes

/** Makes a function of a node. It calls itself only for the levels of the text. */
function build(node: Node): Run {
  const run = buildNode(node);
  return (context) => {
    context.budget.spend(1);
    return run(context);
  };
}

function buildNode(node: Node): Run {
  switch (node.type) {
    case 'undefined':
      return () => undefined;
    case 'null':
      return () => null;
    case 'boolean':
    case 'number':
    case 'text': {
      const { value } = node;
      return () => value;
    }
    case 'line':
      return ({ record }) => BigInt(record.number);
    case 'key':
      return ({ record }) => record.key;
    case 'bytes':
      return ({ bytes }) => bytes;
    case 'name': {
      const { place } = node;
      return ({ names }) => names[place];
    }
    case 'template': {
      const parts = node.parts.map((part) => (typeof part === 'string' ? part : build(part)));
      return (context) => buildText(parts, context);
    }
    case 'list': {
      const items = node.items.map(({ isSpread, value }) => ({ isSpread, value: build(value) }));
      return (context) => buildList(items, context);
    }
    case 'object': {
      const members = node.members.map(({ name, value }) => ({ name, value: build(value) }));
      return (context) => buildObject(members, context);
    }
    case 'chain': {
      const of = build(node.of);
      const links = node.links.map(buildLink);
      return (context) => {
        let value = of(context);
        for (const link of links) {
          context.budget.spend(1);
          value = link(value, context);
        }
        return value;
      };
    }
    case 'not': {
      const of = build(node.of);
      return (context) => isEmpty(of(context), context.budget);
    }
    case 'negative': {
      const of = build(node.of);
      return (context) => {
        const value = plain(of(context), context.budget);
        return isNumber(value) ? negate(value) : undefined;
      };
    }
    case 'calculation': {
      const first = build(node.first);
      const more = node.more.map(({ sign, value }) => ({ sign, value: build(value) }));
      return (context) => {
        let result = first(context);
        for (const { sign, value } of more) result = calculateValues(sign, result, value(context), context);
        return result;
      };
    }
    case 'comparison': {
      const [left, right] = [build(node.left), build(node.right)];
      const test = COMPARISONS[node.operator];
      return (context) => test(left(context), right(context), context.budget);
    }
    case 'and':
      return buildRow(node.items, (value, { budget }) => isEmpty(value, budget));
    case 'or':
      return buildRow(node.items, (value, { budget }) => !isEmpty(value, budget));
    case 'else':
      return buildRow(node.items, (value) => value !== undefined && value !== null);
    case 'choice': {
      const [condition, yes, no] = [build(node.condition), build(node.yes), build(node.no)];
      return (context) => (isEmpty(condition(context), context.budget) ? no(context) : yes(context));
    }
    case 'call': {
      const args = node.args.map(build);
      const call = FUNCTIONS[node.name];
      return (context) =>
        call(
          args.map((arg) => arg(context)),
          context,
        );
    }
    case 'is': {
      const { kind } = node;
      const value = build(node.value);
      return (context) => isOfKind(value(context), kind, context.json, context.budget);
    }
    case 'test': {
      const { pattern } = node;
      const value = build(node.value);
      return (context) => {
        const text = plain(value(context), context.budget);
        if (typeof text !== 'string') return false;
        context.budget.read(text);
        return search(pattern, text);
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
function buildRow(nodes: readonly Node[], decides: (value: Value, context: Context) => boolean): Run {
  const items = nodes.map(build);
  return (context) => {
    let value: Value;
    for (const item of items) {
      value = item(context);
      if (decides(value, context)) break;
    }
    return value;
  };
}

function buildText(parts: readonly (string | Run)[], context: Context): string | undefined {
  let made = '';
  for (const part of parts) {
    const text = typeof part === 'string' ? part : textOf(part(context), context);
    if (text === undefined) return undefined;
    context.budget.make(text.length);
    made += text;
  }
  return made;
}

function buildList(items: readonly { isSpread: boolean; value: Run }[], context: Context): List {
  const made: Value[] = [];
  for (const { isSpread, value } of items) {
    const item = value(context);
    if (!isSpread) made.push(item);
    else if (item instanceof List) addItems(made, item, context);
  }
  return new List(made);
}

function buildObject(
  members: readonly { name: string | undefined; value: Run }[],
  context: Context,
): Members {
  const made = new Map<string, Value>();
  for (const { name, value } of members) {
    const member = value(context);
    if (name !== undefined) {
      made.set(name, member);
    } else if (member instanceof Members) {
      context.budget.spend(member.members.size);
      for (const [innerName, inner] of member.members) made.set(innerName, inner);
    }
  }
  return new Members(made);
}

/** Not with `push(...items)`: a list can be longer than the stack. */
function addItems(made: Value[], { items }: List, { budget }: Context): void {
  budget.spend(items.length);
  for (const item of items) made.push(item);
}

/** A value as `String` gives it. */
function textOf(value: Value, { budget, json }: Context): string | undefined {
  if (value === undefined) return undefined;
  const text = value instanceof WrittenNumber ? value.written : plain(value, budget);
  if (typeof text === 'string') return text;
  const written = json.write(text).text;
  budget.make(written.length);
  return written;
}

function calculateValues(sign: Sign, left: Value, right: Value, { budget }: Context): Value {
  budget.spend(1);
  const [a, b] = [plain(left, budget), plain(right, budget)];
  if (isNumber(a) && isNumber(b)) return calculate(sign, a, b);
  if (sign !== '+' || typeof a !== 'string' || typeof b !== 'string') return undefined;
  budget.make(a.length + b.length);
  return a + b;
}

type Compare = (left: Value, right: Value, budget: Budget) => boolean;
const ordered =
  (fits: (order: number) => boolean): Compare =>
  (left, right, budget) => {
    const order = orderOf(left, right, budget);
    return order !== undefined && fits(order);
  };

const COMPARISONS: Record<Comparison, Compare> = {
  '==': isEqual,
  '!=': (left, right, budget) => !isEqual(left, right, budget),
  '<': ordered((order) => order < 0),
  '<=': ordered((order) => order <= 0),
  '>': ordered((order) => order > 0),
  '>=': ordered((order) => order >= 0),
  in: (left, right, budget) => {
    const name = plain(left, budget);
    return typeof name === 'string' && right instanceof Members && right.members.has(name);
  },
};

// ------------------------------------------------------------------- links

type RunLink = (value: Value, context: Context) => Value;

function buildLink(link: Link): RunLink {
  switch (link.type) {
    case 'member': {
      const { name } = link;
      return (value, { budget }) => memberOf(value, name, budget);
    }
    case 'at': {
      const position = build(link.position);
      return (value, context) => itemAt(value, position(context), context.budget);
    }
    case 'method': {
      const args = link.args.map(build);
      const method = METHODS[link.name];
      return (value, context) =>
        method(
          plain(value, context.budget),
          args.map((arg) => arg(context)),
          context,
        );
    }
    case 'each': {
      const call = buildFunction(link.function);
      const method = EACH[link.name];
      return (value, context) => {
        if (!(value instanceof List)) return undefined;
        const ask = (item: Value, at: number) => {
          // Here and not for the whole list: `find` can stop at the first one.
          context.budget.spend(1);
          return call([item, BigInt(at)], context);
        };
        return method(value.items, ask, context);
      };
    }
    case 'reduce': {
      const call = buildFunction(link.function);
      const initial = link.initial && build(link.initial);
      return (value, context) => {
        if (!(value instanceof List)) return undefined;
        let result = initial ? initial(context) : value.items[0];
        context.budget.spend(value.items.length);
        for (let at = initial ? 0 : 1; at < value.items.length; at++) {
          result = call([result, value.items[at], BigInt(at)], context);
        }
        return result;
      };
    }
  }
}

/** An arrow function. It gets a value for each name that it could have. */
function buildFunction({ first, names, body }: Arrow): (values: Value[], context: Context) => Value {
  const run = build(body);
  return (values, context) => {
    for (let at = 0; at < names; at++) context.names[first + at] = values[at];
    return run(context);
  };
}

function memberOf(value: Value, name: string, budget: Budget): Value {
  if (value instanceof Members) return value.members.get(name);
  if (name !== 'length') return undefined;
  if (value instanceof List) return BigInt(value.items.length);
  const text = plain(value, budget);
  if (typeof text !== 'string') return undefined;
  return BigInt(lengthOf(text, budget));
}

function itemAt(value: Value, position: Value, budget: Budget): Value {
  const at = plain(position, budget);
  if (typeof at === 'string') return memberOf(value, at, budget);
  const place = placeOf(at);
  if (place === undefined || place < 0) return undefined;
  return value instanceof List ? value.items[place] : characterAt(plain(value, budget), place, budget);
}

const placeOf = (value: Plain): number | undefined => (isNumber(value) ? positionOf(value) : undefined);

/** `undefined` for a value that is no text, and for a place outside of it. */
function characterAt(value: Plain, place: number, budget: Budget): string | undefined {
  if (typeof value !== 'string') return undefined;
  return partOf(value, place, place + 1, budget) || undefined;
}

const EACH: Record<
  EachName,
  (items: readonly Value[], call: (item: Value, at: number) => Value, context: Context) => Value
> = {
  map: (items, call) => new List(items.map(call)),
  filter: (items, call) => new List(items.filter((item, at) => call(item, at) === true)),
  flatMap: (items, call, context) => {
    const made: Value[] = [];
    for (const [at, item] of items.entries()) {
      const result = call(item, at);
      if (result instanceof List) addItems(made, result, context);
      else made.push(result);
    }
    return new List(made);
  },
  some: (items, call) => items.some((item, at) => call(item, at) === true),
  every: (items, call) => items.every((item, at) => call(item, at) === true),
  find: (items, call) => items.find((item, at) => call(item, at) === true),
};

// ----------------------------------------------------------------- methods

type Method = (value: Plain, args: Value[], context: Context) => Value;

/** A method of a text whose arguments are texts. */
const ofTexts =
  (method: (text: string, args: string[], budget: Budget) => Value): Method =>
  (value, args, { budget }) => {
    const texts = args.map((arg) => plain(arg, budget));
    if (typeof value !== 'string' || !texts.every((text) => typeof text === 'string')) return undefined;
    budget.read(value);
    return method(value, texts, budget);
  };

/** How often a text has another one that is not empty. It takes a step for each. */
function countOf(text: string, part: string, budget: Budget): number {
  let count = 0;
  for (let at = text.indexOf(part); at >= 0; at = text.indexOf(part, at + part.length)) {
    budget.spend(1);
    count += 1;
  }
  return count;
}

/** Texts with another one between them. */
function join(texts: readonly string[], between: string, budget: Budget): string {
  let length = between.length * Math.max(texts.length - 1, 0);
  for (const text of texts) length += text.length;
  budget.make(length);
  return texts.join(between);
}

/** An argument, or what stands for one that is left out. One can be given and not be there. */
const argumentOr = (other: Value, args: readonly Value[], at: number): Value =>
  at < args.length ? args[at] : other;

/** The places from which and up to which `slice` takes, or nothing. */
function rangeOf(length: number, args: readonly Value[], budget: Budget): [number, number] | undefined {
  const places = args.map((arg) => placeOf(plain(arg, budget)));
  if (places.includes(undefined)) return undefined;
  const cut = (place: number) => Math.min(Math.max(place < 0 ? length + place : place, 0), length);
  const [from = 0, to = length] = places as number[];
  return [cut(from), Math.max(cut(from), cut(to))];
}

const changed =
  (change: (text: string) => string): Method =>
  (value, args, context) =>
    ofTexts((text, _, budget) => {
      budget.make(text.length);
      return change(text);
    })(value, args, context);

const METHODS: Record<MethodName, Method> = {
  includes: (value, args, context) => {
    if (!(value instanceof List))
      return ofTexts((text, [part = '']) => text.includes(part))(value, args, context);
    return value.items.some((item) => isEqual(item, args[0], context.budget));
  },
  at: (value, [position], { budget }) => {
    const place = placeOf(plain(position, budget));
    if (place === undefined) return undefined;
    if (value instanceof List) return value.items[place < 0 ? value.items.length + place : place];
    if (typeof value !== 'string') return undefined;
    const from = place < 0 ? lengthOf(value, budget) + place : place;
    return from < 0 ? undefined : characterAt(value, from, budget);
  },
  slice: (value, args, { budget }) => {
    if (value instanceof List) {
      const range = rangeOf(value.items.length, args, budget);
      if (!range) return undefined;
      budget.spend(range[1] - range[0]);
      return new List(value.items.slice(...range));
    }
    if (typeof value !== 'string') return undefined;
    const range = rangeOf(lengthOf(value, budget), args, budget);
    if (!range) return undefined;
    budget.make(range[1] - range[0]);
    return partOf(value, ...range, budget);
  },
  concat: (value, args, context) => {
    if (!(value instanceof List)) return undefined;
    const made: Value[] = [];
    addItems(made, value, context);
    for (const arg of args) {
      if (arg instanceof List) addItems(made, arg, context);
      else made.push(arg);
    }
    return new List(made);
  },
  join: (value, args, context) => {
    const between = plain(argumentOr(',', args, 0), context.budget);
    if (!(value instanceof List) || typeof between !== 'string') return undefined;
    context.budget.spend(value.items.length);
    const texts = value.items.map((item) => (item === null ? '' : (textOf(item, context) ?? '')));
    return join(texts, between, context.budget);
  },
  startsWith: ofTexts((text, [start = '']) => text.startsWith(start)),
  endsWith: ofTexts((text, [end = '']) => text.endsWith(end)),
  toLowerCase: changed((text) => text.toLowerCase()),
  toUpperCase: changed((text) => text.toUpperCase()),
  trim: changed((text) => text.trim()),
  split: ofTexts((text, [between = ''], budget) => {
    budget.make(text.length);
    budget.spend(between === '' ? lengthOf(text, budget) : countOf(text, between, budget));
    return new List(between === '' ? (budget.charactersOf(text) ?? text.split('')) : text.split(between));
  }),
  replaceAll: ofTexts((text, [part = '', other = ''], budget) => {
    // An empty text stands before each character and at the end.
    const count = part === '' ? lengthOf(text, budget) + 1 : countOf(text, part, budget);
    budget.make(text.length + count * Math.max(other.length - part.length, 0));
    if (part !== '') return text.split(part).join(other);
    budget.spend(count);
    return other + (budget.charactersOf(text) ?? text.split('')).map((char) => char + other).join('');
  }),
  padStart: (value, args, { budget }) => {
    const most = placeOf(plain(args[0], budget));
    const text = plain(argumentOr(' ', args, 1), budget);
    if (typeof value !== 'string' || most === undefined || typeof text !== 'string') return undefined;
    const lacks = most - lengthOf(value, budget);
    if (lacks <= 0 || text === '') return value;
    budget.make(lacks + value.length);
    const characters = lengthOf(text, budget);
    const whole = text.repeat(Math.floor(lacks / characters));
    return whole + partOf(text, 0, lacks % characters, budget) + value;
  },
};

// --------------------------------------------------------------- functions

type Call = (args: Value[], context: Context) => Value;

const ofObject =
  (make: (members: ReadonlyMap<string, Value>) => Value[]): Call =>
  ([value], { budget }) => {
    if (!(value instanceof Members)) return undefined;
    budget.spend(value.members.size);
    return new List(make(value.members));
  };

const ofNumber =
  (exact: (number: bigint) => bigint, change: (number: number) => number): Call =>
  ([value], { budget }) => {
    const number = plain(value, budget);
    if (typeof number === 'bigint') return exact(number);
    return number instanceof Double ? calculated(change(number.value)) : undefined;
  };
const rounded = (round: (number: number) => number): Call => ofNumber((number) => number, round);

const ofNumbers =
  (isBetter: (order: number) => boolean): Call =>
  (args, { budget }) => {
    let best: NumberValue | undefined;
    for (const arg of args) {
      const number = plain(arg, budget);
      if (!isNumber(number)) return undefined;
      if (best === undefined || isBetter(orderOfNumbers(number, best))) best = number;
    }
    return typeof best === 'bigint' ? best : calculated(doubleOf(best as Double));
  };

const FUNCTIONS: Record<FunctionName, Call> = {
  Number: ([value], { budget }) => {
    const read = plain(value, budget);
    if (typeof read === 'boolean') return read ? 1n : 0n;
    if (typeof read !== 'string') return isNumber(read) ? value : undefined;
    // Each digit counts, so this is slower than a search.
    budget.make(read.length);
    const text = read.trim();
    const number = FORMATS.numeric?.(text) ? numberOf(text) : undefined;
    return number && !Number.isFinite(doubleOf(number)) ? undefined : number;
  },
  String: ([value], context) => textOf(value, context),
  'Object.keys': ofObject((members) => [...members.keys()]),
  'Object.values': ofObject((members) => [...members.values()]),
  'Object.entries': ofObject((members) => [...members].map((entry) => new List(entry))),
  'Object.fromEntries': ([list], { budget }) => {
    if (!(list instanceof List)) return undefined;
    budget.spend(list.items.length);
    const made = new Map<string, Value>();
    for (const entry of list.items) {
      const name = entry instanceof List ? plain(entry.items[0], budget) : undefined;
      if (typeof name !== 'string') return undefined;
      made.set(name, (entry as List).items[1]);
    }
    return new Members(made);
  },
  'JSON.parse': ([value], { budget }) => {
    const text = plain(value, budget);
    if (typeof text !== 'string') return undefined;
    // More than for a search: each value in it is made.
    budget.spend(Math.ceil(text.length / 16));
    return readJson(text)?.value;
  },
  'JSON.stringify': ([value], { budget, json }) => {
    if (value === undefined) return undefined;
    const { text } = json.write(value);
    budget.make(text.length);
    return text;
  },
  'Array.isArray': ([value]) => value instanceof List,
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
  const calls = steps.map((step) => ({ name: step.name, call: buildFunction(step.function) }));
  return (record, context) => {
    let values = [record];
    for (const { name, call } of calls) {
      const next: Value[] = [];
      for (const value of values) {
        const result = call([value], context);
        if (name === 'filter') {
          if (result === true) next.push(value);
        } else if (name === 'flatMap' && result instanceof List) {
          addItems(next, result, context);
        } else {
          next.push(result);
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
    const budget = new Budget();
    const json = new JsonWriter(null, QUERY_OUTPUT_BYTES, budget);
    form.missing = cellOf(other.value, { ...form, isGuarded: false }, json, budget);
  }
  const end = LINE_ENDS[format];
  const head = `${excel ? '\ufeff' : ''}${headOf(form)}${end}`;
  return {
    columns,
    outputsOf: (record) =>
      runOn(record, run, other?.json ?? null, (output, json, budget, most) => {
        if (output === undefined && isOmitted) return null;
        const text = rowOf(output, form, json, budget, most);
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
  throw new QueryError(
    'The fields of these records are not known. Write a query that ends in {…} with fixed names.',
  );
}

/** The value that stands for one that is not there. */
function missingOf(text: string): { value: Value; json: string } {
  const read = readJson(text);
  if (!read) throw new Refusal('bad_request', 'The value must be JSON: text needs double quotes');
  const json = new JsonWriter(null, QUERY_OUTPUT_BYTES, new Budget()).write(read.value).text;
  return { value: read.value, json };
}

/** Writes an output. `null`: it is left out. `most`: the characters that are left. */
type Write = (output: Value, json: JsonWriter, budget: Budget, most: number) => Json | null;

function runOn(
  record: QueryRecord,
  run: (record: Value, context: Context) => Value[],
  missing: string | null,
  write: Write,
): Outcome {
  if (record.text.length > RECORD_BYTES) return 'failed';
  const bytes = utf8Length(record.text);
  if (bytes > RECORD_BYTES) return 'failed';
  const read = readJson(record.text);
  if (!read) return 'broken';
  const budget = new Budget();
  // No text that a query makes can be larger: it takes a step for each 32 bytes.
  const json = new JsonWriter(null, QUERY_STEPS * 32, budget);
  try {
    const outputs = run(read.value, { record, bytes: BigInt(bytes), names: [], budget, json });
    const writer = new JsonWriter(missing, QUERY_OUTPUT_BYTES, budget);
    const texts: string[] = [];
    let left = QUERY_OUTPUT_BYTES;
    for (const output of outputs) {
      const written = write(output, writer, budget, left);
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
