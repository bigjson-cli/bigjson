// The regular expressions of the query language in the demo server (Conditions reference,
// 14.5). The program has those of the crate `regex`; the browser has other ones. So a pattern
// is read here as the crate reads it, and written anew for the browser: never handed on as it
// is typed. What the crate refuses is refused.

import type { Text } from '../../text.ts';
import * as filters from '../../texts/filters.ts';
import * as queries from '../../texts/queries.ts';
import { utf8Length } from '../text.ts';

const NOT_VALID = filters.patternNotValid;
export const TOO_LARGE = queries.patternTooLarge;
const LOOK_AROUND = filters.lookAround;
const BACK_REFERENCE = filters.backReferences;

/** Why a pattern is none. */
class PatternError extends Error {
  readonly text: Text;

  constructor(text: Text) {
    super(text);
    this.text = text;
  }
}

/**
 * Reads a pattern. Gives the message when it is none.
 *
 * What is still different from the program:
 *
 * - These are "not valid" here, and the program knows them: `(?-u)` and `(?R)`; upper and lower
 *   case ignored in one part of a pattern and not in another one, as in `a(?i)b`; properties
 *   that the browser does not have, such as `\p{Age=6.0}` or `\p{Hyphen}`; blanks inside of
 *   an escape with the flag `x`, as in `\x{4 1}`.
 * - The size of a pattern is guessed. One near the limit of the program, 10 MiB, can be too
 *   large for one of the two only.
 * - So is a pattern that the browser cannot hold, such as one with 100,000 letters, and one whose
 *   text for the browser would be very long: `~~` in `[…~~…]` in each other is written twice each
 *   time, so that eight of them are too many. More than 500 classes in one class are too
 *   many too: `[[a][b]…]`.
 * - The browser can have another version of Unicode, and so other letters among the newest.
 * - A search cannot be stopped in the browser. One that takes very long, such as
 *   `/^(a+)+$/` on many `a` and a `b`, holds up the page; the program needs no more time for it
 *   than for any other.
 * - A search can need more stack than the browser has: `/^(a|b)*$/` on 5 million characters.
 *   Then the record counts as failed; in the program it matches.
 */
export function readPattern(source: string, flags: string): RegExp | Text {
  const other = [...flags].find((flag) => !'imsx'.includes(flag));
  if (other) return filters.flagNotSupported(other);
  if (new Set(flags).size < flags.length) return NOT_VALID;
  try {
    const { text, ignoresCase, size } = new PatternReader(source, flags).read();
    // Not with `m` and `s`: what they change is written out.
    const pattern = new RegExp(text, ignoresCase ? 'iv' : 'v');
    // V8 compiles it only now, once for Latin letters and once for all: it can be too large still.
    // That takes time, so it is done here only for a pattern that can be; see `search` in `run.ts`.
    if (size > TRIED_SIZE || text.length > TRIED_TEXT) {
      pattern.test('');
      pattern.test('\u0100');
    }
    return pattern;
  } catch (error) {
    if (error instanceof PatternError) return error.text;
    // What the reader below has written is well formed, so this is a limit of the browser.
    if (error instanceof SyntaxError || error instanceof RangeError) return TOO_LARGE;
    throw error;
  }
}

/** A part of a pattern, written for the browser. */
interface Part {
  text: string;
  /** How many parts are around each other in it. */
  depth: number;
  /** What it takes in the program, roughly in bytes. */
  size: number;
}

/** The flags that hold at a place. */
interface Settings {
  i: boolean;
  m: boolean;
  s: boolean;
  x: boolean;
}

/** Most parts around each other: the `nest_limit` of the crate. */
const DEPTH = 250;
/** The program refuses a pattern that takes more. */
const SIZE = 10 * 1024 * 1024;

/** Up to these a pattern is not tried when it is read. */
const TRIED_SIZE = 500_000;
const TRIED_TEXT = 5_000;
/** Longest text of one class with `&&`, `--` or `~~`, and of all of them together. */
const COMBINED = 20_000;
/** Longest text for the browser. */
const WRITTEN = 1_000_000;
/** Most classes in one class. V8 takes 50 KB and more for each. */
const CLASSES = 1_000;

const WORD = '\\p{Alphabetic}\\p{M}\\p{Nd}\\p{Pc}\\p{Join_Control}';
const PERL: Record<string, string> = { d: '\\p{Nd}', s: '\\p{White_Space}', w: WORD };
const BEHIND_WORD = `(?<=[${WORD}])`;
const NOT_BEHIND_WORD = `(?<![${WORD}])`;
const BEFORE_WORD = `(?=[${WORD}])`;
const NOT_BEFORE_WORD = `(?![${WORD}])`;
const WORD_START = NOT_BEHIND_WORD + BEFORE_WORD;
const WORD_END = BEHIND_WORD + NOT_BEFORE_WORD;
const BOUNDARIES: Record<string, string> = {
  start: WORD_START,
  end: WORD_END,
  'start-half': NOT_BEHIND_WORD,
  'end-half': NOT_BEFORE_WORD,
};
const ASSERTIONS: Record<string, string> = {
  A: '^',
  z: '$',
  b: `(?:${WORD_START}|${WORD_END})`,
  B: `(?:${NOT_BEHIND_WORD}${NOT_BEFORE_WORD}|${BEHIND_WORD}${BEFORE_WORD})`,
  '<': WORD_START,
  '>': WORD_END,
};
const NO_WORD: ReadonlySet<string | undefined> = new Set([
  ASSERTIONS.B,
  BOUNDARIES['start-half'],
  BOUNDARIES['end-half'],
]);
const CONTROLS: Record<string, string> = { a: '\x07', f: '\f', t: '\t', n: '\n', r: '\r', v: '\v' };

/** The classes of `[[:alpha:]]`, as ranges. */
const ASCII: Record<string, string> = {
  alnum: '0-9A-Za-z',
  alpha: 'A-Za-z',
  ascii: '\\x00-\\x7f',
  blank: '\\t\\x20',
  cntrl: '\\x00-\\x1f\\x7f',
  digit: '0-9',
  graph: '\\x21-\\x7e',
  lower: 'a-z',
  print: '\\x20-\\x7e',
  punct: '\\x21-\\x2f\\x3a-\\x40\\x5b-\\x60\\x7b-\\x7e',
  space: '\\t\\n\\v\\f\\r\\x20',
  upper: 'A-Z',
  word: '0-9A-Za-z_',
  xdigit: '0-9A-Fa-f',
};

/** Letters and digits stand for themselves, all else as an escape. */
const literal = (char: string): string =>
  /[0-9A-Za-z]/.test(char) ? char : `\\u{${char.codePointAt(0)?.toString(16)}}`;

const isBlank = (char: string | undefined): boolean => char !== undefined && /\p{White_Space}/u.test(char);
const hasCase = (char: string): boolean => char.toLowerCase() !== char || char.toUpperCase() !== char;

/** Rough sizes in the program, measured with `x{n}`: how large an `n` may be. */
const SIZES = { byte: 32, cased: 168, range: 72, dot: 1_000, property: 2_000, assertion: 3, repeated: 40 };
const PERL_SIZES: Record<string, number> = { d: 5_250, s: 680, w: 98_900, D: 5_250, S: 680, W: 49_700 };

const DEFERRED: Record<string, Text> = { u: NOT_VALID, R: NOT_VALID };
/** Properties that the browser has and the program has not. */
const UNKNOWN = /^(?:Changes_When_NFKC_Casefolded|CWKCF|Cs|Surrogate)$/i;

/** `isGreek` is `Greek`. But `isc` is a property of its own, which nobody has. */
const withoutIs = (name: string): string =>
  /^is[ _-]*c?[ _-]*$/i.test(name) ? 'isc' : name.replace(/^is[ _-]*/i, '');

/** A property as the browser names it: the program does not care for case, blanks, `-` and `_`. */
function propertyOf(typed: string): string | null {
  const [, kind, value = ''] = /^(?:([^:=]*)[:=])?(.*)$/s.exec(typed) ?? [];
  const wanted = kind === undefined ? null : withoutIs(kind).toLowerCase().replace(/[ _-]/g, '');
  if (wanted === '') return null; // `\p{=Lu}`
  const name = withoutIs(value).trim().replace(/[ -]+/g, '_');
  const title = name.toLowerCase().replace(/(?<![a-z])[a-z]/g, (letter) => letter.toUpperCase());
  const names = [title, name, name.toUpperCase()].filter((one) => !UNKNOWN.test(one));
  const kinds: Record<string, string[]> = {
    gc: ['gc='],
    generalcategory: ['gc='],
    sc: ['sc='],
    script: ['sc='],
    scx: ['scx='],
    scriptextensions: ['scx='],
  };
  const prefixes =
    wanted === null ? ['', 'Script='] : Object.hasOwn(kinds, wanted) ? (kinds[wanted] ?? []) : [];
  for (const prefix of prefixes) {
    for (const one of names) {
      if (/^\w+$/.test(one) && isProperty(prefix + one)) return prefix + one;
    }
  }
  return null;
}

/** With `u`, because `v` has properties of whole texts too. */
function isProperty(name: string): boolean {
  try {
    return new RegExp(`\\p{${name}}`, 'u').unicode;
  } catch {
    return false;
  }
}

/** What a `\` begins. */
type Escape =
  | { type: 'char'; char: string }
  /** `text` stands in `[…]`. `isPlain`: the case of letters does not matter for it. */
  | { type: 'class'; text: string; isPlain: boolean; size: number }
  | { type: 'assertion'; text: string };

class PatternReader {
  readonly #chars: string[];
  readonly #names = new Set<string>();
  /** Whether case was ignored where it matters: both, and the browser cannot do it. */
  readonly #cases = new Set<boolean>();
  /** Whether it asks for a place without a word on one side. */
  #hasNoWord = false;
  /** How much text the classes with `&&`, `--` and `~~` have taken. */
  #combined = 0;
  #at = 0;
  #settings: Settings;
  /** What only this server refuses. The program looks for other errors first. */
  #deferred: Text | null = null;

  constructor(source: string, flags: string) {
    this.#chars = Array.from(source);
    const has = (flag: string) => flags.includes(flag);
    this.#settings = { i: has('i'), m: has('m'), s: has('s'), x: has('x') };
  }

  read(): { text: string; ignoresCase: boolean; size: number } {
    const { text, depth, size } = this.#alternatives(0);
    if (this.#at < this.#chars.length) this.#fail(); // a `)` too many
    if (depth > DEPTH) this.#fail();
    if (this.#deferred !== null) this.#fail(this.#deferred);
    if (size > SIZE || text.length > WRITTEN) this.#fail(TOO_LARGE);
    if (this.#cases.size > 1) this.#fail();
    // V8 also looks for these between the two halves of a pair, unless it is led there.
    const isLed = this.#hasNoWord;
    return { text: isLed ? `^[^]*?(?:${text})` : text, ignoresCase: this.#cases.has(true), size };
  }

  #fail(message: Text = NOT_VALID): never {
    throw new PatternError(message);
  }

  get #char(): string | undefined {
    return this.#chars[this.#at];
  }

  #take(text: string): boolean {
    for (const [i, char] of [...text].entries()) if (this.#chars[this.#at + i] !== char) return false;
    this.#at += text.length;
    return true;
  }

  /** With the flag `x`, blanks and comments mean nothing. */
  #skip(): void {
    if (this.#settings.x) this.#at = this.#behindBlanks(this.#at);
  }

  #behindBlanks(from: number): number {
    let at = from;
    for (;;) {
      if (isBlank(this.#chars[at])) {
        at += 1;
      } else if (this.#chars[at] === '#') {
        while (at < this.#chars.length && this.#chars[at] !== '\n') at += 1;
      } else {
        return at;
      }
    }
  }

  // ------------------------------------------------------------- the levels

  /** `a|b`, up to a `)` or the end. A flag that is set in it holds up to there. */
  #alternatives(around: number): Part {
    // The program reads the whole pattern first; only the message could be another one.
    if (around > DEPTH) this.#fail();
    const parts = [this.#sequence(around)];
    while (this.#take('|')) parts.push(this.#sequence(around));
    const [only] = parts;
    if (parts.length === 1 && only) return only;
    return {
      text: parts.map(({ text }) => text).join('|'),
      depth: 1 + Math.max(...parts.map(({ depth }) => depth)),
      size: parts.reduce((sum, { size }) => sum + size, 0),
    };
  }

  #sequence(around: number): Part {
    const parts: Part[] = [];
    // `(?i)` counts as a part, but nothing can be repeated behind it.
    let flags = 0;
    let canRepeat = false;
    for (;;) {
      this.#skip();
      const char = this.#char;
      if (char === undefined || char === '|' || char === ')') break;
      if ('*+?{'.includes(char)) {
        const last = parts.pop();
        if (!canRepeat || !last) this.#fail();
        parts.push(this.#repeated(last));
        continue;
      }
      const part = char === '(' ? this.#group(around) : this.#one(char);
      canRepeat = part !== null;
      if (part) parts.push(part);
      else flags += 1;
    }
    const depth = parts.reduce((most, part) => Math.max(most, part.depth), 0);
    return {
      text: parts.map(({ text }) => text).join(''),
      depth: depth + (parts.length + flags > 1 ? 1 : 0),
      size: parts.reduce((sum, { size }) => sum + size, 0),
    };
  }

  #repeated({ text, depth, size }: Part): Part {
    const char = this.#char as string;
    let sign = char;
    let times = 1;
    if (char === '{') {
      const [least, most] = this.#counts();
      sign = most === null ? `{${least},}` : `{${least},${most}}`;
      times = Math.max(most ?? least + 1, 1);
    } else {
      this.#at += 1;
    }
    this.#take('?'); // whether it takes few or many does not matter for a test
    // The browser repeats no place such as `$` by itself.
    return {
      text: `(?:(?:${text})${sign})`,
      depth: depth + 1,
      size: (size + (char === '{' ? 0 : SIZES.repeated)) * times,
    };
  }

  /** `{2}`, `{2,}`, `{2,3}`. `null`: without an end. */
  #counts(): [number, number | null] {
    this.#at += 1;
    this.#skip();
    const least = this.#count();
    let most: number | null | undefined = least;
    if (this.#take(',')) {
      this.#skip();
      most = this.#char === '}' ? null : this.#count();
    }
    if (least === undefined || most === undefined || !this.#take('}')) this.#fail();
    this.#skip();
    if (most !== null && least > most) this.#fail();
    return [least, most];
  }

  /** Blanks may stand around it, whatever the flags. */
  #count(): number | undefined {
    while (isBlank(this.#char)) this.#at += 1;
    let digits = '';
    while (/^[0-9]$/.test(this.#char ?? '')) {
      digits += this.#char;
      this.#at += 1;
      this.#skip();
    }
    while (isBlank(this.#char)) this.#at += 1;
    this.#skip();
    return digits === '' || Number(digits) > 0xffff_ffff ? undefined : Number(digits);
  }

  /** What stands in `( )`. `null` for `(?i)`, which only sets flags. */
  #group(around: number): Part | null {
    this.#at += 1;
    this.#skip();
    for (const sign of ['?=', '?!', '?<=', '?<!']) if (this.#take(sign)) this.#fail(LOOK_AROUND);
    const before = this.#settings;
    if (this.#take('?P<') || this.#take('?<')) {
      this.#name();
    } else if (this.#take('?')) {
      const settings = this.#flags();
      this.#settings = settings;
      if (this.#take(')')) return null;
      this.#at += 1; // the colon
    }
    const { text, depth, size } = this.#alternatives(around + 1);
    if (!this.#take(')')) this.#fail();
    this.#settings = before;
    // Nobody asks what a group has found.
    return { text: `(?:${text})`, depth: depth + 1, size: size + SIZES.byte };
  }

  #name(): void {
    let name = '';
    while (this.#char !== '>') {
      const char = this.#char ?? '';
      const isGood = name === '' ? /^[_\p{Alphabetic}]$/u : /^[_.[\]\p{Alphabetic}\p{N}]$/u;
      if (!isGood.test(char)) this.#fail();
      name += char;
      this.#at += 1;
    }
    this.#at += 1;
    if (name === '' || this.#names.has(name)) this.#fail();
    this.#names.add(name);
  }

  /** The flags up to the `:` or the `)`. */
  #flags(): Settings {
    const settings = { ...this.#settings };
    const seen = new Set<string>();
    for (; this.#char !== ':' && this.#char !== ')'; this.#at++) {
      const flag = this.#char ?? '';
      if (!/^[imsxuUR-]$/.test(flag) || seen.has(flag)) this.#fail();
      const isOn = !seen.has('-');
      seen.add(flag);
      if (flag === 'i' || flag === 'm' || flag === 's' || flag === 'x') settings[flag] = isOn;
      // `u` is on already, and `U` does not matter for a test.
      else if ((flag === 'u' && !isOn) || (flag === 'R' && isOn)) this.#deferred ??= DEFERRED[flag] ?? null;
    }
    const last = [...seen].at(-1);
    if (last === '-' || (last === undefined && this.#char === ')')) this.#fail();
    return settings;
  }

  /** One character, class or place. */
  #one(char: string): Part {
    const leaf = (text: string, size: number): Part => ({ text, depth: 0, size });
    if (char === '[') return this.#class();
    if (char === '\\') {
      const found = this.#escape();
      if (found.type === 'assertion') {
        this.#hasNoWord ||= NO_WORD.has(found.text);
        return leaf(found.text, SIZES.assertion);
      }
      if (found.type === 'char') return this.#literal(found.char);
      if (!found.isPlain) this.#cases.add(this.#settings.i);
      return leaf(`[${found.text}]`, found.size);
    }
    this.#at += 1;
    const { m, s } = this.#settings;
    if (char === '.') return leaf(s ? '[^]' : '[^\\n]', SIZES.dot);
    if (char === '^') return leaf(m ? '(?<![^\\n])' : '^', SIZES.assertion);
    if (char === '$') return leaf(m ? '(?![^\\n])' : '$', SIZES.assertion);
    return this.#literal(char);
  }

  #literal(char: string): Part {
    const isCased = hasCase(char);
    if (isCased) this.#cases.add(this.#settings.i);
    return {
      text: literal(char),
      depth: 0,
      size: isCased && this.#settings.i ? SIZES.cased : SIZES.byte * utf8Length(char),
    };
  }

  // ------------------------------------------------------------ the escapes

  #escape(): Escape {
    this.#at += 1;
    const char = this.#char;
    if (char === undefined) this.#fail();
    if (/[0-9]/.test(char)) this.#fail(BACK_REFERENCE);
    this.#at += 1;
    if (char === 'x' || char === 'u' || char === 'U') return { type: 'char', char: this.#hex(char) };
    if (char === 'p' || char === 'P') return this.#property(char === 'P');
    const perl = PERL[char.toLowerCase()];
    if (perl) {
      const text = char === char.toLowerCase() ? perl : `[^${perl}]`;
      return { type: 'class', text, isPlain: true, size: PERL_SIZES[char] ?? 0 };
    }
    if (char === 'b' && this.#char === '{') {
      const boundary = this.#boundary();
      if (boundary) return { type: 'assertion', text: boundary };
    }
    const assertion = Object.hasOwn(ASSERTIONS, char) ? ASSERTIONS[char] : undefined;
    if (assertion) return { type: 'assertion', text: assertion };
    const control = Object.hasOwn(CONTROLS, char) ? CONTROLS[char] : undefined;
    if (control) return { type: 'char', char: control };
    // Every sign of ASCII can stand behind a `\`.
    if (!/^[\0-\x7f]$/.test(char) || /[A-Za-z]/.test(char)) this.#fail();
    return { type: 'char', char };
  }

  /** `\x41`, `\u0041`, `\U00000041`, `\x{41}`. */
  #hex(kind: 'x' | 'u' | 'U'): string {
    let digits = '';
    if (this.#take('{')) {
      while (/^[0-9a-fA-F]$/.test(this.#char ?? '')) {
        digits += this.#char;
        this.#at += 1;
      }
      if (!this.#take('}')) this.#fail();
    } else {
      const length = { x: 2, u: 4, U: 8 }[kind];
      digits = this.#chars.slice(this.#at, this.#at + length).join('');
      if (!/^[0-9a-fA-F]+$/.test(digits) || digits.length !== length) this.#fail();
      this.#at += length;
    }
    this.#skip();
    const code = Number.parseInt(digits, 16);
    // Half a surrogate pair is no character.
    if (!(code <= 0x10_ffff) || (code >= 0xd800 && code < 0xe000)) this.#fail();
    return String.fromCodePoint(code);
  }

  /** `\pL`, `\p{Greek}`, `\p{sc=Greek}`. */
  #property(isNegated: boolean): Escape {
    this.#skip();
    let name = this.#char;
    if (name === undefined || name === '\\') this.#fail();
    this.#at += 1;
    if (name === '{') {
      const end = this.#chars.indexOf('}', this.#at);
      if (end < 0) this.#fail();
      name = this.#chars.slice(this.#at, end).join('');
      this.#at = end + 1;
    } else {
      this.#skip();
    }
    const isUnequal = name.includes('!=');
    const property = propertyOf(name.replace('!=', '='));
    if (property === null) this.#deferred ??= NOT_VALID;
    // V8 forgets the letters that ignored case adds to `\p{ASCII}`.
    const text = property === 'ASCII' ? (ASCII.ascii as string) : `\\p{${property ?? 'L'}}`;
    return {
      type: 'class',
      text: isNegated === isUnequal ? text : `[^${text}]`,
      isPlain: false,
      size: SIZES.property,
    };
  }

  /** `\b{start}` and the like. Nothing for a `{` that says how often. */
  #boundary(): string | null {
    const open = this.#at;
    this.#at += 1;
    this.#skip();
    if (this.#char === undefined) this.#fail();
    if (!/^[A-Za-z-]$/.test(this.#char)) {
      this.#at = open;
      return null;
    }
    let name = '';
    while (/^[A-Za-z-]$/.test(this.#char ?? '')) {
      name += this.#char;
      this.#at += 1;
      this.#skip();
    }
    if (!this.#take('}') || !Object.hasOwn(BOUNDARIES, name)) this.#fail();
    return BOUNDARIES[name] ?? null;
  }

  // ------------------------------------------------------------- the classes

  /** `[…]`. In it can be other ones, `&&`, `--` and `~~`. */
  #class(around = 0): Part {
    if (around > DEPTH) this.#fail();
    this.#at += 1;
    this.#skip();
    const isNegated = this.#take('^');
    this.#skip();
    /** What stands before the last sign, and that sign. */
    let left: Part | null = null;
    let sign = '';
    let items: Part[] = [];
    const add = (text: string, size = SIZES.range) => items.push({ text, depth: 0, size });
    while (this.#take('-')) {
      add(literal('-'));
      this.#skip();
    }
    if (items.length === 0 && this.#take(']')) add(literal(']'));
    const joined = (): Part => {
      const right = {
        text: `[${items.map(({ text }) => text).join('')}]`,
        depth: Math.max(0, ...items.map(({ depth }) => depth)) + (items.length > 1 ? 1 : 0),
        size: Math.max(SIZES.range, ...items.map(({ size }) => size)),
      };
      items = [];
      return left ? this.#combine(left, sign, right) : right;
    };
    for (;;) {
      this.#skip();
      const char = this.#char;
      if (char === undefined) this.#fail();
      if (char === ']') break;
      const found = ['&&', '--', '~~'].find((one) => this.#take(one));
      if (found) {
        left = joined();
        sign = found;
      } else if (char === '[') {
        const ascii = this.#ascii();
        if (ascii) add(ascii);
        else items.push(this.#class(around + 1));
      } else {
        const [text, size] = this.#range();
        add(text, size);
      }
    }
    this.#at += 1;
    const { text, depth, size } = joined();
    if (text.split('[').length > CLASSES) this.#fail(TOO_LARGE);
    return {
      text: isNegated ? `[^${text}]` : text,
      depth: depth + 1,
      size: isNegated ? size + SIZES.dot : size,
    };
  }

  /** `[:alpha:]` or `[:^alpha:]`. Without a known name it is a class like any other. */
  #ascii(): string | null {
    const end = this.#chars.indexOf(']', this.#at);
    const text = end - this.#at > 12 ? '' : this.#chars.slice(this.#at, end + 1).join('');
    const [, negation = '', name = ''] = /^\[:(\^?)([a-z]+):\]$/.exec(text) ?? [];
    if (!Object.hasOwn(ASCII, name)) return null;
    this.#cases.add(this.#settings.i);
    this.#at = end + 1;
    return `[${negation}${ASCII[name]}]`;
  }

  /** `a`, `a-z` or `\d` in a class. */
  #range(): [text: string, size: number] {
    const first = this.#item();
    this.#skip();
    if (this.#char === undefined) this.#fail();
    const next = this.#settings.x ? this.#behindBlanks(this.#at + 1) : this.#at + 1;
    if (this.#char !== '-' || [']', '-'].includes(this.#chars[next] ?? '')) {
      if (first.type === 'assertion') this.#fail();
      if (first.type === 'class') {
        if (!first.isPlain) this.#cases.add(this.#settings.i);
        return [first.text, first.size];
      }
      if (hasCase(first.char)) this.#cases.add(this.#settings.i);
      return [literal(first.char), SIZES.range];
    }
    this.#at += 1;
    this.#skip();
    if (this.#char === undefined) this.#fail();
    const last = this.#item();
    if (first.type !== 'char' || last.type !== 'char') this.#fail();
    if ((first.char.codePointAt(0) ?? 0) > (last.char.codePointAt(0) ?? 0)) this.#fail();
    this.#cases.add(this.#settings.i);
    return [`${literal(first.char)}-${literal(last.char)}`, SIZES.range];
  }

  #item(): Escape {
    const char = this.#char as string;
    if (char === '\\') return this.#escape();
    this.#at += 1;
    return { type: 'char', char };
  }

  /** Two classes with `&&`, `--` or `~~` between them. */
  #combine(left: Part, sign: string, right: Part): Part {
    const [a, b] = [left.text, right.text];
    // Before it is made: with `~~` each side stands in it twice.
    const length = (a.length + b.length) * (sign === '~~' ? 2 : 1);
    this.#combined += length;
    if (length > COMBINED || this.#combined > WRITTEN) this.#fail(TOO_LARGE);
    const text = sign === '~~' ? `[[${a}--${b}][${b}--${a}]]` : `[${a}${sign}${b}]`;
    return { text, depth: Math.max(left.depth, right.depth) + 1, size: left.size + right.size };
  }
}
