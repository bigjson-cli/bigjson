// The state of the page and everything that can be done to it. The panels and the
// data view call these actions and listen for topics; they never talk to each other.
import { type ChangeHost, Changes } from './changes.ts';
import { type Chosen, type Listed, listChanged, NONE, viewOnly } from './chosen.ts';
import { type Client, RequestError } from './client.ts';
import { CommonFields, isSameProfile } from './commonfields.ts';
import { combine } from './conditions.ts';
import type { Editors } from './editing.ts';
import {
  type FileTab,
  hasMoved,
  isObject,
  type LineRef,
  type Opening,
  type Pause,
  type Place,
  TabFile,
  type TabPlace,
} from './files.ts';
import { FilterDraft } from './filterdraft.ts';
import { wordsOf } from './filtertext.ts';
import { keyOf } from './folds.ts';
import { SESSION_VIEW_DELAY, SESSION_VIEW_INTERVAL } from './limits.ts';
import { nameAmong, pathInside } from './paths.ts';
import type {
  AnalyzeAnswer,
  ContainerIndexes,
  ContainerPath,
  ErrorReport,
  ExportAnswer,
  ExportFormat,
  ExportPreviewAnswer,
  FileChanged,
  FileId,
  FileKind,
  FilterView,
  HistoryEntry,
  IndexProgress,
  Limits,
  MendHow,
  MissingValue,
  OpenFile,
  OpenSession,
  Prefs,
  PrefsSet,
  ProfileGetAnswer,
  ProfileReady,
  QueryAnalyzeAnswer,
  RecordId,
  Anchor as SavedAnchor,
  SearchIn,
  SessionFiles,
  SessionId,
  SessionListAnswer,
  SessionOpenAnswer,
  ShowsFile,
  StageId,
  StorageGetAnswer,
  StorageKind,
  Theme,
  ValuePath,
  View,
  ViewCount,
  ViewId,
  ViewRecord,
} from './protocol/index.ts';
import { placesFor, viewOf, wantedOf } from './savestate.ts';
import { type InScope, Scope } from './scope.ts';
import { fieldIn, isSameField } from './searchfield.ts';
import { chainOf } from './stages.ts';
import { type Sum, Tallies } from './tallies.ts';
import { data, type Text, told } from './text.ts';
import { ofFile } from './texts/banners.ts';
import * as editing from './texts/editing.ts';
import { fileFailed } from './texts/files_in_view.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as records from './texts/records.ts';
import * as stageTexts from './texts/stages.ts';
import * as statusBar from './texts/status_bar.ts';
import * as viewBar from './texts/view_bar.ts';
import type { Fields } from './transport.ts';
import { isSameSearch, keyOf as keyOfWanted, NOTHING, specOf, type Wanted } from './wanted.ts';
import { Windows } from './windows.ts';

export type Topic =
  | 'files'
  | 'index'
  | 'place'
  | 'profile'
  | 'look'
  | 'frame'
  | 'current'
  | 'disk'
  | 'going'
  | 'notice'
  | 'connection'
  /** The search and the filter that are applied, what stands in their fields, the draft, a refusal, a fault of the pass. */
  | 'filter'
  | 'count'
  /** How many records of each open file match. */
  | 'counts'
  /** The filters or the queries that were used. */
  | 'history'
  /** Pending changes, the JSON editor, a save. */
  | 'changes'
  /** The named session that is open, its name, its files that are missing. */
  | 'session'
  /** The indexes of the container on the screen. */
  | 'indexes';

/** The fields of what is in view, for the lists of fields and the suggested filters. */
export interface FieldsInView {
  /** `null`: not known yet, or `refused`. */
  readonly profile: ProfileGetAnswer | null;
  /** Why there are no fields of several files. */
  readonly refused: Text | null;
  /** How many files they are of. */
  readonly files: number;
  /** The records of these files, as far as they are known. */
  readonly total: number;
}

/** Which files have pending changes, or had some that can be brought back or taken back. */
export interface ChangedFiles {
  /** Of those in view, in their order. */
  readonly inView: readonly FileTab[];
  readonly away: readonly FileTab[];
}
const NO_CHANGES: ChangedFiles = { inView: [], away: [] };

const hasNews = ({ count, undoable, redoable, saving }: FileTab['pending']): boolean =>
  count > 0 || undoable || redoable || saving !== null;

/** How a view is opened, when it is not only for another search or filter. */
type To = Pick<Opening, 'held'>;

/**
 * For what would lose pending changes. The server refuses it with `busy` as long as the user was
 * not asked about just those that are pending now.
 */
export interface Asked {
  /** `Pending.rev` of each file at the time of the question. Absent: nobody was asked. */
  revs?: ReadonlyMap<FileId, number>;
  /** Called once, with the files that are as they were. Without this the refusal is told. */
  busy?(files: readonly FileTab[]): void;
}

/** What an export and its preview have in common. */
export interface ExportSettings {
  format: ExportFormat;
  query?: string;
  missing?: MissingValue;
  guard?: boolean;
  excel?: boolean;
}

export type GoTarget = { number: number } | { fraction: number } | 'first' | 'last';

/** What the data view does for the others. */
export interface DataView {
  /**
   * Shows a place at its anchor, with its current line. Called when another place
   * is shown, also while its view is still being opened (`windows` is `null`), and
   * again when the view is open or has failed.
   */
  show(place: Place): void;
  /**
   * With several files in view: the view of one of them that is not `Session.place` is there, has
   * gone, or could not be opened.
   */
  part?(place: Place): void;
  /**
   * Runs a change of folds or look and keeps the top line, or `pin`, where it is on screen. `isNews`:
   * an edit of `pin` is told, and the user can have gone elsewhere since.
   */
  update(change: () => void, pin?: LineRef, lower?: number, isNews?: boolean): void;
  goTo(target: GoTarget): void;
  /** Gives the focus to the rows. */
  focus(): void;
  /** The record at the top, and the scrollbar's place from 0 to 1. */
  readonly top: { record: ViewRecord; fraction: number } | null;
  /** The rows are out of date, because a search takes long. */
  readonly waiting: boolean;
  /** Why no rows are shown: the container is empty, or it cannot be opened. */
  readonly nothing: 'empty' | 'failed' | null;
  /** The current line, when it is not only that of `Session.place`: with several files in view. */
  readonly current?: LineRef | null;
  /** The line that a row element, or an element in it, shows. */
  lineAt(element: Element): LineRef | null;
  /** `null` when the line is not on screen. */
  elementOf(line: LineRef): HTMLElement | null;
  /** Marks a record for a moment (900 ms; without movement when the system asks for that). */
  flash(id: RecordId, file?: FileId): void;
  /** Makes a line current, and shows it a third of the way down, also when it is far away. */
  showLine?(line: LineRef): void;
  /** Makes a line current, and scrolls just enough to show it. Nothing when it is not here. */
  select?(line: LineRef): void;
  /** Says the current line to a screen reader, when the user has pressed a key last. */
  sayCurrent?(): void;
}

/** So many files are closed at once. The server takes 256 requests of a tab at a time. */
const CLOSED_TOGETHER = 100;
/** So many containers keep their view on the server and their records here. */
const OPEN_VIEWS = 4;
/** The page becoming visible and getting the focus are one event within this many milliseconds. */
const FOCUS_PAUSE = 1_000;

/** The search is applied so long after the last key. */
const SEARCH_PAUSE = 300;
/** After so long without a view the page says why. */
const SLOW_OPENING = 1_000;
/** Why a filter was not applied, or not removed. */
const filterLost = (isConnected: boolean, isRemoval: boolean): Text => {
  if (!isConnected) return isRemoval ? filterBar.notRemovedLost : filterBar.notAppliedLost;
  return isRemoval ? filterBar.notRemovedReopened : filterBar.notAppliedReopened;
};

/**
 * After the answer to a request about the session, its event follows at once. If none has
 * come for so many milliseconds, none will.
 */
const EVENT_PATIENCE = 5_000;

/** Whether the view of a place has the search that it can have: see `nextSearch`. Blanks alone are none. */
const isSearchApplied = ({ nextSearch, applied }: TabPlace): boolean => isSameSearch(nextSearch, applied);

/** What is asked of a whole file: the field of the search can have been chosen in another one. */
const narrowsIn = (holds: OpenFile['holds'], wanted: Wanted): Wanted =>
  wanted.searchIn ? { ...wanted, searchIn: fieldIn(holds, wanted.searchIn) } : wanted;

/** The files of a session that are not open, for comparing. */
const missingOf = (saved: OpenSession | null): string =>
  JSON.stringify(saved?.missing.map(({ path }) => path) ?? []);

/** What can make another count of a file. */
const COUNTED_TOPICS: readonly Topic[] = ['filter', 'files', 'changes', 'index', 'connection'];
/** What tells that something else may be on the screen. */
const SCREEN_TOPICS: readonly Topic[] = ['frame', 'files', 'place', 'filter'];

/** Without the white space and the comments at its start. */
const withoutSpace = (query: string) => query.replace(/^(?:\s+|\/\/[^\n]*|\/\*[\s\S]*?\*\/)+/, '');

/**
 * Whether this text makes something of the records. White space, comments and `$` alone
 * leave them as they are (Queries reference, "Steps, and what is not there").
 */
export const isQuery = (text: string): boolean => withoutSpace(withoutSpace(text).replace(/^\$/, '')) !== '';

const nothing = () => {};
/** `drop` of a request, when the user was asked about this file. */
const dropOf = ({ revs }: Asked, file: FileId): { drop?: number } => {
  const drop = revs?.get(file);
  return drop === undefined ? {} : { drop };
};
const asError = (error: unknown): RequestError =>
  error instanceof RequestError ? error : new RequestError('internal', data(String(error)));

/** Before a data view is attached. */
const NO_VIEW: DataView = {
  show: nothing,
  update: (change) => change(),
  goTo: nothing,
  focus: nothing,
  top: null,
  waiting: false,
  nothing: null,
  lineAt: () => null,
  elementOf: () => null,
  flash: nothing,
};

/** The files that a session had in view, by their paths, and which of them were shown for it. */
interface Given {
  readonly files: ReadonlySet<string>;
  readonly shown: string;
}
const NOT_GIVEN: Given = { files: new Set(), shown: '' };

export class Session {
  readonly client: Client;
  readonly changes: Changes;
  /** The matches of every open file, also of those that are not in view. */
  readonly tallies: Tallies;
  readonly look = { wrap: false, colours: true };
  #files: TabFile[] = [];
  /** The same by their ids. Asked for each file in view. */
  #byId: ReadonlyMap<FileId, TabFile> = new Map();
  /** What narrows the records of all open files. */
  readonly #scope = new Scope();
  /** The view that was on its way with another search or filter when its file was closed. */
  #orphan: Opening | null = null;
  /** Which files are in view. The active one is among them. */
  #choice: Chosen = NONE;
  /** Those of `changedFiles`. Most often there is none, and nobody looks through all files for it. */
  readonly #changed = new Set<TabFile>();
  #changedVersion = 0;
  /** What was found last, and for which choice and version. */
  #changedNow: ChangedFiles & { of?: { files: readonly FileId[]; version: number } } = NO_CHANGES;
  /** The places of the files in view for that choice. */
  #order: ReadonlyMap<FileId, number> = new Map();
  #given = NOT_GIVEN;
  /** A file of the session that is open was open here. */
  #hasBegun = false;
  /** What was in view before a list inside of a file was. */
  #zoomedFrom: Chosen | null = null;
  #editors: Editors | null = null;
  #active: TabFile | null = null;
  #theme: Theme;
  #depth = 2;
  #view = NO_VIEW;
  #going: { number: number } | null = null;
  #notice: Text | null = null;
  #filterView: FilterView = 'tree';
  /** Views that the server did not know while a save was running. */
  readonly #refused = new WeakSet<Windows>();
  /** The change state of the file when a view was opened. */
  readonly #openedAt = new WeakMap<Windows, number>();
  /** What narrows the records of a view: `keyOfWanted`. Its place can have another filter by now. */
  readonly #narrowedBy = new WeakMap<Windows, string>();
  /** `TabFile.rewrites` when a view was asked for. */
  readonly #askedAt = new WeakMap<Windows, number>();
  /** The lines that keep their places when the records of a new change state are there. */
  readonly #pins = new WeakMap<Windows, LineRef>();
  /** As the server told them last. */
  #history: readonly HistoryEntry[] = [];
  #queries: readonly HistoryEntry[] = [];
  /** The user was told that these have no room, and they did not change since. */
  readonly #fullHistories = new Set<'filter' | 'query'>();
  /** The newest text that was sent for its colours, errors and completions. */
  readonly #analyzed = new Map<'input' | 'draft' | 'list', symbol>();
  #analyzedQuery: symbol | null = null;
  /** The newest preview of an export. */
  #preview: AbortController | null = null;
  #viewsOpening = 0;
  /** The newest filter that the user asked for in each scope, also when there is no answer yet. */
  readonly #wishes = new WeakMap<Scope, symbol>();
  /** What was told about views whose `view.open` is not answered yet, as far as is known here. */
  readonly #early = new Map<ViewId, { count?: ViewCount; isBroken?: boolean }>();

  /** The preferences are read, so that files can be shown. */
  #isReady = false;
  /** Calls of `openFiles` that run: they choose the active file themselves. */
  #openings = 0;
  /** Calls of `closeAll` that run. */
  #closings = 0;
  /** The named session that is open. The class `Session` itself is one tab of the browser. */
  #saved: OpenSession | null = null;
  /**
   * Requests that run and change which files are open. Until `session.updated` tells
   * their places, no file is shown by itself.
   */
  #held = 0;
  /** Those of them that open another session: nobody has to be told about it. */
  #switching = 0;
  /** Files that came since the last word about a session. */
  readonly #arrived = new Set<TabFile>();
  /** The file that the user has made active since then. */
  #chosen: TabFile | null = null;
  /** Of several files in view. One has the profile of its place. */
  readonly #common = new CommonFields({
    get: async ([file = 0, ...more], signal) =>
      this.client.request('profile.get', { file, container: [], more }, signal),
    changed: () => this.emit('profile'),
  });
  /** The session that this tab has asked for last, until it is open. */
  #asked: SessionId | null = null;
  /** The questions where a list is after a reload: see `#findAgain`. */
  readonly #finding = new Map<TabPlace, Promise<void>>();
  /** The newest call of `goToRecord`. */
  #way: symbol | null = null;
  /** How often the user went to another place with `goTo`. */
  #jumps = 0;
  /** The user did something in this tab since the session was opened. Only then it saves. */
  #isUsed = false;
  /** What was on the screen when it was last looked at: see `#noteScreen`. */
  #screen = '';
  /** The place that it was then, and whether its records were there. */
  #noted: { place: TabPlace; isDrawn: boolean } | null = null;
  /** Since when something is on the screen that the session does not know. */
  #unsentSince: number | null = null;
  #sentAt = Number.NEGATIVE_INFINITY;
  #saveTimer: ReturnType<typeof setTimeout> | undefined;
  /** The file to show first, when the preferences are there. */
  #first: TabFile | null = null;

  /** The connection was lost: the server has none of our views any more. */
  #hasLostViews = false;
  /** The container that was on screen is gone, and the one around it is being opened. */
  #isPartGone = false;
  /** The places with an open view, the one on screen last. */
  #recent: TabPlace[] = [];
  #focusedAt = Number.NEGATIVE_INFINITY;

  readonly #listeners = new Set<{ topics: string[]; run: () => void }>();
  /** How many actions are running, one inside the other, and what they have to tell. */
  #actions = 0;
  readonly #topics = new Set<Topic>();

  constructor(client: Client) {
    this.client = client;
    this.changes = new Changes(this.#changeHost());
    this.tallies = new Tallies({
      open: async (files) => {
        const spec = specOf(this.#narrows);
        if (!spec) return null;
        const fields = { files: files.map((file) => ({ file })), spec };
        const answer = await client.request('tally.open', fields).catch(() => null);
        return answer?.tally ?? null;
      },
      close: (tally) => void client.request('tally.close', { tally }).catch(nothing),
      changed: () => this.emit('counts'),
    });
    client.on('tally.counts', (event) => this.tallies.told(event));
    this.#scope.onApplied = (by, before) => this.#leaveOld(by, before);
    this.#theme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
    client.on('files.updated', ({ files }) => {
      const shown = this.#active?.info.id;
      // Another tab has closed the file on the screen: nobody here has asked for the next one.
      const isGone = shown !== undefined && !files.some(({ id }) => id === shown);
      if (isGone && this.#closings === 0) this.#isUsed = false;
      this.#settle();
      this.#takeFiles(files);
      // Another tab may have reloaded a file in view: then its view is gone.
      this.#hintChanged();
      for (const place of this.#shownPlaces) this.#hint(false, place);
    });
    client.on('session.updated', ({ session }) => this.#takeSession(session));
    client.on('changes.updated', (event) => this.changes.take(event));
    client.on('save.progress', (event) => {
      const saved = this.#fileOf(event.file);
      // Before its new name is told.
      if (saved) saved.nameAtSave = saved.info.name;
      this.changes.progress(event);
    });
    client.on('save.late', ({ file }) => {
      const late = this.#fileOf(file);
      if (!late) return;
      late.late = late.nameAtSave ?? late.info.name;
      this.emit('changes');
    });
    client.on('index.progress', (event) => this.#indexed(event));
    client.on('file.changed', (event) => this.#changedOnDisk(event));
    client.on('index.updated', (event) => this.#indexesUpdated(event));
    client.on('profile.ready', (event) => this.#profileReady(event));
    client.on('view.count', (count) => this.#counted(count));
    client.on('error', (error) => this.#failed(error));
    client.onState(() => this.#connectionChanged());
    this.on('files place', () => this.#lookAtFields());
    window.addEventListener('focus', () => this.#focused());
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') this.#focused();
      else void this.#saveNow();
    });
    // Scrolling goes past this class. In a tab in which nobody does anything, a session
    // may still move what is shown.
    for (const gesture of ['pointerdown', 'keydown', 'wheel']) {
      window.addEventListener(
        gesture,
        () => {
          this.#isUsed = true;
        },
        { capture: true, passive: true },
      );
    }
  }

  #changeHost(): ChangeHost {
    const session = this;
    return {
      client: this.client,
      get active() {
        return session.#active;
      },
      get place() {
        return session.#place;
      },
      get files() {
        return session.#files;
      },
      placeOf: (line) => this.#placeOfLine(line?.file),
      fileOf: (id) => this.#fileOf(id),
      refresh: (file, rev, touched, pin) => this.#refresh(file, rev, touched, pin),
      moveTo: (file, anchors) =>
        this.#act(() => {
          this.#follow(file, anchors);
          const { info } = file;
          // Lines are counted while they are written. A document is indexed again, and until then
          // a list in it that the server does not find is not gone.
          this.#reloaded(file, info.kind === 'json' ? { ...info, records: null } : info);
          // The session has forgotten which records stood at the top. Here they look the same when
          // no id has changed, so it would never be told again.
          this.#saveSoon();
        }),
      restart: (file) =>
        this.#act(() => {
          this.#follow(file, []);
          this.#reloaded(file, file.info);
        }),
      hint: (file) => {
        for (const { windows } of file.places) windows?.hintNow();
      },
      changed: (file) =>
        this.#act(() => {
          this.emit('changes');
          if (file.pending.saving === null) this.#lookForGone(file);
        }),
      saving: () => this.emit('changes'),
      tell: (message) => this.tell(message),
      tellOf: (file, message) =>
        this.tell(this.isOneOfSeveral ? ofFile(nameAmong(file, this.#files), message) : message),
    };
  }

  /** Each place goes on with the new ids. Its view is still that of before. */
  #follow(file: TabFile, anchors: readonly SavedAnchor[]): void {
    const shown = file.place;
    const { gone, isDraftLost } = file.moveTo(anchors, this.#depth);
    for (const place of gone) this.#drop(place);
    if (file === this.#active && gone.includes(shown)) {
      this.stopGoing();
      this.#isPartGone = true;
    }
    if (isDraftLost) this.tell(editing.draftLost);
  }

  /** Every place of the file asks again for what it shows. Only that on the screen does it now. */
  #refresh(file: TabFile, rev: number, touched: readonly RecordId[] | null, pin?: LineRef): void {
    const isTouched = touched?.length !== 0;
    for (const place of file.places) {
      const { windows } = place;
      if (!windows) continue;
      if (!this.isShown(place)) {
        windows.refresh(rev, touched);
      } else {
        if (pin) this.#view.update(() => windows.refresh(rev, touched), pin, 0, true);
        else windows.refresh(rev, touched);
        if (pin && windows.isOutdated) this.#pins.set(windows, pin);
        // Without a record nobody looks at it. There can be one now.
        if (isTouched && windows.isEmpty && place === this.#place) this.#view.show(place);
      }
    }
  }

  get files(): readonly FileTab[] {
    return this.#files;
  }
  get active(): FileTab | null {
    return this.#active;
  }
  /** Which files are in view: see `chosen.ts`. */
  get chosen(): Chosen {
    return this.#choice;
  }
  /** The files in view, in the order of the list. */
  get inView(): readonly FileTab[] {
    return this.#choice.files.flatMap((id) => this.#fileOf(id) ?? []);
  }
  /** See `ChangedFiles`. While nothing is changed, it costs nothing, however many files are open. */
  get changedFiles(): ChangedFiles {
    const { files } = this.#choice;
    const { of } = this.#changedNow;
    if (this.#changed.size === 0) return NO_CHANGES;
    if (of?.files === files && of.version === this.#changedVersion) return this.#changedNow;
    if (of?.files !== files) this.#order = new Map(files.map((id, at) => [id, at]));
    const placeOf = ({ info }: FileTab) => this.#order.get(info.id) ?? -1;
    const all = [...this.#changed];
    this.#changedNow = {
      inView: all.filter((file) => placeOf(file) >= 0).sort((a, b) => placeOf(a) - placeOf(b)),
      away: all.filter((file) => placeOf(file) < 0),
      of: { files, version: this.#changedVersion },
    };
    return this.#changedNow;
  }
  /** Another number when one of them may say something else. */
  get changedVersion(): number {
    return this.#changedVersion;
  }
  #noteChanges(file: TabFile): void {
    this.#changedVersion += 1;
    if (hasNews(file.pending)) this.#changed.add(file);
    else this.#changed.delete(file);
  }
  /**
   * The fields of what is in view: of the files together, or of the list on the screen. As long as
   * those of several files are not there after the first choice, `profile` is `null`.
   */
  get fields(): FieldsInView {
    const several = this.#common.isWanted ? this.#common.shown : undefined;
    if (several === undefined) {
      const place = this.#place;
      return { profile: place?.profile ?? null, refused: null, files: 1, total: place?.found ?? 0 };
    }
    const files = several?.files ?? this.inView.map(({ info }) => info.id);
    const total = files.reduce((sum, id) => sum + (this.#fileOf(id)?.found ?? 0), 0);
    const { refused } = this.#common;
    return { profile: several?.profile ?? null, refused, files: files.length, total };
  }
  /** The open files, for a click on the list of files. */
  get listed(): readonly Listed[] {
    return this.#files.map(({ info: { id } }) => ({ id }));
  }
  /** Of the active file. */
  get place(): Place | null {
    return this.#place;
  }
  /** The place of a line: with several files in view it need not be `place`. */
  placeOf({ file }: LineRef): Place | null {
    return this.#placeOfLine(file);
  }
  #placeOfLine(file: FileId | undefined): TabPlace | null {
    return file === undefined ? this.#place : (this.#fileOf(file)?.place ?? null);
  }
  /** The named session that is open. `null`: bigjson runs without one. */
  get saved(): OpenSession | null {
    return this.#saved;
  }
  /** The indexes of the container on screen. `null` until they are known. */
  get indexes(): ContainerIndexes | null {
    return this.#place?.indexes ?? null;
  }
  get theme(): Theme {
    return this.#theme;
  }
  /** The folder of the command line in which the Open dialog starts. */
  get openDialog(): string | null {
    return this.client.hello?.openDialog ?? null;
  }
  /** How the server shows a file in its folder. `null`: it does not, for this page. */
  get showsFile(): ShowsFile | null {
    return this.client.hello?.showsFile ?? null;
  }
  /** Whether the page offers editing: not before the server has answered. */
  get canEdit(): boolean {
    return this.client.hello !== null;
  }
  /** Whether the place is on the screen: `place`, or that of another file of the list. */
  isShown(place: Place): boolean {
    return place === this.#place || (this.#isPart(place) && this.#placeOfLine(place.file.info.id) === place);
  }
  /** Whether another view is on its way to what is on the screen, or a search waits for the next key. */
  get isViewComing(): boolean {
    const place = this.#place;
    if (!place) return false;
    return Boolean(place.opening || place.pause) || this.#shownPlaces.some((other) => this.#newsOf(other));
  }
  /** For a line of a place: its file, when there are several in the list. */
  fileIn(place: Place): Pick<LineRef, 'file'> {
    return this.#isPart(place) ? { file: place.file.info.id } : {};
  }
  /** Whether all matches can be changed at once. Not in several files: that is still to come. */
  get canEditBulk(): boolean {
    return this.canEdit && !this.isOneOfSeveral;
  }
  /** Whether an export can be written: it is about one view. Of several files it is still to come. */
  get canExport(): boolean {
    return !this.isOneOfSeveral;
  }
  /** Several files are in view as one list, and `place` is that of the first row. */
  get isOneOfSeveral(): boolean {
    return this.#place !== null && this.#isPart(this.#place);
  }
  /**
   * Whether all that is in view are keys: one object, or several files that are one each. With a list
   * among them one speaks of records.
   */
  get showsKeys(): boolean {
    return this.isOneOfSeveral
      ? this.inView.every(({ info }) => info.holds === 'object')
      : isObject(this.#place);
  }
  /** What the menu and the bars speak of: the list on the screen, or that of each file in view. */
  get placesInView(): readonly Place[] {
    return this.#shownPlaces;
  }
  /** The matches of all files in view. `null`: nothing narrows them, or they cannot be counted. */
  get countInView(): Sum | null {
    return this.tallies.sum(this.#choice.files, (id) => {
      const place = this.#fileOf(id)?.place;
      const { count, windows, isBroken } = place ?? {};
      if (!place || !count?.done || count.cancelled || isBroken || !windows) return null;
      return this.#hasOldView(place) ? null : count;
    });
  }
  /** The view of the filter popup that was used last. */
  get filterView(): FilterView {
    return this.#filterView;
  }
  /** A "Go to" that waits for the index. */
  get going(): { number: number } | null {
    return this.#going;
  }
  /** The newest message for the user. */
  get notice(): Text | null {
    return this.#notice;
  }
  /** The attached view. */
  get view(): DataView {
    return this.#view;
  }
  get #place(): TabPlace | null {
    return this.#active?.place ?? null;
  }

  /** The panels give what the data view and the row actions need to edit. */
  attachEditors(editors: Editors): void {
    this.#editors = editors;
  }

  /** `null` before the panels are mounted. */
  get editors(): Editors | null {
    return this.#editors;
  }

  attach(view: DataView): void {
    this.#view = view;
    if (this.#place) view.show(this.#place);
  }

  /** Waits for `hello` and the preferences, takes the open files over and shows the first. */
  async start(): Promise<void> {
    const { client } = this;
    if (!client.hello) {
      await new Promise<void>((resolve) => {
        const stop = client.onState((state) => {
          if (state !== 'open' && state !== 'stopped') return;
          stop();
          resolve();
        });
      });
    }
    this.#act(() => {
      this.#takeFiles(client.hello?.files ?? []);
      this.#takeSession(client.hello?.session ?? null, { isStart: true });
    });
    // Without the preferences the page goes on with the defaults.
    const prefs = await client.request('prefs.get', {}).catch(() => null);
    this.#act(() => {
      this.#isReady = true;
      if (prefs) {
        this.look.wrap = prefs.wrap;
        this.look.colours = prefs.colours;
        this.#filterView = prefs.filterView;
        this.#takeHistories(prefs);
        this.#depth = prefs.depth ?? Number.POSITIVE_INFINITY;
        for (const file of this.#files) for (const { folds } of file.places) folds.depth = this.#depth;
        if (prefs.theme) this.#theme = prefs.theme;
      }
      document.documentElement.dataset.theme = this.#theme;
      this.emit('look');
      this.#showAny();
    });
  }

  // ------------------------------------------------------------------- topics

  /** `topics` are names with spaces between them. Returns a function that stops the calls. */
  on(topics: string, run: () => void): () => void {
    const listener = { topics: topics.split(' '), run };
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Tells a topic: at the end of the action that runs, or at once when none does. */
  emit(topic: Topic): void {
    this.#act(() => this.#topics.add(topic));
  }

  /** Runs an action. Each listener is called once, after it. */
  #act(action: () => void): void {
    this.#actions += 1;
    try {
      action();
    } finally {
      this.#actions -= 1;
      if (this.#actions === 0) this.#tellTopics();
    }
  }

  #tellTopics(): void {
    const told = new Set<string>(this.#topics);
    this.#topics.clear();
    if (told.size === 0) return;
    // What these have to tell comes with the rest, and not before it.
    this.#actions += 1;
    if (SCREEN_TOPICS.some((topic) => told.has(topic))) this.#noteScreen();
    if (COUNTED_TOPICS.some((topic) => told.has(topic))) this.#countFiles();
    this.#actions -= 1;
    for (const topic of this.#topics) told.add(topic);
    this.#topics.clear();
    for (const { topics, run } of [...this.#listeners]) {
      if (topics.some((topic) => told.has(topic))) run();
    }
  }

  /** The search and the filter that the open files share: applied, and not only typed. */
  get #shared(): Wanted {
    const { search = '', searchIn = null, text = '' } = this.#scope.filter ?? {};
    return { ...NOTHING, search, searchIn, filter: text };
  }

  /**
   * What narrows the files, as far as it is known. The program reads the key of an object as a field
   * where a file is a list.
   */
  get #narrows(): Wanted {
    // Until the way to the stage of a session is joined with it, the filter is only a part.
    const isPart = this.#roots.some(({ joins }) => joins !== null);
    return isPart ? NOTHING : this.#shared;
  }

  /** Asks how many records of each file match, where that is not known. */
  #countFiles(): void {
    if (this.client.state !== 'open') return;
    const wanted = this.#narrows;
    const files = this.#files.map(({ info, pending, readings }) => ({
      ...{ id: info.id, rev: pending.rev },
      reading: `${readings} ${info.kind} ${info.size}`,
    }));
    const top = this.#active?.info.id ?? null;
    this.tallies.look(specOf(wanted) && keyOfWanted(wanted), files, this.#choice.files, top);
  }

  /** Shows a message: the topic `notice`. */
  tell(message: Text): void {
    this.#notice = message;
    this.emit('notice');
  }

  /** Tells why a request failed. `bad_request` is a fault of the page: the client has logged it. */
  #tellError({ code, message }: { code: RequestError['code']; message: Text }): void {
    if (code !== 'bad_request') this.tell(message);
  }

  // -------------------------------------------------------------------- files

  /** Opens files one after the other; the last one that opens becomes active. Returns the errors by path. */
  async openFiles(paths: readonly string[], as?: FileKind): Promise<{ path: string; error: RequestError }[]> {
    this.#isUsed = true;
    const errors: { path: string; error: RequestError }[] = [];
    let last: FileId | null = null;
    this.#openings += 1;
    for (const path of paths) {
      try {
        const { file } = await this.client.request('file.open', { path, ...(as && { as }) });
        last = file.id;
        const others = this.#files.map(({ info }) => info).filter(({ id }) => id !== file.id);
        if (others.length === this.#files.length) this.#takeFiles([...others, file]);
        const tab = this.#fileOf(file.id);
        if (tab) tab.isOwn = true;
      } catch (error) {
        errors.push({ path, error: asError(error) });
      }
    }
    this.#openings -= 1;
    const file = this.#fileOf(last);
    if (file) this.activate(file);
    else this.#act(() => this.#showAny());
    return errors;
  }

  /** Puts one file in view, alone. */
  activate(file: FileTab): void {
    const { id } = file.info;
    const isAlone = this.#choice.files.length === 1 && this.#choice.files[0] === id;
    if (this.#fileOf(id) && !isAlone) this.choose(viewOnly(this.#choice, id));
    this.#chosen = this.#active;
    this.#moved();
  }

  /** Puts other files in view. On the screen is the one that was clicked last. */
  choose(next: Chosen): void {
    const before = this.#choice;
    this.#isUsed = true;
    if (next !== before) {
      this.#act(() => {
        this.#choice = next;
        this.#zoomedFrom = null;
        const { files, last } = next;
        const shown = this.#place;
        // Of several files whole ones are in view.
        if (files.length > 1) {
          for (const id of files) {
            const file = this.#fileOf(id);
            if (file && file.place.path.length > 0) file.place = file.placeAt([], this.#depth);
          }
        }
        const isIn = (id: FileId | null | undefined): id is FileId => id != null && files.includes(id);
        const active = this.#active?.info.id;
        this.#active = this.#fileOf((isIn(last) ? last : isIn(active) ? active : files[0]) ?? null);
        if (files !== before.files) {
          // From now on it is the choice of the user, also when they come back to these files.
          this.#given = NOT_GIVEN;
          this.emit('files');
        }
        if (this.#place === shown) return;
        this.stopGoing();
        this.#show();
      });
    }
    this.#chosen = this.#active;
    this.#moved();
  }

  /**
   * Another file of those in view has the first row on the screen: `place` is there from now on. The
   * rows stay as they are.
   */
  standAt(file: FileTab): void {
    const next = this.#fileOf(file.info.id);
    if (!next || next === this.#active || !this.#choice.files.includes(next.info.id)) return;
    // "Show in context" is about a line of this file, and its view comes with the answer.
    if (this.#place?.opening?.held) return;
    // A key waits in one file only: the view on its way there is old, and that of the next is not.
    if (this.#place?.pause) this.#search(this.#place);
    this.#act(() => {
      this.stopGoing();
      this.#active = next;
      for (const topic of ['place', 'filter', 'count', 'indexes', 'profile'] as const) this.emit(topic);
      this.#loadFacts(next.place);
    });
  }

  /** Opens the view of a file in view, unless it is there or on its way. */
  openPart(place: Place): void {
    const own = this.#placeOfLine(place.file.info.id);
    if (!own || own !== place || own.windows || own.opening) return;
    // What is on its way elsewhere opens it once more when it is there.
    void this.#open(own, own.applied);
  }

  /** Lets go of the view of a file in view. It is opened again when somebody comes near. */
  closePart(place: Place): void {
    const own = this.#placeOfLine(place.file.info.id);
    if (own && own === place && own !== this.#place) this.#drop(own);
  }

  /** Whether the place is one of several files that are shown as one list. */
  #isPart(place: Place): boolean {
    const { files } = this.#choice;
    return files.length > 1 && place.path.length === 0 && files.includes(place.file.info.id);
  }

  /** What is on the screen: the place, or those of all files of the list. */
  get #shownPlaces(): TabPlace[] {
    const place = this.#place;
    if (!place) return [];
    return this.#isPart(place) ? this.#choice.files.flatMap((id) => this.#fileOf(id)?.place ?? []) : [place];
  }

  #activate(file: FileTab): void {
    const next = this.#fileOf(file.info.id);
    if (!next || next === this.#active) return;
    this.#act(() => {
      this.stopGoing();
      this.#active = next;
      this.#keepInView(next);
      this.emit('files');
      this.#show();
    });
  }

  /** A file that is shown is in view, if need be alone. */
  #keepInView({ info: { id } }: TabFile): void {
    if (this.#choice.files.includes(id)) return;
    this.#choice = { files: [id], before: null, last: id };
    this.#zoomedFrom = null;
  }

  close(file: FileTab, asked?: Asked): Promise<void> {
    return this.closeAll([file], asked);
  }

  /** One that cannot be closed is told, and the others go on. */
  async closeAll(files: readonly FileTab[], asked: Asked = {}): Promise<void> {
    this.#isUsed = true;
    // Otherwise one that is about to be closed could become active and be read.
    const isLeaving = this.#active !== null && files.includes(this.#active);
    const stays = [...this.inView, ...this.#files].find((file) => !files.includes(file));
    if (files.length > 1 && stays && isLeaving) {
      this.#activate(stays);
      this.#chosen = this.#active;
      this.#moved();
    }
    this.#closings += 1;
    const busy: FileTab[] = [];
    for (let at = 0; at < files.length; at += CLOSED_TOGETHER) {
      // Together, so that the server tells the list of files once for all of them.
      const some = files.slice(at, at + CLOSED_TOGETHER);
      const closed = await Promise.all(some.map((file) => this.#closeOne(file, asked, busy)));
      const gone = new Set(some.filter((_, index) => closed[index]).map((file) => file.info.id));
      this.#takeFiles(this.#files.map(({ info }) => info).filter(({ id }) => !gone.has(id)));
    }
    this.#closings -= 1;
    if (busy.length > 0) asked.busy?.(busy);
  }

  /** Whether the file is not open any more. */
  async #closeOne(file: FileTab, asked: Asked, busy: FileTab[]): Promise<boolean> {
    const { id } = file.info;
    try {
      await this.client.request('file.close', { file: id, ...dropOf(asked, id) });
    } catch (error) {
      const refused = asError(error);
      if (refused.code === 'busy' && asked.busy) {
        busy.push(file);
        return false;
      }
      if (refused.code !== 'not_open') {
        this.#tellError(refused);
        return false;
      }
    }
    return true;
  }

  /** Shows the file in its folder, in another window of this computer. */
  async showFile({ info }: FileTab): Promise<void> {
    try {
      await this.client.request('file.show', { file: info.id });
    } catch (error) {
      this.#tellError(asError(error));
    }
  }

  async reload(file: FileTab, as?: FileKind, asked: Asked = {}): Promise<void> {
    const { rev } = file.pending;
    try {
      const answer = this.client.request('file.reload', {
        file: file.info.id,
        ...(as && { as }),
        ...dropOf(asked, file.info.id),
      });
      this.#holdBack(file.info.id, answer);
      const { file: info } = await answer;
      const tab = this.#fileOf(info.id);
      if (tab) this.#act(() => this.#readAgain(tab, info, rev));
    } catch (error) {
      const refused = asError(error);
      if (refused.code === 'busy' && asked.busy) asked.busy([file]);
      else this.#tellError(refused);
    }
  }

  /** The ids of the rows can lead to other records as soon as the server reads the file again. */
  #holdBack(id: FileId, readAgain: Promise<unknown>): void {
    const file = this.#fileOf(id);
    const isAsBefore = readAgain.then(
      () => false,
      () => true,
    );
    if (file) this.changes.trust(file, isAsBefore);
  }

  /** `rev`: the change state that was known when it was asked for. The changes are gone. */
  #readAgain(file: TabFile, info: OpenFile, rev: number): void {
    this.changes.forget(file, rev);
    this.changes.dropEditor(file);
    this.#reloaded(file, info);
  }

  /** The views of a file are gone. Its places stay, unless it is of another kind now. */
  #reloaded(file: TabFile, info: OpenFile): void {
    for (const place of file.places) this.#letGo(place);
    file.take(info, this.#depth);
    file.readings += 1;
    file.disk = null;
    this.#tellPart(file.placeAt([], this.#depth));
    // This tab asks for the new profile itself, so no `profile.ready` comes for it.
    this.#common.heard(info.id);
    this.#forgetLate(file);
    this.#forgetChange(file);
    this.emit('files');
    this.emit('disk');
    if (file === this.#active) this.#show();
    this.#findLists(file);
  }

  /** The lists that nobody looks at. That on the screen is found when it is opened. */
  #findLists(file: TabFile): void {
    for (const place of file.places) {
      // Without an answer it is asked for again when somebody looks at it.
      if (place !== this.#place) void this.#findAgain(place).catch(nothing);
    }
  }

  /**
   * Where a list is after a reload of a file that is another one: the server finds it by its name.
   * Rejects when that cannot be found out.
   */
  #findAgain(place: TabPlace): Promise<void> {
    let finding = this.#finding.get(place);
    if (!finding) {
      finding = this.#find(place).finally(() => this.#finding.delete(place));
      this.#finding.set(place, finding);
    }
    return finding;
  }

  /**
   * Asks something about a list by where it is. While that is not known it waits, and it asks once
   * more when the file was read again before the answer: this can be about another list. `null`: the
   * list is given up, or nobody can say where it is.
   */
  async ofList<T>(place: Place, ask: (container: ContainerPath) => Promise<T>): Promise<T | null> {
    const own = place as TabPlace;
    const { file } = own;
    for (;;) {
      if (own.lost) {
        const isKnown = await this.#findAgain(own).then(
          () => file.places.includes(own),
          () => false,
        );
        if (!isKnown) return null;
      }
      const { readings } = file;
      const isOld = () => own.path.length > 0 && file.readings !== readings;
      try {
        const answer = await ask(own.path);
        if (!isOld()) return answer;
      } catch (error) {
        if (!isOld()) throw error;
      }
      if (!file.places.includes(own)) return null;
    }
  }

  async #find(place: TabPlace): Promise<void> {
    const { file } = place;
    // The file can be closed meanwhile, or be read again.
    while (place.lost && file.places.includes(place)) {
      const { readings } = file;
      const { name } = place.lost;
      let id: RecordId | null = null;
      if (name !== null) {
        const fields = { file: file.info.id, name };
        try {
          const [first] = (await this.client.request('container.named', fields)).container;
          id = String(first);
        } catch (error) {
          if (file.readings === readings && asError(error).code !== 'container_gone') throw error;
        }
      }
      if (file.readings === readings) this.#act(() => this.#found(place, id));
    }
  }

  /** `id`: see `TabFile.putBack`. */
  #found(place: TabPlace, id: RecordId | null): void {
    const { file } = place;
    const isOnScreen = place === this.#place;
    const isThere = file.putBack(place, id, this.#depth);
    if (file.places.includes(place)) {
      if (isOnScreen) {
        this.#loadProfile(place);
        this.#loadIndexes(place);
        this.#askForDraft(place);
      }
      // The session keeps its own places of the file until all of them are known here.
      this.#saveSoon();
      return;
    }
    this.#drop(place);
    this.#saveSoon();
    if (!isOnScreen) return;
    this.stopGoing();
    this.#isPartGone = !isThere;
    this.#show();
  }

  /** The file is another one than that to which somebody has written too late. */
  #forgetLate(file: TabFile): void {
    if (file.late === null) return;
    file.late = null;
    this.emit('changes');
  }

  /**
   * A file that was read again, here or by another tab, or that has changed once more: that
   * it was another one than the session knew is no news. The server leaves it out, too.
   */
  #forgetChange({ info }: TabFile): void {
    const saved = this.#saved;
    if (!saved?.changed?.includes(info.path)) return;
    this.#saved = { ...saved, changed: saved.changed.filter((path) => path !== info.path) };
    this.emit('session');
  }

  #fileOf(id: FileId | null): TabFile | null {
    return (id !== null && this.#byId.get(id)) || null;
  }

  /** Takes over the list of the server. */
  #takeFiles(list: readonly OpenFile[]): void {
    this.#act(() => {
      const before = this.#files;
      let isNew = list.length !== before.length;
      /** Their views are gone, and what shows them hears it when all is taken over. */
      const readAgain = new Set<TabFile>();
      this.#files = list.map((info, index) => {
        const known = before.find((file) => file.info.id === info.id);
        if (known !== before[index]) isNew = true;
        if (!known) {
          isNew = true;
          const file = new TabFile(info, this.#depth, this.#scope, (one) => this.#noteChanges(one));
          this.#arrived.add(file);
          return file;
        }
        const { kind, holds, size } = known.info;
        const root = known.knownPlace([]);
        // The members of an object are no records of a list: its view is another one.
        const isOther = info.holds !== holds && root !== null;
        if (isOther) {
          this.#orphan = this.#newsOf(root) ?? this.#orphan;
          this.#letGo(root);
          readAgain.add(known);
        }
        // Another tab has read it again, and it is another one: nothing is where it was.
        const isMoved = hasMoved(known.info, info);
        if (isMoved) {
          this.changes.dropEditor(known);
          for (const place of known.places) this.#letGo(place);
          readAgain.add(known);
          known.readings += 1;
          known.disk = null;
          this.emit('disk');
          this.#common.heard(info.id);
          this.#forgetLate(known);
          this.#forgetChange(known);
        }
        if (known.take(info, this.#depth)) {
          isNew = true;
          this.changes.check(known);
          // Read again by another tab. Without a view of it nothing else tells that.
          if (known.disk && info.size !== size) {
            known.disk = null;
            this.emit('disk');
          }
          // The end of its index can be told here first.
          if (known.indexed === 1) this.#openReached(known, 0);
          this.emit('index');
          if ((info.kind !== kind || isOther || isMoved) && known === this.#active) this.#show();
          if (isMoved) this.#findLists(known);
        }
        return known;
      });
      this.#byId = new Map(this.#files.map((file) => [file.info.id, file]));
      for (const file of before) {
        if (this.#files.includes(file)) continue;
        this.#arrived.delete(file);
        this.changes.closed(file);
        this.#changed.delete(file);
        this.#changedVersion += 1;
        const root = file.knownPlace([]);
        if (root) this.#orphan = this.#newsOf(root) ?? this.#orphan;
        for (const place of file.places) this.#drop(place);
      }
      // The next file that is opened begins with all of its records.
      if (before.length > 0 && this.#files.length === 0) this.#clearScope();
      this.#choice = listChanged(this.#choice, this.listed, null);
      for (const file of readAgain) this.#tellPart(file.placeAt([], this.#depth));
      if (isNew) this.emit('files');
      const active = this.#active;
      if (active && !this.#files.includes(active)) {
        this.stopGoing();
        this.#active = null;
        this.emit('place');
        this.#showAny(before.indexOf(active));
      } else this.#showAny();
      // Another file of the list can be on the screen already, and nobody is shown anew.
      if (this.#orphan && this.#place) this.#takeOver(this.#place);
    });
  }

  /** Shows the file at a position, or the last one, when none is active. */
  #showAny(position = 0): void {
    if (this.#active || !this.#isReady || this.#openings > 0 || this.#held > 0) return;
    const first = this.#files.find((file) => file === this.#first);
    const file = first ?? this.inView[0] ?? this.#files[Math.min(position, this.#files.length - 1)];
    this.#first = null;
    if (file) this.#activate(file);
  }

  // ------------------------------------------------------------ named sessions

  /** The user changes what the file on the screen shows. A gesture alone does not say that. */
  #moved(): void {
    this.#isUsed = true;
    if (this.#active) this.#active.isMoved = true;
  }

  /**
   * Before a list of files is taken: what was moved until now stays as it is. Only what
   * is moved between the list of another session and its `session.updated`, which follows
   * at once, still gets its places from there.
   */
  #settle(): void {
    for (const file of this.#arrived) if (file.isMoved) file.isOwn = true;
  }

  /**
   * Another session is open, or none, or something about it is new. The files that came
   * with it get their places back; all others stay as they are.
   *
   * @param isBack  after a lost connection: the same session may have been opened again
   */
  #takeSession(saved: OpenSession | null, { isStart = false, isBack = false } = {}): void {
    this.#act(() => {
      const before = this.#saved;
      const isOther = saved?.id !== before?.id;
      this.#saved = saved;
      this.emit('session');
      if (isOther) {
        this.#history = [];
        this.#queries = [];
        this.#fullHistories.clear();
        this.emit('history');
        // What was not sent belongs to the session of before.
        this.#isUsed = false;
        this.#unsentSince = null;
        clearTimeout(this.#saveTimer);
        for (const file of this.#files) for (const place of file.places) place.indexes = null;
      }
      const shown = this.#place;
      // A switch changes all files at once. A session that is made from open files does not.
      const isMended = !isOther && missingOf(saved) !== missingOf(before);
      if (isOther) {
        this.#given = NOT_GIVEN;
        this.#hasBegun = false;
      }
      // Of a session that somebody else has made no file is open at first, and then all come at once.
      // When the user has closed all files, what the next one shows is no more that of the session.
      const isFirst = isMended && !this.#hasBegun;
      this.#hasBegun ||= this.#files.length > 0;
      const isSwitch = (isOther || isBack || isFirst) && this.#files.every((file) => this.#arrived.has(file));
      const restored = new Set<TabFile>();
      for (const file of saved && (isSwitch || isMended) ? this.#arrived : []) {
        if (!file.isOwn && this.#restore(file, saved)) restored.add(file);
      }
      const active = this.#active;
      // What the user has chosen meanwhile stays on the screen.
      const isFree = !active || (isSwitch && !active.isOwn && active !== this.#chosen);
      const wanted = isFree && this.#files.find(({ info }) => info.path === saved?.view.active);
      const first = wanted || active || this.#files[0] || null;
      const isAll = isSwitch && !active?.isOwn;
      this.#takeWanted(saved, isAll, restored, first);
      if (!isAll) this.#joinView(this.#arrived, saved);
      if (!this.#isReady) this.#first = first;
      else if (first && first !== active) this.#activate(first);
      else if (first && restored.has(first)) this.#show();
      this.#arrived.clear();
      this.#chosen = null;
      // A place that is shown only now asks by itself.
      if (isOther && shown && shown === this.#place) void this.#loadIndexes(shown);
      const isAsked = isStart || this.#switching > 0 || saved?.id === this.#asked;
      if (isOther && saved && !isAsked) this.tell(statusBar.sessionElsewhere(saved.name));
      if (isOther) this.#asked = null;
    });
  }

  /**
   * What narrows the open files, and which are in view, by a session. `isAll`: it has brought all
   * files, and not some that were missing. `fresh`: the files whose places are new, and in the end
   * all that have to be shown again.
   */
  #takeWanted(saved: OpenSession | null, isAll: boolean, fresh: Set<TabFile>, first: TabFile | null): void {
    const { active = null, wanted } = saved?.view ?? {};
    const isObject = (path: string) =>
      this.#files.some(({ info }) => info.path === path && info.holds !== 'list');
    // In a state of an older bigjson the filter and the stage are those of the file on the screen,
    // and when that is missing, another one is there.
    const isThere = wanted !== undefined || this.#files.some(({ info }) => info.path === active);
    const shown = (isThere ? active : null) ?? first?.info.path ?? null;
    const narrowed = saved ? wantedOf(saved.view, shown, isObject).wanted : {};
    // Only the file on the screen goes on in its stage, while the files have the filter that it is
    // about: a click on another file changes no filter. The stages of the others are in the tree.
    const filter = (isAll ? narrowed.filter : this.#scope.filter?.text) ?? '';
    for (const file of fresh) {
      const root = file.knownPlace([]);
      const isNamed = wanted ? root?.joinsWith === filter : isAll && file.info.path === shown;
      if (root && !(isNamed && file === first)) root.joins = null;
    }
    if (saved && (fresh.size > 0 || isAll)) {
      const { others } = wantedOf(saved.view, shown, isObject);
      if (others.length > 0) void this.#keepFilters(others);
    }
    if (!isAll) return;
    const before = this.#shared;
    this.#orphan = null;
    this.#scope.restore(narrowed);
    // Another tab hears of the files first, and has shown them with what was applied until then.
    const now = keyOfWanted(this.#shared);
    for (const { file, windows, opening } of this.#roots) {
      if ((!windows && !opening) || keyOfWanted(opening?.wanted ?? before) === now) continue;
      this.#drop(file.placeAt([], this.#depth));
      fresh.add(file);
    }
    const chosen = new Set(saved?.view.chosen);
    const files = this.#files.filter(({ info }) => chosen.has(info.path)).map(({ info }) => info.id);
    const last = first?.info.id ?? null;
    const isIn = last !== null && files.includes(last);
    this.#zoomedFrom = null;
    this.#choice = listChanged({ ...NONE, files: isIn ? files : [], last }, this.listed, last);
    this.#given = { files: chosen, shown: String(this.#choice.files) };
  }

  /** Files that were missing are open now: those that a session had in view come beside the others. */
  #joinView(files: ReadonlySet<TabFile>, saved: OpenSession | null): void {
    const { shown } = this.#given;
    // One that was found at another place has its new path in the state.
    const given = new Set([...this.#given.files, ...(saved?.view.chosen ?? [])]);
    const isIn = (path: string | undefined) => path !== undefined && given.has(path);
    const come = [...files].filter(({ info }) => isIn(info.path));
    // Whoever has chosen other files stays with them.
    const isLeft = String(this.#choice.files) !== shown || !isIn(this.#active?.info.path);
    // A list inside of a file stands beside no other.
    const isAlone = this.#place?.scope !== this.#scope;
    if (come.length === 0 || isLeft || isAlone) return;
    const ids = [...this.#choice.files, ...come.map(({ info }) => info.id)];
    this.#choice = listChanged({ ...this.#choice, files: ids }, this.listed, null);
    this.#given = { files: given, shown: String(this.#choice.files) };
    this.emit('files');
  }

  /** Puts filters into the history that have no other place any more. */
  async #keepFilters(texts: readonly string[]): Promise<void> {
    const session = this.#saved?.id;
    await this.#askHistories();
    const known = new Set(this.#history.map(({ text }) => text));
    if (session !== this.#saved?.id) return;
    for (const text of texts) if (!known.has(text)) this.#remember('filter', text);
  }

  /** Says whether the file has other places now. */
  #restore(file: TabFile, saved: OpenSession | null): boolean {
    const places = saved ? placesFor(saved.view, file.info.path) : [];
    const before = file.places;
    if (!file.restore(places, this.#depth)) return false;
    for (const place of before) this.#drop(place);
    return true;
  }

  /** `null` leaves the session. Rejects with a `RequestError`; `busy`: ask, then `force`. */
  async openSession(id: SessionId | null, force = false): Promise<void> {
    const isOpen = () => id === (this.#saved?.id ?? null);
    if (isOpen()) return;
    await this.#saveNow();
    if (isOpen()) return; // another tab was faster
    const fields = { session: id, ...(force && { force }) };
    await this.#switch(() => this.client.request('session.open', fields), force);
  }

  async createSession(name: string, files: SessionFiles, force = false): Promise<void> {
    await this.#saveNow();
    const fields = { name, files, ...(force && { force }) };
    // These files stay, whoever has opened them: their places are those of this tab.
    if (files === 'current') this.#arrived.clear();
    await this.#switch(
      async () => {
        const answer = await this.client.request('session.create', fields);
        if (files === 'current') {
          // No file changes, so there is nothing to wait for.
          this.#takeSession(answer.session);
          // Nothing else tells the server what is on the screen.
          void this.#sendView();
        }
        return answer;
      },
      force && files === 'none',
    );
  }

  /**
   * Runs a request that opens another session, and waits until this tab has it. `isYes`: the user has
   * said that a save may end with it.
   */
  async #switch(request: () => Promise<SessionOpenAnswer>, isYes: boolean): Promise<void> {
    this.#switching += 1;
    const takeBack = isYes ? this.changes.leaveSaves() : nothing;
    try {
      await this.#untilTold(
        async () => {
          this.#asked = (await request()).session?.id ?? null;
          return this.#asked;
        },
        // Events of a switch that another tab has asked for can come in between.
        (id) => (this.#saved?.id ?? null) === id,
      );
    } catch (error) {
      takeBack();
      throw error;
    } finally {
      this.#switching -= 1;
      this.#planSave(); // it has waited; after a switch there is nothing left
    }
  }

  sessions(): Promise<SessionListAnswer> {
    return this.client.request('session.list', {});
  }

  /** The name of the open one comes with the topic `session`. */
  async renameSession(id: SessionId, name: string): Promise<void> {
    await this.client.request('session.rename', { session: id, name });
  }

  async duplicateSession(id: SessionId, name: string): Promise<SessionId> {
    return (await this.client.request('session.duplicate', { session: id, name })).id;
  }

  async deleteSession(id: SessionId): Promise<void> {
    await this.client.request('session.delete', { session: id });
  }

  storage(): Promise<StorageGetAnswer> {
    return this.client.request('storage.get', {});
  }

  /** Gives the bytes that are free now. */
  async clearStorage(what: StorageKind): Promise<number> {
    return (await this.client.request('storage.clear', { what })).freed;
  }

  // ------------------------------------------------------- saving what is shown

  /**
   * Looks whether something else is on the screen: a file, a container, a filter or
   * a top line. Not the share: it changes while a
   * file grows, also where nobody looks.
   */
  #noteScreen(): void {
    const place = this.#place;
    const screen = place
      ? JSON.stringify([
          place.file.info.path,
          place.path,
          this.#choice.files,
          place.filter?.text,
          place.filter?.search,
          place.filter?.searchIn,
          place.anchor,
        ])
      : '';
    if (screen === this.#screen) return;
    this.#screen = screen;
    // Not when it is only being drawn for the first time.
    if (this.#isUsed && place && place === this.#noted?.place && this.#noted.isDrawn) this.#moved();
    this.#noted = place && { place, isDrawn: place.anchor !== null };
    this.#saveSoon();
  }

  /** The session does not know all that is shown. Only a tab that is used saves. */
  #saveSoon(): void {
    if (!this.#saved || !this.#isUsed) return;
    this.#unsentSince ??= performance.now();
    this.#planSave();
  }

  /** After a pause; also without one when the change goes on for long. */
  #planSave(): void {
    if (this.#unsentSince === null) return;
    const now = performance.now();
    const wanted = Math.min(now + SESSION_VIEW_DELAY, this.#unsentSince + SESSION_VIEW_INTERVAL);
    const due = Math.max(wanted, this.#sentAt + SESSION_VIEW_INTERVAL);
    clearTimeout(this.#saveTimer);
    this.#saveTimer = setTimeout(() => void this.#saveNow(), Math.ceil(due - now));
  }

  /** Sends what the session does not know yet, if there is anything. Never rejects. */
  async #saveNow(): Promise<void> {
    // Without a connection it waits for the next one. While another session is being opened,
    // the server might take it for a view of that one.
    // Its event can come late, after the waiting for it has ended.
    const isSwitching = this.#switching > 0 || (this.#asked !== null && this.#asked !== this.#saved?.id);
    if (this.#unsentSince === null || this.client.state !== 'open' || isSwitching) return;
    await this.#sendView();
  }

  async #sendView(): Promise<void> {
    clearTimeout(this.#saveTimer);
    this.#unsentSince = null;
    this.#sentAt = performance.now();
    const session = this.#saved?.id;
    const view = viewOf(this.#files, this.#active, this.inView);
    // The server may have opened another one meanwhile.
    const fields = { ...(session !== undefined && { session }), view };
    await this.client.request('session.save', fields).catch((error: RequestError) => {
      // Any other failure would come again. The server tells when it cannot write.
      if (error.code === 'disconnected' && session === this.#saved?.id) {
        this.#unsentSince ??= performance.now();
      }
    });
  }

  /** Missing files, in one request. `path` only with `move`. */
  async mendFiles(files: readonly string[], how: MendHow, path?: string): Promise<void> {
    const fields = { files: [...files], how, ...(path !== undefined && { path }) };
    let isTold = false;
    const stop = this.client.on('session.updated', () => {
      isTold = true;
    });
    await this.#untilTold(
      () => this.client.request('session.mend', fields),
      () => isTold,
    ).finally(stop);
  }

  /**
   * Runs a request that `session.updated` follows, and waits until `isDone` says that it
   * was there: it may be so before the answer is read. No file is shown by itself until
   * then. The waiting ends too when the connection is lost, or when no event comes.
   */
  async #untilTold<T>(request: () => Promise<T>, isDone: (answer: T) => boolean): Promise<void> {
    const { client } = this;
    this.#held += 1;
    const stops: (() => void)[] = [];
    try {
      const answer = await request();
      await new Promise<void>((resolve) => {
        const look = () => {
          if (isDone(answer) || client.state !== 'open') resolve();
        };
        const patience = setTimeout(resolve, EVENT_PATIENCE);
        stops.push(client.on('session.updated', look), client.onState(look), () => clearTimeout(patience));
        look();
      });
    } finally {
      for (const stop of stops) stop();
      this.#held -= 1;
      this.#act(() => this.#showAny());
    }
  }

  #changedOnDisk(event: FileChanged): void {
    const file = this.#fileOf(event.file);
    if (!file) return;
    this.#act(() => {
      file.disk = event;
      if (event.what !== 'grown') file.rewrites += 1;
      if (event.what === 'changed') this.#forgetChange(file);
      this.emit('disk');
    });
  }

  #indexed({ file: id, container, bytes, records, done, size }: IndexProgress): void {
    const file = this.#fileOf(id);
    if (!file) return;
    if (container.length > 0) {
      const place = file.knownPlace(container);
      if (!place) return;
      place.progress(bytes, records, done, size);
      if (place === this.#place) this.emit('index');
    } else {
      file.progress(bytes, records, done);
      this.emit('index');
      this.#openReached(file, bytes);
    }
    // `index.updated` is about fields. That the index of the records is saved, the list tells.
    const place = this.#place;
    const isShown = place !== null && place === file.knownPlace(container);
    if (done && isShown && place.indexes?.records.state === 'building') void this.#loadIndexes(place);
  }

  /**
   * The index of a file has come further: maybe to the list on the screen. A place that is not
   * there is opened when somebody looks at it.
   */
  #openReached({ place, indexed }: TabFile, bytes: number): void {
    if (place !== this.#place || !place.waiting) return;
    // The first step of a path is where the record starts that holds the list. When that is not
    // enough, only the whole file can tell: this comes many times in a second.
    const isReached = !place.wasReached && Number(place.path[0]) < bytes;
    if (indexed < 1 && !isReached) return;
    const wanted = { ...place.waiting.wanted, ...place.nextSearch };
    place.waiting = null;
    place.wasReached = true;
    void this.#open(place, wanted);
    void this.#loadProfile(place);
    void this.#loadIndexes(place);
  }

  // ------------------------------------------------------------------- places

  /** Shows a container. `label` names it in the breadcrumb, if it is new. */
  zoomTo(path: ContainerPath, label?: string): void {
    this.#moved();
    const file = this.#active;
    if (!file) return;
    const place = file.placeAt(path, this.#depth);
    if (label !== undefined) file.setLabel(path, label);
    if (place === file.place) return;
    this.#act(() => {
      this.stopGoing();
      file.place = place;
      this.#zoomChoice(file, path.length > 0);
      this.#show();
    });
  }

  /** A list inside of a file is in view alone. Back at the file, the others are there again. */
  #zoomChoice({ info: { id } }: TabFile, isInside: boolean): void {
    const before = this.#choice;
    if (isInside && before.files.length > 1) {
      this.#zoomedFrom = before;
      this.#choice = { files: [id], before: null, last: id };
    } else if (!isInside && this.#zoomedFrom) {
      this.#choice = listChanged(this.#zoomedFrom, this.listed, id);
      this.#zoomedFrom = null;
    }
    if (this.#choice !== before) this.emit('files');
  }

  /** Zooms into the value of a line. Tells the user when it cannot. */
  zoomIn(line: LineRef): void {
    const place = this.placeOf(line);
    const file = this.#fileOf(place?.file.info.id ?? null);
    const record = place?.windows?.record(line.id);
    if (!file || !place?.windows || !record) return;
    const isContainer =
      line.path.length > 0
        ? ['open', 'close', 'folded', 'lazy', 'stub', 'compact'].includes(line.kind)
        : record.valid !== false && /^\s*[[{]/.test(record.text);
    if (!isContainer) {
      this.tell(records.onlyContainer);
      return;
    }
    // It can have been seen in the file of before, where its id was another record: the server knows.
    const isUnsure = line.rev !== undefined && !place.windows.isOfThis(line.rev);
    if (record.state !== undefined || isUnsure) {
      void this.#zoomIntoChanged(file, place, record, line);
      return;
    }
    const { kind } = place.windows.view;
    const path = pathInside(place.path, kind, record, line.path);
    const ofRecord = pathInside(place.path, kind, record, []);
    if (!path || !ofRecord) {
      this.tell(records.numberUnknown);
      return;
    }
    file.setLabel(ofRecord, labelOf(record), record.key === undefined);
    if (file !== this.#active) this.standAt(file);
    this.zoomTo(path);
  }

  /** The path that the page sees is not the one in the file. */
  async #zoomIntoChanged(file: TabFile, place: Place, record: ViewRecord, line: LineRef): Promise<void> {
    const inList = this.#isPart(place) ? [place] : [];
    const path = await this.changes.find(record.id, line.path, line.rev, ...inList);
    if (!path || !this.isShown(place)) return;
    if (file !== this.#active) this.standAt(file);
    file.setLabel(path.slice(0, place.path.length + 1), labelOf(record), record.key === undefined);
    this.zoomTo(path);
  }

  /**
   * Shows a list of a file, or of the active one, with this record in sight, and makes it the current
   * one. With several files in view it is shown among them, unless it is in a list inside of its file.
   * `false`: it is not there, the filter hides it, or the user has gone elsewhere.
   */
  async goToRecord(container: ContainerPath, id: RecordId, of?: FileTab): Promise<boolean> {
    const file = of ? this.#fileOf(of.info.id) : this.#active;
    const way = Symbol('record');
    this.#way = way;
    if (!file) return false;
    if (container.length === 0 && this.#isPart(file.place)) return this.#goToPart(file.place, id, way);
    if (file !== this.#active) this.standAt(file);
    if (file !== this.#active) return false;
    this.zoomTo(container);
    const { place } = file;
    const isWanted = () => this.#way === way && this.#place === place;
    if (!(await this.#untilOpen(place)) || !isWanted() || !place.windows) return false;
    const { windows } = place;
    this.stopGoing();
    place.anchor = { id, line: 0, px: 0 };
    const line: LineRef = { id, key: keyOf([]), path: [], kind: 'compact' };
    place.current = line;
    this.#view.show(place);
    const isThere = await isFound(this.client, windows, id);
    if (!isThere && place.current?.id === id) place.current = null;
    if (!isThere || !isWanted()) return false;
    this.#view.showLine?.(line);
    this.#view.flash(id);
    return true;
  }

  /**
   * The same in the list of several files, where the rows find their way themselves. `true` also when
   * the user has jumped elsewhere meanwhile: nobody has to hear then that the record is not there.
   */
  async #goToPart(place: TabPlace, id: RecordId, way: symbol): Promise<boolean> {
    this.#moved();
    this.stopGoing();
    const jumps = this.#jumps;
    const isWanted = () => this.#way === way && this.#isPart(place);
    this.openPart(place);
    const { id: file } = place.file.info;
    const line: LineRef = { id, file, key: keyOf([]), path: [], kind: 'compact' };
    for (const { opening } of this.#shownPlaces) if (opening) opening.isLeft = true;
    // Now, and not when the view is there: what the user asks for meanwhile comes after it.
    this.#view.showLine?.(line);
    // One that is opened for another filter meanwhile is waited for, too.
    for (let last = null; place.opening && place.opening !== last; ) {
      last = place.opening;
      await last.isOpen;
    }
    if (!isWanted() || !place.windows) return false;
    const { windows } = place;
    const isThere = await isFound(this.client, windows, id);
    if (!isWanted()) return false;
    if (this.#jumps !== jumps) return true;
    if (!isThere) return false;
    this.#view.flash(id, file);
    return true;
  }

  /** Waits for the view that is on its way. `false`: none is there. */
  #untilOpen(place: TabPlace): Promise<boolean> {
    return new Promise((resolve) => {
      const look = () => {
        if (place.opening && this.client.state === 'open') return;
        stop();
        resolve(place.windows !== null);
      };
      const stop = this.on('place filter files connection', look);
      look();
    });
  }

  /** One level up. Nothing at the file itself. */
  up(): void {
    const { place } = this;
    // That around a lost list is not known.
    if (place && place.path.length > 0) this.zoomTo(this.#place?.lost ? [] : place.path.slice(0, -1));
  }

  /** Brings the place of the active file on screen. */
  #show(): void {
    const place = this.#place;
    if (!place) return;
    this.#recent = [...this.#recent.filter((other) => other !== place), place];
    // What a stage of another file adds to the filter is not for this one, nor for that file when it
    // is shown again.
    for (const other of this.#roots) {
      if (other.joins === null || other.file === place.file) continue;
      other.opening = null;
      other.joins = null;
    }
    // A place that waits for a view stays: the filter of the user may be on its way there. So
    // does one with an editor: only a view is told where its record is after a save.
    const idle = this.#recent.filter(
      (other) => other !== place && !other.opening && !other.editor && !this.#isPart(other),
    );
    for (const oldest of idle.slice(0, Math.max(0, this.#recent.length - OPEN_VIEWS))) this.#drop(oldest);
    this.#view.show(place);
    this.emit('place');
    this.emit('filter');
    this.emit('count');
    this.#askForDraft(place);
    if (this.#takeOver(place)) {
      // It has the search and the filter that were on their way in another file.
    } else if (place.windows && !(this.#hasOldView(place) && !place.opening)) {
      this.#tellGone();
      // Another tab can have read the file again while it was hidden, and nothing tells that.
      this.#hint();
      // It goes on when the user comes back, unless a newer filter is on its way.
      if (place.count?.cancelled && !place.opening) void this.#open(place);
    } else if (!place.opening) {
      void this.#open(place, this.#nextOf(place));
    }
    this.emit('indexes');
    this.#loadFacts(place);
  }

  /** What the panels tell of the place on the screen. */
  #loadFacts(place: TabPlace): void {
    void this.changes.load(place.file);
    this.#loadProfile(place);
    this.#loadName(place);
    this.#loadIndexes(place);
  }

  /**
   * What the next view of a place shows, when nobody asks for something else: the search of now,
   * with the filter that is on its way, here or in another file, or waits for the index, or is there.
   */
  #nextOf(place: TabPlace): Wanted {
    const others = place.scope === this.#scope ? this.#roots.map((other) => this.#newsOf(other)) : [];
    const asked = place.opening ?? place.waiting ?? others.find(Boolean);
    return { ...(asked?.wanted ?? place.applied), ...place.nextSearch };
  }

  #drop(place: TabPlace): void {
    this.#letGo(place);
    this.#tellPart(place);
  }

  /** The list of several files opens the view of a part again as soon as it hears that it is gone. */
  #tellPart(place: TabPlace): void {
    if (this.#isPart(place)) this.#view.part?.(place);
  }

  /**
   * `#drop` for a file that is read again: nobody hears of it. As long as the file has not taken its new
   * facts, a view that is opened would be one of what it was. So `#tellPart` comes after `take`.
   */
  #letGo(place: TabPlace): void {
    place.dropView();
    // Without a view, nothing more is told about them.
    place.indexes = null;
    place.indexesRequest = null;
    this.#recent = this.#recent.filter((other) => other !== place);
  }

  /** The places of the files themselves: they share one search and one filter. */
  get #roots(): TabPlace[] {
    return this.#files.flatMap((file) => file.knownPlace([]) ?? []);
  }

  /** One file shows another search or filter now. The views of the others are old. */
  #leaveOld(by: InScope, before: Scope['filter']): void {
    for (const place of this.#roots) {
      const { windows, opening, editor } = place;
      if (place === by) continue;
      // Its stage was about the filter of before.
      if ((before?.text ?? '') !== (this.#scope.filter?.text ?? '')) place.joins = null;
      if (!windows && !opening) continue;
      // Only a view is told where the record of the editor is after a save.
      if (place !== this.#place && !(editor && windows)) this.#drop(place);
      else void this.#open(place);
    }
    if (by !== this.#place && this.#place?.scope === this.#scope) this.emit('filter');
  }

  #clearScope(): void {
    this.#orphan = null;
    this.#scope.clear();
  }

  /** The view is one for another search or filter than the files have now. */
  #hasOldView(place: TabPlace): boolean {
    const by = place.windows && this.#narrowedBy.get(place.windows);
    return by != null && by !== keyOfWanted(place.applied);
  }

  /** The view that is on its way, when it has another search or filter than is applied. */
  #newsOf(place: TabPlace): Opening | null {
    const { opening } = place;
    const isNews = opening !== null && keyOfWanted(opening.wanted) !== keyOfWanted(place.applied);
    return isNews ? opening : null;
  }

  /** A newer search or filter ends what is on its way in the other files. `next`: its view. */
  #endNews(by: TabPlace, next: Promise<boolean>): void {
    if (by.scope !== this.#scope) return;
    this.#orphan = null;
    for (const place of this.#roots) {
      const news = place === by ? null : this.#newsOf(place);
      if (!news) continue;
      news.next = next;
      place.opening = null;
      // Its rows are of what was there before the applied one.
      if (this.#hasOldView(place)) this.#drop(place);
    }
  }

  /**
   * Another file is shown while a search or a filter was on its way: it goes along. `false`: none
   * was, or the view here has it already.
   */
  #takeOver(place: TabPlace): boolean {
    if (place.scope !== this.#scope) return false;
    const others = this.#roots.filter((other) => other !== place);
    const { pause, windows, opening } = place;
    // The search can have ended without a view while a list inside of a file was on the screen.
    const isOld = opening
      ? !opening.held && !isSameSearch(opening.wanted, place.nextSearch)
      : windows !== null && !isSearchApplied(place);
    const isBehind = pause !== null || isOld;
    // Then the view that is on its way here is old, too.
    const own = isBehind && this.#newsOf(place);
    const before = own || others.map((other) => this.#newsOf(other)).find(Boolean) || this.#orphan;
    if (!before && !isBehind) return false;
    this.#orphan = null;
    if (before?.held) {
      // "Show in context" ends both. Its record is not in this file.
      place.search = '';
      place.searchIn = null;
      place.draft = '';
      place.refused = null;
    }
    const wanted = { ...(before?.wanted ?? place.applied), ...place.nextSearch };
    // Whatever is on its way in another file would bring back what was before.
    const old = new Set([before, ...[place, ...others].map(({ opening }) => opening)]);
    for (const other of others) {
      other.opening = null;
      // What was to come in the place of its view does not come any more.
      if (this.#hasOldView(other)) this.#drop(other);
    }
    const isShown = this.#isShown(place, wanted);
    let isOpen = Promise.resolve(true);
    if (isShown) {
      place.opening = null;
      clearTimeout(pause?.timer);
      place.pause = null;
      pause?.end(true);
    } else isOpen = this.#open(place, wanted);
    for (const opening of old) if (opening) opening.next = isOpen;
    return !isShown;
  }

  /**
   * Opens a view of a place, in which the records are that pass all of `wanted`.
   * The view of before stays until then. `false` when it was refused, has failed, or another
   * view was asked for. After a key in the search it is the next view that counts.
   */
  #open(place: TabPlace, wanted = place.wanted, to: To = {}): Promise<boolean> {
    const { limits } = this.client.hello ?? {};
    if (this.client.state !== 'open' || !limits) {
      // Done when the connection is back. Nothing is on its way until then.
      place.opening = null;
      return Promise.resolve(false);
    }
    const { held } = to;
    // It has the search of now, or ends it: nothing is left to wait for. The view of another file
    // in the list has only what is applied, and the key was not for it.
    const pause = place === this.#place ? place.pause : null;
    if (pause) {
      clearTimeout(pause.timer);
      place.pause = null;
    }
    const request: Opening = {
      ...{ wanted, isOpen: Promise.resolve(false), next: null },
      ...(held && { held }),
    };
    place.opening = request;
    place.failed = null;
    request.isOpen = this.#opened(place, request, limits);
    pause?.end(request.isOpen);
    return request.isOpen;
  }

  async #opened(place: TabPlace, request: Opening, limits: Limits): Promise<boolean> {
    const { client } = this;
    const { held } = request;
    let { wanted } = request;
    // The bar says that the filter is being applied: this can take seconds.
    if (place === this.#place) this.emit('filter');
    const { info } = place.file;
    // The files share a pause. That of another file is no news for this view.
    const pauseHere = () => (place === this.#place ? place.pause : null);
    const isWanted = () => place.opening === request && !pauseHere();
    /** A key in the search has made it old, or the user has gone on in another way. */
    const isOpenLater = () => {
      const pause = place.opening === request && pauseHere();
      return request.next ?? (pause ? pause.isOpen : false);
    };
    // The server reads the file up to a list deep in it, which can take long.
    const slow = setTimeout(() => {
      if (isWanted() && !place.windows && place === this.#place && place.path.length > 0) {
        this.tell(records.notReadYet);
      }
    }, SLOW_OPENING);
    if (place.lost) {
      const isAnswered = await this.#findAgain(place).then(
        () => true,
        (error) => {
          if (isWanted()) this.#openFailed(place, wanted, asError(error));
          return false;
        },
      );
      if (!isAnswered || !isWanted()) {
        clearTimeout(slow);
        return isOpenLater();
      }
    }
    const { joins } = place;
    /** The filter of the bar, which is one below the stage that a session has shown. */
    const below = wanted.filter;
    let note: Text | null = null;
    if (joins !== null) {
      const joined = await this.#join(place, joins, wanted, isWanted);
      if (joined === null) {
        clearTimeout(slow);
        return isOpenLater();
      }
      wanted = { ...wanted, filter: joined.filter };
      ({ note } = joined);
    }
    /** The filter could not come along: it stays a draft. */
    const isLeft = joins !== null && below !== '' && wanted.filter === '';
    // Of a list inside of a file it was chosen there.
    const spec = specOf(place.path.length > 0 ? wanted : narrowsIn(info.holds, wanted));
    const isFiltered = spec !== null;
    place.waiting = null; // or it would take the place of this one
    const wasIndexed = place.file.indexed === 1;
    const { rewrites } = place.file;
    const opened = await this.#openView({ file: info.id, container: place.path, spec }).catch((error) => {
      if (!isWanted()) return null;
      const failure = asError(error);
      const isEarly = failure.code === 'container_gone' && place.path.length > 0 && !wasIndexed;
      if (isEarly && !place.windows) this.#waitForIndex(place, request);
      // By the filter that the user knows. Without it the way is tried alone, and that is the end.
      else this.#openFailed(place, { ...wanted, filter: below }, failure);
      return null;
    });
    clearTimeout(slow);
    if (!opened) return isOpenLater();
    const { view, stopCount, early } = opened;
    if (!isWanted()) {
      client.request('view.close', { view: view.id }).catch(nothing);
      return isOpenLater();
    }
    const windows = this.#windowsOf(place, view, limits, isFiltered);
    const isHeld = held !== undefined && (await isLoaded(client, windows, held.id)) && !request.isLeft;
    if (!isWanted() || client.state !== 'open') {
      windows.close();
      // Without a connection nobody else ends it.
      if (isWanted()) place.opening = null;
      return isOpenLater();
    }
    const isFirst = place.windows === null;
    place.opening = null;
    place.takeView(windows, stopCount);
    this.#openedAt.set(windows, place.file.pending.rev);
    this.#askedAt.set(windows, rewrites);
    this.#narrowedBy.set(windows, keyOfWanted(wanted));
    // Of a change that came while it was being opened, it has not heard.
    windows.refresh(place.file.pending.rev, null);
    // Another tab can save before anybody looks here, or when the user has left the list.
    if (place.editor) windows.hintNow();
    const isDraftApplied =
      this.#isDraftApplied(place) || (joins !== null && place.filterDraft?.text.trim() === below);
    const { filter: before } = place.applied;
    place.joins = null;
    if (joins !== null) {
      place.untold = note;
      if (!isLeft && place.draft.trim() === below) place.draft = wanted.filter;
    }
    place.filter = isFiltered
      ? {
          text: wanted.filter,
          ...(wanted.search.trim() && {
            search: wanted.search,
            ...(wanted.searchIn && { searchIn: wanted.searchIn }),
          }),
          ...{ highlights: view.highlights ?? [], unindexed: view.unindexed ?? [] },
        }
      : null;
    place.count = early.count ?? null;
    place.isBroken = early.isBroken ?? false;
    if (view.records !== null) place.progress((view.end ?? 0) - view.start, view.records, true);
    // It ends the search too. After a key in it this view would not be here.
    if (held) {
      place.search = wanted.search;
      place.searchIn = wanted.searchIn ?? null;
      place.draft = '';
      place.refused = null;
    }
    const follow = () => {
      if (wanted.filter !== before) this.#followFilter(place, isDraftApplied);
      if (isLeft && !this.draftOf(place).text) void this.draftOf(place).setText(below);
    };
    // The line with the filter goes, and the records move up on the screen: the held one is to stay.
    let lower = 0;
    const isSeen = isHeld && place === this.#place;
    if (isSeen) {
      const top = () => this.#view.elementOf(held)?.getBoundingClientRect().top ?? 0;
      const was = top();
      this.#act(() => {
        follow();
        this.emit('filter');
      });
      lower = was - top();
    }
    this.#act(() => {
      if (!isSeen) follow();
      if (place !== this.#place) {
        if (!this.#isPart(place)) return;
        this.#view.part?.(place);
        // How many items a list has that is too long for its row, the profile of its object says.
        if (info.holds === 'object' && !place.profile) void this.#loadProfile(place);
        return;
      }
      if (isHeld) {
        const change = () => {
          place.anchor = { id: held.id, line: 0, px: 0 };
          this.#view.show(place);
        };
        this.#view.update(change, held, lower);
        this.#view.flash(held.id);
      } else {
        this.#view.show(place);
      }
      if (isFirst) this.emit('place');
      this.emit('filter');
      this.emit('count');
      this.#tellGone();
    });
    // Nobody has to be told that the filter was not applied: the note says why.
    if (isLeft) {
      this.#wishes.delete(place.scope);
      // That of the session has no other place any more.
      if (below === before) void this.#keepFilters([below]);
    }
    return !isLeft;
  }

  /**
   * The way to the stage that a session has shown, and the filter below it, as one filter. Empty:
   * there is no such filter, and the note says why. `null`: it failed, which is told, or nobody
   * waits for it any more.
   */
  async #join(
    place: TabPlace,
    stage: StageId,
    wanted: Wanted,
    isWanted: () => boolean,
  ): Promise<{ filter: string; note: Text } | null> {
    const own = wanted.filter ? [{ text: wanted.filter }] : [];
    const join = async (within: ReturnType<typeof chainOf>) =>
      (await this.client.request('stages.text', { within })).text;
    /** What stands before the filter of the bar in the last question. */
    let before = 0;
    try {
      // The place has only its name: a message has not always room for the filters.
      const list = { file: place.file.info.id, container: place.path };
      const { stages } = await this.client.request('stages.get', list);
      if (!isWanted()) return null;
      const way = chainOf(stages, stage);
      // The filter was one in the stage, and alone has other records.
      if (way.length === 0) return { filter: '', note: stageTexts.fileChanged };
      before = way.length;
      let text: string | null = await join([...way, ...own]).catch((error) => {
        // With the filter of the bar it can be one deeper than a chain may be.
        if (asError(error).code !== 'stage_refused' || own.length === 0) throw error;
        return null;
      });
      if (text === null) {
        const whole = await join(way);
        if (!isWanted()) return null;
        before = 1;
        text = await join([{ text: whole }, ...own]);
      }
      if (!isWanted()) return null;
      return { filter: text, note: viewBar.stagesJoined };
    } catch (error) {
      if (!isWanted()) return null;
      const { code, message, span, link } = asError(error);
      const isRefused = code === 'filter' || code === 'regex' || code === 'stage_refused';
      if (isRefused && link !== before) return { filter: '', note: viewBar.stagesNotJoined };
      // Behind the way stands the filter of the bar. When that is wrong, it is refused like every other.
      this.#openFailed(place, wanted, new RequestError(code, message, span));
      return null;
    }
  }

  /** The first count, or a fault, can come before the answer was read. */
  async #openView(fields: Fields<'view.open'>) {
    this.#viewsOpening += 1;
    try {
      const opened = await this.client.openView(fields);
      return { ...opened, early: this.#early.get(opened.view.id) ?? {} };
    } finally {
      this.#viewsOpening -= 1;
      if (this.#viewsOpening === 0) this.#early.clear();
    }
  }

  #windowsOf(place: TabPlace, view: View, limits: Limits, isFiltered: boolean): Windows {
    const { info } = place.file;
    const last = { fraction: place.fraction, size: info.size };
    const windows = new Windows(this.client, info.id, place.path, view, limits, last, isFiltered);
    windows.setWhole(place.folds.expanded);
    windows.keeping = () => place.kept();
    let { records, end } = windows.view;
    windows.onFailure((error) => this.#windowFailed(place, windows, error));
    windows.onChange(() => {
      if (!this.isShown(place) || place.windows !== windows) return;
      const pin = this.#pins.get(windows);
      if (pin && !windows.isOutdated) {
        this.#pins.delete(windows);
        // Before the data view draws them: it knows still where the line was.
        this.#view.update(nothing, pin, 0, true);
      }
      if (place !== this.#place) return;
      if (records !== windows.view.records || end !== windows.view.end) {
        ({ records, end } = windows.view);
        this.emit('index');
      }
      if (this.#going && !windows.seeking) this.#setGoing(null);
    });
    return windows;
  }

  /**
   * The index had not come to this list when it was asked for, so nobody knows whether it is
   * gone. The place stays as it is, with its filter, until that is known.
   */
  #waitForIndex(place: TabPlace, request: NonNullable<TabPlace['opening']>): void {
    place.opening = null;
    place.waiting = request;
    if (place === this.#place) {
      this.emit('filter');
      if (place.file.indexed < 1) this.tell(records.notReadYet);
    }
    // It can have come there meanwhile, and says nothing more then.
    if (place.file.indexed === 1) this.#openReached(place.file, 0);
  }

  #openFailed(place: TabPlace, wanted: Wanted, error: RequestError): void {
    const { code, message, span, link } = error;
    const { filter: text, search } = wanted;
    const isRefused = code === 'filter' || code === 'regex';
    // Another file shows it, so the reason is this one: it stays applied, and this file says why.
    const isHere =
      isRefused &&
      place.isShownElsewhere &&
      (link === 0 ? isSameSearch(place.applied, wanted) : place.applied.filter === text);
    // The search is the first link: see `specOf`.
    if (search.trim() && link === 0 && isRefused && !isHere) {
      this.#searchRefused(place, wanted, message);
      return;
    }
    if (code === 'not_open' && place.scope === this.#scope && this.#newsOf(place)) {
      // The next file has it, and the user nothing to hear of.
      this.#orphan = place.opening;
      this.#wishes.delete(place.scope);
    }
    place.opening = null;
    if (code === 'container_gone' && place.path.length > 0) {
      this.#gone(place);
      return;
    }
    // `not_open`: the file was closed, and `files.updated` tells it.
    if (code === 'disconnected' || code === 'not_open') {
      // Nothing is being applied any more.
      if (place === this.#place) this.emit('filter');
      return;
    }
    this.#wishes.delete(place.scope); // it is answered, and what is wrong is told here
    this.#act(() => {
      const isOnScreen = place === this.#place;
      // Its rows are of what was there before. Only a view is told where the record of the editor is.
      if (isHere && this.#hasOldView(place) && !place.editor) this.#letGo(place);
      if (text && link === undefined && isRefused && !isHere) {
        // It was applied, but it cannot be opened again: it becomes a draft.
        if (!place.windows && place.filter?.text === text) {
          // Unless another text stands there: that one stays.
          if (place.isDraft) this.tell(message);
          else place.draft = text;
          place.filter = null;
        }
        // What was typed meanwhile is another text.
        if (place.draft.trim() === text) {
          const before = place.draft.indexOf(text);
          place.refused = span
            ? { message, start: before + span.start, end: before + span.end }
            : { message };
        }
        // The search that came with it is not refused.
        const isSearchLost = place.filter?.text !== text && !isSearchApplied(place);
        if (!place.windows || isSearchLost || this.#hasOldView(place)) void this.#open(place);
      } else if (!place.windows) {
        place.failed = error;
        if (isOnScreen) {
          this.#view.show(place);
          this.emit('place');
          this.#tellGone();
        } else if (this.#isPart(place)) this.#view.part?.(place);
      } else if (isOnScreen) {
        this.#tellError(error);
      }
      if (isOnScreen) this.emit('filter');
    });
  }

  /** The server has no search with this text. What came with it is applied with the one of before. */
  #searchRefused(place: TabPlace, wanted: Wanted, message: string): void {
    const { opening, filter } = place;
    const { search, searchIn = null } = wanted;
    place.refusedSearch = { search, searchIn, message };
    place.opening = null;
    this.#act(() => {
      if (isSameSearch(place, wanted)) this.#tellSearch(place);
      // It was applied, but cannot be opened again.
      if (filter && isSameSearch(place.applied, wanted)) {
        const { search: _, searchIn: __, ...rest } = filter;
        place.filter = filter.text ? rest : null;
      }
      const next = { ...wanted, ...place.nextSearch };
      const isOpen = this.#isShown(place, next) ? Promise.resolve(true) : this.#open(place, next);
      if (opening) opening.next = isOpen;
      if (place === this.#place) this.emit('filter');
    });
  }

  /** Says why the search in the field is not applied. */
  #tellSearch(place: TabPlace): void {
    if (place !== this.#place || place.canSearch(place)) return;
    const { fieldFault } = place;
    this.tell(fieldFault === null ? viewBar.searchTooLong : told(fieldFault));
  }

  /** A window or a search of a place has failed. */
  #windowFailed(place: TabPlace, windows: Windows, error: RequestError): void {
    if (place.windows !== windows) return;
    const { code } = error;
    if (code === 'not_open') {
      // The file was just swapped. Where the records are now, the end of the save tells.
      if (place.file.pending.saving === null) this.#viewGone(place);
      else this.#refused.add(windows);
    } else if (code === 'container_gone' && place.path.length > 0) this.#gone(place);
    else if (code === 'internal' && place.filter) this.#break(place);
    else if (code === 'disconnected') return;
    else if (this.#isPart(place)) {
      // What cannot be read beyond the rows has a row. That they are old and stay so, only this tells.
      if (windows.isOutdated)
        this.#tellError({ code, message: fileFailed(place.file.info.name, error.message) });
    } else if (place === this.#place) this.#tellError(error);
  }

  // ------------------------------------------------------- what the pass tells

  /** The place whose view it is. */
  #placeOf(view: ViewId): TabPlace | null {
    const places = this.#files.flatMap((file) => file.places);
    return places.find(({ windows }) => windows?.view.id === view) ?? null;
  }

  /** Keeps something about a view that may be the one that is being opened. */
  #keepEarly(view: ViewId, facts: { count?: ViewCount; isBroken?: boolean }): void {
    if (this.#viewsOpening > 0) this.#early.set(view, { ...this.#early.get(view), ...facts });
  }

  #counted(count: ViewCount): void {
    const place = this.#placeOf(count.view);
    if (!place) {
      this.#keepEarly(count.view, { count });
      return;
    }
    place.count = count;
    if (place === this.#place) this.emit('count');
  }

  /** An error that answers no request. */
  #failed(error: ErrorReport): void {
    const said = { code: error.code, message: told(error.message) };
    if (error.view === undefined) {
      this.#tellError(said);
      return;
    }
    const place = this.#placeOf(error.view);
    if (!place) this.#keepEarly(error.view, { isBroken: true });
    else if (error.code === 'internal' && place.filter) this.#break(place);
    else if (place === this.#place) this.#tellError(said);
  }

  /** The pass of a view has ended with a fault. The data view tells it. */
  #break(place: TabPlace): void {
    place.isBroken = true;
    if (place === this.#place) this.emit('filter');
  }

  // ------------------------------------------------------------------ filters

  /** What was typed. Nothing is applied. */
  draftFilter(text: string): void {
    this.#moved();
    const place = this.#place;
    if (!place) return;
    if (text !== place.draft) place.refused = null;
    place.draft = text;
    this.emit('filter');
  }

  /**
   * Applies a text; an empty one removes the filter. `true` when it was applied. A
   * refused text leaves the records and sets `refused`. An applied one goes into the
   * history. The top record stays on top, or the next one that matches, or else the
   * nearest before.
   */
  async setFilter(text: string): Promise<boolean> {
    this.#moved();
    const place = this.#place;
    if (!place) return false;
    this.draftFilter(text);
    place.refused = null;
    const wanted = { ...place.wanted, filter: text.trim() };
    const wish = Symbol('filter');
    this.#wishes.set(place.scope, wish);
    const { joins } = place;
    this.#openOthersAgain(place, wanted);
    const isShown = this.#isShown(place, wanted);
    if (isShown) place.opening = null; // a view that is on its way is not wanted any more
    const isOpen = isShown ? Promise.resolve(true) : this.#open(place, wanted);
    this.#endNews(place, isOpen);
    // Below the stage of a session it is only a part of what is applied.
    const isLost = async () => !(await isOpen) || (joins === null && place.applied.filter !== wanted.filter);
    if (!isShown && (await isLost())) {
      if (this.#wishes.get(place.scope) === wish) this.#tellLost(place, wanted.filter);
      return false;
    }
    if (wanted.filter) this.#remember('filter', wanted.filter);
    return true;
  }

  /**
   * What is applied already is applied again. In the other files of the list, too, it finds what is
   * there now. When it is another one, `#leaveOld` does that.
   */
  #openOthersAgain(place: TabPlace, wanted: Wanted): void {
    if (keyOfWanted(wanted) !== keyOfWanted(place.applied)) return;
    for (const other of this.#shownPlaces) {
      const isOld = other.windows && !other.opening && !this.#isShown(other, wanted);
      if (other !== place && isOld) void this.#open(other, wanted);
    }
  }

  /** Whether the view of a place shows just this, whole and as the records are now. */
  #isShown(place: TabPlace, wanted: Wanted): boolean {
    const { windows, filter, file } = place;
    if (!windows || this.#hasOldView(place) || place.isBroken || place.count?.cancelled) return false;
    // What was counted before is about bytes that may be gone. The server knows.
    if (filter !== null && file.rewrites !== this.#askedAt.get(windows)) return false;
    // Records that were changed since stay listed until the filter is applied again: now.
    const hasKept = filter !== null && file.pending.rev > (this.#openedAt.get(windows) ?? 0);
    return !hasKept && keyOfWanted(wanted) === keyOfWanted(place.applied);
  }

  /**
   * What stands in the search field. It is applied 300 ms after the last key, or with `isNow` at
   * once; an empty one removes the search. `true` when it was applied, `false` also when another
   * text came after it. The filter stays, and the top record as with a filter. A key ends a view
   * that is on its way: the one of this search has its filter.
   *
   * @param searchIn  the one field to look in from now on, `null` for everywhere. Left out: as before
   */
  async setSearch(
    text: string,
    { isNow = false, searchIn }: { isNow?: boolean; searchIn?: SearchIn | null } = {},
  ): Promise<boolean> {
    this.#moved();
    const place = this.#place;
    if (!place) return false;
    const field = searchIn === undefined ? place.searchIn : searchIn;
    const isStill = () => place.search === text && isSameField(place.searchIn, field);
    const isKey = !isStill();
    place.search = text;
    place.searchIn = field;
    if (isNow) this.#search(place);
    else if (isKey) this.#pause(place);
    if (isKey) this.emit('filter');
    let awaited: Promise<boolean> | null = null;
    while (isStill()) {
      const isOpen = place.pause?.isOpen ?? place.opening?.isOpen;
      // The same one again has ended already: to wait for it once more would never end.
      if (!isOpen || isOpen === awaited) return place.canSearch(place) && isSearchApplied(place);
      awaited = isOpen;
      await isOpen;
    }
    return false;
  }

  /** Waits for the next key. */
  #pause(place: TabPlace): void {
    const timer = setTimeout(() => this.#search(place), SEARCH_PAUSE);
    if (place.pause) {
      clearTimeout(place.pause.timer);
      place.pause.timer = timer;
      return;
    }
    let end: Pause['end'] = nothing;
    const isOpen = new Promise<boolean>((resolve) => {
      end = resolve;
    });
    place.pause = { timer, isOpen, end };
  }

  /** Applies the search of a place, with the filter that is there or on its way. */
  #search(place: TabPlace): void {
    const { pause, opening: before } = place;
    this.#tellSearch(place);
    const wanted = this.#nextOf(place);
    // Of a list that is gone nothing is left, and one without a view is opened when somebody looks at it.
    const isSeen = before !== null || place.windows !== null || place === this.#place;
    const isShown = this.#isShown(place, wanted);
    let isOpen: Promise<boolean> | null = null;
    if (isSeen && !isShown) {
      isOpen = this.#open(place, wanted, before ?? {});
      if (before) before.next = isOpen;
      this.#endNews(place, isOpen);
      if (place.pause !== pause) return;
      if (place === this.#place) this.emit('filter');
    } else if (before) {
      // Whoever asked for the old one has what they wanted when it is on the screen already.
      before.next = Promise.resolve(isShown);
      place.opening = null;
    }
    if (isShown) this.#endNews(place, Promise.resolve(true));
    clearTimeout(pause?.timer);
    place.pause = null;
    // Nobody waits for another view any more.
    if (isShown && place === this.#place) this.emit('filter');
    pause?.end(isOpen ?? isSearchApplied(place));
  }

  /** Puts an applied filter, or a query that was exported, into its history. */
  #remember(what: 'filter' | 'query', text: string): void {
    const key = what === 'filter' ? 'historyUse' : 'queryUse';
    this.#changeHistory(what, { key, value: text }).catch((error) => {
      // It counts for this tab, also when it cannot be stored. Only that the user has to
      // make room is told, and once: not again with every filter or export.
      const { code, message } = asError(error);
      if (code !== what || this.#fullHistories.has(what)) return;
      this.#fullHistories.add(what);
      this.tell(message);
    });
  }

  /** The newest filter of a place was not applied, and neither the filter nor the server is the reason. */
  #tellLost(place: TabPlace, wanted: string): void {
    // Without its file, or its container, there is nothing to filter.
    if (!this.#files.some((file) => file.places.includes(place))) return;
    if (!wanted && !place.filter?.text) return; // there was none to remove
    this.tell(filterLost(this.client.state === 'open', !wanted));
  }

  /**
   * `Esc` while a filter is being applied: the view that is on its way is called back.
   * The one of before stays, and the text does not go into the history.
   */
  callBackFilter(): void {
    const place = this.#place;
    const applying = place?.applying ?? null;
    // Opening the applied filter again is nothing to call back. Removing it is.
    if (!place || applying === null || applying === (place.filter?.text ?? '')) return;
    this.#wishes.delete(place.scope);
    place.opening = null;
    // Before the first view there is nothing to stay with, so it is asked for again.
    const isRight = place.windows && !this.#hasOldView(place);
    if (isRight && (place.pause || isSearchApplied(place))) this.emit('filter');
    else void this.#open(place);
  }

  /** `setFilter`, or with `add` the applied filter `and` this text (see `combine`). */
  useCondition(text: string, add: boolean): Promise<boolean> {
    const before = this.place?.filter?.text ?? '';
    return this.setFilter(add ? combine(before, text) : text);
  }

  /**
   * Removes the search and the filter, and keeps the record of this line where it is on the
   * screen.
   */
  async showInContext(line: LineRef): Promise<void> {
    this.#moved();
    const file = this.#placeOfLine(line.file)?.file;
    if (file && file !== this.#active) this.standAt(file);
    const place = this.#place;
    if (!place?.filter) return;
    this.#wishes.delete(place.scope);
    const isOpen = this.#open(place, NOTHING, { held: line });
    this.#endNews(place, isOpen);
    await isOpen;
  }

  /** Stops the count of the view, and with it what still searches for its records. */
  stopCount(): void {
    for (const place of this.#shownPlaces) {
      if (!place.filter) continue;
      place.stopCount();
      place.windows?.stopSearching();
    }
  }

  /** Opens the view again, after a fault or a stopped count, or when its file is another one now. */
  tryAgain(): void {
    for (const place of this.#shownPlaces) {
      const { opening, windows, isBroken, count, failed, file } = place;
      if (opening) continue; // a newer view is on its way
      // Its pass has ended with the file of before, and answers nothing more.
      const isReplaced = windows !== null && file.rewrites !== this.#askedAt.get(windows);
      if (isBroken || count?.cancelled || failed || isReplaced) void this.#open(place);
    }
  }

  /** The draft of the filter popup of a list. It begins with the filter that is applied there. */
  draftOf(place: Place): FilterDraft {
    const own = place as TabPlace;
    if (own.filterDraft) return own.filterDraft;
    const draft: FilterDraft = new FilterDraft({
      // Of a list that is not on the screen it asks when somebody looks at it again.
      analyze: async (text, cursor) => {
        if (own.scope !== this.#place?.scope) return null;
        const answer = await this.#analyze('draft', { text, cursor, tree: true }, ({ code, message }) => {
          if (code === 'disconnected' || code === 'not_open' || code === 'cancelled') return;
          own.unread = { text: draft.text, message };
          if (own.scope === this.#place?.scope) this.emit('filter');
        });
        if (answer) own.unread = null;
        return answer;
      },
      changed: () => {
        this.#noteWords(own);
        if (own.scope === this.#place?.scope) this.emit('filter');
      },
    });
    own.filterDraft = draft;
    void draft.start(own.applied.filter);
    return draft;
  }

  /** The words of the applied filter, when the draft has the same text. */
  #noteWords(place: TabPlace): void {
    const { filterDraft: draft, applied } = place;
    if (!draft?.answer || draft.text.trim() !== applied.filter) return;
    place.known = { filter: applied.filter, words: wordsOf(draft.text, draft.answer.tokens) };
  }

  /** Whether nothing in the draft differs from the applied filter. White space does not count. */
  #isDraftApplied({ filterDraft: draft, applied: { filter }, known }: TabPlace): boolean {
    // A row that waits for its value is in the tree, and not in the text.
    if (!draft || draft.state.is === 'unfinished') return false;
    if (draft.text.trim() === filter) return true;
    return known?.filter === filter && draft.isApplied(known.words) === true;
  }

  /** Another filter was applied. A draft that was as the one before begins anew; any other stays. */
  #followFilter(place: TabPlace, wasApplied: boolean): void {
    const { filterDraft: draft, applied } = place;
    // It was applied from the popup: its steps stay.
    if (draft?.text.trim() === applied.filter) this.#noteWords(place);
    else if (wasApplied) void draft?.start(applied.filter);
  }

  /** The answer for a draft can have been lost: to another list, or with the connection. */
  #askForDraft({ filterDraft: draft }: TabPlace): void {
    if (draft?.text.trim() && (!draft.answer || draft.state.is === 'asking')) void draft.setText(draft.text);
  }

  /** For the text in the input. `null` when a newer call was made or it failed. */
  analyze(text: string, cursor: number): Promise<AnalyzeAnswer | null> {
    return this.#analyze('input', { text, cursor });
  }

  /** `analyze` for a list under a box: it replaces only others of its kind. The answer has no tree. */
  complete(text: string, cursor: number): Promise<AnalyzeAnswer | null> {
    return this.#analyze('list', { text, cursor });
  }

  async #analyze(
    whose: 'input' | 'draft' | 'list',
    asked: { text: string; cursor: number; tree?: true },
    refused: (error: RequestError) => void = () => {},
  ): Promise<AnalyzeAnswer | null> {
    const { place } = this;
    if (!place) return null;
    const newest = Symbol('analyze');
    this.#analyzed.set(whose, newest);
    // An old question that is asked once more would end the newest one.
    const ask = async () =>
      this.#analyzed.get(whose) === newest
        ? this.client.request('analyze', { ...this.#whoseFields(place), ...asked })
        : null;
    const answer = await this.ofList(place, ask).catch((error) => {
      if (this.#analyzed.get(whose) === newest) refused(asError(error));
      return null;
    });
    return this.#analyzed.get(whose) === newest ? answer : null;
  }

  /** Of a query, for the container on screen. `null` when a newer call was made or it failed. */
  async analyzeQuery(text: string, cursor: number, format: ExportFormat): Promise<QueryAnalyzeAnswer | null> {
    const { place } = this;
    if (!place) return null;
    const newest = Symbol('query.analyze');
    this.#analyzedQuery = newest;
    const fields = { file: place.file.info.id, text, cursor, format };
    const ask = async (container: ContainerPath) =>
      this.#analyzedQuery === newest ? this.client.request('query.analyze', { ...fields, container }) : null;
    const answer = await this.ofList(place, ask).catch(() => null);
    return this.#analyzedQuery === newest ? answer : null;
  }

  /** The filters that were used. */
  async history(): Promise<readonly HistoryEntry[]> {
    await this.#askHistories();
    return this.#history;
  }

  /** The queries that were exported. */
  async queries(): Promise<readonly HistoryEntry[]> {
    await this.#askHistories();
    return this.#queries;
  }

  /** Asks the server each time. Without an answer they are the lists that were there last. */
  async #askHistories(): Promise<void> {
    const prefs = await this.client.request('prefs.get', {}).catch(() => null);
    if (prefs) this.#takeHistories(prefs);
  }

  #takeHistories({ history, queries }: Prefs): void {
    this.#history = history;
    this.#queries = queries;
  }

  star(text: string, isStarred: boolean): Promise<void> {
    return this.#askHistoryFor('filter', { key: 'historyStar', value: { text, starred: isStarred } });
  }

  starQuery(text: string, isStarred: boolean): Promise<void> {
    return this.#askHistoryFor('query', { key: 'queryStar', value: { text, starred: isStarred } });
  }

  /** Those with a star stay. */
  clearHistory(): Promise<void> {
    return this.#askHistoryFor('filter', { key: 'historyClear', value: {} });
  }

  /** Those with a star stay. */
  clearQueries(): Promise<void> {
    return this.#askHistoryFor('query', { key: 'queryClear', value: {} });
  }

  /** What the user asks for: a refusal is told. */
  async #askHistoryFor(what: 'filter' | 'query', change: PrefsSet): Promise<void> {
    await this.#changeHistory(what, change).catch((error) => this.#tellError(asError(error)));
  }

  async #changeHistory(what: 'filter' | 'query', change: PrefsSet): Promise<void> {
    await this.client.request('prefs.set', change);
    this.#fullHistories.delete(what);
    this.emit('history');
  }

  /** What was typed for an export. It stays with the container on screen, and in this tab. */
  draftQuery(text: string): void {
    const place = this.#place;
    if (!place || text === place.queryDraft) return;
    this.#moved();
    place.queryDraft = text;
  }

  /**
   * Rejects with a `RequestError`; an aborted `signal` stops the writing. The export may
   * be done by then, so also after an abort this settles with what the server says. A
   * query that was used goes into the history, and stays with the container.
   */
  async exportMatches(
    to: ExportSettings & { path?: string; overwrite?: boolean },
    signal: AbortSignal,
  ): Promise<ExportAnswer> {
    const place = this.#place;
    const fields = { ...this.#exported(to), ...(to.excel && { excel: true }) };
    const answer = await this.client.request('export', fields, signal, { waitsForEnd: true });
    const used = to.query !== undefined && isQuery(to.query) ? to.query : null;
    // The place may be gone by now, with its file or its session. Then the history is not
    // that of the session in which the query was used.
    if (!place || !this.#files.some(({ places }) => places.includes(place))) return answer;
    if (used !== null) this.#remember('query', used);
    if (place.query !== used) {
      place.query = used;
      place.file.isMoved = true;
      this.#isUsed = true;
      this.#saveSoon();
    }
    return answer;
  }

  /**
   * The beginning of what an export with these settings would write. `null` when a newer
   * call was made, which stops this one. Rejects with a `RequestError`.
   */
  async previewExport(settings: ExportSettings): Promise<ExportPreviewAnswer | null> {
    this.#preview?.abort();
    const newest = new AbortController();
    this.#preview = newest;
    try {
      const fields = this.#exported(settings);
      const answer = await this.client.request('export.preview', fields, newest.signal);
      return this.#preview === newest ? answer : null;
    } catch (error) {
      if (this.#preview !== newest) return null;
      throw error;
    } finally {
      if (this.#preview === newest) this.#preview = null; // there is nothing left to stop
    }
  }

  /**
   * The view on screen, and the settings that are not what the server does anyway. The mark
   * for Excel is no part of a preview, so `exportMatches` adds it.
   */
  #exported<T extends ExportSettings>({ guard, excel: _, ...settings }: T) {
    const view = this.#place?.windows?.view.id;
    if (view === undefined) throw new RequestError('not_open', records.notOpen);
    return { view, ...settings, ...(guard === false && { guard }) };
  }

  /** The save has ended without a new file, so it was something else that has closed these views. */
  #lookForGone(file: TabFile): void {
    for (const place of file.places) {
      if (place.windows && this.#refused.has(place.windows)) this.#viewGone(place);
    }
  }

  /** The server has closed a view, because the file was reloaded or saved. */
  #viewGone(place: TabPlace): void {
    this.#act(() => {
      const { file } = place;
      this.changes.dropEditor(file);
      this.#drop(place);
      this.#forgetLate(file);
      this.#forgetChange(file);
      if (file.disk) {
        file.disk = null;
        this.emit('disk');
      }
      if (place === this.#place) this.#show();
      // The sums of the files in view had its records.
      else this.emit('index');
    });
  }

  /** A container is not there any more: the one around it takes its place. */
  #gone(place: TabPlace): void {
    this.#act(() => {
      const { file, path } = place;
      this.#drop(place);
      file.forget(place);
      if (file.place !== place) return;
      const isOnScreen = place === this.#place;
      if (isOnScreen) this.stopGoing();
      file.place = file.placeAt(path.slice(0, -1), this.#depth);
      if (!isOnScreen) return;
      this.#isPartGone = true;
      this.#show();
    });
  }

  /** What the user has to know of the place on the screen, when there is something to see. */
  #tellGone(): void {
    const place = this.#place;
    if (place?.untold) this.tell(place.untold);
    if (place) place.untold = null;
    if (!this.#isPartGone) return;
    this.#isPartGone = false;
    this.tell(records.partGone);
  }

  // ------------------------------------------------------- indexes on fields

  /** The container on the screen, as the requests about indexes name it. */
  #container(): { file: FileId; container: ContainerPath } {
    const place = this.#place;
    if (!place) throw new RequestError('not_open', records.noFileOpen);
    // Another list can stand there now.
    if (place.lost) throw new RequestError('container_gone', records.notReadYet);
    return { file: place.file.info.id, container: place.path };
  }

  /** Paths as in the field list. One that was stopped or has failed goes on. */
  async createIndex(fields: readonly string[]): Promise<void> {
    await this.client.request('index.create', { ...this.#container(), fields: [...fields] });
  }

  async stopIndexes(): Promise<void> {
    await this.client.request('index.stop', this.#container());
  }

  async deleteIndex(fields: readonly string[]): Promise<void> {
    await this.client.request('index.delete', { ...this.#container(), fields: [...fields] });
  }

  /**
   * Of the active file. Its places stay, as after `reload`. `drop`: `Pending.rev` when the user was
   * asked whether its changes may be lost. Rejects with `busy` when that is not what is pending.
   */
  async rebuildIndexes(drop?: number): Promise<void> {
    const { file: id } = this.#container();
    const rev = this.#fileOf(id)?.pending.rev ?? 0;
    const answer = this.client.request('index.rebuild', { file: id, ...(drop !== undefined && { drop }) });
    this.#holdBack(id, answer);
    await answer;
    const file = this.#fileOf(id);
    if (file) this.#act(() => this.#readAgain(file, file.info, rev));
  }

  async #loadIndexes(place: TabPlace): Promise<void> {
    if (this.client.state !== 'open' || place.lost) return;
    const request = Symbol('index.list');
    place.indexesRequest = request;
    try {
      const fields = { file: place.file.info.id, container: place.path };
      const indexes = await this.client.request('index.list', fields);
      if (place.indexesRequest === request) this.#takeIndexes(place, indexes);
    } catch {
      // They stay unknown. What is wrong with the container, the view tells.
    }
  }

  #indexesUpdated(indexes: ContainerIndexes): void {
    const place = this.#fileOf(indexes.file)?.knownPlace(indexes.container);
    if (place) this.#takeIndexes(place, indexes);
  }

  #takeIndexes(place: TabPlace, indexes: ContainerIndexes): void {
    place.indexes = indexes;
    // The row of a file tells what is being built in it, wherever the user looks.
    this.emit(place === this.#place ? 'indexes' : 'index');
  }

  // ----------------------------------------------------------------- profiles

  /** Of a list inside of a file, only that one is in view. */
  #lookAtFields(): void {
    const isWhole = this.#place?.path.length === 0;
    this.#common.look(isWhole ? this.inView.map(({ info }) => info.id) : []);
  }

  /** Whose fields `analyze` offers. The first file is the first one in view, as in the common profile. */
  #whoseFields(place: Place): Pick<Fields<'analyze'>, 'file' | 'container' | 'more'> {
    const [first, ...more] = this.#common.files;
    if (first === undefined) return { file: place.file.info.id, container: place.path };
    return { file: first, container: [], more };
  }

  async #loadProfile(place: TabPlace): Promise<void> {
    if (this.client.state !== 'open' || place.lost) return;
    const request = Symbol('profile.get');
    place.profileRequest = request;
    try {
      const fields = { file: place.file.info.id, container: place.path };
      const profile = await this.client.request('profile.get', fields);
      if (place.profileRequest !== request) return;
      const before = place.profile;
      place.profile = profile;
      // The program tells a tab nothing of what it has answered. Another tab can have had the file
      // read again: then this answer is the only news.
      if (this.#common.isWanted && place.path.length === 0) {
        const isOther = before !== null && !isSameProfile(before, profile);
        if (isOther || this.#common.refused !== null) this.#common.heard(place.file.info.id);
      }
      if (this.isShown(place)) this.emit('profile');
    } catch {
      // The page goes on without a profile. What is wrong with the container, the view tells.
    }
  }

  /**
   * A session names a list in a document by an id, which means nothing to the user. Its
   * name stands in the profile of the document.
   */
  async #loadName({ file, path, lost }: TabPlace): Promise<void> {
    const [id] = path;
    if (lost || id === undefined || file.info.kind !== 'json' || file.hasLabel([id])) return;
    if (this.client.state !== 'open') return;
    const { readings } = file;
    const fields = { file: file.info.id, container: [] };
    const profile = await this.client.request('profile.get', fields).catch(() => null);
    // What stands there now can have another name.
    if (file.readings !== readings) return;
    const member = profile?.members?.find((member) => member.id === id);
    if (!member || file.hasLabel([id])) return;
    file.setLabel([id], member.key);
    if (file === this.#active) this.emit('files');
  }

  #profileReady({ file, container }: ProfileReady): void {
    if (container.length === 0) this.#common.heard(file);
    const place = this.#place;
    if (place && place === this.#fileOf(file)?.knownPlace(container)) this.#loadProfile(place);
  }

  // --------------------------------------------------------- the connection

  #connectionChanged(): void {
    const { client } = this;
    this.#act(() => {
      this.emit('connection');
      if (client.state !== 'open') {
        this.#common.stop();
        this.tallies.lost();
        this.#hasLostViews = true;
        this.#setGoing(null);
        return;
      }
      if (!this.#hasLostViews || !this.#isReady) return;
      this.#hasLostViews = false;
      const before = this.#files.map((file) => {
        const { info, pending, places } = file;
        // After a save no event tells the new state, but the windows do.
        const rev = Math.max(pending.rev, ...places.map(({ windows }) => windows?.rev ?? 0));
        return { file, info, count: pending.count, rev };
      });
      for (const file of this.#files) for (const place of file.places) this.#drop(place);
      const active = this.#active;
      this.#settle();
      this.#held += 1; // another session may be open by now: its places come first
      this.#takeFiles(client.hello?.files ?? []);
      this.#held -= 1;
      for (const { file, ...known } of before) {
        if (this.#files.includes(file)) this.changes.isBack(file, known);
      }
      this.#takeSession(client.hello?.session ?? null, { isBack: true });
      this.#asked = null; // whatever became of it, this is the session now
      if (active && active === this.#active) this.#show();
      else this.#showAny();
      this.#common.again();
      this.#planSave();
    });
  }

  /** The user is back at the page: the server looks whether the file has changed. */
  #focused(): void {
    const now = performance.now();
    if (now - this.#focusedAt < FOCUS_PAUSE) return;
    if (this.#hint(true)) this.#focusedAt = now;
  }

  /**
   * A file that the session calls changed can be read again while another one is on the screen.
   * That its view is gone then, only a question about it tells; and then there is no news left.
   */
  #hintChanged(): void {
    const changed = this.#saved?.changed ?? [];
    for (const place of this.#recent) {
      if (place !== this.#place && changed.includes(place.file.info.path)) this.#hint(false, place);
    }
  }

  /** Sends `view.hint` for the view of a place, if none is named the one on screen. `false`: none. */
  #hint(focus = false, place = this.#place): boolean {
    const windows = place?.windows;
    if (!place || !windows || this.client.state !== 'open') return false;
    const anchor = place.anchor?.id ?? null;
    const fields = { view: windows.view.id, anchor, ...(focus && { focus }) };
    windows.told = anchor;
    const isThere = this.client.request('view.hint', fields).then(
      () => true,
      (error: RequestError) => {
        if (error.code !== 'not_open') return true;
        this.#windowFailed(place, windows, error);
        return false;
      },
    );
    this.changes.trust(place.file, isThere);
    return true;
  }

  // -------------------------------------------------------- folding and look

  toggleFold(line: LineRef, fully = false): void {
    this.#moved();
    const place = this.placeOf(line);
    if (!place) return;
    if (line.kind === 'lazy') {
      this.zoomIn(line);
      return;
    }
    this.#view.update(() => {
      if (fully && line.path.length === 0) place.folds.openFully(line.id);
      else place.folds.setOpen(line.id, line.path, line.kind !== 'open');
    }, line);
  }

  foldAll(expanded: boolean, depth?: number): void {
    const places = this.#shownPlaces;
    if (places.length === 0) return;
    this.#view.update(() => {
      for (const { folds, windows } of places) {
        folds.setAll(expanded, depth);
        windows?.setWhole(expanded);
      }
    });
    this.emit('look');
    if (depth === undefined) return;
    this.#depth = depth;
    this.#store({ key: 'depth', value: Number.isFinite(depth) ? depth : null });
  }

  showInFull(line: LineRef): void {
    this.#view.update(() => this.placeOf(line)?.folds.showInFull(line.id, line.path), line);
  }

  toggleLook(name: 'wrap' | 'colours'): void {
    // Told inside the change: a listener may change how high the rows are.
    this.#view.update(() => {
      this.look[name] = !this.look[name];
      this.emit('look');
    });
    this.#store({ key: name, value: this.look[name] });
  }

  setTheme(theme: Theme): void {
    this.#theme = theme;
    document.documentElement.dataset.theme = theme;
    this.emit('look');
    this.#store({ key: 'theme', value: theme });
  }

  setFilterView(view: FilterView): void {
    if (view === this.#filterView) return;
    this.#filterView = view;
    this.emit('look');
    this.#store({ key: 'filterView', value: view });
  }

  /** The setting counts for this tab, also when it cannot be stored. */
  #store(change: PrefsSet): void {
    this.client.request('prefs.set', change).catch(nothing);
  }

  // ---------------------------------------------------------------- positions

  goTo(target: GoTarget): void {
    this.#moved();
    this.#jumps++;
    const place = this.#place;
    if (!place) return;
    const waits =
      typeof target === 'object' &&
      'number' in target &&
      place.windows?.view.records === null &&
      target.number > place.found;
    this.#setGoing(waits ? { number: target.number } : null);
    if (place.opening) place.opening.isLeft = true;
    this.#view.goTo(target);
  }

  stopGoing(): void {
    if (!this.#going) return;
    this.#setGoing(null);
    this.#place?.windows?.stopSeek();
  }

  #setGoing(going: { number: number } | null): void {
    if (going === this.#going) return;
    this.#going = going;
    this.emit('going');
  }

  // ------------------------------------------------------------ the clipboard

  /**
   * This is the only code that writes to the clipboard. A text that is still to come: call
   * it inside the user's click, and when there is none, its reason is told. Never rejects.
   */
  async copyText(text: string | Promise<string>): Promise<void> {
    let refused: RequestError | null = null;
    try {
      if (typeof text === 'string') {
        await navigator.clipboard.writeText(text);
      } else {
        const coming = text.catch((error) => {
          refused = asError(error);
          throw refused;
        });
        await write(coming);
        await coming; // a clipboard may say yes although there is no text
      }
      this.tell(statusBar.copied);
    } catch {
      if (refused) this.#tellError(refused);
      else this.tell(records.copyRefused);
    }
  }

  /**
   * Copies a record, or the value at `path` in it, up to 16 MiB, with `record.get` and `full`.
   * Call it inside the user's click: the write to the clipboard starts before the answer is there.
   * `value`: a string as its decoded text without quotes, everything else as it is in the file.
   * `json`: always as it is in the file. A broken record is copied as its text.
   * Tells the server's message when it refuses. Never rejects.
   */
  async copyValue(id: RecordId, path: ValuePath, as: 'value' | 'json', file?: FileId): Promise<void> {
    const place = this.#placeOfLine(file);
    if (!place) return;
    const fields = {
      file: place.file.info.id,
      container: place.path,
      record: id,
      ...(path.length > 0 && { path }),
      full: true,
    };
    const text = this.client.request('record.get', fields).then((answer) => {
      const inFile = 'text' in answer ? answer.text : ''; // `full` never gives an outline
      return as === 'value' && answer.valid !== false ? decoded(inFile) : inFile;
    });
    await this.copyText(text);
  }
}

/** Waits until a search for a record has ended. */
function isFound(client: Client, windows: Windows, id: RecordId): Promise<boolean> {
  return new Promise((resolve) => {
    const stops: (() => void)[] = [];
    const look = () => {
      const isThere = windows.record(id) !== null;
      if (!isThere && windows.seeking && client.state === 'open') return;
      for (const stop of stops) stop();
      resolve(isThere);
    };
    stops.push(windows.onChange(look), client.onState(look));
    look();
  });
}

/** Loads a record and those above it, as far as one window goes. `false`: it cannot be shown. */
function isLoaded(client: Client, windows: Windows, id: RecordId): Promise<boolean> {
  return new Promise((resolve) => {
    const stops: (() => void)[] = [];
    const end = (isThere: boolean) => {
      for (const stop of stops) stop();
      resolve(isThere);
    };
    const look = () => {
      if (!windows.record(id)) {
        if (!windows.seeking) end(false);
      } else if (windows.next(id, -1) !== 'pending') {
        end(true);
      }
    };
    stops.push(
      windows.onChange(look),
      windows.onFailure(() => end(windows.record(id) !== null)),
      client.onState(() => end(false)),
    );
    windows.seek({ id }, 1, nothing);
  });
}

/** A string without its quotes and escapes; any other value as it is. */
function decoded(json: string): string {
  if (!json.trimStart().startsWith('"')) return json;
  try {
    return JSON.parse(json) as string;
  } catch {
    return json;
  }
}

/**
 * Writes a text that is still to come. Safari allows a write only inside the click,
 * so it starts at once, with a promise.
 */
async function write(text: Promise<string>): Promise<void> {
  try {
    const blob = text.then((ready) => new Blob([ready], { type: 'text/plain' }));
    blob.catch(nothing); // told through `text`
    await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })]);
  } catch {
    // This browser takes no promise there, or it refuses, and then it does so again.
    await navigator.clipboard.writeText(await text);
  }
}

/** The name of a record in the breadcrumb. */
function labelOf({ key, number, estimate }: ViewRecord): string {
  if (key !== undefined) return key;
  if (number !== null) return records.numbered(number);
  return estimate === undefined ? records.unnumbered : records.about(estimate);
}
