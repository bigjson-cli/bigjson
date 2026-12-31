// The one field that a search looks in: which one a line stands for, how it is called, and what of a
// record is inside it. No DOM, no requests. Whether a record matches, only the server knows.
import { type At, tokensOf } from './jsontext.ts';
import type { Range } from './marks.ts';
import { pathText } from './paths.ts';
import type { PathStep, SearchIn, ValuePath, ViewKind } from './protocol/index.ts';

/** `null` stands for every item of a list. */
type Step = PathStep | null;

/**
 * The field that a value stands for: its path with every item in the place of one. An item is no
 * field itself, so it stands for its list. `null`: the whole record of a list.
 *
 * @param key  the name of the record, in an object container
 */
export function fieldOf(kind: ViewKind, path: ValuePath, key?: string): SearchIn | null {
  const last = path.findLastIndex((step) => typeof step === 'string');
  if (last >= 0) return { path: textOf(path.slice(0, last + 1)) };
  return kind === 'object' && key !== undefined ? { key } : null;
}

/**
 * A field that was chosen in one file, for the records of another: the key of an object is the field
 * with its name in a list. Only for what is asked and marked: what was chosen stays as it is.
 */
export const fieldIn = (kind: ViewKind, field: SearchIn): SearchIn =>
  kind === 'list' && 'key' in field ? { path: textOf([field.key]) } : field;

function textOf(path: ValuePath): string {
  // Behind the record itself a position has to touch a dot of its own: `.[*].title`.
  let text = typeof path[0] === 'number' ? '.' : '';
  for (const step of path) {
    const one = typeof step === 'number' ? '[*]' : pathText([step]);
    text += text !== '' && typeof step === 'string' && !one.startsWith('.') ? `.${one}` : one;
  }
  return text;
}

const STEP = /\.?\[\s*(?:\*|(\d+))?\s*\]|\.("(?:[^"\\]|\\.)*")|\.?([\p{L}_][\p{L}\p{N}_]*)/uy;

/** The steps of a path that the page has written. `null`: it is none. */
function stepsOf(text: string): Step[] | null {
  const steps: Step[] = [];
  STEP.lastIndex = 0;
  while (STEP.lastIndex < text.length) {
    const [, position, quoted, word] = STEP.exec(text) ?? [];
    if (STEP.lastIndex === 0) return null;
    if (word !== undefined) steps.push(word);
    else if (quoted === undefined) steps.push(position === undefined ? null : Number(position));
    else {
      try {
        steps.push(JSON.parse(quoted) as string);
      } catch {
        return null;
      }
    }
  }
  return steps.length > 0 ? steps : null;
}

/**
 * Its name on the page: the path, or a single name. That stands plain when it is a word, and else in
 * quotes, so that `"a.b"` is not taken for `a.b`.
 */
export function nameOf(field: SearchIn): string {
  if ('key' in field) return seen(field.key);
  const [step, ...others] = stepsOf(field.path) ?? [];
  return typeof step === 'string' && others.length === 0 ? seen(step) : field.path;
}

const seen = (name: string): string => (pathText([name]).includes('"') ? JSON.stringify(name) : name);

export const isSameField = (one: SearchIn | null, other: SearchIn | null): boolean =>
  JSON.stringify(one) === JSON.stringify(other);

/** What of a record is inside the field. */
export class Field {
  /** Of a key it is the whole record. */
  readonly #steps: readonly Step[] | null;
  readonly #key: string | null;

  constructor(field: SearchIn) {
    this.#key = 'key' in field ? field.key : null;
    this.#steps = 'key' in field ? [] : stepsOf(field.path);
  }

  /**
   * Whether the place of a value is that of the field, or in it. A name is in it only when it is one
   * inside the value: its own is not looked for.
   *
   * @param key  the name of the record, in an object container
   */
  has(at: At, isName = false, key?: string): boolean {
    const steps = this.#steps;
    if (!steps || (this.#key !== null && this.#key !== key)) return false;
    if (at.depth < steps.length + (isName ? 1 : 0)) return false;
    let place = at;
    while (place.depth > steps.length && place.parent) place = place.parent;
    return this.#leadsTo(place);
  }

  /** Whether the place is that of the field, or one around it. */
  #leadsTo(at: At): boolean {
    const steps = this.#steps ?? [];
    if (at.depth > steps.length) return false;
    for (let place = at; place.parent; place = place.parent) {
      const wanted = steps[place.depth - 1];
      if (wanted === null ? typeof place.step !== 'number' : wanted !== place.step) return false;
    }
    return true;
  }

  /**
   * Where its values stand in the text of a record, which can be cut. In order. Of a name that
   * occurs twice in an object the last value counts, as for the program.
   */
  partsOf(text: string, key?: string): Range[] {
    if (this.#key !== null) return this.#key === key ? [{ start: 0, end: text.length }] : [];
    const depth = this.#steps?.length ?? 0;
    const parts: Range[] = [];
    /** In an object on the way, how many parts stood before the member that leads on. */
    const before = new Map<At, number>();
    let start = 0;
    /** The part that is not at its end yet. */
    let opened: Range | null = null;
    for (const { kind, text: written, at } of tokensOf(text)) {
      const end = start + written.length;
      if (opened) {
        opened.end = end;
        if (kind === 'close' && at.depth === depth) opened = null;
      } else if (kind === 'name' && at.parent && this.#leadsTo(at)) {
        parts.length = before.get(at.parent) ?? parts.length;
        before.set(at.parent, parts.length);
      } else if (at.depth === depth && VALUE_TOKENS.has(kind) && this.has(at)) {
        const part = { start, end };
        parts.push(part);
        if (kind === 'open') opened = part;
      }
      start = end;
    }
    return parts;
  }
}

const VALUE_TOKENS: ReadonlySet<string> = new Set(['open', 'string', 'number', 'bool', 'null']);
