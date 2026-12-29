// Conditions for the generated queries, as trees with two writers: one writes the condition that
// stands in the query, the other one the JavaScript that Node runs in its place. Neither reads
// what the other has written.
import type { Chance, Known, Type } from './generate.ts';
import type { Step } from './helpers.ts';

type Function = 'len' | 'type' | 'lower' | 'upper' | 'number' | 'text' | 'json';
type Meta = 'line' | 'bytes' | 'raw' | 'valid' | 'key' | 'index' | 'name';
/** Where a path begins. */
type From = 'item' | 'record' | { name: string } | { json: Operand };

export type Operand =
  /** `raw`: as a number is typed. `quote`: that of a text. */
  | { is: 'literal'; value: string | number | boolean | null; raw?: string; quote?: "'" }
  | { is: 'date'; text: string }
  | { is: 'path'; from: From; steps: Step[] }
  | { is: 'meta'; name: Meta }
  | { is: 'function'; name: Function; value: Operand }
  | { is: 'count'; items: Operand; test: Test }
  | { is: 'sum'; items: Operand; value: Operand }
  | { is: 'sign'; sign: '+' | '-' | '*' | '/' | '%'; left: Operand; right: Operand }
  | { is: 'minus'; value: Operand }
  | { is: 'test'; test: Test };

export type Test =
  | { is: 'or' | 'and'; tests: Test[] }
  | { is: 'not'; test: Test }
  | { is: 'compare'; op: string; left: Operand; right: Operand }
  | { is: 'in' | 'not in'; left: Operand; list: Extract<Operand, { is: 'literal' | 'date' }>[] }
  | { is: 'is' | 'is not'; left: Operand; kind: string }
  | { is: 'word'; op: string; left: Operand; right: Operand }
  | { is: 'matches'; left: Operand; pattern: string }
  | { is: 'exists' | 'missing'; path: Operand }
  | { is: 'any' | 'all'; items: Operand; test: Test }
  | { is: 'alone'; value: Operand }
  /** A text alone, or a pattern with its slashes. */
  | { is: 'search'; text: string }
  | { is: 'search'; pattern: string };

/** A condition and its place in a query. */
export interface Asked {
  test: Test;
  /** `record`: the step of a query that looks at the record of the file. */
  place: 'record' | 'step' | 'method';
  /** The names of the functions around it. */
  names: readonly string[];
}

// --------------------------------------------------------------- the condition

const WORD = /^[\p{L}_][\p{L}\p{N}_]*$/u;
/** Words that are no names without a dot before them. */
const KEPT = new Set(
  'and or not in is contains icontains startswith endswith matches true false null'.split(' '),
);

const quoted = (value: string, quote?: "'"): string => {
  const inner = JSON.stringify(value);
  return quote ? `'${inner.slice(1, -1).replaceAll('\\"', '"').replaceAll("'", "\\'")}'` : inner;
};

function segments(steps: readonly Step[]): string {
  return steps
    .map((step) => {
      if (typeof step === 'number') return `[${step}]`;
      if (step === '[*]') return step;
      return WORD.test(step) ? `.${step}` : `.${quoted(step)}`;
    })
    .join('');
}

const LEVELS = { or: 1, and: 2, not: 3, test: 4, sum: 5, product: 6, minus: 7, value: 8 } as const;
const levelOf = (one: Test | Operand): number => {
  if (one.is === 'or' || one.is === 'and' || one.is === 'not') return LEVELS[one.is];
  if (['compare', 'in', 'not in', 'is', 'is not', 'word', 'matches'].includes(one.is)) return LEVELS.test;
  if (one.is === 'sign') return ['+', '-'].includes(one.sign) ? LEVELS.sum : LEVELS.product;
  return one.is === 'minus' ? LEVELS.minus : LEVELS.value;
};

/** The condition as it stands in a query. */
export function conditionOf({ test, names }: Asked): string {
  const inner = (one: Test | Operand, least: number): string =>
    levelOf(one) < least ? `(${write(one)})` : write(one);
  const operand = (one: Operand) => inner(one, LEVELS.sum);
  const write = (one: Test | Operand): string => {
    switch (one.is) {
      case 'or':
        return one.tests.map((each) => inner(each, LEVELS.and)).join(' or ');
      case 'and':
        return one.tests.map((each) => inner(each, LEVELS.not)).join(' and ');
      case 'not':
        return `not ${inner(one.test, LEVELS.not)}`;
      case 'compare':
      case 'word':
        return `${operand(one.left)} ${one.op} ${operand(one.right)}`;
      case 'in':
      case 'not in':
        return `${operand(one.left)} ${one.is} [${one.list.map(write).join(', ')}]`;
      case 'is':
      case 'is not':
        return `${operand(one.left)} ${one.is} ${one.kind}`;
      case 'matches':
        return `${operand(one.left)} matches ${one.pattern}`;
      case 'exists':
      case 'missing':
        return `${one.is}(${write(one.path)})`;
      case 'any':
      case 'all':
      case 'count':
        return `${one.is}(${operand(one.items)}, ${write(one.test)})`;
      case 'sum':
        return `sum(${operand(one.items)}, ${operand(one.value)})`;
      case 'alone':
        return operand(one.value);
      case 'search':
        return 'text' in one ? quoted(one.text) : one.pattern;
      case 'literal':
        return typeof one.value === 'string' ? quoted(one.value, one.quote) : (one.raw ?? String(one.value));
      case 'date':
        return one.text;
      case 'meta':
        return `$${one.name}`;
      case 'function':
        return `${one.name}(${operand(one.value)})`;
      case 'sign': {
        const level = levelOf(one);
        return `${inner(one.left, level)} ${one.sign} ${inner(one.right, level + 1)}`;
      }
      case 'minus':
        return `-${inner(one.value, LEVELS.minus)}`;
      case 'test':
        return `(${write(one.test)})`;
      case 'path':
        return path(one);
    }
  };
  const path = ({ from, steps }: Extract<Operand, { is: 'path' }>): string => {
    if (from === 'record') return `$record${segments(steps)}`;
    if (typeof from === 'object' && 'name' in from) return from.name + segments(steps);
    if (typeof from === 'object') return `json(${operand(from.json)})${segments(steps)}`;
    const [first] = steps;
    if (first === undefined) return '.';
    const text = segments(steps);
    if (typeof first === 'number' || first === '[*]') return `.${text}`;
    // The dot at the start says that no name around the condition is meant.
    const isPlain = WORD.test(first) && !KEPT.has(first.toLowerCase()) && !names.includes(first);
    return isPlain ? text.slice(1) : text;
  };
  return write(test);
}

// -------------------------------------------------------------- the JavaScript

/** The beginning of each function that stands for a condition. No query has a name with a `$`. */
export const JS_START = '($v, $i) => C.says(';

/** The function that Node calls in place of the condition. `C` has the functions of `helpers`. */
export function functionOf({ test, place, names }: Asked): string {
  const js = JSON.stringify;
  const testIn =
    (isInItems: boolean) =>
    (one: Test): string => {
      const again = testIn(isInItems);
      const of = operandIn(isInItems);
      switch (one.is) {
        case 'or':
        case 'and':
          return `C.${one.is}(${one.tests.map((each) => `() => ${again(each)}`).join(', ')})`;
        case 'not':
          return `C.not(${again(one.test)})`;
        case 'compare':
        case 'word':
          return `C.${one.is}(${js(one.op)}, ${of(one.left)}, ${of(one.right)})`;
        case 'in':
        case 'not in':
          return `C.${one.is === 'in' ? 'isIn' : 'isNotIn'}(${of(one.left)}, [${one.list.map(of).join(', ')}])`;
        case 'is':
        case 'is not':
          return `C.${one.is === 'is' ? 'is' : 'isNot'}(${of(one.left)}, ${js(one.kind)})`;
        case 'matches':
          return `C.matches(${of(one.left)}, ${one.pattern})`;
        case 'exists':
        case 'missing':
          return `C.${one.is}(${of(one.path)})`;
        case 'any':
        case 'all':
          return overItems(one.is, of(one.items), testIn(true)(one.test));
        case 'alone':
          return `C.yes(${of(one.value)})`;
        case 'search': {
          const wanted = 'text' in one ? js(one.text) : one.pattern;
          return place === 'record' && !isInItems ? `C.inRecord(${wanted})` : `C.inItem($v, ${wanted})`;
        }
      }
    };
  const overItems = (name: string, items: string, body: string) =>
    `C.${name}(${items}, ($v, $i, $n) => ${body})`;
  const operandIn =
    (isInItems: boolean) =>
    (one: Operand): string => {
      const again = operandIn(isInItems);
      switch (one.is) {
        case 'literal':
          return js(one.value);
        case 'date':
          return `C.date(${js(one.text)})`;
        case 'meta':
          if (one.name === 'index') return isInItems ? 'C.index($i)' : 'C.place($i)';
          return one.name === 'name' ? `C.name(${isInItems ? '$n' : 'undefined'})` : `C.${one.name}()`;
        case 'function':
          return `C.${one.name}(${again(one.value)})`;
        case 'count':
          return overItems('count', again(one.items), testIn(true)(one.test));
        case 'sum':
          return overItems('sum', again(one.items), operandIn(true)(one.value));
        case 'sign':
          return `C.calculate(${js(one.sign)}, ${again(one.left)}, ${again(one.right)})`;
        case 'minus':
          return `C.minus(${again(one.value)})`;
        case 'test':
          return testIn(isInItems)(one.test);
        case 'path': {
          const { from, steps } = one;
          if (from === 'record') return `C.record(${js(steps)})`;
          if (from === 'item') {
            const isHidden = names.some((name) => name === steps[0]);
            return `C.${isHidden ? 'hidden' : 'item'}($v, ${js(steps)})`;
          }
          if ('name' in from) return `C.named(${from.name}, ${js(steps)})`;
          return `C.inJson(C.json(${again(from.json)}), ${js(steps)})`;
        }
      }
    };
  return `${JS_START}(($v) => ${testIn(false)(test)})(C.look($v)))`;
}

// ----------------------------------------------------------- random conditions

/** The parts of conditions that Node can judge, by the names that `helpers` notes. */
export const CONDITION_PARTS: readonly string[] = [
  ...['==', '!=', '<', '<=', '>', '>=', 'in', 'not in', 'is', 'is not', 'contains', 'icontains'],
  ...[
    'startswith',
    'endswith',
    'matches',
    'and',
    'or',
    'not',
    'a value alone',
    '"text"',
    '"text" in an item',
  ],
  ...['/pattern/', 'exists', 'missing', 'len', 'type', 'lower', 'upper', 'any', 'all', 'count', 'sum'],
  ...['number', 'text', 'json', 'json().a', '+', '-', '*', '/', '%', '-x', 'date', '[*]', '[-1]', '.[0]'],
  ...['r.a', '.r', '$record', '$index', '$index of a method', '$name', '$line', '$bytes', '$raw', '$valid'],
  ...['$key', 'items of an object', 'no number', 'missing side'],
].map((part) => `c ${part}`);

/** A path to a value whose type is known. */
interface Way {
  operand: Operand;
  type: Type;
  /** With `[*]` in it. */
  isFan: boolean;
}

interface Scope {
  item: Type;
  /** In one of the four functions. */
  isInItems: boolean;
  /** The item is a member of an object. */
  isMember: boolean;
}

type Choice<T> = [weight: number, part: string | null, make: () => T];

const TEXTS: Record<string, readonly string[]> = {
  name: ['new', 'urgent', 'EU', 'M', 'ok', 'L'],
  text: ['heron', 'otter', 'Oslo', 'a', 'e', 'AB', '-', '', '/2.', 'Köln', "it's", 'line one\nline two'],
  digits: ['42', '+8', '0.25', '1e3'],
  json: ['{"a":3', 'otter'],
};
const PATTERNS = [
  '/^a/i',
  '/[a-f]+/',
  '/\\d{2,}/',
  '/o$/',
  '/line|tab/',
  '/^(?:AB|CD)-\\d+$/',
  '/T0[0-9]:/',
  '/e|é/',
];
const MEMBERS = ['ok', 'fail', 'retry', 'late', 'qty', 'level', 'city'];
const KINDS =
  'string number integer boolean null array object date-time date int numeric json empty unique'.split(' ');

const literal = (
  value: string | number | boolean | null,
  raw?: string,
): Extract<Operand, { is: 'literal' }> => ({
  is: 'literal',
  value,
  ...(raw !== undefined && { raw }),
});

/** Makes random conditions. Most of them fit the types of what they look at, and some do not. */
export class Asker {
  readonly #chance: Chance;
  readonly #wanted: string;
  readonly #record: Type;
  readonly #place: Asked['place'];
  readonly #names: readonly Known[];

  /** @param wanted  the part that the condition is made for */
  constructor(
    chance: Chance,
    wanted: string,
    { place, names, record }: { place: Asked['place']; names: readonly Known[]; record: Type },
  ) {
    this.#chance = chance;
    this.#wanted = wanted;
    this.#record = record;
    this.#place = place;
    // An inner name hides an outer one.
    this.#names = names.filter(
      ({ name }, at) => names.findLastIndex((other) => other.name === name) === at && !KEPT.has(name),
    );
  }

  condition(item: Type, levels: number): Asked {
    const test = this.#test({ item, isInItems: false, isMember: false }, levels);
    return { test, place: this.#place, names: this.#names.map(({ name }) => name) };
  }

  #way<T>(choices: readonly Choice<T>[]): T {
    return this.#chance.way(
      choices.map(([weight, part, make]) => [weight, part === null ? null : `c ${part}`, make]),
      this.#wanted,
    );
  }

  #wants(...parts: string[]): boolean {
    return parts.some((part) => `c ${part}` === this.#wanted);
  }

  // ------------------------------------------------------------------ paths

  /** The values that a type tells below an operand. */
  *#below(from: From, type: Type, steps: Step[] = [], isFan = false): Generator<Way> {
    yield { operand: { is: 'path', from, steps }, type, isFan };
    const follow = (step: Step, of: Type) => this.#below(from, of, [...steps, step], isFan || step === '[*]');
    if (type.kind === 'object') {
      for (const [name, member] of Object.entries(type.members)) yield* follow(name, member.type);
    } else if (type.kind === 'map') {
      yield* follow(this.#chance.of(MEMBERS), type.of);
    } else if (type.kind === 'list') {
      yield* follow(this.#chance.of(this.#wants('[-1]') ? [-1] : [0, 1, -1]), type.of);
      if (this.#chance.is(this.#wants('[*]') ? 1 : 0.3)) yield* follow('[*]', type.of);
    } else if (type.kind === 'entry') {
      yield* follow(0, { kind: 'name' });
      yield* follow(1, type.of);
    }
  }

  /** A value that fits, or nothing. */
  #path(scope: Scope, fits: (way: Way) => boolean): Way | null {
    const hidden = this.#names.find(
      ({ name }) => scope.item.kind === 'object' && Object.hasOwn(scope.item.members, name),
    );
    const groups: Choice<From>[] = [
      [6, '.[0]', () => 'item'],
      [this.#place === 'record' && !scope.isInItems ? 0.2 : 1.5, '$record', () => 'record'],
      ...this.#names.map(({ name }): Choice<From> => [2, 'r.a', () => ({ name })]),
    ];
    const from = hidden && this.#wants('.r') ? 'item' : this.#way(groups);
    let ways: Way[];
    if (from === 'item') ways = [...this.#below(from, scope.item)];
    else if (from === 'record') ways = [...this.#below(from, this.#record)];
    else ways = [...this.#below(from, this.#typeOf(from))];
    // The JSON inside of a text.
    for (const { operand, type, isFan } of [...ways]) {
      if (type.kind !== 'json') continue;
      for (const way of this.#below({ json: operand }, type.of))
        ways.push({ ...way, isFan: isFan || way.isFan });
    }
    const isWanted = ({ operand, isFan }: Way): boolean => {
      if (operand.is !== 'path') return false;
      const { from: start, steps } = operand;
      const [first] = steps;
      if (this.#wants('json().a')) return typeof start === 'object' && 'json' in start && steps.length > 0;
      if (this.#wants('.[0]')) return start === 'item' && (typeof first === 'number' || first === '[*]');
      if (this.#wants('.r')) return start === 'item' && first === hidden?.name;
      if (this.#wants('[*]')) return isFan;
      return this.#wants('[-1]') && steps.includes(-1);
    };
    const fitting = ways.filter(fits);
    const wanted = fitting.filter(isWanted);
    if (fitting.length === 0) return null;
    return this.#chance.of(wanted.length > 0 && this.#chance.is(0.8) ? wanted : fitting);
  }

  #typeOf(from: From): Type {
    const name = typeof from === 'object' && 'name' in from ? from.name : '';
    return this.#names.find((known) => known.name === name)?.type ?? { kind: 'null' };
  }

  /** Any path, now and then one that leads to nothing. */
  #anyPath(scope: Scope): Way {
    const way = this.#path(scope, () => true) as Way;
    if (way.operand.is !== 'path' || !this.#chance.is(this.#wants('missing side', 'missing') ? 0.6 : 0.12))
      return way;
    const { from, steps } = way.operand;
    return { ...way, operand: { is: 'path', from, steps: [...steps, 'none'] }, type: { kind: 'null' } };
  }

  // --------------------------------------------------------------- operands

  #literalOf(kind: Type['kind']): Extract<Operand, { is: 'literal' }> {
    const { value, raw } = this.#chance.of([
      ...[0, 1, 2, 3, 5, 10, 20].map((value) => ({ value, raw: String(value) })),
      ...['0.5', '1.50', '100.0', '1e2', '007'].map((raw) => ({ value: Number(raw), raw })),
    ]);
    if (kind === 'whole' || kind === 'number') return literal(value, raw);
    if (kind === 'boolean') return literal(this.#chance.is(0.5));
    const texts = TEXTS[kind];
    if (!texts) return literal(null);
    const made = literal(this.#chance.of(texts));
    return this.#chance.is(0.2) ? { ...made, quote: "'" } : made;
  }

  /** A value that is a number most of the time. */
  #number(scope: Scope, levels: number): Operand {
    const less = levels - 1;
    const one = () => this.#number(scope, less);
    const isNumber = ({ type }: Way) => type.kind === 'whole' || type.kind === 'number';
    const path = this.#path(scope, isNumber);
    const choices: Choice<Operand>[] = [
      [1, null, () => this.#literalOf('number')],
      [path ? 6 : 0, null, () => path?.operand as Operand],
      [0.4, '$line', () => ({ is: 'meta', name: 'line' })],
      [0.4, '$bytes', () => ({ is: 'meta', name: 'bytes' })],
    ];
    if (scope.isInItems) choices.push([1, '$index', () => ({ is: 'meta', name: 'index' })]);
    else if (this.#place === 'method') {
      choices.push([1, '$index of a method', () => ({ is: 'meta', name: 'index' })]);
    }
    if (levels > 0) {
      const sign = (which: '+' | '-' | '*' | '/' | '%'): Choice<Operand> => [
        0.7,
        which,
        () => ({ is: 'sign', sign: which, left: one(), right: one() }),
      ];
      choices.push(
        ...(['+', '-', '*', '/', '%'] as const).map(sign),
        [0.4, '-x', () => ({ is: 'minus', value: one() })],
        [
          this.#wants('no number') ? 8 : 0.1,
          'no number',
          () => ({ is: 'sign', sign: '/', left: one(), right: this.#anyPath(scope).operand }),
        ],
        [1, 'len', () => ({ is: 'function', name: 'len', value: this.#sized(scope) })],
        [1, 'number', () => ({ is: 'function', name: 'number', value: this.#digits(scope) })],
        [
          1,
          'count',
          () => this.#overItems(scope, less, (items, inner) => ({ is: 'count', items, test: inner() })),
        ],
        [1, 'sum', () => this.#sum(scope, less)],
      );
    }
    return this.#way(choices);
  }

  #sum(scope: Scope, levels: number): Operand {
    const { operand, inner } = this.#items(scope);
    const less = Math.max(levels, 0);
    return { is: 'sum', items: operand, value: this.#number(inner, less) };
  }

  /** A text or a list, for `len`. */
  #sized(scope: Scope): Operand {
    const way = this.#path(scope, ({ type }) =>
      ['text', 'name', 'list', 'map', 'object'].includes(type.kind),
    );
    return (way ?? this.#anyPath(scope)).operand;
  }

  #digits(scope: Scope): Operand {
    const way = this.#path(scope, ({ type }) => type.kind === 'digits' || type.kind === 'boolean');
    return (way ?? this.#anyPath(scope)).operand;
  }

  #text(scope: Scope, levels: number): Operand {
    const isText = ({ type }: Way) => ['text', 'name', 'digits', 'json'].includes(type.kind);
    const path = this.#path(scope, isText);
    const choices: Choice<Operand>[] = [
      [1, null, () => this.#literalOf('text')],
      [path ? 6 : 0, null, () => path?.operand as Operand],
      [0.3, '$raw', () => ({ is: 'meta', name: 'raw' })],
      [0.1, '$key', () => ({ is: 'meta', name: 'key' })],
    ];
    if (scope.isMember) choices.push([3, '$name', () => ({ is: 'meta', name: 'name' })]);
    if (levels > 0) {
      const of = (name: Function, value: () => Operand): Operand => ({
        is: 'function',
        name,
        value: value(),
      });
      choices.push(
        [0.6, 'lower', () => of('lower', () => this.#text(scope, levels - 1))],
        [0.6, 'upper', () => of('upper', () => this.#text(scope, levels - 1))],
        [1, 'text', () => of('text', () => this.#anyPath(scope).operand)],
        [0.5, 'type', () => of('type', () => this.#anyPath(scope).operand)],
      );
    }
    return this.#way(choices);
  }

  /** What the four functions go over, and what stands behind their comma. */
  #items(scope: Scope): { operand: Operand; inner: Scope } {
    const wantsMembers = this.#wants('$name', 'items of an object');
    const isItems = ({ type }: Way) =>
      wantsMembers ? type.kind === 'map' || type.kind === 'object' : ['list', 'map'].includes(type.kind);
    const way =
      this.#path(scope, isItems) ??
      ([...this.#below('record', this.#record)].find((one) => isItems(one) && !one.isFan) as Way);
    const { operand, type, isFan } = way;
    if (isFan) return { operand, inner: { item: type, isInItems: true, isMember: false } };
    const isMember = type.kind === 'map' || type.kind === 'object';
    const members = type.kind === 'object' ? Object.values(type.members).map((member) => member.type) : [];
    const item = 'of' in type ? type.of : (this.#chance.of(members.length > 0 ? members : [type]) as Type);
    return { operand, inner: { item, isInItems: true, isMember } };
  }

  #overItems<T>(scope: Scope, levels: number, make: (items: Operand, test: () => Test) => T): T {
    const { operand, inner } = this.#items(scope);
    return make(operand, () => this.#test(inner, Math.max(levels, 0)));
  }

  // ------------------------------------------------------------------ tests

  #compare(scope: Scope, levels: number, op: string): Test {
    const isOrder = !['==', '!='].includes(op);
    // The two sides are of two types now and then, or one of them is missing.
    if (this.#chance.is(this.#wants('missing side') ? 0.7 : 0.12)) {
      return { is: 'compare', op, left: this.#anyPath(scope).operand, right: this.#anyPath(scope).operand };
    }
    if (isOrder || this.#chance.is(0.5)) {
      if (this.#chance.is(isOrder ? 0.8 : 1)) {
        return {
          is: 'compare',
          op,
          left: this.#number(scope, levels),
          right: this.#number(scope, levels - 1),
        };
      }
      return { is: 'compare', op, left: this.#text(scope, levels), right: this.#text(scope, 0) };
    }
    const { operand, type } = this.#anyPath(scope);
    return { is: 'compare', op, left: operand, right: this.#literalOf(type.kind) };
  }

  #date(scope: Scope): Test {
    const way = this.#path(scope, ({ type }) => type.kind === 'text') ?? this.#anyPath(scope);
    const month = String(this.#chance.whole(1, 12)).padStart(2, '0');
    const text = `2026-${month}-15${this.#chance.of(['', '', 'T08:30', 'T08:30:00Z', 'T09:30:00.5+01:00'])}`;
    const op = this.#chance.of(['<', '>=', '==', '!=']);
    const ts: Operand = { is: 'path', from: 'record', steps: ['ts'] };
    const left = this.#chance.is(0.8) ? ts : way.operand;
    return { is: 'compare', op, left, right: { is: 'date', text } };
  }

  #list(kind: Type['kind']): Extract<Operand, { is: 'literal' }>[] {
    return Array.from({ length: this.#chance.whole(0, 4) }, (_, at) =>
      at === 1 && kind === 'whole' ? literal(-this.#chance.whole(1, 9)) : this.#literalOf(kind),
    );
  }

  /** A test on "no number" now and then, for all operators. */
  #any(scope: Scope, levels: number): Operand {
    if (levels > 0 && this.#wants('no number') && this.#chance.is(0.6)) return this.#number(scope, levels);
    return this.#chance.is(0.8) ? this.#anyPath(scope).operand : this.#number(scope, levels);
  }

  #test(scope: Scope, levels: number): Test {
    const less = levels - 1;
    const word = (op: string): Choice<Test> => [
      0.5,
      op,
      () => {
        const list = op === 'contains' ? this.#path(scope, ({ type }) => type.kind === 'list') : null;
        if (list?.type.kind !== 'list' || this.#chance.is(0.5)) {
          return { is: 'word', op, left: this.#text(scope, levels), right: this.#text(scope, 0) };
        }
        return { is: 'word', op, left: list.operand, right: this.#literalOf(list.type.of.kind) };
      },
    ];
    const membership = (is: 'in' | 'not in'): Choice<Test> => [
      0.5,
      is,
      () => {
        const { operand, type } = this.#anyPath(scope);
        if (this.#wants('$name') && scope.isMember) {
          return { is, left: { is: 'meta', name: 'name' }, list: [literal('ok'), literal('late')] };
        }
        return { is, left: operand, list: this.#list(type.kind) };
      },
    ];
    const kind = (is: 'is' | 'is not'): Choice<Test> => [
      0.5,
      is,
      () => ({ is, left: this.#any(scope, levels), kind: this.#chance.of(KINDS) }),
    ];
    const there = (is: 'exists' | 'missing'): Choice<Test> => [
      0.5,
      is,
      () => ({ is, path: this.#anyPath(scope).operand }),
    ];
    const isInRecord = this.#place === 'record' && !scope.isInItems;
    const needle = () => this.#chance.of(['urgent', 'otter', '"qty":2', '"ok"', 'Oslo', 'e', '-7', ':[]']);
    const choices: Choice<Test>[] = [
      ...['==', '!=', '<', '<=', '>', '>='].map(
        (op): Choice<Test> => [1, op, () => this.#compare(scope, levels, op)],
      ),
      ...['contains', 'icontains', 'startswith', 'endswith'].map(word),
      ...(['in', 'not in'] as const).map(membership),
      ...(['is', 'is not'] as const).map(kind),
      ...(['exists', 'missing'] as const).map(there),
      [0.5, 'date', () => this.#date(scope)],
      [
        0.5,
        'matches',
        () => ({ is: 'matches', left: this.#text(scope, levels), pattern: this.#chance.of(PATTERNS) }),
      ],
      [0.7, 'a value alone', () => ({ is: 'alone', value: this.#any(scope, levels) })],
      [0.4, isInRecord ? '"text"' : '"text" in an item', () => ({ is: 'search', text: needle() })],
      [0.3, '/pattern/', () => ({ is: 'search', pattern: this.#chance.of(PATTERNS) })],
      [0.1, '$valid', () => ({ is: 'alone', value: { is: 'meta', name: 'valid' } })],
      [
        this.#wants('json') ? 1 : 0.2,
        'json',
        () => ({
          is: 'is',
          left: { is: 'function', name: 'json', value: this.#jsonIn(scope) },
          kind: 'object',
        }),
      ],
    ];
    if (levels > 0) {
      const both = (is: 'and' | 'or'): Choice<Test> => [
        1,
        is,
        () => ({
          is,
          tests: Array.from({ length: this.#chance.is(0.8) ? 2 : 3 }, () => this.#test(scope, less)),
        }),
      ];
      const over = (is: 'any' | 'all'): Choice<Test> => [
        1.5,
        is,
        () => this.#overItems(scope, less, (items, test) => ({ is, items, test: test() })),
      ];
      const isInside = this.#wants('$index', '$name', '$record', 'items of an object');
      choices.push(
        both('and'),
        both('or'),
        over('any'),
        over('all'),
        [isInside && !scope.isInItems ? 30 : 0, null, () => over(this.#chance.of(['any', 'all']))[2]()],
        [1, 'not', () => ({ is: 'not', test: this.#test(scope, less) })],
        [
          0.2,
          null,
          () => ({
            ...{ is: 'compare', op: this.#chance.of(['==', '!=']) },
            left: { is: 'test', test: this.#compare(scope, 0, '==') },
            right: { is: 'test', test: this.#compare(scope, 0, '<') },
          }),
        ],
      );
    }
    return this.#way(choices);
  }

  #jsonIn(scope: Scope): Operand {
    return (this.#path(scope, ({ type }) => type.kind === 'json') ?? this.#anyPath(scope)).operand;
  }
}
