// Edits of one JSON text (design spec, section 10, "Spacing of a raw edit" and "Bulk
// changes"), as `crates/bigjson-core/src/overlay/text.rs` does them. A text is never written
// anew: each edit is a list of splices. `crates/bigjson-core/tests/edits/cases.json` has cases
// for both.
import type { BulkAction } from '../protocol/index.ts';
import type { Text } from '../text.ts';
import * as json from '../texts/json.ts';
import { TESTED_BYTES } from './limits.ts';
import { EACH, type Node, parse, type Step } from './query.ts';
import { type Child, childrenOf, nameOf, wellFormed, withoutSpace } from './text.ts';

/** New text in the place of a part of a text. An empty part: it is put in before `from`. */
export interface Splice {
  from: number;
  to: number;
  text: string;
  /** Of the value of a member, one that is there or a new one: where its object starts. */
  owner?: number;
}

/**
 * What is done to the values that a path leads to: `Act` in the core. `isOne`: only the one member
 * that a change of one record is about gets the name.
 */
export type Act =
  { do: 'set'; text: string } | { do: 'remove' } | { do: 'rename'; to: string; isOne?: boolean };

/** The text with its splices, which are in order and do not overlap. */
export function applied(text: string, splices: readonly Splice[]): string {
  let out = '';
  let at = 0;
  for (const { from, to, text: put } of splices) {
    out += text.slice(at, from) + put;
    at = to;
  }
  return out + text.slice(at);
}

// ------------------------------------------------------------------ JSON text

const SPACE = ' \t\r\n';
const isSpace = (char: string | undefined) => char !== undefined && SPACE.includes(char);

/** A name as JSON text. `JSON.stringify` also writes half a surrogate pair as an escape. */
export const nameText = (name: string): string => JSON.stringify(wellFormed(name));

export function isJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

export const isSameButForSpace = (one: string, other: string): boolean =>
  one === other || withoutSpace(one) === withoutSpace(other);

/** Where the value starts and ends, without the white space around it. */
export function valueIn(text: string): { from: number; to: number } {
  let [from, to] = [0, text.length];
  while (from < to && isSpace(text[from])) from += 1;
  while (from < to && isSpace(text[to - 1])) to -= 1;
  return { from, to };
}

const BELONGS_TO_WORD = /[a-z0-9.+_-]/i;
const NUMBER = /-?(?:0|[1-9]\d*)(?:\.\d+)?(?:e[+-]?\d+)?/iy;
/** The start of a number that the text ends in. */
const NUMBER_START = /(?:-|-?(?:0|[1-9]\d*)(?:\.|(?:\.\d+)?e[+-]?))$/iy;
const ESCAPE = /\\(?:["\\/bfnrt]|u[0-9a-f]{4})/iy;
const ESCAPE_START = /\\(?:u[0-9a-f]{0,3})?$/iy;
/** Only the control characters below the blank are a fault. */
const PLAIN = /[^"\\\p{Cc}]+|[\u007f-\u009f]+/uy;
const WORDS: Record<string, string> = { t: 'true', f: 'false', n: 'null' };

function matchAt(pattern: RegExp, text: string, at: number): number {
  pattern.lastIndex = at;
  return pattern.test(text) ? pattern.lastIndex : -1;
}

/** Why a text is not one valid JSON value: its first fault, in the words of the program. */
export function faultOf(text: string): Text | null {
  const open: ('{' | '[')[] = [];
  let state: 'value' | 'firstItem' | 'firstName' | 'name' | 'colon' | 'after' = 'value';
  let at = 0;
  for (;;) {
    while (isSpace(text[at])) at += 1;
    const char = text[at];
    if (char === undefined) {
      if (open.length > 0) return json.incomplete;
      return state === 'after' ? null : json.empty;
    }
    const isValue: boolean = state === 'value' || state === 'firstItem';
    const isName: boolean = state === 'name' || state === 'firstName';
    if (char === '"' && (isValue || isName)) {
      const end = endOfString(text, at);
      if (typeof end !== 'number') return end;
      at = end;
      state = isName ? 'colon' : 'after';
    } else if (isValue && (char === '{' || char === '[')) {
      open.push(char);
      state = char === '{' ? 'firstName' : 'firstItem';
      at += 1;
    } else if (isValue && /[-\d]/.test(char)) {
      const end = matchAt(NUMBER, text, at);
      if (end === text.length) at = end;
      else if (matchAt(NUMBER_START, text, at) >= 0) return json.incomplete;
      else if (end < 0 || BELONGS_TO_WORD.test(text[end] as string)) return json.unexpected;
      else at = end;
      state = 'after';
    } else if (isValue && char in WORDS) {
      const word = WORDS[char] as string;
      const rest = text.slice(at, at + word.length + 1);
      if (rest.length < word.length && word.startsWith(rest)) return json.incomplete;
      if (!rest.startsWith(word) || BELONGS_TO_WORD.test(rest[word.length] ?? '')) return json.unexpected;
      at += word.length;
      state = 'after';
    } else if (
      (char === ']' && (state === 'firstItem' || state === 'after') && open.at(-1) === '[') ||
      (char === '}' && (state === 'firstName' || state === 'after') && open.at(-1) === '{')
    ) {
      open.pop();
      state = 'after';
      at += 1;
    } else if (state === 'after' && open.length === 0) {
      return json.trailing;
    } else if (state === 'after' && char === ',') {
      state = open.at(-1) === '{' ? 'name' : 'value';
      at += 1;
    } else if (state === 'colon' && char === ':') {
      state = 'value';
      at += 1;
    } else {
      return json.unexpected;
    }
  }
}

/** After its closing quote, or what is wrong with it. */
function endOfString(text: string, start: number): number | Text {
  for (let at = start + 1; ; ) {
    const char = text[at];
    if (char === undefined) return json.incomplete;
    if (char === '"') return at + 1;
    if (char === '\\') {
      const end = matchAt(ESCAPE, text, at);
      if (end < 0) return matchAt(ESCAPE_START, text, at) < 0 ? json.escape : json.incomplete;
      at = end;
    } else {
      at = matchAt(PLAIN, text, at);
      if (at < 0) return json.control;
    }
  }
}

// ----------------------------------------------------------------------- paths

/** Reads path text such as `items[].price`. `null`: it is none. */
export function pathOf(text: string): readonly Step[] | null {
  let node: Node;
  try {
    node = parse(text);
  } catch {
    return null;
  }
  // A path alone is a condition: whether something is there.
  if (node.type === 'truthy') node = node.item;
  return node.type === 'path' ? node.steps : null;
}

// ----------------------------------------------------------------------- edits

/**
 * What a change does to a record: the splices of `act` in the core. None for a text that is not
 * one valid JSON value.
 */
export function act(record: string, path: readonly Step[], what: Act): Splice[] {
  const last = path.at(-1);
  if (what.do !== 'set' && typeof last !== 'string') return [];
  if (what.do === 'rename' && what.to === last) return [];
  if (!isJson(record)) return [];
  const splices: Splice[] = [];
  const { from, to } = valueIn(record);
  visit(record, from, to, path, what, splices);
  return splices;
}

function visit(
  record: string,
  from: number,
  to: number,
  path: readonly Step[],
  what: Act,
  splices: Splice[],
  owner?: number,
): void {
  const [step, ...rest] = path;
  if (step === undefined) {
    if (what.do === 'set' && !isSameButForSpace(record.slice(from, to), what.text)) {
      splices.push({ from, to, text: what.text, ...(owner !== undefined && { owner }) });
    }
    return;
  }
  const text = record.slice(from, to);
  const isObject = text.startsWith('{');
  if (isObject !== (typeof step === 'string')) return;
  const children = childrenOf(text);
  if (!children) return;
  if (typeof step !== 'string') {
    const items = step === EACH ? children : [children.at(step)];
    for (const item of items) {
      if (item) visit(record, from + item.valueStart, from + item.end, rest, what, splices);
    }
    return;
  }
  const isNamed = (name: string) => (child: Child) => nameOf(child.name ?? '""') === wellFormed(name);
  if (rest.length > 0 || what.do === 'set') {
    // A path leads to the last member with a name.
    const member = children.findLast(isNamed(step));
    if (member) visit(record, from + member.valueStart, from + member.end, rest, what, splices, from);
    else if (rest.length === 0 && what.do === 'set')
      splices.push(added(record, from, to, children, step, what.text));
    return;
  }
  const takesOld = isNamed(step);
  if (!children.some(takesOld)) return;
  const goes = what.do === 'rename' ? isNamed(what.to) : takesOld;
  splices.push(
    ...takenOut(text, children, goes, (child) => {
      if (what.do !== 'rename' || !takesOld(child)) return null;
      const end = child.start + (child.name ?? '').length;
      return { from: child.start, to: end, text: nameText(what.to) };
    }).map((splice) => ({ ...splice, from: from + splice.from, to: from + splice.to })),
  );
}

/**
 * Takes children out of an array or object: those side by side go as one, with one comma.
 * `also` says what else is done to one that stays.
 */
export function takenOut(
  text: string,
  children: readonly Child[],
  goes: (child: Child, at: number) => boolean,
  also: (child: Child) => Splice | null = () => null,
): Splice[] {
  const splices: Splice[] = [];
  let stays: number | null = null;
  let from: number | null = null;
  let end = 0;
  for (const [at, child] of children.entries()) {
    end = child.end;
    if (goes(child, at)) {
      from ??= child.start;
      continue;
    }
    if (from !== null) splices.push({ from, to: child.start, text: '' });
    from = null;
    stays = child.end;
    const more = also(child);
    if (more) splices.push(more);
  }
  if (from !== null) {
    // With the comma before it, or all that is between the brackets.
    splices.push(
      stays === null ? { from: 1, to: text.length - 1, text: '' } : { from: stays, to: end, text: '' },
    );
  }
  return splices;
}

/** A new member at the end of an object, spaced like the one before it. */
function added(
  record: string,
  from: number,
  to: number,
  members: readonly Child[],
  name: string,
  value: string,
): Splice {
  const last = members.at(-1);
  if (!last) {
    const inside = record.slice(from + 1, to - 1);
    return { from: to - 1, to: to - 1, text: `${nameText(name)}:${value}${inside}`, owner: from };
  }
  const nameEnd = last.start + (last.name ?? '').length;
  const colon = record.slice(from + nameEnd, from + last.valueStart);
  const endBefore = members.at(-2)?.end;
  let before = record.slice(from + (endBefore ?? 1), from + last.start);
  if (before === '' && colon.endsWith(' ')) before = ' ';
  const comma = endBefore === undefined ? ',' : '';
  const at = from + last.end;
  return { from: at, to: at, text: `${comma}${before}${nameText(name)}${colon}${value}`, owner: from };
}

/** As `overlay::text::act` in the core. A path that cannot be read changes nothing. */
export function acted(record: string, action: Exclude<BulkAction, { op: 'delete' }>): string {
  const path = pathOf(action.path);
  return path ? applied(record, act(record, path, actOf(action))) : record;
}

export function actOf(action: Exclude<BulkAction, { op: 'delete' }>): Act {
  if (action.op === 'set') return { do: 'set', text: action.text };
  return action.op === 'rename' ? { do: 'rename', to: action.to } : { do: 'remove' };
}

// --------------------------------------------------------------------- spacing

/** How a text is spaced: `Style` in the core. */
export type Style =
  | { isWide: boolean }
  | {
      /** What a level is indented by. */
      indent: string;
      /** What stands before the first character of the line in which the text begins. */
      base: string;
      lineEnd: '\n' | '\r\n';
    };

/** The white space at the start of a text, up to a line end. */
export const indentOf = (text: string): string => /^[ \t]*/.exec(text)?.[0] ?? '';
/** A text in a broken record can have no end. */
const PIECE = /"[^"\\]*(?:\\.[^"\\]*)*"|[ \t\r\n]+|[^"]|".*/gsy;

/**
 * That of a text. `lineStart` is what stands before it on its first line, when it lies in a
 * document; `null` for a line of a file.
 */
export function styleOf(text: string, lineStart: string | null): Style {
  let isWide: boolean | null = null;
  let depth = 0;
  let isBeforeChild = false;
  let lineEnd = -1;
  let at = 0;
  for (const [piece] of text.matchAll(PIECE)) {
    const start = at;
    at += piece.length;
    if (isSpace(piece[0])) {
      const last = piece.lastIndexOf('\n');
      if (last >= 0) lineEnd = start + last;
      continue;
    }
    if (lineStart !== null && lineEnd >= 0 && isBeforeChild && piece !== ']' && piece !== '}') {
      const base = indentOf(lineStart);
      const line = text.slice(lineEnd + 1, start);
      // Less than the line of the text begins with: such a document has no levels.
      const inside = line.startsWith(base) ? line.slice(base.length) : '';
      const indent = inside.slice(0, Math.floor(inside.length / Math.max(1, depth)));
      return { indent, base, lineEnd: text[lineEnd - 1] === '\r' ? '\r\n' : '\n' };
    }
    lineEnd = -1;
    isBeforeChild = piece === '[' || piece === '{' || piece === ',';
    if (piece === '[' || piece === '{') depth += 1;
    if (piece === ']' || piece === '}') depth -= 1;
    if (piece === ':' || piece === ',') isWide ??= text[at] === ' ';
  }
  return { isWide: isWide ?? false };
}

/** A valid text in the spacing of its place. Digits and escapes stay as they are. */
export function respaced(text: string, style: Style): string {
  let size = 0;
  space(text, style, (part, times) => {
    size += part.length * times;
  });
  // Each level can cost an indent for each item in it, so a short text can become huge.
  const chosen = 'indent' in style && size > TESTED_BYTES ? { isWide: true } : style;
  const parts: string[] = [];
  space(text, chosen, (part, times) => {
    parts.push(times === 1 ? part : part.repeat(times));
  });
  return parts.join('');
}

function space(text: string, style: Style, give: (part: string, times: number) => void): void {
  let depth = 0;
  let isOpened = false;
  const newLine = () => {
    if (!('indent' in style)) return;
    give(style.lineEnd + style.base, 1);
    give(style.indent, depth);
  };
  for (const [piece] of text.matchAll(PIECE)) {
    if (isSpace(piece[0])) continue;
    const opens = piece === '[' || piece === '{';
    const closes = piece === ']' || piece === '}';
    if (closes) depth -= 1;
    // Empty brackets stay together.
    if (isOpened !== closes) newLine();
    isOpened = opens;
    if (opens) depth += 1;
    give(piece, 1);
    if (piece !== ':' && piece !== ',') continue;
    if ('indent' in style ? piece === ':' : style.isWide) give(' ', 1);
    else newLine();
  }
}
