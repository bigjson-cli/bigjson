// Conditions that the page writes itself. What a condition means, only the server
// knows: here is text and nothing else.
import { pathOf, tokensOf, unquoted } from './jsontext.ts';
import { pathText } from './paths.ts';
import type { ValuePath } from './protocol/index.ts';

/** `or` as a word of its own. A digit may touch it: `a == 1or b`. */
const OR = /\|\||(?<![\p{L}_])or(?![\p{L}\p{N}_])/iu;

/** Where the text in quotes that starts at `start` ends, or -1 when it never does. */
function endOfText(condition: string, start: number): number {
  for (let at = start + 1; at < condition.length; at++) {
    if (condition[at] === '\\') at += 1;
    else if (condition[at] === condition[start]) return at + 1;
  }
  return -1;
}

/** Whether an `or` stands outside quotes; in doubt, whether there is one at all. */
function hasOr(condition: string): boolean {
  if (!OR.test(condition)) return false;
  const mark = /["'/]/g;
  let outside = '';
  let at = 0;
  for (let found = mark.exec(condition); found; found = mark.exec(condition)) {
    const end = found[0] === '/' ? -1 : endOfText(condition, found.index);
    // After a `/` nobody can tell here what stands in quotes: `/"/ or b == "x"`. And a
    // text without an end is no condition. Nothing is read twice, however long it is.
    if (end < 0) return true;
    outside += `${condition.slice(at, found.index)}""`;
    at = end;
    mark.lastIndex = end;
  }
  return OR.test(outside + condition.slice(at));
}

/** A pair of parentheses too many never changes the meaning. */
const guarded = (condition: string): string => (hasOr(condition) ? `(${condition})` : condition);

/** `(a or b) and c`: a side with `or` or `||` outside quotes gets parentheses. An empty `applied` gives `text`. */
export function combine(applied: string, text: string): string {
  const sides = [applied.trim(), text.trim()].filter((side) => side !== '');
  // not a text: syntax of the filter language
  return sides.length < 2 ? (sides[0] ?? '') : sides.map(guarded).join(' and ');
}

/**
 * What "Filter by this" was called on: the JSON text of the value as it stands in the
 * file, so that no number is rounded; or a value that is not here as a whole; or a
 * record that is not valid JSON.
 */
export type Picked =
  | { is: 'text'; text: string }
  | { is: 'part'; kind: 'array' | 'object' | 'string'; children: number | null }
  | { is: 'broken' };

/** Longer texts are looked for by their beginning. */
const SHORT_TEXT = 60;
/** So many members of a whole record are offered. */
const SUMMARY_FIELDS = 8;

const isText = (json: string) => json.startsWith('"');

/** The conditions for "Filter by this", in the order in which they are offered. */
export function conditionsFor(picked: Picked, path: ValuePath): string[] {
  if (picked.is === 'broken') return ['$valid == false'];
  const [first, ...rest] = path;
  if (typeof first === 'number' && (rest.length > 0 || kindOf(picked) !== 'scalar')) {
    // The record is a list. The language has no path for its items, only `any`.
    // not a text: syntax of the filter language
    return conditionsFor(picked, rest).map((condition) => `any(., ${condition})`);
  }
  const name = nameOf(path);
  const kind = kindOf(picked);
  if (kind === 'array') {
    const count = picked.is === 'part' ? picked.children : membersOf(picked.text).length;
    const lengths = count === null ? [] : [`len(${name}) == ${count}`, `len(${name}) > ${count}`];
    return [...lengths, ...presence(path)];
  }
  if (kind === 'object') {
    return path.length === 0 && picked.is === 'text' ? summary(picked.text) : presence(path);
  }
  const isItem = typeof path.at(-1) === 'number';
  // `tags[] == "a"` would do too; "contains" reads better.
  const around = isItem ? path.slice(0, -1) : path;
  if (picked.is === 'part') return presence(around);
  const value = picked.text.trim();
  if (isItem) {
    // not a text: syntax of the filter language
    const contains = `${nameOf(around)} contains ${value}`;
    // not a text: syntax of the filter language
    return [contains, `not (${contains})`, ...presence(around)];
  }
  return [...ofScalar(name, value), ...presence(path)];
}

/** A text of which only a part is here counts as a scalar too. */
function kindOf(picked: Exclude<Picked, { is: 'broken' }>): 'array' | 'object' | 'scalar' {
  if (picked.is === 'part') return picked.kind === 'string' ? 'scalar' : picked.kind;
  const first = picked.text.trimStart()[0];
  return first === '[' ? 'array' : first === '{' ? 'object' : 'scalar';
}

function ofScalar(name: string, value: string): string[] {
  if (isText(value) && unquoted(value).length > SHORT_TEXT) {
    // Not between the two halves of a character.
    const start = unquoted(value)
      .slice(0, SHORT_TEXT)
      .replace(/[\ud800-\udbff]$/, '');
    // not a text: syntax of the filter language
    return [`${name} startswith ${JSON.stringify(start)}`];
  }
  return [
    ...[`${name} == ${value}`, `${name} != ${value}`],
    ...(/^[-\d]/.test(value) ? [`${name} > ${value}`, `${name} < ${value}`] : []),
    // not a text: syntax of the filter language
    ...(isText(value) && value !== '""' ? [`${name} contains ${value}`] : []),
  ];
}

/** The record itself is always there. */
const presence = (path: ValuePath): string[] =>
  path.length > 0 ? [`exists(${nameOf(path)})`, `missing(${nameOf(path)})`] : [];

/** For a whole record: its first short fields. */
function summary(record: string): string[] {
  // Of a name that occurs twice the last value counts.
  const values = new Map(membersOf(record).map(({ name, text }) => [name, text]));
  return [...values]
    .filter(([, text]) => text !== null && (isText(text) ? unquoted(text) : text).length <= SHORT_TEXT)
    .slice(0, SUMMARY_FIELDS)
    .map(([name, text]) => `${nameOf([name])} == ${text}`);
}

/** The items or members of a value. `text` is `null` for one that is a list or an object. */
function membersOf(json: string): { name: string; text: string | null }[] {
  const members: { name: string; text: string | null }[] = [];
  for (const { kind, text, at } of tokensOf(json)) {
    if (at.depth !== 1 || ['space', 'colon', 'comma', 'name', 'close'].includes(kind)) continue;
    members.push({ name: String(pathOf(at)[0]), text: kind === 'open' ? null : text });
  }
  return members;
}

/** The path as text, with every item in the place of one: `items[].price`. */
function nameOf(path: ValuePath): string {
  let name = '';
  for (const step of path) {
    if (typeof step === 'number') name += '[]';
    else {
      const text = pathText([step]);
      name += name && !text.startsWith('.') ? `.${text}` : text;
    }
  }
  return name || '.';
}
