// Helpers for JSON text. The demo server cuts and measures text as the real one
// does: in UTF-8 bytes.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Size of a text in UTF-8 bytes. */
export function utf8Length(text: string): number {
  let length = text.length;
  // Without a buffer: the demo measures each record of its large files.
  for (let at = 0; at < text.length; at++) {
    const code = text.charCodeAt(at);
    if (code < 0x80) continue;
    // Half a character is written as one sign of three bytes. A whole pair has two letters and four bytes.
    const isPair = (code & 0xfc00) === 0xd800 && (text.charCodeAt(at + 1) & 0xfc00) === 0xdc00;
    length += code < 0x800 ? 1 : 2;
    if (isPair) at += 1;
  }
  return length;
}

/** With `\ufffd` for each half of a surrogate pair, as the program reads a name. */
export const wellFormed = (text: string): string => text.replace(/\p{Surrogate}/gu, '\ufffd');

/** The name of a member, from its literal with quotes and escapes. */
export const nameOf = (literal: string): string =>
  literal.includes('\\') ? wellFormed(JSON.parse(literal) as string) : literal.slice(1, -1);

/** `text.trim().is_empty()` in Rust. JavaScript's `trim` has other white space. */
export const isBlank = (text: string): boolean => /^\p{White_Space}*$/u.test(text);

/** The start of a text, at most `max` bytes long, cut between characters. */
export function cutToBytes(text: string, max: number): string {
  if (text.length * 3 <= max) return text;
  const bytes = encoder.encode(text);
  if (bytes.length <= max) return text;
  let end = max;
  // A byte 10xxxxxx is inside a character: go back to the start of that one.
  while (end > 0 && ((bytes[end] ?? 0) & 0xc0) === 0x80) end -= 1;
  return decoder.decode(bytes.subarray(0, end));
}

/** JSON text without the white space outside its strings. */
export const withoutSpace = (json: string): string =>
  json.replace(
    /("[^"\\]*(?:\\.[^"\\]*)*(?:"|$))|[ \t\r\n]+/gs,
    (_, string: string | undefined) => string ?? '',
  );

/** A child of a JSON array or object: where it is in the text around it. */
export interface Child {
  /** The name as written, with its quotes. Only in an object. */
  name?: string;
  /** Start of the item, or of the member's name. */
  start: number;
  /** Start of the value. The same as `start` in an array. */
  valueStart: number;
  /** After the value. */
  end: number;
}

const SPACE = /[ \t\r\n]*/y;
const TOKEN = /"[^"\\]*(?:\\.[^"\\]*)*"|[[\]{}]|[^\s,:[\]{}"]+|[,:\s]+/gsy;

function matchAt(pattern: RegExp, text: string, at: number): string {
  pattern.lastIndex = at;
  return pattern.exec(text)?.[0] ?? '';
}

/** Where the value that starts at `start` ends. */
function valueEnd(text: string, start: number): number {
  let depth = 0;
  let at = start;
  do {
    const token = matchAt(TOKEN, text, at);
    if (token === '') throw new Error('not valid JSON');
    if (token === '{' || token === '[') depth += 1;
    if (token === '}' || token === ']') depth -= 1;
    at += token.length;
  } while (depth > 0);
  return at;
}

/** The items or members of a valid JSON array or object; `null` for any other value. */
export function childrenOf(text: string): Child[] | null {
  const skipSpace = (at: number) => at + matchAt(SPACE, text, at).length;
  const open = skipSpace(0);
  const isObject = text[open] === '{';
  if (!isObject && text[open] !== '[') return null;
  const children: Child[] = [];
  let at = skipSpace(open + 1);
  while (text[at] !== '}' && text[at] !== ']') {
    const start = at;
    let name: string | undefined;
    if (isObject) {
      name = matchAt(TOKEN, text, at);
      at = skipSpace(at + name.length);
      at = skipSpace(at + 1); // the colon
    }
    const end = valueEnd(text, at);
    children.push({ ...(name !== undefined && { name }), start, valueStart: at, end });
    at = skipSpace(end);
    if (text[at] === ',') at = skipSpace(at + 1);
  }
  return children;
}
