// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the texts are queries
// Makes the generated outputs (Queries reference, "The cases"): queries that use only what the
// language and JavaScript have in common, and what a JavaScript engine makes of them.
//
// To write the file anew, in `web/`: node test/queries/generate.ts
// This needs Node 22.18 or 23.6, or a later one: they run TypeScript without a flag. An older one
// needs `--experimental-strip-types`. The tests need no such Node.
//
// A condition is nothing that Node knows. So each is made as a tree and written twice, once for the
// language and once for Node (`conditions.ts`), and a query has two texts.
//
// Three parts: the records, a check that says where a query leaves the common ground, and the
// queries. The check reads the text for Node. It reads each query and works it out on each record as JavaScript does, but
// refuses whatever the language does otherwise. The types that the random queries are made with
// cannot tell everything: a sum can be too large, a list empty, a divisor zero.
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { parseAst } from 'vite';
import {
  type Asked,
  Asker,
  CONDITION_PARTS,
  conditionOf,
  functionOf,
  JS_START,
  type Operand,
  type Test,
} from './conditions.ts';
import { factsOf, runInEngine, runWithConditions } from './engine.ts';
import { type Facts, helpers, type Step } from './helpers.ts';

/** A query, and the text that Node runs for it. They differ when it has conditions. */
export interface BothTexts {
  query: string;
  js: string;
}

export interface GeneratedCase extends BothTexts {
  expect: string;
}

/** The seed of the file. */
export const SEED = 20_261_225;

/** Where the file lies. */
export const GENERATED = fileURLToPath(
  new URL('../../../crates/bigjson-core/tests/queries/generated.json', import.meta.url),
);

/** The text of the file. */
export function fileOf(records: readonly string[], cases: readonly GeneratedCase[]): string {
  const lines = [
    '{"records": [',
    records.map((record) => JSON.stringify(record)).join(',\n'),
    '],',
    '"cases": [',
    cases
      .map((made) => `{"query": ${JSON.stringify(made.query)}, "expect": ${JSON.stringify(made.expect)}}`)
      .join(',\n'),
    ']}',
  ];
  return `${lines.join('\n')}\n`;
}

/** Numbers that look random, the same ones for the same seed. */
export class Chance {
  #state: number;

  constructor(seed: number) {
    this.#state = seed >>> 0;
  }

  /** From 0 up to 1, without it (mulberry32). */
  next(): number {
    this.#state = (this.#state + 0x6d2b79f5) >>> 0;
    let mixed = this.#state;
    mixed = Math.imul(mixed ^ (mixed >>> 15), mixed | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32;
  }

  /** A whole number from `least` to `most`. */
  whole(least: number, most: number): number {
    return least + Math.floor(this.next() * (most - least + 1));
  }

  is(share: number): boolean {
    return this.next() < share;
  }

  of<T>(choices: readonly T[]): T {
    const choice = choices[Math.floor(this.next() * choices.length)];
    if (choice === undefined) throw new Error('nothing to choose from');
    return choice;
  }

  /** Takes one of the ways. The wanted part is taken much more often than the others. */
  way<T>(ways: readonly Way<T>[], wanted: string): T {
    const weights = ways.map(([weight, part]) => (part === wanted ? weight * 25 : weight));
    let left = this.next() * weights.reduce((sum, weight) => sum + weight, 0);
    for (const [at, [, , make]] of ways.entries()) {
      left -= weights[at] ?? 0;
      if (left < 0) return make();
    }
    return this.of(ways)[2]();
  }
}

/** A way to make something: how often it is taken, and the part of the language that it is for. */
type Way<T> = readonly [weight: number, part: string | null, make: () => T];

// ---- The records ----

const WORDS = ['heron', 'Öre', 'Čáp', 'δελφίνι', 'Ворона', 'zèbre', 'otter', 'łoś', 'Ελάφι', 'lynx'];
const CITIES = ['Oslo', 'Genève', 'Αθήνα', 'Москва', 'Łódź', 'Köln', 'São Paulo'];
const TAGS = ['new', 'urgent', 'EU', 'été', 'a-b', 'x y', 'север'];
const TEXTS = [
  '',
  'line one\nline two',
  'tab\there',
  'say "hi"',
  'back\\slash',
  '日本語 text',
  '  padded  ',
  '\u00a0no break\u00a0',
  'a,b;c',
  '100 % – done',
  'bell \u0007 \u001f',
  'cost: 5 €',
  'dos\r\nend',
];
const COUNT_NAMES = ['ok', 'fail', 'retry', 'late'];

/** The 40 records of L15. */
export function generateRecords(seed: number): string[] {
  const chance = new Chance(seed);
  const some = <T>(least: number, most: number, make: (at: number) => T): T[] =>
    Array.from({ length: chance.whole(least, most) }, (_, at) => make(at));
  const cents = (most: number) => chance.whole(1, most * 100) / 100;
  return Array.from({ length: 40 }, (_, at) => {
    const code = () => `${chance.of(['AB', 'CD', 'ZX'])}-${chance.whole(1, 99)}`;
    const record: Record<string, unknown> = {
      id: at + 1,
      ts: `2026-${String(chance.whole(1, 12)).padStart(2, '0')}-${String(chance.whole(1, 28)).padStart(2, '0')}T08:30:00Z`,
      name: chance.of(WORDS),
      code: code(),
      qty: at % 9 === 4 ? 0 : chance.whole(1, 20),
      delta: chance.whole(-50, 50),
      big: chance.of([9007199254740991, -9007199254740991, 4294967296, 1234567890123]),
      price: cents(200),
      rate: chance.of([1e-7, 2.5e-9, 0.000001, 0.1, 0.3, 12.5]),
      active: chance.is(0.6),
      deleted: chance.is(0.2),
      none: null,
      text: chance.of(TEXTS),
      count: chance.of(['42', '-7.5', ' 12 ', '1e3', '0.25', '+8', '007', '.5', '3.']),
      'user-agent': `${chance.of(['curl', 'Firefox', 'bot'])}/${chance.whole(1, 9)}.${chance.whole(0, 9)}`,
      größe: chance.of(['S', 'M', 'L']),
      user: { id: chance.whole(1, 9), city: chance.of(CITIES), address: { zip: code(), floor: at % 4 } },
      tags: some(0, 4, () => chance.of(TAGS)),
      scores: at % 7 === 3 ? [] : some(1, 5, () => chance.whole(-3, 12)),
      items:
        at % 11 === 5 ? [] : some(1, 3, () => ({ sku: code(), qty: chance.whole(0, 5), price: cents(50) })),
      counts: Object.fromEntries(
        COUNT_NAMES.filter(() => chance.is(0.6)).map((name) => [name, chance.whole(0, 9)]),
      ),
      json: JSON.stringify({ a: chance.whole(0, 9), b: chance.of(WORDS), c: some(0, 3, () => cents(9)) }),
    };
    // Sometimes there. Each is there and missing at least once, whatever the seed.
    if (at !== 0 && (at === 1 || chance.is(0.5))) record.note = chance.of(TEXTS);
    if (at !== 1 && (at === 0 || chance.is(0.5))) record.rank = chance.whole(0, 5);
    if (at !== 2 && (at === 0 || chance.is(0.5))) record.extra = { city: chance.of(CITIES), level: at % 3 };
    return JSON.stringify(record);
  });
}

// ---- The check ----

/** Where a query leaves the common ground. */
class Difference extends Error {}

function refuse(reason: string): never {
  throw new Difference(reason);
}

/** What the language has of the syntax tree of a parser for JavaScript. */
type Syntax = { start: number; end: number } & (
  | { type: 'Literal'; value: unknown; raw: string; regex?: { pattern: string; flags: string } | null }
  | { type: 'Identifier'; name: string }
  | { type: 'TemplateLiteral'; quasis: { value: { raw: string; cooked: string } }[]; expressions: Syntax[] }
  | { type: 'ArrayExpression'; elements: (Syntax | null)[] }
  | { type: 'ObjectExpression'; properties: Syntax[] }
  | {
      type: 'Property';
      kind: string;
      key: Syntax;
      value: Syntax;
      computed: boolean;
      method: boolean;
      shorthand: boolean;
    }
  | { type: 'SpreadElement'; argument: Syntax }
  | { type: 'MemberExpression'; object: Syntax; property: Syntax; computed: boolean; optional: boolean }
  | { type: 'CallExpression'; callee: Syntax; arguments: Syntax[]; optional: boolean }
  | { type: 'ChainExpression' | 'ParenthesizedExpression'; expression: Syntax }
  | { type: 'UnaryExpression'; operator: string; argument: Syntax }
  | { type: 'BinaryExpression' | 'LogicalExpression'; operator: string; left: Syntax; right: Syntax }
  | { type: 'ConditionalExpression'; test: Syntax; consequent: Syntax; alternate: Syntax }
  | { type: 'ArrowFunctionExpression'; params: Syntax[]; body: Syntax; expression: boolean; async: boolean }
);

/** Works a part of a query out. It gets the values of the names, the innermost one last. */
type Run = (values: readonly unknown[]) => unknown;
/** Works a function out, on its arguments. */
type Called = (values: readonly unknown[], given: readonly unknown[]) => unknown;

const NUMBER = /^(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?$/;
const NUMERIC = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/;
const ESCAPES =
  /^(?:[^\\]|\\(?:[nrtbfv\\'"`/$]|0(?![0-9])|x[0-9a-fA-F]{2}|u[0-9a-fA-F]{4}|u\{[0-9a-fA-F]+\}))*$/;
const NAME = /^[\p{L}_][\p{L}\p{N}_]*$/u;
const KEPT = new Set(
  (
    'true false null undefined in is Number String JSON Object Array Math const let var if else for while do ' +
    'return function class switch throw try new delete await async yield typeof instanceof'
  ).split(' '),
);
/** What means the same in a pattern of both. */
const PATTERN =
  /^(?:[\w :@#%=,;<>!"'~&\u00a1-\u024f\u0400-\u045f-]|\\[dwsb.*+?^$()[\]{}|\\/-]|[.^$|()*+?]|\(\?:|\{\d+(?:,\d*)?\}|\[\^?(?:[\w .:@,;+*-]|\\[dws.\]\\/-])+\])+$/;
const SURROGATE = /[\ud800-\udfff]/;

const isList = (value: unknown): value is unknown[] => Array.isArray(value);
const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !isList(value);
const isNothing = (value: unknown): value is null | undefined => value === undefined || value === null;

/** The kind of a value, as the language tells them apart. */
function kindOf(value: unknown): string {
  if (value === null) return 'null';
  return isList(value) ? 'list' : typeof value;
}

function text(value: unknown, what: string): string {
  return typeof value === 'string' ? value : refuse(`${what} gets ${kindOf(value)} in place of a text`);
}

function number(value: unknown, what: string): number {
  return typeof value === 'number' ? value : refuse(`${what} gets ${kindOf(value)} in place of a number`);
}

function position(value: unknown, what: string): number {
  const at = number(value, what);
  return Number.isInteger(at) ? at : refuse(`${what} gets ${at}, which is not whole`);
}

function list(value: unknown, what: string): unknown[] {
  return isList(value) ? value : refuse(`${what} gets ${kindOf(value)} in place of a list`);
}

function object(value: unknown, what: string): Record<string, unknown> {
  return isObject(value) ? value : refuse(`${what} gets ${kindOf(value)} in place of an object`);
}

function yes(value: unknown): boolean {
  return typeof value === 'boolean' ? value : refuse(`a function that decides gives ${kindOf(value)}`);
}

function calculated(value: number): number {
  if (!Number.isFinite(value)) refuse('a calculation has no result');
  if (Math.abs(value) >= 2 ** 53) refuse('a number is not below 2^53');
  return value;
}

/** The name of a member that is made, or looked for. */
function name(value: unknown): string {
  const checked = text(value, 'a name');
  if (/^\s*[+-]?\.?[0-9]/.test(checked)) refuse('a name looks like a number');
  if (checked in {}) refuse(`every object of JavaScript has "${checked}"`);
  return checked;
}

function same(a: unknown, b: unknown): boolean {
  if (typeof a === 'object' && a !== null) refuse('"==" compares lists or objects');
  if (kindOf(a) !== kindOf(b)) refuse('"==" compares two kinds');
  if (a === undefined) refuse('"==" compares what is not there');
  return a === b;
}

/** Upper and lower case depend on the version of Unicode, but for these letters. */
function cased(value: unknown): string {
  const checked = text(value, 'a change of the case');
  for (const letter of checked) {
    const isKnown = /[A-Za-z\u00c0-\u017f\u0370-\u03ff\u0400-\u045f]/.test(letter);
    const isStrange = /[ßΣσςİıŉſΐΰ]/.test(letter);
    if (isStrange || (!isKnown && /[\p{L}\p{M}\p{Cased}]/u.test(letter))) refuse(`the case of "${letter}"`);
  }
  return checked;
}

/** Whether a JSON text is what `JSON.stringify` writes, but for white space. */
function parsed(json: string): unknown {
  let value: unknown;
  try {
    value = JSON.parse(json);
  } catch {
    return refuse('a text is no JSON');
  }
  const compact = json.replace(/("(?:[^"\\]|\\.)*")|\s+/g, '$1');
  if (JSON.stringify(value) !== compact) refuse('JSON that JavaScript writes otherwise');
  if (SURROGATE.test(json) || /\\ud[89a-f]/i.test(json)) refuse('a character above U+FFFF');
  const look = (inner: unknown): void => {
    if (typeof inner === 'number') calculated(inner);
    if (isList(inner)) for (const item of inner) look(item);
    if (isObject(inner)) {
      for (const [key, member] of Object.entries(inner)) {
        name(key);
        look(member);
      }
    }
  };
  look(value);
  return value;
}

function pattern(source: string, flags: string): (value: unknown) => boolean {
  if (!/^[ims]*$/.test(flags)) refuse('a flag of a pattern');
  if (!PATTERN.test(source) || /&&|--|~~|\\[1-9]|\(\?[^:]/.test(source)) refuse('a pattern');
  if (flags.includes('i')) cased(source);
  let expression: RegExp;
  try {
    expression = new RegExp(source, flags);
  } catch {
    return refuse('a pattern that is not valid');
  }
  return (value) => {
    const where = text(value, 'test');
    if (/\\[wb]/.test(source) && /[^\0-\x7f]/.test(where)) refuse('\\w or \\b on letters outside ASCII');
    if (/\\d/.test(source) && /[^\0-\x7f]/.test(where.replace(/\P{N}/gu, ''))) refuse('\\d on other digits');
    if (/\\s/.test(source) && /[\ufeff\u0085]/.test(where)) refuse('\\s on other white space');
    if (/[.]/.test(source) && /[\r\u2028\u2029]/.test(where)) refuse('"." on other line ends');
    if (flags.includes('m') && /[\r\u2028\u2029]/.test(where)) refuse('"m" with other line ends');
    if (flags.includes('i')) cased(where);
    return expression.test(where);
  };
}

const FUNCTIONS: Record<string, { least: number; most: number; run: (given: unknown[]) => unknown }> = {
  Number: {
    least: 1,
    most: 1,
    run: ([value]) => {
      if (typeof value === 'number' || typeof value === 'boolean') return Number(value);
      const digits = text(value, 'Number').trim();
      return NUMERIC.test(digits) ? calculated(Number(digits)) : refuse('Number of a text that is none');
    },
  },
  String: { least: 1, most: 1, run: ([value]) => written(value) },
  'Object.keys': { least: 1, most: 1, run: ([value]) => Object.keys(object(value, 'Object.keys')) },
  'Object.values': { least: 1, most: 1, run: ([value]) => Object.values(object(value, 'Object.values')) },
  'Object.entries': { least: 1, most: 1, run: ([value]) => Object.entries(object(value, 'Object.entries')) },
  'Object.fromEntries': {
    least: 1,
    most: 1,
    run: ([value]) => {
      const entries = list(value, 'Object.fromEntries').map((entry): [string, unknown] => {
        const pair = list(entry, 'an entry');
        return pair.length === 2 ? [name(pair[0]), pair[1]] : refuse('an entry that is no pair');
      });
      return Object.fromEntries(entries);
    },
  },
  'JSON.parse': { least: 1, most: 1, run: ([value]) => parsed(text(value, 'JSON.parse')) },
  'JSON.stringify': { least: 1, most: 1, run: ([value]) => JSON.stringify(value) },
  'Array.isArray': { least: 1, most: 1, run: ([value]) => isList(value) },
  ...Object.fromEntries(
    (['floor', 'ceil', 'round', 'trunc', 'abs'] as const).map((which) => [
      `Math.${which}`,
      { least: 1, most: 1, run: ([value]: unknown[]) => Math[which](number(value, `Math.${which}`)) },
    ]),
  ),
  ...Object.fromEntries(
    (['min', 'max'] as const).map((which) => [
      `Math.${which}`,
      {
        least: 1,
        most: Number.POSITIVE_INFINITY,
        run: (given: unknown[]) => Math[which](...given.map((value) => number(value, `Math.${which}`))),
      },
    ]),
  ),
};

/** The methods that take values. The kinds that have them are asked for in `run`. */
const METHODS: Record<
  string,
  { least: number; most: number; run: (on: unknown[] | string, given: unknown[]) => unknown }
> = {
  includes: {
    least: 1,
    most: 1,
    run: (on, [sought]) =>
      isList(on)
        ? on.map((item) => same(item, sought)).some((isSame) => isSame)
        : on.includes(text(sought, 'includes')),
  },
  at: { least: 1, most: 1, run: (on, [at]) => on.at(position(at, 'at')) },
  slice: {
    least: 0,
    most: 2,
    run: (on, given) => {
      const [from, to] = given.map((at) => position(at, 'slice'));
      return on.slice(from, to);
    },
  },
  concat: {
    least: 0,
    most: Number.POSITIVE_INFINITY,
    run: (on, given) => list(on, 'concat').concat(...given),
  },
  join: {
    least: 0,
    most: 1,
    run: (on, given) => {
      const between = given.length === 0 ? ',' : text(given[0], 'join');
      return list(on, 'join')
        .map((item) => (isNothing(item) ? '' : written(item)))
        .join(between);
    },
  },
  startsWith: { least: 1, most: 1, run: (on, [x]) => onText(on).startsWith(text(x, 'startsWith')) },
  endsWith: { least: 1, most: 1, run: (on, [x]) => onText(on).endsWith(text(x, 'endsWith')) },
  toLowerCase: { least: 0, most: 0, run: (on) => cased(onText(on)).toLowerCase() },
  toUpperCase: { least: 0, most: 0, run: (on) => cased(onText(on)).toUpperCase() },
  trim: { least: 0, most: 0, run: (on) => onText(on).trim() },
  split: { least: 1, most: 1, run: (on, [between]) => onText(on).split(text(between, 'split')) },
  replaceAll: {
    least: 2,
    most: 2,
    run: (on, [from, to]) => {
      const into = text(to, 'replaceAll');
      if (into.includes('$')) refuse('"$" in replaceAll');
      return onText(on).replaceAll(text(from, 'replaceAll'), into);
    },
  },
  padStart: {
    least: 1,
    most: 2,
    run: (on, given) => {
      const length = position(given[0], 'padStart');
      return onText(on).padStart(length, given.length === 1 ? ' ' : text(given[1], 'padStart'));
    },
  },
};

/** The methods that take a function, and those that take a condition. */
const CALLING = ['map', 'flatMap'] as const;
const ASKING = ['filter', 'some', 'every', 'find'] as const;

function onText(on: unknown[] | string): string {
  return isList(on) ? refuse('a method of texts on a list') : on;
}

/** A value inside of a text. */
function written(value: unknown): string {
  if (value === undefined || typeof value === 'object') {
    if (value !== null) refuse(`${kindOf(value)} becomes a text`);
  }
  return String(value);
}

/** What a chain gives behind a `?.` of nothing, up to its end. */
const CUT = Symbol('cut');

const EQUALITY = ['==', '===', '!=', '!=='];
const RELATION = ['<', '<=', '>', '>=', 'in'];

/** Turns the tree of a query into functions. It refuses what the grammar (L2) does not have. */
class Reader {
  /** The parts that were worked out, by the names of `PARTS`. */
  readonly used = new Set<string>();
  readonly #source: string;
  /** What the conditions call. */
  readonly #functions: ReturnType<typeof helpers>;

  /** @param facts  those of the record that is worked on */
  constructor(source: string, facts: Facts) {
    this.#source = source;
    this.#functions = helpers(facts, {
      used: (part) => this.used.add(part),
      ...{ odd: refuse, number: calculated, cased, parsed },
      search: (expression, where) => pattern(expression.source, expression.flags)(where),
    });
  }

  /** The steps behind the `$`, the first one first. */
  steps(tree: Syntax): { kind: string; run: Called }[] {
    if (tree.type === 'Identifier' && tree.name === '$') return [];
    if (tree.type !== 'CallExpression' || tree.optional) return refuse('a query is $ and steps');
    const { callee } = tree;
    if (callee.type !== 'MemberExpression' || callee.computed || callee.optional) return refuse('no step');
    const kind = callee.property.type === 'Identifier' ? callee.property.name : '';
    if (!['filter', 'map', 'flatMap'].includes(kind)) refuse(`"${kind}" is no step`);
    const [given, ...more] = tree.arguments;
    if (given === undefined || more.length > 0) return refuse('a step takes one argument');
    return [
      ...this.steps(callee.object),
      { kind, run: kind === 'filter' ? this.#condition(given, []) : this.#asked(given, [], 1, 1) },
    ];
  }

  /** The function that stands for a condition. Only its own functions tell what is odd in it. */
  #condition(node: Syntax, names: readonly string[]): Called {
    const source = this.#source.slice(node.start, node.end);
    if (!source.startsWith(JS_START)) return refuse('a function where a condition stands');
    const make = new Function('C', ...names, `return (${source});`) as (...values: unknown[]) => unknown;
    return (values, given) =>
      (make(this.#functions, ...values) as (...given: unknown[]) => unknown)(...given);
  }

  #asked(node: Syntax, names: readonly string[], least: number, most: number): Called {
    if (node.type !== 'ArrowFunctionExpression') return refuse('no function where one must stand');
    if (!node.expression || node.async) refuse('a function with statements');
    const last = node.params.at(-1);
    const behind = last ? this.#source.slice(last.end, node.body.start) : '';
    if (behind.replace(/\/\*.*?\*\/|\/\/.*/gs, '').includes(',')) refuse('a comma behind the last name');
    const own = node.params.map((param) =>
      param.type === 'Identifier' ? param.name : refuse('a function takes plain names'),
    );
    if (own.length < least || own.length > most) refuse('the number of names of a function');
    if (new Set(own).size < own.length) refuse('a name twice');
    for (const one of own) if (!NAME.test(one) || KEPT.has(one)) refuse(`the name ${one}`);
    const body = this.#read(node.body, [...names, ...own]);
    return (values, given) => {
      if (own.length === most && most > 1) this.used.add(most === 2 ? '(x, i) =>' : '(a, x, i) =>');
      return body([...values, ...given.slice(0, own.length)]);
    };
  }

  #read(node: Syntax, names: readonly string[]): Run {
    const run = this.#part(node, names);
    return (values) => {
      const value = run(values);
      return value === CUT ? undefined : value;
    };
  }

  /** As `#read`, and `CUT` when the chain that it stands in ends here. */
  #part(node: Syntax, names: readonly string[]): Run {
    switch (node.type) {
      case 'Literal':
        return this.#literal(node.value, node.raw);
      case 'Identifier': {
        if (node.name === 'undefined') return () => undefined;
        const at = names.lastIndexOf(node.name);
        if (at < 0) refuse(`the name ${node.name}`);
        return (values) => values[at];
      }
      case 'TemplateLiteral': {
        const parts = node.quasis.map(({ value }) => {
          if (!ESCAPES.test(value.raw)) refuse('an escape');
          if (SURROGATE.test(value.cooked)) refuse('a character above U+FFFF');
          return value.cooked;
        });
        const inner = node.expressions.map((one) => this.#read(one, names));
        return (values) => {
          if (inner.length > 0) this.used.add('template');
          return parts.map((part, at) => part + (inner[at] ? written(inner[at](values)) : '')).join('');
        };
      }
      case 'ArrayExpression':
        return this.#list(node.elements, names);
      case 'ObjectExpression':
        return this.#object(node.properties, names);
      case 'ChainExpression':
      case 'ParenthesizedExpression':
        return this.#read(node.expression, names);
      case 'MemberExpression':
        return this.#member(node, names);
      case 'CallExpression':
        return this.#call(node, names);
      case 'UnaryExpression':
        return this.#unary(node.operator, this.#read(node.argument, names));
      case 'LogicalExpression': {
        const left = this.#read(node.left, names);
        const right = this.#read(node.right, names);
        const { operator } = node;
        return (values) => {
          this.used.add(operator);
          const first = left(values);
          if (operator === '??') return first ?? right(values);
          return operator === '&&' ? first && right(values) : first || right(values);
        };
      }
      case 'ConditionalExpression': {
        const [test, then, otherwise] = [node.test, node.consequent, node.alternate].map((one) =>
          this.#read(one, names),
        ) as [Run, Run, Run];
        return (values) => {
          this.used.add('? :');
          return test(values) ? then(values) : otherwise(values);
        };
      }
      case 'BinaryExpression': {
        const level = [EQUALITY, RELATION].find((signs) => signs.includes(node.operator));
        const { left } = node;
        if (level && left.type === 'BinaryExpression' && level.includes(left.operator)) {
          refuse('comparisons behind each other');
        }
        return this.#binary(node.operator, this.#read(left, names), this.#read(node.right, names));
      }
      default:
        return refuse(`${node.type} is not part of the language, or not here`);
    }
  }

  #literal(value: unknown, raw: string): Run {
    if (typeof value === 'number') {
      if (!NUMBER.test(raw)) refuse(`the number ${raw}`);
      calculated(value);
    } else if (typeof value === 'string') {
      if (!ESCAPES.test(raw)) refuse('an escape');
      if (SURROGATE.test(value)) refuse('a character above U+FFFF');
    } else if (value !== null && typeof value !== 'boolean') {
      refuse(`the literal ${raw}`);
    } else if (raw !== String(value)) {
      refuse(`the literal ${raw}`);
    }
    return () => value;
  }

  #list(elements: readonly (Syntax | null)[], names: readonly string[]): Run {
    const items = elements.map((element) => {
      if (element === null) return refuse('a gap in a list');
      const isSpread = element.type === 'SpreadElement';
      return { isSpread, run: this.#read(isSpread ? element.argument : element, names) };
    });
    return (values) =>
      items.flatMap(({ isSpread, run }) => {
        if (!isSpread) return [run(values)];
        this.used.add('[...x]');
        return list(run(values), '...');
      });
  }

  #object(properties: readonly Syntax[], names: readonly string[]): Run {
    const members = properties.map((property): Run => {
      if (property.type === 'SpreadElement') {
        const run = this.#read(property.argument, names);
        return (values) => {
          this.used.add('{...x}');
          const value = run(values);
          return isNothing(value) ? {} : object(value, '...');
        };
      }
      if (property.type !== 'Property' || property.kind !== 'init') return refuse('no member');
      if (property.computed || property.method) refuse('a name that is no name');
      const { key, shorthand } = property;
      if (key.type === 'Literal') this.#literal(key.value, key.raw);
      const own = name(key.type === 'Identifier' ? key.name : key.type === 'Literal' ? key.value : undefined);
      const run = this.#read(property.value, names);
      return (values) => {
        if (shorthand) this.used.add('{x}');
        return { [own]: run(values) };
      };
    });
    return (values) => Object.assign({}, ...members.map((run) => run(values)));
  }

  #member(node: Extract<Syntax, { type: 'MemberExpression' }>, names: readonly string[]): Run {
    const on = this.#part(node.object, names);
    let key: Run;
    if (node.computed) key = this.#read(node.property, names);
    else if (node.property.type === 'Identifier') key = this.#literal(node.property.name, '');
    else return refuse('no name behind "."');
    if (!node.computed && node.property.type === 'Identifier') {
      const { name: word } = node.property;
      if (
        Object.hasOwn(METHODS, word) ||
        word === 'reduce' ||
        [...CALLING, ...ASKING].some((one) => one === word)
      ) {
        refuse(`${word} without its arguments`);
      }
    }
    return (values) => {
      const owner = on(values);
      if (owner === CUT) return CUT;
      if (node.optional) this.used.add('?.');
      if (isNothing(owner)) return node.optional ? CUT : refuse(`a member of ${kindOf(owner)}`);
      const which = key(values);
      if (typeof which === 'number') {
        const at = position(which, '[ ]');
        if (!isList(owner) && typeof owner !== 'string') refuse(`an item of ${kindOf(owner)}`);
        this.used.add(isList(owner) ? 'list[0]' : 'text[0]');
        return (owner as unknown[])[at];
      }
      if (which === 'length' && !node.computed && (isList(owner) || typeof owner === 'string')) {
        this.used.add(isList(owner) ? 'list.length' : 'text.length');
        return owner.length;
      }
      if (node.computed) this.used.add('["a"]');
      return object(owner, 'a member')[name(which)];
    };
  }

  #call(node: Extract<Syntax, { type: 'CallExpression' }>, names: readonly string[]): Run {
    const { callee } = node;
    if (node.optional) refuse('?.(');
    const many = ({ least, most }: { least: number; most: number }, what: string) => {
      const count = node.arguments.length;
      if (count < least || count > most) refuse(`the number of arguments of ${what}`);
      return node.arguments.map((argument) => this.#read(argument, names));
    };
    const called = (what: string): Run | null => {
      const known = Object.hasOwn(FUNCTIONS, what) ? FUNCTIONS[what] : undefined;
      if (known === undefined) return null;
      const given = many(known, what);
      return (values) => {
        this.used.add(what);
        return known.run(given.map((run) => run(values)));
      };
    };
    if (callee.type === 'Identifier') return called(callee.name) ?? refuse(`the function ${callee.name}`);
    if (callee.type !== 'MemberExpression' || callee.computed) return refuse('a call of a value');
    const method = callee.property.type === 'Identifier' ? callee.property.name : '';
    const { object: owner } = callee;
    if (owner.type === 'Identifier' && ['JSON', 'Object', 'Array', 'Math'].includes(owner.name)) {
      if (callee.optional) refuse('?. behind the name of a function');
      return called(`${owner.name}.${method}`) ?? refuse(`the function ${owner.name}.${method}`);
    }
    if (owner.type === 'Literal' && owner.regex) {
      if (method !== 'test' || callee.optional) refuse('a pattern stands only before test');
      const matches = pattern(owner.regex.pattern, owner.regex.flags);
      const [given] = many({ least: 1, most: 1 }, 'test');
      return (values) => {
        this.used.add('/re/.test');
        return matches(given?.(values));
      };
    }
    const on = this.#part(owner, names);
    const run = this.#method(method, node.arguments, names, many);
    return (values) => {
      const value = on(values);
      if (value === CUT) return CUT;
      if (callee.optional) this.used.add('?.');
      if (isNothing(value)) return callee.optional ? CUT : refuse(`${method} of ${kindOf(value)}`);
      if (!isList(value) && typeof value !== 'string') return refuse(`${method} of ${kindOf(value)}`);
      return run(value, values);
    };
  }

  #method(
    method: string,
    given: readonly Syntax[],
    names: readonly string[],
    many: (limits: { least: number; most: number }, what: string) => Run[],
  ): (on: unknown[] | string, values: readonly unknown[]) => unknown {
    if (method === 'reduce') {
      const [first, start, ...more] = given;
      if (first === undefined || more.length > 0) return refuse('the arguments of reduce');
      const ask = this.#asked(first, names, 2, 3);
      const from = start && this.#read(start, names);
      return (on, values) => {
        const items = list(on, 'reduce');
        this.used.add(from ? 'reduce(f, start)' : 'reduce(f)');
        const step = (so: unknown, item: unknown, at: number) => ask(values, [so, item, at]);
        if (from) return items.reduce(step, from(values));
        return items.length === 0 ? refuse('reduce of an empty list') : items.reduce(step);
      };
    }
    const calling = CALLING.find((one) => one === method);
    const asking = ASKING.find((one) => one === method);
    if (calling !== undefined || asking !== undefined) {
      const [first, ...more] = given;
      if (first === undefined || more.length > 0) return refuse(`the arguments of ${method}`);
      const ask = asking ? this.#condition(first, names) : this.#asked(first, names, 1, 2);
      return (on, values) => {
        const items = list(on, method);
        this.used.add(`x.${method}`);
        if (calling === 'map') return items.map((item, at) => ask(values, [item, at]));
        if (calling === 'flatMap') return items.flatMap((item, at) => ask(values, [item, at]));
        return items[asking as 'some']((item, at) => yes(ask(values, [item, at])));
      };
    }
    const known = Object.hasOwn(METHODS, method) ? METHODS[method] : undefined;
    if (known === undefined) return refuse(`the method ${method}`);
    const runs = many(known, method);
    return (on, values) => {
      this.used.add(`${isList(on) ? 'list' : 'text'}.${method}`);
      return known.run(
        on,
        runs.map((run) => run(values)),
      );
    };
  }

  #unary(operator: string, inner: Run): Run {
    if (operator === '!') {
      return (values) => {
        this.used.add('!');
        return !inner(values);
      };
    }
    if (operator !== '-') refuse(`the operator ${operator}`);
    return (values) => {
      this.used.add('-x');
      return -number(inner(values), '-');
    };
  }

  #binary(operator: string, left: Run, right: Run): Run {
    const work = this.#operation(operator);
    return (values) => {
      const [a, b] = [left(values), right(values)];
      const isText = typeof a === 'string' && operator !== 'in' && !EQUALITY.includes(operator);
      this.used.add(isText ? `text ${operator}` : operator);
      return work(a, b);
    };
  }

  #operation(operator: string): (a: unknown, b: unknown) => unknown {
    const numbers = (work: (a: number, b: number) => number) => (a: unknown, b: unknown) =>
      calculated(work(number(a, operator), number(b, operator)));
    const order = (work: (a: number | string, b: number | string) => boolean) => (a: unknown, b: unknown) => {
      if (typeof a === 'string') return work(a, text(b, operator));
      return work(number(a, operator), number(b, operator));
    };
    switch (operator) {
      case '+': {
        const sum = numbers((a, b) => a + b);
        return (a, b) => (typeof a === 'string' ? a + text(b, operator) : sum(a, b));
      }
      case '-':
        return numbers((a, b) => a - b);
      case '*':
        return numbers((a, b) => a * b);
      case '/':
        return numbers((a, b) => a / b);
      case '%':
        return numbers((a, b) => a % b);
      case '==':
      case '===':
        return same;
      case '!=':
      case '!==':
        return (a, b) => !same(a, b);
      case '<':
        return order((a, b) => a < b);
      case '<=':
        return order((a, b) => a <= b);
      case '>':
        return order((a, b) => a > b);
      case '>=':
        return order((a, b) => a >= b);
      case 'in':
        return (a, b) => name(a) in object(b, 'in');
      default:
        return refuse(`the operator ${operator}`);
    }
  }
}

/** The records that were read. The check changes no value, so each is read once. */
const known = new Map<string, unknown>();

function recordOf(record: string): unknown {
  if (known.has(record)) return known.get(record);
  const value = parsed(record);
  if (JSON.stringify(value) !== record) refuse('a record that JavaScript writes otherwise');
  known.set(record, value);
  return value;
}

interface Checked {
  /** The outputs as JSONL. */
  outputs: string;
  /** The parts of the language that were worked out. */
  used: ReadonlySet<string>;
}

/** Refuses words with escapes in them, such as `r.\u0061`. */
function checkWords(node: unknown, source: string): void {
  if (typeof node !== 'object' || node === null) return;
  const { type, name: word, start, end } = node as Record<string, unknown>;
  if (type === 'Identifier' && source.slice(Number(start), Number(end)) !== word)
    refuse('a word with an escape');
  for (const inner of Object.values(node)) checkWords(inner, source);
}

/** Works the text for Node out, and throws a `Difference` where it leaves the common ground. */
function check(query: string, records: readonly string[]): Checked {
  if (SURROGATE.test(query)) refuse('a character above U+FFFF');
  if (/[^\S \n\t]/.test(query)) refuse('white space that is seldom');
  if (/<!--|-->/.test(query)) refuse('a comment of HTML');
  const source = `(${query}\n)`;
  let tree: Syntax;
  try {
    // With its parentheses: the language does not allow them everywhere.
    const [first, ...more] = parseAst(source, { preserveParens: true }).body;
    if (first?.type !== 'ExpressionStatement' || more.length > 0) return refuse('no query');
    tree = first.expression as unknown as Syntax;
  } catch (error) {
    return refuse(`JavaScript cannot read it: ${String(error)}`);
  }
  // The ones around the whole query are those of `source`.
  if (tree.type !== 'ParenthesizedExpression') return refuse('no query');
  checkWords(tree, source);
  const facts = factsOf('null', 0);
  const reader = new Reader(source, facts);
  const steps = reader.steps(tree.expression);
  if (steps.length === 0) refuse('$ alone is no query');
  const outputs = records.flatMap((text, at) => {
    const record = recordOf(text);
    Object.assign(facts, factsOf(text, at), { record });
    let values = [record];
    for (const { kind, run } of steps) {
      if (kind === 'filter') values = values.filter((value) => yes(run([], [value])));
      else if (kind === 'map') values = values.map((value) => run([], [value]));
      else values = values.flatMap((value) => run([], [value]));
    }
    return values;
  });
  const lines = outputs.map((value) => JSON.stringify(value)).filter((line) => line !== undefined);
  return { outputs: lines.map((line) => `${line}\n`).join(''), used: reader.used };
}

/** The parts of the language that the text of a query for Node works out on the records, such as
 *  `x.filter` for the method and not the step, and `c any` for one of a condition. Throws where the
 *  query leaves the common ground. */
export function partsOf(query: string, records: readonly string[]): ReadonlySet<string> {
  return check(query, records).used;
}

/** Why the text of a query for Node and records do not have to give the same here and in JavaScript. `null` when they
 *  have to. */
export function differenceOf(query: string, records: readonly string[]): string | null {
  try {
    check(query, records);
    return null;
  } catch (error) {
    if (error instanceof Difference) return error.message;
    throw error;
  }
}

// ---- The queries ----

/** Both texts of a query. Each `@` in it is the place of a condition. */
function withConditions(text: string, ...conditions: readonly Asked[]): BothTexts {
  const put = (write: (one: Asked) => string) => {
    let at = 0;
    return text.replaceAll('@', () => write(conditions[at++] as Asked));
  };
  return { query: put(conditionOf), js: put(functionOf) };
}

const path = (...steps: Step[]): Operand => ({ is: 'path', from: 'item', steps });
const is = (left: Operand, op: string, value: string | number): Test => ({
  ...{ is: 'compare', op, left },
  right: { is: 'literal', value },
});
const ofRecord = (test: Test): Asked => ({ test, place: 'record', names: [] });
const ofItem = (test: Test): Asked => ({ test, place: 'method', names: ['r'] });
const isEven: Operand = { is: 'sign', sign: '%', left: path('id'), right: { is: 'literal', value: 2 } };

/** Queries of the kind that a user writes. */
export const byHand: readonly BothTexts[] = [
  '$.map(r => r)',
  '$.map(r => [r.id, r?.note, r.none, r?.rank])',
  '$.map(r => ({time: r.ts, who: r.user.id, city: r.user.city}))',
  withConditions(
    '$.filter(@).map(r => ({id: r.id, name: r.name}))',
    ofRecord({ is: 'alone', value: path('active') }),
  ),
  withConditions(
    '$.filter(@).map(r => ({id: r.id, total: r.qty * r.price}))',
    ofRecord({
      is: 'and',
      tests: [is(path('qty'), '>', 5), { is: 'not', test: { is: 'alone', value: path('deleted') } }],
    }),
  ),
  '$.map(r => ({id: r.id, note: r.note ?? "none", rank: r.rank ?? 0}))',
  '$.map(r => ({id: r.id, city: r.extra?.city, level: r.extra?.level}))',
  '$.flatMap(r => r.items)',
  '$.flatMap(r => r.items.map(i => ({order: r.id, sku: i.sku, sum: i.qty * i.price})))',
  '$.flatMap(r => r.tags.concat())',
  withConditions(
    '$.filter(@).map(r => r.id)',
    ofRecord({ is: 'word', op: 'contains', left: path('tags'), right: { is: 'literal', value: 'urgent' } }),
  ),
  withConditions(
    '$.filter(@).map(r => ({id: r.id, items: r.items.length}))',
    ofRecord({ is: 'any', items: path('items'), test: is(path('qty'), '>', 3) }),
  ),
  withConditions(
    '$.filter(@).map(r => ({id: r.id, scores: r.scores}))',
    ofRecord({ is: 'all', items: path('scores'), test: is(path(), '>=', 0) }),
  ),
  '$.map(r => ({id: r.id, best: r.scores.reduce((a, s) => Math.max(a, s), 0)}))',
  '$.map(r => ({id: r.id, total: r.items.reduce((sum, i) => sum + i.qty * i.price, 0)}))',
  '$.map(r => ({...r.user, id: r.id}))',
  '$.map(r => ({id: r.id, keys: Object.keys(r)}))',
  '$.map(r => ({id: r.id, "user-agent": r["user-agent"], größe: r.größe}))',
  '$.map(r => `${r.name} (${`${r.user.city}, ${r.user.address.floor}`})`)',
  withConditions(
    '$.filter(@).map(r => r["user-agent"])',
    ofRecord({ is: 'matches', left: path('user-agent'), pattern: '/^curl\\/[1-5]/' }),
  ),
  '$.map(r => ({day: r.ts.slice(0, 10), time: r.ts.split("T")[1]}))',
  '$.map(r => r.name.toUpperCase())',
  '$.map(r => ({id: r.id, size: r.qty >= 10 ? "large" : r.qty > 0 ? "small" : "none"}))',
  '$.map(r => r.note || r.text || "nothing to say")',
  "$.map(r => ({id: r.id, tags: r.tags.join('; ')}))",
  '$.map(r => JSON.parse(r.json))',
  '$.map(r => ({id: r.id, ...JSON.parse(r.json), user: JSON.stringify(r.user)}))',
  '$.map(r => ({id: r.id, count: Number(r.count)}))',
  '$.map(r => String(r.id).padStart(6, "0"))',
  '$.map(r => ({id: r.id, last: r.scores.at(-1) ?? null, first: r.scores[0] ?? null}))',
  withConditions(
    '$.map(r => Object.fromEntries(Object.entries(r.counts).filter(@)))',
    ofItem(is(path(1), '>', 0)),
  ),
  '$.flatMap(r => Object.entries(r.counts).map(e => ({id: r.id, state: e[0], count: e[1]})))',
  withConditions(
    '$.filter(@).map(r => ({id: r.id, fail: r.counts.fail}))',
    ofRecord({ is: 'exists', path: path('counts', 'fail') }),
  ),
  '$.map(r => ({id: r.id, price: Math.round(r.price * 100) / 100, low: Math.min(r.rate), high: Math.max(r.qty)}))',
  withConditions('$.map(r => r.items.find(@)?.sku ?? "nothing dear")', ofItem(is(path('price'), '>', 20))),
  withConditions(
    '$.map(r => ({id: r.id, prices: r.items.map(i => i.price)}))\n .filter(@)\n .map(o => ({...o, prices: o.prices.slice(0, 2)}))',
    { test: is({ is: 'function', name: 'len', value: path('prices') }, '>', 1), place: 'step', names: [] },
  ),
  '$.map(r => r.text.trim().replaceAll("\\n", " / "))',
  '$.map(r => ({id: r.id, isEnd: /^(?:end|line two)$/m.test(r.text.replaceAll("\\r", ""))}))',
  withConditions(
    '// the even ones\n$.filter(@) /* and their size */.map(r => [r.id, r.größe, r.big])',
    ofRecord(is(isEven, '==', 0)),
  ),
  '$.map(r => ({\n  id: r.id,\n  isLarge: r.größe == "L",\n  tags: r.tags.map((tag, i) => `${i + 1}. ${tag}`),\n}))',
].map((one) => (typeof one === 'string' ? withConditions(one) : one));

/** What is known of a value. */
export type Type =
  /** `digits` is the text of a number; `name` is `text`, and none of the names in L13. */
  | { kind: 'whole' | 'number' | 'boolean' | 'null' | 'text' | 'digits' | 'name' }
  /** The text of a JSON value. */
  | { kind: 'json'; of: Type }
  | { kind: 'list'; of: Type }
  /** An item of `Object.entries`. */
  | { kind: 'entry'; of: Type }
  /** An object whose names are not known. */
  | { kind: 'map'; of: Type }
  | { kind: 'object'; members: Members };
/** `isMaybe`: it can be missing. */
export type Members = Record<string, { type: Type; isMaybe: boolean }>;

const WHOLE: Type = { kind: 'whole' };
const NUMBERS: Type = { kind: 'number' };
const TEXT: Type = { kind: 'text' };
const DIGITS: Type = { kind: 'digits' };
const NAMES: Type = { kind: 'name' };
const BOOLEAN: Type = { kind: 'boolean' };
const NULL: Type = { kind: 'null' };
const listOf = (of: Type): Type => ({ kind: 'list', of });
const objectOf = (types: Record<string, Type>, maybe: Record<string, Type> = {}): Type => ({
  kind: 'object',
  members: Object.fromEntries([
    ...Object.entries(types).map(([key, type]) => [key, { type, isMaybe: false }]),
    ...Object.entries(maybe).map(([key, type]) => [key, { type, isMaybe: true }]),
  ]) as Members,
});

/** What `generateRecords` makes. */
export const RECORD = objectOf(
  {
    id: WHOLE,
    ts: TEXT,
    name: TEXT,
    code: TEXT,
    qty: WHOLE,
    delta: WHOLE,
    big: WHOLE,
    price: NUMBERS,
    rate: NUMBERS,
    active: BOOLEAN,
    deleted: BOOLEAN,
    none: NULL,
    text: TEXT,
    count: DIGITS,
    'user-agent': TEXT,
    größe: NAMES,
    user: objectOf({ id: WHOLE, city: TEXT, address: objectOf({ zip: TEXT, floor: WHOLE }) }),
    tags: listOf(NAMES),
    scores: listOf(WHOLE),
    items: listOf(objectOf({ sku: TEXT, qty: WHOLE, price: NUMBERS })),
    counts: { kind: 'map', of: WHOLE },
    json: { kind: 'json', of: objectOf({ a: WHOLE, b: TEXT, c: listOf(NUMBERS) }) },
  },
  { note: TEXT, rank: WHOLE, extra: objectOf({ city: TEXT, level: WHOLE }) },
);

/** Whether a value of one type can stand where another one is wanted. */
function fits(has: Type, wanted: Type): boolean {
  if (wanted.kind === 'number' && has.kind === 'whole') return true;
  if (wanted.kind === 'text' && ['digits', 'json', 'name'].includes(has.kind)) return true;
  if (has.kind !== wanted.kind) return false;
  if ('of' in has && 'of' in wanted) return fits(has.of, wanted.of);
  return has.kind !== 'object' || JSON.stringify(has) === JSON.stringify(wanted);
}

/** How strongly the parts of an expression hold together, from the weakest (L2). */
const LEVEL = { value: 0, else: 1, or: 2, and: 3, equality: 4, relation: 5, sum: 6, product: 7 } as const;
const UNARY = 8;
const POSTFIX = 9;

interface Made {
  text: string;
  level: number;
}
interface Typed extends Made {
  type: Type;
}
/** A value that a name leads to. */
interface Path extends Typed {
  isMaybe: boolean;
}
export interface Known {
  name: string;
  type: Type;
}

const made = (written: string, level: number = POSTFIX): Made => ({ text: written, level });
const held = (one: Made, level: number): string => (one.level < level ? `(${one.text})` : one.text);

/** The parts that the random queries must have. The names are those that the check notes. */
const PARTS: readonly string[] = [
  ...['+', '-', '*', '/', '%', '-x', 'text +', '==', '===', '!=', '!==', '<', '<=', '>', '>='],
  ...['text <', 'text <=', 'text >', 'text >=', 'in', '!', '&&', '||', '? :', '??', '?.', '["a"]'],
  ...['list[0]', 'text[0]', 'list.length', 'text.length', 'template', '[...x]', '{...x}', '{x}'],
  ...['x.map', 'x.filter', 'x.flatMap', 'x.some', 'x.every', 'x.find', 'reduce(f)', 'reduce(f, start)'],
  ...['(x, i) =>', '(a, x, i) =>', 'list.includes', 'list.at', 'list.slice', 'list.concat', 'list.join'],
  ...['text.includes', 'text.at', 'text.slice', 'text.startsWith', 'text.endsWith', 'text.toLowerCase'],
  ...['text.toUpperCase', 'text.trim', 'text.split', 'text.replaceAll', 'text.padStart', '/re/.test'],
  ...Object.keys(FUNCTIONS),
  ...CONDITION_PARTS,
];

/** The parts that hold a condition. */
const ASKED = new Set(['x.filter', 'x.some', 'x.every', 'x.find']);

const PATTERNS = [
  ...['/^a/i', '/[a-f]+-[1-9]/', '/\\d{2,}/', '/o$/', '/^.{3,6}$/', '/line|tab/', '/a.*e/s', '/^end$/m'],
  ...['/[^a-z]/', '/\\s/', '/^(?:AB|CD)-\\d+$/', '/\\/[1-4]\\./', '/e|é|ё/', '/^$/', '/ed\\b/', '/T0[0-9]:/'],
];
const MEMBER_NAMES = ['a', 'b', 'key', 'sum', 'label', 'list', 'odd name', 'in', 'x-y', 'größe', 'last'];
/** So a member of an item has the name of the function around it. */
const HIDDEN = 'c .r';
const ITEM_NAMES = ['qty', 'sku', 'price'];
const ARROW_NAMES = ['x', 'y', 'item', 'it', 'o', 'v', 'entry', '_part', 'élan'];

/** Makes random queries by the types of what stands in them. */
class Writer {
  readonly #chance: Chance;
  /** The part that this query is made for. */
  readonly #wanted: string;
  /** The conditions so far. In the text stands the place of each, between two signs. */
  readonly #conditions: Asked[] = [];

  constructor(chance: Chance, wanted: string) {
    this.#chance = chance;
    this.#wanted = wanted;
  }

  /** Both texts of a random query. */
  query(): BothTexts {
    const written = this.#steps();
    const put = (write: (one: Asked) => string) =>
      written.replace(/@(\d+)@/g, (_, at: string) => write(this.#conditions[Number(at)] as Asked));
    return { query: put(conditionOf), js: put(functionOf) };
  }

  get #wantsCondition(): boolean {
    return this.#wanted.startsWith('c ');
  }

  #condition(type: Type, place: Asked['place'], names: readonly Known[]): string {
    const asker = new Asker(this.#chance, this.#wanted, { place, names, record: RECORD });
    const levels = this.#chance.of([0, 1, 1, 2]);
    return `@${this.#conditions.push(asker.condition(type, levels)) - 1}@`;
  }

  #steps(): string {
    const count = this.#chance.whole(this.#wantsCondition ? 2 : 1, 3);
    let isOfFile = true;
    let written = '$';
    let type = RECORD;
    for (let step = 1; step <= count; step += 1) {
      const isLast = step === count;
      const own = {
        name: this.#chance.of(this.#wanted === HIDDEN ? ITEM_NAMES : ['r', 'r', 'r', 'x', 'row']),
        type,
      };
      const levels = this.#chance.whole(1, 4);
      const others = this.#wantsCondition
        ? ['filter', 'filter', 'filter', 'map', 'flatMap']
        : ['filter', 'map', 'flatMap'];
      const kind = this.#chance.of(isLast ? ['map', 'map', 'map', 'flatMap'] : others);
      if (kind === 'filter') {
        written += `.filter(${this.#condition(type, isOfFile ? 'record' : 'step', [])})`;
        continue;
      }
      isOfFile = false;
      let body: Made;
      if (kind === 'map' || this.#chance.is(0.1)) {
        const open = this.#open(levels, [own]);
        body = open;
        type = open.type;
      } else {
        const open = this.#someList(levels, [own]);
        body = open;
        type = open.type.kind === 'list' ? open.type.of : open.type;
      }
      written += `${this.#chance.is(0.1) ? '\n ' : ''}.${kind}(${this.#arrow([own.name], body)})`;
    }
    return written;
  }

  #arrow(names: readonly string[], body: Made): string {
    const [first] = names;
    const isPlain = names.length === 1 && !this.#chance.is(0.1);
    const result = body.text.startsWith('{') ? `(${body.text})` : body.text;
    return `${isPlain ? first : `(${names.join(', ')})`} => ${result}`;
  }

  #way<T>(ways: readonly Way<T>[]): T {
    if (!this.#wantsCondition) return this.#chance.way(ways, this.#wanted);
    const asking = ways.filter(([, part]) => part !== null && ASKED.has(part));
    return this.#chance.is(0.4) && asking.length > 0
      ? this.#chance.way(asking, '')
      : this.#chance.way(ways, '');
  }

  /** A name for the function of a method. Now and then it hides another one. */
  #name(known: readonly Known[], isHiding = true): string {
    const taken = new Set(known.map(({ name: one }) => one));
    if (isHiding && this.#chance.is(0.04)) return this.#chance.of([...taken]);
    return this.#chance.of(ARROW_NAMES.filter((one) => !taken.has(one)));
  }

  /** All that the names lead to, without items of lists. */
  #paths(known: readonly Known[]): Path[] {
    const paths: Path[] = [];
    const follow = (path: Path): void => {
      paths.push(path);
      const { type, text: way } = path;
      if (type.kind === 'json') {
        paths.push({ ...path, text: `JSON.parse(${way})`, type: type.of });
      } else if (type.kind === 'entry') {
        paths.push(
          { ...path, text: `${way}[0]`, type: NAMES },
          { ...path, text: `${way}[1]`, type: type.of },
        );
      } else if (type.kind === 'object') {
        for (const [key, member] of Object.entries(type.members)) {
          // What can be missing is read with `?.`, or stands before `??`.
          const isSafe =
            path.isMaybe || member.isMaybe || this.#chance.is(this.#wanted === '?.' ? 0.5 : 0.05);
          const isWord = NAME.test(key) && !this.#chance.is(this.#wanted === '["a"]' ? 0.5 : 0.05);
          const dot = isSafe ? '?.' : '.';
          follow({
            text: isWord ? `${way}${dot}${key}` : `${way}${isSafe ? '?.' : ''}["${key}"]`,
            level: POSTFIX,
            type: member.type,
            isMaybe: path.isMaybe || member.isMaybe,
          });
        }
      }
    };
    known.forEach(({ name: one, type }, at) => {
      if (known.findLastIndex((other) => other.name === one) !== at) return;
      follow({ text: one, level: POSTFIX, type, isMaybe: false });
    });
    return paths;
  }

  /** A path to a value of a type. The shorter its text, the likelier. */
  #path(known: readonly Known[], isWanted: (path: Path) => boolean): Path | null {
    const paths = this.#paths(known).filter(isWanted);
    return paths.length === 0 ? null : this.#chance.of(paths);
  }

  /** A value of a type. It is always there. */
  #one(type: Type, levels: number, known: readonly Known[]): Made {
    const ways: Way<Made>[] = [[levels > 0 ? 1 : 6, null, () => this.#literal(type, known)]];
    const path = this.#path(known, (one) => fits(one.type, type) && !one.isMaybe);
    if (path) ways.push([levels > 0 ? 6 : 30, null, () => path]);
    if (levels > 0) {
      const less = levels - 1;
      ways.push(
        [2, '??', () => this.#else(type, less, known)],
        [1, '? :', () => this.#choice(type, less, known)],
      );
      switch (type.kind) {
        case 'whole':
        case 'number':
          ways.push(...this.#numbers(type, less, known));
          break;
        case 'text':
          ways.push(...this.#texts(less, known));
          break;
        case 'boolean':
          ways.push(...this.#tests(less, known));
          break;
        case 'list':
          ways.push(...this.#lists(type.of, less, known));
          break;
        case 'map':
          ways.push(...this.#maps(type.of, less, known));
          break;
        default:
          break;
      }
    }
    return this.#way(ways);
  }

  #literal(type: Type, known: readonly Known[]): Made {
    const inner = (one: Type) => this.#one(one, 0, known);
    switch (type.kind) {
      case 'whole':
        return made(this.#chance.of(['0', '1', '2', '3', '5', '10', '100', '1e3']));
      case 'number':
        return made(this.#chance.of(['0.5', '1.50', '0.1', '2', '10', '1e-7', '25E-1']));
      case 'boolean':
        return made(this.#chance.of(['true', 'false']));
      case 'null':
        return made('null');
      case 'text':
        return made(
          this.#chance.of(['""', '"a"', "'-'", '" "', '"é"', '"line"', "'it\\'s'", '"\\n"', '"\\u00e9\\t"']),
        );
      case 'digits':
        return made(this.#chance.of(['"12"', '"-0.5"', '" 1e-7 "']));
      case 'name':
        return made(this.#chance.of(['"new"', '"EU"', '"M"', '"ok"', '"x y"']));
      case 'json':
        return made(`JSON.stringify(${inner(type.of).text})`);
      case 'list':
        return made(
          `[${Array.from({ length: this.#chance.whole(0, 3) }, () => inner(type.of).text).join(', ')}]`,
        );
      case 'entry':
        return made(`[${inner(NAMES).text}, ${inner(type.of).text}]`);
      case 'map':
        return made(`{ok: ${inner(type.of).text}, "x y": ${inner(type.of).text}}`);
      case 'object':
        return made(
          `{${Object.entries(type.members)
            .map(([key, member]) => `${NAME.test(key) ? key : `"${key}"`}: ${inner(member.type).text}`)
            .join(', ')}}`,
        );
    }
  }

  /** A value that can be missing. */
  #maybe(type: Type, levels: number, known: readonly Known[]): Made {
    const less = Math.max(levels - 1, 0);
    const at = () => this.#one(WHOLE, 0, known).text;
    const ways: Way<Made>[] = [
      [
        1,
        '? :',
        () =>
          made(
            `${held(this.#one(BOOLEAN, less, known), LEVEL.else)} ? ${this.#one(type, less, known).text} : undefined`,
            LEVEL.value,
          ),
      ],
    ];
    const path = this.#path(known, (one) => fits(one.type, type) && one.isMaybe);
    if (path) ways.push([8, '?.', () => path]);
    const items = this.#listWith(type, less, known);
    ways.push(
      [1, 'list.at', () => made(`${items().text}.at(${this.#chance.of(['-1', '0', '1', '-2', at()])})`)],
      [1, 'list[0]', () => made(`${items().text}[${this.#chance.of(['0', '1', '2', at()])}]`)],
      [1, 'x.find', () => made(`${items().text}.find(${this.#asking(type, known)})`)],
    );
    if (type.kind === 'text') {
      const on = () => held(this.#one(TEXT, less, known), POSTFIX);
      ways.push(
        [1, 'text.at', () => made(`${on()}.at(${this.#chance.of(['-1', '0', '3'])})`)],
        [1, 'text[0]', () => made(`${on()}[${this.#chance.of(['0', '1', '4'])}]`)],
      );
    }
    // A member of an item that is not always found.
    const objects = this.#someObjects(known).filter(({ of }) =>
      Object.values(of.members).some((member) => fits(member.type, type) && !member.isMaybe),
    );
    if (objects.length > 0) {
      const { text: way, of } = this.#chance.of(objects);
      const keys = Object.entries(of.members).filter(([, one]) => fits(one.type, type) && !one.isMaybe);
      const [key] = this.#chance.of(keys);
      const member = NAME.test(key) ? `?.${key}` : `?.["${key}"]`;
      ways.push([2, 'x.find', () => made(`${way}.find(${this.#asking(of, known)})${member}`)]);
    }
    return this.#way(ways);
  }

  /** The lists of objects that the names lead to. */
  #someObjects(known: readonly Known[]): { text: string; of: Extract<Type, { kind: 'object' }> }[] {
    return this.#paths(known).flatMap(({ text: way, type, isMaybe }) =>
      type.kind === 'list' && type.of.kind === 'object' && !isMaybe ? [{ text: way, of: type.of }] : [],
    );
  }

  /** A list with items of a type, ready for a method. */
  #listWith(of: Type, levels: number, known: readonly Known[]): () => Made {
    return () => made(held(this.#one(listOf(of), levels, known), POSTFIX));
  }

  /** The condition of a method about items of a type. */
  #asking(of: Type, known: readonly Known[]): string {
    return this.#condition(of, 'method', known);
  }

  /** A function of an item, and now and then of its position. */
  #function(of: Type, known: readonly Known[], body: (inner: Known[]) => Made): string {
    const item = this.#name(known);
    const own: Known[] = [{ name: item, type: of }];
    const isTwo = this.#chance.is(this.#wanted === '(x, i) =>' ? 0.7 : 0.1);
    if (isTwo) own.push({ name: ['i', 'at', 'n'].find((one) => one !== item) ?? 'i', type: WHOLE });
    return this.#arrow(
      own.map((one) => one.name),
      body([...known, ...own]),
    );
  }

  #else(type: Type, levels: number, known: readonly Known[]): Made {
    const sides = [this.#maybe(type, levels, known)];
    if (this.#chance.is(0.1)) sides.push(this.#maybe(type, levels, known));
    sides.push(this.#one(type, levels, known));
    return made(sides.map((side) => held(side, LEVEL.equality)).join(' ?? '), LEVEL.else);
  }

  #choice(type: Type, levels: number, known: readonly Known[]): Made {
    const test = held(this.#one(BOOLEAN, levels, known), LEVEL.else);
    const [then, otherwise] = [this.#one(type, levels, known), this.#one(type, levels, known)];
    return made(`${test} ? ${then.text} : ${otherwise.text}`, LEVEL.value);
  }

  /** Two values with a sign between them. The right one holds together more strongly. */
  #pair(sign: string, left: Made, right: Made, level: number, isChain = true): Made {
    return made(`${held(left, isChain ? level : level + 1)} ${sign} ${held(right, level + 1)}`, level);
  }

  #numbers(type: Type, levels: number, known: readonly Known[]): Way<Made>[] {
    const one = (of: Type = type) => this.#one(of, levels, known);
    const list = (of: Type) => this.#listWith(of, levels, known)().text;
    const { sum, product } = LEVEL;
    const negative = () => {
      const inner = one();
      // `--` is another sign.
      return made(`-${inner.text.startsWith('-') ? `(${inner.text})` : held(inner, UNARY)}`, UNARY);
    };
    const add = (isWithPosition: boolean) => {
      const so = 'acc';
      const item = this.#name(known, false);
      const own: Known[] = [
        { name: so, type },
        { name: item, type },
      ];
      if (isWithPosition) own.push({ name: 'i', type: WHOLE });
      const inner = [...known, ...own];
      const body = this.#way<Made>([
        [3, null, () => made(`${so} + ${held(this.#one(type, levels, inner), LEVEL.product)}`, sum)],
        [1, 'Math.max', () => made(`Math.max(${so}, ${item})`)],
        [1, 'Math.min', () => made(`Math.min(${item}, ${so})`)],
        [isWithPosition ? 3 : 0, null, () => made(`${so} + ${item} * (i + 1)`, sum)],
      ]);
      return this.#arrow(
        own.map((each) => each.name),
        body,
      );
    };
    const isWithPosition = this.#wanted === '(a, x, i) =>' || this.#chance.is(0.15);
    const start = () => `${list(type)}.reduce(${add(isWithPosition)}, ${one().text})`;
    const ways: Way<Made>[] = [
      [2, '+', () => this.#pair('+', one(), one(), sum)],
      [2, '-', () => this.#pair('-', one(), one(), sum)],
      [2, '*', () => this.#pair('*', one(), one(), product)],
      [1, '%', () => this.#pair('%', one(), one(), product)],
      [1, '-x', negative],
      [1, 'Math.abs', () => made(`Math.abs(${one().text})`)],
      [1, 'Math.max', () => made(`Math.max(${one().text}, ${one().text})`)],
      [1, 'Math.min', () => made(`Math.min(${one().text}, ${one().text}, ${one().text})`)],
      [1, 'reduce(f, start)', () => made(start())],
      [this.#wanted === '(a, x, i) =>' ? 25 : 0, null, () => made(start())],
      [
        1,
        'reduce(f)',
        () =>
          made(
            `[${one().text}, ...${held(this.#one(listOf(type), levels, known), LEVEL.value)}].reduce(${add(isWithPosition)})`,
          ),
      ],
    ];
    if (type.kind === 'number') {
      ways.push(
        [2, '/', () => this.#pair('/', one(), one(), product)],
        [2, 'Number', () => made(`Number(${one(DIGITS).text})`)],
      );
    } else {
      const digits = () => one(NUMBERS).text;
      ways.push(
        [1, 'Math.floor', () => made(`Math.floor(${digits()})`)],
        [1, 'Math.ceil', () => made(`Math.ceil(${digits()})`)],
        [1, 'Math.round', () => made(`Math.round(${digits()})`)],
        [1, 'Math.trunc', () => made(`Math.trunc(${digits()})`)],
        [1, 'Number', () => made(`Number(${one(BOOLEAN).text})`)],
        [1, 'list.length', () => made(`${this.#someList(levels, known, true).text}.length`)],
        [1, 'text.length', () => made(`${held(one(TEXT), POSTFIX)}.length`)],
      );
    }
    return ways;
  }

  #texts(levels: number, known: readonly Known[]): Way<Made>[] {
    const one = (of: Type = TEXT) => this.#one(of, levels, known);
    const on = () => held(one(), POSTFIX);
    const short = () => this.#one(TEXT, 0, known).text;
    const plain = () => one(this.#chance.of([WHOLE, NUMBERS, BOOLEAN, NULL, TEXT]));
    const at = () => String(this.#chance.whole(-4, 6));
    const template = () => {
      const parts = Array.from({ length: this.#chance.whole(1, 3) }, () => `\${${plain().text}}`);
      return made(
        `\`${this.#chance.of(['', '#', '\\t'])}${parts.join(this.#chance.of([' ', '-', '\n', ': ']))}\``,
      );
    };
    const range = () => this.#chance.of([[], [at()], ['0', at()], [at(), at()]]).join(', ');
    return [
      [2, 'text +', () => this.#pair('+', one(), one(), LEVEL.sum)],
      [2, 'template', template],
      [1, 'String', () => made(`String(${plain().text})`)],
      [
        1,
        'list.join',
        () => {
          const items = this.#listWith(this.#chance.of([WHOLE, NUMBERS, TEXT, BOOLEAN]), levels, known)()
            .text;
          return made(`${items}.join(${this.#chance.of(['', '", "', '""', "'|'", short()])})`);
        },
      ],
      [1, 'text.toLowerCase', () => made(`${on()}.toLowerCase()`)],
      [1, 'text.toUpperCase', () => made(`${on()}.toUpperCase()`)],
      [1, 'text.trim', () => made(`${on()}.trim()`)],
      [1, 'text.slice', () => made(`${on()}.slice(${range()})`)],
      [1, 'text.replaceAll', () => made(`${on()}.replaceAll(${short()}, ${short()})`)],
      [
        1,
        'text.padStart',
        () => {
          const fill = this.#chance.of(['', ', "0"', `, ${short()}`]);
          return made(`${on()}.padStart(${this.#chance.whole(0, 24)}${fill})`);
        },
      ],
      [1, 'JSON.stringify', () => made(`JSON.stringify(${this.#open(levels, known).text})`)],
      [
        1,
        '||',
        () =>
          this.#pair('||', this.#chance.is(0.5) ? one() : this.#maybe(TEXT, levels, known), one(), LEVEL.or),
      ],
    ];
  }

  #tests(levels: number, known: readonly Known[]): Way<Made>[] {
    const one = (of: Type = BOOLEAN) => this.#one(of, levels, known);
    const { equality, relation } = LEVEL;
    const compare = (sign: string, of: Type) => () => this.#pair(sign, one(of), one(of), relation, false);
    const equal = (sign: string) => () => {
      const of = this.#chance.of([WHOLE, WHOLE, NUMBERS, TEXT, TEXT, BOOLEAN, NULL]);
      return this.#pair(sign, one(of), one(of), equality, false);
    };
    const something = () =>
      this.#chance.is(0.3) ? this.#maybe(TEXT, levels, known) : this.#open(levels, known);
    const kind = () => this.#chance.of([WHOLE, TEXT, NAMES]);
    const signs: Way<Made>[] = ['<', '<=', '>', '>='].flatMap((sign): Way<Made>[] => [
      [1, sign, compare(sign, this.#chance.of([WHOLE, NUMBERS]))],
      [0.5, `text ${sign}`, compare(sign, TEXT)],
    ]);
    return [
      ...signs,
      ...['==', '===', '!=', '!=='].map((sign): Way<Made> => [0.7, sign, equal(sign)]),
      [1, 'in', () => this.#in(levels, known)],
      [
        2,
        '!',
        () => {
          const inner = this.#chance.is(0.5) ? one() : something();
          return made(`${this.#chance.is(0.3) ? '!!' : '!'}${held(inner, UNARY)}`, UNARY);
        },
      ],
      [2, '&&', () => this.#pair('&&', one(), one(), LEVEL.and)],
      [2, '||', () => this.#pair('||', one(), one(), LEVEL.or)],
      [2, '/re/.test', () => made(`${this.#chance.of(PATTERNS)}.test(${one(TEXT).text})`)],
      [0.5, 'Array.isArray', () => made(`Array.isArray(${something().text})`)],
      [
        1,
        'list.includes',
        () => {
          const of = kind();
          return made(`${this.#listWith(of, levels, known)().text}.includes(${one(of).text})`);
        },
      ],
      ...['includes', 'startsWith', 'endsWith'].map(
        (method): Way<Made> => [
          1,
          `text.${method}`,
          () => made(`${held(one(TEXT), POSTFIX)}.${method}(${one(TEXT).text})`),
        ],
      ),
      ...['some', 'every'].map(
        (method): Way<Made> => [
          1,
          `x.${method}`,
          () => {
            const items = this.#someList(levels, known, true);
            const of = items.type.kind === 'list' ? items.type.of : NULL;
            return made(`${items.text}.${method}(${this.#asking(of, known)})`);
          },
        ],
      ),
    ];
  }

  #in(levels: number, known: readonly Known[]): Made {
    const objects = this.#paths(known).filter(
      ({ type, isMaybe }) => !isMaybe && (type.kind === 'map' || type.kind === 'object'),
    );
    const sought = this.#chance.of([...COUNT_NAMES, 'note', 'rank', 'extra', 'city', 'a', 'odd name']);
    const [left, right] = [
      this.#chance.is(0.8) ? made(`"${sought}"`) : this.#one(NAMES, levels, known),
      objects.length > 0 ? this.#chance.of(objects) : this.#one({ kind: 'map', of: WHOLE }, levels, known),
    ];
    return this.#pair('in', left, right, LEVEL.relation, false);
  }

  /** Lists with items of a type. */
  #lists(of: Type, levels: number, known: readonly Known[]): Way<Made>[] {
    const on = this.#listWith(of, levels, known);
    const one = () => this.#one(of, levels, known).text;
    const at = () => String(this.#chance.whole(-3, 4));
    /** The function that makes the items from those of another list. */
    const from = (method: string, body: (inner: Known[]) => Made) => {
      const items = this.#someList(levels, known, true);
      const type = items.type.kind === 'list' ? items.type.of : NULL;
      return made(`${items.text}.${method}(${this.#function(type, known, body)})`);
    };
    const range = () => this.#chance.of([[], [at()], ['0', at()], [at(), at()]]).join(', ');
    const spread = () => `...${this.#one(listOf(of), levels, known).text}`;
    const ways: Way<Made>[] = [
      [1, '[...x]', () => made(`[${this.#chance.of([`${spread()}, ${one()}`, `${one()}, ${spread()}`])}]`)],
      [2, 'x.filter', () => made(`${on().text}.filter(${this.#asking(of, known)})`)],
      [1, 'list.slice', () => made(`${on().text}.slice(${range()})`)],
      [
        1,
        'list.concat',
        () => made(`${on().text}.concat(${this.#chance.of([one(), `${one()}, ${on().text}`])})`),
      ],
      [3, 'x.map', () => from('map', (inner) => this.#one(of, levels, inner))],
      [
        1,
        'x.flatMap',
        () => from('flatMap', (inner) => this.#one(this.#chance.is(0.7) ? listOf(of) : of, levels, inner)),
      ],
    ];
    const text = () => held(this.#one(TEXT, levels, known), POSTFIX);
    if (of.kind === 'text') {
      ways.push([
        2,
        'text.split',
        () => made(`${text()}.split(${this.#chance.of(['""', '" "', '","', '"-"', '"\\n"'])})`),
      ]);
    }
    const objects = this.#paths(known).filter(
      ({ type, isMaybe }) => !isMaybe && (type.kind === 'map' || type.kind === 'object'),
    );
    if (objects.length > 0) {
      const source = this.#chance.of(objects);
      if (of.kind === 'text' || of.kind === 'name') {
        ways.push([1, 'Object.keys', () => made(`Object.keys(${source.text})`)]);
      }
      if (source.type.kind === 'map' && fits(source.type.of, of)) {
        ways.push([2, 'Object.values', () => made(`Object.values(${source.text})`)]);
      }
      if (of.kind === 'entry' && source.type.kind === 'map' && fits(source.type.of, of.of)) {
        ways.push([4, 'Object.entries', () => made(`Object.entries(${source.text})`)]);
      }
    }
    return ways;
  }

  /** Objects whose names are not known, with values of a type. */
  #maps(of: Type, levels: number, known: readonly Known[]): Way<Made>[] {
    const entry: Type = { kind: 'entry', of };
    const all = { kind: 'map', of } as const;
    return [
      [
        4,
        'Object.fromEntries',
        () => made(`Object.fromEntries(${this.#one(listOf(entry), levels, known).text})`),
      ],
      [
        1,
        '{...x}',
        () => made(`{...${this.#one(all, levels, known).text}, late: ${this.#one(of, levels, known).text}}`),
      ],
    ];
  }

  /** A list of any type, and that type. */
  #someList(levels: number, known: readonly Known[], isReceiver = false): Typed {
    const less = Math.max(levels - 1, 0);
    const listed = (type: Type, one: Made): Typed => ({
      text: isReceiver ? held(one, POSTFIX) : one.text,
      level: isReceiver ? POSTFIX : one.level,
      type,
    });
    const typed = (of: Type) => () => listed(listOf(of), this.#one(listOf(of), levels, known));
    const ways: Way<Typed>[] = [[1, null, typed(this.#chance.of([WHOLE, NUMBERS, TEXT, NAMES]))]];
    const path = this.#path(known, ({ type, isMaybe }) => type.kind === 'list' && !isMaybe);
    if (path) ways.push([4, null, () => path]);
    if (levels > 0) {
      ways.push(
        [1, 'Object.entries', typed({ kind: 'entry', of: WHOLE })],
        [
          3,
          'x.map',
          () => {
            const items = this.#someList(less, known, true);
            const of = items.type.kind === 'list' ? items.type.of : NULL;
            let type: Type = NULL;
            const body = this.#function(of, known, (inner) => {
              const open = this.#open(less, inner);
              type = open.type;
              return open;
            });
            return listed(listOf(type), made(`${items.text}.map(${body})`));
          },
        ],
      );
    }
    return this.#way(ways);
  }

  /** A value of any type, and that type. */
  #open(levels: number, known: readonly Known[]): Typed {
    const less = Math.max(levels - 1, 0);
    const simple = (type: Type) => () => ({ ...this.#one(type, levels, known), type });
    const ways: Way<Typed>[] = [
      [1, null, simple(WHOLE)],
      [1, null, simple(NUMBERS)],
      [1.5, null, simple(TEXT)],
      [0.7, null, simple(BOOLEAN)],
      [0.1, null, simple(NULL)],
    ];
    if (levels > 0) {
      ways.push(
        [6, null, () => this.#record(less, known)],
        [2, '{...x}', () => this.#record(less, known, true)],
        [2, '{x}', () => this.#record(less, known)],
        [2, null, () => this.#someList(less, known)],
        [0.7, 'Object.fromEntries', simple({ kind: 'map', of: this.#chance.of([WHOLE, TEXT]) })],
        [
          0.5,
          'JSON.parse',
          () => {
            const open = this.#open(less, known);
            return { text: `JSON.parse(JSON.stringify(${open.text}))`, level: POSTFIX, type: open.type };
          },
        ],
      );
    }
    return this.#way(ways);
  }

  /** An object with names of its own. */
  #record(levels: number, known: readonly Known[], isSpread = false): Typed {
    const members: Members = {};
    const parts: string[] = [];
    const source = isSpread
      ? this.#path(known, ({ type, text: way }) => type.kind === 'object' && way.length > 1)
      : null;
    if (source?.type.kind === 'object') {
      parts.push(`...${source.text}`);
      for (const [key, member] of Object.entries(source.type.members)) {
        members[key] = { type: member.type, isMaybe: member.isMaybe || source.isMaybe };
      }
    }
    // Names of functions, the step apart: its value is the whole record.
    const short = known
      .slice(1)
      .filter(({ name: one }, at) => known.findLastIndex((other) => other.name === one) === at + 1);
    if (short.length > 0 && this.#chance.is(this.#wanted === '{x}' ? 0.9 : 0.15)) {
      const { name: one, type } = this.#chance.of(short);
      parts.push(one);
      members[one] = { type, isMaybe: false };
    }
    const count = this.#chance.whole(1, 3);
    while (parts.length < count || parts.length === 0) {
      const key = this.#chance.of(MEMBER_NAMES);
      const isMaybe = this.#chance.is(0.2);
      const type = this.#chance.of([WHOLE, NUMBERS, TEXT, BOOLEAN]);
      const value = isMaybe ? { ...this.#maybe(type, levels, known), type } : this.#open(levels, known);
      parts.push(`${NAME.test(key) ? key : `"${key}"`}: ${value.text}`);
      members[key] = { type: value.type, isMaybe };
    }
    return { text: `{${parts.join(', ')}}`, level: POSTFIX, type: { kind: 'object', members } };
  }
}

/** The same seed gives the same queries. Each runs in the engine without an error. */
export function generateCases(seed: number, count: number, records: readonly string[]): GeneratedCase[] {
  const cases = new Map<string, GeneratedCase>();
  const uses = new Map(PARTS.map((part) => [part, 0]));
  const take = ({ query, js }: BothTexts, { outputs, used }: Checked) => {
    const expect = js === query ? runInEngine(js, records) : runWithConditions(js, records);
    // Otherwise the check has looked at something else than what Node runs.
    if (expect !== outputs) throw new Error(`the check and the engine do not agree on ${query}`);
    cases.set(query, { query, js, expect });
    for (const part of used) uses.set(part, (uses.get(part) ?? 0) + 1);
  };
  for (const both of byHand.slice(0, count)) {
    const difference = differenceOf(both.js, records);
    if (difference !== null) throw new Error(`${both.query}: ${difference}`);
    take(both, check(both.js, records));
  }
  const chance = new Chance(seed);
  while (cases.size < count) {
    const least = Math.min(...PARTS.map((part) => uses.get(part) ?? 0));
    const part = PARTS.find((one) => uses.get(one) === least) ?? '';
    const [both, checked] = random(chance, part, records, cases);
    take(both, checked);
  }
  return [...cases.values()];
}

/** These say the same of every record. */
const SAME_FOR_ALL = new Set(['c $valid', 'c $key']);

/** A random query in which a part of the language is worked out. */
function random(
  chance: Chance,
  part: string,
  records: readonly string[],
  others: ReadonlyMap<string, unknown>,
): [BothTexts, Checked] {
  for (let attempt = 0; attempt < 20_000; attempt += 1) {
    const both = new Writer(chance, part).query();
    if (both.query.length > 400 || others.has(both.query)) continue;
    let checked: Checked;
    try {
      // Most have not the part. A few records tell that soon.
      if (!check(both.js, records.slice(0, 5)).used.has(part)) continue;
      checked = check(both.js, records);
    } catch (error) {
      if (error instanceof Difference) continue;
      throw error;
    }
    const { outputs, used } = checked;
    const isTelling = new Set(outputs.split('\n')).size > 2 && outputs.length <= 6_000;
    // A condition that keeps everything, or nothing, says little.
    const isOneSided = used.has('c true') !== used.has('c false') && !SAME_FOR_ALL.has(part);
    if (used.has(part) && isTelling && !isOneSided) return [both, checked];
  }
  throw new Error(`no query with ${part} was found`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const records = generateRecords(SEED);
  writeFileSync(GENERATED, fileOf(records, generateCases(SEED, 400, records)));
}
