// What the tab remembers about each open file: which container is shown, and for
// each container the place, the folds and the profile. No DOM, no requests.
import { type Editor, NOTHING_PENDING, type Pending } from './changes.ts';
import type { RequestError } from './client.ts';
import type { FilterDraft } from './filterdraft.ts';
import { FoldState, keyOf } from './folds.ts';
import type {
  ContainerIndexes,
  ContainerPath,
  FileChanged,
  FileId,
  Highlight,
  OpenFile,
  ProfileGetAnswer,
  RecordId,
  Anchor as SavedAnchor,
  SearchIn,
  SessionPlace,
  StageId,
  ValuePath,
  ViewCount,
} from './protocol/index.ts';
import { InScope, Scope } from './scope.ts';
import type { Text } from './text.ts';
import * as records from './texts/records.ts';
import { NOTHING, type Wanted } from './wanted.ts';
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
  /** Of which file, when several are in view. Without it, it is the one of `Session.place`. */
  file?: FileId;
  key: string;
  path: ValuePath;
  kind: LineKind;
  /** The change state in which the user has seen it, when that was noted: see `Windows.seenRev`. */
  rev?: number;
  /** Which of the members with the last name of a path was meant, from 1, when there can be several. */
  nth?: number;
}

/** Its file as the last argument of a call, when it has one. */
export const inFile = ({ file }: Pick<LineRef, 'file'>): [file?: FileId] =>
  file === undefined ? [] : [file];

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

/** What narrows the view on screen: the filter and the search. */
export interface AppliedFilter {
  /** What was applied in the bar, trimmed. Empty: only the search counts. */
  readonly text: string;
  /** The search, as it was typed. Absent: none. */
  readonly search?: string;
  /** The one field that the search looks in. Absent: everywhere. */
  readonly searchIn?: SearchIn;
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
  /** What stands in the search field. It is applied 300 ms after the last key. */
  readonly search: string;
  /** The one field that the search looks in, also while no text is there. `null`: everywhere. */
  readonly searchIn: SearchIn | null;
  /** The draft of the filter popup. Made when it is opened for the first time. */
  readonly filterDraft: FilterDraft | null;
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

/** Whether the records are the members of one object. Known at once of a whole file, else when the view is open. */
export function isObject(place: Place | null): boolean {
  const { holds } = place?.path.length === 0 ? place.file.info : {};
  return (place?.windows?.view.kind ?? holds) === 'object';
}

export interface FileTab {
  readonly info: OpenFile;
  /** From 0 to 1, of the file itself. */
  readonly indexed: number;
  /** The records found so far; the final number when `indexed` is 1. */
  readonly found: number;
  readonly pending: Pending;
  /**
   * Another program goes on writing to the file as it was before the last save: its name then, which
   * is another one after Save as.
   */
  readonly late: string | null;
  /** How often it was saved, or read again, while this tab had it open. */
  readonly readings: number;
  /** What happened on disk and was not answered by a reload. */
  readonly disk: FileChanged | null;
  readonly place: Place;
  /** The containers that were looked at, the one on screen last. */
  readonly places: readonly Place[];
}

/** What was done by hand to the folds of one record. */
interface ByHand {
  isAll: boolean;
  readonly nodes: Map<string, { path: ValuePath; isOpen: boolean }>;
  readonly full: Map<string, ValuePath>;
}

/** Folds that can follow their records when a save gives them other ids. */
class Folds extends FoldState {
  /** The record that was touched last stands at the end. */
  readonly #byHand = new Map<RecordId, ByHand>();

  /** The newest first. */
  get ids(): RecordId[] {
    return [...this.#byHand.keys()].reverse();
  }

  #touch(id: RecordId): ByHand {
    const own = this.#byHand.get(id) ?? { isAll: false, nodes: new Map(), full: new Map() };
    this.#byHand.delete(id);
    this.#byHand.set(id, own);
    return own;
  }

  override setOpen(id: RecordId, path: ValuePath, isOpen: boolean): void {
    super.setOpen(id, path, isOpen);
    this.#touch(id).nodes.set(keyOf(path), { path, isOpen });
  }

  override openFully(id: RecordId): void {
    super.openFully(id);
    const own = this.#touch(id);
    own.isAll = true;
    own.nodes.clear();
  }

  override setAll(expanded: boolean, depth?: number): void {
    super.setAll(expanded, depth);
    for (const [id, own] of this.#byHand) {
      own.isAll = false;
      own.nodes.clear();
      if (own.full.size === 0) this.#byHand.delete(id);
    }
  }

  override showInFull(id: RecordId, path: ValuePath): void {
    super.showInFull(id, path);
    this.#touch(id).full.set(keyOf(path), path);
  }

  /** The same folds for the new ids. What has none is as if nobody had touched it. */
  movedTo(ids: ReadonlyMap<RecordId, RecordId>): Folds {
    const folds = new Folds();
    folds.depth = this.depth;
    folds.expanded = this.expanded;
    for (const [before, { isAll, nodes, full }] of this.#byHand) {
      const id = ids.get(before);
      if (id === undefined) continue;
      if (isAll) folds.openFully(id);
      for (const { path, isOpen } of nodes.values()) folds.setOpen(id, path, isOpen);
      for (const path of full.values()) folds.showInFull(id, path);
    }
    return folds;
  }
}

/** So many records above a new one are followed, in case that those next to it go. */
const MOST_ABOVE = 100;
const NONE_ABOVE = { of: null, ids: [], isAll: false };

/** What names a list in the breadcrumb. */
interface Label {
  readonly text: string;
  readonly isNumber: boolean;
}

/** What the server was told of a view: its number, and the record at the top. */
interface Told {
  readonly view: number;
  readonly top: RecordId | null;
}

/**
 * The way to a list after a save, by the new ids of the records of the file. `null`: nobody knows
 * it. Behind the record it can have names, but no numbers: they may lead to another item now.
 */
function followed(path: ContainerPath, ids: ReadonlyMap<RecordId, RecordId>): ContainerPath | null {
  if (path.length === 0) return path;
  const [first, ...inside] = path;
  const id = ids.get(String(first));
  return id === undefined || inside.some((step) => typeof step === 'number') ? null : [id, ...inside];
}

/** A view that was asked for. */
interface Asked {
  readonly wanted: Wanted;
}

/** A view that is on its way. */
export interface Opening extends Asked {
  /** The line that is to keep its place, for "Show in context". */
  readonly held?: LineRef;
  /** The user has gone to another place since: that line does not have to keep its own. */
  isLeft?: boolean;
  /** Whether it is there in the end. */
  isOpen: Promise<boolean>;
  /** A key in the search has made it old: the view that goes on with its filter. */
  next: Promise<boolean> | null;
}

/** A key in the search: it waits for the next one. */
export interface Pause {
  timer: ReturnType<typeof setTimeout>;
  /** Whether the view that ends the pause is there in the end. */
  readonly isOpen: Promise<boolean>;
  end(isOpen: Promise<boolean> | boolean): void;
}

/** What is known of a list when the file is another one, in which its path leads elsewhere. */
interface Lost {
  /** Of the member of the document that it is, or is in. `null`: it had none, so nothing leads there. */
  readonly name: string | null;
  /** As they were. Only the file itself can be gone to. */
  readonly crumbs: readonly Crumb[];
}

/** `Place`, with what only the session needs. */
export class TabPlace extends InScope implements Place {
  readonly file: TabFile;
  /** A save changes it, and a reload of a file that is another one. */
  path: ContainerPath;
  /** Until the server has found it again after such a reload. Its path says nothing until then. */
  lost: Lost | null = null;
  folds = new Folds();
  windows: Windows | null = null;
  failed: RequestError | null = null;
  anchor: Anchor | null = null;
  fraction = 0;
  current: LineRef | null = null;
  profile: ProfileGetAnswer | null = null;
  indexes: ContainerIndexes | null = null;
  found = 0;
  /**
   * The stage that a session has shown here. The first view is one filter for the way to it and
   * for the filter that stood below it: until then the session keeps both. `null`: none.
   */
  joins: StageId | null = null;
  /** The filter that `joins` is about, as the session has said it. */
  joinsWith = '';
  /**
   * The session has more here than the page goes on with, a stage or a search that is that of all files
   * now: the place is named to it, or it keeps that.
   */
  hadMore = false;
  /** What became of its stages, until somebody looks at the place. */
  untold: Text | null = null;
  /** The view that is wanted, when the index of the file had not come to this list. */
  waiting: Asked | null = null;
  /** It was asked for again when the index had come to it. Only the end can bring news then. */
  wasReached = false;
  queryDraft = '';
  query: string | null = null;
  count: ViewCount | null = null;
  editor: Editor | null = null;
  /** The records above one behind which a new one is being written, the nearest first. */
  #above: { of: RecordId | null; ids: readonly RecordId[]; isAll: boolean } = NONE_ABOVE;
  isBroken = false;
  /** Of a container inside the file. */
  #indexed: number | null = null;
  /** Stops the count of the view. */
  stopCount: () => void = () => {};
  /**
   * The view that is being opened, and what narrows it. An answer to an older request is dropped.
   */
  opening: Opening | null = null;
  /** The last view that was let go: the server can still speak of it after a save. */
  #before: Told | null = null;
  /** The newest request for the profile. */
  profileRequest: symbol | null = null;
  /** The newest request for the indexes. */
  indexesRequest: symbol | null = null;

  constructor(file: TabFile, path: ContainerPath, depth: number) {
    super(path.length === 0 ? file.view : undefined);
    this.file = file;
    this.path = path;
    this.folds.depth = depth;
  }

  get crumbs(): readonly Crumb[] {
    if (this.lost) return this.lost.crumbs;
    const crumbs: Crumb[] = [{ label: this.file.info.name, path: [] }];
    for (let length = 1; length <= this.path.length; length++) {
      const path = this.path.slice(0, length);
      crumbs.push({ label: this.file.labelOf(path), path });
    }
    return crumbs;
  }

  get applying(): string | null {
    return this.opening?.wanted.filter ?? null;
  }

  /** What narrows the records on the screen. */
  get applied(): Wanted {
    const { search = '', searchIn = null, text = '' } = this.filter ?? {};
    return { ...NOTHING, search, searchIn, filter: text };
  }

  /** The same with what stands in the search field: what the next view shows. */
  get wanted(): Wanted {
    return { ...this.applied, ...this.nextSearch };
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

  /**
   * See `Windows.above`. With those that were seen before: the rows can begin at the screen again,
   * and the record itself can be gone by now.
   */
  get above(): { readonly ids: readonly RecordId[]; readonly isAll: boolean } {
    const { editor, windows } = this;
    if (!editor?.isNew || !editor.id) return NONE_ABOVE;
    const { id: of } = editor;
    const now = windows?.above(of, MOST_ABOVE);
    const before = this.#above.of === of ? this.#above : NONE_ABOVE;
    if (!now) return before;
    const ids = [...new Set([...now.ids, ...before.ids])];
    const isAll = now.isAll || (before.isAll && ids.length <= MOST_ABOVE);
    this.#above = { of, ids: ids.slice(0, MOST_ABOVE), isAll };
    return this.#above;
  }

  /** The records whose new ids are wanted after a save. The most important ones come first. */
  kept(): RecordId[] {
    const known = this.file.places.filter(({ lost }) => !lost);
    const lists = this.path.length > 0 ? [] : known.map(({ path }) => path[0]);
    const all = [this.editor?.id, ...this.above.ids, ...lists, this.current?.id, ...this.folds.ids];
    return [...new Set(all.flatMap((id) => (id ? [String(id)] : [])))];
  }

  get #told(): Told[] {
    const { windows } = this;
    return [
      ...(windows ? [{ view: windows.view.id, top: windows.told }] : []),
      ...(this.#before ? [this.#before] : []),
    ];
  }

  /** What the server says of the view here, or of the one before it. */
  anchorIn(anchors: readonly SavedAnchor[]): SavedAnchor | null {
    const views = this.#told.map(({ view }) => view);
    return anchors.find(({ view }) => views.includes(view)) ?? null;
  }

  /**
   * The file was saved. `anchors` has an entry for each view that was open: the records have
   * other ids now. What nobody has translated keeps its share of the bytes.
   */
  moveTo(anchors: readonly SavedAnchor[]): void {
    const saved = this.anchorIn(anchors);
    const ids = idsOf(saved);
    const { anchor, current, editor, above } = this;
    const at = anchor && ids.get(anchor.id);
    if (anchor && at !== undefined && at !== null) {
      this.anchor = { ...anchor, id: at };
    } else if (saved?.anchor) {
      // It is that of the record of which the server was told last, or of one beside it.
      const top = this.#told.find(({ view }) => view === saved.view)?.top;
      const isSame = anchor !== null && anchor.id === top;
      this.anchor = { line: 0, px: 0, ...(isSame && anchor), id: saved.anchor };
    } else {
      this.anchor = null;
    }
    const line = current && ids.get(current.id);
    this.current = current && line ? { ...current, id: line } : null;
    this.folds = this.folds.movedTo(ids);
    // Before the first record is there still.
    let id = editor?.id ? ids.get(editor.id) : editor?.id;
    if (editor?.isNew && saved) {
      const left = above.ids.flatMap((one) => ids.get(one) ?? []);
      // The nearest record above that is left, or else the one beside the top of the screen.
      if (id === undefined) id = left.shift() ?? (above.isAll ? null : saved.anchor);
      // The next save can come before the user looks here again.
      if (id) this.#above = { of: id, ids: left, isAll: above.isAll };
    }
    this.editor = editor && id !== undefined ? { ...editor, id } : null;
  }

  /**
   * The file is another one: no record of before is there any more. What was typed here stays, and the
   * share of the bytes.
   */
  forgetRecords(): void {
    this.dropView();
    this.#before = null;
    this.#above = NONE_ABOVE;
    this.folds = this.folds.movedTo(new Map());
    this.anchor = null;
    this.current = null;
    this.editor = null;
    this.profile = null;
    this.waiting = null;
    this.wasReached = false;
  }

  /** The records have other ids now, and a profile that names the members of an object has the old ones. */
  forgetMembers(): void {
    if (this.profile?.members) this.profile = null;
    // One that is on its way can have them, too.
    this.profileRequest = null;
  }

  /** Lets go of the view. The place itself stays, with its filter. */
  dropView(): void {
    if (this.windows) this.#before = { view: this.windows.view.id, top: this.windows.told };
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

const idsOf = (saved: SavedAnchor | null): ReadonlyMap<RecordId, RecordId> =>
  new Map(Object.entries(saved?.ids ?? {}) as [RecordId, RecordId][]);

const keyOfPlace = (place: TabPlace): string | TabPlace => (place.lost ? place : keyOf(place.path));

/** The file was read again and is another one, so that a path in it leads elsewhere now. */
export const hasMoved = (before: OpenFile, now: OpenFile): boolean => before.moved !== now.moved;

/** `FileTab`, with what only the session needs. */
export class TabFile implements FileTab {
  info: OpenFile;
  /** What narrows the records of all open files. */
  readonly view: Scope;
  indexed = 0;
  found = 0;
  #pending: Pending = NOTHING_PENDING;
  readonly #note: (file: TabFile) => void;
  /** This tab has heard what is pending. Before that it knows only the number in `info`. */
  isPendingKnown = false;
  late: string | null = null;
  readings = 0;
  /** When the last save of it ran. */
  nameAtSave: string | null = null;
  disk: FileChanged | null = null;
  /** How often it became another one on the disk, or went, while it was open. More lines do not count. */
  rewrites = 0;
  /** The user has moved what this file shows. */
  isMoved = false;
  /** It was opened or moved in this tab, so no session may move it. */
  isOwn = false;
  /** What a session has brought back, as JSON text. */
  restored = '[]';
  #place: TabPlace;
  /** By their paths. One that is lost has none, and stands under itself. */
  readonly #places = new Map<string | TabPlace, TabPlace>();
  readonly #labels = new Map<string, Label>();

  /**
   * @param depth  how deep records open at first
   * @param note  called with each new `pending`: so nobody has to look through all files for it
   */
  constructor(info: OpenFile, depth: number, view = new Scope(), note: (file: TabFile) => void = () => {}) {
    this.info = info;
    this.#note = note;
    this.view = view;
    this.#place = this.placeAt([], depth);
    this.#takeRecords(info.records);
    this.#takePending();
  }

  get pending(): Pending {
    return this.#pending;
  }
  set pending(pending: Pending) {
    this.#pending = pending;
    this.#note(this);
  }

  get place(): TabPlace {
    return this.#place;
  }

  /** It is the last one of `places` from now on. */
  set place(place: TabPlace) {
    this.#place = place;
    const key = keyOfPlace(place);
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
    this.#places.delete(keyOfPlace(place));
  }

  /** The file is another one: all lists in it have to be found again. See `putBack`. */
  #loseLists(): void {
    const places = this.places.map((place) => {
      const { path, crumbs } = place;
      place.forgetMembers();
      if (path.length === 0) return place;
      const label = this.#labels.get(keyOf(path.slice(0, 1)));
      place.lost ??= {
        name: label && !label.isNumber ? label.text : null,
        crumbs: crumbs.map(({ label }) => ({ label, path: [] })),
      };
      place.forgetRecords();
      return place;
    });
    this.#labels.clear();
    this.#setPlaces(places);
  }

  #setPlaces(places: readonly TabPlace[]): void {
    this.#places.clear();
    for (const place of places) this.#places.set(keyOfPlace(place), place);
  }

  /**
   * A lost place is here again, or it is given up for the nearest one around it: `false`. `id` is
   * that of the member with its name, `null` when there is none. An item of a list has only its
   * position, and another one can stand there now: see `followed`.
   */
  putBack(place: TabPlace, id: RecordId | null, depth: number): boolean {
    const { lost, path } = place;
    if (!lost || !this.#places.has(place)) return true;
    const [, ...inside] = path;
    const position = inside.findIndex((step) => typeof step === 'number');
    const names = position < 0 ? inside : inside.slice(0, position);
    const to: ContainerPath = id === null ? [] : [id, ...names];
    if (id !== null && lost.name !== null) this.setLabel([id], lost.name);
    if (to.length < path.length) {
      this.forget(place);
      if (this.#place === place) this.place = this.placeAt(to, depth);
      return false;
    }
    // The user can have gone there meanwhile. The one that was looked at last stays.
    const known = this.knownPlace(to);
    if (known && this.places.indexOf(known) > this.places.indexOf(place)) {
      this.forget(place);
      return true;
    }
    if (known) this.forget(known);
    const { places } = this;
    place.lost = null;
    place.path = to;
    this.#setPlaces(places);
    return true;
  }

  /**
   * The file was saved: every place goes on with the ids of now. A list that is gone, or of which
   * nobody knows where it is, is no place any more; the file shows the next one around it then.
   */
  moveTo(anchors: readonly SavedAnchor[], depth: number): { gone: TabPlace[]; isDraftLost: boolean } {
    const { places, place: shown } = this;
    const { path } = shown;
    const ids = idsOf(this.knownPlace([])?.anchorIn(anchors) ?? null);
    const hadEditor = places.some(({ editor }) => editor);
    const labels = new Map(this.#labels);
    const gone: TabPlace[] = [];
    this.#places.clear();
    this.#labels.clear();
    for (const place of places) {
      if (place.lost) {
        this.#places.set(place, place);
        continue;
      }
      const saved = place.anchorIn(anchors);
      const to = saved ? saved.container : followed(place.path, ids);
      place.moveTo(anchors);
      place.forgetMembers();
      if (!to) {
        gone.push(place);
        continue;
      }
      this.#moveLabels(labels, place.path, to);
      place.path = to;
      this.#places.set(keyOf(to), place);
    }
    if (gone.includes(shown)) {
      let around: ContainerPath | null = null;
      for (let length = path.length - 1; !around; length--) around = followed(path.slice(0, length), ids);
      this.place = this.placeAt(around, depth);
    }
    return { gone, isDraftLost: hadEditor && !this.places.some(({ editor }) => editor) };
  }

  /** A list stays as deep as it was. */
  #moveLabels(labels: ReadonlyMap<string, Label>, from: ContainerPath, to: ContainerPath): void {
    for (let length = 1; length <= to.length; length++) {
      const label = labels.get(keyOf(from.slice(0, length)));
      if (!label) continue;
      // A place in a list tells its number itself. A record that begins elsewhere now can have
      // another one, and nobody has told which.
      const isOther = label.isNumber && (length > 1 || from[0] !== to[0]);
      if (!isOther) this.#labels.set(keyOf(to.slice(0, length)), label);
    }
  }

  // ------------------------------------------------------------- breadcrumb

  /** `isNumber`: it names a record by its number, which can be another one after a save. */
  setLabel(path: ContainerPath, text: string, isNumber = false): void {
    this.#labels.set(keyOf(path), { text, isNumber });
  }

  hasLabel(path: ContainerPath): boolean {
    return this.#labels.has(keyOf(path));
  }

  /** A member has its name, a record of a list its number, counted from 1. */
  labelOf(path: ContainerPath): string {
    const known = this.#labels.get(keyOf(path));
    if (known) return known.text;
    const step = path.at(-1);
    if (typeof step === 'number') return records.numbered(step + 1);
    // The first step is an id. It means nothing to the user.
    return path.length > 1 && step !== undefined ? step : records.unnumbered;
  }

  // ------------------------------------------------------------------ facts

  /** Takes the facts that the server sent. Says whether anything is new. */
  take(info: OpenFile, depth: number): boolean {
    const before = this.info;
    if (JSON.stringify(info) === JSON.stringify(before)) return false;
    this.info = info;
    this.#takePending();
    // Reopened as the other kind: no container of before is there any more.
    if (info.kind !== before.kind) this.#startAgain(depth);
    else if (hasMoved(before, info)) this.#loseLists();
    if (info.records !== before.records || info.kind !== before.kind) this.#takeRecords(info.records);
    return true;
  }

  #takePending(): void {
    if (!this.isPendingKnown) this.pending = { ...this.pending, count: this.info.pending };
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
   * Puts the places of a session in the place of those that are here, without a view. What narrows
   * the files in view is not among them: `Scope.restore`.
   * `false`: these are here already.
   */
  restore(places: readonly SessionPlace[], depth: number): boolean {
    const restored = JSON.stringify(places);
    if (restored === this.restored) return false;
    this.restored = restored;
    this.#startAgain(depth);
    // The newest one comes last, and the file shows it.
    for (const one of places.toReversed()) {
      const { container, filter, search, searchIn, query, anchor, fraction, stages = [], stage } = one;
      const place = this.placeAt(container, depth);
      this.place = place;
      // Anybody can have written the state: a stage that is not there is none.
      place.joins = stages.find(({ id }) => id === stage)?.id ?? null;
      place.joinsWith = filter ?? '';
      const isWhole = place.scope === this.view;
      place.hadMore = stage !== undefined || (isWhole && search !== undefined);
      if (!isWhole) {
        const found = { ...(search && { search }), ...(searchIn && { searchIn }) };
        place.scope.restore({ ...found, ...(filter && { filter }) });
      }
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
