// The conditions of the demo server, part 1: text -> tokens -> tree, and what the
// editor offers. A port of `query-parse.js` and `query-complete.js` of the approved
// preview. It knows the language of the preview, not all of the product's.
//
// Where it differs from the engine, `crates/bigjson-core/src/cond/`. The numbers are
// those of the Conditions reference, section 15; 20 is not there, because the demo has
// the engine's limit of 200 levels.
//
//  6. Integers above 2^53 are compared as doubles.
//  7. `is integer` judges the number after rounding: `9007199254740992.5` is one, `1e400` is not.
// 11. Patterns are read as in queries: what is still different stands in `queries/pattern.ts`.
// 15. A pattern or a date without quotes that is used as a value is an object or a
//     boolean, not missing.
// 17. The text of an item, `text(…)` of a list or an object and of a number are those of
//     `JSON.stringify`: `1.0` is `1`, and names that look like numbers come first.
// 18. `$raw` and `$bytes` are those of the made-up file. That agrees with the engine.
// 19. Half a surrogate pair stays as it is, and is not read as U+FFFD.
// 22. A text that is compared with a date may have a day that its month has not: it runs
//     on into the next month.
// 23. `is date` and `is date-time` accept 31 days in every month, and any zone.
// 24. `is ipv4` accepts `01.2.3.4`.
//
// Beside that list: more than 100 patterns are not refused.
import { formatPercent, formatShare } from '../format.ts';
import { pathText } from '../paths.ts';
import type {
  Completion,
  Field,
  Highlight,
  ProfileGetAnswer,
  Token,
  TokenKind,
  ValueType,
  ViewKind,
} from '../protocol/index.ts';
import { data, type Text } from '../text.ts';
import * as filterBar from '../texts/filter_bar.ts';
import * as filterSyntax from '../texts/filter_syntax.ts';
import * as filters from '../texts/filters.ts';
import { COMPLETED_FIELDS, CONDITION_DEPTH, CONDITION_PATTERN_MAX_BYTES } from './limits.ts';
import { readPattern as regexOf } from './queries/pattern.ts';
import { utf8Length } from './text.ts';

// not a text: the words of the language
const KINDS = (
  'string number integer boolean null array object ' +
  'email uuid date-time date ipv4 url json int numeric empty unique'
).split(' ');

export type FunctionName =
  | 'exists'
  | 'missing'
  | 'len'
  | 'type'
  | 'lower'
  | 'upper'
  | 'any'
  | 'all'
  | 'count'
  | 'sum'
  | 'number'
  | 'text'
  | 'json';
type Argument = 'path' | 'value' | 'array' | 'condition';

const FUNCTIONS: Record<FunctionName, { args: Argument[]; detail: Text }> = {
  exists: { args: ['path'], detail: filters.fieldPresent },
  missing: { args: ['path'], detail: filters.fieldAbsent },
  len: { args: ['value'], detail: filters.lengthOf },
  type: { args: ['value'], detail: filters.jsonTypeName },
  lower: { args: ['value'], detail: filters.lowerCase },
  upper: { args: ['value'], detail: filters.upperCase },
  any: { args: ['array', 'condition'], detail: filters.someElement },
  all: { args: ['array', 'condition'], detail: filters.everyElement },
  count: { args: ['array', 'condition'], detail: filters.howManyElements },
  sum: { args: ['array', 'value'], detail: filters.addsUp },
  number: { args: ['value'], detail: filters.textAsNumber },
  text: { args: ['value'], detail: filters.valueAsText },
  json: { args: ['value'], detail: filters.jsonInText },
};
/** The functions that test or add up the items of their first argument. */
const OVER_ITEMS: ReadonlySet<unknown> = new Set(['any', 'all', 'count', 'sum']);
const META_DETAIL = {
  $line: filterBar.recordNumber,
  $bytes: filterBar.sizeOfRecord,
  $valid: filters.falseForBroken,
  $raw: filterBar.rawText,
  $key: filters.memberName,
  $record: filters.wholeRecord,
  $index: filters.positionFrom0,
  $name: filters.memberName,
};
/** For `$index` and `$name` anywhere else. */
const onlyInItems = (name: string): Text => filters.onlyInItems('any, all, count', 'sum', name); // not a text: names
const META_FIELDS = Object.keys(META_DETAIL);
/** Those of an item: where they can stand, they are offered before the others. */
const ITEM_META: ReadonlySet<string> = new Set(['$record', '$index', '$name']);
const TEXT_OPS = ['contains', 'icontains', 'startswith', 'endswith', 'matches'];
const KEYWORDS = new Set(['and', 'or', 'not', 'in', 'is', ...TEXT_OPS]);

/** The path step `[*]` or `[]`. Names are strings, positions are numbers. */
export const EACH = Symbol('each');
export type Step = string | number | typeof EACH;

/** Why a text is no condition. The places count UTF-16 units. */
export class QueryError extends Error {
  /** One of the catalogue. */
  declare readonly message: Text;
  readonly code: 'filter' | 'regex';
  readonly start: number;
  readonly end: number;

  constructor(message: Text, start: number, end: number, code: 'filter' | 'regex' = 'filter') {
    super(message);
    this.code = code;
    this.start = start;
    this.end = end;
  }
}

/** A regular expression: for the test, and as it was typed. */
export interface Pattern {
  test: RegExp;
  typed: Extract<Highlight, { kind: 'pattern' }>;
}

// ------------------------------------------------------------------- tokens

export interface Lexeme extends Token {
  /** Of a word in lower case, unless it is a name; of a text without its quotes. */
  value: string | number | boolean | null;
  pattern?: Pattern;
  /** Only of an `error`. */
  problem?: Text;
  /** Of an `error`: it is about a regular expression. */
  isOfPattern?: boolean;
  /** Of an `error`: a `-` that touches a name or a number. */
  isHyphen?: boolean;
}
type Read = Omit<Lexeme, 'start'>;

const SPACE = /\s+/y;
const DATE = /\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:\d{2})?)?(?![\w-])/iy;
const NUMBER = /\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/y;
const WORD = /[\p{L}_][\p{L}\p{N}_]*/uy;
const META = /\$[a-z]*/iy;
const SYMBOL = /==|!=|>=|<=|&&|\|\||[=<>!()[\],.*+\-/%]/y;
const ARITHMETIC: ReadonlySet<string> = new Set(['+', '-', '*', '/', '%']);
const WORD_CHARACTERS = /[\p{L}\p{N}_]+$/u;
const WORD_OR_HYPHEN = /[\p{L}\p{N}_-]*/uy;
const SYMBOL_WORDS: Record<string, string> = { '&&': 'and', '||': 'or', '!': 'not' };

function matchAt(pattern: RegExp, text: string, at: number): string {
  pattern.lastIndex = at;
  return pattern.exec(text)?.[0] ?? '';
}

const problem = (end: number, message: Text): Read => ({ type: 'error', end, value: '', problem: message });

/** Where a text in quotes that starts at `at` ends, or -1 when it never does. */
function endOfText(text: string, at: number): number {
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '\\') i += 1;
    else if (text[i] === text[at]) return i + 1;
  }
  return -1;
}

function readText(text: string, at: number): Read {
  const end = endOfText(text, at);
  if (end < 0) return problem(text.length, filters.missingQuote);
  let body = text.slice(at + 1, end - 1).replaceAll('\t', '\\t');
  if (text[at] === "'") body = body.replace(/\\'|"/g, (hit) => (hit === '"' ? '\\"' : "'"));
  try {
    return { type: 'string', end, value: JSON.parse(`"${body}"`) as string };
  } catch {
    return problem(end, filters.badEscape);
  }
}

/** Where the body of a pattern ends. A slash inside `[…]` does not end it. */
function endOfPattern(text: string, at: number): number {
  let inClass = false;
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '\\') i += 1;
    else if (text[i] === '[') inClass = true;
    else if (text[i] === ']') inClass = false;
    else if (text[i] === '/' && !inClass) return i + 1;
  }
  return -1;
}

/** The longest expression of plain characters and `|` alone: PLAIN_PATTERN_MAX_BYTES in `cond/pattern.rs`. */
export const PLAIN_PATTERN_BYTES = 256 * 1024;

/**
 * Whether an expression has no part that stands for something else than itself, but for `|`. A
 * character of punctuation with a `\` before it is itself; `\<` and `\>` are the beginning and
 * the end of a word.
 */
export function isPlain(source: string): boolean {
  for (let at = 0; at < source.length; at++) {
    const char = source[at] as string;
    if (char !== '\\') {
      if ('[().*+?{^$'.includes(char)) return false;
    } else if (!/^[!-/:;=?@[-`{-~]$/.test(source[++at] ?? '')) return false;
  }
  return true;
}

/** Whether an expression, without its slashes and flags, is refused for its length. */
function isTooLong(source: string): boolean {
  const length = utf8Length(source);
  return length > PLAIN_PATTERN_BYTES || (length > CONDITION_PATTERN_MAX_BYTES && !isPlain(source));
}

const badPattern = (end: number, message: Text): Read => ({ ...problem(end, message), isOfPattern: true });

function readPattern(text: string, at: number): Read {
  const bodyEnd = endOfPattern(text, at);
  if (bodyEnd < 0) return problem(text.length, filters.missingSlash);
  let end = bodyEnd;
  while (/[a-z]/i.test(text[end] ?? '')) end += 1;
  const pattern = text.slice(at + 1, bodyEnd - 1);
  const flags = text.slice(bodyEnd, end);
  // Before the flags, and before the browser reads it.
  if (isTooLong(pattern)) return badPattern(end, filters.patternTooLarge);
  const test = regexOf(pattern, flags);
  if (!(test instanceof RegExp)) return badPattern(end, test);
  return { type: 'regex', end, value: '', pattern: { test, typed: { kind: 'pattern', pattern, flags } } };
}

/** What a word is depends on its place. */
function classify(word: string, before: readonly Lexeme[], start: number, text: string): Omit<Read, 'end'> {
  const last = before.at(-1);
  const lower = word.toLowerCase();
  if (last?.type === 'dot' && last.end === start) return { type: 'field', value: word };
  if (followsIs(before) && lower !== 'not') return { type: 'kind', value: lower };
  if (KEYWORDS.has(lower)) return { type: 'keyword', value: lower };
  if (/^\s*\(/.test(text.slice(start + word.length))) return { type: 'func', value: lower };
  if (lower === 'true' || lower === 'false') return { type: 'bool', value: lower === 'true' };
  if (lower === 'null') return { type: 'null', value: null };
  return { type: 'field', value: word };
}

/** The tokens end with `is` or `is not`. */
function followsIs(tokens: readonly Lexeme[]): boolean {
  const isWord = (token: Lexeme | undefined, word: string) =>
    token?.type === 'keyword' && token.value === word;
  return isWord(tokens.at(-1), 'is') || (isWord(tokens.at(-1), 'not') && isWord(tokens.at(-2), 'is'));
}

/** Whether the token before ends an operand. A `/` is then a division, else it begins a pattern. */
function endsOperand(last: Lexeme | undefined): boolean {
  switch (last?.type) {
    case 'field':
    case 'meta':
    case 'bool':
    case 'null':
    case 'string':
    case 'number':
    case 'date':
    case 'regex':
    case 'dot':
      return true;
    case 'punct':
      return last.value === ')' || last.value === ']';
    default:
      return Boolean(last?.isHyphen || last?.isOfPattern);
  }
}

function readToken(text: string, at: number, before: readonly Lexeme[]): Read {
  const char = text[at] as string;
  if (char === '"' || char === "'") return readText(text, at);
  if (char === '/' && !endsOperand(before.at(-1))) return readPattern(text, at);
  if (char === '$') {
    const name = matchAt(META, text, at);
    return { type: 'meta', end: at + name.length, value: name.toLowerCase() };
  }
  const date = matchAt(DATE, text, at);
  if (date) return { type: 'date', end: at + date.length, value: date };
  const number = matchAt(NUMBER, text, at);
  if (number) return { type: 'number', end: at + number.length, value: Number(number) };
  let word = matchAt(WORD, text, at);
  if (word) {
    if (word.toLowerCase() === 'date' && /^-time\b/i.test(text.slice(at + 4))) word = text.slice(at, at + 9);
    return { end: at + word.length, ...classify(word, before, at, text) };
  }
  const symbol = matchAt(SYMBOL, text, at);
  if (!symbol) {
    // Both halves of a pair are one character.
    const found = String.fromCodePoint(text.codePointAt(at) as number);
    return problem(at + found.length, filters.unexpected(found));
  }
  const end = at + symbol.length;
  const asWord = SYMBOL_WORDS[symbol];
  if (asWord) return { type: 'keyword', end, value: asWord };
  if (/[=<>]/.test(symbol)) return { type: 'op', end, value: symbol === '=' ? '==' : symbol };
  // Directly behind the `[` of a path a `*` is every item.
  if (ARITHMETIC.has(symbol) && !(symbol === '*' && before.at(-1)?.value === '[')) {
    return { type: 'op', end, value: symbol };
  }
  return { type: symbol === '.' ? 'dot' : 'punct', end, value: symbol };
}

const isWordBefore = (text: string, at: number) => WORD_CHARACTERS.test(text.slice(Math.max(0, at - 2), at));

/**
 * The error for a `-` that touches a name or a number. It covers the whole run around the
 * hyphen, so tokens that were read already give way.
 */
function readHyphen(text: string, at: number, tokens: Lexeme[]): Lexeme {
  let start = at;
  // In steps back, so that a long name takes no longer than it has letters.
  while (isWordBefore(text, start)) start -= /[\udc00-\udfff]/.test(text[start - 1] as string) ? 2 : 1;
  if (text[start - 1] === '$') start -= 1;
  // The word `date-time` holds a hyphen itself.
  const last = tokens.at(-1);
  if (last?.end === at && ['field', 'kind', 'func'].includes(last.type)) {
    if (text.slice(last.start, last.end).includes('-')) start = last.start;
  }
  const end = at + matchAt(WORD_OR_HYPHEN, text, at).length;
  const run = text.slice(start, end);
  while ((tokens.at(-1)?.start ?? -1) >= start) tokens.pop();
  // The run can begin inside a token: `1.5-2`, `/x/i-1`.
  const cutShort = tokens.at(-1);
  if (cutShort) cutShort.end = Math.min(cutShort.end, start);
  const message = /^\p{N}/u.test(run) ? filters.notADateOrNumber(run) : filters.hyphenInName(run);
  return { ...problem(end, message), start, isHyphen: true };
}

/** Cuts from a place on, until `isLast` says so of a token, which is not kept. */
function lex(text: string, from: number, isLast: (token: Lexeme) => boolean): Lexeme[] {
  const tokens: Lexeme[] = [];
  for (let at = from; at < text.length; ) {
    const space = matchAt(SPACE, text, at);
    if (space) {
      at += space.length;
      continue;
    }
    const token =
      text[at] === '-' && at > from && isWordBefore(text, at)
        ? readHyphen(text, at, tokens)
        : { ...readToken(text, at, tokens), start: at };
    if (isLast(token)) break;
    tokens.push(token);
    at = token.end;
  }
  return tokens;
}

/** Cuts a text into tokens. It never throws: what is no token has the type `error`. */
export const tokenize = (text: string): Lexeme[] => lex(text, 0, () => false);

// not a text: nothing, where there is no problem
const errorOf = ({ problem, start, end, isOfPattern }: Lexeme) =>
  new QueryError(problem ?? data(''), start, end, isOfPattern ? 'regex' : 'filter');

// ------------------------------------------------------------ inside a query

/** The text of a condition in a query. All places count from the start of the query. */
export interface Cut {
  /** Those of the condition, for its colours. The `)` of the call is not among them. */
  tokens: Lexeme[];
  /** Where the `)` stands that closes the call. `null`: it is not closed. */
  close: number | null;
  /** The first token that cannot be read. Errors of the grammar are not found here. */
  problem: QueryError | null;
  /** Of the old form, `r => …`: from the first name to the end of the `=>`. */
  arrow: { start: number; end: number } | null;
}

/** A word of a condition: a `$` begins a name of its own. */
const NAME = String.raw`[\p{L}_][\p{L}\p{N}_]*`;
const ARROW = new RegExp(String.raw`(\s*)(?:${NAME}|\(\s*${NAME}(?:\s*,\s*${NAME})*\s*\))\s*=>`, 'uy');

/** Cuts the condition that begins at `from`, behind the `(` of a call, up to its `)`. */
export function cut(text: string, from: number): Cut {
  let depth = 0;
  let close: number | null = null;
  const closes = ({ type, value, start }: Lexeme) => {
    if (type !== 'punct') return false;
    if (value === '(') depth += 1;
    if (value !== ')') return false;
    if (depth === 0) close = start;
    depth -= 1;
    return close !== null;
  };
  const tokens = lex(text, from, closes);
  const bad = tokens.find(({ type }) => type === 'error');
  ARROW.lastIndex = from;
  const found = ARROW.exec(text);
  const arrow = found && { start: from + (found[1] as string).length, end: ARROW.lastIndex };
  return { tokens, close, problem: bad ? errorOf(bad) : null, arrow };
}

/** What a condition in a query uses of the record and of the names around it. */
export interface Uses {
  /** `$line`. */
  line: boolean;
  /** The names that it uses. */
  names: Set<string>;
  /** Those of them that stand alone, without a step behind them. */
  alone: Set<string>;
}

export interface Reading {
  tree: Node;
  uses: Uses;
}

export interface Around {
  /** The names of the functions around the condition, the innermost first. */
  names: readonly string[];
  /** A step of the query, or a method of a list, which has a `$index` of its own. */
  place: 'step' | 'method';
}

/** Reads what `cut` has cut. Throws a `QueryError`, also when the call is not closed. */
export function readCondition(text: string, { tokens, close, problem }: Cut, around: Around): Reading {
  if (problem) throw problem;
  const uses: Uses = { line: false, names: new Set(), alone: new Set() };
  const names = new Set(around.names);
  const parser = new Parser(text, tokens, { names, uses, place: around.place, close });
  const tree = parser.parse();
  if (close === null) {
    const end = text.trimEnd().length;
    throw new QueryError(filters.missing(')'), end, end);
  }
  return { tree, uses };
}

// --------------------------------------------------------------------- tree

export type CompareOp = '==' | '!=' | '>' | '>=' | '<' | '<=';
export type TextOp = 'contains' | 'icontains' | 'startswith' | 'endswith' | 'matches';
export type MetaName = 'line' | 'bytes' | 'valid' | 'raw' | 'key' | 'index' | 'name';
export type Sign = '+' | '-' | '*' | '/' | '%';
/** Where a path begins, when it is not the item: the record, a name of a query, or a `json(…)`. */
export type Base = 'record' | { name: string } | { json: Node };
export type Literal = string | number | boolean | null | Moment;

export type Node =
  | { type: 'or' | 'and'; items: Node[] }
  | { type: 'not' | 'truthy' | 'group'; item: Node }
  | { type: 'literal'; value: Literal }
  | { type: 'regex'; pattern: Pattern }
  | { type: 'meta'; name: MetaName }
  | { type: 'path'; base?: Base; steps: Step[] }
  /** Operators of one level, from left to right. A list, so that a long row is not deep. */
  | { type: 'calculate'; first: Node; others: { sign: Sign; item: Node }[] }
  | { type: 'negate'; item: Node }
  | { type: 'call'; name: FunctionName; args: Node[] }
  | { type: 'compare'; op: CompareOp; left: Node; right: Node }
  | { type: 'text'; op: TextOp; left: Node; right: Node }
  | { type: 'in'; isNegated: boolean; left: Node; list: Literal[] }
  | { type: 'is'; isNegated: boolean; left: Node; kind: string }
  /** A text or a pattern alone: it is looked for in the raw text. */
  | { type: 'search'; for: string | Pattern };

const ISO = /^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?)?$/i;

/** The moment that an ISO date means, in milliseconds. No zone means UTC. `NaN` for any other text. */
export function momentOf(text: string): number {
  const match = ISO.exec(text);
  if (!match) return Number.NaN;
  return Date.parse(match[1] && !match[4] ? `${text}Z` : text);
}

/** Whether the month of a date has its day (Conditions reference, 14.7). `Date` runs on. */
function hasDay(date: string): boolean {
  const [year = 0, month = 0, day = 0] = date.slice(0, 10).split('-').map(Number);
  const isLeap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
  const days = month === 2 ? (isLeap ? 29 : 28) : [4, 6, 9, 11].includes(month) ? 30 : 31;
  return day <= days;
}

/** A date without quotes. */
export class Moment {
  readonly ms: number;
  constructor(text: string) {
    this.ms = momentOf(text);
  }
}

function distance(a: string, b: string): number {
  let row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++) {
      const changed = (row[j - 1] as number) + (a[i - 1] === b[j - 1] ? 0 : 1);
      next.push(Math.min((row[j] as number) + 1, (next[j - 1] as number) + 1, changed));
    }
    row = next;
  }
  return row[b.length] as number;
}

/** The known word that is close to a wrong one. */
function nearest(word: string, known: readonly string[]): string | undefined {
  const [best] = known
    .map((name) => ({ name, edits: distance(word, name) }))
    .toSorted((a, b) => a.edits - b.edits);
  if (best && best.edits <= 2 && best.edits < best.name.length) return best.name;
  return known.find((name) => name.length > 2 && word.startsWith(name));
}

const LITERALS = new Set<TokenKind>(['string', 'number', 'bool', 'null', 'date']);

/** What a condition inside of a query has beside its text. */
interface Within {
  names: ReadonlySet<string>;
  uses: Uses;
  place: 'step' | 'method';
  close: number | null;
}

/** The parts of a sum or a product, and the signs between them. */
interface Chain {
  parts: Node[];
  signs: Sign[];
}

/** One part alone is no calculation. */
function calculation({ parts, signs }: Chain): Node {
  const [first, ...rest] = parts as [Node, ...Node[]];
  if (rest.length === 0) return first;
  return { type: 'calculate', first, others: rest.map((item, at) => ({ sign: signs[at] as Sign, item })) };
}

class Parser {
  readonly #text: string;
  readonly #tokens: Lexeme[];
  readonly #within: Within | undefined;
  #at = 0;
  #depth = 0;
  /** So many arguments of `any`, `all`, `count` and `sum` behind the first are being read. */
  #items = 0;

  constructor(text: string, tokens: Lexeme[], within?: Within) {
    this.#text = text;
    this.#tokens = tokens;
    this.#within = within;
  }

  parse(): Node {
    const tree = this.#or();
    if (this.#token) this.#failLeftover(tree);
    return tree;
  }

  // ----------------------------------------------------------- the tokens

  get #token(): Lexeme | undefined {
    return this.#tokens[this.#at];
  }

  #source({ start, end }: Lexeme): string {
    return this.#text.slice(start, end);
  }

  #is(type: TokenKind, value?: string, offset = 0): boolean {
    const token = this.#tokens[this.#at + offset];
    return token?.type === type && (value === undefined || token.value === value);
  }

  #take(type: TokenKind, value?: string): Lexeme | null {
    if (!this.#is(type, value)) return null;
    this.#at += 1;
    return this.#tokens[this.#at - 1] ?? null;
  }

  /** Fails at a token, or at the end when there is none: in a query that is the `)`. */
  #fail(message: Text, token = this.#token): never {
    const close = this.#within?.close ?? null;
    const [start, end] =
      close === null ? [this.#text.trimEnd().length, this.#text.trimEnd().length] : [close, close + 1];
    throw new QueryError(message, token?.start ?? start, token?.end ?? end);
  }

  #expect(value: string): void {
    if (!this.#take('punct', value)) this.#fail(filters.missing(value));
  }

  /** Goes one level deeper. `token` is what opens the level. Who has read it goes back. */
  #enter(token: Lexeme): void {
    if (this.#depth === CONDITION_DEPTH) this.#fail(filters.nestedTooDeeply, token);
    this.#depth += 1;
  }

  #failLeftover(tree: Node): never {
    const token = this.#token as Lexeme;
    const found = this.#source(token);
    if (found === ')') this.#fail(filters.unmatchedParenthesis);
    let last = tree;
    for (;;) {
      if (last.type === 'or' || last.type === 'and') last = last.items.at(-1) as Node;
      else if (last.type === 'not') last = last.item;
      else break;
    }
    if (token.type === 'field' && last.type === 'truthy') {
      const known = ['in', 'is', 'and', 'or', ...TEXT_OPS];
      const meant = nearest(found.toLowerCase(), known);
      this.#fail(meant ? filters.unknownOperatorMeant(meant, found) : filters.unknownOperator(found));
    }
    const isQuoted = /^["']/.test(found);
    this.#fail(isQuoted ? filters.expectedAndOrBefore(found) : filters.expectedAndOrBeforeQuoted(found));
  }

  // ----------------------------------------------------------- conditions

  #or(): Node {
    const items = [this.#and()];
    while (this.#take('keyword', 'or')) items.push(this.#and());
    return items.length > 1 ? { type: 'or', items } : (items[0] as Node);
  }

  #and(): Node {
    const items = [this.#not()];
    while (this.#take('keyword', 'and')) items.push(this.#not());
    return items.length > 1 ? { type: 'and', items } : (items[0] as Node);
  }

  #not(): Node {
    const token = this.#take('keyword', 'not');
    if (!token) return this.#test();
    this.#enter(token);
    const item = this.#not();
    this.#depth -= 1;
    return { type: 'not', item };
  }

  #test(): Node {
    const left = this.#operand();
    const operator = this.#take('op');
    if (operator) {
      return { type: 'compare', op: operator.value as CompareOp, left, right: this.#operand() };
    }
    const isNegated = this.#is('keyword', 'not') && this.#is('keyword', 'in', 1);
    if (isNegated) this.#at += 1;
    if (this.#take('keyword', 'in')) return { type: 'in', isNegated, left, list: this.#list() };
    if (this.#token?.type === 'keyword' && TEXT_OPS.includes(String(this.#token.value))) {
      return this.#textTest(left);
    }
    if (this.#take('keyword', 'is')) return this.#kindTest(left);
    if (left.type === 'literal' && typeof left.value === 'string') return { type: 'search', for: left.value };
    if (left.type === 'regex') return { type: 'search', for: left.pattern };
    return left.type === 'group' ? left : { type: 'truthy', item: left };
  }

  #textTest(left: Node): Node {
    const op = this.#take('keyword')?.value as TextOp;
    const at = this.#token;
    // The pattern stands alone: nothing can be calculated with it.
    const pattern = op === 'matches' && this.#take('regex')?.pattern;
    if (pattern) return { type: 'text', op, left, right: { type: 'regex', pattern } };
    // Also one with which something is calculated.
    if (op !== 'matches' && at?.type === 'regex') this.#fail(filters.needsTextNotPattern(op), at);
    const right = this.#operand();
    if (op === 'matches') this.#fail(filters.matchesNeedsPattern, at);
    return { type: 'text', op, left, right };
  }

  #kindTest(left: Node): Node {
    const isNegated = Boolean(this.#take('keyword', 'not'));
    const token = this.#take('kind');
    if (!token) this.#fail(filters.expectedKindAfter(isNegated ? 'is not' : 'is')); // not a text: an operator
    const kind = String(token.value);
    if (!KINDS.includes(kind)) {
      const meant = nearest(kind, KINDS);
      this.#fail(meant ? filters.unknownTypeMeant(meant, kind) : filters.unknownType(kind), token);
    }
    return { type: 'is', isNegated, left, kind };
  }

  #list(): Literal[] {
    if (!this.#take('punct', '[')) this.#fail(filters.expectedList);
    const values: Literal[] = [];
    if (this.#take('punct', ']')) return values;
    do {
      // A `-` without a number behind it is no value: it is what is marked.
      if (this.#is('op', '-') && !this.#is('number', undefined, 1)) this.#fail(filters.expectedValueInList);
      const minus = this.#take('op', '-');
      const token = this.#token;
      if (!token || !LITERALS.has(token.type)) {
        this.#fail(filters.expectedValueInList);
      }
      this.#at += 1;
      const value = this.#literal(token);
      values.push(minus ? -(value as number) : value);
    } while (this.#take('punct', ','));
    this.#expect(']');
    return values;
  }

  #literal(token: Lexeme): Literal {
    if (token.type !== 'date') return token.value;
    const moment = new Moment(String(token.value));
    if (Number.isNaN(moment.ms) || !hasDay(String(token.value)))
      this.#fail(filters.notARealDate(String(token.value)), token);
    return moment;
  }

  // ------------------------------------------------------------- operands

  /**
   * A calculation: sums, products and the unary minus in one function, because every level of
   * parentheses goes through it, and the stack of a browser is not large.
   */
  #operand(): Node {
    const sum: Chain = { parts: [], signs: [] };
    let product: Chain = { parts: [], signs: [] };
    for (;;) {
      const outside = this.#depth;
      while (this.#is('op', '-')) {
        this.#enter(this.#token as Lexeme);
        this.#at += 1;
      }
      const minuses = this.#depth - outside;
      let part = this.#primary();
      for (let left = minuses; left > 0; left--) part = { type: 'negate', item: part };
      this.#depth = outside;
      product.parts.push(part);
      const token = this.#token;
      const sign = token?.type === 'op' ? (token.value as Sign) : undefined;
      if (sign === '*' || sign === '/' || sign === '%') product.signs.push(sign);
      else {
        sum.parts.push(calculation(product));
        if (sign !== '+' && sign !== '-') return calculation(sum);
        sum.signs.push(sign);
        product = { parts: [], signs: [] };
      }
      this.#at += 1;
    }
  }

  #primary(): Node {
    const token = this.#token;
    if (token && LITERALS.has(token.type)) {
      this.#at += 1;
      return { type: 'literal', value: this.#literal(token) };
    }
    const pattern = this.#take('regex')?.pattern;
    if (pattern) return { type: 'regex', pattern };
    if (token?.type === 'func') return this.#call(token);
    if (token?.type === 'meta') return this.#meta(token);
    if (token?.type === 'field' || token?.type === 'dot') return this.#path();
    const open = this.#take('punct', '(');
    if (open) {
      this.#enter(open);
      const item = this.#or();
      this.#depth -= 1;
      this.#expect(')');
      return { type: 'group', item };
    }
    const previous = this.#tokens[this.#at - 1];
    return this.#fail(
      previous ? filters.expectedValueAfter(this.#source(previous)) : filters.expectedFieldOrValue,
    );
  }

  #meta(token: Lexeme): Node {
    if (!META_FIELDS.includes(String(token.value))) {
      this.#fail(filters.unknownField(META_FIELDS.join(', '), this.#source(token)));
    }
    const name = String(token.value).slice(1) as MetaName | 'record';
    // In a method of a list the position is that in the list, and a name is missing.
    if ((name === 'index' || name === 'name') && this.#items === 0 && this.#within?.place !== 'method') {
      this.#fail(onlyInItems(`$${name}`), token); // not a text: a name
    }
    this.#at += 1;
    if (name === 'record') return { type: 'path', base: 'record', steps: this.#steps([], token.end) };
    if (name === 'line' && this.#within) this.#within.uses.line = true;
    return { type: 'meta', name };
  }

  #call(token: Lexeme): Node {
    this.#at += 1;
    const written = String(token.value);
    if (!Object.hasOwn(FUNCTIONS, written)) {
      const meant = nearest(written, Object.keys(FUNCTIONS));
      const source = this.#source(token);
      this.#fail(
        meant ? filters.unknownFunctionMeant(meant, source) : filters.unknownFunction(source),
        token,
      );
    }
    const name = written as FunctionName;
    const wanted = FUNCTIONS[name].args;
    this.#expect('(');
    const args: Node[] = [];
    this.#enter(token);
    if (!this.#is('punct', ')')) {
      do {
        // Behind the first argument of these `$index` and `$name` speak of an item of it.
        const isOfItem = OVER_ITEMS.has(name) && args.length > 0;
        this.#items += isOfItem ? 1 : 0;
        args.push(this.#or());
        this.#items -= isOfItem ? 1 : 0;
      } while (this.#take('punct', ','));
    }
    this.#depth -= 1;
    this.#expect(')');
    if (args.length !== wanted.length)
      this.#fail(filters.functionSignature(name, `${name}(${wanted.join(', ')})`), token);
    const call: Node = {
      type: 'call',
      name,
      args: args.map((arg, i) => this.#argument(arg, wanted[i], token)),
    };
    if (name !== 'json') return call;
    // Steps can touch the `)` of `json`, and of no other function.
    const close = this.#tokens[this.#at - 1] as Lexeme;
    const steps = this.#steps([], close.end);
    return steps.length > 0 ? { type: 'path', base: { json: call }, steps } : call;
  }

  /** A path or a text alone is a value here, and no test. */
  #argument(node: Node, wanted: Argument | undefined, token: Lexeme): Node {
    if (wanted === 'condition') return node;
    let value = node;
    if (node.type === 'truthy') value = node.item;
    else if (node.type === 'search' && typeof node.for === 'string')
      value = { type: 'literal', value: node.for };
    // A pattern alone is no text search here, and counts as missing.
    else if (node.type === 'search' && typeof node.for !== 'string')
      value = { type: 'regex', pattern: node.for };
    // `json(…)` is a path without steps too: whether the text is JSON.
    const isPath = value.type === 'path' || (value.type === 'call' && value.name === 'json');
    if (wanted === 'path' && !isPath) this.#fail(filters.needsFieldName(String(token.value)), token);
    return value;
  }

  #path(): Node {
    const first = this.#take('field');
    if (first) {
      const name = String(first.value);
      if (!this.#within?.names.has(name)) return { type: 'path', steps: this.#steps([name], first.end) };
      const steps = this.#steps([], first.end);
      this.#within.uses.names.add(name);
      if (steps.length === 0) this.#within.uses.alone.add(name);
      return { type: 'path', base: { name }, steps };
    }
    const dot = this.#token as Lexeme;
    if (this.#nameFollowsDot()) return { type: 'path', steps: this.#steps([], dot.start) };
    this.#at += 1;
    // `.` alone is the record itself, or the item. Positions can touch it: `.[0]`.
    const hasPosition = this.#is('punct', '[') && this.#token?.start === dot.end;
    return { type: 'path', steps: hasPosition ? this.#steps([], dot.end) : [] };
  }

  /** The steps that touch each other and what ends at `end`. */
  #steps(steps: Step[], start: number): Step[] {
    let end = start;
    for (;;) {
      if (this.#token?.start !== end) return steps;
      if (this.#is('dot')) {
        const name = this.#nameFollowsDot();
        if (!name) this.#fail(filters.expectedFieldName);
        this.#at += 2;
        steps.push(String(name.value));
      } else if (this.#take('punct', '[')) {
        steps.push(this.#bracket());
      } else {
        return steps;
      }
      end = this.#tokens[this.#at - 1]?.end ?? end;
    }
  }

  #nameFollowsDot(): Lexeme | null {
    const name = this.#tokens[this.#at + 1];
    if (!this.#is('dot') || !name || name.start !== this.#token?.end) return null;
    return name.type === 'field' || name.type === 'string' ? name : null;
  }

  #bracket(): Step {
    if (this.#take('punct', ']')) return EACH;
    if (this.#take('punct', '*') || this.#take('op', '*')) {
      this.#expect(']');
      return EACH;
    }
    const first = this.#token;
    const minus = this.#is('op', '-') && this.#is('number', undefined, 1) && this.#take('op');
    const position = this.#take('number');
    if (!position || !Number.isInteger(position.value)) {
      // What stands first is marked, a sign together with its number.
      const marked = first && minus && position ? { ...first, end: position.end } : first;
      this.#fail(filters.expectedPosition, marked);
    }
    this.#expect(']');
    return (minus ? -1 : 1) * (position.value as number);
  }
}

/** Reads a condition. Throws a `QueryError`. */
export function parse(text: string): Node {
  const tokens = tokenize(text);
  const bad = tokens.find(({ type }) => type === 'error');
  if (bad) throw errorOf(bad);
  return new Parser(text, tokens).parse();
}

// --------------------------------------------------------------- completion

/** What completion needs of a profile, and of the container: only a member has a `$key`. */
export type Known = Pick<ProfileGetAnswer, 'whole'> & { fields: KnownField[]; kind: ViewKind };

const PATH_TOKENS = new Set<TokenKind>(['field', 'dot', 'meta', 'func', 'keyword', 'bool', 'null', 'kind']);
/** Behind the `)` of these an operator stands. */
const VALUE_CALLS = new Set<unknown>([
  'len',
  'type',
  'lower',
  'upper',
  'count',
  'sum',
  'number',
  'text',
  'json',
]);
const OPERATOR_DETAIL: Record<string, Text> = {
  '==': filterSyntax.wordEqual,
  '!=': filters.opIsNot,
  '>': filters.opGreater,
  '>=': filters.opAtLeast,
  '<': filters.opLess,
  '<=': filters.opAtMost,
  in: filters.opIsOneOf,
  contains: filters.opHolds,
  startswith: filters.opBeginsWith,
  endswith: filters.opEndsWith,
  matches: filterBar.regularExpression,
  is: filters.opTypeOrFormat,
  '== null': filters.opIsNull,
};
const BADGES: Record<ValueType, Text> = {
  string: filters.typeStr,
  number: filters.typeNum,
  integer: filters.typeInt,
  boolean: filters.typeBool,
  null: filters.typeNull,
  array: filters.typeArr,
  object: filters.typeObj,
};

type Offer = Omit<Completion, 'from' | 'to'>;

/** What is known of a field or a value. A `detail` stands in the place of its type and share. */
export type KnownField = Field & { detail?: string };

/** What completion needs of a condition that stands inside of a query. */
export interface Inside {
  /** Where the condition begins, behind the `(`. */
  from: number;
  place: 'step' | 'method';
  /** `.` is the record of the file: a step with nothing but `filter` before it. */
  isRecord: boolean;
  /** The names of the functions around it, the innermost first, each once. */
  names: readonly { name: string; detail: Text; fields: KnownField[]; value?: KnownField }[];
  /** The fields of the profile, which stand behind `$record.`. */
  record: KnownField[];
  /** What is known of `.` itself. */
  value?: KnownField;
}

/** `[0]` is `[*]` here, because a profile does not tell items apart. */
type FieldStep = string | typeof EACH;

/** What is known of a value: its fields with their steps, and itself without one. */
type Shape = readonly { steps: readonly FieldStep[]; field: KnownField }[];

/** Where a path begins: at `.`, at `$record` or at a name of the query. */
const HERE = '';
const RECORD = '$record';

/** What a comparison is about: a path, a `$` name, or `null` for anything else. */
type Subject = { root: string; steps: FieldStep[] } | { meta: string } | null;

type Place =
  | { name: 'operand' | 'connector' | 'kind' }
  | { name: 'operator'; subject: Subject }
  | { name: 'value'; subject: Subject; op: string; asList: boolean };

/** To the items of a list, or to the values of an object. */
const ITEMS = Symbol('items');
type Way = FieldStep | typeof ITEMS;

/** Where paths start at the cursor: behind the `,` of a call at the items of its first argument. */
interface Scope {
  /** `null`: at nothing that a profile could know. */
  way: { root: string; steps: readonly Way[] } | null;
  isOfItem: boolean;
}

/** The unfinished word, path or text that touches the cursor. */
interface Typed {
  from: number;
  /** A text of its own is without its quotes. */
  text: string;
  tokens: Lexeme[];
  isText: boolean;
}

/** What can stand at the cursor, and all that is needed to find it. */
interface Cursor {
  typed: Typed;
  scope: Scope;
  shapes: ReadonlyMap<string, Shape>;
  profile: Known;
  inside: Inside | undefined;
}

/**
 * What can stand at the cursor. Only the text before it counts. `profile.fields` are those of
 * the value that the condition looks at.
 */
export function complete(text: string, cursor: number, profile: Known, inside?: Inside): Completion[] {
  const tokens = lex(text.slice(0, cursor), inside?.from ?? 0, () => false);
  const typed = typedPart(tokens, text, cursor);
  const before = tokens.slice(0, tokens.length - typed.tokens.length);
  const names = new Set(inside?.names.map(({ name }) => name));
  const shapes = new Map([
    [HERE, shapeOf(profile.fields, inside?.value)],
    [RECORD, shapeOf(inside?.record ?? profile.fields)],
    ...(inside?.names ?? []).map(({ name, fields, value }) => [name, shapeOf(fields, value)] as const),
  ]);
  const at: Cursor = { typed, scope: scopeOf(before, names), shapes, profile, inside };
  const place = placeOf(before, names);
  // What a field is compared with can be another one, which is asked for by name.
  const isNamed = place.name === 'value' && !typed.isText && takesOperand(place) && typedRoot(at) !== HERE;
  if (place.name === 'operand' || isNamed) {
    const offers = operands(at, isDirectlyInCall(before) ? '' : ' ');
    if (place.name === 'operand' && offers.length === 0 && typed.tokens.length > 0) {
      // A whole name: what comes next, with a space before it.
      const path = stepsOf(typed.tokens, names);
      const isKnown = path && fieldAt(at, path.root, path.steps);
      const operators = isKnown ? operatorsFor(at, path) : [];
      return operators.map((op) => ({ ...operatorOffer(' ')(op), from: cursor, to: cursor }));
    }
    return offers.map((offer) => ({ ...offer, from: typed.from, to: cursor }));
  }
  return offersFor(place, at).map((offer) => ({ ...offer, from: typed.from, to: cursor }));
}

// ------------------------------------------------------------------- paths

const STEP_OF_PATH = /\[\]|\.?(?:"(?:[^"\\]|\\.)*"|[\p{L}_][\p{L}\p{N}_]*)/gsu;

/** The steps of a path as a profile writes it: `items[].price`, `."user-agent"`. */
function stepsOfPath(path: string): FieldStep[] {
  return Array.from(path.matchAll(STEP_OF_PATH), ([step]) => {
    if (step === '[]') return EACH;
    const name = step.replace(/^\./, '');
    return name.startsWith('"') ? (JSON.parse(name) as string) : name;
  });
}

/** The same steps as a path again. */
const pathOfSteps = (steps: readonly FieldStep[]): string =>
  steps.reduce<string>(
    (path, step) => (step === EACH ? `${path}[]` : behindPath(path, pathText([step]))),
    '',
  );

/** Puts a path behind another one, or behind a name. Its own beginning can be a dot or a bracket. */
const behindPath = (start: string, path: string): string =>
  start === '' || /^[.[]/.test(path) ? start + path : `${start}.${path}`;

const shapes = new WeakMap<readonly KnownField[], Shape>();

function shapeOf(fields: readonly KnownField[], value?: KnownField): Shape {
  let shape = shapes.get(fields);
  if (!shape) {
    shape = fields.map((field) => ({ steps: stepsOfPath(field.path), field }));
    shapes.set(fields, shape);
  }
  return value ? [{ steps: [], field: value }, ...shape] : shape;
}

/** What is left of a path behind the way to a place, or `null` when it does not lead there. */
function behindWay(steps: readonly FieldStep[], way: readonly Way[]): readonly FieldStep[] | null {
  if (steps.length < way.length) return null;
  return way.every((one, at) => one === ITEMS || one === steps[at]) ? steps.slice(way.length) : null;
}

const isSame = (a: readonly FieldStep[], b: readonly FieldStep[]): boolean =>
  a.length === b.length && a.every((step, i) => step === b[i]);

/** What is known at a beginning, and the way there. */
function fromRoot({ shapes, scope }: Cursor, root: string): { shape: Shape; way: readonly Way[] } {
  if (root !== HERE) return { shape: shapes.get(root) ?? [], way: [] };
  return { shape: (scope.way && shapes.get(scope.way.root)) ?? [], way: scope.way?.steps ?? [] };
}

/** The field that steps lead to. One that only a query has made is none. */
function fieldAt(at: Cursor, root: string, steps: readonly FieldStep[]): KnownField | undefined {
  const { shape, way } = fromRoot(at, root);
  const found = shape.find((one) => {
    const rest = behindWay(one.steps, way);
    return rest !== null && isSame(rest, steps);
  });
  return found?.field.detail === undefined ? found?.field : undefined;
}

// ------------------------------------------------------- the typed part, the place

const isQuoted = (token: Lexeme, text: string) => /["']/.test(text[token.start] ?? '');

function typedPart(tokens: Lexeme[], text: string, cursor: number): Typed {
  const last = tokens.at(-1);
  const none = { from: cursor, text: '', tokens: [], isText: false };
  if (last?.end !== cursor) return none;
  const typed = (count: number): Typed => {
    const those = tokens.slice(-count);
    const from = those[0]?.start ?? cursor;
    return { from, text: text.slice(from, cursor), tokens: those, isText: false };
  };
  if (isQuoted(last, text)) {
    // Quotes behind a dot are a part of a path.
    const path = typed(pathLength(tokens));
    if (path.tokens.length > 1) return path;
    const quote = path.text[0] as string;
    const inner = path.text.slice(1);
    return { ...path, text: inner.endsWith(quote) ? inner.slice(0, -1) : inner, isText: true };
  }
  if (last.type === 'number') {
    const sign = tokens.at(-2);
    return typed(sign?.end === last.start && isSign(tokens, tokens.length - 2) ? 2 : 1);
  }
  if (!PATH_TOKENS.has(last.type) || /^[!&|]/.test(text.slice(last.start))) return none;
  return typed(pathLength(tokens));
}

/** How many tokens at the end of the list are one path. */
function pathLength(tokens: readonly Lexeme[]): number {
  let first = tokens.length - 1;
  while (first > 0 && joins(tokens, first)) first -= 1;
  return tokens.length - first;
}

/** Whether the token at `at` goes on with the path of the one before it. */
function joins(tokens: readonly Lexeme[], at: number): boolean {
  const [previous, current] = [tokens[at - 1], tokens[at]];
  if (!previous || !current || previous.end !== current.start) return false;
  if (previous.type !== 'dot' && (current.type === 'dot' || isPunct(current, '['))) {
    // Quotes are a part of a path only behind a dot.
    if (previous.type === 'string') return joins(tokens, at - 1);
    return previous.type === 'field' || isPunct(previous, ']') || previous.value === RECORD;
  }
  const isMinus = (token: Lexeme) => token.type === 'op' && token.value === '-';
  if (isPunct(current, ']')) {
    return isPunct(previous, '[') || isPunct(previous, '*') || previous.type === 'number';
  }
  if (isPunct(current, '*') || isMinus(current)) return isPunct(previous, '[');
  if (current.type !== 'number') return previous.type === 'dot';
  return isPunct(previous, '[') || (isMinus(previous) && joins(tokens, at - 1));
}

const isArithmetic = (token: Lexeme | undefined) =>
  token?.type === 'op' && ARITHMETIC.has(String(token.value));

/** Whether the token at `at` is a `-` that is a sign and not a subtraction. */
function isSign(tokens: readonly Lexeme[], at: number): boolean {
  const before = tokens[at - 1];
  return (
    tokens[at]?.value === '-' &&
    (!before || before.type === 'op' || before.type === 'keyword' || /^[([,]$/.test(String(before.value)))
  );
}

const isPunct = (token: Lexeme | undefined, value: string) =>
  token?.type === 'punct' && token.value === value;

/** What may come next, from the finished tokens before it (Conditions reference, 13.2). */
function placeOf(before: Lexeme[], names: ReadonlySet<string>): Place {
  const last = before.at(-1);
  if (!last) return { name: 'operand' };
  if (followsIs(before)) return { name: 'kind' };
  const comparing = (tokens: Lexeme[], op: string, asList = false): Place => ({
    ...{ name: 'value', subject: subjectAtEnd(tokens, names), op, asList },
  });
  const list = openList(before);
  if (list >= 0) return comparing(before.slice(0, list - 1), '[');
  const word = String(last.value);
  const others = before.slice(0, -1);
  if (last.type === 'keyword' && word === 'in') return comparing(others, word, true);
  if (isArithmetic(last)) return { name: 'operand' };
  if (last.type === 'op' || (last.type === 'keyword' && TEXT_OPS.includes(word)))
    return comparing(others, word);
  if (last.type === 'keyword' || isPunct(last, '(') || isPunct(last, ',')) return { name: 'operand' };
  if (isPunct(last, ')')) {
    const isValue = VALUE_CALLS.has(callClosedAtEnd(before));
    return isValue ? { name: 'operator', subject: null } : { name: 'connector' };
  }
  // A position is typed after `[`, and none is offered.
  if (isCompared(before) || isPunct(last, '[')) return { name: 'connector' };
  const subject = subjectAtEnd(before, names);
  // A `$` name that does not exist is still the left side of a test.
  const isLeft = subject || last.type === 'meta' || isBehindJson(before);
  return isLeft ? { name: 'operator', subject } : { name: 'connector' };
}

/** Whether a value can stand here, and not only a list or a pattern. */
const takesOperand = ({ op }: { op: string }): boolean => !['in', '[', 'matches'].includes(op);

/** In `a < b |` and `a < 1 + b |` the path at the end is of the right side already. */
function isCompared(tokens: Lexeme[]): boolean {
  const before = tokens.slice(0, tokens.length - pathLength(tokens));
  if (before.at(-1)?.type !== 'op') return false;
  let depth = 0;
  for (const token of before.toReversed()) {
    if (isPunct(token, ')')) depth += 1;
    else if (isPunct(token, '(') && depth > 0) depth -= 1;
    else if (depth > 0) continue;
    else if (isPunct(token, '(') || isPunct(token, ',') || token.type === 'keyword') return false;
    else if (token.type === 'op' && !isArithmetic(token)) return true;
  }
  return false;
}

/** Whether the tokens end in steps behind the `)` of `json`. What stands there is not known. */
function isBehindJson(tokens: Lexeme[]): boolean {
  const before = tokens.slice(0, tokens.length - pathLength(tokens));
  const [last, first] = [before.at(-1), tokens[before.length]];
  if (!isPunct(last, ')') || last?.end !== first?.start) return false;
  return (first?.type === 'dot' || isPunct(first, '[')) && callClosedAtEnd(before) === 'json';
}

/** The place of the `[` of a list after `in` that is still open, or -1. */
function openList(tokens: Lexeme[]): number {
  const at = tokens.findLastIndex((token) => isPunct(token, '[') || isPunct(token, ']'));
  const before = tokens[at - 1];
  return isPunct(tokens[at], '[') && before?.type === 'keyword' && before.value === 'in' ? at : -1;
}

/** The function whose `)` is the last token. */
function callClosedAtEnd(tokens: Lexeme[]): unknown {
  let depth = 0;
  for (let i = tokens.length - 1; i > 0; i--) {
    if (isPunct(tokens[i], ')')) depth += 1;
    if (!isPunct(tokens[i], '(')) continue;
    depth -= 1;
    if (depth === 0) return tokens[i - 1]?.type === 'func' ? tokens[i - 1]?.value : null;
  }
  return null;
}

/** What the tokens end with. A `not` behind it, as in `level not in`, is left out. */
function subjectAtEnd(tokens: Lexeme[], names: ReadonlySet<string>): Subject {
  const last = tokens.at(-1);
  const end = last?.type === 'keyword' && last.value === 'not' ? tokens.slice(0, -1) : tokens;
  if (end.length === 0 || isBehindJson(end)) return null;
  const path = end.slice(-pathLength(end));
  const [first] = path;
  if (path.length === 1 && first?.type === 'meta' && first.value !== RECORD) {
    const name = String(first.value);
    return META_FIELDS.includes(name) ? { meta: name } : null;
  }
  return stepsOf(path, names);
}

/** Where a path begins, and its steps. `null` when the tokens are not one finished path. */
function stepsOf(
  path: readonly Lexeme[],
  names: ReadonlySet<string>,
): { root: string; steps: FieldStep[] } | null {
  const [first] = path;
  const isRecord = first?.type === 'meta' && first.value === RECORD;
  if (!isRecord && first?.type !== 'field' && first?.type !== 'dot') return null;
  const isName = first.type === 'field' && names.has(String(first.value));
  const root = isRecord ? RECORD : isName ? String(first.value) : HERE;
  const rest = root === HERE ? path : path.slice(1);
  // A `.` alone is the value itself.
  if (rest.at(-1)?.type === 'dot' && (rest.length > 1 || root !== HERE)) return null;
  const steps: FieldStep[] = [];
  let isOpen = false;
  for (const token of rest) {
    if (token.type === 'error') return null;
    if (token.type === 'field' || token.type === 'string') steps.push(String(token.value));
    else if (isPunct(token, '[')) isOpen = true;
    else if (isPunct(token, ']')) {
      isOpen = false;
      steps.push(EACH);
    }
  }
  return isOpen ? null : { root, steps };
}

/** Behind the `,` of `any(items, …)` the paths start at the items of `items`, in a call at theirs. */
function scopeOf(tokens: readonly Lexeme[], names: ReadonlySet<string>): Scope {
  /** `start`: where the first argument begins, until its comma. */
  const open: { isOverItems: boolean; around: Scope; start: number | null }[] = [];
  let scope: Scope = { way: { root: HERE, steps: [] }, isOfItem: false };
  let brackets = 0;
  for (const [at, token] of tokens.entries()) {
    if (isPunct(token, '(')) {
      const name = tokens[at - 1];
      const isOverItems = name?.type === 'func' && OVER_ITEMS.has(name.value);
      open.push({ isOverItems, around: scope, start: at + 1 });
    } else if (isPunct(token, ')')) scope = open.pop()?.around ?? scope;
    else if (isPunct(token, '[')) brackets += 1;
    else if (isPunct(token, ']')) brackets = Math.max(brackets - 1, 0);
    else if (isPunct(token, ',') && brackets === 0) {
      const call = open.at(-1);
      if (!call?.isOverItems || call.start === null) continue;
      const items = wayToItems(tokens.slice(call.start, at), names);
      call.start = null;
      const { way: around } = scope;
      let way = items;
      if (items?.root === HERE) way = around && { ...around, steps: [...around.steps, ...items.steps] };
      scope = { way, isOfItem: true };
    }
  }
  return scope;
}

/** The way to the items of a list or an object, when that is a path alone. */
function wayToItems(tokens: Lexeme[], names: ReadonlySet<string>): Scope['way'] {
  if (tokens.length === 0 || pathLength(tokens) < tokens.length) return null;
  const path = stepsOf(tokens, names);
  if (!path) return null;
  // The values of a path with `[*]` are the items themselves.
  const isFan = tokens.some(
    (token, at) => isPunct(token, '*') || (isPunct(token, ']') && isPunct(tokens[at - 1], '[')),
  );
  return { root: path.root, steps: isFan ? path.steps : [...path.steps, ITEMS] };
}

/** Just after `len(` and the like, where a space would be in the way. */
const isDirectlyInCall = (tokens: Lexeme[]) => isPunct(tokens.at(-1), '(') && tokens.at(-2)?.type === 'func';

// ------------------------------------------------------------------ offers

const operatorOffer =
  (before: string) =>
  (op: string): Offer => ({
    label: op,
    insert: `${before}${op} `,
    kind: 'operator',
    detail: OPERATOR_DETAIL[op] ?? '',
  });

function offersFor(place: Place, at: Cursor): Offer[] {
  const { typed } = at;
  const needle = typed.text.toLowerCase();
  const goesOn = (word: string) => word.startsWith(needle) && word !== needle;
  switch (place.name) {
    case 'operand':
      return operands(at, ' ');
    case 'operator':
      return operatorsFor(at, place.subject).filter(goesOn).map(operatorOffer(''));
    case 'connector':
      // Nothing after a finished condition, so that Enter applies it.
      return ['and', 'or']
        .filter((word) => needle !== '' && goesOn(word))
        .map((word) => ({
          ...{ label: word, insert: `${word} `, kind: 'operator' as const },
          detail: word === 'and' ? filters.bothMustPass : filters.eitherMayPass,
        }));
    case 'kind':
      return KINDS.filter(goesOn).map((kind) => ({ label: kind, insert: kind, kind: 'type', detail: '' }));
    case 'value': {
      const values = valuesFor(place, at)
        .filter(({ value }) => {
          const asText = value.startsWith('"') ? (JSON.parse(value) as string) : value;
          return asText.toLowerCase().includes(needle) && asText !== typed.text;
        })
        .map(({ value, detail }) => ({
          ...{ label: value, insert: place.asList ? `[${value}]` : value, kind: 'value' as const, detail },
        }));
      // A text in quotes is no field, and a list and a pattern hold none.
      return typed.isText || !takesOperand(place) ? values : [...values, ...fieldsToCompare(place, at)];
    }
  }
}

/** `$record` or a name that the typed part begins with, when steps have begun behind it. */
function typedRoot({ typed, shapes }: Cursor): string {
  const end = typed.text.search(/[.[]/);
  if (end <= 0) return HERE;
  const start = typed.text.slice(0, end);
  if (start.toLowerCase() === RECORD) return RECORD;
  return shapes.has(start) ? start : HERE;
}

/** A field with its path from a place, and the steps of that. */
type Reached = { path: string; first: FieldStep; steps: readonly FieldStep[]; field: KnownField };

/** The fields that can be named behind a beginning, with their paths from there. */
function fieldsFrom(at: Cursor, root: string): Reached[] {
  const { shape, way } = fromRoot(at, root);
  // The members of an object can have the same fields: each path is there once.
  const found = new Map<string, Reached>();
  for (const { steps, field } of shape) {
    const rest = behindWay(steps, way);
    // Inside of a call only the members of the items are offered.
    if (!rest || rest.length === 0 || (way.length > 0 && rest[0] === EACH)) continue;
    const path = way.length > 0 ? pathOfSteps(rest) : field.path;
    if (!found.has(path)) found.set(path, { path, first: rest[0] as FieldStep, steps: rest, field });
  }
  return [...found.values()];
}

/** Whether a word is read as a name. A word of the language, such as `and`, stays that. */
function isOneName(word: string): boolean {
  const [token, ...others] = tokenize(word);
  return token?.type === 'field' && others.length === 0;
}

/** The offer of a field. `start` is what stands for the root that its path begins at. */
function fieldOffer(
  { profile, inside }: Cursor,
  root: string,
  start: string,
  space: string,
): (field: Reached) => Offer {
  /** Without its dot a path would be a name of the query, or begin with a bracket. */
  const ofItem = (path: string, first: FieldStep) => {
    const isOther = first === EACH || inside?.names.some(({ name }) => name === first);
    return isOther && !path.startsWith('.') ? `.${path}` : path;
  };
  return ({ path, first, field }) => {
    const label = root === HERE ? ofItem(path, first) : behindPath(start, path);
    // not a text: a path as it is written
    const detail = field.detail ?? `${badgeOf(field)} · ${shareOf(field.presence, profile)}`;
    return { label, insert: label + space, kind: 'field', detail };
  };
}

/** Fields, functions and `$` names. Behind `$record.` and a name of the query only fields. */
function operands(at: Cursor, space: string): Offer[] {
  const { typed, profile, inside, scope } = at;
  const root = typedRoot(at);
  const start = typed.text.slice(0, root.length);
  const written = typed.text.toLowerCase().replaceAll('[*]', '[]').slice(root.length);
  const needle = written.replace(/^\./, '');
  const starts = (text: string) => text.toLowerCase().startsWith(needle);
  const fields = fieldsFrom(at, root).filter(({ path }) => {
    const lower = path.toLowerCase();
    return lower !== needle && lower !== written && lower.split('.').concat(lower).some(starts);
  });
  // Those that start with the typed text come before those with a later part that does.
  const offered = [
    ...fields.filter(({ path }) => starts(path)),
    ...fields.filter(({ path }) => !starts(path)),
  ].map(fieldOffer(at, root, start, space));
  if (root !== HERE) return offered;

  // A dot at the start says that no name is meant.
  const names = (written.startsWith('.') ? [] : (inside?.names ?? []))
    .filter(({ name }) => starts(name) && name.toLowerCase() !== needle && isOneName(name))
    .map(({ name, detail }): Offer => ({ label: name, insert: name + space, kind: 'field', detail }));
  const functions = Object.entries(FUNCTIONS).filter(([name]) => starts(name));
  const isOffered: Record<string, boolean> = {
    $record: scope.isOfItem || inside?.isRecord === false,
    $index: scope.isOfItem || inside?.place === 'method',
    $name: isOverObject(at),
    $key: profile.kind === 'object',
  };
  const meta = Object.entries(META_DETAIL)
    // Steps follow `$record.`, so no space does.
    .map(([name, detail]) => ({ name, label: name === RECORD ? `${name}.` : name, detail }))
    .filter(({ name, label }) => isOffered[name] !== false && label !== needle)
    .filter(({ label }) => starts(label) || starts(label.slice(1)))
    .toSorted((a, b) => Number(ITEM_META.has(b.name)) - Number(ITEM_META.has(a.name)));
  return [
    ...names,
    ...offered,
    ...functions.map(
      ([name, { args, detail }]): Offer => ({
        // not a text: a function as it is written
        ...{ label: `${name}(${args.join(', ')})`, insert: `${name}(`, kind: 'function', detail },
      }),
    ),
    ...meta.map(
      ({ name, label, detail }): Offer => ({
        ...{ label, insert: name === RECORD ? label : label + space, kind: 'record', detail },
      }),
    ),
  ];
}

/**
 * The fields that a value can be compared with, those of its type first (Conditions reference,
 * section 13.3).
 */
function fieldsToCompare(place: Extract<Place, { name: 'value' }>, at: Cursor): Offer[] {
  const { typed, scope, inside } = at;
  const written = typed.text.toLowerCase().replaceAll('[*]', '[]');
  const needle = written.replace(/^\./, '');
  const types = typesBeside(place, at);
  let left = place.subject && 'root' in place.subject ? place.subject : null;
  // Where `.` is the record, both are the same.
  const isAtRecord = !scope.isOfItem && inside?.isRecord !== false;
  if (left?.root === RECORD && isAtRecord) left = { ...left, root: HERE };
  // A path that begins with a dot is one of the item.
  const other = left && left.root !== HERE && !written.startsWith('.') ? [left.root] : [];

  const offers = [HERE, ...other].flatMap((root) => {
    const offerOf = fieldOffer(at, root, root, ' ');
    return fieldsFrom(at, root).flatMap((reached) => {
      const lower = reached.path.toLowerCase();
      const isWhole = lower.startsWith(needle);
      const fits = isWhole || lower.split('.').some((part) => part.startsWith(needle));
      const isLeft = left?.root === root && isSame(left.steps, reached.steps);
      if (!fits || lower === needle || isLeft) return [];
      const seen = reached.field.detail === undefined ? reached.field.types : [];
      const isAlike = seen.some(({ type }) => types.has(type));
      return [{ rank: (isAlike ? 0 : 2) + (isWhole ? 0 : 1), offer: offerOf(reached) }];
    });
  });
  // It keeps the order of those that are equal.
  const sorted = offers.toSorted((a, b) => a.rank - b.rank).slice(0, COMPLETED_FIELDS);
  return sorted.map(({ offer }) => offer);
}

/** The types that a value can have that is compared here. None when nothing is known. */
function typesBeside({ subject, op }: Extract<Place, { name: 'value' }>, at: Cursor): Set<ValueType> {
  if (TEXT_OPS.includes(op)) return new Set(['string']);
  if (!subject) return new Set();
  if ('meta' in subject) {
    if (subject.meta === '$valid') return new Set(['boolean']);
    const isNumber = ['$line', '$bytes', '$index'].includes(subject.meta);
    return new Set(isNumber ? ['integer', 'number'] : ['string']);
  }
  const seen = fieldAt(at, subject.root, subject.steps)?.types ?? [];
  const types = new Set(seen.map(({ type }) => type).filter((type) => type !== 'null'));
  // Whole and other numbers are one type.
  return types.has('integer') || types.has('number') ? types.add('integer').add('number') : types;
}

/** Whether the innermost call goes over the members of an object, as far as the fields tell. */
function isOverObject(at: Cursor): boolean {
  const { shape, way } = fromRoot(at, HERE);
  if (way.at(-1) !== ITEMS) return false;
  return shape.some(({ steps, field }) => {
    const rest = behindWay(steps, way.slice(0, -1));
    if (rest?.length === 0)
      return field.detail === undefined && field.types.some(({ type }) => type === 'object');
    return typeof rest?.[0] === 'string';
  });
}

/** A share of a sample that holds every record is exact. */
const shareOf = (share: number, { whole }: Known) => (whole ? formatPercent(share) : formatShare(share));

function operatorsFor(at: Cursor, subject: Subject): string[] {
  const meta = subject && 'meta' in subject ? subject.meta : '';
  if (meta === '$valid') return ['==', '!='];
  if (['$line', '$bytes', '$index'].includes(meta)) return ['>', '>=', '<', '<=', '==', '!=', 'in'];
  if (meta === '$raw') return ['contains', 'matches', 'startswith', 'endswith'];
  if (meta === '$key' || meta === '$name')
    return ['==', '!=', 'contains', 'startswith', 'endswith', 'matches', 'in'];
  const field = subject && 'root' in subject ? fieldAt(at, subject.root, subject.steps) : undefined;
  // An unknown field is treated as one with texts and numbers.
  const types = new Set<ValueType>(field?.types.map(({ type }) => type) ?? ['string', 'number']);
  const isNumber = types.has('number') || types.has('integer');
  const isText = types.has('string');
  return [
    ...['==', '!='],
    ...(isNumber ? ['>', '>=', '<', '<='] : []),
    ...(isText || types.has('array') ? ['contains'] : []),
    ...(isText ? ['startswith', 'endswith', 'matches'] : []),
    ...(isText || isNumber ? ['in'] : []),
    ...['is', '== null'],
  ];
}

/** Values as JSON text. */
function valuesFor(
  { subject, op }: Extract<Place, { name: 'value' }>,
  at: Cursor,
): { value: string; detail: string }[] {
  if (op === 'matches' || !subject) return [];
  if ('meta' in subject) {
    if (subject.meta !== '$valid') return [];
    return [
      { value: 'false', detail: filterBar.brokenLines },
      { value: 'true', detail: filters.readableRecords },
    ];
  }
  const field = fieldAt(at, subject.root, subject.steps);
  if (!field) return [];
  const values = field.top.map(({ value, share }) => ({ value, detail: shareOf(share, at.profile) }));
  if (field.numbers && values.length === 0 && at.typed.text === '') {
    const { min, median, p95, max } = field.numbers;
    values.push(
      { value: min, detail: filters.minimum },
      { value: median, detail: filters.median },
      { value: p95, detail: filters.p95 },
      { value: max, detail: filters.maximum },
    );
  }
  return TEXT_OPS.includes(op) ? values.filter(({ value }) => value.startsWith('"')) : values;
}

/** Three letters for the type; `mix` when there is more than one beside `null`. */
function badgeOf({ types }: Field): string {
  const real = types.filter(({ type }) => type !== 'null');
  if (real.length > 1) return filters.typeMix;
  const type = (real[0] ?? types[0])?.type;
  return type ? BADGES[type] : '';
}
