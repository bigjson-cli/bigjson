// The query language of the demo server, part 2: pieces -> tree (Queries reference, sections
// 3 and 11).
//
// A chain is a list and not nodes inside each other: `a + b + c`, `a && b && c` and
// `r.a[0].trim()` can have 100,000 links. Whoever goes over the tree calls itself only for
// the levels that the reference counts, of which there are 200.
import type { TextRange } from '../../protocol/index.ts';
import { QUERY_BYTES, QUERY_DEPTH } from '../limits.ts';
import { utf8Length } from '../text.ts';
import { FUNCTION_WORDS, type Lexeme, QueryError, read, STATEMENTS } from './lexer.ts';
import { type NumberValue, numberOf, type Sign } from './number.ts';

// -------------------------------------------------------------------- tree

export type StepName = 'filter' | 'map' | 'flatMap';
export const STEPS: readonly StepName[] = ['filter', 'map', 'flatMap'];

/** `.map(r => …)` behind the `$`. The place is that of its name. */
export interface Step extends TextRange {
  name: StepName;
  function: Arrow;
}

/** An arrow function. */
export interface Arrow {
  /** The place of its first name among those that hold in its body, from the outside. */
  first: number;
  /** How many names it has. */
  names: number;
  body: Node;
}

export type Comparison = '==' | '!=' | '<' | '<=' | '>' | '>=' | 'in';

export type Expression =
  | { type: 'undefined' | 'null' | 'line' | 'key' | 'bytes' }
  | { type: 'boolean'; value: boolean }
  | { type: 'number'; value: NumberValue }
  | { type: 'text'; value: string }
  | { type: 'template'; parts: (string | Node)[] }
  | { type: 'list'; items: Item[] }
  | { type: 'object'; members: Member[] }
  /** A name, by its place among those that hold here, from the outside. */
  | { type: 'name'; place: number }
  /** A value, and what is done with it from the left. At least one link. */
  | { type: 'chain'; of: Node; links: Link[] }
  | { type: 'not' | 'negative'; of: Node }
  /** `a + b - c`, `a * b / c`: from the left. At least one more. */
  | { type: 'calculation'; first: Node; more: { sign: Sign; value: Node }[] }
  | { type: 'comparison'; operator: Comparison; left: Node; right: Node }
  /** At least two. */
  | { type: 'and' | 'or' | 'else'; items: Node[] }
  | { type: 'choice'; condition: Node; yes: Node; no: Node }
  | { type: 'call'; name: FunctionName; args: Node[] }
  | { type: 'is'; value: Node; kind: Kind }
  | { type: 'test'; pattern: RegExp; value: Node };

export type Node = Expression & TextRange;

export interface Item {
  isSpread: boolean;
  value: Node;
}
/** `name` is absent for `...x`. */
export interface Member {
  name?: string;
  value: Node;
}

export type Link = TextRange &
  (
    | { type: 'member'; name: string }
    | { type: 'at'; position: Node }
    | { type: 'method'; name: MethodName; args: Node[] }
    /** A method that asks a function about each item. */
    | { type: 'each'; name: EachName; function: Arrow }
    | { type: 'reduce'; function: Arrow; initial: Node | null }
  );

// --------------------------------------------------------------- the words

/** How something is written, and how many arguments it takes. */
interface Signature {
  args: string;
  least: number;
  most: number;
}
const signature = (args: string, least: number, most = least): Signature => ({ args, least, most });

const EACH = ['map', 'filter', 'flatMap', 'some', 'every', 'find'] as const;
export type EachName = (typeof EACH)[number];

/** In the order of the reference. The hint looks at them in this order. */
export const METHODS = {
  map: signature('f', 1),
  filter: signature('f', 1),
  flatMap: signature('f', 1),
  some: signature('f', 1),
  every: signature('f', 1),
  find: signature('f', 1),
  reduce: signature('f, start', 1, 2),
  includes: signature('x', 1),
  at: signature('i', 1),
  slice: signature('from, to', 0, 2),
  concat: signature('x, …', 0, Number.POSITIVE_INFINITY),
  join: signature('s', 0, 1),
  startsWith: signature('x', 1),
  endsWith: signature('x', 1),
  toLowerCase: signature('', 0),
  toUpperCase: signature('', 0),
  trim: signature('', 0),
  split: signature('s', 1),
  replaceAll: signature('a, b', 2),
  padStart: signature('n, s', 1, 2),
};
export type MethodName = Exclude<keyof typeof METHODS, EachName | 'reduce'>;

export const FUNCTIONS = {
  Number: signature('x', 1),
  String: signature('x', 1),
  'Object.keys': signature('o', 1),
  'Object.values': signature('o', 1),
  'Object.entries': signature('o', 1),
  'Object.fromEntries': signature('l', 1),
  'JSON.parse': signature('s', 1),
  'JSON.stringify': signature('x', 1),
  'Array.isArray': signature('x', 1),
  'Math.floor': signature('n', 1),
  'Math.ceil': signature('n', 1),
  'Math.round': signature('n', 1),
  'Math.trunc': signature('n', 1),
  'Math.abs': signature('n', 1),
  'Math.min': signature('n, …', 1, Number.POSITIVE_INFINITY),
  'Math.max': signature('n, …', 1, Number.POSITIVE_INFINITY),
  is: signature('x, "kind"', 2),
};
export type FunctionName = Exclude<keyof typeof FUNCTIONS, 'is'>;

export const KINDS = [
  ...(['string', 'number', 'integer', 'boolean', 'null', 'array', 'object', 'email', 'uuid'] as const),
  ...(['date-time', 'date', 'ipv4', 'url', 'json', 'int', 'numeric', 'empty', 'unique'] as const),
];
export type Kind = (typeof KINDS)[number];

const has = <T extends object>(words: T, word: string): word is Extract<keyof T, string> =>
  Object.hasOwn(words, word);
const isOneOf = <T extends string>(words: readonly T[], word: string): word is T =>
  (words as readonly string[]).includes(word);

const LITERALS: ReadonlySet<string> = new Set(['true', 'false', 'null', 'undefined']);
/** Words that cannot be names, besides those of statements. */
const RESERVED: ReadonlySet<string> = new Set([
  ...LITERALS,
  ...FUNCTION_WORDS,
  ...['in', 'typeof', 'instanceof'],
]);
const META: Record<string, 'line' | 'key' | 'bytes'> = { $line: 'line', $key: 'key', $bytes: 'bytes' };

/** They are read, and fit nowhere. */
const SETTING: ReadonlySet<string> = new Set(['=', '+=', '-=', '*=', '/=', '%=', '++', '--']);
const UNFIT: ReadonlySet<string> = new Set([';', '**', '&', '|', '^', '~', '<<', '>>']);

const EXPECTED_STEP = 'Expected .filter(…), .map(…) or .flatMap(…)';
const EXPECTED_FUNCTION = 'Expected a function such as r => r.id';
const PLAIN_NAMES = 'A function takes plain names, such as r => r.id';
const ONLY_IN = 'A function can stand only in map, filter, flatMap, some, every, find and reduce';

const canBeName = (word: string): boolean =>
  !word.includes('$') && !RESERVED.has(word) && !STATEMENTS.has(word);
const noStatements = (word: string): string =>
  `"${word}" is not part of this language: a query has no statements`;

/** Words with a `-` between two of them. Digits begin one here too. */
const HYPHENED = /[\p{L}\p{N}_$]+(?:-[\p{L}\p{N}_$]+)*/uy;

/** A hint is given up to this distance. */
const HINT_DISTANCE = 2;

/**
 * The hint of the Conditions reference, 12.3. The distance is taken in lower case, and counts
 * characters. The length of a name is that of the name as it is written.
 */
function hintFor(word: string, known: readonly string[]): string {
  const lower = Array.from(word.toLowerCase());
  let nearest: string | undefined;
  let least = HINT_DISTANCE + 1;
  for (const name of known) {
    const edits = distance(lower, Array.from(name.toLowerCase()));
    if (edits < least) [nearest, least] = [name, edits];
  }
  const lengthOf = (name: string) => Array.from(name).length;
  if (nearest === undefined || least >= lengthOf(nearest)) {
    const start = word.toLowerCase();
    nearest = known.find((name) => lengthOf(name) > 2 && start.startsWith(name.toLowerCase()));
  }
  return nearest === undefined ? '' : ` Did you mean "${nearest}"?`;
}

/**
 * How many characters to put in, take out or replace. Above `HINT_DISTANCE` it only says so: then
 * no more than a few places of each row matter, and names of 100,000 letters are compared at once.
 */
function distance(from: readonly string[], to: readonly string[]): number {
  const far = HINT_DISTANCE + 1;
  if (Math.abs(from.length - to.length) > HINT_DISTANCE) return far;
  let row = new Map(Array.from({ length: far }, (_, at) => [at, at]));
  const at = (cells: Map<number, number>, place: number) => cells.get(place) ?? far;
  for (let line = 1; line <= from.length; line++) {
    const next = new Map<number, number>();
    const last = Math.min(to.length, line + HINT_DISTANCE);
    for (let place = Math.max(0, line - HINT_DISTANCE); place <= last; place++) {
      const changed = place === 0 ? far : at(row, place - 1) + Number(from[line - 1] !== to[place - 1]);
      next.set(place, Math.min(changed, at(row, place) + 1, at(next, place - 1) + 1));
    }
    row = next;
  }
  return at(row, to.length);
}

// ------------------------------------------------------------------ parser

/** How many names a function takes. */
interface Names {
  least: number;
  most: number;
  message: string;
}
const NAMES_OF_STEP: Names = { least: 1, most: 1, message: 'This function takes one name' };
const NAMES_OF_EACH: Names = {
  least: 1,
  most: 2,
  message: 'This function takes one or two names: the item and its position',
};
const NAMES_OF_REDUCE: Names = {
  least: 2,
  most: 3,
  message: 'This function takes two or three names: the result so far, the item and its position',
};

/** The logical operators that were read on a level, because `??` cannot stand beside the others. */
interface Beside {
  hasElse: boolean;
  /** The last `&&` or `||`. */
  logic: string | null;
}

class Parser {
  readonly #text: string;
  readonly #lexemes: Lexeme[];
  /** For each opening bracket the place of the one that closes it. */
  readonly #closing: ReadonlyMap<number, number>;
  /** The names that hold here, from the outside. */
  readonly #names: string[] = [];
  /** The same, for each function. */
  readonly #functions: string[][] = [];
  #at = 0;
  #depth = 0;
  #beside: Beside = { hasElse: false, logic: null };
  /** The last value that ended in `.name`: where it starts, and where that link does. */
  #path = { start: 0, link: 0, end: -1 };

  constructor(text: string, lexemes: Lexeme[]) {
    this.#text = text;
    this.#lexemes = lexemes;
    this.#closing = matchBrackets(lexemes);
  }

  query(): Step[] {
    if (this.#next?.text !== '$') this.#fail('Expected a query such as $.map(r => r.id)');
    this.#at += 1;
    if (!this.#next) this.#fail(EXPECTED_STEP);
    const steps: Step[] = [];
    while (this.#next) {
      if (this.#symbol !== '.') {
        if (steps.length === 0) this.#fail(EXPECTED_STEP);
        this.#fail(`Unexpected "${this.#next.text}" after the end of the query`);
      }
      this.#at += 1;
      steps.push(this.#step());
    }
    return steps;
  }

  // ----------------------------------------------------------- the pieces

  get #next(): Lexeme | undefined {
    return this.#lexemes[this.#at];
  }

  /** The symbol that comes, or `null`. */
  get #symbol(): string | null {
    return this.#symbolAt(this.#at);
  }

  #symbolAt(at: number): string | null {
    const lexeme = this.#lexemes[at];
    return lexeme?.kind === 'symbol' ? lexeme.text : null;
  }

  /** The word that comes, or `null`. */
  #wordAt(at: number): string | null {
    const lexeme = this.#lexemes[at];
    return lexeme?.kind === 'word' ? lexeme.text : null;
  }

  /** The piece that was read last. */
  get #last(): Lexeme {
    return this.#lexemes[this.#at - 1] as Lexeme;
  }

  #take(symbol: string): Lexeme | null {
    if (this.#symbol !== symbol) return null;
    this.#at += 1;
    return this.#last;
  }

  /** Fails at a place: the piece that comes, or the end of the text when there is none. */
  #fail(message: string, at: TextRange | undefined = this.#next): never {
    const end = this.#lexemes.at(-1)?.end ?? 0;
    throw new QueryError(message, { start: at?.start ?? end, end: at?.end ?? end });
  }

  /** Fails at the piece that comes. Some fit nowhere, and have a message of their own. */
  #failInside(message: string): never {
    const word = this.#wordAt(this.#at);
    if (word === 'typeof' || word === 'instanceof') this.#fail('Use is(x, "string") in place of typeof');
    const symbol = this.#symbol;
    if (symbol && SETTING.has(symbol)) this.#fail('Nothing can be set in a query. Use == to compare');
    if (symbol && UNFIT.has(symbol)) this.#fail(`Unexpected "${symbol}"`);
    this.#fail(message);
  }

  #expect(symbol: string): void {
    if (!this.#take(symbol)) this.#failInside(`Missing "${symbol}"`);
  }

  /** Reads what stands one level deeper. `token` is what opens the level. */
  #inside<T>(token: Lexeme, inner: () => T): T {
    if (this.#depth === QUERY_DEPTH) this.#fail('This query is nested too deeply', token);
    const beside = this.#beside;
    this.#depth += 1;
    const found = inner();
    this.#depth -= 1;
    this.#beside = beside;
    return found;
  }

  /** Reads what stands in brackets. The opening one comes. */
  #within<T>(open: string, close: string, inner: () => T): T {
    const token = this.#next as Lexeme;
    this.#expect(open);
    return this.#inside(token, () => {
      const found = inner();
      this.#expect(close);
      return found;
    });
  }

  // ------------------------------------------------- steps and functions

  #step(): Step {
    const word = this.#next;
    if (word?.kind !== 'word') this.#fail(EXPECTED_STEP);
    const name = word.text;
    if (!isOneOf(STEPS, name)) {
      this.#fail(
        `"${name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself`,
      );
    }
    this.#at += 1;
    const { made } = this.#functionCall(word, name, NAMES_OF_STEP);
    return { name, function: made, start: word.start, end: word.end };
  }

  /** The brackets of what takes a function, and all in them. */
  #functionCall(word: Lexeme, name: keyof typeof METHODS, names: Names): { made: Arrow; more: Node[] } {
    return this.#within('(', ')', () => {
      const made = this.#function(names);
      const more: Node[] = [];
      while (this.#take(',') && this.#symbol !== ')') more.push(this.#value());
      if (this.#symbol === ')') this.#count(word, name, METHODS[name], more.length + 1);
      return { made, more };
    });
  }

  /** Whether a function starts here: at a word or at the bracket around its names. */
  #isFunction(): boolean {
    const close = this.#closing.get(this.#at);
    const isInBrackets = this.#symbol === '(' && close !== undefined;
    if (!isInBrackets && this.#wordAt(this.#at) === null) return false;
    return this.#symbolAt((isInBrackets ? close : this.#at) + 1) === '=>';
  }

  /** The function that must stand here. */
  #function(names: Names): Arrow {
    if (!this.#isFunction()) this.#failNoFunction();
    const first = this.#names.length;
    const found = this.#namesOfFunction();
    if (found.length < names.least || found.length > names.most) {
      this.#fail(names.message, {
        start: (found[0] as Lexeme).start,
        end: (found.at(-1) as Lexeme).end,
      });
    }
    this.#expect('=>');
    if (this.#symbol === '{') this.#fail('Put ( ) around the object: r => ({ … })');
    const texts = found.map(({ text }) => text);
    this.#names.push(...texts);
    this.#functions.push(texts);
    const body = this.#value();
    this.#functions.pop();
    this.#names.length = first;
    return { first, names: found.length, body };
  }

  #failNoFunction(): never {
    const word = this.#next;
    const isAlone = (at: number) =>
      at >= this.#lexemes.length || [')', ','].includes(this.#symbolAt(at) ?? '');
    if (word?.kind === 'word' && FUNCTION_WORDS.has(word.text)) {
      const { name, end, length } = this.#functionName(word);
      if (has(FUNCTIONS, name) && isAlone(this.#at + length)) {
        this.#fail('Write a function here, such as x => Number(x)', { start: word.start, end });
      }
    }
    this.#fail(EXPECTED_FUNCTION);
  }

  #namesOfFunction(): Lexeme[] {
    const isInBrackets = this.#take('(') !== null;
    const names: Lexeme[] = [];
    const texts = new Set<string>();
    do {
      const name = this.#next;
      if (name?.kind !== 'word') this.#fail(PLAIN_NAMES);
      const { text } = name;
      if (STATEMENTS.has(text)) this.#fail(noStatements(text));
      if (RESERVED.has(text)) this.#fail(`"${text}" cannot be a name`);
      if (!canBeName(text)) this.#fail(PLAIN_NAMES);
      if (texts.has(text)) this.#fail(`This function has the name "${text}" twice`);
      texts.add(text);
      names.push(name);
      this.#at += 1;
    } while (isInBrackets && this.#take(','));
    if (isInBrackets && !this.#take(')')) this.#fail(PLAIN_NAMES);
    return names;
  }

  /** Fails at the names of a function that stands where none can. */
  #failFunction(): never {
    const close = this.#closing.get(this.#at);
    if (this.#symbol !== '(' || close === undefined) this.#fail(ONLY_IN);
    const first = this.#lexemes[this.#at + 1] as Lexeme;
    const last = this.#lexemes[Math.max(close - 1, this.#at + 1)] as Lexeme;
    this.#fail(ONLY_IN, { start: first.start, end: last.end });
  }

  // ---------------------------------------------------------- the levels

  #value(): Node {
    this.#beside = { hasElse: false, logic: null };
    const condition = this.#else();
    const token = this.#take('?');
    if (!token) return condition;
    return this.#inside(token, () => {
      const yes = this.#value();
      this.#expect(':');
      const no = this.#value();
      return { type: 'choice', condition, yes, no, start: condition.start, end: no.end };
    });
  }

  /** `a ?? b ?? c` and the like: one value, or a node with all of them. */
  #row(type: 'and' | 'or' | 'else', operator: string, next: () => Node): Node {
    const first = next();
    if (this.#symbol !== operator) return first;
    const items = [first];
    while (this.#symbol === operator) {
      const beside = this.#beside;
      const other = type === 'else' ? beside.logic : beside.hasElse ? '??' : null;
      if (other !== null) {
        this.#fail(`Put ( ) around "??" or around "${type === 'else' ? other : operator}"`);
      }
      if (type === 'else') beside.hasElse = true;
      else beside.logic = operator;
      this.#at += 1;
      items.push(next());
    }
    return { type, items, start: first.start, end: this.#last.end };
  }

  #else(): Node {
    return this.#row('else', '??', () => this.#or());
  }

  #or(): Node {
    return this.#row('or', '||', () => this.#and());
  }

  #and(): Node {
    return this.#row('and', '&&', () => this.#equality());
  }

  #equality(): Node {
    return this.#comparison(EQUALITIES, () => this.#relation());
  }

  #relation(): Node {
    return this.#comparison(RELATIONS, () => this.#sum());
  }

  #comparison(operators: Record<string, Comparison>, next: () => Node): Node {
    const left = next();
    const find = () => {
      const text = this.#symbol ?? (this.#wordAt(this.#at) === 'in' ? 'in' : '');
      return has(operators, text) ? operators[text] : undefined;
    };
    const operator = find();
    if (!operator) return left;
    this.#at += 1;
    const right = next();
    if (find()) this.#fail('Put ( ) around one of the comparisons');
    return { type: 'comparison', operator, left, right, start: left.start, end: right.end };
  }

  #calculation(signs: readonly Sign[], next: () => Node): Node {
    const first = next();
    const more: { sign: Sign; value: Node }[] = [];
    for (;;) {
      const sign = this.#symbol;
      if (sign === null || !isOneOf(signs, sign)) break;
      this.#at += 1;
      more.push({ sign, value: next() });
    }
    if (more.length === 0) return first;
    return { type: 'calculation', first, more, start: first.start, end: this.#last.end };
  }

  #sum(): Node {
    return this.#calculation(['+', '-'], () => this.#product());
  }

  #product(): Node {
    return this.#calculation(['*', '/', '%'], () => this.#unary());
  }

  #unary(): Node {
    const token = this.#take('!') ?? this.#take('-');
    if (!token) return this.#postfix();
    const of = this.#inside(token, () => this.#unary());
    return { type: token.text === '!' ? 'not' : 'negative', of, start: token.start, end: of.end };
  }

  // ----------------------------------------------------------- the links

  #postfix(): Node {
    const start = this.#next?.start ?? 0;
    const of = this.#primary();
    const links: Link[] = [];
    for (;;) {
      const token = this.#next as Lexeme;
      const symbol = this.#symbol;
      if (symbol === '[' || (symbol === '?.' && this.#symbolAt(this.#at + 1) === '[')) {
        if (symbol === '?.') this.#at += 1;
        links.push(this.#bracket(token.start));
      } else if (symbol === '.' || symbol === '?.') {
        links.push(this.#dot(token));
      } else {
        break;
      }
      const { type } = links.at(-1) as Link;
      if (type === 'member' && this.#last.kind === 'word') {
        this.#path = { start, link: token.start, end: this.#last.end };
      }
    }
    return links.length > 0 ? { type: 'chain', of, links, start, end: this.#last.end } : of;
  }

  #bracket(start: number): Link {
    const position = this.#within('[', ']', () => this.#value());
    const range = { start, end: this.#last.end };
    if (position.type === 'text') return { type: 'member', name: position.value, ...range };
    return { type: 'at', position, ...range };
  }

  #dot(token: Lexeme): Link {
    const word = this.#lexemes[this.#at + 1];
    if (word?.kind !== 'word') this.#fail('Expected a name after "."', token);
    this.#at += 2;
    const name = word.text;
    if (this.#symbol !== '(') return { type: 'member', name, start: token.start, end: word.end };
    if (!has(METHODS, name)) {
      this.#fail(`Unknown method "${name}".${hintFor(name, Object.keys(METHODS))}`, word);
    }
    const range = () => ({ start: token.start, end: this.#last.end });
    if (name === 'reduce') {
      const { made, more } = this.#functionCall(word, name, NAMES_OF_REDUCE);
      return { type: 'reduce', function: made, initial: more[0] ?? null, ...range() };
    }
    if (isOneOf(EACH, name)) {
      const { made } = this.#functionCall(word, name, NAMES_OF_EACH);
      return { type: 'each', name, function: made, ...range() };
    }
    return { type: 'method', name, args: this.#arguments(word, name, METHODS[name]), ...range() };
  }

  /**
   * The arguments in their brackets. They are read before they are counted. `places` gets where
   * they stand, with the parentheses around them.
   */
  #arguments(word: TextRange, name: string, wanted: Signature, places: TextRange[] = []): Node[] {
    return this.#within('(', ')', () => {
      const args: Node[] = [];
      while (this.#symbol !== ')') {
        const start = this.#next?.start ?? 0;
        args.push(this.#value());
        places.push({ start, end: this.#last.end });
        if (!this.#take(',')) break;
      }
      if (this.#symbol === ')') this.#count(word, name, wanted, args.length);
      return args;
    });
  }

  #count(word: TextRange, name: string, { args, least, most }: Signature, found: number): void {
    if (found >= least && found <= most) return;
    const written = name === 'test' ? '/…/.test' : name;
    this.#fail(`"${name}" is written ${written}(${args})`, word);
  }

  // ---------------------------------------------------------- the values

  #primary(): Node {
    const token = this.#next;
    if (this.#isFunction()) this.#failFunction();
    if (token) {
      const { start, end } = token;
      switch (token.kind) {
        case 'number':
          this.#at += 1;
          return { type: 'number', value: numberOf(token.text), start, end };
        case 'text':
          this.#at += 1;
          return { type: 'text', value: token.value, start, end };
        case 'run':
          if (token.opens) return this.#template(token);
          break;
        case 'pattern':
          return this.#test(token);
        case 'word':
          return this.#word(token);
      }
      if (token.text === '(') return this.#within('(', ')', () => this.#value());
      if (token.text === '[') return this.#list(start);
      if (token.text === '{') return this.#object(start);
    }
    return this.#failInside(`Expected a value after "${this.#last.text}"`);
  }

  #template(token: Lexeme): Node {
    const parts: (string | Node)[] = [];
    for (;;) {
      const piece = this.#next as Lexeme;
      if (piece.kind === 'run') {
        this.#at += 1;
        if (piece.value) parts.push(piece.value);
        if (piece.closes) return { type: 'template', parts, start: token.start, end: piece.end };
      } else {
        parts.push(this.#within('${', '}', () => this.#value()));
      }
    }
  }

  #test(token: Lexeme): Node {
    this.#at += 1;
    const word = this.#lexemes[this.#at + 1];
    if (this.#symbol !== '.' || word?.text !== 'test' || this.#symbolAt(this.#at + 2) !== '(') {
      this.#fail('A regular expression can stand only in /…/.test(text)', token);
    }
    this.#at += 2;
    const [value] = this.#arguments(word, 'test', signature('s', 1));
    const pattern = token.pattern as RegExp;
    return { type: 'test', pattern, value: value as Node, start: token.start, end: this.#last.end };
  }

  #list(start: number): Node {
    return this.#within('[', ']', () => {
      const items: Item[] = [];
      while (this.#symbol !== ']') {
        const isSpread = this.#take('...') !== null;
        items.push({ isSpread, value: this.#value() });
        if (!this.#take(',')) break;
      }
      return { type: 'list', items, start, end: this.#next?.end ?? 0 };
    });
  }

  #object(start: number): Node {
    return this.#within('{', '}', () => {
      const members: Member[] = [];
      while (this.#next && this.#symbol !== '}') {
        members.push(this.#member(this.#next));
        if (!this.#take(',')) break;
      }
      return { type: 'object', members, start, end: this.#next?.end ?? 0 };
    });
  }

  #member(token: Lexeme): Member {
    if (this.#take('...')) return { value: this.#value() };
    const { kind, text, start, end } = token;
    if (text === '[' && kind === 'symbol') {
      this.#fail('The names in an object are fixed. Use Object.fromEntries for others');
    }
    if (kind !== 'word' && kind !== 'text') this.#failInside(`Unexpected "${text}"`);
    this.#at += 1;
    if (kind === 'word' && [',', '}'].includes(this.#symbol ?? '')) {
      if (Object.hasOwn(META, text)) {
        this.#fail(`"${text}" needs a name here, such as {${text.slice(1)}: ${text}}`, token);
      }
      if (text.startsWith('$')) this.#failMeta(token);
      if (canBeName(text)) return { name: text, value: { ...this.#name(token), start, end } };
    }
    this.#expect(':');
    return { name: kind === 'word' ? text : token.value, value: this.#value() };
  }

  /** A word where a value must stand. */
  #word(token: Lexeme): Node {
    const { text, start, end } = token;
    const range = { start, end };
    if (STATEMENTS.has(text)) this.#fail(noStatements(text));
    if (text === 'in' || text === 'typeof' || text === 'instanceof') {
      this.#failInside(`Expected a value after "${this.#last.text}"`);
    }
    const isCalled = this.#symbolAt(this.#at + 1) === '(' && !text.startsWith('$') && !LITERALS.has(text);
    if (isCalled || FUNCTION_WORDS.has(text)) return this.#call(token);
    this.#at += 1;
    if (text === 'true' || text === 'false') return { type: 'boolean', value: text === 'true', ...range };
    if (text === 'null' || text === 'undefined') return { type: text, ...range };
    if (text.startsWith('$')) {
      const type = Object.hasOwn(META, text) ? META[text] : undefined;
      if (!type) this.#failMeta(token);
      return { type, ...range };
    }
    return { ...this.#name(token), ...range };
  }

  #failMeta(token: Lexeme): never {
    if (token.text === '$') {
      this.#fail('"$" stands only at the start. Inside a function use its name, such as r', token);
    }
    this.#fail(`Unknown field "${token.text}". Use $line, $key, $bytes`, token);
  }

  /** The name that was read last. */
  #name(token: Lexeme): Expression {
    const place = this.#names.lastIndexOf(token.text);
    if (place >= 0) return { type: 'name', place };
    const advice = this.#hyphenAdvice(token) ?? hintFor(token.text, this.#functions.toReversed().flat());
    this.#fail(`Unknown name "${token.text}".${advice}`, token);
  }

  /** `r.user-agent` was meant as one name. */
  #hyphenAdvice(token: Lexeme): string | null {
    const at = this.#at - 1;
    const minus = this.#lexemes[at - 1];
    const { start, link, end } = this.#path;
    if (minus?.text !== '-' || minus.end !== token.start || minus.start !== end) return null;
    const member = this.#lexemes[at - 2] as Lexeme;
    HYPHENED.lastIndex = member.start;
    const [name] = HYPHENED.exec(this.#text) ?? [];
    return ` Write ${this.#text.slice(start, link)}["${name}"] for a name with a hyphen`;
  }

  /** The name of a function that begins with a word: `Math.floor` is three pieces. */
  #functionName(word: Lexeme): { name: string; end: number; length: number } {
    const second = this.#symbolAt(this.#at + 1) === '.' ? this.#lexemes[this.#at + 2] : undefined;
    if (!FUNCTION_WORDS.has(word.text) || second?.kind !== 'word') {
      return { name: word.text, end: word.end, length: 1 };
    }
    return { name: `${word.text}.${second.text}`, end: second.end, length: 3 };
  }

  #call(word: Lexeme): Node {
    const { name, end, length } = this.#functionName(word);
    const words = { start: word.start, end };
    if (!has(FUNCTIONS, name)) {
      this.#fail(`Unknown function "${name}".${hintFor(name, Object.keys(FUNCTIONS))}`, words);
    }
    this.#at += length;
    const places: TextRange[] = [];
    const args = this.#arguments(words, name, FUNCTIONS[name], places);
    const range = { start: word.start, end: this.#last.end };
    if (name !== 'is') return { type: 'call', name, args, ...range };
    const [value, kind] = args as [Node, Node];
    return { type: 'is', value, kind: this.#kind(kind, places[1] as TextRange), ...range };
  }

  /** The second argument of `is`. It must be a text, without parentheses. */
  #kind(node: Node, place: TextRange): Kind {
    if (node.type !== 'text' || node.start !== place.start) {
      this.#fail('"is" needs a type in quotes, such as "string"', place);
    }
    if (!isOneOf(KINDS, node.value)) {
      this.#fail(`Unknown type "${node.value}".${hintFor(node.value, KINDS)}`, place);
    }
    return node.value;
  }
}

const EQUALITIES: Record<string, Comparison> = { '==': '==', '===': '==', '!=': '!=', '!==': '!=' };
const RELATIONS: Record<string, Comparison> = { '<': '<', '<=': '<=', '>': '>', '>=': '>=', in: 'in' };

const CLOSING: Record<string, string> = { '(': ')', '[': ']', '{': '}', '${': '}' };

function matchBrackets(lexemes: readonly Lexeme[]): Map<number, number> {
  const found = new Map<number, number>();
  const open: { at: number; close: string }[] = [];
  for (const [at, { kind, text }] of lexemes.entries()) {
    if (kind !== 'symbol') continue;
    const close = Object.hasOwn(CLOSING, text) ? CLOSING[text] : undefined;
    if (close) {
      open.push({ at, close });
    } else if (open.at(-1)?.close === text) {
      found.set(open.pop()?.at as number, at);
    }
  }
  return found;
}

/** Whether a text says no more than `$`, or nothing: then there is no query. */
export function isAll(text: string): boolean {
  if (isTooLong(text)) return false;
  const { lexemes, problem } = read(text);
  const pieces = lexemes.filter(({ kind }) => kind !== 'comment');
  return !problem && (pieces.length === 0 || (pieces.length === 1 && pieces[0]?.text === '$'));
}

const isTooLong = (text: string): boolean => utf8Length(text) > QUERY_BYTES;

/** Reads a query. Throws a `QueryError`. The caller has asked `isAll` first. */
export function parse(text: string): Step[] {
  if (isTooLong(text)) throw new QueryError('This query is too long');
  const { lexemes, problem } = read(text);
  if (problem) throw new QueryError(problem.message, { start: problem.start, end: problem.end });
  return new Parser(
    text,
    lexemes.filter(({ kind }) => kind !== 'comment'),
  ).query();
}
