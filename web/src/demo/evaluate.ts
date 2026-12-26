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

/** Throws a `QueryError` when the text is no condition. */
export function compile(text: string): Condition {
  const tree = parse(text);
  const highlights: Highlight[] = [];
  const run = build(tree, highlights);
  const unread = {
    broken: buildUnread(tree, (node) => node.type === 'path'),
    large: buildUnread(tree, isUnknownOfLarge),
  };
  return {
    highlights,
    test: (record) => {
      const context = { record, value: record.value, isItem: false };
      return record.state === 'valid' ? isTrueSafely(run, context) : unread[record.state](context);
    },
  };
}

interface Context {
  record: Tested;
  /** The value of the record, or the item inside `any`, `all` and `count`. */
  value: unknown;
  isItem: boolean;
}
type Run = (context: Context) => unknown;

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

const some = (value: unknown, test: (one: unknown) => boolean): boolean =>
  value instanceof Fan ? value.values.some(test) : test(value);
const map = (value: unknown, change: (one: unknown) => unknown): unknown =>
  value instanceof Fan ? new Fan(value.values.map(change)) : change(value);

const isPresent = (value: unknown) => value !== undefined;
const isTruthy = (value: unknown) => some(value, (one) => one !== undefined && one !== null && one !== false);

type Members = Record<string, unknown>;
const isObject = (value: unknown): value is Members =>
  value !== null && typeof value === 'object' && !Array.isArray(value);

function walk(start: unknown, steps: readonly Step[]): unknown {
  let value = start;
  for (const [i, step] of steps.entries()) {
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
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const names = Object.keys(a);
  return (
    names.length === Object.keys(b).length &&
    names.every((name) => Object.hasOwn(b, name) && isDeepEqual((a as Members)[name], (b as Members)[name]))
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
  if (typeof a === 'string' && typeof b === 'string') return a < b ? -1 : Number(a > b);
  return Number.NaN;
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
  return Array.isArray(value) ? 'array' : typeof value;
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

const itemsOf = (value: unknown): unknown[] | undefined =>
  value instanceof Fan ? value.values : Array.isArray(value) ? value : undefined;
const passes =
  (test: Run, { record }: Context) =>
  (item: unknown) =>
    isTruthy(test({ record, value: item, isItem: true }));
const changeText = (change: (text: string) => string) => (value: unknown) =>
  typeof value === 'string' ? change(value) : undefined;

const FUNCTIONS: Record<FunctionName, (value: Run, test: Run) => Run> = {
  exists: (path) => (context) => some(path(context), isPresent),
  missing: (path) => (context) => !some(path(context), isPresent),
  len: (value) => (context) => map(value(context), lengthOf),
  type: (value) => (context) => map(value(context), typeName),
  lower: (value) => (context) =>
    map(
      value(context),
      changeText((text) => text.toLowerCase()),
    ),
  upper: (value) => (context) =>
    map(
      value(context),
      changeText((text) => text.toUpperCase()),
    ),
  any: (items, test) => (context) => itemsOf(items(context))?.some(passes(test, context)) ?? false,
  all: (items, test) => (context) => itemsOf(items(context))?.every(passes(test, context)) ?? false,
  count: (items, test) => (context) => itemsOf(items(context))?.filter(passes(test, context)).length,
};

const META: Record<MetaName, (record: Tested) => unknown> = {
  line: ({ line }) => line,
  bytes: ({ bytes }) => bytes,
  valid: ({ state }) => state === 'valid',
  raw: ({ raw }) => raw,
  key: ({ key }) => key,
};

/** The text in which a text or a pattern alone is looked for. */
function searched({ record, value, isItem }: Context): string {
  if (!isItem) return record.raw;
  return typeof value === 'string' ? value : JSON.stringify(value);
}

/** One pair that passes is enough, when a side is a fan. */
const pairs =
  (left: Run, right: Run, test: Pair): Run =>
  (context) => {
    const b = right(context);
    return some(left(context), (one) => some(b, (other) => test(one, other)));
  };

function build(node: Node, marks: Highlight[]): Run {
  const inside = (child: Node) => build(child, marks);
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
      return ({ record }) => META[node.name](record);
    case 'path':
      return ({ value }) => walk(value, node.steps);
    case 'call': {
      const [first, second] = node.args.map(inside);
      return FUNCTIONS[node.name](first as Run, second as Run);
    }
    case 'compare':
      return pairs(inside(node.left), inside(node.right), COMPARE[node.op]);
    case 'in': {
      const left = inside(node.left);
      const isListed = (value: unknown) => node.list.some((item) => isEqual(value, item));
      return (context) => some(left(context), isListed) !== node.isNegated;
    }
    case 'is': {
      const left = inside(node.left);
      return (context) => some(left(context), (value) => isKind(value, node.kind) !== node.isNegated);
    }
    case 'text': {
      const { op, right } = node;
      const left = inside(node.left);
      if (right.type === 'regex') markPattern(right.pattern);
      else if (op.endsWith('contains') && right.type === 'literal' && typeof right.value === 'string') {
        marks.push({ kind: 'text', text: right.value, ignoreCase: op === 'icontains' });
      }
      return pairs(left, inside(right), TEXT[op]);
    }
    case 'search': {
      const wanted = node.for;
      if (typeof wanted !== 'string') {
        const pattern = markPattern(wanted);
        return (context) => pattern.test(searched(context));
      }
      marks.push({ kind: 'text', text: wanted, ignoreCase: false });
      return (context) => searched(context).includes(wanted);
    }
  }
}

// ------------------------------------------------- records that are not read
// A broken record has no fields, so a test that reads one says nothing about it,
// not even `missing`. It is `null`, and stays so through `not`.

/** A record that is too large has only its place, its size and its name. */
const isUnknownOfLarge = (node: Node) =>
  node.type === 'path' ||
  node.type === 'search' ||
  (node.type === 'meta' && (node.name === 'raw' || node.name === 'valid'));

function childrenOf(node: Node): Node[] {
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
