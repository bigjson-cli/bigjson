// What a box of the tree says, as the filter has it, and the other way round (design of the
// popup, "How a value is written"). What a text means, only the server knows.
import { hasRight, isOfList, type Row } from './filtertext.ts';
import type { Field, FilterValue, ValueType } from './protocol/index.ts';

const NUMBER = /^-?\s*\d+(\.\d+)?(e[+-]?\d+)?$/i;
const DATE = /^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?)?$/i;
const QUOTED = /^("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')$/s;
/** One item of a list: a text in quotes, or everything up to the next comma. */
const ITEM = /\s*(?:"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')\s*(?=,|$)|[^,]+/gs;
const PATTERN = /^\/(?:[^/\\[]|\\.|\[(?:[^\]\\]|\\.)*\])+\/[imsx]*$/s;

/** One value. The rules are in the order of the design: the first that fits. */
function oneValue(typed: string, seen: readonly ValueType[]): FilterValue {
  const text = typed.trim();
  const isOnlyText = seen.includes('string') && seen.every((type) => type === 'string' || type === 'null');
  if (QUOTED.test(text)) return { is: 'text', text };
  if (/^null$/i.test(text)) return { is: 'null', text };
  if (DATE.test(text)) return { is: 'date', text };
  if (!isOnlyText && /^(true|false)$/i.test(text)) return { is: 'bool', text };
  if (!isOnlyText && NUMBER.test(text)) return { is: 'number', text };
  return { is: 'text', text: JSON.stringify(text), plain: text };
}

/** Every `/` that would end the pattern gets a `\`. */
const inSlashes = (typed: string): string =>
  `/${typed.replace(/\\.|\//gs, (part) => (part === '/' ? '\\/' : part))}/`;

/** A value of its own: not another field, and not what only `matches` and `is` have. */
const isLiteral = ({ is }: FilterValue): boolean => is !== 'field' && is !== 'pattern' && is !== 'kind';

/**
 * The right side of a row from what was typed into its box. Empty: the row is not finished.
 * `before` is what the row had.
 */
export function rightOf(
  { op, rightIs }: Pick<Row, 'op' | 'rightIs'>,
  typed: string,
  seen: readonly ValueType[],
  before: readonly FilterValue[] = [],
): FilterValue[] {
  const text = typed.trim();
  if (!text || !hasRight(op)) return [];
  if (rightIs === 'field') return [{ is: 'field', text }];
  // not a text: the language of filters
  if (op === 'is' || op === 'is not') return [{ is: 'kind', text }];
  if (op === 'matches') {
    // `//` is a regular expression only when the filter had it.
    const isOne = PATTERN.test(text) || before.some((value) => value.is === 'pattern' && value.text === text);
    return [{ is: 'pattern', text: isOne ? text : inSlashes(text) }];
  }
  // What nobody touched keeps its value. One that is not shown as it is written reads the same again.
  const known = new Map(before.filter(isLiteral).map((value) => [value.text, value]));
  const items = isOfList(op) ? (typed.match(ITEM) ?? []).map((item) => item.trim()).filter(Boolean) : [text];
  return items.map((item) => known.get(item) ?? oneValue(item, seen));
}

/** What the box shows. A text has no quotes, unless it would be read as something else without them. */
export function shownRight({ op, right }: Pick<Row, 'op' | 'right'>, seen: readonly ValueType[]): string {
  const written = new Set(right.map(({ text }) => text));
  const shown = right.map(({ is, text, plain }) => {
    if (is !== 'text' || plain === undefined) return text;
    // In a list `"a` and `b"` beside each other would be one text.
    if (/^["']/.test(plain)) return text;
    // Two values of a list never look the same: `"1", 1`.
    if (written.has(plain)) return text;
    const again = rightOf({ op, rightIs: 'value' }, plain, seen);
    return again.length === 1 && again[0]?.text === text ? plain : text;
  });
  return shown.join(', ');
}

export const typesOf = (field: Field | undefined): ValueType[] => field?.types.map(({ type }) => type) ?? [];

/** Which comparisons can have another field at their right. The others have no switch. */
const WITH_FIELD: ReadonlySet<string> = new Set([
  ...['==', '!=', '>', '>=', '<', '<='],
  ...['contains', 'icontains', 'startswith', 'endswith'],
]);

/** The switch of a row, `null` when it has none. */
export const switchOf = ({ op, rightIs }: Pick<Row, 'op' | 'rightIs'>): Row['rightIs'] | null =>
  WITH_FIELD.has(op) ? rightIs : null;
