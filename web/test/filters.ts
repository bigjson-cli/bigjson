// Filters for the tests of the popup: those of the Conditions reference, random ones, and what
// the demo server says of a text.
import { readFileSync } from 'node:fs';
import { formOf } from '../src/demo/form.ts';
import { complete, parse, QueryError, tokenize } from '../src/demo/query.ts';
import type { AnalyzeAnswer, FilterNode, Token } from '../src/protocol/index.ts';
import { randomFilter, randomFrom } from './queries/filters.ts';

const FILE = '../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json';

/** A case of the reference. `tree`: its shape, `null` for an error. */
export interface Case {
  condition: string;
  tree: string | null;
}
export const cases = JSON.parse(readFileSync(new URL(FILE, import.meta.url), 'utf8')) as Case[];

export const tokensOf = (text: string): Token[] =>
  tokenize(text).map(({ start, end, type }) => ({ start, end, type }));

/** `analyze` with `tree`, as the demo server answers. */
export function answerFor(text: string, cursor = 0): AnalyzeAnswer {
  const tokens = tokensOf(text);
  const completions = complete(text, cursor, { fields: [], whole: true, kind: 'list' });
  const tree = formOf(text);
  return { tokens, error: tokens.length > 0 ? errorOf(text) : null, completions, ...(tree && { tree }) };
}

function errorOf(text: string): AnalyzeAnswer['error'] {
  try {
    parse(text);
    return null;
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    const { start, end, message } = error;
    return { start, end, message };
  }
}

/** So many random filters with their trees. The same each time. */
export function randomFilters(count: number, seed: number): { text: string; tree: FilterNode }[] {
  const random = randomFrom(seed);
  const found: { text: string; tree: FilterNode }[] = [];
  for (let tried = 0; found.length < count; tried++) {
    if (tried > count * 20) throw new Error('Hardly a random filter is one.');
    const text = randomFilter(random);
    const tree = formOf(text);
    if (tree) found.push({ text, tree });
  }
  return found;
}

/** The filters of the reference that are one, with their trees. */
export const known = (): { text: string; tree: FilterNode }[] =>
  cases.flatMap(({ condition: text }) => {
    const tree = formOf(text);
    return tree ? [{ text, tree }] : [];
  });
