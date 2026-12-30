// The tree of a filter, as `analyze` gives it: levels of `and` and `or`, and rows. It is cut from
// the tokens, as in the program (`cond/form.rs`).
import { FORM_NODES } from './limits.ts';
import { type Lexeme, parse, QueryError, tokenize } from './query.ts';

// As the protocol has them. They go when it does.
type FilterJoin = 'and' | 'or';
type FilterValueKind = 'text' | 'number' | 'bool' | 'null' | 'date' | 'pattern' | 'kind' | 'field';
type FilterValue = { is: FilterValueKind; text: string; plain?: string };
export type FilterNode = { start: number; end: number; not?: boolean } & (
  | { kind: 'level'; join: FilterJoin; nodes: FilterNode[] }
  | { kind: 'row'; field: string; op: string; right: FilterValue[] }
  | { kind: 'code'; text: string }
);

const LITERALS: Partial<Record<Lexeme['type'], FilterValueKind>> = {
  ...{ string: 'text', number: 'number', bool: 'bool', null: 'null' },
  ...{ date: 'date', regex: 'pattern', kind: 'kind' },
};
/** They hold more than one path, or are a comparison of their own. */
const NO_FIELDS = new Set(['any', 'all', 'count', 'sum', 'exists', 'missing']);

type Row = Extract<FilterNode, { kind: 'row' }>;

/** `null`: it is no condition, or has more than 500 nodes. */
export function formOf(text: string): FilterNode | null {
  const tokens = tokenize(text);
  if (tokens.length === 0) return null;
  try {
    parse(text);
  } catch (error) {
    if (error instanceof QueryError) return null;
    throw error;
  }
  return new Cut(text, tokens).top();
}

class Cut {
  readonly #text: string;
  readonly #tokens: readonly Lexeme[];
  /** For each `(` and `[` the token that closes it, and for each other one itself. */
  readonly #ends: number[];
  #left = FORM_NODES;

  constructor(text: string, tokens: readonly Lexeme[]) {
    this.#text = text;
    this.#tokens = tokens;
    this.#ends = tokens.map((_, at) => at);
    const open: number[] = [];
    for (const [at, { type, value }] of tokens.entries()) {
      if (type !== 'punct') continue;
      if (value === '(' || value === '[') open.push(at);
      if (value === ')' || value === ']') this.#ends[open.pop() ?? at] = at;
    }
  }

  top(): FilterNode | null {
    const top = this.#node(0, this.#tokens.length);
    if (this.#left < 0) return null;
    if (top.kind === 'level') return top;
    return { start: top.start, end: top.end, kind: 'level', join: 'and', nodes: [top] };
  }

  #is(at: number, type: Lexeme['type'], value: string): boolean {
    const token = this.#tokens[at];
    return token?.type === type && token.value === value;
  }
  #place(from: number, to: number): { start: number; end: number } {
    return { start: this.#tokens[from]?.start ?? 0, end: this.#tokens[to - 1]?.end ?? 0 };
  }
  #source(from: number, to: number): string {
    const { start, end } = this.#place(from, to);
    return this.#text.slice(start, end);
  }
  /** The token behind the one at a place, and behind all that is in its brackets. */
  #behind(at: number): number {
    return (this.#ends[at] ?? at) + 1;
  }

  /** The parts between a word that stands in no bracket. */
  #split(from: number, to: number, word: FilterJoin): [number, number][] {
    const parts: [number, number][] = [];
    let start = from;
    for (let at = from; at < to; at = this.#behind(at)) {
      if (!this.#is(at, 'keyword', word)) continue;
      parts.push([start, at]);
      start = at + 1;
    }
    parts.push([start, to]);
    return parts;
  }

  #node(from: number, to: number): FilterNode {
    const place = this.#place(from, to);
    for (const join of ['or', 'and'] satisfies FilterJoin[]) {
      const parts = this.#split(from, to, join);
      if (parts.length === 1) continue;
      this.#left -= 1;
      const nodes: FilterNode[] = [];
      for (const [start, end] of parts) {
        if (this.#left < 0) break;
        const node = this.#node(start, end);
        // Parentheses that change nothing.
        if (node.kind === 'level' && node.join === join && !node.not) nodes.push(...node.nodes);
        else nodes.push(node);
      }
      return { ...place, kind: 'level', join, nodes };
    }
    let inner = from;
    let isNot = false;
    for (; this.#is(inner, 'keyword', 'not'); inner++) isNot = !isNot;
    if (this.#is(inner, 'punct', '(') && this.#ends[inner] === to - 1) {
      const { not: isTurned = false, ...node } = this.#node(inner + 1, to - 1);
      // Code is what stands behind its `not` and inside of its parentheses.
      const own = node.kind === 'code' ? {} : place;
      return { ...node, ...own, ...(isNot !== isTurned && { not: true }) };
    }
    this.#left -= 1;
    const turned = isNot && { not: true };
    const row = this.#row(inner, to);
    if (row) return { ...place, ...turned, ...row };
    return { ...this.#place(inner, to), ...turned, kind: 'code', text: this.#source(inner, to) };
  }

  #row(from: number, to: number): Pick<Row, 'kind' | 'field' | 'op' | 'right'> | null {
    const first = this.#tokens[from];
    if (first?.type === 'func' && (first.value === 'exists' || first.value === 'missing')) {
      // No path when something follows the call.
      if (!this.#isPath(from + 2, to - 1)) return null;
      return { kind: 'row', field: this.#source(from + 2, to - 1), op: first.value, right: [] };
    }
    for (let at = from; at < to; at = this.#behind(at)) {
      const operator = this.#operator(at);
      if (!operator) continue;
      const [op, width] = operator;
      if (!this.#isField(from, at)) return null;
      const right = op.endsWith('in') ? this.#list(at + width, to) : this.#one(at + width, to);
      return right && { kind: 'row', field: this.#source(from, at), op, right };
    }
    return null;
  }

  /** The word of a comparison, and how many tokens it has. */
  #operator(at: number): [string, number] | null {
    const token = this.#tokens[at];
    if (token?.type === 'op') {
      const op = String(token.value);
      return /^[=!<>]/.test(op) ? [op, 1] : null;
    }
    if (token?.type !== 'keyword') return null;
    // not a text: the language of filters
    const [notIn, isNot] = ['not in', 'is not'];
    if (token.value === 'not') return this.#is(at + 1, 'keyword', 'in') ? [notIn, 2] : null;
    if (token.value === 'is' && this.#is(at + 1, 'keyword', 'not')) return [isNot, 2];
    return token.value === 'and' || token.value === 'or' ? null : [String(token.value), 1];
  }

  /** A path, a name with a `$`, or one function around one of them. */
  #isField(from: number, to: number): boolean {
    const first = this.#tokens[from];
    if (from >= to || !first) return false;
    if (first.type !== 'func') return this.#isPath(from, to);
    return !NO_FIELDS.has(String(first.value)) && this.#isPath(from + 2, to - 1);
  }

  /** Whether the tokens are one path: nothing but names, dots and brackets that touch. */
  #isPath(from: number, to: number): boolean {
    const [first, ...rest] = this.#tokens.slice(from, to);
    if (!first || !['field', 'dot', 'meta'].includes(first.type)) return false;
    return rest.every(({ type, value }, i) => {
      if (type === 'field' || type === 'dot' || type === 'string') return true;
      if (type === 'punct') return value === '[' || value === ']' || value === '*';
      // A sign or a number outside of brackets is a calculation.
      const before = i === 0 ? first.value : rest[i - 1]?.value;
      if (type === 'number') return before === '[' || before === '-';
      return type === 'op' && (value === '-' || value === '*') && before === '[';
    });
  }

  #list(from: number, to: number): FilterValue[] | null {
    const items: FilterValue[] = [];
    let start = from + 1;
    for (let at = start; at < to; at++) {
      if (!this.#is(at, 'punct', ',') && at !== to - 1) continue;
      if (at === start) break; // `[]`
      const item = this.#operand(start, at);
      if (!item) return null;
      items.push(item);
      start = at + 1;
    }
    return items;
  }

  #one(from: number, to: number): FilterValue[] | null {
    const value = this.#operand(from, to);
    return value && [value];
  }

  #operand(from: number, to: number): FilterValue | null {
    const text = this.#source(from, to);
    const last = this.#tokens[to - 1];
    const isSigned = to - from === 2 && this.#is(from, 'op', '-') && last?.type === 'number';
    if (isSigned) return { is: 'number', text };
    const is = last && to - from === 1 ? LITERALS[last.type] : undefined;
    if (is === 'text') return { is, text, plain: String(last?.value) };
    if (is) return { is, text };
    return this.#isField(from, to) ? { is: 'field', text } : null;
  }
}
