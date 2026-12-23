// The text of a record as tokens, exactly as it is written. No value is built:
// numbers keep their digits and members their order, also repeated ones.
//
// Any text is accepted: one that was cut, and one that is not JSON at all. Nesting
// costs no call stack, and a place is linked to the one around it, so that the
// path of a value is only built when somebody asks for it.
import type { OutlinePart, PathStep, Stub, ValuePath } from './protocol/index.ts';

/** The place of a value in its record. */
export interface At {
  readonly parent: At | null;
  /** The name or position in the value around it. `null` for the record itself. */
  readonly step: PathStep | null;
  readonly depth: number;
}

export type TokenKind =
  | 'space'
  | 'open'
  | 'close'
  | 'comma'
  | 'colon'
  | 'name'
  | 'string'
  | 'number'
  | 'bool'
  | 'null'
  | 'stub'
  /** Not JSON. */
  | 'other';

export interface Token {
  readonly kind: TokenKind;
  /** As it is in the file. Empty for a stub. */
  readonly text: string;
  /**
   * The value that the token is or opens; for `close`, the one it closes; for
   * `name`, the member. For all others the value around them.
   */
  readonly at: At;
  /** The text ends here although there was more. */
  readonly isCut: boolean;
  readonly stub?: Stub;
}

export const ROOT: At = { parent: null, step: null, depth: 0 };

export function pathOf(at: At): ValuePath {
  const path: ValuePath = [];
  for (let place: At | null = at; place; place = place.parent) if (place.step !== null) path.push(place.step);
  return path.reverse();
}

/** The text of a string without its quotes and escapes. What cannot be read stays as it is. */
export function unquoted(text: string): string {
  const isWhole = text.length > 1 && text.endsWith('"');
  if (isWhole && !text.includes('\\')) return text.slice(1, -1);
  try {
    return JSON.parse(text) as string;
  } catch {
    return text.slice(1, isWhole ? -1 : undefined);
  }
}

/**
 * Reads a text, or the parts of an outline, bit by bit.
 *
 * @param isCut  the text is only the start of the whole: the last token is marked
 * @param root   the place of the value that the text is
 */
export function* tokensOf(
  parts: string | readonly OutlinePart[],
  isCut = false,
  root: At = ROOT,
): Generator<Token, void> {
  let last: Token | null = null;
  for (const token of read(typeof parts === 'string' ? [parts] : parts, root)) {
    if (last) yield last;
    last = token;
  }
  if (last) yield isCut ? { ...last, isCut } : last;
}

/** An array or object that is open. */
interface Frame {
  at: At;
  isObject: boolean;
  /** The next string is the name of a member. */
  wantsName: boolean;
  /** Where the next value stands. */
  step: PathStep;
}

function* read(parts: readonly OutlinePart[], root: At): Generator<Token, void> {
  const frames: Frame[] = [];
  let frame: Frame | undefined;
  const placeOf = (step: PathStep): At =>
    frame ? { parent: frame.at, step, depth: frame.at.depth + 1 } : root;

  for (const part of parts) {
    if (typeof part !== 'string') {
      yield { kind: 'stub', text: '', at: placeOf(frame?.step ?? 0), isCut: false, stub: part };
      continue;
    }
    for (let start = 0, end = 0; start < part.length; start = end) {
      end = endOfToken(part, start);
      const text = part.slice(start, end);
      let kind = kindOf(text);
      let at = frame?.at ?? root;
      if (kind === 'string' && frame?.wantsName) {
        kind = 'name';
        frame.wantsName = false;
        frame.step = unquoted(text);
        at = placeOf(frame.step);
      } else if (kind === 'comma') {
        if (frame?.isObject) frame.wantsName = true;
        else if (frame) frame.step = (frame.step as number) + 1;
      } else if (kind === 'close') {
        frames.pop();
        frame = frames.at(-1);
      } else if (kind !== 'space' && kind !== 'colon') {
        at = placeOf(frame?.step ?? 0);
      }
      yield { kind, text, at, isCut: false };
      if (kind === 'open') {
        const isObject = text === '{';
        frame = { at, isObject, wantsName: isObject, step: isObject ? '' : 0 };
        frames.push(frame);
      }
    }
  }
}

const SPACE = /[ \t\r\n]+/y;
const WORD = /[^ \t\r\n"[\]{},:]+/y;

function endOfToken(text: string, start: number): number {
  const char = text[start] as string;
  if (char === '"') return endOfString(text, start);
  for (const pattern of [SPACE, WORD]) {
    pattern.lastIndex = start;
    if (pattern.test(text)) return pattern.lastIndex;
  }
  return start + 1;
}

/** Looks for the quote without a `\` that belongs to it. A cut string ends with the text. */
function endOfString(text: string, start: number): number {
  for (let quote = text.indexOf('"', start + 1); quote >= 0; quote = text.indexOf('"', quote + 1)) {
    let before = quote;
    while (text[before - 1] === '\\') before -= 1;
    if ((quote - before) % 2 === 0) return quote + 1;
  }
  return text.length;
}

const KINDS: Record<string, TokenKind> = {
  ' ': 'space',
  '\t': 'space',
  '\r': 'space',
  '\n': 'space',
  '{': 'open',
  '[': 'open',
  '}': 'close',
  ']': 'close',
  ',': 'comma',
  ':': 'colon',
  '"': 'string',
};

function kindOf(text: string): TokenKind {
  const first = text[0] as string;
  if (Object.hasOwn(KINDS, first)) return KINDS[first] as TokenKind;
  if (/^[-\d]/.test(first)) return 'number';
  // Also the start of such a word: the text may have been cut inside it.
  if ('true'.startsWith(text) || 'false'.startsWith(text)) return 'bool';
  return 'null'.startsWith(text) ? 'null' : 'other';
}
