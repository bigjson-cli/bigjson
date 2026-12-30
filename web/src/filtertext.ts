// The text of a filter from its tree, and the layout of a text. What a text means, only the
// server knows: here are words, quotes and white space.
import type { FilterJoin, FilterNode, FilterValue, Token } from './protocol/index.ts';

/** A level of the popup. */
export interface Level {
  readonly not: boolean;
  readonly join: FilterJoin;
  readonly nodes: readonly (Level | Row | Code)[];
}
export interface Row {
  readonly not: boolean;
  readonly field: string;
  readonly op: string;
  /** What stands at the right, each value ready for the filter. One, but for `in` and `not in`. */
  readonly right: readonly FilterValue[];
  /** The switch of the box. It stays when the box is empty. */
  readonly rightIs: 'value' | 'field';
  /** The filter says `[]`. Not so for a box in which nothing stands yet: `rightOf` of `filtervalue.ts`. */
  readonly isEmptyList?: boolean;
}
export interface Code {
  readonly not: boolean;
  readonly code: string;
  /** It was typed into its box, and stands in parentheses: `a or b` must not change the rows around it. */
  readonly isTyped?: boolean;
}

/** A box of a row, and where its words stand in the text of the tree. */
export interface Box {
  readonly node: Row | Code;
  readonly part: 'field' | 'right' | 'code';
  readonly start: number;
  readonly end: number;
}

// not a text: the language of filters
export const isOfList = (op: string): boolean => op === 'in' || op === 'not in';
export const hasRight = (op: string): boolean => op !== 'exists' && op !== 'missing';

/** Whether a row has all that it needs. */
export const isWhole = ({ field, op, right, isEmptyList }: Row): boolean =>
  field.trim() !== '' && (!hasRight(op) || right.length > 0 || (isOfList(op) && isEmptyList === true));

const isLevel = (node: Level | Row | Code): node is Level => 'nodes' in node;

/** Whether something of it stands in the text. A row that is not finished is not part of the filter yet. */
const isWritten = (node: Level | Row | Code): boolean =>
  isLevel(node) ? node.nodes.some(isWritten) : 'code' in node ? node.code.trim() !== '' : isWhole(node);

/** The rows and the code of a tree that stand in its text, in their order. */
export const rowsOf = (top: Level): (Row | Code)[] =>
  top.nodes.flatMap((node) => (isLevel(node) ? rowsOf(node) : isWritten(node) ? [node] : []));

/** What the tree writes: the layout of Code, without parentheses that change nothing. */
export const writtenOf = (top: Level): string => new Writer(top).text;

/** The boxes of the rows that stand in the text of `writtenOf`. */
export const boxesOf = (top: Level): readonly Box[] => new Writer(top).boxes;

class Writer {
  text = '';
  readonly boxes: Box[] = [];

  constructor(top: Level) {
    if (!isWritten(top)) return;
    if (top.not) this.#group(top, 0);
    else this.#nodes(top, 0);
  }

  #nodes({ join, nodes }: Level, depth: number): void {
    nodes.filter(isWritten).forEach((node, at) => {
      if (at > 0) this.text += `\n${'  '.repeat(depth)}${join} `;
      if (isLevel(node)) this.#group(node, depth);
      else this.#row(node);
    });
  }

  #group(level: Level, depth: number): void {
    const pad = '  '.repeat(depth);
    // not a text: the language of filters
    this.text += `${level.not ? 'not ' : ''}(\n${pad}  `;
    this.#nodes(level, depth + 1);
    this.text += `\n${pad})`;
  }

  #row(node: Row | Code): void {
    // not a text: the language of filters
    if (node.not) this.text += 'not ';
    const isInside = node.not || ('code' in node && node.isTyped === true);
    if (isInside) this.text += '(';
    if ('code' in node) this.#box(node, 'code', node.code.trim());
    else this.#test(node);
    if (isInside) this.text += ')';
  }

  #test(row: Row): void {
    const { field, op, right } = row;
    if (!hasRight(op)) {
      this.text += `${op}(`;
      this.#box(row, 'field', field);
      this.text += ')';
      return;
    }
    this.#box(row, 'field', field);
    this.text += ` ${op} `;
    const written = right.map(({ text }) => text).join(', ');
    this.#box(row, 'right', isOfList(op) ? `[${written}]` : written);
  }

  #box(node: Row | Code, part: Box['part'], words: string): void {
    const start = this.text.length;
    this.text += words;
    this.boxes.push({ node, part, start, end: this.text.length });
  }
}

/** The level that the popup shows for the tree of the server. */
export function levelOf(node: FilterNode): Level {
  const drawn = drawnOf(node);
  return isLevel(drawn) ? drawn : { not: false, join: 'and', nodes: [drawn] };
}

function drawnOf(node: FilterNode): Level | Row | Code {
  const not = node.not ?? false;
  if (node.kind === 'level') return { not, join: node.join, nodes: node.nodes.map(drawnOf) };
  if (node.kind === 'code') return { not, code: node.text };
  const { field, op, right } = node;
  const rightIs = right[0]?.is === 'field' ? 'field' : 'value';
  return { not, field, op, right, rightIs, ...(isOfList(op) && right.length === 0 && { isEmptyList: true }) };
}

/** One test in each line, by the tokens of the server. It moves white space only. */
export function laidOut(text: string, tokens: readonly Token[]): string {
  const word = ({ start, end }: Token) => text.slice(start, end);
  /** For each open bracket: whether it is a group whose tests stand in lines of their own. */
  const groups = new Map<number, number>();
  const open: { at: number; isCall: boolean; has: boolean }[] = [];
  tokens.forEach((token, at) => {
    const sign = token.type === 'punct' ? word(token) : '';
    if (sign === '(' || sign === '[') {
      open.push({ at, isCall: sign === '[' || tokens[at - 1]?.type === 'func', has: false });
    } else if (sign === ')' || sign === ']') {
      const last = open.pop();
      if (last?.has && !last.isCall) groups.set(last.at, at);
    } else if (isJoin(token)) {
      const last = open.at(-1);
      if (last) last.has = true;
    }
  });
  function isJoin(token: Token): boolean {
    return token.type === 'keyword' && /^(and|or|&&|\|\|)$/i.test(word(token));
  }
  const closes = new Set(groups.values());
  let depth = 0;
  /** Brackets that are not such groups: inside of them everything stays on its line. */
  let inline = 0;
  /** The line break before a token. `null`: the line goes on. */
  const lineBefore = (at: number): string | null => {
    const token = tokens[at] as Token;
    const before = tokens[at - 1];
    if (inline > 0 || !before) return null;
    if (closes.has(at)) return `\n${'  '.repeat(depth - 1)}`;
    if (groups.has(at - 1)) return `\n${'  '.repeat(depth)}`;
    return isJoin(token) ? `\n${'  '.repeat(depth)}` : null;
  };
  let laid = '';
  tokens.forEach((token, at) => {
    const before = tokens[at - 1];
    const line = lineBefore(at);
    const isApart = before && before.end < token.start;
    laid += line ?? (isApart ? spaceBetween(word(before), word(token)) : '');
    laid += word(token);
    const sign = token.type === 'punct' ? word(token) : '';
    if (groups.has(at) && inline === 0) depth += 1;
    else if (closes.has(at) && inline === 0) depth -= 1;
    else if (sign === '(' || sign === '[') inline += 1;
    else if (sign === ')' || sign === ']') inline -= 1;
  });
  return laid;
}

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
