// The indexes on fields of the demo server: their states and made-up sizes. They
// never answer anything: a filter reads all records, with an index and without one.
import { pathText } from '../paths.ts';
import type {
  ContainerIndexes,
  ContainerPath,
  FieldIndexInfo,
  IndexRefused,
  IndexState,
} from '../protocol/index.ts';
import type { Text } from '../text.ts';
import * as filters from '../texts/filters.ts';
import * as indexes from '../texts/indexes.ts';
import * as sessions from '../texts/sessions.ts';
import type { Container } from './containers.ts';
import { Refusal } from './handler.ts';
import { follow } from './handlers/view.ts';
import { nextStep } from './indexing.ts';
import { FIELD_INDEXES, UNINDEXED_FIELDS } from './limits.ts';
import { type Node, parse } from './query.ts';
import type { DemoFile, DemoServer } from './server.ts';
import type { StoredFile } from './sessions.ts';

interface IndexedField {
  /** The names from the record to the field. */
  names: string[];
  state: IndexState;
  /** So many steps are done. */
  step: number;
  builtAt: number | null;
}

/** The indexed fields of one container. A session keeps them. */
export interface IndexedContainer {
  path: ContainerPath;
  fields: IndexedField[];
  /** The build that runs. An older one ends when it finds another here. */
  run: symbol | null;
}

const REASONS: Record<Exclude<IndexRefused, 'session'>, Text> = {
  small: indexes.fileIsSmall,
  inside: indexes.listInRecord,
};

const isSamePath = (a: ContainerPath, b: ContainerPath) => JSON.stringify(a) === JSON.stringify(b);

/** An index on `names` serves a test that reads `wanted`: that field, or something in it. */
const serves = (names: readonly string[], wanted: readonly string[]) =>
  names.length <= wanted.length && names.every((name, at) => wanted[at] === name);

/** The part of its container that an index takes: between 0.4% and 10%, always the same for a name. */
function weightOf(names: readonly string[]): number {
  let hash = 7;
  for (const char of names.join('.')) hash = (hash * 31 + (char.codePointAt(0) ?? 0)) % 997;
  return 0.004 + (hash / 997) * 0.096;
}

/** The names at the start of a path, up to a position in a list. */
function namesOf(steps: Extract<Node, { type: 'path' }>['steps']): string[] {
  const end = steps.findIndex((step) => typeof step !== 'string');
  return steps.slice(0, end < 0 ? steps.length : end) as string[];
}

/** The fields that a condition reads. `isWhole`: it looks at whole records too. */
export function fieldsOf(text: string): { fields: string[][]; isWhole: boolean } {
  const fields = new Map<string, string[]>();
  let isWhole = false;
  const readsSteps = (steps: Extract<Node, { type: 'path' }>['steps']) => {
    const names = namesOf(steps);
    if (names.length === 0) isWhole = true;
    else fields.set(pathText(names), names);
  };
  /** `isOfItem`: paths start at an item, so only `$record` leads to a field. */
  const visit = (node: Node, isOfItem: boolean): void => {
    const both = (child: Node) => visit(child, isOfItem);
    switch (node.type) {
      case 'or':
      case 'and':
        node.items.forEach(both);
        break;
      case 'not':
      case 'truthy':
      case 'group':
      case 'negate':
        both(node.item);
        break;
      case 'calculate':
        both(node.first);
        for (const { item } of node.others) both(item);
        break;
      case 'compare':
      case 'text':
        both(node.left);
        both(node.right);
        break;
      case 'in':
      case 'is':
        both(node.left);
        break;
      case 'call': {
        // What is behind the first argument of these speaks of an item of it.
        const isOverItems = ['any', 'all', 'count', 'sum'].includes(node.name);
        for (const [at, argument] of node.args.entries())
          visit(argument, isOfItem || (isOverItems && at > 0));
        break;
      }
      case 'path': {
        const { base, steps } = node;
        if (base === 'record' || (base === undefined && !isOfItem)) readsSteps(steps);
        else if (typeof base === 'object' && 'json' in base) both(base.json);
        break;
      }
      case 'search':
        if (!isOfItem) isWhole = true;
        break;
      case 'meta':
        if (node.name === 'raw') isWhole = true;
        break;
    }
  };
  visit(parse(text), false);
  return { fields: [...fields.values()], isWhole };
}

/** Reads the path of a field as the field list writes it. */
export function readField(text: string): string[] {
  let node: Node | null = null;
  try {
    node = parse(text);
  } catch {}
  if (node?.type === 'truthy') node = node.item;
  const names = node?.type === 'path' && !node.base ? namesOf(node.steps) : [];
  if (names.length === 0) throw new Refusal('index_refused', filters.expectedFieldPath);
  return names;
}

export class FieldIndexes {
  readonly #server: DemoServer;

  constructor(server: DemoServer) {
    this.#server = server;
  }

  /** The number of steps of a build. */
  get #steps(): number {
    return this.#server.indexing?.steps ?? 1;
  }

  // ------------------------------------------------------------ what is there

  /** What `index.list` answers. */
  list(file: DemoFile, path: ContainerPath): ContainerIndexes {
    this.#server.checkReached(file, path);
    const container = follow(file.root, path);
    const index = this.#server.index(file, path, container);
    const size = container.end - container.start;
    const isSaved = this.#server.sessions.isOpen && index.done;
    const bytes = isSaved ? this.#server.sessions.recordIndexBytes(size) : 0;
    const refused = this.#refusal(file, path, container);
    return {
      file: file.info.id,
      container: path,
      records: {
        state: index.done ? 'ready' : 'building',
        share: index.done ? 1 : index.bytes / size,
        bytes,
        builtAt: bytes > 0 ? this.#server.startedAt : null,
      },
      fields: this.#at(file, path)?.fields.map((field) => this.#infoOf(field, size)) ?? [],
      ...(refused && { refused }),
    };
  }

  #infoOf(field: IndexedField, size: number): FieldIndexInfo {
    const { names, state, step, builtAt } = field;
    const share = Math.min(1, step / this.#steps);
    const bytes = Math.round(size * weightOf(names) * share);
    return { path: pathText(names), state, share, bytes, builtAt };
  }

  /** What the indexes on fields of a file take. */
  bytesOf(file: StoredFile): number {
    const size = this.#server.sizeOf(file.path);
    let bytes = 0;
    for (const { path, fields } of file.indexed) {
      const root = path.length > 0 ? this.#server.rootOf(file.path) : null;
      const container = root && follow(root, path);
      const length = container ? container.end - container.start : size;
      for (const field of fields) bytes += this.#infoOf(field, length).bytes;
    }
    return bytes;
  }

  #at({ info }: DemoFile, path: ContainerPath): IndexedContainer | null {
    const indexed = this.#server.sessions.fileAt(info.path)?.indexed;
    return indexed?.find((container) => isSamePath(container.path, path)) ?? null;
  }

  /** Why no field can be indexed. The session comes last: it would not help a small file. */
  #refusal({ info }: DemoFile, path: ContainerPath, { start, end }: Container): IndexRefused | null {
    if (info.kind === 'jsonl' && path.length > 0) return 'inside';
    if (end - start < this.#server.indexableFrom) return 'small';
    return this.#server.sessions.isOpen ? null : 'session';
  }

  /** What indexes have to do with a filter and the stages above it. No text is blank. */
  forFilter(texts: readonly string[], file: DemoFile, path: ContainerPath, container: Container) {
    const all = texts.map(fieldsOf);
    // Each field once, those of the first stage first.
    const fields = all
      .flatMap(({ fields }) => fields)
      .filter((one, at, every) => every.findIndex((other) => pathText(other) === pathText(one)) === at);
    const isWhole = all.some(({ isWhole }) => isWhole);
    const known = this.#at(file, path)?.fields ?? [];
    const best = fields.map((wanted) =>
      Math.max(0, ...known.filter(({ names }) => serves(names, wanted)).map(({ step }) => step)),
    );
    // Without a session a field could still be indexed: in one that is made for it.
    const refusal = this.#refusal(file, path, container);
    const couldBe = (refusal === null || refusal === 'session') && known.length < FIELD_INDEXES;
    const unindexed = couldBe
      ? fields.filter((wanted) => !known.some(({ names }) => serves(names, wanted))).map(pathText)
      : [];
    return {
      unindexed: unindexed.slice(0, UNINDEXED_FIELDS),
      fromIndex: isWhole || best.length === 0 ? 0 : Math.min(1, Math.min(...best) / this.#steps),
    };
  }

  // -------------------------------------------------------------- the actions

  /** Notes the fields. The build begins with `build`, after the answer. */
  create(file: DemoFile, path: ContainerPath, texts: readonly string[]): void {
    this.#server.checkReached(file, path);
    const refusal = this.#refusal(file, path, follow(file.root, path));
    if (refusal === 'session') throw new Refusal('no_session', sessions.noneOpen);
    if (refusal) throw new Refusal('index_refused', REASONS[refusal]);
    const wanted = texts.map(readField);
    const known = this.#at(file, path);
    const isKnown = (names: string[]) => (field: IndexedField) => pathText(field.names) === pathText(names);
    const fields = [...(known?.fields ?? [])];
    for (const names of wanted) {
      if (!fields.some(isKnown(names))) fields.push({ names, state: 'building', step: 0, builtAt: null });
    }
    if (fields.length > FIELD_INDEXES) {
      throw new Refusal('index_refused', indexes.tooMany(FIELD_INDEXES));
    }
    for (const names of wanted) {
      const field = fields.find(isKnown(names));
      if (field && field.state !== 'ready') field.state = 'building';
    }
    if (known) known.fields = fields;
    else this.#server.sessions.fileAt(file.info.path)?.indexed.push({ path, fields, run: null });
  }

  stop(file: DemoFile, path: ContainerPath): void {
    for (const field of this.#at(file, path)?.fields ?? []) {
      if (field.state === 'building') field.state = 'stopped';
    }
  }

  /** Says whether any was there. */
  delete(file: DemoFile, path: ContainerPath, texts: readonly string[]): boolean {
    const known = this.#at(file, path);
    if (!known) return false;
    const before = known.fields.length;
    known.fields = known.fields.filter(({ names }) => !texts.includes(pathText(names)));
    return known.fields.length < before;
  }

  needSession(): void {
    if (!this.#server.sessions.isOpen) throw new Refusal('no_session', sessions.noneOpen);
  }

  /** All indexes on fields of a file begin again. */
  startAgain({ info }: DemoFile): void {
    for (const container of this.#server.sessions.fileAt(info.path)?.indexed ?? []) {
      container.run = null;
      for (const field of container.fields)
        Object.assign(field, { state: 'building', step: 0, builtAt: null });
    }
  }

  /** Goes on with everything that is to be built in the open files. */
  resume(): void {
    for (const { id } of this.#server.files) {
      const file = this.#server.file(id);
      for (const { path } of this.#server.sessions.fileAt(file.info.path)?.indexed ?? []) {
        void this.build(file, path);
      }
    }
  }

  /** Builds what a container has to build, step by step. Only one build of a container runs. */
  async build(file: DemoFile, path: ContainerPath): Promise<void> {
    const container = this.#at(file, path);
    if (!container) return;
    const run = Symbol('build');
    container.run = run;
    const building = () => container.fields.filter(({ state }) => state === 'building');
    const isCurrent = () =>
      container.run === run && this.#server.isOpen(file) && this.#at(file, path) === container;
    const { indexing } = this.#server;
    // The index of the records comes first.
    const records = this.#server.index(file, path, follow(file.root, path));
    while (building().length > 0 && !records.done) {
      await records.next(new AbortController().signal);
      if (!isCurrent()) return;
    }
    while (building().length > 0) {
      if (indexing) await nextStep(indexing);
      if (!isCurrent() || building().length === 0) return; // stopped meanwhile
      let hasEnded = false;
      for (const field of building()) {
        field.step += 1;
        if (field.step < this.#steps) continue;
        Object.assign(field, { state: 'ready', builtAt: Date.now() });
        hasEnded = true;
      }
      this.tell(file, path);
      if (hasEnded) this.#server.tellFiles();
    }
  }

  /** Sends `index.updated` to the tabs that have a view on the container. */
  tell(file: DemoFile, path: ContainerPath): void {
    for (const tab of this.#server.tabs) {
      const views = [...tab.views.values()];
      if (!views.some((view) => view.file === file && isSamePath(view.path, path))) continue;
      tab.send({ ev: 'index.updated', ...this.list(file, path) });
    }
  }
}
