// The query language of the demo server, part 1: text -> pieces (Queries reference,
// section 2). It is written from the reference, and not from the program: only then does a
// case that both pass say something.
//
// Where it differs from the program: patterns are those of the browser. `\d`, `\w` and `\b`
// are ASCII, `.` also stops at `\r`, and what only Rust knows, such as `(?i)` or `\z`, is not
// valid. A search cannot be stopped.
import type { TextRange, Token, TokenKind } from '../../protocol/index.ts';
import { QUERY_PATTERNS } from '../limits.ts';

/** Why a text is no query, or gives no columns. The places count UTF-16 units. */
export class QueryError extends Error {
  readonly code = 'query';
  /** What to underline. Absent when the error is about no place. */
  readonly span: TextRange | undefined;

  constructor(message: string, span?: TextRange) {
    super(message);
    this.span = span;
  }
}

/** A piece of a text. */
export interface Lexeme extends Token {
  /**
   * - `run`: characters of a template, with its backquotes.
   * - `bad`: what cannot be read.
   */
  kind: 'word' | 'number' | 'text' | 'run' | 'pattern' | 'symbol' | 'comment' | 'bad';
  /** As it is typed. */
  text: string;
  /** Of a text and a run: the characters that are meant. */
  value: string;
  /** Of a run: whether it begins the template, and whether it ends it. */
  opens: boolean;
  closes: boolean;
  /** Of a pattern. */
  pattern?: RegExp;
}

/** Words that begin a statement in JavaScript. */
export const STATEMENTS: ReadonlySet<string> = new Set(
  (
    'const let var if else for while do return function class switch throw try new delete ' +
    'await async yield'
  ).split(' '),
);
/** The first word of the name of each function. */
export const FUNCTION_WORDS: ReadonlySet<string> = new Set(
  'is Number String JSON Object Array Math'.split(' '),
);
const OPERATOR_WORDS: ReadonlySet<string> = new Set(['in', 'typeof', 'instanceof']);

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

const NOT_VALID = 'This regular expression is not valid';
/** Signs that the flag `u` lets nobody escape, and the program does. */
const ESCAPED_SIGN = /[!"#%&',\-:;=@_`~]/;

/** A pattern of the program in the way of the browser, or the message why it is none. */
export function readPattern(source: string, flags: string): RegExp | string {
  const other = [...flags].find((flag) => !'imsx'.includes(flag));
  if (other) return `The flag "${other}" is not supported. Use i, m, s or x`;
  if (new Set(flags).size < flags.length) return NOT_VALID;
  const isSpaced = flags.includes('x');
  let isInClass = false;
  let written = '';
  for (let at = 0; at < source.length; at++) {
    const char = source[at] as string;
    if (char === '\\') {
      at += 1;
      const next = source[at] ?? '';
      if (/[0-9]/.test(next)) return 'Back-references such as \\1 are not supported';
      const isSign = ESCAPED_SIGN.test(next) || (isSpaced && next === ' ');
      written += isSign ? `\\x${next.charCodeAt(0).toString(16)}` : `\\${next}`;
    } else if (isSpaced && /\s/.test(char)) {
      // It means nothing.
    } else if (isSpaced && char === '#') {
      const end = source.indexOf('\n', at);
      at = end < 0 ? source.length : end;
    } else {
      if (char === '[') isInClass = true;
      if (char === ']') isInClass = false;
      if (!isInClass && /^\(\?<?[=!]/.test(source.slice(at, at + 4))) {
        return 'Look-around such as (?=…) is not supported';
      }
      written += char;
      if (!isInClass && source.startsWith('(?P<', at)) {
        written += '?<';
        at += 3;
      }
    }
  }
  try {
    return new RegExp(written, `${flags.replace('x', '')}u`);
  } catch {
    return NOT_VALID;
  }
}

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
  message: string;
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
    if (kind !== 'comment') this.#last = added;
    this.#at = end;
  }

  #fail(message: string, start: number, end: number): void {
    if (!this.#problem || start < this.#problem.start) this.#problem = { message, start, end };
  }

  /** What cannot be read, from here on. */
  #bad(message: string, end: number): void {
    this.#fail(message, this.#at, end);
    this.#add('bad', end);
  }

  #neverClosed(start: number): void {
    this.#fail('Missing closing "`"', start, this.#text.length);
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
    if (end < 0) this.#bad('Missing closing "*/"', this.#text.length);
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
      this.#bad(`Unexpected "${found}"`, at + found.length);
    } else {
      this.#add('symbol', at + symbol.length);
      if (symbol === '{') this.#braces.push(null);
      const template = symbol === '}' ? this.#braces.pop() : null;
      if (typeof template === 'number') this.#run(template, false);
    }
  }

  #number(): void {
    const start = this.#at;
    const number = matchAt(NUMBER, this.#text, start);
    const end = start + number.length;
    const rest = matchAt(NUMBER_RUN, this.#text, end);
    if (!number || rest) {
      const run = number + rest;
      this.#bad(`"${run}" is not a number. Write it as JSON does: 1, 0.5, 1e3`, end + rest.length);
    } else if (Number(number) === Number.POSITIVE_INFINITY) {
      this.#bad(`"${number}" is too large for a number`, end);
    } else {
      this.#add('number', end);
    }
  }

  #pattern(): void {
    const text = this.#text;
    const bodyEnd = endOfPattern(text, this.#at);
    if (bodyEnd < 0) {
      this.#bad('Missing closing "/"', text.length);
      return;
    }
    const flags = matchAt(FLAGS, text, bodyEnd);
    const end = bodyEnd + flags.length;
    this.#patterns += 1;
    if (this.#patterns > QUERY_PATTERNS) {
      this.#bad(`This query has more than ${QUERY_PATTERNS} regular expressions`, end);
      return;
    }
    const pattern = readPattern(text.slice(this.#at + 1, bodyEnd - 1), flags);
    if (typeof pattern === 'string') this.#bad(pattern, end);
    else this.#add('pattern', end, { pattern });
  }

  /** The escape at a place, or nothing for one that is not known. */
  #escape(at: number): { value: string; end: number; isKnown: boolean } {
    const { value, end } = readEscape(this.#text, at);
    if (value === null) this.#fail('This text has an escape that is not known', at, end);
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
        this.#bad('A text in quotes ends with its line. Write \\n, or use backquotes', behind);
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
    this.#bad('Missing closing quote', text.length);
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
    .filter(({ start }) => open === null || start < open)
    .map(({ start, end, type }): Token => ({ start, end, type }));
  if (open !== null) tokens.push({ start: open, end: text.length, type: 'error' });
  return tokens;
}
