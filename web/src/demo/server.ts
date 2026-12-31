// The demo server: it answers the requests of design spec, section 12, from the
// sample files. It holds the open files, the tabs and their views, and passes
// each request to the handler of its `op`.
//
// To answer one more request, add a file to `handlers/` whose default export is
// a `Handlers` object. It is found by itself. See `handler.ts`.
import type {
  ContainerPath,
  ErrorReport,
  FileChange,
  FileId,
  FileKind,
  OpenFile,
  Prefs,
  RecordId,
  RequestMessage,
  ServerEvent,
  ShowsFile,
  ViewId,
  ViewSpec,
} from '../protocol/index.ts';
import * as demo from '../texts/demo.ts';
import * as files from '../texts/files.ts';
import * as terminal from '../texts/terminal.ts';
import type { Op, ServerMessage } from '../transport.ts';
import { type Container, layOut } from './containers.ts';
import { SAMPLE_FILES, type SampleFile } from './data.ts';
import type { Condition } from './evaluate.ts';
import { FieldIndexes } from './fieldindexes.ts';
import { type Call, type Handler, type Handlers, Refusal, TAB_CLOSED } from './handler.ts';
import { Index, type IndexingOptions } from './indexing.ts';
import { DRAW_CHECK_BYTES, FIELD_INDEX_BYTES, PENDING_BYTES } from './limits.ts';
import { gone } from './overlay.ts';
import { type Count, type Filtering, type Kept, Pace } from './passes.ts';
import { DemoPending } from './pending.ts';
import type { SaveStep, SavingOptions } from './saving.ts';
import { DEMO_SESSIONS, type DemoSession, DemoSessions } from './sessions.ts';
import { faultIn } from './shapes.ts';
import { DemoStages } from './stages.ts';

export { Stepper } from './passes.ts';
export type { DemoSession } from './sessions.ts';

const handlers = collect(import.meta.glob<Handlers>('./handlers/*.ts', { eager: true, import: 'default' }));

function collect(files: Record<string, Handlers>): Map<string, Handler<Op>> {
  const found = new Map<string, Handler<Op>>();
  for (const [file, group] of Object.entries(files)) {
    for (const [op, handler] of Object.entries(group)) {
      if (found.has(op)) throw new Error(`${file}: there is already a handler for ${op}`);
      // The key ties the handler to its fields; a map cannot say that.
      found.set(op, handler as Handler<Op>);
    }
  }
  return found;
}

/** An open file. */
export interface DemoFile {
  /** What the page is told about it. */
  info: OpenFile;
  root: Container;
  /** The number of the latest change state. */
  rev: number;
  /** A save runs. */
  saving: { stop(): void } | null;
  /** What another program has done to it since it was opened. */
  onDisk: FileChange | null;
  /** It was indexed before: since a save or a rebuild its index goes from the start once more. */
  isAgain: boolean;
}

/** An open view. It belongs to one tab. */
export interface DemoView {
  id: ViewId;
  file: DemoFile;
  path: ContainerPath;
  container: Container;
  /** The `id` of the `view.open`: `cancel` names it to stop the count. */
  openedBy: number;
  /** `null`: all records are shown. */
  filter: Condition | null;
  spec: ViewSpec | null;
  count: Count | null;
  /** What it lists although it does not match. `null`: it has no filter. */
  kept: Kept | null;
  /** From the last `view.hint`: what a save translates. */
  hint: { anchor: RecordId | null; keep: readonly RecordId[] };
}

/** A file after a save. */
export interface SavedFile {
  name: string;
  kind: FileKind;
  size: number;
  mtime: number;
  root: Container;
}

export interface DemoOptions {
  /** The files that can be opened. The four sample files, if absent. */
  samples?: readonly SampleFile[];
  /**
   * How long a request waits before it is worked on, in milliseconds. With
   * different times, answers come in another order than their requests.
   */
  delay?: (message: RequestMessage) => number;
  /**
   * Files and fields are indexed in this many steps, `every` milliseconds apart; with
   * `step` they go on when the test calls it. Absent: at once.
   */
  indexing?: IndexingOptions;
  /**
   * Passes test so many records at a time, `every` milliseconds apart; with `step`
   * they go on when the test calls it. Absent: a filter is counted at once.
   */
  filtering?: Filtering;
  /** The sessions that are there. The three of the UI reference, if absent. */
  sessions?: readonly DemoSession[];
  /** The smallest container whose fields can be indexed, in bytes. That of the product, if absent. */
  indexableFrom?: number;
  /** An export runs, so that leaving a session answers `busy`. */
  exporting?: boolean;
  /** Most bytes that the pending changes of all files take together. Those of the product, if absent. */
  pendingBytes?: number;
  /** A save writes in this many steps, `every` milliseconds apart, or when the test calls `step`. Absent: at once. */
  saving?: SavingOptions;
  /** After a save a document is indexed again: as `indexing` says, or in these steps. */
  savedIndexing?: IndexingOptions;
  /** The next save fails in this step. Can be set again: `DemoServer.failSaveAt`. */
  failSaveAt?: SaveStep;
  /** Asked at the start of a preview: resolves when it must answer with what it has. After 2 seconds, if absent. */
  previewEnds?: () => Promise<void>;
}

/** So long a preview looks for records, in milliseconds. */
const PREVIEW_MS = 2_000;

export class DemoServer {
  /** A random name for this run. */
  readonly run = crypto.randomUUID();
  readonly tabs = new Set<DemoTab>();
  readonly samples: readonly SampleFile[];
  readonly delay: (message: RequestMessage) => number;
  /** How fast filters are tested. */
  readonly pace: Pace;
  readonly previewEnds: () => Promise<void>;
  readonly indexing: IndexingOptions | undefined;
  readonly savedIndexing: IndexingOptions | undefined;
  readonly indexableFrom: number;
  readonly pendingBytes: number;
  readonly saves: SavingOptions | undefined;
  failSaveAt: SaveStep | null;
  /** What it says of the system on which it runs. */
  showsFile: ShowsFile | undefined = 'finder';
  /** What was saved, by its path: it is in the place of the sample. */
  readonly saved = new Map<string, SavedFile>();
  readonly startedAt = Date.now();
  /** Those of the user. While a session is open, the histories are its own. */
  readonly prefs: Prefs = {
    ...{ theme: null, wrap: false, colours: true, depth: 2, filterView: 'tree' },
    history: [],
    queries: [],
  };
  readonly sessions: DemoSessions;
  readonly fields = new FieldIndexes(this);
  readonly stages = new DemoStages(this);
  readonly pending = new DemoPending(this);
  readonly #indexes = new WeakMap<Container, Index>();
  readonly #layouts = new Map<string, ReturnType<typeof layOut>>();
  /** See `rewrite`. */
  readonly #written = new Map<FileId, ReturnType<typeof layOut>>();
  readonly #files = new Map<FileId, DemoFile>();
  #lastFile = 0;
  #lastView = 0;

  /** Starts with a session that is `open`, or else with all its files, as if they stood on the command line. */
  constructor(options: DemoOptions = {}) {
    this.delay = options.delay ?? (() => 0);
    this.samples = options.samples ?? SAMPLE_FILES;
    this.indexing = options.indexing;
    this.savedIndexing = options.savedIndexing ?? options.indexing;
    this.indexableFrom = options.indexableFrom ?? FIELD_INDEX_BYTES;
    this.pendingBytes = options.pendingBytes ?? PENDING_BYTES;
    this.saves = options.saving;
    this.failSaveAt = options.failSaveAt ?? null;
    this.pace = new Pace(options.filtering);
    this.previewEnds =
      options.previewEnds ?? (() => new Promise((resolve) => setTimeout(resolve, PREVIEW_MS)));
    const { sessions = DEMO_SESSIONS, exporting = false } = options;
    this.sessions = new DemoSessions(this, sessions, exporting);
    const opened = sessions.find(({ state }) => state === 'open');
    if (opened) this.sessions.openByName(opened.name);
    else for (const { dir, name } of this.samples) this.openFile(dir + name);
  }

  /** The open files, in the order they were opened. */
  get files(): OpenFile[] {
    return [...this.#files.values()].map((file) => this.infoOf(file));
  }

  /** What the page is told about a file. */
  infoOf(file: DemoFile): OpenFile {
    const { info } = file;
    const stored = this.sessions.fileAt(info.path);
    const indexes = stored ? this.fields.bytesOf(stored) : 0;
    return { ...info, pending: this.pending.count(file), ...(indexes > 0 && { indexes }) };
  }

  has(id: FileId): boolean {
    return this.#files.has(id);
  }

  isOpen(file: DemoFile): boolean {
    return this.#files.get(file.info.id) === file;
  }

  hasFile(id: FileId): boolean {
    return this.#files.has(id);
  }

  /** Tells every tab about the open files. */
  tellFiles(): void {
    this.sendToAll({ ev: 'files.updated', files: this.files });
  }

  /** The container of a sample itself, also when it is not open. `null`: it is no sample. */
  rootOf(path: string): Container | null {
    return this.#laidOut(path)?.root ?? null;
  }

  /** The size of a sample in bytes. 0 for any other file. */
  sizeOf(path: string): number {
    return this.#laidOut(path)?.size ?? 0;
  }

  #laidOut(path: string): ReturnType<typeof layOut> | null {
    const known = this.saved.get(path) ?? this.#layouts.get(path);
    if (known) return known;
    const sample = this.samples.find(({ dir, name }) => dir + name === path);
    if (!sample) return null;
    const layout = layOut(sample);
    this.#layouts.set(path, layout);
    return layout;
  }

  /** An open file by its id. */
  file(id: FileId): DemoFile {
    const file = this.#files.get(id);
    if (!file) throw new Refusal('not_open', files.fileNotOpen);
    return file;
  }

  /** Opens a sample file, or one that was saved, that is not open yet. */
  openFile(path: string): DemoFile {
    const saved = this.saved.get(path);
    const sample = this.samples.find(({ dir, name }) => dir + name === path);
    const found = saved ?? sample;
    if (!found) throw new Refusal('not_found', files.notFound(path));
    const { size, root } = saved ?? layOut(sample as SampleFile);
    this.#lastFile += 1;
    const { name, kind } = found;
    const records = this.indexing ? null : root.count;
    const file: DemoFile = {
      info: { id: this.#lastFile, path, name, kind, holds: root.kind, size, pending: 0, records },
      root,
      ...{ rev: 0, saving: null, onDisk: null, isAgain: false },
    };
    this.#files.set(file.info.id, file);
    this.index(file, [], root);
    return file;
  }

  /** The index of a container. The first call starts it. */
  index(file: DemoFile, path: ContainerPath, container: Container, steps = this.indexing): Index {
    let index = this.#indexes.get(container);
    if (!index) {
      const isFile = container === file.root;
      // What is small is indexed before anybody could see it.
      // The end of a container inside the file is known when the file is read that far.
      const isEndKnown = () => isFile || this.index(file, [], file.root).reached >= container.end;
      const inSteps = isFile || container.end - container.start > DRAW_CHECK_BYTES;
      index = new Index(container, inSteps ? steps : undefined, ({ bytes, records, done }) => {
        if (isFile && container !== file.root) return; // it was saved meanwhile
        if (isFile && done) file.info = { ...file.info, records };
        for (const tab of this.tabs) {
          if (!isFile && ![...tab.views.values()].some((view) => view.container === container)) continue;
          tab.send({
            ...{ ev: 'index.progress', file: file.info.id, container: path, bytes, records, done },
            ...(isEndKnown() && { size: container.end - container.start }),
          });
        }
      });
      this.#indexes.set(container, index);
    }
    return index;
  }

  /**
   * Throws a `Refusal` for a container in a record of a document that the index has not come to.
   * The lines of a file are found without it. The program does so at the first time, too; there
   * the demo gives what it knows.
   */
  checkReached({ info, root, isAgain }: DemoFile, [id]: ContainerPath): void {
    const index = isAgain && info.kind === 'json' ? this.#indexes.get(root) : undefined;
    if (id !== undefined && index && !index.done && Number(id) >= index.reached) throw gone();
  }

  /** Closes a file and every view on it, in all tabs. */
  closeFile(id: FileId): void {
    const file = this.file(id);
    this.#files.delete(id);
    this.index(file, [], file.root).stop();
    this.closeViews(file);
    this.stages.forget(id);
    this.pending.forget(id);
  }

  /** Indexes the records of a file anew. Its views and its pending changes are gone. */
  readAgain(file: DemoFile): void {
    Object.assign(file, { onDisk: null, isAgain: true });
    this.closeViews(file);
    this.pending.forget(file.info.id);
    this.index(file, [], file.root).stop();
    this.#indexes.delete(file.root);
    file.info = { ...file.info, records: this.indexing ? null : file.root.count };
    this.index(file, [], file.root);
  }

  /**
   * A file was saved, under another name when there is a `path`: this is what it holds now.
   * `follow` says where a container is.
   */
  takeSaved(
    file: DemoFile,
    root: Container,
    path: string | null,
    follow: (container: ContainerPath) => ContainerPath | null,
  ): void {
    const { info } = file;
    const size = info.size + root.end - file.root.end;
    const place = path ?? info.path;
    const name = place.slice(place.lastIndexOf('/') + 1);
    this.closeViews(file);
    this.sessions.followSave(info.path, place, follow);
    this.stages.followSave(info.id, follow);
    this.saved.set(place, { name, kind: info.kind, size, root, mtime: Date.now() });
    Object.assign(file, { root, onDisk: null, isAgain: true });
    // The lines were counted while they were written. A document is indexed again.
    if (info.kind === 'jsonl') this.#indexes.set(root, new Index(root));
    const records = this.index(file, [], root, this.savedIndexing).done ? root.count : null;
    file.info = { ...info, path: place, name, size, records };
    this.pending.forget(info.id);
  }

  /** For a test: another program has changed an open file. */
  changeOnDisk(id: FileId, what: FileChange = 'changed'): void {
    const file = this.file(id);
    file.onDisk = what;
    this.sendToAll({ ev: 'file.changed', file: id, what, canSaveAs: what !== 'changed' });
  }

  /** For a test: another program has written this into an open file. The next reload reads it. */
  rewrite(id: FileId, sample: SampleFile): void {
    this.#written.set(id, layOut(sample));
    this.changeOnDisk(id);
  }

  /** What another program has written is in the file now: its records begin elsewhere. */
  takeWritten(file: DemoFile): void {
    const { info } = file;
    const written = this.#written.get(info.id);
    if (!written) return;
    this.#written.delete(info.id);
    const { root, size } = written;
    this.saved.set(info.path, { name: info.name, kind: info.kind, size, root, mtime: Date.now() });
    this.stages.followSave(info.id, (container) => (container.length === 0 ? container : null));
    Object.assign(file, { root, isAgain: true });
    file.info = { ...info, holds: root.kind, size, records: null, moved: (info.moved ?? 0) + 1 };
    file.info.records = this.index(file, [], root).done ? root.count : null;
  }

  closeViews(file: DemoFile): void {
    for (const tab of this.tabs) {
      for (const view of tab.views.values()) if (view.file === file) tab.views.delete(view.id);
    }
  }

  /** A number for a new view. No number is used twice. */
  nextViewId(): ViewId {
    this.#lastView += 1;
    return this.#lastView;
  }

  sendToAll(event: ServerEvent): void {
    for (const tab of this.tabs) tab.send(event);
  }
}

/** Of these only the newest one of a tab matters: it ends the older ones. */
const REPLACED = ['analyze', 'query.analyze', 'export.preview', 'bulk.preview'] as const;
/**
 * What a request replaces of its tab. The check of a filter, which asks for the tree, and the
 * list below one of its boxes do not end each other. `null`: nothing.
 */
function laneOf(message: RequestMessage): string | null {
  if (!(REPLACED as readonly string[]).includes(message.op)) return null;
  return message.op === 'analyze' && message.tree ? 'analyze-tree' : message.op;
}

/** The server's side of one connection. */
export class DemoTab {
  readonly views = new Map<ViewId, DemoView>();
  readonly #server: DemoServer;
  readonly #deliver: (text: string) => void;
  readonly #running = new Map<number, { op: string; lane: string | null; stop: AbortController }>();

  /** @param deliver takes each message to the page, as JSON text */
  constructor(server: DemoServer, deliver: (text: string) => void) {
    this.#server = server;
    this.#deliver = deliver;
    server.tabs.add(this);
  }

  /** An open view of this tab by its id. */
  view(id: ViewId): DemoView {
    const view = this.views.get(id);
    if (!view) throw new Refusal('not_open', files.listNotOpen);
    return view;
  }

  /** Takes a message of the page. Its answer comes in a later turn of the event loop. */
  receive(text: string): void {
    const { request: message, error } = readRequest(text);
    if (!message) {
      setTimeout(() => this.send({ ev: 'error', ...error }));
      return;
    }
    const lane = laneOf(message);
    if (lane) for (const other of this.#running.values()) if (other.lane === lane) other.stop.abort();
    const stop = new AbortController();
    this.#running.set(message.id, { op: message.op, lane, stop });
    void this.#work(message, stop.signal).finally(() => this.#running.delete(message.id));
  }

  /** Stops a request that is still worked on: it ends with the error `cancelled`. */
  stop(id: number, ops: readonly Op[]): void {
    const request = this.#running.get(id);
    if (request && (ops as readonly string[]).includes(request.op)) request.stop.abort();
  }

  send(message: ServerMessage): void {
    if (this.#server.tabs.has(this)) this.#deliver(JSON.stringify(message));
  }

  close(): void {
    this.#server.tabs.delete(this);
    for (const { stop } of this.#running.values()) stop.abort(TAB_CLOSED);
  }

  async #work(message: RequestMessage, signal: AbortSignal): Promise<void> {
    const { id, op, ...fields } = message;
    const stopped = new Promise<never>((_, reject) => {
      signal.addEventListener('abort', () => reject(new Refusal('cancelled', files.stopped)));
    });
    stopped.catch(() => {}); // a stop may come when nobody waits any more
    const later: (() => void | Promise<void>)[] = [];
    const call: Call = {
      id,
      server: this.#server,
      tab: this,
      signal,
      send: (event) => {
        if (!signal.aborted) this.send(event);
      },
      afterAnswer: (work) => later.push(work),
    };
    try {
      await Promise.race([
        new Promise((resolve) => setTimeout(resolve, this.#server.delay(message))),
        stopped,
      ]);
      const handler = handlers.get(op);
      if (!handler) throw new Refusal('internal', terminal.notYet);
      const answer = await Promise.race([handler(fields as Parameters<typeof handler>[0], call), stopped]);
      this.send({ ...answer, re: id });
      for (const work of later) await Promise.race([work(), stopped]);
    } catch (error) {
      this.send({ ev: 'error', re: id, ...report(error, op) });
    }
  }
}

function report(error: unknown, op: string): ErrorReport {
  if (error instanceof Refusal) {
    const { code, message, span, link } = error;
    return { code, message, ...(span && { span }), ...(link !== undefined && { link }) };
  }
  return { code: 'internal', message: demo.failedOn(String(error), op) };
}

type Envelope = { request: RequestMessage; error?: never } | { request?: never; error: ErrorReport };

/** Reads the envelope of a request. The handler reads its fields. */
function readRequest(text: string): Envelope {
  /** `reason` is that of a library, as in the program. */
  const refuse = (reason: string, re?: number): Envelope => ({
    error: {
      ...(re !== undefined && { re }),
      code: 'bad_request',
      message: terminal.messageUnreadable(reason),
    },
  });
  let message: unknown;
  try {
    message = JSON.parse(text);
  } catch (error) {
    return refuse((error as Error).message);
  }
  const { id, op } = (message ?? {}) as { id?: unknown; op?: unknown };
  if (typeof id !== 'number') return refuse('missing field `id`'); // not a text: as the library of the program says it
  if (typeof op !== 'string') return refuse('missing field `op`', id); // not a text: as the library of the program says it
  const fault = faultIn(message as RequestMessage);
  return fault === null ? { request: message as RequestMessage } : refuse(fault, id);
}
