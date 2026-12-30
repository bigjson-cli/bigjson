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
  const known = before
    .filter(isLiteral)
    .map((value) => ({ value, look: shownRight({ op, right: [value] }, seen) }));
  const items = isOfList(op) ? (typed.match(ITEM) ?? []).map((item) => item.trim()).filter(Boolean) : [text];
  const kept = keptIn(items, known);
  return items.map((item, at) => kept[at] ?? oneValue(item, seen));
}

/**
 * What nobody touched keeps its value: `1` and `"1"` can look the same. An edit is in one place, so
 * the items before and behind it are those of before; the others are found by their look, in order.
 */
function keptIn(
  items: readonly string[],
  known: readonly { value: FilterValue; look: string }[],
): (FilterValue | undefined)[] {
  const kept: (FilterValue | undefined)[] = items.map(() => undefined);
  let first = 0;
  while (first < items.length && items[first] === known[first]?.look) {
    kept[first] = known[first]?.value;
    first += 1;
  }
  let [end, last] = [items.length, known.length];
  while (end > first && last > first && items[end - 1] === known[last - 1]?.look) {
    end -= 1;
    last -= 1;
    kept[end] = known[last]?.value;
  }
  const left = known.slice(first, last);
  for (let at = first; at < end; at++) {
    const found = left.findIndex(({ look }) => look === items[at]);
    if (found >= 0) kept[at] = left.splice(found, 1)[0]?.value;
  }
  return kept;
}

/** What the box shows. A text has no quotes, unless it would be read as something else without them. */
export function shownRight({ op, right }: Pick<Row, 'op' | 'right'>, seen: readonly ValueType[]): string {
  const shown = right.map(({ is, text, plain }) => {
    if (is !== 'text' || plain === undefined) return text;
    // In a list `"a` and `b"` beside each other would be one text.
    if (/^["']/.test(plain)) return text;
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
