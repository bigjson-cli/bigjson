// The query language of the demo server, part 6: what the editor needs to know about a text
// (Queries reference, sections 2.2, 14.3 and 15), and the first query for a container (12.4).
import { formatPercent, formatShare } from '../../format.ts';
import { pathText } from '../../paths.ts';
import type {
  Completion,
  Field,
  FilterError,
  ProfileGetAnswer,
  QueryAnalyzeAnswer,
  ValueType,
  ViewKind,
} from '../../protocol/index.ts';
import type { Text } from '../../text.ts';
import * as filterBar from '../../texts/filter_bar.ts';
import * as filters from '../../texts/filters.ts';
import * as queries from '../../texts/queries.ts';
import { QUERY_BYTES, QUERY_DEPTH, QUERY_FIELDS } from '../limits.ts';
import { complete as completeCondition, type Inside, type KnownField } from '../query.ts';
import { utf8Length } from '../text.ts';
import { FUNCTION_WORDS, type Lexeme, QueryError, read, tokensOf } from './lexer.ts';
import {
  type Condition,
  FUNCTIONS,
  isAll,
  KINDS,
  METHODS,
  type Node,
  parse,
  STEPS,
  type Step,
} from './parser.ts';
import { columnsOf } from './table.ts';

/** What is needed of a profile. */
export type Profile = Pick<ProfileGetAnswer, 'fields' | 'whole'>;

/** @param cursor  only the text before it counts for the completions */
export function analyzeQuery(
  text: string,
  cursor: number,
  kind: ViewKind,
  isTable: boolean,
  profile: Profile | null,
): QueryAnalyzeAnswer {
  if (utf8Length(text) > QUERY_BYTES) {
    // It is not read.
    const error = { start: 0, end: 0, message: queries.tooLong };
    return { tokens: [], error, completions: [], whole: false };
  }
  return {
    tokens: tokensOf(text),
    ...resultOf(text, isTable),
    completions: complete(startOf(text, cursor), kind, profile),
  };
}

/** The text before a cursor. Inside of a character it is that before the character. */
const startOf = (text: string, cursor: number): string =>
  text.slice(0, (text.codePointAt(cursor - 1) ?? 0) > 0xffff ? cursor - 1 : cursor);

function resultOf(text: string, isTable: boolean): Omit<QueryAnalyzeAnswer, 'tokens' | 'completions'> {
  if (isAll(text)) return { error: null, whole: false };
  let steps: Step[];
  try {
    steps = parse(text);
  } catch (error) {
    return { error: placed(error), whole: false };
  }
  const whole = needsWholeRecord(steps);
  try {
    return { error: null, columns: columnsOf(steps).map(({ name }) => name), whole };
  } catch (error) {
    return isTable ? { error: placed(error), whole: false } : { error: null, whole };
  }
}

/** An error about no place stands at the start. */
function placed(error: unknown): FilterError {
  if (!(error instanceof QueryError)) throw error;
  return { start: 0, end: 0, ...error.span, message: forThePage(error.message) };
}

/** Longest message, in characters. */
const MESSAGE_CHARS = 300;

/**
 * A message names what stands in the text, and that can be 256 KiB of anything. It loses its
 * middle when it is long, and shows a sign for each control character.
 */
function forThePage(message: string): string {
  const chars = Array.from(message);
  const part = Math.floor((MESSAGE_CHARS - 1) / 2);
  const kept = chars.length > MESSAGE_CHARS ? [...chars.slice(0, part), '…', ...chars.slice(-part)] : chars;
  return kept.join('').replace(/\p{Cc}/gu, (char) => {
    const code = char.charCodeAt(0);
    if (code < 0x20) return String.fromCharCode(0x2400 + code);
    return code === 0x7f ? '\u2421' : '\ufffd';
  });
}

// ----------------------------------------------------------- whole records

/**
 * Whether the record itself stands where all of it is looked at. It is the name of a step, the
 * first one that holds there, as long as all steps before it are filters. The condition of a
 * filter is tested on the text of the record, as the filter bar is.
 */
function needsWholeRecord(steps: readonly Step[]): boolean {
  const end = steps.findIndex(({ name }) => name !== 'filter');
  const those = end < 0 ? steps : steps.slice(0, end + 1);
  return those.some((step) => step.name !== 'filter' && takesRecordApart(step.function.body));
}

const isRecord = (node: Node): boolean => node.type === 'name' && node.place === 0;

/** Whether the name of the record stands alone in a condition, without a step behind it. */
const asksForRecord = ({ names, alone }: Condition): boolean =>
  [...alone].some((name) => names.get(name) === 0);

/** It calls itself only for the levels of the text. */
function takesRecordApart(node: Node): boolean {
  /** Where the record would be looked at as a whole, and the other parts of the node. */
  const whole: Node[] = [];
  const others: Node[] = [];
  // Not with `push(...nodes)`: a text can have more of them than the stack has room for.
  const add = (list: Node[], nodes: readonly Node[]) => {
    for (const one of nodes) list.push(one);
  };
  switch (node.type) {
    case 'template':
      for (const part of node.parts) if (typeof part !== 'string') whole.push(part);
      break;
    case 'list':
      for (const { isSpread, value } of node.items) (isSpread ? whole : others).push(value);
      break;
    case 'object':
      for (const { name, value } of node.members) (name === undefined ? whole : others).push(value);
      break;
    case 'calculation':
      whole.push(node.first);
      for (const { value } of node.more) whole.push(value);
      break;
    case 'comparison':
      whole.push(node.left, node.right);
      break;
    case 'call':
      add(whole, node.args);
      break;
    case 'is':
    case 'test':
      whole.push(node.value);
      break;
    case 'not':
    case 'negative':
      others.push(node.of);
      break;
    case 'and':
    case 'or':
    case 'else':
      add(others, node.items);
      break;
    case 'choice':
      others.push(node.condition, node.yes, node.no);
      break;
    case 'chain': {
      const [first] = node.links;
      const isMember = first?.type === 'member' || (first?.type === 'at' && isConstant(first.position));
      (isMember ? others : whole).push(node.of);
      if (node.links.some((link) => link.type === 'ask' && asksForRecord(link.condition))) return true;
      for (const link of node.links) {
        if (link.type === 'at') others.push(link.position);
        else if (link.type === 'method') add(whole, link.args);
        else if (link.type === 'each' || link.type === 'reduce') others.push(link.function.body);
        if (link.type === 'reduce' && link.initial) whole.push(link.initial);
      }
    }
  }
  return whole.some(isRecord) || [...whole, ...others].some(takesRecordApart);
}

/** A number, or a text: a template without `${…}` is one. */
const isConstant = (node: Node): boolean =>
  node.type === 'number' ||
  (node.type === 'template' && node.parts.every((part) => typeof part === 'string'));

// ------------------------------------------------------------- the fields

/** What is known of a value. In place of one that nothing is known of stands `null`. */
interface Known {
  /** `null`: any. */
  types: ReadonlySet<ValueType> | null;
  members: Map<string, Known | null>;
  /** Of a list: what is known of its items. */
  item: Known | null;
  /** Of a value that stands in the record. */
  field: Field | null;
  /** The query makes it: an object, or a list. */
  isMade: boolean;
}

const known = (more: Partial<Known> = {}): Known => ({
  ...{ types: null, members: new Map(), item: null, field: null, isMade: false },
  ...more,
});

const STEP_OF_PATH = /\[\]|\.?(?:"(?:[^"\\]|\\.)*"|[\p{L}_][\p{L}\p{N}_]*)/gsu;

/** The names in the path of a field, which is written as in a condition. `null`: the items. */
const namesOf = (path: string): (string | null)[] =>
  Array.from(path.matchAll(STEP_OF_PATH), ([step]) => {
    if (step === '[]') return null;
    const name = step.replace(/^\./, '');
    return name.startsWith('"') ? (JSON.parse(name) as string) : name;
  });

const trees = new WeakMap<Profile, Known>();

/** What a profile knows of a record. */
function recordOf(profile: Profile): Known {
  const before = trees.get(profile);
  if (before) return before;
  const root = known();
  for (const field of profile.fields) {
    let node = root;
    for (const name of namesOf(field.path)) {
      let inner = name === null ? node.item : node.members.get(name);
      if (!inner) {
        inner = known();
        if (name === null) node.item = inner;
        else node.members.set(name, inner);
        // The items of a list have no field of their own when they are objects.
        node.types ??= new Set<ValueType>([name === null ? 'array' : 'object']);
      }
      node = inner;
    }
    node.field = field;
    node.types = new Set(field.types.map(({ type }) => type));
  }
  trees.set(profile, root);
  return root;
}

const WORD = /^[\p{L}_$][\p{L}\p{N}_$]*$/u;
const isWord = (name: string): boolean => WORD.test(name);

/** The query for a table without one. Throws a `QueryError` when there is none. */
export function queryFromFields({ fields }: Profile): string {
  const names = fields.flatMap(({ path }) => {
    const [name, ...inner] = namesOf(path);
    return typeof name === 'string' && inner.length === 0 ? [name] : [];
  });
  if (names.length === 0) {
    throw new QueryError(queries.fieldsUnknown);
  }
  if (names.length > QUERY_FIELDS) {
    throw new QueryError(queries.tooManyFields);
  }
  const members = names.map((name) => {
    const text = JSON.stringify(name);
    return isWord(name) ? `${name}: r.${name}` : `${text}: r[${text}]`;
  });
  const made =
    members.length <= 3
      ? `$.map(r => ({${members.join(', ')}}))`
      : `$.map(r => ({\n${members.map((member) => `  ${member}`).join(',\n')}\n}))`;
  if (utf8Length(made) > QUERY_BYTES) {
    throw new QueryError(queries.fieldNamesTooLong);
  }
  return made;
}

// ----------------------------------------------------- the text before the cursor

/** What a name of a function is. */
type Role = 'record' | 'item' | 'position' | 'result';
const ROLES: Record<Role, Text> = {
  record: queries.nameRecord,
  item: queries.nameItem,
  position: queries.namePosition,
  result: queries.nameResult,
};
const NAMES_OF_STEP = ['record'] as const;
const NAMES_OF_EACH = ['item', 'position'] as const;
const NAMES_OF_REDUCE = ['result', 'item', 'position'] as const;
/** The methods that take a function, and what the names of it are. */
const FUNCTION_TAKERS: ReadonlyMap<string, readonly Role[]> = new Map<string, readonly Role[]>([
  ['map', NAMES_OF_EACH],
  ['flatMap', NAMES_OF_EACH],
  ['reduce', NAMES_OF_REDUCE],
]);

/** A name that holds at a place. */
interface Name {
  text: string;
  detail: Text;
  known: Known | null;
}

/** What a `(` would call. */
interface Callee {
  /** `test` is that of a pattern. */
  type: 'step' | 'method' | 'function' | 'test';
  name: string;
  /** What is known of the value before the dot. */
  receiver: Known | null;
}

interface Value {
  known: Known | null;
  /** It is `{…}` as it stands, with any parentheses around it. */
  isObject?: boolean;
}

/** An open bracket, or the text itself. */
interface Frame {
  type: 'query' | 'call' | 'names' | 'group' | 'position' | 'list' | 'object' | 'hole';
  /** What closes it. */
  close: string;
  /** How many names hold around it. */
  outside: number;
  /** Of a call. */
  callee: Callee | null;
  /** Of a call: how many arguments are complete. */
  argument: number;
  /** Of a call: the names before its `=>`, and whether that was read. */
  names: string[];
  hasArrow: boolean;
  /** Of `x[…]`: what is known of `x`. */
  receiver: Known | null;
  /** Of an object: its members, and the one that is being read. `null`: `...x`. */
  members: Map<string, Known | null>;
  member: string | null;
  /** Of an object: a name comes, or its `:`. */
  isNaming: boolean;
  /** The text that is all in it so far. */
  onlyText: string | null;
  isEmpty: boolean;

  /** The value that ends directly before the next piece. `null`: one can stand here. */
  value: Value | null;
  /** That value is a side of a calculation or a comparison. */
  isSide: boolean;
  /** That value is all of the part since the last `,`, `:` or `=>`. Of names: they are only that. */
  isAlone: boolean;
  /** What is known of the value before the `==` or `!=` that was read last. */
  compared: Known | null;
}

const EQUALITIES: ReadonlySet<string> = new Set(['==', '===', '!=', '!==']);
const LOGIC: ReadonlySet<string> = new Set(['&&', '||', '??', '?']);
/** Behind each of these a value comes. */
const OPERATORS: ReadonlySet<string> = new Set([
  ...EQUALITIES,
  ...LOGIC,
  ...['+', '-', '*', '/', '%', '!', '<', '<=', '>', '>=', 'in'],
]);

/**
 * Goes over the pieces before the cursor, and knows at the end what stands around it. The text
 * need not be a query, and mostly is none yet.
 */
class Reader {
  /** The open brackets, the innermost one last. */
  readonly #frames: Frame[] = [];
  /** Those of `{` and `${` among them, and others that were left behind. */
  readonly #braces: Frame[] = [];
  /** The names that hold, the innermost ones last. */
  readonly names: Name[] = [];
  /** What is known of the value that goes into the next step. */
  record: Known | null;
  /** That value is the record of the file. */
  isOfFile = true;
  before: Lexeme | undefined;
  /** What stands directly before, when that is the name of something that can be called. */
  #callee: Callee | null = null;
  /**
   * What stands before, or before the dot that does, when that is no value: the first word of the
   * name of a function such as `Object`, `$`, a pattern, for which `/` stands, or what cannot be
   * read, for which `#` does.
   */
  group: string | null = null;
  /** It cannot become a query any more. */
  isLost = false;

  constructor(record: Known | null) {
    this.record = record;
    this.#open('query', '');
  }

  get frame(): Frame {
    return this.#frames.at(-1) as Frame;
  }

  read(piece: Lexeme): void {
    const { frame, group } = this;
    const callee = this.#callee;
    this.#callee = null;
    if (piece.text !== '.' && piece.text !== '?.') this.group = groupOf(piece);
    const isNames = piece.kind === 'word' || (piece.kind === 'symbol' && [',', ')'].includes(piece.text));
    if (frame.type === 'names' && !isNames) frame.isAlone = false;
    if (frame.type === 'query') this.#readStep(piece, callee);
    else if (piece.kind === 'word') this.#word(piece.text, group);
    else if (piece.kind === 'symbol') this.#symbol(piece.text, callee);
    else this.#literal(piece);
    frame.isEmpty = false;
    this.before = piece;
  }

  #open(type: Frame['type'], close: string, more: Partial<Frame> = {}): void {
    const frame: Frame = {
      ...{ type, close, outside: this.names.length },
      ...{ callee: null, argument: 0, names: [], hasArrow: false, receiver: null },
      ...{ members: new Map(), member: null, isNaming: type === 'object', onlyText: null, isEmpty: true },
      ...{ value: null, isSide: false, isAlone: true, compared: null },
      ...more,
    };
    this.#frames.push(frame);
    if (close === '}') this.#braces.push(frame);
    // The names of a function can stand in brackets that are no level.
    if (this.#frames.length > QUERY_DEPTH + 2) this.isLost = true;
  }

  /** Behind the `$`: only steps. */
  #readStep({ text, kind }: Lexeme, callee: Callee | null): void {
    const before = this.before?.text;
    if (text === '(' && callee) this.#open('call', ')', { callee });
    else if (kind === 'word' && before === '.' && (STEPS as readonly string[]).includes(text)) {
      this.#callee = { type: 'step', name: text, receiver: null };
    } else if (before === undefined ? text !== '$' : text !== '.' || !['$', ')'].includes(before)) {
      this.isLost = true;
    }
  }

  #word(text: string, group: string | null): void {
    const { frame } = this;
    if (this.isBehindDot) {
      const receiver = frame.value?.known ?? null;
      if (group === '/') this.#callee = { type: 'test', name: text, receiver };
      else if (group) this.#callee = { type: 'function', name: `${group}.${text}`, receiver };
      else this.#callee = { type: 'method', name: text, receiver };
      frame.value = { known: receiver?.members.get(text) ?? null };
    } else if (['in', 'typeof', 'instanceof'].includes(text) && !frame.isNaming) {
      this.#operator(text);
    } else {
      if (frame.type === 'names' || takesNames(frame)) frame.names.push(text);
      if (frame.isNaming) frame.member = text;
      if (text === '$' || FUNCTION_WORDS.has(text)) this.group = text;
      this.#callee = { type: 'function', name: text, receiver: null };
      frame.value = { known: this.names.findLast((name) => name.text === text)?.known ?? null };
    }
  }

  /** The names that hold here, those of the innermost function first. */
  innermostFirst(): Name[] {
    const functions = this.#frames.map(({ outside }, at) =>
      this.names.slice(outside, this.#frames[at + 1]?.outside),
    );
    return functions.reverse().flat();
  }

  get isBehindDot(): boolean {
    return this.before?.kind === 'symbol' && ['.', '?.'].includes(this.before.text);
  }

  #literal({ kind, value, opens, closes }: Lexeme): void {
    const { frame } = this;
    if (kind === 'text' && frame.isNaming) frame.member = value;
    const isText = kind === 'text' || (kind === 'run' && opens && closes);
    frame.onlyText = isText && frame.isEmpty ? value : null;
    frame.value = { known: null };
  }

  #symbol(text: string, callee: Callee | null): void {
    const { frame } = this;
    if (![']', '}', ')'].includes(text)) frame.onlyText = null;
    switch (text) {
      case '.':
      case '?.':
        return;
      case '(':
        if (callee) this.#open('call', ')', { callee });
        else this.#open(takesNames(frame) ? 'names' : 'group', ')');
        return;
      case '[':
        if (this.before?.text === '.') this.#openMisfit();
        else if (frame.value) this.#open('position', ']', { receiver: frame.value.known });
        else this.#open('list', ']');
        return;
      case '{':
        this.#open('object', '}');
        return;
      case '${':
        this.#open('hole', '}');
        return;
      case ')':
      case ']':
        // One that closes nothing is passed over.
        if (frame.close === text) this.#close();
        return;
      case '}':
        this.#closeBrace();
        return;
      case ',':
        this.#comma();
        return;
      case '=>':
        this.#arrow();
        return;
      case ':':
        // Behind a name in an object, or in `a ? b : c`.
        this.#begin(frame.isNaming);
        frame.isNaming = false;
        return;
      case '...':
        if (frame.type !== 'object' && frame.type !== 'list') {
          this.#misfit();
          return;
        }
        frame.isNaming = false;
        frame.member = null;
        this.#begin(frame.type === 'object');
        return;
      default:
        this.#operator(text);
    }
  }

  /** Something that does not fit here, so nothing is offered behind it. */
  #misfit(): void {
    Object.assign(this.frame, { value: { known: null }, isAlone: false });
  }

  /** `r.[`: a name must stand behind the dot. */
  #openMisfit(): void {
    this.#open('position', ']', { isEmpty: false });
    this.#misfit();
  }

  /** As the lexer has it: a `}` ends the last `{` or `${`, whatever is open in it. */
  #closeBrace(): void {
    const brace = this.#braces.pop();
    const at = brace ? this.#frames.lastIndexOf(brace) : -1;
    if (at < 0) return;
    this.#frames.length = at + 1;
    this.#close();
  }

  /** A part of the text begins, of which the value that comes is all, or not. */
  #begin(isAlone: boolean): void {
    Object.assign(this.frame, { value: null, isSide: false, isAlone, compared: null });
  }

  #operator(text: string): void {
    const { frame } = this;
    if (!OPERATORS.has(text) || (text === '!' && frame.value)) {
      this.#misfit();
      return;
    }
    if (LOGIC.has(text)) {
      this.#begin(false);
      return;
    }
    const compared = EQUALITIES.has(text) && !frame.isSide ? (frame.value?.known ?? null) : null;
    this.#begin(false);
    frame.isSide = true;
    frame.compared = compared;
  }

  /** The value that is all of the part that ends here. */
  #part({ isAlone, value }: Frame): Value {
    return (isAlone && value) || { known: null };
  }

  #comma(): void {
    const { frame } = this;
    if (frame.type === 'names') return;
    if (frame.type !== 'call' && frame.type !== 'list' && frame.type !== 'object') {
      this.#misfit();
      return;
    }
    this.#putMember(frame);
    frame.argument += 1;
    frame.isNaming = frame.type === 'object';
    this.names.length = frame.outside;
    this.#begin(true);
  }

  #putMember(frame: Frame): void {
    if (frame.type !== 'object' || !frame.value) return;
    const { known: part } = this.#part(frame);
    if (frame.member !== null) frame.members.set(frame.member, part);
    else for (const [name, inner] of part?.members ?? []) frame.members.set(name, inner);
    frame.member = null;
  }

  #arrow(): void {
    const { frame } = this;
    if (!takesFunction(frame) || frame.argument > 0 || frame.hasArrow || frame.names.length === 0) {
      this.#misfit();
      return;
    }
    const { type, name: called, receiver } = frame.callee as Callee;
    const roles = type === 'step' ? NAMES_OF_STEP : (FUNCTION_TAKERS.get(called) ?? []);
    for (const [at, text] of frame.names.entries()) {
      const role = roles[at];
      if (role === undefined) break;
      const item = role === 'record' ? this.record : role === 'item' ? receiver?.item : null;
      this.names.push({ text, detail: ROLES[role], known: item ?? null });
    }
    frame.hasArrow = true;
    this.#begin(true);
  }

  #close(): void {
    const frame = this.#frames.pop() as Frame;
    this.names.length = frame.outside;
    const around = this.frame;
    const part = this.#part(frame);
    switch (frame.type) {
      case 'names':
        around.names = frame.isAlone && frame.names.length <= NAMES_OF_REDUCE.length ? frame.names : [];
        around.value = { known: null };
        break;
      case 'group':
        around.value = part;
        break;
      case 'position':
        around.value = {
          known: (frame.onlyText !== null && frame.receiver?.members.get(frame.onlyText)) || null,
        };
        break;
      case 'list':
        around.value = { known: null };
        break;
      case 'object':
        this.#putMember(frame);
        around.value = {
          known: known({ types: new Set(['object']), members: frame.members, isMade: true }),
          isObject: true,
        };
        break;
      case 'call':
        this.#called(
          frame.callee as Callee,
          frame.argument === 0 && part.isObject ? part.known : null,
          around,
        );
    }
  }

  /** @param made  the object that the function of the call makes */
  #called({ type, name, receiver }: Callee, made: Known | null, around: Frame): void {
    if (type === 'step') {
      if (name === 'filter') return;
      this.record = name === 'map' ? made : null;
      this.isOfFile = false;
      return;
    }
    let result: Known | null = null;
    if (type === 'method') {
      if (name === 'slice' && receiver && hasType(receiver, 'string')) result = receiver;
      else if (['filter', 'slice', 'concat'].includes(name)) {
        if (receiver && hasType(receiver, 'array')) result = listOf(receiver.item);
      } else if (name === 'find' || name === 'at') result = receiver?.item ?? null;
      else if (name === 'map' && made) result = listOf(made);
    }
    around.value = { known: result };
  }
}

const listOf = (item: Known | null): Known => known({ types: new Set(['array']), item, isMade: true });

/** Whether a value can be a list or a text. */
const hasType = ({ types, item }: Known, type: 'array' | 'string'): boolean =>
  types === null || types.has(type) || (type === 'array' && item !== null);

/** See `Reader.group`. A pattern that is wrong is one too. */
function groupOf({ kind, text }: Lexeme): string | null {
  if (kind === 'pattern') return '/';
  if (kind !== 'bad') return null;
  return text.startsWith('/') ? '/' : '#';
}

const takesFunction = ({ type, callee }: Frame): boolean =>
  type === 'call' &&
  (callee?.type === 'step' || callee?.type === 'method') &&
  FUNCTION_TAKERS.has(callee.name);

/** Whether the names of a function come next. */
const takesNames = (frame: Frame): boolean =>
  takesFunction(frame) && frame.argument === 0 && !frame.hasArrow && frame.isEmpty;

// ----------------------------------------------------------------- offers

/** Most offers in an answer. */
const OFFERS = 100;

// not a text: names of methods
const LIST_METHODS = 'map filter flatMap some every find reduce includes at slice concat join'.split(' ');
// not a text: names of methods
const TEXT_METHODS =
  'includes at slice startsWith endsWith toLowerCase toUpperCase trim split replaceAll padStart'.split(' ');

type Offer = Omit<Completion, 'from' | 'to'> & {
  /** What the typed part is compared with, when that is not the label. */
  word?: string;
  /** It replaces the dot before the typed part too. */
  takesDot?: boolean;
};

const signatureOf = (name: string, { args }: { args: string }): string => `${name}(${args})`;

/** What can stand at the end of a text. */
function complete(text: string, kind: ViewKind, profile: Profile | null): Completion[] {
  const pieces = read(text).lexemes;
  const last = pieces.at(-1);
  // One that is closed has its `)` behind it.
  if (last?.kind === 'condition') return completeInside(text, last.start, pieces.slice(0, -1), kind, profile);
  const touches = last?.end === text.length ? last : undefined;
  const quoted = touches && isOpenQuote(touches) ? touches : undefined;
  if (touches && !quoted && isInside(touches)) return [];
  const typed = quoted ?? (touches?.kind === 'word' ? touches : undefined);
  if (typed) pieces.pop();

  const reader = new Reader(profile && recordOf(profile));
  for (const piece of pieces) {
    if (piece.kind !== 'comment') reader.read(piece);
    if (reader.isLost) return [];
  }
  const part = quoted ? quoted.text.slice(1) : (typed?.text ?? '');
  const from = text.length - part.length;
  // A `?.` stays: `r?.["user-agent"]`.
  const dot = reader.before?.text === '.' ? reader.before.start : from;
  const place: Place = { reader, kind, profile, typed: part, quote: quoted?.text[0] ?? '' };
  const offers = fitting(quoted ? offersInText(place) : offersFor(place), place);
  return offers
    .slice(0, OFFERS)
    .map(({ word: _, takesDot, ...offer }) => ({ ...offer, from: takesDot ? dot : from, to: text.length }));
}

/** What can stand at the end of a text whose last condition is not closed. */
function completeInside(
  text: string,
  from: number,
  before: readonly Lexeme[],
  kind: ViewKind,
  profile: Profile | null,
): Completion[] {
  const record = profile && recordOf(profile);
  const reader = new Reader(record);
  for (const piece of before) {
    if (piece.kind !== 'comment') reader.read(piece);
    if (reader.isLost) return [];
  }
  // The fields of the record itself stand in the order of the profile.
  const ofRecord = profile?.fields ?? [];
  const { callee } = reader.frame;
  const isStep = callee?.type === 'step';
  const value = isStep ? reader.record : (callee?.receiver?.item ?? null);
  const names = new Map<string, Inside['names'][number]>();
  for (const { text: name, detail, known: of } of reader.innermostFirst()) {
    if (!names.has(name))
      names.set(name, { name, detail, fields: of === record ? ofRecord : fieldsOf(of), ...wholeOf(of) });
  }
  const inside: Inside = {
    ...{ from, place: isStep ? 'step' : 'method', isRecord: isStep && reader.isOfFile },
    ...{ names: [...names.values()], record: ofRecord, ...wholeOf(value) },
  };
  const fields = inside.isRecord ? inside.record : fieldsOf(value);
  return completeCondition(text, text.length, { fields, kind, whole: profile?.whole ?? false }, inside).slice(
    0,
    OFFERS,
  );
}

/** What a condition knows of a value as a whole, or nothing. */
const wholeOf = (of: Known | null): { value?: KnownField } => (of ? { value: fieldOf('.', of) } : {});

/** A value at a path of a condition. One that is not in the record has no share. */
function fieldOf(path: string, of: Known | null): KnownField {
  const inArray = path.includes('[]');
  if (of?.field) return { ...of.field, path, inArray };
  // Behind one that nothing is known of the operators for texts and numbers are offered.
  const types = [...(of?.types ?? (['string', 'number'] as const))];
  return {
    ...{ path, inArray, presence: 1, top: [], detail: of ? badgeOfMade(of) : '' },
    types: types.map((type) => ({ type, share: 1 / types.length })),
  };
}

/** The fields below a value, as in a profile. */
function fieldsOf(of: Known | null): KnownField[] {
  const fields: KnownField[] = [];
  const follow = (known: Known | null, path: string) => {
    for (const [name, inner] of known?.members ?? []) {
      const step = pathText([name]);
      const way = path !== '' && !step.startsWith('.') ? `${path}.${step}` : path + step;
      fields.push(fieldOf(way, inner));
      follow(inner, way);
    }
    if (known?.item) {
      if (known.item.field) fields.push(fieldOf(`${path}[]`, known.item));
      follow(known.item, `${path}[]`);
    }
  };
  follow(of, '');
  return fields;
}

/** Whether a piece is a text in quotes that the next quote would end. */
function isOpenQuote({ kind, text }: Lexeme): boolean {
  const quote = text[0];
  if (kind !== 'bad' || (quote !== '"' && quote !== "'")) return false;
  const [closed, ...others] = read(text + quote).lexemes;
  return others.length === 0 && closed?.end === text.length + 1;
}

/** Whether the cursor behind a piece stands inside of it. */
const isInside = ({ kind, text, closes }: Lexeme): boolean =>
  (kind === 'comment' && text.startsWith('//')) || kind === 'bad' || (kind === 'run' && !closes);

interface Place {
  reader: Reader;
  kind: ViewKind;
  profile: Profile | null;
  /** What touches the cursor and is replaced. */
  typed: string;
  /** The quote before it, when it stands inside of a text. */
  quote: string;
}

function offersFor(place: Place): Offer[] {
  const { reader } = place;
  const { frame, before } = reader;
  if (before === undefined) return offersForNothing(place);
  if (frame.type === 'query') return reader.isBehindDot ? offersForStep() : [];
  if (frame.type === 'names') return [];
  if (takesFunction(frame) && frame.argument === 0 && !frame.hasArrow) {
    return frame.isEmpty ? offersForFunction(reader) : [];
  }
  if (reader.isBehindDot) return offersBehindDot(place);
  if (frame.value || frame.isNaming || !hasRoom(frame)) return [];
  return isKindNext(reader) ? offersForKind(place) : [...valuesOf(place), ...offersForValue(place)];
}

/** Behind a quote. */
function offersInText(place: Place): Offer[] {
  const { reader } = place;
  const { frame } = reader;
  if (frame.type === 'position' && frame.isEmpty) {
    return [...(frame.receiver?.members ?? [])].map(([name, of]) => ({
      ...memberOffer(name, of, place),
      insert: `${textOf(name, place)}]`,
    }));
  }
  if (frame.value || frame.isNaming || reader.isBehindDot || !hasRoom(frame)) return [];
  return isKindNext(reader) ? offersForKind(place) : valuesOf(place);
}

/** A text with its quotes, or as it goes on behind the quote that is typed. */
function textOf(text: string, { quote }: Place): string {
  const whole = JSON.stringify(text);
  if (quote !== "'") return whole.slice(quote.length);
  return `${whole.slice(1, -1).replaceAll('\\"', '"').replaceAll("'", "\\'")}'`;
}

/**
 * Those that go on with what is typed, without regard to case: first those that begin with it,
 * then those in which a later part does.
 */
function fitting(offers: readonly Offer[], { typed, quote }: Place): Offer[] {
  const wanted = typed.toLowerCase();
  const first: Offer[] = [];
  const later: Offer[] = [];
  for (const offer of offers) {
    const word = offer.word ?? offer.label;
    if ((quote ? word : offer.insert) === typed) continue;
    if (word.toLowerCase().startsWith(wanted)) first.push(offer);
    else if (partsOf(word).some((part) => part.toLowerCase().startsWith(wanted))) later.push(offer);
  }
  return [...first, ...later];
}

/** What stands behind a `_`, a `-` or a small letter with a capital one behind it. */
const partsOf = (word: string): string[] =>
  Array.from(word.matchAll(/[_-]|\p{Lowercase}(?=\p{Uppercase})/gu), ({ index, 0: { length } }) =>
    word.slice(index + length),
  );

function offersForNothing({ profile, typed }: Place): Offer[] {
  const begins = ['$.map(r => ', '$.filter('].map(
    (text): Offer => ({ label: text, insert: text, kind: 'query', detail: '' }),
  );
  if (typed !== '' || !profile) return begins;
  try {
    const insert = queryFromFields(profile);
    return [{ label: queries.startFromFields, insert, kind: 'query', detail: '' }, ...begins];
  } catch (error) {
    if (error instanceof QueryError) return begins;
    throw error;
  }
}

const offersForStep = (): Offer[] =>
  ['map', 'filter', 'flatMap'].map((name) => ({
    // not a text: the offer is syntax
    ...{ label: `${name}(`, insert: `${name}(`, kind: 'method', detail: '' },
  }));

/** A function with one name, or for `reduce` with two, which are not taken yet. */
function offersForFunction({ frame, names }: Reader): Offer[] {
  const count = frame.callee?.name === 'reduce' ? 2 : 1;
  const free = ['x', 'y', 'z'].filter((name) => names.every(({ text }) => text !== name));
  if (free.length < count) return [];
  const text = count === 1 ? `${free[0]} => ` : `(${free.slice(0, count).join(', ')}) => `;
  return [{ label: text, insert: text, kind: 'query', detail: '' }];
}

const isKindNext = ({ frame: { callee, argument }, before }: Reader): boolean =>
  callee?.type === 'function' && callee.name === 'is' && argument === 1 && before?.text === ',';

const offersForKind = (place: Place): Offer[] =>
  KINDS.map((kind) => ({
    // not a text: the offer is syntax
    ...{ label: `"${kind}"`, insert: textOf(kind, place), kind: 'type', detail: '', word: kind },
  }));

/** Whether a call takes one more argument. */
function hasRoom({ type, callee, argument }: Frame): boolean {
  if (type !== 'call' || !callee) return true;
  const { type: called, name } = callee;
  if (called === 'step' || called === 'test') return argument < 1;
  const all: Record<string, { most: number }> = called === 'method' ? METHODS : FUNCTIONS;
  const most = Object.hasOwn(all, name) ? all[name]?.most : undefined;
  return most === undefined || argument < most;
}

function offersBehindDot(place: Place): Offer[] {
  const { frame, group, before } = place.reader;
  if (group !== null && before?.text !== '.') return [];
  if (group === '/') {
    // not a text: the offer is syntax
    return [{ label: 'test(s)', insert: 'test(', kind: 'method', detail: '', word: 'test' }];
  }
  if (group !== null) {
    return Object.entries(FUNCTIONS)
      .filter(([name]) => name.startsWith(`${group}.`))
      .map(([name, signature]) => {
        const word = name.slice(group.length + 1);
        const label = signatureOf(name, signature);
        return { label, insert: `${word}(`, kind: 'function', detail: '', word };
      });
  }
  if (!frame.value) return [];
  const { known: of } = frame.value;
  const members = [...(of?.members ?? [])].map(([name, inner]) => memberOffer(name, inner, place));
  const isFit = (name: string) =>
    of === null ||
    (hasType(of, 'array') && LIST_METHODS.includes(name)) ||
    (hasType(of, 'string') && TEXT_METHODS.includes(name));
  const methods = Object.entries(METHODS)
    .filter(([name]) => isFit(name))
    .map(([name, signature]): Offer => {
      const insert = signature.most === 0 ? `${name}()` : `${name}(`;
      return { label: signatureOf(name, signature), insert, kind: 'method', detail: '', word: name };
    });
  return [...members, ...methods];
}

/** Three letters for a list or an object of the query itself. */
const badgeOfMade = ({ isMade, types }: Known): string =>
  !isMade ? '' : types?.has('array') ? BADGES.array : BADGES.object;

function memberOffer(name: string, of: Known | null, { profile }: Place): Offer {
  const field = of?.field;
  let detail = '';
  if (field && profile) detail = `${badgeOf(field)} · ${shareOf(field.presence, profile)}`;
  else if (of) detail = badgeOfMade(of);
  const offer = { label: name, kind: 'field' as const, detail };
  return isWord(name)
    ? { ...offer, insert: name }
    : { ...offer, insert: `[${JSON.stringify(name)}]`, takesDot: true };
}

function offersForValue({ reader, kind }: Place): Offer[] {
  const names = new Map<string, Offer>();
  // The innermost function first, each with its names in their order.
  for (const { text, detail } of reader.innermostFirst()) {
    // An inner one hides an outer one.
    if (!names.has(text)) names.set(text, { label: text, insert: text, kind: 'field', detail });
  }
  const ofRecord = [
    ['$line', filterBar.recordNumber],
    ['$bytes', filterBar.sizeOfRecord],
    ...(kind === 'object' ? [['$key', filters.memberName]] : []),
  ].map(([name = '', detail = '']): Offer => ({ label: name, insert: name, kind: 'record', detail }));
  const functions = Object.entries(FUNCTIONS).map(
    ([name, signature]): Offer => ({
      ...{
        label: signatureOf(name, signature),
        insert: `${name}(`,
        kind: 'function',
        detail: '',
        word: name,
      },
    }),
  );
  return [...names.values(), ...ofRecord, ...functions];
}

/**
 * Behind `==`: the values of the profile, by the Conditions reference, 13.3. Behind a quote only
 * texts.
 */
function valuesOf(place: Place): Offer[] {
  const { reader, profile, typed, quote } = place;
  const field = reader.frame.compared?.field;
  if (!field || !profile || !EQUALITIES.has(reader.before?.text ?? '')) return [];
  const values = field.top.map(({ value, share }) => ({ value, detail: shareOf(share, profile) }));
  if (field.numbers && values.length === 0 && typed === '') {
    const { min, median, p95, max } = field.numbers;
    values.push(
      { value: min, detail: filters.minimum },
      { value: median, detail: filters.median },
      { value: p95, detail: filters.p95 },
      { value: max, detail: filters.maximum },
    );
  }
  return values.flatMap(({ value: label, detail }): Offer[] => {
    const value: unknown = JSON.parse(label);
    if (typeof value === 'string') {
      return [{ label, insert: textOf(value, place), kind: 'value', detail, word: value }];
    }
    // A number of a file can be too large for one of a query.
    const isTooLarge = typeof value === 'number' && !Number.isFinite(value);
    return quote || isTooLarge ? [] : [{ label, insert: label, kind: 'value', detail }];
  });
}

/** A share of a sample that holds every record is exact. */
const shareOf = (share: number, { whole }: Profile): string =>
  whole ? formatPercent(share) : formatShare(share);

const BADGES: Record<ValueType, Text> = {
  string: filters.typeStr,
  number: filters.typeNum,
  integer: filters.typeInt,
  boolean: filters.typeBool,
  null: filters.typeNull,
  array: filters.typeArr,
  object: filters.typeObj,
};

/** The type of a field in three letters, as in the list of a filter. */
function badgeOf({ types }: Field): string {
  const real = types.filter(({ type }) => type !== 'null');
  if (real.length > 1) return filters.typeMix;
  const type = (real[0] ?? types[0])?.type;
  return type ? BADGES[type] : '';
}
