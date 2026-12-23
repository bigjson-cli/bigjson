// The Conditions language, part 2: syntax tree -> a fast test function.
// This is also the public entry point: tokenize, compile, complete.
import { deepEqual, FORMATS, isObject, typeName } from './formats.js';
import { DateLiteral, EACH, parse, parseIsoDate, QuerySyntaxError } from './query-parse.js';

export { tokenize, parsePath, formatPath } from './query-parse.js';
export { complete } from './query-complete.js';

/**
 * Compiles a filter.
 * @returns {{ ok: true, test: (value, meta) => boolean, textTerms: object[] }
 *          | { ok: false, error: { message, start, end } }}
 */
export function compile(text) {
  try {
    const textTerms = [];
    const tree = parse(text);
    const run = build(tree, textTerms);
    const runBroken = buildBroken(tree);
    return { ok: true, textTerms, test: (value, meta) => runSafely(meta.valid ? run : runBroken, value, meta) };
  } catch (error) {
    if (!(error instanceof QuerySyntaxError)) throw error;
    return { ok: false, error: { message: error.message, start: error.start, end: error.end } };
  }
}

/** Evaluation never throws: whatever cannot be evaluated is false. */
function runSafely(run, value, meta) {
  try {
    return truthy(run({ value, meta, nested: false }));
  } catch {
    return false;
  }
}

// ---------------------------------------------------------------- fan-out
// A path with [*] yields a Fan of values. A missing value is `undefined`.

class Fan {
  constructor(values) {
    this.values = values;
  }
}

const some = (value, test) => (value instanceof Fan ? value.values.some(test) : test(value));
const map = (value, change) => (value instanceof Fan ? new Fan(value.values.map(change)) : change(value));

function walk(value, steps, from) {
  for (let i = from; i < steps.length; i++) {
    const step = steps[i];
    if (typeof step === 'string') value = isObject(value) && Object.hasOwn(value, step) ? value[step] : undefined;
    else if (!Array.isArray(value)) return undefined;
    else if (step === EACH) return fan(value, steps, i + 1);
    else value = value.at(step);
    if (value === undefined) return undefined;
  }
  return value;
}

function fan(array, steps, from) {
  const values = [];
  for (const element of array) {
    const found = walk(element, steps, from);
    if (found instanceof Fan) values.push(...found.values);
    else values.push(found);
  }
  return new Fan(values);
}

// ------------------------------------------------------------------- tests

const isTrue = (value) => value !== undefined && value !== null && value !== false;
const truthy = (value) => some(value, isTrue);
const isPresent = (value) => value !== undefined;

function equals(a, b) {
  if (a === undefined || b === undefined) return false;
  if (a instanceof DateLiteral || b instanceof DateLiteral) return asTime(a) === asTime(b);
  return deepEqual(a, b);
}

function asTime(value) {
  if (value instanceof DateLiteral) return value.ms;
  return typeof value === 'string' ? parseIsoDate(value) : NaN;
}

/** Negative, zero, positive, or NaN when the two cannot be ordered. */
function order(a, b) {
  if (a instanceof DateLiteral || b instanceof DateLiteral) return asTime(a) - asTime(b);
  if (typeof a === 'number' && typeof b === 'number') return a - b;
  if (typeof a === 'string' && typeof b === 'string') return a < b ? -1 : Number(a > b);
  return NaN;
}

const COMPARE = {
  '==': equals,
  '!=': (a, b) => !equals(a, b),
  '>': (a, b) => order(a, b) > 0,
  '>=': (a, b) => order(a, b) >= 0,
  '<': (a, b) => order(a, b) < 0,
  '<=': (a, b) => order(a, b) <= 0,
};

const bothText = (test) => (a, b) => typeof a === 'string' && typeof b === 'string' && test(a, b);
const hasText = bothText((a, b) => a.includes(b));

const STRING = {
  contains: (a, b) => (Array.isArray(a) ? a.some((item) => equals(item, b)) : hasText(a, b)),
  icontains: bothText((a, b) => a.toLowerCase().includes(b.toLowerCase())),
  startswith: bothText((a, b) => a.startsWith(b)),
  endswith: bothText((a, b) => a.endsWith(b)),
  matches: (a, b) => typeof a === 'string' && b.test(a),
};

const JSON_KINDS = new Set(['string', 'number', 'boolean', 'null', 'array', 'object']);

function isKind(value, kind) {
  if (JSON_KINDS.has(kind)) return typeName(value) === kind;
  if (kind === 'integer') return Number.isInteger(value);
  if (kind === 'empty') return length(value) === 0;
  if (kind === 'unique') return Array.isArray(value) && value.every((a, i) => value.findIndex((b) => deepEqual(a, b)) === i);
  return typeof value === 'string' && FORMATS[kind](value);
}

function length(value) {
  if (typeof value === 'string') return [...value].length;
  if (Array.isArray(value)) return value.length;
  return isObject(value) ? Object.keys(value).length : undefined;
}

const elements = (value) => (value instanceof Fan ? value.values : Array.isArray(value) ? value : undefined);
const passes = (test, ctx) => (element) => truthy(test({ value: element, meta: ctx.meta, nested: true }));

const FUNCTION_IMPL = {
  exists: (path) => (ctx) => some(path(ctx), isPresent),
  missing: (path) => (ctx) => !some(path(ctx), isPresent),
  len: (value) => (ctx) => map(value(ctx), length),
  type: (value) => (ctx) => map(value(ctx), typeName),
  lower: (value) => (ctx) => map(value(ctx), (v) => (typeof v === 'string' ? v.toLowerCase() : undefined)),
  upper: (value) => (ctx) => map(value(ctx), (v) => (typeof v === 'string' ? v.toUpperCase() : undefined)),
  any: (array, test) => (ctx) => elements(array(ctx))?.some(passes(test, ctx)) ?? false,
  all: (array, test) => (ctx) => elements(array(ctx))?.every(passes(test, ctx)) ?? false,
  count: (array, test) => (ctx) => elements(array(ctx))?.filter(passes(test, ctx)).length,
};

/** What a bare "text" or /regex/ searches: the raw line, or the element inside any(). */
function searchable(ctx) {
  if (!ctx.nested) return ctx.meta.raw;
  return typeof ctx.value === 'string' ? ctx.value : JSON.stringify(ctx.value);
}

// ----------------------------------------------------------------- building

/** Node type -> (node, build child, text terms) -> (ctx) -> value. */
const BUILDERS = {
  or: (node, sub) => {
    const items = node.items.map(sub);
    return (ctx) => items.some((item) => truthy(item(ctx)));
  },
  and: (node, sub) => {
    const items = node.items.map(sub);
    return (ctx) => items.every((item) => truthy(item(ctx)));
  },
  not: (node, sub) => {
    const item = sub(node.item);
    return (ctx) => !truthy(item(ctx));
  },
  truthy: (node, sub) => {
    const item = sub(node.item);
    return (ctx) => truthy(item(ctx));
  },
  group: (node, sub) => sub(node.item),
  literal: (node) => () => node.value,
  regex: (node) => () => node.value,
  meta: (node) => (ctx) => ctx.meta[node.name],
  path: (node) => (ctx) => walk(ctx.value, node.steps, 0),
  call: (node, sub) => FUNCTION_IMPL[node.name](...node.args.map(sub)),
  compare: (node, sub) => pairTest(sub(node.left), sub(node.right), COMPARE[node.op]),
  in: (node, sub) => {
    const left = sub(node.left);
    const listed = (value) => node.list.some((item) => equals(value, item));
    return (ctx) => some(left(ctx), listed) !== node.negated;
  },
  is: (node, sub) => {
    const left = sub(node.left);
    return (ctx) => some(left(ctx), (value) => isKind(value, node.kind) !== node.negated);
  },
  string: (node, sub, terms) => {
    const { op, right } = node;
    if (op === 'matches') terms.push({ regex: right.value });
    else if (op.endsWith('contains') && typeof right.value === 'string') terms.push({ text: right.value, ignoreCase: op === 'icontains' });
    return pairTest(sub(node.left), sub(right), STRING[op]);
  },
  text: (node, sub, terms) => {
    if (node.regex) {
      terms.push({ regex: node.regex });
      return (ctx) => node.regex.test(searchable(ctx));
    }
    terms.push({ text: node.text, ignoreCase: false });
    return (ctx) => searchable(ctx).includes(node.text);
  },
};

function build(node, terms) {
  return BUILDERS[node.type](node, (child) => build(child, terms), terms);
}

// ------------------------------------------------------------- broken lines
// A broken line has no fields, so a test that reads one says nothing about it,
// not even "missing". Such a test is `null`, unknown, and stays so through
// "not"; only a filter that is true without it matches the line.

const readsField = (node) => node.type === 'path'
  || [node.item, node.left, node.right, ...(node.items ?? []), ...(node.args ?? [])].some((child) => child && readsField(child));

/** The same tree as a test for broken lines: (ctx) -> true, false or null. */
function buildBroken(node) {
  if (node.type === 'group') return buildBroken(node.item);
  if (node.type === 'not') {
    const item = buildBroken(node.item);
    return (ctx) => {
      const result = item(ctx);
      return result === null ? null : !result;
    };
  }
  if (node.type === 'and' || node.type === 'or') {
    const items = node.items.map(buildBroken);
    const decisive = node.type === 'or'; // one true settles "or", one false settles "and"
    return (ctx) => {
      const results = items.map((item) => item(ctx));
      if (results.includes(decisive)) return decisive;
      return results.includes(null) ? null : !decisive;
    };
  }
  if (readsField(node)) return () => null;
  const run = build(node, []);
  return (ctx) => truthy(run(ctx));
}

/** Tests every pair when either side fans out; one passing pair is enough. */
function pairTest(left, right, test) {
  return (ctx) => {
    const b = right(ctx);
    return some(left(ctx), (l) => some(b, (r) => test(l, r)));
  };
}
