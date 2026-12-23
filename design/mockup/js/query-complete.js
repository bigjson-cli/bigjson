// The Conditions language, part 3: completion. Looks at the tokens before the
// cursor to decide what may come next, then fills the list from the profile.
import { formatShare } from './format.js';
import { FUNCTIONS, KINDS, META_FIELDS, STRING_OPS, tokenize } from './query-parse.js';

const WORD_TOKENS = new Set(['field', 'dot', 'meta', 'func', 'keyword', 'bool', 'null', 'kind']);
const VALUE_TOKENS = new Set(['string', 'number', 'bool', 'null', 'date', 'regex', 'kind']);
const VALUE_CALLS = new Set(['len', 'type', 'lower', 'upper', 'count']);
const ELEMENT_CALLS = new Set(['any', 'all', 'count']);
const META_DETAIL = { $line: 'record number', $bytes: 'size of the record', $valid: 'false for broken lines', $raw: 'the raw text' };
const OPERATOR_DETAIL = {
  '==': 'equals', '!=': 'is not', '>': 'greater than', '>=': 'at least', '<': 'less than', '<=': 'at most',
  in: 'is one of', contains: 'holds', startswith: 'begins with', endswith: 'ends with', matches: 'regular expression',
  is: 'type or format', '== null': 'is null',
};

/**
 * @returns {{ from: number, to: number, items: { label, insert, kind, detail }[] }}
 *          the span to replace and what to offer for it
 */
export function complete(text, cursor, profile) {
  const tokens = tokenize(text.slice(0, cursor));
  const typed = typedPart(tokens, text, cursor);
  const before = tokens.slice(0, tokens.length - typed.tokens);
  const place = placeOf(before);
  const scope = scopeOf(before);
  const items = OFFERS[place.name]({ typed: typed.text, place, scope, profile, inCall: directlyInCall(before) });
  if (place.name === 'operand' && typed.text && !items.length) {
    const operators = operatorsRightAfter(typed.text, scope, profile);
    if (operators.length) return { from: cursor, to: cursor, items: operators };
  }
  return { from: typed.from, to: cursor, items };
}

// ------------------------------------------------------------ where are we?

/** The unfinished word, path or string that touches the cursor. */
function typedPart(tokens, text, cursor) {
  const last = tokens.at(-1);
  const nothing = { from: cursor, text: '', tokens: 0 };
  if (last?.end !== cursor) return nothing;
  if (/["']/.test(text[last.start])) {
    return { from: last.start, text: text.slice(last.start + 1, cursor).replace(/["']$/, ''), tokens: 1 };
  }
  if (last.type === 'number') return { from: last.start, text: text.slice(last.start, cursor), tokens: 1 };
  if (!WORD_TOKENS.has(last.type) || /^[!&|]/.test(text.slice(last.start))) return nothing;
  const count = pathLength(tokens);
  const from = tokens.at(-count).start;
  return { from, text: text.slice(from, cursor), tokens: count };
}

/** How many tokens at the end of the list are glued together as one path. */
function pathLength(tokens) {
  let count = 1;
  while (joins(tokens.at(-count - 1), tokens.at(-count))) count++;
  return count;
}

function joins(previous, current) {
  if (!previous || previous.end !== current.start) return false;
  if (current.type === 'dot' || current.value === '[') return previous.type === 'field' || previous.value === ']';
  if (current.value === ']') return ['*', '['].includes(previous.value) || previous.type === 'number';
  if (current.value === '*' || current.type === 'number') return previous.value === '[';
  return previous.type === 'dot';
}

/** Classifies the position by the finished tokens in front of it. */
function placeOf(before) {
  const last = before.at(-1);
  if (!last) return { name: 'operand' };
  if (last.type === 'keyword' && (last.value === 'is' || (last.value === 'not' && before.at(-2)?.value === 'is'))) return { name: 'kind' };
  const list = openList(before);
  if (list >= 0) return { name: 'value', path: pathAtEnd(before.slice(0, list - 1)) };
  const beforeOperator = pathAtEnd(before.slice(0, -1));
  if (last.type === 'keyword' && last.value === 'in') return { name: 'value', path: beforeOperator, asList: true };
  if (last.type === 'op' || (last.type === 'keyword' && STRING_OPS.includes(last.value))) return { name: 'value', path: beforeOperator, op: last.value };
  if (last.type === 'keyword' || last.value === '(' || last.value === ',') return { name: 'operand' };
  if (last.value === ')') return { name: VALUE_CALLS.has(callClosedAtEnd(before)) ? 'operator' : 'connector' };
  const path = pathAtEnd(before);
  if (!path || VALUE_TOKENS.has(last.type)) return { name: 'connector' };
  // In `a < b |` the path at the end is already the right-hand side.
  const alreadyCompared = before.at(-pathLength(before) - 1)?.type === 'op';
  return { name: alreadyCompared ? 'connector' : 'operator', path };
}

/** Index of the "[" of an unfinished `in [` list, or -1. */
function openList(tokens) {
  for (let i = tokens.length - 1; i > 0; i--) {
    if (tokens[i].value === ']') return -1;
    if (tokens[i].value === '[') return tokens[i - 1].value === 'in' ? i : -1;
  }
  return -1;
}

/** Name of the function whose ")" is the last token. */
function callClosedAtEnd(tokens) {
  let depth = 0;
  for (let i = tokens.length - 1; i > 0; i--) {
    if (tokens[i].value === ')') depth++;
    if (tokens[i].value === '(' && --depth === 0) return tokens[i - 1].type === 'func' ? tokens[i - 1].value : null;
  }
  return null;
}

/** Canonical text (`items[].price`) of the path that ends the token list, or null. */
function pathAtEnd(tokens) {
  const end = tokens.at(-1)?.value === 'not' ? tokens.slice(0, -1) : tokens; // `path not in [`
  if (!end.length) return null;
  const path = end.slice(-pathLength(end));
  if (path[0].type === 'meta') return path[0].value;
  if (path[0].type !== 'field' && path[0].type !== 'dot') return null;
  let out = '';
  for (const token of path) {
    if (token.type === 'string') out += JSON.stringify(token.value);
    else if (token.type !== 'number' && token.value !== '*') out += token.value;
  }
  return out.replace(/^\.(?=[^"])/, '');
}

/** Inside any(items, …) paths are relative to `items[]`; returns that prefix. */
function scopeOf(tokens) {
  let closed = 0;
  for (let i = tokens.length - 1; i > 0; i--) {
    if (tokens[i].value === ')') closed++;
    if (tokens[i].value !== '(') continue;
    if (closed > 0) {
      closed--;
      continue;
    }
    const comma = tokens.findIndex((token, at) => at > i && token.value === ',');
    if (ELEMENT_CALLS.has(tokens[i - 1].value) && comma > 0) return `${pathAtEnd(tokens.slice(0, comma))}[]`;
  }
  return '';
}

/** Just after `len(` and the like, where a trailing space would be in the way. */
const directlyInCall = (tokens) => tokens.at(-1)?.value === '(' && tokens.at(-2)?.type === 'func';

// ----------------------------------------------------------------- offers

const startsWithTyped = (typed) => (word) => word.startsWith(typed.toLowerCase()) && word !== typed.toLowerCase();

const OFFERS = {
  operand({ typed, scope, profile, inCall }) {
    const needle = typed.replace(/^\./, '').toLowerCase();
    const space = inCall ? '' : ' ';
    const fields = fieldsIn(profile, scope).filter(({ label }) => segmentStarts(label, needle) && label.toLowerCase() !== needle);
    // Paths that start with the typed text come before matches on a later segment.
    fields.sort((a, b) => Number(b.label.toLowerCase().startsWith(needle)) - Number(a.label.toLowerCase().startsWith(needle)));
    const functions = Object.entries(FUNCTIONS).filter(([name]) => name.startsWith(needle));
    const meta = META_FIELDS.filter((name) => name !== needle && (name.startsWith(needle) || name.slice(1).startsWith(needle)));
    return [
      ...fields.map(({ label, field }) => ({ label, insert: label + space, kind: 'field', detail: `${typeBadge(field)} · ${formatShare(field.presence)}` })),
      ...functions.map(([name, spec]) => ({ label: `${name}(${spec.args.join(', ')})`, insert: `${name}(`, kind: 'function', detail: spec.detail })),
      ...meta.map((name) => ({ label: name, insert: name + space, kind: 'record', detail: META_DETAIL[name] })),
    ];
  },
  operator({ typed, place, scope, profile }) {
    return operatorsFor(findField(profile, scope, place.path), place.path).filter(startsWithTyped(typed))
      .map((op) => ({ label: op, insert: `${op} `, kind: 'operator', detail: OPERATOR_DETAIL[op] }));
  },
  connector({ typed }) {
    if (!typed) return []; // a finished condition: stay out of the way of Enter
    return ['and', 'or'].filter(startsWithTyped(typed))
      .map((word) => ({ label: word, insert: `${word} `, kind: 'operator', detail: word === 'and' ? 'both must pass' : 'either may pass' }));
  },
  kind({ typed }) {
    return KINDS.filter(startsWithTyped(typed)).map((kind) => ({ label: kind, insert: kind, kind: 'type', detail: '' }));
  },
  value({ typed, place, scope, profile }) {
    const asText = (value) => (typeof value === 'string' ? value : JSON.stringify(value));
    return valuesFor(findField(profile, scope, place.path), place, typed)
      .filter(({ value }) => asText(value).toLowerCase().includes(typed.toLowerCase()) && asText(value) !== typed)
      .map(({ value, detail }) => {
        const label = JSON.stringify(value);
        return { label, insert: place.asList ? `[${label}]` : label, kind: 'value', detail };
      });
  },
};

const segmentStarts = (path, needle) => path.toLowerCase().startsWith(needle) || path.toLowerCase().split('.').some((part) => part.startsWith(needle));

function fieldsIn(profile, scope) {
  if (!scope) return profile.fields.map((field) => ({ label: field.path, field }));
  return profile.fields.filter((field) => field.path.startsWith(`${scope}.`))
    .map((field) => ({ label: field.path.slice(scope.length + 1), field }));
}

function findField(profile, scope, path) {
  if (!path) return undefined;
  const full = scope ? (path === '.' ? scope : `${scope}.${path}`) : path;
  return profile.fields.find((field) => field.path === full);
}

function operatorsFor(field, path) {
  if (path === '$valid') return ['==', '!='];
  if (path === '$line' || path === '$bytes') return ['>', '>=', '<', '<=', '==', '!=', 'in'];
  if (path === '$raw') return ['contains', 'matches', 'startswith', 'endswith'];
  const types = field?.types ?? { str: 1, num: 1 };
  const isNumber = types.num || types.int;
  const ops = ['==', '!='];
  if (isNumber) ops.push('>', '>=', '<', '<=');
  if (types.str || types.arr) ops.push('contains');
  if (types.str) ops.push('startswith', 'endswith', 'matches');
  if (types.str || isNumber) ops.push('in');
  return [...ops, 'is', '== null'];
}

function valuesFor(field, place, typed) {
  if (place.path === '$valid') return [{ value: false, detail: 'broken lines' }, { value: true, detail: 'readable records' }];
  if (!field || place.op === 'matches') return [];
  const values = field.top.map(({ value, share }) => ({ value, detail: formatShare(share) }));
  if (field.numbers && !values.length && !typed) { // starting points, in the way once a number is typed
    const { min, median, p95, max } = field.numbers;
    values.push({ value: min, detail: 'minimum' }, { value: median, detail: 'median' }, { value: p95, detail: 'p95' }, { value: max, detail: 'maximum' });
  }
  return values.filter(({ value }) => !STRING_OPS.includes(place.op) || typeof value === 'string');
}

/** `level|` names a whole field: offer what comes next, with a space in front. */
function operatorsRightAfter(typed, scope, profile) {
  const path = typed.replace(/^\.(?=[^"])/, '');
  const field = findField(profile, scope, path);
  if (!field) return [];
  return operatorsFor(field, path).map((op) => ({ label: op, insert: ` ${op} `, kind: 'operator', detail: OPERATOR_DETAIL[op] }));
}

/** Three-letter type badge; `mix` when more than one type was seen besides null. */
export function typeBadge(field) {
  const types = Object.keys(field.types);
  const real = types.filter((type) => type !== 'null');
  return real.length > 1 ? 'mix' : real[0] ?? types[0];
}
