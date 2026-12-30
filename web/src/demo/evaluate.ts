// The conditions of the demo server, part 2: tree -> a test of one record. A port
// of `query.js` and `formats.js` of the approved preview.
import type { Highlight } from '../protocol/index.ts';
import {
  type CompareOp,
  EACH,
  type FunctionName,
  type MetaName,
  Moment,
  momentOf,
  type Node,
  type Pattern,
  parse,
  type Reading,
  type Sign,
  type Step,
  type TextOp,
} from './query.ts';

/** What a condition looks at. */
export interface Tested {
  /** `large`: the record is not read, so only `line`, `bytes` and `key` are known. */
  state: 'valid' | 'broken' | 'large';
  /** Only of a `valid` record. */
  value?: unknown;
  /** Counted from 1. A record that is not in the file has none. */
  line: number | undefined;
  bytes: number;
  raw: string;
  /** The name of a member. */
  key?: string | undefined;
}

export interface Condition {
  /** `null`: it cannot be said, because the record is broken or too large. */
  test(record: Tested): boolean | null;
  /** The texts to mark, in the order of the condition. */
  readonly highlights: Highlight[];
}

/** Where a caller counts the work of a condition, as `Budget` of the query language does. */
export interface Spend {
  spend(steps: number): void;
  /** For a text or JSON that is read through. */
  read(bytes: number): void;
  /** For a text that is made. */
  make(bytes: number): void;
}

const FREE: Spend = { spend: () => {}, read: () => {}, make: () => {} };

/** Throws a `QueryError` when the text is no condition. */
export function compile(text: string): Condition {
  const tree = parse(text);
  const highlights: Highlight[] = [];
  const run = build(tree, highlights);
  const isOrdered = has(tree, needsOrder);
  const unread = {
    broken: buildUnread(tree, isPathOfRecord),
    large: buildUnread(tree, isUnknownOfLarge),
  };
  return {
    highlights,
    test: (record) => {
      const context = { record, value: record.value, isItem: false, budget: FREE };
      if (record.state !== 'valid') return unread[record.state](context);
      if (isOrdered) noteOrder(record.value, record.raw);
      return isTrueSafely(run, context);
    },
  };
}

/**
 * The JSON of a value that several looks share. It is parsed, and counted, once: again only
 * when a later condition needs the order of names.
 */
export class Kept {
  readonly json: string;
  #parsed: { value: unknown } | undefined;
  #isOrdered = false;

  constructor(json: string) {
    this.json = json;
  }

  read(isOrdered: boolean, budget: Spend): unknown {
    if (!this.#parsed) {
      budget.read(this.json.length);
      this.#parsed = { value: parseValue(this.json, isOrdered) };
      this.#isOrdered = isOrdered;
    } else if (isOrdered && !this.#isOrdered) {
      budget.read(this.json.length);
      noteOrder(this.#parsed.value, this.json);
      this.#isOrdered = true;
    }
    return this.#parsed.value;
  }
}

/** What a condition in a query looks at. */
export interface Look {
  /** The value, as JSON. `undefined`: it is not there. */
  value: string | Kept | undefined;
  /** Whether a text alone looks at this text, or searches the value as an item of `any`. */
  search: 'record' | 'item';
  /** The record of the file. It is a valid one. `value`: its JSON, so that it is parsed once. */
  record: Pick<Tested, 'line' | 'bytes' | 'raw' | 'key'> & { value?: Kept };
  /** In a method: the position in the list. */
  index?: number;
  /** The JSON of the value of a name. `undefined`: it is not there. */
  name?: (name: string) => string | Kept | undefined;
  budget?: Spend;
}

/**
 * The test of a condition that `readCondition` has read. A limit of the budget is thrown, and
 * so is a `RangeError` for a value that is too deep for the browser: the record then counts
 * as failed, and is not left out without a word.
 */
export function testOf({ tree }: Reading): (look: Look) => boolean {
  const run = build(tree, []);
  const isOrdered = has(tree, needsOrder);
  return (look) => {
    const { budget = FREE } = look;
    const read = (json: string | Kept | undefined): unknown =>
      json === undefined
        ? undefined
        : (typeof json === 'string' ? new Kept(json) : json).read(isOrdered, budget);
    const names = new Map<string, unknown>();
    let whole: { value: unknown } | undefined;
    const record: Tested = {
      ...look.record,
      state: 'valid',
      get value() {
        whole ??= { value: read(look.record.value ?? look.record.raw) };
        return whole.value;
      },
    };
    const value = read(look.value);
    const context: Context = {
      record,
      value,
      isItem: look.search === 'item',
      index: look.index,
      names: (name) => {
        if (!names.has(name)) names.set(name, read(look.name?.(name)));
        return names.get(name);
      },
      budget,
    };
    return isTruthy(run(context));
  };
}

interface Context {
  record: Tested;
  /** The value of the record, or the item inside `any`, `all`, `count` and `sum`. */
  value: unknown;
  isItem: boolean;
  /** `$index` and `$name`. */
  index?: number | undefined;
  name?: string | undefined;
  /** The values of the names of the query around it. */
  names?: (name: string) => unknown;
  budget: Spend;
}
type Run = (context: Context) => unknown;

// ------------------------------------------------------- the order of names
// `JSON.parse` puts the names that look like positions first. `$index` over an object,
// and the sum over one, need the order of the text.

const nameOrder = new WeakMap<object, string[]>();
const keysOf = (value: object): string[] => nameOrder.get(value) ?? Object.keys(value);

const needsOrder = (node: Node) =>
  (node.type === 'meta' && node.name === 'index') || (node.type === 'call' && node.name === 'sum');

/** A name that could be moved: digits alone, also written with escapes. */
const MOVABLE = /"(?:0|[1-9]\d*)"\s*:|\\u003\d/;
// A text is matched in runs: one choice for each character would pile up on a long one.
const PIECE = /"[^"\\]*(?:\\.[^"\\]*)*"|[{}[\],]|[^\s{}[\]:,"]+/g;

/** Notes the order of the names of each object of `value`, which `text` is the JSON of. */
function noteOrder(value: unknown, text: string): void {
  if (!MOVABLE.test(text)) return;
  interface Open {
    value: unknown;
    /** Of an object. */
    names?: Set<string>;
    /** The place of the next item, of a list. */
    at: number;
    name?: string | undefined;
  }
  const open: Open[] = [];
  const below = (): unknown => {
    const top = open.at(-1);
    if (!top) return value;
    const key = top.names ? (top.name as string) : top.at;
    return (top.value as Record<string | number, unknown> | undefined)?.[key];
  };
  for (const [piece] of text.matchAll(PIECE)) {
    const top = open.at(-1);
    if (piece === '{' || piece === '[') {
      open.push({ value: below(), at: 0, ...(piece === '{' && { names: new Set<string>() }) });
    } else if (piece === '}' || piece === ']') {
      const done = open.pop();
      if (done?.names && done.value && typeof done.value === 'object')
        nameOrder.set(done.value, [...done.names]);
    } else if (piece === ',') {
      if (top) {
        top.at += 1;
        top.name = undefined;
      }
    } else if (top?.names && top.name === undefined) {
      top.name = JSON.parse(piece) as string;
      top.names.add(top.name);
    }
  }
}

function parseValue(json: string, isOrdered: boolean): unknown {
  const value = JSON.parse(json) as unknown;
  if (isOrdered) noteOrder(value, json);
  return value;
}

/** What cannot be worked out is false. */
function isTrueSafely(run: Run, context: Context): boolean {
  try {
    return isTruthy(run(context));
  } catch {
    return false;
  }
}

// ------------------------------------------------------------------- values
// A path with `[*]` gives a `Fan`: one value for each item. A missing value is
// `undefined`.

class Fan {
  readonly values: unknown[];
  constructor(values: unknown[]) {
    this.values = values;
  }
}

/** The result of a calculation without a result. Every test on it is false. */
// not a text: the name of a symbol, for a debugger
const NO_NUMBER = Symbol('no number');

const some = (value: unknown, test: (one: unknown) => boolean): boolean =>
  value instanceof Fan ? value.values.some(test) : test(value);
const map = (value: unknown, change: (one: unknown) => unknown): unknown =>
  value instanceof Fan ? new Fan(value.values.map(change)) : change(value);

const isPresent = (value: unknown) => value !== undefined;
const isTruthy = (value: unknown) =>
  some(value, (one) => one !== undefined && one !== null && one !== false && one !== NO_NUMBER);
/** A function: "no number" goes through it. */
const through = (value: unknown, change: (one: unknown) => unknown): unknown =>
  map(value, (one) => (one === NO_NUMBER ? one : change(one)));

type Members = Record<string, unknown>;
/** Of the record: a date and a pattern of the filter are none. */
const isObject = (value: unknown): value is Members =>
  value !== null &&
  typeof value === 'object' &&
  !Array.isArray(value) &&
  !(value instanceof Moment || value instanceof RegExp);

function walk(start: unknown, steps: readonly Step[]): unknown {
  let value = start;
  for (const [i, step] of steps.entries()) {
    if (value === NO_NUMBER) return value;
    if (typeof step === 'string') {
      value = isObject(value) && Object.hasOwn(value, step) ? value[step] : undefined;
    } else if (!Array.isArray(value)) {
      return undefined;
    } else if (step === EACH) {
      const rest = steps.slice(i + 1);
      const found = value.map((item: unknown) => walk(item, rest));
      return new Fan(found.flatMap((one) => (one instanceof Fan ? one.values : [one])));
    } else {
      value = value.at(step);
    }
    if (value === undefined) return undefined;
  }
  return value;
}

function isEqual(a: unknown, b: unknown): boolean {
  if (a === undefined || b === undefined) return false;
  if (a instanceof Moment || b instanceof Moment) return msOf(a) === msOf(b);
  return isDeepEqual(a, b);
}

function isDeepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (![a, b].every((one) => Array.isArray(one) || isObject(one))) return false;
  const names = Object.keys(a as Members);
  return (
    names.length === Object.keys(b as Members).length &&
    names.every(
      (name) => Object.hasOwn(b as Members, name) && isDeepEqual((a as Members)[name], (b as Members)[name]),
    )
  );
}

function msOf(value: unknown): number {
  if (value instanceof Moment) return value.ms;
  return typeof value === 'string' ? momentOf(value) : Number.NaN;
}

/** Below, at or above zero; `NaN` when the two have no order. */
function order(a: unknown, b: unknown): number {
  if (a instanceof Moment || b instanceof Moment) return msOf(a) - msOf(b);
  if (typeof a === 'number' && typeof b === 'number') return a === b ? 0 : a - b;
  if (typeof a === 'string' && typeof b === 'string') return orderOfTexts(a, b);
  return Number.NaN;
}

/** By code points, and not by the units of UTF-16. */
function orderOfTexts(a: string, b: string): number {
  let at = 0;
  while (at < a.length && a[at] === b[at]) at += 1;
  if (at >= a.length || at >= b.length) return a.length - b.length;
  // A surrogate stands for a code point behind all units that stand for themselves.
  const rank = (unit: number) => (unit < 0xd800 ? unit : unit < 0xe000 ? unit + 0x2000 : unit - 0x800);
  return rank(a.charCodeAt(at)) - rank(b.charCodeAt(at));
}

type Pair = (a: unknown, b: unknown) => boolean;

const COMPARE: Record<CompareOp, Pair> = {
  '==': isEqual,
  '!=': (a, b) => !isEqual(a, b),
  '>': (a, b) => order(a, b) > 0,
  '>=': (a, b) => order(a, b) >= 0,
  '<': (a, b) => order(a, b) < 0,
  '<=': (a, b) => order(a, b) <= 0,
};

const ofTexts =
  (test: (a: string, b: string) => boolean): Pair =>
  (a, b) =>
    typeof a === 'string' && typeof b === 'string' && test(a, b);
const hasText = ofTexts((a, b) => a.includes(b));

const TEXT: Record<TextOp, Pair> = {
  contains: (a, b) => (Array.isArray(a) ? a.some((item) => isEqual(item, b)) : hasText(a, b)),
  icontains: ofTexts((a, b) => a.toLowerCase().includes(b.toLowerCase())),
  startswith: ofTexts((a, b) => a.startsWith(b)),
  endswith: ofTexts((a, b) => a.endsWith(b)),
  matches: (a, b) => typeof a === 'string' && b instanceof RegExp && b.test(a),
};

// -------------------------------------------------------------------- kinds

const JSON_KINDS = new Set(['string', 'number', 'boolean', 'null', 'array', 'object']);

const isJson = (text: string): boolean => {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
};
const fits = (pattern: RegExp) => (text: string) => pattern.test(text);

/**
 * A scheme, `://`, a host that does not begin with `/`, `?` or `#`, and no white space. No
 * pattern: one that lets the host and the rest be any part of the same letters takes, on a text
 * that does not fit, the square of its length. `looked` is called for each character that is
 * looked at, so a test can count the work.
 */
export function isUrl(text: string, looked: () => void = () => {}): boolean {
  const see = (at: number): string => {
    looked();
    return text[at] ?? '';
  };
  if (!/[a-z]/i.test(see(0))) return false;
  let at = 1;
  let char = see(at);
  while (/[a-z0-9+.-]/i.test(char)) char = see(++at);
  if (char !== ':' || see(at + 1) !== '/' || see(at + 2) !== '/') return false;
  at += 3;
  if (!/[^\s/?#]/.test(see(at))) return false;
  while (++at < text.length) if (/\s/.test(see(at))) return false;
  return true;
}

/** The formats after `is`, and those that a profile looks for. */
export const FORMATS: Record<string, (text: string) => boolean> = {
  email: fits(
    /^[^\s@"(),:;<>[\]\\]+@[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)+$/,
  ),
  uuid: fits(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i),
  'date-time': fits(
    /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])[Tt]([01]\d|2[0-3]):[0-5]\d:([0-5]\d|60)(\.\d+)?([Zz]|[+-]\d{2}:\d{2})$/,
  ),
  date: fits(/^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/),
  ipv4: fits(/^(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)(?:\.(?!$)|$)){4}$/),
  url: (text) => isUrl(text),
  int: fits(/^[+-]?\d+$/),
  numeric: fits(/^[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/),
  json: isJson,
};

function typeName(value: unknown): string {
  if (value === undefined) return 'missing';
  if (value === null) return 'null';
  if (Array.isArray(value)) return 'array';
  // What is no value of the record has no type.
  return typeof value === 'object' && !isObject(value) ? 'missing' : typeof value;
}

function lengthOf(value: unknown): number | undefined {
  if (typeof value === 'string') return [...value].length;
  if (Array.isArray(value)) return value.length;
  return isObject(value) ? Object.keys(value).length : undefined;
}

function isKind(value: unknown, kind: string): boolean {
  if (JSON_KINDS.has(kind)) return typeName(value) === kind;
  if (kind === 'integer') return Number.isInteger(value);
  if (kind === 'empty') return lengthOf(value) === 0;
  if (kind === 'unique') {
    return (
      Array.isArray(value) &&
      value.every((item, at) => value.findIndex((other) => isDeepEqual(item, other)) === at)
    );
  }
  return typeof value === 'string' && FORMATS[kind]?.(value) === true;
}

// ----------------------------------------------------------------- building

/** A value of a list, or of a member of an object with its name. */
interface Item {
  value: unknown;
  name?: string;
}

/** What `any`, `all`, `count` and `sum` go over. `undefined`: neither a list nor an object. */
function itemsOf(value: unknown): Item[] | undefined {
  if (value instanceof Fan) return value.values.map((one) => ({ value: one }));
  if (Array.isArray(value)) return value.map((one: unknown) => ({ value: one }));
  // A date and a pattern are no objects of the record.
  if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype) return undefined;
  return keysOf(value).map((name) => ({ value: value[name], name }));
}

const inItem = (context: Context, { value, name }: Item, index: number): Context => ({
  ...context,
  value,
  index,
  name,
  isItem: true,
});

/** `any`, `all` and `count`. `otherwise`: what a value that has no items gives. */
const overItems =
  (
    array: Run,
    test: Run,
    otherwise: boolean | undefined,
    join: (items: Item[], passes: (item: Item, at: number) => boolean) => unknown,
  ): Run =>
  (context) => {
    const value = array(context);
    if (value === NO_NUMBER) return value;
    const items = itemsOf(value);
    if (!items) return otherwise;
    return join(items, (item, at) => {
      context.budget.spend(1);
      return isTruthy(test(inItem(context, item, at)));
    });
  };

const asNumber = (value: unknown): number | undefined => (typeof value === 'number' ? value : undefined);
const finite = (value: number): unknown => (Number.isFinite(value) ? value : NO_NUMBER);

const SIGNS: Record<Sign, (a: number, b: number) => number> = {
  '+': (a, b) => a + b,
  '-': (a, b) => a - b,
  '*': (a, b) => a * b,
  '/': (a, b) => a / b,
  '%': (a, b) => a % b,
};

/** Of two single values. A division by zero is infinite or no number here, so "no number". */
function calculated(sign: Sign, a: unknown, b: unknown): unknown {
  const [x, y] = [asNumber(a), asNumber(b)];
  return x === undefined || y === undefined ? NO_NUMBER : finite(SIGNS[sign](x, y));
}

/** With a fan on both sides every pair. */
function combine(sign: Sign, a: unknown, b: unknown, budget: Spend): unknown {
  const each = (side: unknown) => (side instanceof Fan ? side.values : [side]);
  if (!(a instanceof Fan) && !(b instanceof Fan)) return calculated(sign, a, b);
  budget.spend(each(a).length * each(b).length);
  return new Fan(each(a).flatMap((one) => each(b).map((other) => calculated(sign, one, other))));
}

const sum =
  (array: Run, value: Run): Run =>
  (context) => {
    const found = array(context);
    if (found === NO_NUMBER) return found;
    const items = itemsOf(found);
    if (!items) return undefined;
    let total: unknown = 0;
    for (const [at, item] of items.entries()) {
      context.budget.spend(1);
      const added = value(inItem(context, item, at));
      for (const one of added instanceof Fan ? added.values : [added]) total = calculated('+', total, one);
      if (total === NO_NUMBER) break;
    }
    return total;
  };

/** As `Number` of a query. */
function toNumber(value: unknown, budget: Spend): unknown {
  if (typeof value === 'number') return value;
  if (typeof value === 'boolean') return Number(value);
  if (typeof value !== 'string') return undefined;
  budget.read(value.length);
  const text = value.trim();
  const number = FORMATS.numeric?.(text) ? Number(text) : Number.NaN;
  return Number.isFinite(number) ? number : undefined;
}

/** As `String` of a query. */
function toText(value: unknown, budget: Spend): unknown {
  if (typeof value === 'string') return value;
  if (value === undefined || value instanceof Moment || value instanceof RegExp) return undefined;
  // One that is too large for a double, such as `1e400`, is missing, as in the program.
  if (typeof value === 'number' && !Number.isFinite(value)) return undefined;
  const text = typeof value === 'number' ? String(value) : JSON.stringify(value);
  budget.make(text.length);
  return text;
}

function parsedJson(value: unknown, budget: Spend): unknown {
  if (typeof value !== 'string') return undefined;
  budget.read(value.length);
  try {
    // Whoever uses it may count positions, so the order of its names is noted.
    return parseValue(value, true);
  } catch {
    return undefined;
  }
}

const changeText =
  (change: (text: string) => string) =>
  (value: unknown, budget: Spend): unknown => {
    if (typeof value !== 'string') return undefined;
    budget.read(value.length);
    budget.make(value.length);
    return change(value);
  };

const each =
  (value: Run, change: (one: unknown, budget: Spend) => unknown): Run =>
  (context) =>
    through(value(context), (one) => change(one, context.budget));

type Argument = (value: Run, second: Run) => Run;

const FUNCTIONS: Record<Exclude<FunctionName, 'json'>, Argument> = {
  exists: (path) => (context) => some(path(context), isPresent),
  missing: (path) => (context) => !some(path(context), isPresent),
  len: (value) => each(value, lengthOf),
  type: (value) => each(value, typeName),
  lower: (value) =>
    each(
      value,
      changeText((text) => text.toLowerCase()),
    ),
  upper: (value) =>
    each(
      value,
      changeText((text) => text.toUpperCase()),
    ),
  number: (value) => each(value, toNumber),
  text: (value) => each(value, toText),
  any: (array, test) => overItems(array, test, false, (items, passes) => items.some(passes)),
  all: (array, test) => overItems(array, test, false, (items, passes) => items.every(passes)),
  count: (array, test) => overItems(array, test, undefined, (items, passes) => items.filter(passes).length),
  sum,
};

const META: Record<MetaName, (context: Context) => unknown> = {
  line: ({ record }) => record.line,
  bytes: ({ record }) => record.bytes,
  valid: ({ record }) => record.state === 'valid',
  raw: ({ record }) => record.raw,
  key: ({ record }) => record.key,
  index: ({ index }) => index,
  name: ({ name }) => name,
};

/** The text in which a text or a pattern alone is looked for. `undefined`: the item is missing. */
function searched({ record, value, isItem, budget }: Context): string | undefined {
  const text = !isItem ? record.raw : typeof value === 'string' ? value : JSON.stringify(value);
  budget.read(text?.length ?? 0);
  return text;
}

/** One pair that passes is enough, when a side is a fan. A test on "no number" is false. */
const pairs =
  (left: Run, right: Run, test: Pair): Run =>
  (context) => {
    const b = right(context);
    return some(left(context), (one) => {
      if (typeof one === 'string') context.budget.read(one.length);
      return some(b, (other) => one !== NO_NUMBER && other !== NO_NUMBER && test(one, other));
    });
  };

/**
 * What an operand is, where a value is expected: parentheses keep the value of one operand
 * without a test.
 */
function operandOf(node: Node): Node {
  let found = node;
  while (found.type === 'group') {
    const { item } = found;
    if (item.type === 'truthy') found = item.item;
    else if (item.type === 'search') {
      found =
        typeof item.for === 'string'
          ? { type: 'literal', value: item.for }
          : { type: 'regex', pattern: item.for };
    } else found = item;
  }
  return found;
}

function build(node: Node, marks: Highlight[]): Run {
  const run = buildNode(node, marks);
  return (context) => {
    context.budget.spend(1);
    return run(context);
  };
}

function buildNode(node: Node, marks: Highlight[]): Run {
  const inside = (child: Node) => build(child, marks);
  const operand = (child: Node) => build(operandOf(child), marks);
  const markPattern = ({ typed, test }: Pattern) => {
    marks.push(typed);
    return test;
  };
  switch (node.type) {
    case 'or': {
      const items = node.items.map(inside);
      return (context) => items.some((item) => isTruthy(item(context)));
    }
    case 'and': {
      const items = node.items.map(inside);
      return (context) => items.every((item) => isTruthy(item(context)));
    }
    case 'not': {
      const item = inside(node.item);
      return (context) => !isTruthy(item(context));
    }
    case 'truthy': {
      const item = inside(node.item);
      return (context) => isTruthy(item(context));
    }
    case 'group':
      return inside(node.item);
    case 'literal':
      return () => node.value;
    case 'regex':
      return () => node.pattern.test;
    case 'meta':
      return META[node.name];
    case 'path': {
      const { base, steps } = node;
      const start: Run =
        base === undefined
          ? ({ value }) => value
          : base === 'record'
            ? ({ record }) => record.value
            : 'name' in base
              ? ({ names }) => names?.(base.name)
              : inside(base.json);
      if (typeof base !== 'object' || !('json' in base)) return (context) => walk(start(context), steps);
      return (context) => {
        const value = start(context);
        if (!(value instanceof Fan)) return walk(value, steps);
        const found = value.values.map((one) => walk(one, steps));
        return new Fan(found.flatMap((one) => (one instanceof Fan ? one.values : [one])));
      };
    }
    case 'call': {
      if (node.name === 'json') return each(operand(node.args[0] as Node), parsedJson);
      // The first argument of these is a value; the second of `any`, `all` and `count` is a test.
      const isTest = (at: number) => at === 1 && ['any', 'all', 'count'].includes(node.name);
      const [first, second] = node.args.map((arg, at) => (isTest(at) ? inside(arg) : operand(arg)));
      return FUNCTIONS[node.name](first as Run, second as Run);
    }
    case 'calculate': {
      const first = operand(node.first);
      const others = node.others.map(({ sign, item }) => ({ sign, item: operand(item) }));
      return (context) => {
        // Also one alone is a calculation: a text is "no number".
        let total = map(first(context), (one) => asNumber(one) ?? NO_NUMBER);
        for (const { sign, item } of others) total = combine(sign, total, item(context), context.budget);
        return total;
      };
    }
    case 'negate': {
      // A sign before a number is a part of it, also of one that is too large.
      if (node.item.type === 'literal' && typeof node.item.value === 'number') {
        const written = -node.item.value;
        return () => written;
      }
      const item = operand(node.item);
      return (context) => map(item(context), (one) => (typeof one === 'number' ? finite(-one) : NO_NUMBER));
    }
    case 'compare':
      return pairs(operand(node.left), operand(node.right), COMPARE[node.op]);
    case 'in': {
      const left = operand(node.left);
      const isListed = (value: unknown) => node.list.some((item) => isEqual(value, item));
      return (context) => {
        const value = left(context);
        return node.isNegated
          ? !some(value, (one) => one === NO_NUMBER || isListed(one))
          : some(value, isListed);
      };
    }
    case 'is': {
      const left = operand(node.left);
      return (context) =>
        some(left(context), (value) => value !== NO_NUMBER && isKind(value, node.kind) !== node.isNegated);
    }
    case 'text': {
      const { op } = node;
      const right = operandOf(node.right);
      const left = operand(node.left);
      if (node.right.type === 'regex') markPattern(node.right.pattern);
      else if (op.endsWith('contains') && right.type === 'literal' && typeof right.value === 'string') {
        marks.push({ kind: 'text', text: right.value, ignoreCase: op === 'icontains' });
      }
      return pairs(left, inside(right), TEXT[op]);
    }
    case 'search': {
      const wanted = node.for;
      if (typeof wanted !== 'string') {
        const pattern = markPattern(wanted);
        return (context) => {
          const text = searched(context);
          return text !== undefined && pattern.test(text);
        };
      }
      marks.push({ kind: 'text', text: wanted, ignoreCase: false });
      return (context) => searched(context)?.includes(wanted) ?? false;
    }
  }
}

// ------------------------------------------------- records that are not read
// A broken record has no fields, so a test that reads one says nothing about it,
// not even `missing`. It is `null`, and stays so through `not`.

/** The steps behind `json(…)` read nothing of the record: what stands in its argument does. */
const isPathOfRecord = (node: Node) =>
  node.type === 'path' && !(typeof node.base === 'object' && 'json' in node.base);

/** A record that is too large has only its place, its size and its name. */
const isUnknownOfLarge = (node: Node) =>
  isPathOfRecord(node) ||
  node.type === 'search' ||
  (node.type === 'meta' && (node.name === 'raw' || node.name === 'valid'));

function childrenOf(node: Node): Node[] {
  if (node.type === 'calculate') return [node.first, ...node.others.map(({ item }) => item)];
  if (node.type === 'path')
    return typeof node.base === 'object' && 'json' in node.base ? [node.base.json] : [];
  if ('items' in node) return node.items;
  if ('item' in node) return [node.item];
  if ('args' in node) return node.args;
  if (!('left' in node)) return [];
  return 'right' in node ? [node.left, node.right] : [node.left];
}

const has = (node: Node, isUnknown: (node: Node) => boolean): boolean =>
  isUnknown(node) || childrenOf(node).some((child) => has(child, isUnknown));

function buildUnread(node: Node, isUnknown: (node: Node) => boolean): (context: Context) => boolean | null {
  const inside = (child: Node) => buildUnread(child, isUnknown);
  if (node.type === 'group') return inside(node.item);
  if (node.type === 'not') {
    const item = inside(node.item);
    return (context) => {
      const result = item(context);
      return result === null ? null : !result;
    };
  }
  if (node.type === 'and' || node.type === 'or') {
    const items = node.items.map(inside);
    const decides = node.type === 'or'; // one true settles `or`, one false settles `and`
    return (context) => {
      const results = items.map((item) => item(context));
      if (results.includes(decides)) return decides;
      return results.includes(null) ? null : !decides;
    };
  }
  if (has(node, isUnknown)) return () => null;
  const run = build(node, []);
  return (context) => isTrueSafely(run, context);
}
