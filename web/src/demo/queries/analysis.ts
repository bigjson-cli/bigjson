// The query language of the demo server, part 6: what the editor needs to know about a text
// (Queries reference, sections 2.2, 14.3 and 15), and the first query for a container (12.4).
import { formatPercent, formatShare } from '../../format.ts';
import type {
  Completion,
  Field,
  FilterError,
  ProfileGetAnswer,
  QueryAnalyzeAnswer,
  ValueType,
  ViewKind,
} from '../../protocol/index.ts';
import { QUERY_BYTES, QUERY_DEPTH, QUERY_FIELDS } from '../limits.ts';
import { utf8Length } from '../text.ts';
import { FUNCTION_WORDS, type Lexeme, QueryError, read, tokensOf } from './lexer.ts';
import { FUNCTIONS, isAll, KINDS, METHODS, type Node, parse, STEPS, type Step } from './parser.ts';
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
    const error = { start: 0, end: 0, message: 'This query is too long' };
    return { tokens: [], error, completions: [], whole: false };
  }
  return {
    tokens: tokensOf(text),
    ...resultOf(text, isTable),
    completions: complete(text.slice(0, cursor), kind, profile),
  };
}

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
    return { error: isTable ? placed(error) : null, whole };
  }
}

/** An error about no place stands at the start. */
function placed(error: unknown): FilterError {
  if (!(error instanceof QueryError)) throw error;
  return { start: 0, end: 0, ...error.span, message: error.message };
}

// ----------------------------------------------------------- whole records

/**
 * Whether the record itself stands where all of it is looked at. It is the name of a step, the
 * first one that holds there, as long as all steps before it are filters.
 */
function needsWholeRecord(steps: readonly Step[]): boolean {
  const end = steps.findIndex(({ name }) => name !== 'filter');
  const those = end < 0 ? steps : steps.slice(0, end + 1);
  return those.some((step) => takesRecordApart(step.function.body));
}

const isRecord = (node: Node): boolean => node.type === 'name' && node.place === 0;

/** It calls itself only for the levels of the text. */
function takesRecordApart(node: Node): boolean {
  /** Where the record would be looked at as a whole, and the other parts of the node. */
  const whole: Node[] = [];
  const others: Node[] = [];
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
      whole.push(node.first, ...node.more.map(({ value }) => value));
      break;
    case 'comparison':
      whole.push(node.left, node.right);
      break;
    case 'call':
      whole.push(...node.args);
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
      others.push(...node.items);
      break;
    case 'choice':
      others.push(node.condition, node.yes, node.no);
      break;
    case 'chain': {
      const [first] = node.links;
      const isMember = first?.type === 'member' || (first?.type === 'at' && isConstant(first.position));
      (isMember ? others : whole).push(node.of);
      for (const link of node.links) {
        if (link.type === 'at') others.push(link.position);
        else if (link.type === 'method') whole.push(...link.args);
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
  /** The query makes it: `{…}`. */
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
    throw new QueryError(
      'The fields of these records are not known. Write a query that ends in {…} with fixed names.',
    );
  }
  if (names.length > QUERY_FIELDS) {
    throw new QueryError(
      'These records have more than 1,000 fields. Write a query with those that you want.',
    );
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
    throw new QueryError(
      'The names of these fields are too long for one query. Write a query with those that you want.',
    );
  }
  return made;
}

// ----------------------------------------------------- the text before the cursor

const NAMES_OF_STEP = ['record'];
const NAMES_OF_EACH = ['item', 'position'];
const NAMES_OF_REDUCE = ['result so far', 'item', 'position'];
/** The methods that take a function, and what the names of it are. */
const FUNCTION_TAKERS: ReadonlyMap<string, readonly string[]> = new Map([
  ...['map', 'filter', 'flatMap', 'some', 'every', 'find'].map((name) => [name, NAMES_OF_EACH] as const),
  ['reduce', NAMES_OF_REDUCE] as const,
]);

/** A name that holds at a place. */
interface Name {
  text: string;
  detail: string;
  known: Known | null;
}

/** What a `(` would call. */
interface Callee {
  type: 'step' | 'method' | 'function';
  name: string;
  /** What is known of the value before the dot. */
  receiver: Known | null;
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
  value: { known: Known | null } | null;
  /** That value is a side of a calculation or a comparison. */
  isSide: boolean;
  /** That value is all of the part since the last `,`, `:` or `=>`. */
  isAlone: boolean;
  /** What is known of the value before the `==` or `!=` that was read last. */
  compared: Known | null;
}

const EQUALITIES: ReadonlySet<string> = new Set(['==', '===', '!=', '!==']);
const LOGIC: ReadonlySet<string> = new Set(['&&', '||', '??', '?']);
/** Behind these a value comes, and behind these words. */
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
  /** The names that hold, the innermost ones last. */
  readonly names: Name[] = [];
  /** What is known of the value that goes into the next step. */
  #record: Known | null;
  before: Lexeme | undefined;
  /** What stands directly before, when that is the name of something that can be called. */
  #callee: Callee | null = null;
  /** The first word of the name of a function, such as `Object`, when it or its dot stands before. */
  group: string | null = null;
  /** It cannot become a query any more. */
  isLost = false;

  constructor(record: Known | null) {
    this.#record = record;
    this.#open('query', '');
  }

  get frame(): Frame {
    return this.#frames.at(-1) as Frame;
  }

  read(piece: Lexeme): void {
    const { frame, group } = this;
    const callee = this.#callee;
    this.#callee = null;
    if (piece.text !== '.') this.group = null;
    if (piece.text !== '.') this.isBehindPattern = piece.kind === 'pattern';
    if (frame.type === 'query') this.#readStep(piece, callee);
    else if (piece.kind === 'word') this.#word(piece.text, group);
    else if (piece.kind === 'symbol') this.#symbol(piece.text, callee);
    else this.#literal(piece);
    frame.isEmpty = false;
    this.before = piece;
  }

  #open(type: Frame['type'], close: string, more: Partial<Frame> = {}): void {
    this.#frames.push({
      ...{ type, close, outside: this.names.length },
      ...{ callee: null, argument: 0, names: [], hasArrow: false, receiver: null },
      ...{ members: new Map(), member: null, isNaming: type === 'object', onlyText: null, isEmpty: true },
      ...{ value: null, isSide: false, isAlone: true, compared: null },
      ...more,
    });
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
      this.#callee = group
        ? { type: 'function', name: `${group}.${text}`, receiver: null }
        : { type: 'method', name: text, receiver };
      frame.value = { known: receiver?.members.get(text) ?? null };
    } else if (['in', 'typeof', 'instanceof'].includes(text) && !frame.isNaming) {
      this.#operator(text);
    } else {
      if (frame.type === 'names' || takesNames(frame)) frame.names.push(text);
      if (frame.isNaming) frame.member = text;
      if (FUNCTION_WORDS.has(text)) this.group = text;
      this.#callee = { type: 'function', name: text, receiver: null };
      frame.value = { known: this.names.findLast((name) => name.text === text)?.known ?? null };
    }
  }

  /** Whether a pattern stands before, or a pattern and a dot. */
  isBehindPattern = false;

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

  #literal({ kind, value }: Lexeme): void {
    const { frame } = this;
    if (kind === 'text' && frame.isNaming) frame.member = value;
    if (kind === 'text' && frame.isEmpty) frame.onlyText = value;
    else frame.onlyText = null;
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
        if (frame.value) this.#open('position', ']', { receiver: frame.value.known });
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
      case '}':
        // One that closes nothing is passed over.
        if (frame.close === text) this.#close();
        return;
      case ',':
        this.#comma();
        return;
      case '=>':
        this.#arrow();
        return;
      case ':':
        if (frame.isNaming) this.#begin(true);
        else this.#begin(false);
        frame.isNaming = false;
        return;
      case '...':
        frame.isNaming = false;
        frame.member = null;
        this.#begin(frame.type === 'object');
        return;
      default:
        this.#operator(text);
    }
  }

  /** A part of the text begins, of which the value that comes is all, or not. */
  #begin(isAlone: boolean): void {
    Object.assign(this.frame, { value: null, isSide: false, isAlone, compared: null });
  }

  #operator(text: string): void {
    const { frame } = this;
    if (!OPERATORS.has(text) || (text === '!' && frame.value)) {
      frame.value = { known: null }; // it does not fit here, so nothing is offered behind it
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

  /** What is known of the part that ends here. */
  #part({ isAlone, value }: Frame): Known | null {
    return isAlone ? (value?.known ?? null) : null;
  }

  #comma(): void {
    const { frame } = this;
    if (frame.type === 'names') return;
    this.#putMember(frame);
    frame.argument += 1;
    frame.isNaming = frame.type === 'object';
    this.names.length = frame.outside;
    this.#begin(true);
  }

  #putMember(frame: Frame): void {
    if (frame.type !== 'object' || !frame.value) return;
    const part = this.#part(frame);
    if (frame.member !== null) frame.members.set(frame.member, part);
    else for (const [name, inner] of part?.members ?? []) frame.members.set(name, inner);
    frame.member = null;
  }

  #arrow(): void {
    const { frame } = this;
    if (!takesFunction(frame) || frame.argument > 0 || frame.hasArrow) {
      this.#operator('=>');
      return;
    }
    const { type, name: called, receiver } = frame.callee as Callee;
    const details = type === 'step' ? NAMES_OF_STEP : (FUNCTION_TAKERS.get(called) ?? []);
    for (const [at, text] of frame.names.entries()) {
      const detail = details[at];
      if (detail === undefined) break;
      const item = detail === 'record' ? this.#record : detail === 'item' ? receiver?.item : null;
      this.names.push({ text, detail, known: item ?? null });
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
        around.names = frame.names;
        around.value = { known: null };
        break;
      case 'group':
        around.value = { known: part };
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
        };
        break;
      case 'call':
        this.#called(frame.callee as Callee, frame.argument === 0 && part?.isMade ? part : null, around);
    }
  }

  /** @param made  the object that the function of the call makes */
  #called({ type, name, receiver }: Callee, made: Known | null, around: Frame): void {
    if (type === 'step') {
      if (name !== 'filter') this.#record = name === 'map' ? made : null;
      return;
    }
    let result: Known | null = null;
    if (type === 'method') {
      if (['filter', 'slice', 'concat'].includes(name)) result = receiver;
      else if (name === 'find' || name === 'at') result = receiver?.item ?? null;
      else if (name === 'map' && made) result = known({ types: new Set(['array']), item: made });
    }
    around.value = { known: result };
  }
}

const takesFunction = ({ type, callee }: Frame): boolean =>
  type === 'call' &&
  (callee?.type === 'step' || (callee?.type === 'method' && FUNCTION_TAKERS.has(callee.name)));

/** Whether the names of a function come next. */
const takesNames = (frame: Frame): boolean =>
  takesFunction(frame) && frame.argument === 0 && !frame.hasArrow && frame.isEmpty;

// ----------------------------------------------------------------- offers

/** Most offers in an answer. */
const OFFERS = 100;

const LIST_METHODS = 'map filter flatMap some every find reduce includes at slice concat join'.split(' ');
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
  const from = typed?.start ?? text.length;
  const dot = reader.isBehindDot ? (reader.before?.start ?? from) : from;
  const place = { reader, kind, profile, typed: part };
  const offers = quoted ? offersInText(place) : offersFor(place);
  return offers
    .slice(0, OFFERS)
    .map(({ word: _, takesDot, ...offer }) => ({ ...offer, from: takesDot ? dot : from, to: text.length }));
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
  /** What touches the cursor and is replaced, without a quote before it. */
  typed: string;
}

function offersFor(place: Place): Offer[] {
  const { reader, typed } = place;
  const { frame, before } = reader;
  if (before === undefined) return fitting(offersForNothing(place), typed);
  if (frame.type === 'query') return reader.isBehindDot ? fitting(offersForStep(), typed) : [];
  if (frame.type === 'names') return [];
  if (takesFunction(frame) && frame.argument === 0 && !frame.hasArrow) {
    return frame.isEmpty ? fitting(offersForFunction(reader), typed) : [];
  }
  if (reader.isBehindDot) return fitting(offersBehindDot(place), typed);
  if (frame.value || frame.isNaming || !hasRoom(frame)) return [];
  if (isKindNext(reader)) return fitting(offersForKind(), typed);
  return [...valuesOf(place), ...fitting(offersForValue(place), typed)];
}

/** Behind a quote. */
function offersInText(place: Place): Offer[] {
  const { reader, typed } = place;
  const { frame } = reader;
  if (frame.type === 'position' && frame.isEmpty) {
    const members = [...(frame.receiver?.members ?? [])].map(([name, of]) => ({
      ...memberOffer(name, of, place),
      insert: `${JSON.stringify(name)}]`,
    }));
    return fitting(members, typed);
  }
  if (frame.value || frame.isNaming || reader.isBehindDot) return [];
  return isKindNext(reader) ? fitting(offersForKind(), typed) : valuesOf(place);
}

/**
 * Those that go on with what is typed, without regard to case: first those that begin with it,
 * then those in which a later part does.
 */
function fitting(offers: readonly Offer[], typed: string): Offer[] {
  const wanted = typed.toLowerCase();
  const first: Offer[] = [];
  const later: Offer[] = [];
  for (const offer of offers) {
    const word = offer.word ?? offer.label;
    if (offer.insert === typed) continue;
    if (word.toLowerCase().startsWith(wanted)) first.push(offer);
    else if (partsOf(word).some((part) => part.toLowerCase().startsWith(wanted))) later.push(offer);
  }
  return [...first, ...later];
}

/** What stands behind a `_`, a `-` or a small letter with a capital one behind it. */
const partsOf = (word: string): string[] =>
  Array.from(word.matchAll(/[_-]|\p{Ll}(?=\p{Lu})/gu), ({ index, 0: { length } }) =>
    word.slice(index + length),
  );

function offersForNothing({ profile, typed }: Place): Offer[] {
  // Only the query from the fields is a whole one: the button of the dialog looks for it.
  const begins = ['$.map(r => ', '$.filter(r => '].map(
    (text): Offer => ({ label: text, insert: text, kind: 'method', detail: '' }),
  );
  if (typed !== '' || !profile) return begins;
  try {
    const insert = queryFromFields(profile);
    return [{ label: 'Start from the fields', insert, kind: 'query', detail: '' }, ...begins];
  } catch (error) {
    if (error instanceof QueryError) return begins;
    throw error;
  }
}

const offersForStep = (): Offer[] =>
  ['map', 'filter', 'flatMap'].map((name) => ({
    ...{ label: `${name}(`, insert: `${name}(`, kind: 'method', detail: '' },
  }));

/** A function with one name, which is not taken yet. */
function offersForFunction({ frame, names }: Reader): Offer[] {
  const name = ['x', 'y', 'z'].find((free) => names.every(({ text }) => text !== free));
  // That of `reduce` needs two names.
  if (name === undefined || frame.callee?.name === 'reduce') return [];
  return [{ label: `${name} => `, insert: `${name} => `, kind: 'query', detail: '' }];
}

const isKindNext = ({ frame: { callee, argument }, before }: Reader): boolean =>
  callee?.type === 'function' && callee.name === 'is' && argument === 1 && before?.text === ',';

const offersForKind = (): Offer[] =>
  KINDS.map((kind) => ({
    ...{ label: `"${kind}"`, insert: `"${kind}"`, kind: 'type', detail: '', word: kind },
  }));

/** Whether a call takes one more argument. */
function hasRoom({ type, callee, argument }: Frame): boolean {
  if (type !== 'call' || !callee) return true;
  const { type: called, name } = callee;
  if (called === 'step') return argument < 1;
  const all: Record<string, { most: number }> = called === 'method' ? METHODS : FUNCTIONS;
  const most = Object.hasOwn(all, name) ? all[name]?.most : undefined;
  return most === undefined || argument < most;
}

function offersBehindDot(place: Place): Offer[] {
  const { frame, group } = place.reader;
  if (group !== null) {
    return Object.entries(FUNCTIONS)
      .filter(([name]) => name.startsWith(`${group}.`))
      .map(([name, signature]) => {
        const word = name.slice(group.length + 1);
        const label = signatureOf(name, signature);
        return { label, insert: `${word}(`, kind: 'function', detail: '', word };
      });
  }
  // A pattern has a method of its own, and nothing else has a dot without a value.
  if (!frame.value || place.reader.isBehindPattern) return [];
  const { known: of } = frame.value;
  const members = [...(of?.members ?? [])].map(([name, inner]) => memberOffer(name, inner, place));
  const { types = null } = of ?? {};
  const isFit = (name: string) =>
    types === null ||
    (types.has('array') && LIST_METHODS.includes(name)) ||
    (types.has('string') && TEXT_METHODS.includes(name));
  const methods = Object.entries(METHODS)
    .filter(([name]) => isFit(name))
    .map(([name, signature]): Offer => {
      const insert = signature.most === 0 ? `${name}()` : `${name}(`;
      return { label: signatureOf(name, signature), insert, kind: 'method', detail: '', word: name };
    });
  return [...members, ...methods];
}

function memberOffer(name: string, of: Known | null, { profile }: Place): Offer {
  const field = of?.field;
  const detail = field && profile ? `${badgeOf(field)} · ${shareOf(field.presence, profile)}` : '';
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
    ['$line', 'record number'],
    ['$bytes', 'size of the record'],
    ...(kind === 'object' ? [['$key', 'name of the member']] : []),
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

/** Behind `==`: the values of the profile, by the Conditions reference, 13.3. */
function valuesOf({ reader: { frame, before }, profile, typed }: Place): Offer[] {
  const field = frame.compared?.field;
  if (!field || !profile || !EQUALITIES.has(before?.text ?? '')) return [];
  const values = field.top.map(({ value, share }) => ({ value, detail: shareOf(share, profile) }));
  if (field.numbers && values.length === 0 && typed === '') {
    const { min, median, p95, max } = field.numbers;
    values.push(
      { value: min, detail: 'minimum' },
      { value: median, detail: 'median' },
      { value: p95, detail: 'p95' },
      { value: max, detail: 'maximum' },
    );
  }
  return values
    .filter(({ value }) => {
      const text = value.startsWith('"') ? (JSON.parse(value) as string) : value;
      return text !== typed && text.toLowerCase().includes(typed.toLowerCase());
    })
    .map(({ value, detail }) => ({ label: value, insert: value, kind: 'value', detail }));
}

/** A share of a sample that holds every record is exact. */
const shareOf = (share: number, { whole }: Profile): string =>
  whole ? formatPercent(share) : formatShare(share);

const BADGES: Record<ValueType, string> = {
  string: 'str',
  number: 'num',
  integer: 'int',
  boolean: 'bool',
  null: 'null',
  array: 'arr',
  object: 'obj',
};

/** The type of a field in three letters, as in the list of a filter. */
function badgeOf({ types }: Field): string {
  const real = types.filter(({ type }) => type !== 'null');
  if (real.length > 1) return 'mix';
  const type = (real[0] ?? types[0])?.type;
  return type ? BADGES[type] : '';
}
