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
// 11. Patterns have the syntax of the browser, with look-around and back-references.
// 12. The flags are `i m s u v d`; `g` and `y` are ignored, and `x` is an error.
// 13. In patterns a character is a UTF-16 unit, and `\d` and `\w` are ASCII.
// 14. There is one message for every wrong pattern, but for a flag that neither knows.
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
import type { Text } from '../text.ts';
import * as filterBar from '../texts/filter_bar.ts';
import * as filters from '../texts/filters.ts';
import { CONDITION_DEPTH, CONDITION_PATTERN_MAX_BYTES } from './limits.ts';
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
  readonly code: 'filter' | 'regex';
  readonly start: number;
  readonly end: number;

  constructor(message: string, start: number, end: number, code: 'filter' | 'regex' = 'filter') {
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

interface Lexeme extends Token {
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
const PLAIN_PATTERN_BYTES = 256 * 1024;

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

/** Those of the browser, and `x`, which the program knows. */
const FLAGS = 'dgimsuvxy';

/** Whether an expression, without its slashes and flags, is refused for its length. */
function isTooLong(source: string): boolean {
  const length = utf8Length(source);
  return length > PLAIN_PATTERN_BYTES || (length > CONDITION_PATTERN_MAX_BYTES && !isPlain(source));
}

const badPattern = (end: number, message: Text): Read => ({ ...problem(end, message), isOfPattern: true });

/** What a caller refuses a pattern for, by its body as written. `null`: it takes it. */
export type PatternLimit = (body: string) => Text | null;

/** The limit of a condition. */
const ofCondition: PatternLimit = (body) => (isTooLong(body) ? filters.patternTooLarge : null);

function readPattern(text: string, at: number, limit: PatternLimit): Read {
  const bodyEnd = endOfPattern(text, at);
  if (bodyEnd < 0) return problem(text.length, filters.missingSlash);
  let end = bodyEnd;
  while (/[a-z]/i.test(text[end] ?? '')) end += 1;
  const pattern = text.slice(at + 1, bodyEnd - 1);
  const flags = text.slice(bodyEnd, end);
  // Before the flags, and before the browser reads it.
  const refusal = limit(pattern);
  if (refusal !== null) return badPattern(end, refusal);
  const unknown = [...flags].find((flag) => !FLAGS.includes(flag));
  if (unknown) return badPattern(end, filters.flagNotSupported(unknown));
  try {
    // With `g` and `y` it would remember a place from one record to the next.
    const test = new RegExp(pattern, flags.replace(/[gy]/g, ''));
    return { type: 'regex', end, value: '', pattern: { test, typed: { kind: 'pattern', pattern, flags } } };
  } catch {
    return badPattern(end, filters.patternNotValid);
  }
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

function readToken(text: string, at: number, before: readonly Lexeme[], limit: PatternLimit): Read {
  const char = text[at] as string;
  if (char === '"' || char === "'") return readText(text, at);
  if (char === '/' && !endsOperand(before.at(-1))) return readPattern(text, at, limit);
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
  if (!symbol) return problem(at + 1, filters.unexpected(char));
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
function lex(
  text: string,
  from: number,
  isLast: (token: Lexeme) => boolean,
  limit: PatternLimit = ofCondition,
): Lexeme[] {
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
        : { ...readToken(text, at, tokens, limit), start: at };
    if (isLast(token)) break;
    tokens.push(token);
    at = token.end;
  }
  return tokens;
}

/** Cuts a text into tokens. It never throws: what is no token has the type `error`. */
export const tokenize = (text: string): Lexeme[] => lex(text, 0, () => false);

const errorOf = ({ problem, start, end, isOfPattern }: Lexeme) =>
  new QueryError(problem ?? '', start, end, isOfPattern ? 'regex' : 'filter');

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

/** A name of a query. One with a `$` in front is a `$` name of the condition. */
const NAME = String.raw`[\p{L}_][\p{L}\p{N}_$]*`;
const ARROW = new RegExp(String.raw`(\s*)(?:${NAME}|\(\s*${NAME}(?:\s*,\s*${NAME})*\s*\))\s*=>`, 'uy');

/**
 * Cuts the condition that begins at `from`, behind the `(` of a call, up to its `)`. `limit`
 * takes the place of that of a condition for its patterns, and is asked for each in turn.
 */
export function cut(text: string, from: number, limit?: PatternLimit): Cut {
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
  const tokens = lex(text, from, closes, limit);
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

  /** Reads what stands one level deeper. `token` is what opens the level. */
  #inside<T>(token: Lexeme, read: () => T): T {
    if (this.#depth === CONDITION_DEPTH) this.#fail(filters.nestedTooDeeply, token);
    this.#depth += 1;
    const found = read();
    this.#depth -= 1;
    return found;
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
    return token ? { type: 'not', item: this.#inside(token, () => this.#not()) } : this.#test();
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
    const right = this.#operand();
    if (op === 'matches' && right.type !== 'regex') {
      this.#fail(filters.matchesNeedsPattern, at);
    }
    if (op !== 'matches' && right.type === 'regex') {
      this.#fail(filters.needsTextNotPattern(op), at);
    }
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

  #operand(): Node {
    return this.#row(['+', '-'], () => this.#row(['*', '/', '%'], () => this.#unary()));
  }

  #row(signs: readonly Sign[], read: () => Node): Node {
    const first = read();
    const others: { sign: Sign; item: Node }[] = [];
    while (this.#token?.type === 'op' && signs.includes(this.#token.value as Sign)) {
      const sign = this.#token.value as Sign;
      this.#at += 1;
      others.push({ sign, item: read() });
    }
    return others.length > 0 ? { type: 'calculate', first, others } : first;
  }

  #unary(): Node {
    const minus = this.#take('op', '-');
    if (!minus) return this.#primary();
    return { type: 'negate', item: this.#inside(minus, () => this.#unary()) };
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
      const item = this.#inside(open, () => this.#or());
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
    this.#inside(token, () => {
      if (this.#is('punct', ')')) return;
      do args.push(this.#argumentText(OVER_ITEMS.has(name) && args.length > 0));
      while (this.#take('punct', ','));
    });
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

  /** `isOfItem`: it speaks of an item of the first argument, so `$index` and `$name` stand. */
  #argumentText(isOfItem: boolean): Node {
    this.#items += isOfItem ? 1 : 0;
    const node = this.#or();
    this.#items -= isOfItem ? 1 : 0;
    return node;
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
const VALUE_TOKENS = new Set<TokenKind>(['string', 'number', 'bool', 'null', 'date', 'regex', 'kind']);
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
  '==': filterBar.equals,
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
interface Place {
  name: 'operand' | 'operator' | 'connector' | 'kind' | 'value';
  path?: string | null;
  op?: string;
  asList?: boolean;
}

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

/** A field with the path that leads to it from where the cursor is. */
interface Labelled {
  label: string;
  field: KnownField;
}

/** What paths can lead to at the cursor. */
interface Scope {
  fields: Labelled[];
  /** What `.` is. */
  self: KnownField | undefined;
  /** Inside of `any`, `all`, `count` or `sum`, behind the `,`. */
  isOfItem: boolean;
  /** Its items are the members of an object. */
  isOverObject: boolean;
  /** `$record` and the names, which are the same everywhere. */
  record: KnownField[];
  names: Inside['names'];
  isRecordOffered: boolean;
  isIndexOffered: boolean;
}

/**
 * What can stand at the cursor. Only the text before it counts. `profile.fields` are those of
 * the value that the condition looks at.
 */
export function complete(text: string, cursor: number, profile: Known, inside?: Inside): Completion[] {
  const tokens = lex(text.slice(0, cursor), inside?.from ?? 0, () => false);
  const typed = typedPart(tokens, text, cursor);
  const before = tokens.slice(0, tokens.length - typed.tokens);
  const place = placeOf(before);
  const scope = scopeOf(before, profile, inside);
  const at = (from: number) => (offer: Offer) => ({ ...offer, from, to: cursor });
  // Behind `$record.` and a name their members come, also on the right side of a comparison.
  const members =
    place.name === 'operand' || place.name === 'value' ? membersOf(typed.text, scope, profile) : null;
  const offers = members ?? offersFor(place, typed.text, scope, profile, isDirectlyInCall(before));
  if (place.name === 'operand' && typed.text && offers.length === 0) {
    // A whole name: what comes next, with a space before it.
    const path = typed.text.replace(/^\.(?=[^"])/, '');
    const field = findField(scope, path);
    return field ? operatorsFor(field, path).map(operatorOffer(' ')).map(at(cursor)) : [];
  }
  return offers.map(at(typed.from));
}

/** The unfinished word, path or text that touches the cursor. */
function typedPart(
  tokens: Lexeme[],
  text: string,
  cursor: number,
): { from: number; text: string; tokens: number } {
  const last = tokens.at(-1);
  const none = { from: cursor, text: '', tokens: 0 };
  if (last?.end !== cursor) return none;
  const { start } = last;
  if (/["']/.test(text[start] ?? '')) {
    return { from: start, text: text.slice(start + 1, cursor).replace(/["']$/, ''), tokens: 1 };
  }
  if (last.type === 'number') {
    const sign = tokens.at(-2);
    const count = sign?.end === start && isSign(tokens, tokens.length - 2) ? 2 : 1;
    const from = tokens.at(-count)?.start ?? start;
    return { from, text: text.slice(from, cursor), tokens: count };
  }
  if (!PATH_TOKENS.has(last.type) || /^[!&|]/.test(text.slice(start))) return none;
  const count = pathLength(tokens);
  const from = tokens.at(-count)?.start ?? start;
  return { from, text: text.slice(from, cursor), tokens: count };
}

/** How many tokens at the end of the list are one path. */
function pathLength(tokens: Lexeme[]): number {
  let count = 1;
  while (joins(tokens.at(-count - 1), tokens.at(-count))) count += 1;
  return count;
}

function joins(previous: Lexeme | undefined, current: Lexeme | undefined): boolean {
  if (!previous || !current || previous.end !== current.start) return false;
  if (current.type === 'dot' || current.value === '[') {
    // `.[0]` begins with a dot.
    if (current.value === '[' && previous.type === 'dot') return true;
    return previous.type === 'field' || previous.value === ']' || previous.value === '$record';
  }
  if (current.value === ']') return ['*', '['].includes(String(previous.value)) || previous.type === 'number';
  if (current.value === '*' || current.type === 'number') return previous.value === '[';
  return previous.type === 'dot';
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

/** What may come next, from the finished tokens before it (Conditions reference, 13.2). */
function placeOf(before: Lexeme[]): Place {
  const last = before.at(-1);
  if (!last) return { name: 'operand' };
  if (followsIs(before)) return { name: 'kind' };
  const list = openList(before);
  if (list >= 0) return { name: 'value', path: pathAtEnd(before.slice(0, list - 1)) };
  const word = String(last.value);
  if (last.type === 'keyword' && word === 'in') {
    return { name: 'value', path: pathAtEnd(before.slice(0, -1)), asList: true };
  }
  if (isArithmetic(last)) return { name: 'operand' };
  if (last.type === 'op' || (last.type === 'keyword' && TEXT_OPS.includes(word))) {
    return { name: 'value', path: pathAtEnd(before.slice(0, -1)), op: word };
  }
  if (last.type === 'keyword' || (last.type === 'punct' && /[(,]/.test(word))) return { name: 'operand' };
  if (last.type === 'punct' && word === ')') {
    return { name: VALUE_CALLS.has(callClosedAtEnd(before)) ? 'operator' : 'connector' };
  }
  const path = pathAtEnd(before);
  if (path === null || VALUE_TOKENS.has(last.type)) return { name: 'connector' };
  return isCompared(before) ? { name: 'connector' } : { name: 'operator', path };
}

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

/** Whether a path that begins with `first` goes on behind the `)` of `json`. */
function isBehindJson(before: Lexeme[], first: Lexeme | undefined): boolean {
  const last = before.at(-1);
  if (!last || !first || last.end !== first.start || !isPunct(last, ')')) return false;
  return (first.type === 'dot' || isPunct(first, '[')) && callClosedAtEnd(before) === 'json';
}

const isPunct = (token: Lexeme | undefined, value: string) =>
  token?.type === 'punct' && token.value === value;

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

/**
 * The path that ends the tokens, as the profile writes it (`items[].price`), or `null`. One
 * behind `json(…)` leads to nothing that is known: it is empty.
 */
function pathAtEnd(tokens: Lexeme[]): string | null {
  const end = tokens.at(-1)?.value === 'not' ? tokens.slice(0, -1) : tokens; // `path not in [`
  if (end.length === 0) return null;
  const path = end.slice(-pathLength(end));
  if (isBehindJson(end.slice(0, -path.length), path[0])) return '';
  if (path[0]?.type === 'meta' && path[0].value !== '$record') return String(path[0].value);
  if (path[0]?.type !== 'field' && path[0]?.type !== 'dot' && path[0]?.type !== 'meta') return null;
  let out = '';
  for (const { type, value } of path) {
    if (type === 'string') out += JSON.stringify(value);
    else if (type !== 'number' && value !== '*' && value !== '-') out += value;
  }
  return out.replace(/^\.(?=[^"])/, '');
}

const asLabelled = (fields: KnownField[]): Labelled[] =>
  fields.map((field) => ({ label: field.path, field }));

/** The field that a path leads to: through `$record`, a name, or from where the cursor is. */
/** `$record` and the names of the query, with the fields behind them. */
const startsOf = ({ record, names }: Scope): (readonly [string, readonly KnownField[]])[] => [
  ['$record', record],
  ...names.map(({ name, fields }) => [name, fields] as const),
];

/** Whether steps follow a name in a path. */
const goesOnFrom = (name: string, path: string): boolean =>
  path.startsWith(name) && /^[.[]/.test(path.slice(name.length));

/** A field behind a name. Its path can begin with a dot or a bracket: `."user-agent"`, `[].id`. */
const joined = (name: string, { path }: KnownField): string => name + (/^[.[]/.test(path) ? '' : '.') + path;

function findField(scope: Scope, path: string): KnownField | undefined {
  if (!path) return undefined;
  if (path === '.') return scope.self;
  const named = scope.names.find(({ name }) => name === path);
  if (named) return named.value;
  for (const [name, fields] of startsOf(scope)) {
    if (goesOnFrom(name, path)) return fields.find((field) => joined(name, field) === path);
  }
  return scope.fields.find(({ label }) => label === path)?.field;
}

/** What the items of the value at `path` hold. */
function itemsAt(around: Scope, path: string): Pick<Scope, 'fields' | 'self' | 'isOverObject'> {
  const none = { fields: [], self: undefined, isOverObject: false };
  const [first = '', ...rest] = path.split('.');
  const named = first === '$record' ? around.record : around.names.find(({ name }) => name === first)?.fields;
  const all = named ? asLabelled(named) : around.fields;
  const list = named ? rest.join('.') : path;
  if (!path || !list) return none;
  const inside = all.filter(({ label }) => label.startsWith(`${list}[].`));
  const self = all.find(({ label }) => label === `${list}[]`)?.field;
  const whole = all.find(({ label }) => label === list)?.field;
  if (!whole?.types.some(({ type }) => type === 'object') || inside.length > 0) {
    const fields = inside.map(({ label, field }) => ({ label: label.slice(list.length + 3), field }));
    return { fields, self, isOverObject: false };
  }
  // Over an object: what its members hold, each name once.
  const members = new Map<string, KnownField>();
  let ofMember: KnownField | undefined;
  for (const { label, field } of all) {
    if (!label.startsWith(`${list}.`)) continue;
    const [, ...below] = label.slice(list.length + 1).split('.');
    const name = below.join('.');
    if (name === '') ofMember ??= field;
    else if (!members.has(name)) members.set(name, field);
  }
  const fields = [...members].map(([label, field]) => ({ label, field }));
  return { fields, self: ofMember, isOverObject: true };
}

/** Inside `any(items, …)` the paths start at the items of `items`. */
function scopeOf(tokens: Lexeme[], profile: Known, inside: Inside | undefined): Scope {
  const outside: Scope = {
    fields: asLabelled(profile.fields),
    self: inside?.value,
    isOfItem: false,
    isOverObject: false,
    record: inside?.record ?? profile.fields,
    names: inside?.names ?? [],
    isRecordOffered: inside?.isRecord === false,
    isIndexOffered: inside?.place === 'method',
  };
  let closed = 0;
  for (let i = tokens.length - 1; i > 0; i--) {
    if (isPunct(tokens[i], ')')) closed += 1;
    if (!isPunct(tokens[i], '(')) continue;
    if (closed > 0) {
      closed -= 1;
      continue;
    }
    const comma = tokens.findIndex((token, at) => at > i && isPunct(token, ','));
    if (!OVER_ITEMS.has(tokens[i - 1]?.value) || comma < 0) continue;
    // Only the innermost of them counts, as in the preview.
    const items = itemsAt(outside, pathAtEnd(tokens.slice(0, comma)) ?? '');
    return { ...outside, ...items, isOfItem: true, isRecordOffered: true, isIndexOffered: true };
  }
  return outside;
}

/** Just after `len(` and the like, where a space would be in the way. */
const isDirectlyInCall = (tokens: Lexeme[]) => isPunct(tokens.at(-1), '(') && tokens.at(-2)?.type === 'func';

const operatorOffer =
  (before: string) =>
  (op: string): Offer => ({
    label: op,
    insert: `${before}${op} `,
    kind: 'operator',
    detail: OPERATOR_DETAIL[op] ?? '',
  });

function offersFor(place: Place, typed: string, scope: Scope, profile: Known, inCall: boolean): Offer[] {
  const needle = typed.toLowerCase();
  const goesOn = (word: string) => word.startsWith(needle) && word !== needle;
  const path = place.path ?? '';
  switch (place.name) {
    case 'operand':
      return operands(needle.replace(/^\./, ''), scope, profile, inCall ? '' : ' ');
    case 'operator':
      return operatorsFor(findField(scope, path), path).filter(goesOn).map(operatorOffer(''));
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
    case 'value':
      return valuesFor(findField(scope, path), place, typed, profile)
        .filter(({ value }) => {
          const asText = value.startsWith('"') ? (JSON.parse(value) as string) : value;
          return asText.toLowerCase().includes(needle) && asText !== typed;
        })
        .map(({ value, detail }) => ({
          ...{ label: value, insert: place.asList ? `[${value}]` : value, kind: 'value' as const, detail },
        }));
  }
}

const fieldOffer =
  (profile: Known, space: string) =>
  ({ label, field }: Labelled): Offer => ({
    ...{ label, insert: label + space, kind: 'field' },
    detail: field.detail ?? `${badgeOf(field)} · ${shareOf(field.presence, profile)}`,
  });

/** The members that go on a typed `$record.` or name and a dot. `null`: the text has neither. */
function membersOf(typed: string, scope: Scope, profile: Known): Offer[] | null {
  const needle = typed.toLowerCase();
  for (const [name, fields] of startsOf(scope)) {
    if (!goesOnFrom(name.toLowerCase(), needle)) continue;
    return fields
      .map((field) => ({ label: joined(name, field), field }))
      .filter(({ label }) => label.toLowerCase().startsWith(needle) && label.toLowerCase() !== needle)
      .map(fieldOffer(profile, ' '));
  }
  return null;
}

function operands(needle: string, scope: Scope, profile: Known, space: string): Offer[] {
  const starts = (text: string) => text.toLowerCase().startsWith(needle);
  const names = scope.names
    .filter(({ name }) => starts(name) && name.toLowerCase() !== needle)
    .map(({ name, detail }): Offer => ({ label: name, insert: name + space, kind: 'field', detail }));
  const fields = scope.fields.filter(
    ({ label }) => (starts(label) || label.split('.').some(starts)) && label.toLowerCase() !== needle,
  );
  const functions = Object.entries(FUNCTIONS).filter(([name]) => starts(name));
  const isOffered: Record<string, boolean> = {
    $record: scope.isRecordOffered,
    $index: scope.isIndexOffered,
    $name: scope.isOfItem && scope.isOverObject,
    $key: profile.kind === 'object',
  };
  const meta = Object.entries(META_DETAIL)
    .filter(
      ([name]) => isOffered[name] !== false && name !== needle && (starts(name) || starts(name.slice(1))),
    )
    .toSorted(([a], [b]) => Number(ITEM_META.has(b)) - Number(ITEM_META.has(a)));
  return [
    ...names,
    // Those that start with the typed text come before those with a later part that does.
    ...[...fields.filter(({ label }) => starts(label)), ...fields.filter(({ label }) => !starts(label))].map(
      fieldOffer(profile, space),
    ),
    ...functions.map(
      ([name, { args, detail }]): Offer => ({
        // not a text: a function as it is written
        ...{ label: `${name}(${args.join(', ')})`, insert: `${name}(`, kind: 'function', detail },
      }),
    ),
    ...meta.map(([name, detail]): Offer => {
      // Steps follow `$record.`, so no space does.
      const label = name === '$record' ? '$record.' : name; // not a text: as it is written
      return { label, insert: name === '$record' ? label : label + space, kind: 'record', detail };
    }),
  ];
}

/** A share of a sample that holds every record is exact. */
const shareOf = (share: number, { whole }: Known) => (whole ? formatPercent(share) : formatShare(share));

function operatorsFor(field: Field | undefined, path: string): string[] {
  if (path === '$valid') return ['==', '!='];
  if (path === '$line' || path === '$bytes' || path === '$index')
    return ['>', '>=', '<', '<=', '==', '!=', 'in'];
  if (path === '$raw') return ['contains', 'matches', 'startswith', 'endswith'];
  if (path === '$key' || path === '$name')
    return ['==', '!=', 'contains', 'startswith', 'endswith', 'matches', 'in'];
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
  field: Field | undefined,
  { path, op }: Place,
  typed: string,
  profile: Known,
): { value: string; detail: string }[] {
  if (path === '$valid') {
    return [
      { value: 'false', detail: filterBar.brokenLines },
      { value: 'true', detail: filters.readableRecords },
    ];
  }
  if (!field || op === 'matches') return [];
  const values = field.top.map(({ value, share }) => ({ value, detail: shareOf(share, profile) }));
  if (field.numbers && values.length === 0 && !typed) {
    const { min, median, p95, max } = field.numbers;
    values.push(
      { value: min, detail: filters.minimum },
      { value: median, detail: filters.median },
      { value: p95, detail: filters.p95 },
      { value: max, detail: filters.maximum },
    );
  }
  const onlyTexts = op !== undefined && TEXT_OPS.includes(op);
  return onlyTexts ? values.filter(({ value }) => value.startsWith('"')) : values;
}

/** Three letters for the type; `mix` when there is more than one beside `null`. */
function badgeOf({ types }: Field): string {
  const real = types.filter(({ type }) => type !== 'null');
  if (real.length > 1) return filters.typeMix;
  const type = (real[0] ?? types[0])?.type;
  return type ? BADGES[type] : '';
}
