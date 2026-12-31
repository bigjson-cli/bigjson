// The trees of stages of the demo server, and what a chain of them means: as a condition,
// and as one text. The rules are those of the program.

import { pathText } from '../paths.ts';
import type {
  ContainerPath,
  FileId,
  OpenFile,
  SearchIn,
  SessionPlace,
  SessionStage,
  SessionView,
  Stage,
  StageChange,
  StageFilter,
  StageId,
  StagesAnswer,
} from '../protocol/index.ts';
import { belowOf, counterpartOf, wayTo } from '../stages.ts';
import type { Text } from '../text.ts';
import * as filters from '../texts/filters.ts';
import * as texts from '../texts/stages.ts';
import * as terminal from '../texts/terminal.ts';
import { type Condition, compile } from './evaluate.ts';
import { Refusal } from './handler.ts';
import {
  FILTER_BYTES,
  STAGE_DEPTH,
  STAGE_LISTS,
  STAGE_NAME_CHARS,
  STAGE_TEXTS_BYTES,
  STAGES,
  TESTED_BYTES,
} from './limits.ts';
import { EACH, type Node, PLAIN_PATTERN_BYTES, parse, QueryError, type Step, tokenize } from './query.ts';
import type { DemoFile, DemoServer } from './server.ts';
import { childrenOf, nameOf, utf8Length } from './text.ts';

// ------------------------------------------------------------------ the trees

/** The tree of a container. Each change makes a new list. */
interface Tree {
  stages: readonly Stage[];
  /** The highest id that was ever given in it. The pages know places and counts by it. */
  last: StageId;
}

const LAST_ID = 0xffff_ffff;
const TOO_DEEP = texts.chainTooDeep(STAGE_DEPTH);

const refused = (message: Text) => new Refusal('stage_refused', message);
export const noFilter = () => new Refusal('filter', texts.needsFilter);
const isRest = ({ rest }: StageFilter) => rest ?? false;
const isName = (name: string) => name !== '' && [...name].length <= STAGE_NAME_CHARS && !/\p{Cc}/u.test(name);
/**
 * A name without the white space around it, as Rust sees it. That of `trim` is the one of the
 * language of filters: "next line" is none there, and the byte-order mark is.
 */
const trimmedName = (name: string) => name.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
const bytesOf = ({ text, name = '' }: Stage) => utf8Length(text) + utf8Length(name);

/** The trees of the open files, by the id of the file and the path of the container. */
export class DemoStages {
  readonly #server: DemoServer;
  /** Also those that are empty. One that is not here nobody has asked for yet. */
  readonly #files = new Map<FileId, Map<string, Tree>>();

  constructor(server: DemoServer) {
    this.#server = server;
  }

  /** Takes the tree of the open session at the first question. It is another list after each change. */
  get(file: DemoFile, container: ContainerPath): readonly Stage[] {
    return this.#treeOf(file.info, container).stages;
  }

  /** Throws a `Refusal`. `lookForList` throws one when the file has no such list. */
  change(
    file: DemoFile,
    container: ContainerPath,
    change: StageChange,
    lookForList: () => void = () => {},
  ): StagesAnswer {
    const tree = this.#treeOf(file.info, container);
    // A filter that cannot be read is refused before anybody looks at the file or the tree.
    if ('text' in change) check(change.text);
    // Stages that are there can always be deleted.
    if (change.kind !== 'delete') lookForList();
    if (change.kind === 'add' && tree.stages.length === 0) {
      const lists = [...(this.#files.get(file.info.id)?.values() ?? [])].filter(
        ({ stages }) => stages.length > 0,
      );
      if (lists.length >= STAGE_LISTS) throw refused(texts.tooManyLists(STAGE_LISTS));
    }
    const answer = changed(tree, change);
    if (answer.stages !== tree.stages) {
      const bytes = answer.stages.reduce((sum, stage) => sum + bytesOf(stage), 0);
      if (bytes > STAGE_TEXTS_BYTES) {
        throw refused(texts.filtersTooLong);
      }
      tree.stages = answer.stages;
      tree.last = Math.max(tree.last, answer.stage ?? 0);
    }
    return { ...answer, stages: [...answer.stages] };
  }

  /** The file was saved: each tree goes along with its list. */
  followSave(file: FileId, follow: (container: ContainerPath) => ContainerPath | null): void {
    const trees = [...(this.#files.get(file) ?? [])].flatMap(([key, tree]): [string, Tree][] => {
      const container = follow(JSON.parse(key) as ContainerPath);
      return container ? [[keyOf(container), tree]] : [];
    });
    this.#files.set(file, new Map(trees));
  }

  forget(file: FileId): void {
    this.#files.delete(file);
  }

  /** As `Trees::fill` in the program: only in the places that `view` names. */
  fill(view: SessionView): SessionView {
    return { ...view, places: view.places.map((place) => this.putInto(place)) };
  }

  /** As `KnownTrees::put_into`, for a place of the state that stays. */
  putInto(place: SessionPlace): SessionPlace {
    const info = this.#server.files.find(({ path }) => path === place.file);
    const { stages: named = [], stage, ...rest } = place;
    const isNew = info && !this.#files.get(info.id)?.has(keyOf(place.container));
    // Also a tree that nobody has asked for yet: a page does not name it.
    const known = info && this.#treeOf(info, place.container);
    if (known && isNew && known.stages.length === 0) {
      known.stages = makeSound(named).map(({ anchor: _, fraction: __, ...one }): Stage => one);
      known.last = Math.max(0, ...known.stages.map(({ id }) => id));
    }
    const places = new Map(named.map((one) => [one.id, one]));
    const stages = known
      ? known.stages.map((one): SessionStage => {
          const { anchor, fraction = 0 } = places.get(one.id) ?? {};
          return { ...one, ...(anchor && { anchor }), fraction };
        })
      : makeSound(named);
    return {
      ...rest,
      ...(stages.length > 0 && { stages }),
      ...(stage !== undefined && stages.some((one) => one.id === stage) && { stage }),
    };
  }

  /** As `KnownTrees::add_missing`. */
  addMissing(places: readonly SessionPlace[]): SessionPlace[] {
    const all = [...places];
    const add = (file: string, container: ContainerPath) => {
      const key = keyOf(container);
      if (all.some((place) => place.file === file && keyOf(place.container) === key)) return;
      all.push(this.putInto({ file, container, fraction: 0 }));
    };
    for (const { id, path } of this.#server.files) {
      for (const [key, { stages }] of this.#files.get(id) ?? []) {
        if (stages.length === 0) continue;
        // The first place of a file is the one that it shows.
        if (!all.some(({ file }) => file === path)) add(path, []);
        add(path, JSON.parse(key) as ContainerPath);
      }
    }
    return all;
  }

  #treeOf(info: OpenFile, container: ContainerPath): Tree {
    let trees = this.#files.get(info.id);
    if (!trees) {
      trees = new Map();
      this.#files.set(info.id, trees);
    }
    const key = keyOf(container);
    let tree = trees.get(key);
    if (!tree) {
      const places = this.#server.sessions.opened?.view.places ?? [];
      const saved = places.find((place) => place.file === info.path && keyOf(place.container) === key);
      const stages = makeSound(saved?.stages ?? []).map(
        ({ anchor: _, fraction: __, ...stage }): Stage => stage,
      );
      tree = { stages, last: Math.max(0, ...stages.map(({ id }) => id)) };
      trees.set(key, tree);
    }
    return tree;
  }
}

const keyOf = (container: ContainerPath): string => JSON.stringify(container);

/** The filter of a stage must be one. */
function check(text: string): void {
  if (text.trim() === '') throw noFilter();
  read(text);
}

/** The tree after a step. The same list: nothing has changed. */
function changed({ stages, last }: Tree, change: StageChange) {
  const stageOf = (id: StageId): Stage => {
    const stage = stages.find((one) => one.id === id);
    if (!stage) throw refused(texts.gone);
    return stage;
  };
  switch (change.kind) {
    case 'add': {
      const { parent, rest = false } = change;
      const text = change.text.trim();
      if (parent !== undefined) stageOf(parent);
      const beside = (one: Stage) => one.parent === parent && one.text === text && isRest(one) === rest;
      const known = stages.find(beside);
      if (known) return { stage: known.id, stages };
      if (wayTo(stages, parent ?? null).length >= STAGE_DEPTH) throw refused(TOO_DEEP);
      if (stages.length >= STAGES) throw refused(texts.tooManyStages(STAGES));
      if (last >= LAST_ID) throw refused(texts.noMoreIds);
      const stage: Stage = {
        id: last + 1,
        ...(parent !== undefined && { parent }),
        text,
        ...(rest && { rest }),
      };
      return { stage: stage.id, stages: [...stages, stage] };
    }
    case 'edit': {
      const stage = stageOf(change.stage);
      const text = change.text.trim();
      if (text === stage.text) return { stages };
      const pair = [stage, counterpartOf(stages, stage)];
      if (stages.some((one) => one.parent === stage.parent && one.text === text && !pair.includes(one))) {
        throw refused(texts.sameFilter);
      }
      return { stages: stages.map((one) => (pair.includes(one) ? { ...one, text } : one)) };
    }
    case 'rename': {
      const stage = stageOf(change.stage);
      const name = trimmedName(change.name ?? '');
      if (name !== '' && !isName(name)) {
        throw new Refusal('bad_name', texts.nameLength(STAGE_NAME_CHARS));
      }
      if (name === (stage.name ?? '')) return { stages };
      const { name: _, ...unnamed } = stage;
      const renamed = { ...unnamed, ...(name !== '' && { name }) };
      return { stages: stages.map((one) => (one === stage ? renamed : one)) };
    }
    case 'delete': {
      const gone = [stageOf(change.stage), ...belowOf(stages, change.stage)];
      return { stages: stages.filter((one) => !gone.includes(one)) };
    }
  }
}

/** As `make_sound` in the program: takes out of a tree from the disk what no tree can have. */
export function makeSound(stages: readonly SessionStage[]): SessionStage[] {
  const sound: SessionStage[] = [];
  const levels = new Map<StageId, number>();
  const filters = new Set<string>();
  let bytes = 0;
  for (const { name: given, ...stage } of stages) {
    const name = given === undefined ? undefined : trimmedName(given);
    const { id, parent } = stage;
    const text = stage.text.trim();
    const above = parent === undefined ? 0 : levels.get(parent);
    const filter = JSON.stringify([parent, isRest(stage), text]);
    const isId = Number.isInteger(id) && id > 0 && id <= LAST_ID && !levels.has(id);
    if (!isId || above === undefined || above >= STAGE_DEPTH || text === '' || filters.has(filter)) continue;
    const kept = { ...stage, text, ...(name !== undefined && isName(name) && { name }) };
    bytes += bytesOf(kept);
    if (sound.length === STAGES || bytes > STAGE_TEXTS_BYTES) break;
    sound.push(kept);
    levels.set(id, above + 1);
    filters.add(filter);
  }
  return sound;
}

// --------------------------------------------------------------- the conditions

/** Most regular expressions in a condition: PATTERNS_MAX in `crates/bigjson-core/src/cond/lexer.rs`. */
const PATTERNS = 100;

/**
 * Reads one condition of a chain. `before`: the patterns of the links above it; `link`: its
 * place, when it is a stage. Gives how many patterns there are now.
 */
function read(text: string, before = 0, link?: number): { condition: Condition; patterns: number } {
  if (utf8Length(text) > FILTER_BYTES) throw new Refusal('filter', filters.tooLong);
  const own = tokenize(text).filter(({ type }) => type === 'regex');
  const tooMany = own[PATTERNS - before];
  if (tooMany) {
    const { start, end } = tooMany;
    const message = before > 0 ? filters.tooManyStagePatterns(PATTERNS) : filters.tooManyPatterns(PATTERNS);
    throw new Refusal('regex', message, { start, end }, link);
  }
  try {
    return { condition: compile(text), patterns: before + own.length };
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    const { code, message, start, end } = error;
    throw new Refusal(code, message, { start, end }, link);
  }
}

/** The path or the key of a search in one value. */
export const textOfPlace = (place: SearchIn): string => ('path' in place ? place.path : place.key);

/** The limits of a chain, whatever is asked of it. */
export function checkChain(within: readonly StageFilter[]): void {
  if (within.some((link) => link.in && !link.search)) {
    // not a text: no page of ours asks for it
    throw new Refusal('bad_request', terminal.messageUnreadable('a filter has no `in`'));
  }
  if (within.length > STAGE_DEPTH) throw refused(TOO_DEEP);
  const bytes = (link: StageFilter) =>
    utf8Length(link.text) + utf8Length(link.in ? textOfPlace(link.in) : '');
  if (within.reduce((sum, link) => sum + bytes(link), 0) > STAGE_TEXTS_BYTES) {
    throw new Refusal('filter', texts.filtersTooLongTogether);
  }
}

/** An escape of JSON, or a `\` before another character. A `\u` without four digits is none. */
const ESCAPE = /\\(?:u[\da-fA-F]{4}|[^u])/gsu;
const CONTROLS: Record<string, string> = { b: '\b', f: '\f', n: '\n', r: '\r', t: '\t' };

/** As `with_escapes_read` in `cond/eval.rs`: also of a text that is no JSON. */
function withEscapesRead(raw: string): string {
  const read = raw.replace(ESCAPE, (written) => {
    if (/^\\u/.test(written)) return String.fromCharCode(Number.parseInt(written.slice(2), 16));
    return CONTROLS[written.slice(1)] ?? written.slice(1);
  });
  // Half of a pair.
  return read.replace(/\p{Surrogate}/gu, '\ufffd');
}

/** Characters of a text that one expression looks for. The browser takes none of any length. */
const PIECE = 1_000;

/** Whether another text holds this one, letter by letter in any case, as `/…/i` finds it. */
function finderOf(text: string): (whole: string) => boolean {
  const characters = [...text];
  const patterns: string[] = [];
  for (let at = 0; at < characters.length; at += PIECE) {
    const piece = characters.slice(at, at + PIECE).join('');
    patterns.push(piece.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&'));
  }
  const [first = '', ...others] = patterns;
  const start = new RegExp(first, 'giu');
  const next = others.map((pattern) => new RegExp(pattern, 'iuy'));
  return (whole) => {
    start.lastIndex = 0;
    for (let found = start.exec(whole); found; found = start.exec(whole)) {
      let end = start.lastIndex;
      const goesOn = next.every((pattern) => {
        pattern.lastIndex = end;
        const isThere = pattern.test(whole);
        end = pattern.lastIndex;
        return isThere;
      });
      if (goesOn) return true;
      // Places may overlap. The next one is a character on, not half of one.
      start.lastIndex = found.index + ((whole.codePointAt(found.index) ?? 0) > 0xffff ? 2 : 1);
    }
    return false;
  };
}

/** As `field_path` in the core: the steps of a lone path. Throws a `Refusal`. */
function stepsOf(path: string, link: number | undefined): Step[] {
  let node: Node | null = null;
  try {
    node = parse(path);
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
  }
  if (node?.type === 'truthy') node = node.item;
  if (node?.type === 'path' && !node.base) return node.steps;
  throw new Refusal('filter', filters.expectedFieldPath, { start: 0, end: path.length }, link);
}

/** What a path leads to in a valid JSON text, as it is written there. */
function writtenAt(json: string, steps: readonly Step[]): string[] {
  const [step, ...rest] = steps;
  const text = json.replace(/^[ \t\r\n]+|[ \t\r\n]+$/g, '');
  if (step === undefined) return [text];
  const isName = typeof step === 'string';
  const children = text.startsWith(isName ? '{' : '[') ? (childrenOf(text) ?? []) : [];
  const found = isName
    ? children.findLast(({ name = '' }) => nameOf(name) === step)
    : typeof step === 'number' && children.at(step);
  const all = step === EACH ? children : found ? [found] : [];
  return all.flatMap(({ valueStart, end }) => writtenAt(text.slice(valueStart, end), rest));
}

/**
 * The search of the page: in the text as it is written, and with its escapes read, in any letter
 * case. In the key of a member as well, unless it looks in one value.
 */
function searchFor({ text, in: place }: StageFilter, link: number | undefined): Condition {
  // The program looks for it with a regular expression, in which each of these has a `\`. It
  // refuses fewer letters than this, for what they take in both cases; the demo takes them.
  const signs = text.match(/[\\.+*?()|[\]{}^$#&~-]/g)?.length ?? 0;
  if (utf8Length(text) + signs > PLAIN_PATTERN_BYTES) {
    throw new Refusal('regex', filters.patternTooLarge, { start: 0, end: 0 }, link);
  }
  const isIn = finderOf(text);
  const isSeen = (raw: string) => isIn(raw) || (raw.includes('\\') && isIn(withEscapesRead(raw)));
  const highlights: Condition['highlights'] = [{ kind: 'text', text, ignoreCase: true }];
  if (!place) {
    return {
      highlights,
      test: ({ state, raw, key }) => {
        if (key !== undefined && isIn(key)) return true;
        return state === 'large' ? null : isSeen(raw);
      },
    };
  }
  const steps = 'path' in place ? stepsOf(place.path, link) : [];
  return {
    highlights,
    test: ({ state, raw, key }) => {
      if ('key' in place && key !== place.key) return false;
      return state === 'valid' ? writtenAt(raw, steps).some(isSeen) : null;
    },
  };
}

/**
 * The same links for the lists beside an object: no record of a list has a key, so a search in the
 * value of one looks in the field of that name.
 */
export const forLists = (within: readonly StageFilter[]): StageFilter[] =>
  within.map((link) =>
    link.in && 'key' in link.in ? { ...link, in: { path: pathText([link.in.key]) } } : link,
  );

/** The condition of `view.open`. `null`: all records. Throws a `Refusal`, with `link`. */
export function conditionOf(text: string, within: readonly StageFilter[]): Condition | null {
  if (utf8Length(text) > FILTER_BYTES) throw new Refusal('filter', filters.tooLong);
  checkChain(within);
  // Blanks count in a search, but blanks alone are none.
  const links = [...within, { text }].flatMap((link: StageFilter, at) => {
    const isLeftOut = link.text.trim() === '' && (link.search || at === within.length);
    return isLeftOut ? [] : [{ link, at: at < within.length ? at : undefined }];
  });
  let patterns = 0;
  const conditions = links.map(({ link, at }) => {
    if (link.search) return { ...searchFor(link, at), isRest: false, isSearch: true };
    const { condition, ...counted } = read(link.text, patterns, at);
    ({ patterns } = counted);
    return { ...condition, isRest: isRest(link), isSearch: false };
  });
  const last = conditions.at(-1);
  if (!last) return null;
  const marked = [...conditions.filter(({ isSearch }) => isSearch), ...(last.isSearch ? [] : [last])];
  return {
    highlights: marked.flatMap(({ highlights }) => highlights),
    test: (record) => {
      let isKnown = true;
      for (const { test, isRest } of conditions) {
        const result = isRest ? test(record) !== true : test(record);
        if (result === false) return false;
        if (result === null) isKnown = false;
      }
      return isKnown ? true : null;
    },
  };
}

// --------------------------------------------------------------- a chain as text

/** What stands anywhere in a test: `Uses` in `crates/bigjson-core/src/cond/program.rs`. */
interface Uses {
  path: boolean;
  /** `$valid`, `$raw` or a text search. */
  content: boolean;
  /** `$line`, `$bytes` or `$key`, which are known without the content. */
  place: boolean;
}

/** As `joined_text` in the core, byte for byte. The copy can be too long, or too deep, for a filter. */
export function joinedText(within: readonly StageFilter[]): string {
  if (within.length === 0) read('');
  let patterns = 0;
  const texts = within.map((link, at) => {
    ({ patterns } = read(link.text, patterns, at));
    const text = link.text.trim();
    if (isRest(link)) return restOf(text);
    return within.length === 1 ? text : `(${text})`;
  });
  return texts.join(' and '); // not a text: a filter
}

/**
 * The rest of a condition is not `not (…)`: of a broken record, and of one that is too large
 * to test, some tests cannot be answered, and `not` keeps that.
 */
function restOf(text: string): string {
  const parts = partsOf(text);
  const uses = testsOf(parse(text)).map((test) => {
    const found = { path: false, content: false, place: false };
    note(test, false, found);
    return found;
  });
  const words = (records: string, isAnswered: (uses: Uses) => boolean): string => {
    const open = parts.filter((_, at) => !isAnswered(uses[at] as Uses));
    if (open.length === 0) return '';
    if (open.length === parts.length) return ` or ${records}`; // not a text: a filter
    let known = '';
    let at = 0;
    for (const { start, end, isNegated } of open) {
      // Known of every record, and neither helps to make the whole true.
      known += `${text.slice(at, start)}$bytes ${isNegated ? '>=' : '<'} 0`;
      at = end;
    }
    // not a text: a filter
    return ` or ${records} and not (${known}${text.slice(at)})`;
  };
  const broken = words('$valid == false', ({ path }) => !path);
  const tooLarge = words(
    `$bytes > ${TESTED_BYTES}`,
    ({ path, content, place }) => place && !path && !content,
  );
  return `(not (${text})${broken}${tooLarge})`; // not a text: a filter
}

/** A test: the smallest part between `and`, `or`, `not` and the parentheses around them. */
interface Part {
  start: number;
  end: number;
  /** Whether an odd number of `not` stands before it. */
  isNegated: boolean;
}

/** Where the tests of a condition stand, in their order. */
function partsOf(text: string): Part[] {
  const tokens = tokenize(text);
  const is = (at: number, type: string, ...values: string[]) => {
    const token = tokens[at];
    return token?.type === type && values.includes(String(token.value));
  };
  /** For each `(` and `[` the token that closes it, and for each other one itself. */
  const ends = tokens.map((_, at) => at);
  const open: number[] = [];
  for (const at of tokens.keys()) {
    if (is(at, 'punct', '(', '[')) open.push(at);
    else if (is(at, 'punct', ')', ']')) ends[open.pop() ?? at] = at;
  }
  const parts: Part[] = [];
  const collect = (from: number, to: number, isOuterNegated: boolean) => {
    for (let at = from; at < to; at++) {
      let isNegated = isOuterNegated;
      for (; is(at, 'keyword', 'not'); at++) isNegated = !isNegated;
      const first = at;
      while (at < to && !is(at, 'keyword', 'and', 'or')) at = (ends[at] ?? at) + 1;
      const last = at - 1;
      const [start, end] = [tokens[first]?.start ?? 0, tokens[last]?.end ?? 0];
      if (is(first, 'punct', '(') && ends[first] === last) collect(first + 1, last, isNegated);
      else parts.push({ start, end, isNegated });
    }
  };
  collect(0, tokens.length, false);
  return parts;
}

/** The nodes of the same tests, in the same order. */
function testsOf(node: Node): Node[] {
  if (node.type === 'or' || node.type === 'and') return node.items.flatMap(testsOf);
  return node.type === 'not' || node.type === 'group' ? testsOf(node.item) : [node];
}

/** Notes what a node uses. `isValue`: it stands where a value is expected, so a text alone is no search. */
function note(node: Node, isValue: boolean, uses: Uses): void {
  switch (node.type) {
    case 'or':
    case 'and':
      for (const item of node.items) note(item, false, uses);
      break;
    case 'not':
      note(node.item, false, uses);
      break;
    case 'group':
      note(node.item, isValue, uses);
      break;
    case 'truthy':
      note(node.item, true, uses);
      break;
    case 'search':
      if (!isValue) uses.content = true;
      break;
    case 'path':
      // Behind `json(…)` the steps read nothing of the record: its argument does.
      if (typeof node.base === 'object' && 'json' in node.base) note(node.base.json, true, uses);
      else uses.path = true;
      break;
    case 'calculate':
      note(node.first, true, uses);
      for (const { item } of node.others) note(item, true, uses);
      break;
    case 'negate':
      note(node.item, true, uses);
      break;
    case 'meta':
      // `$index` and `$name` are of an item, and say nothing of the record.
      if (node.name === 'valid' || node.name === 'raw') uses.content = true;
      else if (node.name !== 'index' && node.name !== 'name') uses.place = true;
      break;
    case 'call': {
      // The second argument of `any`, `all` and `count` is a condition.
      const isTest = (at: number) => at > 0 && ['any', 'all', 'count'].includes(node.name);
      for (const [at, argument] of node.args.entries()) note(argument, !isTest(at), uses);
      break;
    }
    case 'compare':
    case 'text':
      note(node.left, true, uses);
      note(node.right, true, uses);
      break;
    case 'in':
    case 'is':
      note(node.left, true, uses);
      break;
  }
}
