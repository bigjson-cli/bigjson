// What the bar takes from parts that are not here yet, as the plan declares it. This file goes when
// they are: `FilterPopup` is in `filterpopup.ts` then, the two functions in `filtertext.ts`, and
// the session has a search and a draft for each list.
import type { Place } from './files.ts';
import type { AnalyzeAnswer, Token } from './protocol/index.ts';
import type { Session } from './session.ts';

export interface FilterPopup {
  readonly isOpen: boolean;
  open(options?: { field?: string }): void;
  close(): void;
}

interface FilterDraft {
  readonly text: string;
  readonly answer: AnalyzeAnswer | null;
  isApplied(words: string): boolean | null;
  setText(text: string, cursor?: number): Promise<void>;
}

export type BarPlace = Place & { readonly search?: string; readonly filterDraft?: FilterDraft | null };
export type BarSession = Session & {
  readonly place: BarPlace | null;
  setSearch(text: string, options?: { isNow?: boolean }): Promise<boolean>;
};

const spaceBetween = (before: string, after: string): string =>
  before === '(' || before === '[' || after === ')' || after === ']' ? '' : ' ';

/** On one line, for the second line of the page. */
export function onOneLine(text: string, tokens: readonly Token[]): string {
  return tokens
    .map(({ start, end }, at) => {
      const before = tokens[at - 1];
      const own = text.slice(start, end);
      const isApart = before !== undefined && before.end < start;
      return isApart ? spaceBetween(text.slice(before.start, before.end), own) + own : own;
    })
    .join('');
}

/** The words of a text without the white space between them: two texts with the same ones are one filter. */
export const wordsOf = (text: string, tokens: readonly Token[]): string =>
  tokens.map(({ start, end }) => text.slice(start, end)).join('\n');
