// The draft of the filter popup: its text, its tree, and the steps back. Both views edit it.
// What a text means, only the server knows: each text that is written here goes to `analyze`.
import {
  type Box,
  boxesOf,
  type Code,
  hasRight,
  isWhole,
  type Level,
  laidOut,
  levelOf,
  type Row,
  rowsOf,
  wordsOf,
  writtenOf,
} from './filtertext.ts';
import { UI_FILTER_STEPS } from './limits.ts';
import type { AnalyzeAnswer } from './protocol/index.ts';
import * as texts from './texts/filter_popup.ts';
import * as filters from './texts/filters.ts';

/** What the draft needs of the page. */
export interface DraftHost {
  /** `analyze` with `tree: true`. `null`: a newer call was made, or it failed. */
  analyze(text: string, cursor: number): Promise<AnalyzeAnswer | null>;
  changed(): void;
}

/** What is wrong, and where in the text. */
export interface Wrong {
  readonly message: string;
  readonly start: number;
  readonly end: number;
  /** The box of the tree that is wrong. `null`: it is not known, or the text was typed in Code. */
  readonly box: Box | null;
}

/** What stands behind the draft now. */
export type DraftState =
  /** The answer is on its way. */
  | { is: 'asking' }
  | { is: 'empty' }
  | { is: 'right' }
  /** It has an error, or a box of the tree cannot be read. */
  | ({ is: 'wrong' } & Wrong)
  /** A row has no field or no value yet. `field` is empty when that is missing. */
  | { is: 'unfinished'; field: string; wants: 'field' | 'value' | 'other' };

interface Step {
  readonly text: string;
  readonly tree: Level | null;
}

const EMPTY: Level = { not: false, join: 'and', nodes: [] };
/** A longer text is shown as it is. */
const LAID_OUT_MAX_CHARS = 20_000;

export class FilterDraft {
  readonly #host: DraftHost;
  #now: Step = { text: '', tree: EMPTY };
  #answer: AnalyzeAnswer | null = null;
  readonly #back: Step[] = [];
  #forth: Step[] = [];
  /** Whether the tree says what the server has read. `undefined`: not known yet. */
  #wrong: Wrong | null | undefined;
  /** Rows of the last tree that was right, by their text: none of them is asked about again. */
  #right: ReadonlySet<string> = new Set();
  /** What the server says of typed code alone. */
  #typed: ReadonlyMap<string, AnalyzeAnswer> = new Map();
  /** What the last step was about: the same again is no new step. */
  #about: string | null = null;
  #newest: symbol | null = null;
  /** The newest question about the draft itself, until all of its answers are here. */
  #asked: Promise<unknown> = Promise.resolve();
  /** Filters are added one after the other. */
  #adding: Promise<void> = Promise.resolve();

  constructor(host: DraftHost) {
    this.#host = host;
  }

  get text(): string {
    return this.#now.text;
  }
  /** `null`: the text has an error, or it is too long for the tree. */
  get tree(): Level | null {
    return this.#now.tree;
  }
  /** Of the text as it is now. */
  get answer(): AnalyzeAnswer | null {
    return this.#answer;
  }
  get state(): DraftState {
    const { text, tree } = this.#now;
    const open = tree && unfinishedIn(tree);
    if (open) return open;
    if (!text.trim()) return { is: 'empty' };
    if (this.#wrong === undefined) return { is: 'asking' };
    return this.#wrong ? { is: 'wrong', ...this.#wrong } : { is: 'right' };
  }
  /** What is wrong, also while another row is not finished. */
  get wrong(): Wrong | null {
    return this.#wrong ?? null;
  }

  /** Whether the draft is the applied filter, whose words `wordsOf` gives. `null`: not known yet. */
  isApplied(words: string): boolean | null {
    const { text } = this.#now;
    if (!text.trim()) return words === '';
    return this.#answer && wordsOf(text, this.#answer.tokens) === words;
  }

  /** The applied filter: what the draft is at first, and nothing to undo. */
  async start(given: string): Promise<void> {
    const text = wellFormed(given);
    this.#back.length = 0;
    this.#set({ text, tree: null });
    this.#forth = [];
    this.#about = null;
    await this.#ask(text.length);
  }

  /** Typed in Code. The same text again is a caret that has moved. */
  async setText(given: string, cursor = given.length): Promise<void> {
    const text = wellFormed(given);
    if (text !== this.#now.text) this.#take({ text, tree: null }, 'text');
    await this.#ask(cursor);
  }

  /** Another filter in the place of the whole draft, from a list: always a step of its own. */
  async replace(text: string): Promise<void> {
    if (text !== this.#now.text) this.#take({ text, tree: null }, null);
    else this.#about = null;
    await this.#ask(text.length);
  }

  /** Code is opened. Only white space moves: it is no step, and the tree stays with its unfinished rows. */
  async layOut(): Promise<void> {
    await this.#settled();
    const { text, tree } = this.#now;
    if (!this.#answer || this.#wrong !== null || text.length > LAID_OUT_MAX_CHARS) return;
    const laid = laidOut(text, this.#answer.tokens);
    if (laid === text) return;
    this.#set({ text: laid, tree });
    await this.#ask(laid.length);
  }

  /**
   * An edit in Tree. `about` names the box, so that typing in it is one step. Code that was not in
   * the tree before was typed.
   */
  setTree(tree: Level, about: string | null = null): Promise<void> {
    return this.#edit(withTyped(wellFormedTree(tree), readCodeOf(this.#now.tree)), about);
  }

  async #edit(tree: Level, about: string | null): Promise<void> {
    this.#take({ text: writtenOf(tree), tree }, about);
    // The tree stays as it was drawn: a box keeps its words, also when they cannot be read.
    await this.#ask(0);
  }

  /** `and` this filter, which a list offers. An `or` or a `not` at the top becomes a level of its own. */
  add(text: string): Promise<void> {
    this.#adding = this.#adding.then(() => this.#add(wellFormed(text)));
    return this.#adding;
  }

  async #add(text: string): Promise<void> {
    await this.#settled(); // before that there may be no tree
    const { tree } = this.#now;
    const answer = tree && (await this.#host.analyze(text, 0));
    if (!tree || this.#wrong || !answer?.tree || this.#now.tree !== tree) return;
    const more = levelOf(answer.tree);
    if (isBlank(tree)) return this.#edit(more, null);
    const isOwn = tree.not || (tree.join === 'or' && tree.nodes.length > 1);
    const before = isOwn ? [tree] : tree.nodes.filter((node) => !isBlank(node));
    const added = more.join === 'and' && !more.not ? more.nodes : [more];
    await this.#edit({ not: false, join: 'and', nodes: [...before, ...added] }, null);
  }

  async undo(isForth = false): Promise<void> {
    const [from, to] = isForth ? [this.#forth, this.#back] : [this.#back, this.#forth];
    const step = from.pop();
    if (!step) return;
    to.push(this.#now);
    this.#about = null;
    this.#set(step);
    await this.#ask(0);
  }

  #take(step: Step, about: string | null): void {
    if (about === null || about !== this.#about) this.#back.push(this.#now);
    if (this.#back.length > UI_FILTER_STEPS) this.#back.shift();
    this.#forth = [];
    this.#about = about;
    this.#set(step);
  }

  #set(step: Step): void {
    this.#now = step;
    this.#answer = null;
    this.#wrong = undefined;
    this.#host.changed();
  }

  /** Until every answer about the draft is here. */
  async #settled(): Promise<void> {
    for (let asked: unknown = null; asked !== this.#asked; ) {
      asked = this.#asked;
      await asked;
    }
  }

  #ask(cursor: number): Promise<void> {
    const run = this.#look(cursor);
    this.#asked = run;
    return run;
  }

  /** Asks about the draft. A step that has no tree yet gets it: also one that was left before its answer. */
  async #look(cursor: number): Promise<void> {
    const newest = Symbol('look');
    this.#newest = newest;
    const { text, tree } = this.#now;
    const answer = await this.#host.analyze(text, cursor);
    if (!answer || this.#newest !== newest) return;
    this.#answer = answer;
    if (!tree) {
      const read = treeOf(text, answer);
      this.#now = { text, tree: read };
      this.#settle(answer.error && { ...answer.error, box: null });
      return;
    }
    if (this.#wrong !== undefined) {
      // Only the caret has moved.
      this.#host.changed();
      return;
    }
    const wrong = await this.#wrongIn(tree, answer, () => this.#newest === newest);
    if (wrong !== undefined && this.#newest === newest) this.#settle(wrong);
  }

  /** Now it is known what is wrong. */
  #settle(wrong: Wrong | null): void {
    this.#wrong = wrong;
    const { tree } = this.#now;
    if (!wrong && tree) this.#right = new Set(rowsOf(tree).map(aloneOf));
    this.#host.changed();
  }

  /**
   * Whether the server reads the tree as it is drawn. A box can hold more than it should: `a == 1 or
   * b` as a field is a filter, but another one. `undefined`: something else was asked meanwhile.
   */
  async #wrongIn(
    tree: Level,
    answer: AnalyzeAnswer,
    isNewest: () => boolean,
  ): Promise<Wrong | null | undefined> {
    const boxes = boxesOf(tree);
    const rows = rowsOf(tree);
    // First the boxes of code, each alone: `a) or (b` would go through in its parentheses.
    const typed = new Map<string, AnalyzeAnswer>();
    for (const node of rows) {
      if (!('code' in node) || !node.isTyped) continue;
      const code = node.code.trim();
      const said = typed.get(code) ?? this.#typed.get(code) ?? (await this.#host.analyze(code, 0));
      if (!said || !isNewest()) return undefined;
      typed.set(code, said);
      if (said.error) return wrongAt(boxes, node, 'code', said.error);
    }
    this.#typed = typed;
    if (answer.tree) {
      // Typed code is read as whatever it is, among the rows around it.
      const own = rows.flatMap((node) => {
        const said = 'code' in node && node.isTyped ? typed.get(node.code.trim())?.tree : undefined;
        return said ? rowsOf(levelOf(said)).map((read) => ({ node, read })) : [{ node, read: node }];
      });
      const read = rowsOf(levelOf(answer.tree));
      for (const [at, { node, read: mine }] of own.entries()) {
        const part = partThatDiffers(mine, read[at]);
        if (!part) continue;
        if ('code' in node) return wrongAt(boxes, node, 'code');
        const found = part === 'field' ? await this.#wrongPart(node, isNewest) : part;
        return found && wrongAt(boxes, node, found);
      }
      return null;
    }
    // The error can stand behind the row that makes it, and a tree can be too long to be given.
    for (const node of rows) {
      const alone = aloneOf(node);
      if ('code' in node || this.#right.has(alone)) continue;
      const said = await this.#host.analyze(alone, 0);
      if (!said || !isNewest()) return undefined;
      const [read] = said.tree ? rowsOf(levelOf(said.tree)) : [];
      if (partThatDiffers(node, read) === null) continue;
      const part = await this.#wrongPart(node, isNewest);
      return part && wrongAt(boxes, node, part, said.error);
    }
    return answer.error && { ...answer.error, box: null };
  }

  /** Which box makes a row wrong: the one at the right, when the field alone is one. */
  async #wrongPart(node: Row, isNewest: () => boolean): Promise<'field' | 'right' | undefined> {
    const said = await this.#host.analyze(`${node.field} == 1`, 0);
    if (!said || !isNewest()) return undefined;
    const [read] = said.tree ? rowsOf(levelOf(said.tree)) : [];
    const isField = read && 'field' in read && isSame(node.field, read.field);
    return isField && hasRight(node.op) ? 'right' : 'field';
  }
}

/** The text of one row alone, without its `not`. */
const aloneOf = (node: Row | Code): string =>
  writtenOf({ not: false, join: 'and', nodes: [{ ...node, not: false }] });

/** `error`: what the server says of the box. Without one the box holds something else than it should. */
function wrongAt(
  boxes: readonly Box[],
  node: Row | Code,
  part: Box['part'],
  error?: { message: string } | null,
): Wrong | null {
  const box = boxes.find((one) => one.node === node && one.part === part);
  return box ? { message: error?.message ?? otherWords(box), start: box.start, end: box.end, box } : null;
}

const otherWords = ({ node, part }: Box): string => {
  const value = 'right' in node && part === 'right' ? node.right[0] : undefined;
  return value?.is === 'kind' ? filters.unknownType(value.text) : texts.noFieldName;
};

/** The words without their white space: the layout moves it, and the tree stays. */
const bare = (words: string): string => words.replace(/\s+/g, '');
const isSame = (own: string, read: string): boolean => bare(own) === bare(read);

/** Which box the server has read otherwise. `null`: none. */
function partThatDiffers(own: Row | Code, read: Row | Code | undefined): Box['part'] | null {
  if ('code' in own) return read && 'code' in read && isSame(own.code, read.code) ? null : 'code';
  if (!read || 'code' in read || !isSame(own.field, read.field)) return 'field';
  const isRight = read.right.every(({ is, text }, at) => {
    const mine = own.right[at];
    return mine && isSame(mine.text, text) && (mine.is === 'field') === (is === 'field');
  });
  return isRight ? null : 'right';
}

/** The code that the server has given: it is one test, and needs no parentheses. */
function readCodeOf(tree: Level | null): ReadonlySet<string> {
  const codes = (tree ? rowsOf(tree) : []).filter((node): node is Code => 'code' in node);
  return new Set(codes.filter(({ isTyped }) => !isTyped).map(({ code }) => code));
}

/** The tree with a mark at the code that was typed. What stays keeps its nodes. */
function withTyped(level: Level, read: ReadonlySet<string>): Level {
  const nodes = level.nodes.map((node) => {
    if ('nodes' in node) return withTyped(node, read);
    if (!('code' in node) || node.isTyped || read.has(node.code)) return node;
    return { ...node, isTyped: true };
  });
  return nodes.every((node, at) => node === level.nodes[at]) ? level : { ...level, nodes };
}

/**
 * Half of a pair of UTF-16 cannot be sent. It becomes the sign for what is no character, as long as
 * it was, so what is shown is what the server reads, and each place stays.
 */
const wellFormed = (text: string): string => text.replace(/\p{Surrogate}/gu, '\ufffd');

/** The same for the boxes. A value whose half is written as an escape is whole. What stays keeps its nodes. */
function wellFormedTree(level: Level): Level {
  const nodes = level.nodes.map((node) => {
    if ('nodes' in node) return wellFormedTree(node);
    if ('code' in node) {
      const code = wellFormed(node.code);
      return code === node.code ? node : { ...node, code };
    }
    const field = wellFormed(node.field);
    const right = node.right.map((value) => {
      const text = wellFormed(value.text);
      return text === value.text ? value : { ...value, text };
    });
    const isSame = field === node.field && right.every((value, at) => value === node.right[at]);
    return isSame ? node : { ...node, field, right };
  });
  return nodes.every((node, at) => node === level.nodes[at]) ? level : { ...level, nodes };
}

function treeOf(text: string, { error, tree }: AnalyzeAnswer): Level | null {
  if (!text.trim()) return EMPTY;
  return error || !tree ? null : levelOf(tree);
}

const isBlank = (node: Level | Row | Code): boolean =>
  'nodes' in node
    ? node.nodes.every(isBlank)
    : 'code' in node
      ? !node.code.trim()
      : !node.field.trim() && node.right.length === 0;

function unfinishedIn(level: Level): Extract<DraftState, { is: 'unfinished' }> | null {
  for (const node of level.nodes) {
    if (isBlank(node) || 'code' in node) continue;
    if ('nodes' in node) {
      const inside = unfinishedIn(node);
      if (inside) return inside;
    } else if (!node.field.trim()) return { is: 'unfinished', field: '', wants: 'field' };
    else if (!isWhole(node)) {
      return {
        is: 'unfinished',
        field: node.field,
        wants: node.rightIs === 'field' ? 'other' : 'value',
      };
    }
  }
  return null;
}
