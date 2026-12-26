// What the tab remembers about each open file: which container is shown, and for
// each container the place, the folds and the profile. No DOM, no requests.
import { type Editor, NOTHING_PENDING, type Pending } from './changes.ts';
import type { RequestError } from './client.ts';
import { FoldState, keyOf } from './folds.ts';
import { formatCount } from './format.ts';
import type {
  ContainerIndexes,
  ContainerPath,
  FileChanged,
  Highlight,
  OpenFile,
  ProfileGetAnswer,
  RecordId,
  Anchor as SavedAnchor,
  SessionPlace,
  SessionStage,
  Stage,
  StageId,
  ValuePath,
  ViewCount,
} from './protocol/index.ts';
import type { Left, Shown } from './stages.ts';
import type { Windows } from './windows.ts';

export type LineKind =
  | 'compact'
  | 'open'
  | 'close'
  | 'folded'
  | 'value'
  | 'lazy'
  | 'stub'
  | 'raw'
  | 'waiting'
  | 'more'
  | 'gone'
  | 'syntax-error'
  /** The JSON editor in place of a record, or as a new one. */
  | 'editor';

/**
 * A line of a record. `key` is `keyOf(path)`, with `#2`, `#3` … after it for a repeated member
 * name, `/` at the end for a closing bracket, and `+` at the end for a line of the kind `more`:
 * the last line of an outline that was cut.
 */
export interface LineRef {
  id: RecordId;
  key: string;
  path: ValuePath;
  kind: LineKind;
}

/** The place on screen. `line` counts the lines of the record from 0. */
export interface Anchor {
  id: RecordId;
  line: number;
  px: number;
}

export interface Crumb {
  label: string;
  path: ContainerPath;
}

/** The condition of the view on screen: the text of the bar, and the stage below which it is. */
export interface AppliedFilter {
  /** What was applied in the bar, trimmed. Empty: only the stage counts. */
  readonly text: string;
  readonly highlights: readonly Highlight[];
  /** Fields that it reads and that could be indexed, but are not. */
  readonly unindexed: readonly string[];
}

/**
 * Why the newest text was not applied. `start` and `end` are positions in that text,
 * and are left out when the reason is about no place in it.
 */
export interface Refused {
  readonly message: string;
  readonly start?: number;
  readonly end?: number;
}

/** One container of one file, as this tab sees it. It lives as long as the file is open. */
export interface Place {
  readonly file: FileTab;
  readonly path: ContainerPath;
  /** From the file to this container; the last one is this. */
  readonly crumbs: readonly Crumb[];
  /** The records that the index of the container has found so far. */
  readonly found: number;
  /** `null` while the view is being opened, or when that failed. */
  windows: Windows | null;
  failed: RequestError | null;
  /** `null`: at the start. */
  anchor: Anchor | null;
  /** The fraction of `anchor`, for when its record is gone. */
  fraction: number;
  current: LineRef | null;
  readonly folds: FoldState;
  /** `null` until the sample is read. */
  profile: ProfileGetAnswer | null;
  /** The indexes of the container. `null` until they are known. */
  readonly indexes: ContainerIndexes | null;
  /** `null`: all records of the container are shown. */
  readonly filter: AppliedFilter | null;
  /** The tree of the container. Empty: there is none, or it is not known yet. */
  readonly stages: readonly Stage[];
  /** The stage on the screen. `null`: the top. */
  readonly stage: Shown;
  /** The stage whose filter stands in the bar. It is `stage` then. */
  readonly editing: StageId | null;
  /** What stands in the input. It stays with the container, as the anchor does. */
  readonly draft: string;
  /** What stands in the query field of the export. It stays with the container. */
  readonly queryDraft: string;
  /** The query of the last export of this container; `null`: none. */
  readonly query: string | null;
  /** The trimmed draft is not the applied filter. */
  readonly isDraft: boolean;
  /** The text of the filter of the view that is being opened; `null` while none is. */
  readonly applying: string | null;
  /** Set by a refused `Enter`; `null` again as soon as the draft changes. */
  readonly refused: Refused | null;
  /** The newest count of the view. `null` without a filter and before the first one. */
  readonly count: ViewCount | null;
  /** The JSON editor that is open here. */
  readonly editor: Editor | null;
  /** The pass ended with a fault. */
  readonly isBroken: boolean;
  /** The part of the container that is indexed, 0 to 1. `null` while its size is not known. */
  readonly indexed: number | null;
}

export interface FileTab {
  readonly info: OpenFile;
  /** From 0 to 1, of the file itself. */
  readonly indexed: number;
  /** The records found so far; the final number when `indexed` is 1. */
  readonly found: number;
  readonly pending: Pending;
  /** Another program goes on writing to the file as it was before the last save. */
  readonly isLate: boolean;
  /** What happened on disk and was not answered by a reload. */
  readonly disk: FileChanged | null;
  readonly place: Place;
  /** The containers that were looked at, the one on screen last. */
  readonly places: readonly Place[];
}

/** `Place`, with what only the session needs. */
export class TabPlace implements Place {
  readonly file: TabFile;
  readonly path: ContainerPath;
  readonly folds = new FoldState();
  windows: Windows | null = null;
  failed: RequestError | null = null;
  anchor: Anchor | null = null;
  fraction = 0;
  current: LineRef | null = null;
  profile: ProfileGetAnswer | null = null;
  indexes: ContainerIndexes | null = null;
  found = 0;
  filter: AppliedFilter | null = null;
  stages: readonly Stage[] = [];
  stage: Shown = null;
  editing: StageId | null = null;
  /**
   * The stages as the session told them, when a message had no room for their filters: only where
   * each was left. The tree is asked for before the first view is opened. `null`: it is `stages`.
   */
  outline: readonly SessionStage[] | null = null;
  /** That its stage is gone, until somebody looks at the place. */
  untold: string | null = null;
  /** The view that is wanted, when the index of the file had not come to this list. */
  waiting: { readonly text: string; readonly stage: Shown } | null = null;
  /** It was asked for again when the index had come to it. Only the end can bring news then. */
  wasReached = false;
  /** The server was asked for the tree. It ends with the view: from then on it can be another one. */
  areStagesKnown = false;
  /** Counts the changes that this tab has made to the tree, so that they are saved. */
  stageChanges = 0;
  /** Where each stage, and the top, was left. That of the stage on the screen is old. */
  readonly left = new Map<Shown, Left>();
  /** The records of stages that were counted to the end. */
  readonly stageCounts = new Map<StageId, number>();
  draft = '';
  queryDraft = '';
  query: string | null = null;
  refused: Refused | null = null;
  count: ViewCount | null = null;
  editor: Editor | null = null;
  isBroken = false;
  /** Of a container inside the file. */
  #indexed: number | null = null;
  /** Stops the count of the view. */
  stopCount: () => void = () => {};
  /**
   * The view that is being opened, the text of its filter, and its stage. An answer to an
   * older request is dropped.
   */
  opening: { readonly text: string; readonly stage: Shown } | null = null;
  /** The newest request for the profile. */
  profileRequest: symbol | null = null;
  /** The newest request for the indexes. */
  indexesRequest: symbol | null = null;

  constructor(file: TabFile, path: ContainerPath, depth: number) {
    this.file = file;
    this.path = path;
    this.folds.depth = depth;
  }

  get crumbs(): Crumb[] {
    const crumbs: Crumb[] = [{ label: this.file.info.name, path: [] }];
    for (let length = 1; length <= this.path.length; length++) {
      const path = this.path.slice(0, length);
      crumbs.push({ label: this.file.labelOf(path), path });
    }
    return crumbs;
  }

  get applying(): string | null {
    return this.opening?.text ?? null;
  }

  get isDraft(): boolean {
    return this.draft.trim() !== (this.filter?.text ?? '');
  }

  get indexed(): number | null {
    return this.path.length > 0 ? this.#indexed : this.file.indexed;
  }

  /** How far a container inside the file is indexed. `size` is not known before its end was found. */
  progress(bytes: number, records: number, done: boolean, size?: number): void {
    this.found = records;
    if (done || size === 0) this.#indexed = 1;
    else this.#indexed = size === undefined ? null : Math.min(1, bytes / size);
  }

  /** Puts a view in the place of the one before it. */
  takeView(windows: Windows, stopCount: () => void): void {
    this.windows?.close();
    this.windows = windows;
    this.stopCount = stopCount;
    this.#forgetCount();
  }

  #forgetCount(): void {
    this.count = null;
    this.isBroken = false;
  }

  /** Goes to another stage. The view that shows it is there already. */
  goTo(stage: Shown): void {
    this.left.set(this.stage, { anchor: this.anchor, fraction: this.fraction });
    const { anchor, fraction } = this.left.get(stage) ?? { anchor: null, fraction: 0 };
    Object.assign(this, { stage, anchor, fraction, editing: null, current: null, draft: '', refused: null });
  }

  /**
   * The file was saved. `anchors` has an entry for each view that was open: the records have
   * other ids now. What nobody has translated keeps its share of the bytes.
   */
  moveTo(_anchors: readonly SavedAnchor[]): void {
    this.anchor = null;
    this.current = null;
    for (const [stage, { fraction }] of this.left) this.left.set(stage, { anchor: null, fraction });
  }

  /** Lets go of the view. The place itself stays, with its filter. */
  dropView(): void {
    this.windows?.close();
    this.windows = null;
    this.opening = null;
    this.stopCount = () => {};
    this.#forgetCount();
    // The index of a container inside the file goes with its views: after a
    // reload it starts anew. That of the file itself is told to all tabs.
    if (this.path.length === 0) return;
    this.found = 0;
    this.#indexed = null;
  }
}

/** `FileTab`, with what only the session needs. */
export class TabFile implements FileTab {
  info: OpenFile;
  indexed = 0;
  found = 0;
  pending: Pending = NOTHING_PENDING;
  isLate = false;
  disk: FileChanged | null = null;
  /** The user has moved what this file shows. */
  isMoved = false;
  /** It was opened or moved in this tab, so no session may move it. */
  isOwn = false;
  /** What a session has brought back, as JSON text. */
  restored = '[]';
  #place: TabPlace;
  readonly #places = new Map<string, TabPlace>();
  readonly #labels = new Map<string, string>();

  /** @param depth  how deep records open at first */
  constructor(info: OpenFile, depth: number) {
    this.info = info;
    this.#place = this.placeAt([], depth);
    this.#takeRecords(info.records);
  }

  get place(): TabPlace {
    return this.#place;
  }

  /** It is the last one of `places` from now on. */
  set place(place: TabPlace) {
    this.#place = place;
    const key = keyOf(place.path);
    this.#places.delete(key);
    this.#places.set(key, place);
  }

  get places(): TabPlace[] {
    return [...this.#places.values()];
  }

  knownPlace(path: ContainerPath): TabPlace | null {
    return this.#places.get(keyOf(path)) ?? null;
  }

  placeAt(path: ContainerPath, depth: number): TabPlace {
    let place = this.knownPlace(path);
    if (!place) {
      place = new TabPlace(this, path, depth);
      this.#places.set(keyOf(path), place);
    }
    return place;
  }

  forget(place: TabPlace): void {
    place.dropView();
    this.#places.delete(keyOf(place.path));
  }

  // ------------------------------------------------------------- breadcrumb

  setLabel(path: ContainerPath, label: string): void {
    this.#labels.set(keyOf(path), label);
  }

  hasLabel(path: ContainerPath): boolean {
    return this.#labels.has(keyOf(path));
  }

  /** A member has its name, a record of a list its number, counted from 1. */
  labelOf(path: ContainerPath): string {
    const known = this.#labels.get(keyOf(path));
    if (known !== undefined) return known;
    const step = path.at(-1);
    if (typeof step === 'number') return `record ${formatCount(step + 1)}`;
    // The first step is an id. It means nothing to the user.
    return path.length > 1 && step !== undefined ? step : 'record';
  }

  // ------------------------------------------------------------------ facts

  /** Takes the facts that the server sent. Says whether anything is new. */
  take(info: OpenFile, depth: number): boolean {
    const before = this.info;
    if (JSON.stringify(info) === JSON.stringify(before)) return false;
    this.info = info;
    // Reopened as the other kind: no container of before is there any more.
    if (info.kind !== before.kind) this.#startAgain(depth);
    if (info.records !== before.records || info.kind !== before.kind) this.#takeRecords(info.records);
    return true;
  }

  /** How far the file itself is indexed. */
  progress(bytes: number, records: number, done: boolean): void {
    this.found = records;
    this.indexed = done || this.info.size === 0 ? 1 : Math.min(1, bytes / this.info.size);
    const root = this.knownPlace([]);
    if (root) root.found = records;
  }

  #takeRecords(records: number | null): void {
    if (records === null) this.progress(0, 0, false);
    else this.progress(this.info.size, records, true);
  }

  /**
   * Puts the places of a session in the place of those that are here, without a view.
   * `false`: these are here already.
   */
  restore(places: readonly SessionPlace[], depth: number): boolean {
    const restored = JSON.stringify(places);
    if (restored === this.restored) return false;
    this.restored = restored;
    this.#startAgain(depth);
    // The newest one comes last, and the file shows it.
    for (const { container, filter, query, anchor, fraction, stages = [], stage } of places.toReversed()) {
      const place = this.placeAt(container, depth);
      this.place = place;
      place.outline = stages.some(({ text }) => text === '') ? stages : null;
      place.stages = place.outline ? [] : stages.map(({ anchor: _, fraction: __, ...one }) => one);
      // Anybody can have written the state: a stage that is not there is none.
      place.stage = stages.find(({ id }) => id === stage)?.id ?? null;
      for (const one of stages) {
        place.left.set(one.id, { anchor: one.anchor ?? null, fraction: one.fraction });
      }
      const isFiltered = Boolean(filter) || place.stage !== null;
      place.filter = isFiltered ? { text: filter ?? '', highlights: [], unindexed: [] } : null;
      place.draft = filter ?? '';
      place.query = query ?? null;
      place.anchor = anchor ? { ...anchor } : null;
      place.fraction = fraction;
    }
    return true;
  }

  #startAgain(depth: number): void {
    for (const place of this.places) this.forget(place);
    this.#labels.clear();
    this.place = this.placeAt([], depth);
  }
}
