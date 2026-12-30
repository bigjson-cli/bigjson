// The first place that the search has found in a record, for the right of a row that is cut
// before it. No DOM: `render.ts` draws it.
import { pathOf, type Token, tokensOf } from './jsontext.ts';
import { clip, type Range, Search } from './marks.ts';
import type { ValuePath } from './protocol/index.ts';

export interface Found {
  /** Empty when it is no part of the record that has one: the text around it is the value then. */
  readonly path: ValuePath;
  /** As it is written in the file. `null`: the name was found, and not the value. */
  readonly value: string | null;
  /** What to mark in the value. */
  readonly place: Range | null;
}

/** The first place of a search in the text of a row. `null`: it is not there. */
export function foundIn(text: string, search: string, isBroken = false): Found | null {
  const [first] = new Search(search).placesIn(text);
  return first ? foundAt(text, first, isBroken) : null;
}

const VALUES = ['string', 'number', 'bool', 'null'];

/**
 * What stands at a place in the text of a row: a value, a name, or anything else. A place that
 * goes over several of them is that of its first value, or else of its first name.
 */
export function foundAt(text: string, place: Range, isBroken = false): Found {
  let name: Token | null = null;
  if (!isBroken) {
    let start = 0;
    for (const token of tokensOf(text)) {
      if (start >= place.end) break;
      const end = start + token.text.length;
      if (end > place.start) {
        if (VALUES.includes(token.kind)) return valueAt(token, clip([place], start, end)[0] as Range);
        if (token.kind === 'name') name ??= token;
      }
      start = end;
    }
  }
  if (name) return { path: pathOf(name.at), value: null, place: null };
  return { path: [], value: text, place };
}

/** A text loses its quotes, unless one of them was looked for. */
function valueAt({ kind, text, at }: Token, { start, end }: Range): Found {
  const path = pathOf(at);
  const isWhole = text.length > 1 && text.endsWith('"');
  const last = text.length - (isWhole ? 1 : 0);
  if (kind !== 'string' || start === 0 || end > last) return { path, value: text, place: { start, end } };
  return { path, value: text.slice(1, last), place: { start: start - 1, end: end - 1 } };
}

/** Letters that are shown before a place, and most of the place and behind it. */
const BEFORE = 8;
const BEHIND = 200;

/** A text cut around a place, so that the place is near its start. `…` stands for what was left out. */
export interface Around {
  readonly before: string;
  readonly marked: string;
  readonly behind: string;
}

export function around(text: string, { start, end }: Range): Around {
  const from = start > BEFORE + 1 ? wholeLetter(text, start - BEFORE) : 0;
  const last = wholeLetter(text, Math.min(end, start + BEHIND));
  const to = last < end ? last : wholeLetter(text, Math.min(text.length, last + BEHIND));
  return {
    before: `${from > 0 ? '…' : ''}${text.slice(from, start)}`,
    marked: text.slice(start, last),
    behind: `${text.slice(last, to)}${to < text.length ? '…' : ''}`,
  };
}

/** The same place, or the one before it when it is inside a pair. */
function wholeLetter(text: string, at: number): number {
  const isInside = /[\ud800-\udbff]/.test(text[at - 1] ?? '') && /[\udc00-\udfff]/.test(text[at] ?? '');
  return isInside ? at - 1 : at;
}
