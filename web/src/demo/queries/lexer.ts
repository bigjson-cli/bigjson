// The query language of the demo server, part 1: text -> pieces (Queries reference,
// section 2). It is written from the reference, and not from the program: only then does a
// case that both pass say something.
import type { TextRange, Token, TokenKind } from '../../protocol/index.ts';
import { data, type Text } from '../../text.ts';
import * as queries from '../../texts/queries.ts';
import { QUERY_PATTERN_BYTES, QUERY_PATTERNS } from '../limits.ts';
import { type Cut, cut } from '../query.ts';
import { utf8Length } from '../text.ts';
import { readPattern, TOO_LARGE } from './pattern.ts';

/** Why a text is no query, or gives no columns. The places count UTF-16 units. */
export class QueryError extends Error {
  /** One of the catalogue. */
  declare readonly message: Text;
  readonly code = 'query';
  /** What to underline. Absent when the error is about no place. */
  readonly span: TextRange | undefined;

  constructor(message: Text, span?: TextRange) {
    super(message);
    this.span = span;
  }
}

/** A piece of a text. */
export interface Lexeme extends Token {
  /**
   * - `run`: characters of a template, with its backquotes.
   * - `condition`: all that stands in the brackets of `filter`, `some`, `every` or `find`.
   * - `bad`: what cannot be read.
   */
  kind: 'word' | 'number' | 'text' | 'run' | 'pattern' | 'symbol' | 'comment' | 'condition' | 'bad';
  /** As it is typed. */
  text: string;
  /** Of a text and a run: the characters that are meant. */
  value: string;
  /** Of a run: whether it begins the template, and whether it ends it. */
  opens: boolean;
  closes: boolean;
  /** Of a pattern. */
  pattern?: RegExp;
  /** Of a condition: its tokens, and the bracket that ends it. */
  cut?: Cut;
}

/** Words that begin a statement in JavaScript. */
// not a text: words of JavaScript
export const STATEMENTS: ReadonlySet<string> = new Set(
  (
    'const let var if else for while do return function class switch throw try new delete ' +
    'await async yield'
  ).split(' '),
);
/** The first word of the name of each function. */
// not a text: words of the syntax
export const FUNCTION_WORDS: ReadonlySet<string> = new Set(
  'is Number String JSON Object Array Math'.split(' '),
);
const OPERATOR_WORDS: ReadonlySet<string> = new Set(['in', 'typeof', 'instanceof']);

/** What asks whether to keep a value. In its brackets stands a condition. */
export const ASKING = ['filter', 'some', 'every', 'find'] as const;

const SPACE = /\s+/y;
const LINE_COMMENT = /\/\/[^\n]*/y;
const WORD = /[\p{L}_$][\p{L}\p{N}_$]*/uy;
const NUMBER = /(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?/y;
const NUMBER_RUN = /[\p{L}\p{N}_.]+/uy;
const DOT_AND_DIGIT = /\.[0-9]/y;
const FLAGS = /[a-z]+/iy;
const SYMBOL =
  /\.\.\.|===|!==|\?\.|\?\?|=>|[=!<>]=|&&|\|\||\*\*|\+\+|--|<<|>>|[-+*/%]=|[-.()[\]{},:?+*/%!<>;=&|^~]/y;

function matchAt(pattern: RegExp, text: string, at: number): string {
  pattern.lastIndex = at;
  return pattern.exec(text)?.[0] ?? '';
}

/** The character at a place: both halves of a pair. */
const characterAt = (text: string, at: number): string => String.fromCodePoint(text.codePointAt(at) ?? 0);

/** Half a surrogate pair is read as U+FFFD. */
export const wellFormed = (text: string): string => text.replace(/\p{Surrogate}/gu, '\ufffd');

// ----------------------------------------------------------------- escapes

const ESCAPES = new Map([...'nrtbfv0\\\'"`/$'].map((char, at) => [char, '\n\r\t\b\f\v\0\\\'"`/$'[at]]));
const HEX: Record<string, RegExp> = { x: /[0-9a-f]{2}/iy, u: /[0-9a-f]{4}/iy };
const HEX_IN_BRACES = /\{[0-9a-f]+\}/iy;

/** The escape at a `\` that is not the end of the text. `null` for one that is not known. */
function readEscape(text: string, at: number): { value: string | null; end: number } {
  const char = characterAt(text, at + 1);
  const end = at + 1 + char.length;
  const plain = ESCAPES.get(char);
  if (plain !== undefined) return { value: plain, end };
  const braces = char === 'u' ? matchAt(HEX_IN_BRACES, text, end) : '';
  if (braces) {
    const code = Number.parseInt(braces.slice(1), 16);
    return { value: code > 0x10_ffff ? null : String.fromCodePoint(code), end: end + braces.length };
  }
  const pattern = HEX[char];
  const digits = pattern ? matchAt(pattern, text, end) : '';
  if (!digits) return { value: null, end };
  return { value: String.fromCharCode(Number.parseInt(digits, 16)), end: end + digits.length };
}

// ---------------------------------------------------------------- patterns

/** Where the body of a pattern ends, or -1. A slash inside `[…]` does not end it. */
function endOfPattern(text: string, at: number): number {
  let isInClass = false;
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '\\') i += 1;
    else if (text[i] === '[') isInClass = true;
    else if (text[i] === ']') isInClass = false;
    else if (text[i] === '/' && !isInClass) return i + 1;
  }
  return -1;
}

// ------------------------------------------------------------------ pieces

/** What cannot be read. */
interface Problem extends TextRange {
  message: Text;
}

/** What is found in a text. */
export interface Pieces {
  /** In their order. With an open template its characters are there too, as far as they go. */
  lexemes: Lexeme[];
  /** The first thing that cannot be read: the one that starts first. */
  problem: Problem | null;
  /** Where the outermost template starts that is never closed. */
  open: number | null;
}

class Lexer {
  readonly #text: string;
  readonly #lexemes: Lexeme[] = [];
  /** The open braces: for `${` where its template starts, for `{` nothing. */
  readonly #braces: (number | null)[] = [];
  #at = 0;
  #last: Lexeme | undefined;
  /** The piece before that one. */
  #previous: Lexeme | undefined;
  #patterns = 0;
  #problem: Problem | null = null;
  #open: number | null = null;

  constructor(text: string) {
    this.#text = text;
  }

  read(): Pieces {
    while (this.#at < this.#text.length) {
      this.#at += matchAt(SPACE, this.#text, this.#at).length;
      if (this.#at < this.#text.length) this.#piece();
    }
    for (const start of this.#braces) if (start !== null) this.#neverClosed(start);
    colour(this.#lexemes);
    return { lexemes: this.#lexemes, problem: this.#problem, open: this.#open };
  }

  #add(kind: Lexeme['kind'], end: number, more: Partial<Lexeme> = {}): void {
    const start = this.#at;
    const text = this.#text.slice(start, end);
    const lexeme = { kind, start, end, text, value: '', opens: false, closes: false, ...more };
    const added: Lexeme = { type: 'error', ...lexeme };
    this.#lexemes.push(added);
    if (kind !== 'comment') [this.#previous, this.#last] = [this.#last, added];
    this.#at = end;
  }

  #fail(message: Text, start: number, end: number): void {
    if (!this.#problem || start < this.#problem.start) this.#problem = { message, start, end };
  }

  /** What cannot be read, from here on. */
  #bad(message: Text, end: number): void {
    this.#fail(message, this.#at, end);
    this.#add('bad', end);
  }

  #neverClosed(start: number): void {
    this.#fail(queries.missingBackquote, start, this.#text.length);
    this.#open = Math.min(this.#open ?? start, start);
  }

  /** Whether the piece before ends a value: then a `/` divides. */
  #isAfterValue(): boolean {
    const last = this.#last;
    if (!last) return false;
    if (last.kind === 'symbol') return [')', ']', '}'].includes(last.text);
    if (last.kind === 'run') return last.closes;
    if (last.kind !== 'word') return true;
    const isMember = ['.', '?.'].includes(this.#lexemes.findLast((one) => isBefore(one, last))?.text ?? '');
    return isMember || !(OPERATOR_WORDS.has(last.text) || STATEMENTS.has(last.text));
  }

  #piece(): void {
    const text = this.#text;
    const at = this.#at;
    const char = text[at] as string;
    if (text.startsWith('//', at)) this.#add('comment', at + matchAt(LINE_COMMENT, text, at).length);
    else if (text.startsWith('/*', at)) this.#comment();
    else if (char === '"' || char === "'") this.#quoted(char);
    else if (char === '`') this.#run(at, true);
    else if (char === '/' && !this.#isAfterValue()) this.#pattern();
    else if (/[0-9]/.test(char)) this.#number();
    else if (matchAt(DOT_AND_DIGIT, text, at) && !this.#isAfterValue()) this.#number();
    else this.#wordOrSymbol();
  }

  #comment(): void {
    const end = this.#text.indexOf('*/', this.#at + 2);
    if (end < 0) this.#bad(queries.missingCommentEnd, this.#text.length);
    else this.#add('comment', end + 2);
  }

  #wordOrSymbol(): void {
    const text = this.#text;
    const at = this.#at;
    const word = matchAt(WORD, text, at);
    const symbol = matchAt(SYMBOL, text, at);
    if (word) {
      this.#add('word', at + word.length);
    } else if (!symbol) {
      const found = characterAt(text, at);
      this.#bad(queries.unexpected(found), at + found.length);
      this.#last = undefined; // it stands for no value
    } else {
      const isCondition = symbol === '(' && this.#isBehindAsking();
      this.#add('symbol', at + symbol.length);
      if (isCondition) this.#condition(this.#previous?.text ?? '');
      if (symbol === '{') this.#braces.push(null);
      const template = symbol === '}' ? this.#braces.pop() : null;
      if (typeof template === 'number') this.#run(template, false);
    }
  }

  /** Whether a word such as `filter` was read last, behind a dot. */
  #isBehindAsking(): boolean {
    const [dot, word] = [this.#previous, this.#last];
    return (
      word?.kind === 'word' &&
      (ASKING as readonly string[]).includes(word.text) &&
      dot?.kind === 'symbol' &&
      ['.', '?.'].includes(dot.text)
    );
  }

  /** The text up to the `)` that closes the call, or to the end. `word`: what is called. */
  #condition(word: string): void {
    const found = cut(this.#text, this.#at);
    const tokens = found.tokens.map((token) =>
      token.type === 'regex' || token.isOfPattern ? this.#patternIn(token) : token,
    );
    // The old form goes before what is wrong behind it.
    if (found.arrow) {
      const { start, end } = found.arrow;
      const names = this.#text.slice(start, end - '=>'.length).replaceAll(/[\s()]/g, '');
      // One name is said: what is left without the arrow is read and asks for a field.
      const message = names.includes(',')
        ? queries.writeOnlyCondition(word)
        : queries.writeOnlyConditionWithout(names);
      this.#fail(message, start, end);
    }
    const bad = tokens.find(({ type }) => type === 'error');
    if (bad) this.#fail(bad.problem ?? data(''), bad.start, bad.end); // not a text: nothing
    const end = found.close ?? this.#text.length;
    this.#add('condition', end, { cut: { ...found, tokens, problem: null } });
  }

  /** A pattern of a condition: it is read, and counted, as the others of the query are. */
  #patternIn(token: Cut['tokens'][number]): Cut['tokens'][number] {
    const { start, end } = token;
    const bodyEnd = endOfPattern(this.#text, start);
    // All of them: a hyphen that touches the last ones has cut the token short.
    const [body, flags] = [this.#text.slice(start + 1, bodyEnd - 1), matchAt(FLAGS, this.#text, bodyEnd)];
    const test = this.#readPattern(body, flags);
    if (typeof test === 'string') return { type: 'error', start, end, value: '', problem: test };
    const typed = { kind: 'pattern', pattern: body, flags } as const;
    return { type: 'regex', start, end, value: '', pattern: { test, typed } };
  }

  /** A pattern without its slashes, or why it is none. */
  #readPattern(body: string, flags: string): RegExp | Text {
    this.#patterns += 1;
    if (this.#patterns > QUERY_PATTERNS) return queries.tooManyPatterns(QUERY_PATTERNS);
    return utf8Length(body) > QUERY_PATTERN_BYTES ? TOO_LARGE : readPattern(body, flags);
  }

  #number(): void {
    const start = this.#at;
    const number = matchAt(NUMBER, this.#text, start);
    const end = start + number.length;
    const rest = matchAt(NUMBER_RUN, this.#text, end);
    if (!number || rest) {
      const run = number + rest;
      this.#bad(queries.notANumber(run), end + rest.length);
    } else if (Number(number) === Number.POSITIVE_INFINITY) {
      this.#bad(queries.numberTooLarge(number), end);
    } else {
      this.#add('number', end);
    }
  }

  #pattern(): void {
    const text = this.#text;
    const bodyEnd = endOfPattern(text, this.#at);
    if (bodyEnd < 0) {
      this.#bad(queries.missingSlash, text.length);
      return;
    }
    const flags = matchAt(FLAGS, text, bodyEnd);
    const end = bodyEnd + flags.length;
    const pattern = this.#readPattern(text.slice(this.#at + 1, bodyEnd - 1), flags);
    if (typeof pattern === 'string') this.#bad(pattern, end);
    else this.#add('pattern', end, { pattern });
  }

  /** The escape at a place, or nothing for one that is not known. */
  #escape(at: number): { value: string; end: number; isKnown: boolean } {
    const { value, end } = readEscape(this.#text, at);
    if (value === null) this.#fail(queries.unknownEscape, at, end);
    return { value: value ?? '', end, isKnown: value !== null };
  }

  /** A text in quotes. */
  #quoted(quote: string): void {
    const text = this.#text;
    let value = '';
    let isKnown = true;
    for (let at = this.#at + 1; at < text.length; ) {
      const char = text[at] as string;
      if (char === quote) {
        this.#add(isKnown ? 'text' : 'bad', at + 1, { value: wellFormed(value) });
        return;
      }
      // Its line ends here, also behind a `\`.
      const behind = char === '\\' ? at + 1 : at;
      if (text[behind] === '\n' || text.startsWith('\r\n', behind)) {
        this.#bad(queries.textEndsWithLine, behind);
        return;
      }
      if (char !== '\\') {
        value += char;
        at += 1;
      } else if (behind === text.length) {
        break;
      } else {
        const found = this.#escape(at);
        value += found.value;
        isKnown &&= found.isKnown;
        at = found.end;
      }
    }
    this.#bad(queries.missingQuote, text.length);
  }

  /** Characters of a template up to its `${` or its end. `start` is that of the template. */
  #run(start: number, opens: boolean): void {
    const text = this.#text;
    let value = '';
    let isKnown = true;
    let at = this.#at + (opens ? 1 : 0);
    const add = (end: number, closes: boolean) => {
      if (end > this.#at)
        this.#add(isKnown ? 'run' : 'bad', end, { value: wellFormed(value), opens, closes });
    };
    while (at < text.length) {
      const char = text[at] as string;
      if (char === '`') {
        add(at + 1, true);
        return;
      }
      if (text.startsWith('${', at)) {
        add(at, false);
        this.#add('symbol', at + 2);
        this.#braces.push(start);
        return;
      }
      if (char === '\\' && at + 1 < text.length) {
        const found = this.#escape(at);
        value += found.value;
        isKnown &&= found.isKnown;
        at = found.end;
      } else {
        if (!text.startsWith('\r\n', at)) value += char;
        at += 1;
      }
    }
    add(text.length, false);
    this.#neverClosed(start);
  }
}

const isBefore = (one: Lexeme, last: Lexeme): boolean => one.kind !== 'comment' && one.start < last.start;

/** Cuts a text into its pieces. It never throws. */
export const read = (text: string): Pieces => new Lexer(text).read();

// ----------------------------------------------------------------- colours

const WORD_COLOURS: Record<string, TokenKind> = {
  true: 'bool',
  false: 'bool',
  null: 'null',
  undefined: 'null',
};

/** Gives each piece its colour, from the pieces around it. The first rule that fits counts. */
function colour(lexemes: readonly Lexeme[]): void {
  const brackets: string[] = [];
  const pieces = lexemes.filter(({ kind }) => kind !== 'comment');
  for (const [at, piece] of pieces.entries()) {
    const { kind, text } = piece;
    piece.type = colourOf(piece, pieces[at - 1]?.text, pieces[at + 1]?.text, brackets.at(-1));
    if (kind !== 'symbol') continue;
    if (['(', '[', '{', '${'].includes(text)) brackets.push(text);
    else if ([')', ']', '}'].includes(text)) brackets.pop();
  }
  for (const piece of lexemes) if (piece.kind === 'comment') piece.type = 'comment';
}

function colourOf(
  { kind, text }: Lexeme,
  before: string | undefined,
  behind: string | undefined,
  bracket: string | undefined,
): TokenKind {
  switch (kind) {
    case 'bad':
    case 'condition': // its tokens have their own
      return 'error';
    case 'comment':
    case 'number':
      return kind;
    case 'text':
    case 'run':
      return 'string';
    case 'pattern':
      return 'regex';
    case 'symbol':
      if (text === '.' || text === '?.') return 'dot';
      return ['(', ')', '[', ']', '{', '}', ',', ':', ';', '${'].includes(text) ? 'punct' : 'op';
    case 'word':
      if (before === '.' || before === '?.') return behind === '(' ? 'func' : 'field';
      if (bracket === '{' && (before === '{' || before === ',') && behind === ':') return 'field';
      if (text.startsWith('$')) return 'meta';
      if (OPERATOR_WORDS.has(text) || STATEMENTS.has(text)) return 'keyword';
      if (FUNCTION_WORDS.has(text)) return 'func';
      return (Object.hasOwn(WORD_COLOURS, text) && WORD_COLOURS[text]) || 'name';
  }
}

/** The tokens of a text for its colours. A template that is never closed is one error. */
export function tokensOf(text: string): Token[] {
  const { lexemes, open } = read(text);
  const tokens = lexemes
    .flatMap((lexeme): Token[] => lexeme.cut?.tokens ?? [lexeme])
    .filter(({ start }) => open === null || start < open)
    .map(({ start, end, type }): Token => ({ start, end, type }));
  if (open !== null) tokens.push({ start: open, end: text.length, type: 'error' });
  return tokens;
}
