// The Conditions language, part 1: text -> tokens -> syntax tree.
// Every failure is a QuerySyntaxError with a message and a character span.

export const KINDS = [
  'string', 'number', 'integer', 'boolean', 'null', 'array', 'object',
  'email', 'uuid', 'date-time', 'date', 'ipv4', 'url', 'json', 'int', 'numeric', 'empty', 'unique',
];
export const FUNCTIONS = {
  exists: { args: ['path'], detail: 'the field is present' },
  missing: { args: ['path'], detail: 'the field is absent' },
  len: { args: ['value'], detail: 'length of text, array, object' },
  type: { args: ['value'], detail: 'JSON type name' },
  lower: { args: ['value'], detail: 'text in lower case' },
  upper: { args: ['value'], detail: 'text in upper case' },
  any: { args: ['array', 'condition'], detail: 'some element passes' },
  all: { args: ['array', 'condition'], detail: 'every element passes' },
  count: { args: ['array', 'condition'], detail: 'how many elements pass' },
};
export const META_FIELDS = ['$line', '$bytes', '$valid', '$raw'];
export const STRING_OPS = ['contains', 'icontains', 'startswith', 'endswith', 'matches'];
const COMPARE_OPS = ['==', '=', '!=', '>=', '<=', '>', '<'];
const KEYWORDS = new Set(['and', 'or', 'not', 'in', 'is', ...STRING_OPS]);

/** The path step `[*]` or `[]`. Names are strings, positions are numbers. */
export const EACH = Symbol('each');

export class QuerySyntaxError extends Error {
  constructor(message, start, end) {
    super(message);
    this.start = start;
    this.end = end;
  }
}

// ----------------------------------------------------------------- tokenizer

const SPACE = /\s+/y;
const DATE = /\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:\d{2})?)?(?![\w-])/iy;
const NUMBER = /-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/y;
const IDENT = /[\p{L}_][\p{L}\p{N}_]*/uy;
const META = /\$[a-z]*/iy;
const SYMBOL = /==|!=|>=|<=|&&|\|\||[=<>!()[\],.*]/y;
const SYMBOL_WORDS = { '&&': 'and', '||': 'or', '!': 'not' };

function matchAt(pattern, text, at) {
  pattern.lastIndex = at;
  return pattern.exec(text)?.[0];
}

/** End index of a quoted string starting at `at`, or -1 when it never closes. */
function stringEnd(text, at) {
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === text[at]) return i + 1;
  }
  return -1;
}

function decodeString(source) {
  let body = source.slice(1, -1).replace(/\t/g, '\\t');
  if (source[0] === "'") body = body.replace(/\\'|"/g, (hit) => (hit === '"' ? '\\"' : "'"));
  return JSON.parse(`"${body}"`);
}

/** End index of a regex body starting at `at`; a slash inside [...] is literal. */
function regexEnd(text, at) {
  let inClass = false;
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '[') inClass = true;
    else if (text[i] === ']') inClass = false;
    else if (text[i] === '/' && !inClass) return i + 1;
  }
  return -1;
}

function readQuoted(text, at) {
  const end = stringEnd(text, at);
  if (end < 0) return { type: 'error', end: text.length, message: 'Missing closing quote' };
  try {
    return { type: 'string', end, value: decodeString(text.slice(at, end)) };
  } catch {
    return { type: 'error', end, message: 'This text has an escape that JSON does not allow' };
  }
}

function readRegex(text, at) {
  const bodyEnd = regexEnd(text, at);
  if (bodyEnd < 0) return { type: 'error', end: text.length, message: 'Missing closing "/"' };
  let end = bodyEnd;
  while (/[a-z]/i.test(text[end] ?? '')) end++;
  try {
    // "g" and "y" would make the RegExp remember positions between records.
    const flags = text.slice(bodyEnd, end).replace(/[gy]/g, '');
    return { type: 'regex', end, value: new RegExp(text.slice(at + 1, bodyEnd - 1), flags) };
  } catch {
    return { type: 'error', end, message: 'This regular expression is not valid' };
  }
}

/** A word is a field, keyword, literal, function or kind, depending on its place. */
function classifyWord(word, tokens, start, text) {
  const last = tokens.at(-1);
  const lower = word.toLowerCase();
  if (last?.type === 'dot' && last.end === start) return { type: 'field', value: word };
  const afterIs = last?.type === 'keyword' && (last.value === 'is' || (last.value === 'not' && tokens.at(-2)?.value === 'is'));
  if (afterIs && lower !== 'not') return { type: 'kind', value: lower };
  if (KEYWORDS.has(lower)) return { type: 'keyword', value: lower };
  if (/^\s*\(/.test(text.slice(start + word.length))) return { type: 'func', value: lower };
  if (lower === 'true' || lower === 'false') return { type: 'bool', value: lower === 'true' };
  if (lower === 'null') return { type: 'null', value: null };
  return { type: 'field', value: word };
}

function readWord(text, at, tokens) {
  let word = matchAt(IDENT, text, at);
  if (!word) return null;
  if (word.toLowerCase() === 'date' && /^-time\b/i.test(text.slice(at + 4))) word = text.slice(at, at + 9);
  return { end: at + word.length, ...classifyWord(word, tokens, at, text) };
}

function readSymbol(text, at) {
  const symbol = matchAt(SYMBOL, text, at);
  if (!symbol) return null;
  const end = at + symbol.length;
  if (SYMBOL_WORDS[symbol]) return { type: 'keyword', end, value: SYMBOL_WORDS[symbol] };
  if (COMPARE_OPS.includes(symbol)) return { type: 'op', end, value: symbol === '=' ? '==' : symbol };
  return { type: symbol === '.' ? 'dot' : 'punct', end, value: symbol };
}

function readToken(text, at, tokens) {
  const char = text[at];
  if (char === '"' || char === "'") return readQuoted(text, at);
  if (char === '/') return readRegex(text, at);
  if (char === '$') {
    const value = matchAt(META, text, at);
    return { type: 'meta', end: at + value.length, value: value.toLowerCase() };
  }
  const date = matchAt(DATE, text, at);
  if (date) return { type: 'date', end: at + date.length, value: date };
  const number = matchAt(NUMBER, text, at);
  if (number) return { type: 'number', end: at + number.length, value: Number(number) };
  return readWord(text, at, tokens) ?? readSymbol(text, at)
    ?? { type: 'error', end: at + 1, message: `Unexpected "${char}"` };
}

/** Splits the text into tokens and never throws: bad input becomes `error` tokens. */
export function tokenize(text) {
  const tokens = [];
  let at = 0;
  while (at < text.length) {
    const space = matchAt(SPACE, text, at);
    if (space) {
      at += space.length;
      continue;
    }
    const token = readToken(text, at, tokens);
    tokens.push({ ...token, start: at });
    at = token.end;
  }
  return tokens;
}

// ------------------------------------------------------------------- helpers

function distance(a, b) {
  let row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++) {
      next[j] = Math.min(row[j] + 1, next[j - 1] + 1, row[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    }
    row = next;
  }
  return row[b.length];
}

/** ` Did you mean "len"?` when a known word is close, otherwise ''. */
function didYouMean(word, known) {
  const [edits, best] = known.map((name) => [distance(word, name), name]).sort((a, b) => a[0] - b[0])[0];
  if (edits <= 2 && edits < best.length) return ` Did you mean "${best}"?`;
  const prefix = known.find((name) => name.length > 2 && word.startsWith(name)); // "lenght" -> "len"
  return prefix ? ` Did you mean "${prefix}"?` : '';
}

/** An unquoted ISO date in a filter. */
export class DateLiteral {
  constructor(text) {
    this.text = text;
    this.ms = parseIsoDate(text);
  }
}

const ISO = /^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?)?$/i;

/** Milliseconds for an ISO 8601 string, NaN for anything else. No zone means UTC. */
export function parseIsoDate(text) {
  const match = ISO.exec(text);
  if (!match) return NaN;
  return Date.parse(match[1] && !match[4] ? `${text}Z` : text);
}

// -------------------------------------------------------------------- parser

const LITERALS = new Set(['string', 'number', 'bool', 'null', 'date']);

class Parser {
  constructor(text) {
    this.text = text;
    this.tokens = tokenize(text);
    this.at = 0;
    const bad = this.tokens.find((token) => token.type === 'error');
    if (bad) throw new QuerySyntaxError(bad.message, bad.start, bad.end);
  }

  get token() {
    return this.tokens[this.at];
  }

  source(token) {
    return this.text.slice(token.start, token.end);
  }

  is(type, value, offset = 0) {
    const token = this.tokens[this.at + offset];
    return token?.type === type && (value === undefined || token.value === value);
  }

  take(type, value) {
    return this.is(type, value) ? this.tokens[this.at++] : null;
  }

  /** Fails at the given token, or at the end of the text when there is none. */
  fail(message, token = this.token) {
    const end = this.text.trimEnd().length;
    throw new QuerySyntaxError(message, token?.start ?? end, token?.end ?? end);
  }

  expect(value) {
    if (!this.take('punct', value)) this.fail(`Missing "${value}"`);
  }

  parse() {
    const tree = this.or();
    if (this.token) this.failLeftover(tree);
    return tree;
  }

  failLeftover(tree) {
    const found = this.source(this.token);
    if (found === ')') this.fail('This ")" has no matching "("');
    let last = tree;
    while (last.items || last.type === 'not') last = last.items?.at(-1) ?? last.item;
    if (this.token.type === 'field' && last.type === 'truthy') {
      this.fail(`Unknown operator "${found}".${didYouMean(found.toLowerCase(), ['in', 'is', 'and', 'or', ...STRING_OPS])}`);
    }
    this.fail(`Expected "and" or "or" before ${/^["']/.test(found) ? found : `"${found}"`}`);
  }

  or() {
    const items = [this.and()];
    while (this.take('keyword', 'or')) items.push(this.and());
    return items.length > 1 ? { type: 'or', items } : items[0];
  }

  and() {
    const items = [this.not()];
    while (this.take('keyword', 'and')) items.push(this.not());
    return items.length > 1 ? { type: 'and', items } : items[0];
  }

  not() {
    return this.take('keyword', 'not') ? { type: 'not', item: this.not() } : this.test();
  }

  test() {
    const left = this.operand();
    const operator = this.take('op');
    if (operator) return { type: 'compare', op: operator.value, left, right: this.operand() };
    const negated = this.is('keyword', 'not') && this.is('keyword', 'in', 1);
    if (negated) this.at++;
    if (this.take('keyword', 'in')) return { type: 'in', negated, left, list: this.list() };
    if (this.is('keyword') && STRING_OPS.includes(this.token.value)) return this.stringTest(left);
    if (this.take('keyword', 'is')) return this.kindTest(left);
    if (left.type === 'literal' && typeof left.value === 'string') return { type: 'text', text: left.value };
    if (left.type === 'regex') return { type: 'text', regex: left.value };
    return left.type === 'group' ? left : { type: 'truthy', item: left };
  }

  stringTest(left) {
    const op = this.tokens[this.at++].value;
    const at = this.token;
    const right = this.operand();
    if (op === 'matches' && right.type !== 'regex') this.fail('"matches" needs a pattern such as /time ?out/i', at);
    if (op !== 'matches' && right.type === 'regex') this.fail(`"${op}" needs text, use "matches" for a pattern`, at);
    return { type: 'string', op, left, right };
  }

  kindTest(left) {
    const negated = Boolean(this.take('keyword', 'not'));
    const token = this.token;
    if (!this.take('kind')) this.fail(`Expected a type or format after "${negated ? 'is not' : 'is'}"`);
    if (!KINDS.includes(token.value)) this.fail(`Unknown type "${token.value}".${didYouMean(token.value, KINDS)}`, token);
    return { type: 'is', negated, left, kind: token.value };
  }

  list() {
    if (!this.take('punct', '[')) this.fail('Expected a list such as ["a", "b"] after "in"');
    const values = [];
    if (this.take('punct', ']')) return values;
    do {
      const token = this.token;
      if (!token || !LITERALS.has(token.type)) this.fail('Expected a value in the list');
      this.at++;
      values.push(token.type === 'date' ? this.date(token) : token.value);
    } while (this.take('punct', ','));
    this.expect(']');
    return values;
  }

  operand() {
    const token = this.token;
    if (token && LITERALS.has(token.type)) {
      this.at++;
      return { type: 'literal', value: token.type === 'date' ? this.date(token) : token.value };
    }
    if (this.take('regex')) return { type: 'regex', value: token.value };
    if (token?.type === 'func') return this.call();
    if (token?.type === 'meta') return this.meta();
    if (token?.type === 'field' || token?.type === 'dot') return { type: 'path', steps: this.path() };
    if (this.take('punct', '(')) {
      const item = this.or();
      this.expect(')');
      return { type: 'group', item };
    }
    const previous = this.tokens[this.at - 1];
    return this.fail(previous ? `Expected a value after "${this.source(previous)}"` : 'Expected a field or a value');
  }

  date(token) {
    const literal = new DateLiteral(token.value);
    if (Number.isNaN(literal.ms)) this.fail(`"${token.value}" is not a real date`, token);
    return literal;
  }

  meta() {
    const token = this.tokens[this.at++];
    if (!META_FIELDS.includes(token.value)) {
      this.fail(`Unknown field "${this.source(token)}". Use ${META_FIELDS.join(', ')}`, token);
    }
    return { type: 'meta', name: token.value.slice(1) };
  }

  call() {
    const token = this.tokens[this.at++];
    const spec = FUNCTIONS[token.value];
    if (!spec) {
      this.fail(`Unknown function "${this.source(token)}".${didYouMean(token.value, Object.keys(FUNCTIONS))}`, token);
    }
    this.expect('(');
    const args = [];
    if (!this.is('punct', ')')) {
      do args.push(this.or());
      while (this.take('punct', ','));
    }
    this.expect(')');
    if (args.length !== spec.args.length) {
      this.fail(`"${token.value}" is written ${token.value}(${spec.args.join(', ')})`, token);
    }
    return {
      type: 'call',
      name: token.value,
      args: args.map((arg, i) => (spec.args[i] === 'condition' ? arg : this.valueArgument(arg, spec.args[i], token))),
    };
  }

  /** Undoes the "alone in a test" reading for arguments that are plain values. */
  valueArgument(node, wanted, token) {
    let value = node;
    if (node.type === 'truthy') value = node.item;
    else if (node.type === 'text' && node.text !== undefined) value = { type: 'literal', value: node.text };
    if (wanted === 'path' && value.type !== 'path') this.fail(`"${token.value}" needs a field name`, token);
    return value;
  }

  path() {
    const steps = [];
    let end = this.token.start;
    if (this.is('field')) {
      steps.push(this.token.value);
      end = this.tokens[this.at++].end;
    } else if (!this.nameFollowsDot()) {
      this.at++;
      return steps; // "." alone: the record (or the element) itself
    }
    for (;;) {
      if (this.is('dot') && this.token.start === end) {
        if (!this.nameFollowsDot()) this.fail('Expected a field name after "."');
        const name = this.tokens[this.at + 1];
        this.at += 2;
        steps.push(name.value);
        end = name.end;
      } else if (this.is('punct', '[') && this.token.start === end) {
        steps.push(this.bracket());
        end = this.tokens[this.at - 1].end;
      } else {
        return steps;
      }
    }
  }

  nameFollowsDot() {
    const name = this.tokens[this.at + 1];
    return this.is('dot') && name?.start === this.token.end && (name.type === 'field' || name.type === 'string');
  }

  bracket() {
    this.at++;
    if (this.take('punct', ']')) return EACH;
    if (this.take('punct', '*')) {
      this.expect(']');
      return EACH;
    }
    const index = this.take('number');
    if (!index || !Number.isInteger(index.value)) this.fail('Expected a position such as [0], or [*]', index ?? this.token);
    this.expect(']');
    return index.value;
  }
}

export const parse = (text) => new Parser(text).parse();

/** Parses a lone path such as `items[].price` into steps; throws when it is not one. */
export function parsePath(text) {
  const parser = new Parser(text);
  const steps = parser.is('field') || parser.is('dot') ? parser.path() : [];
  if (!steps.length || parser.token) throw new QuerySyntaxError('Expected a field path such as user.email', 0, text.length);
  return steps;
}

const RESERVED = new Set([...KEYWORDS, 'true', 'false', 'null']);

/** Writes steps back as text; `positions: false` turns `[3]` into `[]`. */
export function formatPath(steps, { positions = true } = {}) {
  let out = '';
  for (const step of steps) {
    if (step === EACH) out += '[]';
    else if (typeof step === 'number') out += positions ? `[${step}]` : '[]';
    else if (!/^[\p{L}_][\p{L}\p{N}_]*$/u.test(step)) out += `.${JSON.stringify(step)}`;
    else out += out || RESERVED.has(step.toLowerCase()) ? `.${step}` : step;
  }
  return out || '.';
}
