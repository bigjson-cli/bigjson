// The named sessions of the demo server. They are kept in memory. A session holds
// paths, the view that a tab has saved, histories of filters and queries, and indexes on fields.
import type {
  ContainerPath,
  Held,
  HistoryEntry,
  MendHow,
  MissingFile,
  OpenSession,
  SessionFiles,
  SessionId,
  SessionInfo,
  SessionPlace,
  SessionStorage,
  SessionView,
  SessionWanted,
} from '../protocol/index.ts';
import * as files from '../texts/files.ts';
import * as texts from '../texts/sessions.ts';
import * as terminal from '../texts/terminal.ts';
import type { IndexedContainer } from './fieldindexes.ts';
import { Refusal } from './handler.ts';
import { SESSION_INDEX_FILE_BYTES, SESSION_NAME_CHARS, SESSION_UNUSED_AGE } from './limits.ts';
import type { DemoServer, DemoTab } from './server.ts';

/** A session that the demo server starts with. */
export interface DemoSession {
  name: string;
  /** Full paths. One that is no sample is missing when the session is opened. */
  files: readonly string[];
  /** These files wait for a word of the user: "somebody else made this session". */
  held?: readonly string[];
  /** These too, in a session of the user's own: "a link leads out of the project now". */
  links?: readonly string[];
  /** `open`: the server starts with it, and not with all samples. `free`, if absent. */
  state?: SessionInfo['state'];
  view?: SessionView;
  /** These files are said to have changed since the session was used. */
  changed?: readonly string[];
  /** It was used so many milliseconds ago. */
  age?: number;
  /** Made-up bytes: of copies, and of indexes that no file of it needs any more. */
  copies?: number;
  leftover?: number;
}

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
const MB = 1_000_000;

/** Those of the UI reference, section 18. */
export const DEMO_SESSIONS: readonly DemoSession[] = [
  {
    name: 'api errors', // not a text: a name that the user gave
    files: ['/var/log/shop/events-2026-12.jsonl', '/data/exports/users.jsonl'],
    age: 5 * MINUTE,
  },
  // not a text: a name that the user gave
  { name: 'march import', files: ['/data/exports/orders.json'], age: 2 * DAY, leftover: 96 * MB },
  // not a text: a name that the user gave
  { name: 'old audit', files: ['/data/audit.json'], state: 'elsewhere', age: 21 * DAY, copies: 4 * MB },
];

export const FOLDER = '/Users/you/.local/share/bigjson/sessions';
/** What the state of a session takes. */
const STATE_BYTES = 2_048;
/** The index of the records takes a byte for so many of the file. */
const RECORD_INDEX_SHARE = 5_400;

export interface StoredFile {
  path: string;
  /** Why it is not open. `null`: it is, or nobody has tried yet. */
  missing: MissingFile | null;
  /** It waits for a word of the user, and why. */
  held: Held | null;
  indexed: IndexedContainer[];
  /** It is another file now than when the session was used. */
  isChanged: boolean;
}

interface Stored {
  id: SessionId;
  name: string;
  state: 'free' | 'elsewhere' | 'damaged';
  files: StoredFile[];
  view: SessionView;
  history: HistoryEntry[];
  queries: HistoryEntry[];
  usedAt: number;
  copies: number;
  leftover: number;
  /** Its indexes were cleared, and it was not opened since. */
  isCleared: boolean;
}

const NO_VIEW: SessionView = { active: null, places: [] };
/** The files in view, and what narrows them. What is empty is left out, as the program writes it. */
function wantedOf({
  chosen = [],
  wanted,
}: {
  chosen?: string[] | undefined;
  wanted: SessionWanted | undefined;
}) {
  const { search, searchIn, filter } = wanted ?? {};
  return {
    ...(chosen.length > 0 && { chosen: [...new Set(chosen)] }),
    ...(wanted && {
      wanted: {
        ...(search && { search }),
        ...(search && searchIn && { searchIn }),
        ...(filter && { filter }),
      },
    }),
  };
}

/** Where a search looks says nothing without one. */
function searchedPlace({ searchIn, ...place }: SessionPlace): SessionPlace {
  return { ...place, ...(place.search && searchIn && { searchIn }) };
}

/**
 * As `is_of_one_time` in the program: whether the files in view and what narrows them belong to the
 * rest of the view. An older bigjson keeps both, and changes the file on the screen and its filter.
 */
function ofOneTime(view: SessionView): SessionView {
  const { active, places, chosen = [], wanted } = view;
  const whole = places.find(({ file, container }) => file === active && container.length === 0);
  const isSame = active !== null && chosen.includes(active) && wanted !== undefined;
  if (isSame && (whole?.filter ?? '') === (wanted.filter ?? '')) return view;
  return { active, places };
}

/**
 * As `bring_together` in the program, after each change of a view: files move, open and close
 * without a page, and then the file on the screen can be another one. It gets the filter of the
 * files in view, or the view would be taken for one that an older bigjson has changed.
 */
function broughtTogether(view: SessionView): SessionView {
  const { chosen = [], wanted } = view;
  if (!wanted) return view;
  const active = view.active ?? chosen[0] ?? null;
  if (active === null || !chosen.includes(active)) return { ...view, active };
  const { filter = '' } = wanted;
  const said = filter !== '' && { filter };
  const at = view.places.findIndex(({ file, container }) => file === active && container.length === 0);
  const whole = view.places[at];
  if (!whole) {
    const made = said ? [{ file: active, container: [], ...said, fraction: 0 }] : [];
    return { ...view, active, places: [...view.places, ...made] };
  }
  if ((whole.filter ?? '') === filter) return { ...view, active };
  // The stage was about the filter of before.
  const { filter: _, stage: __, ...rest } = whole;
  return { ...view, active, places: view.places.with(at, { ...rest, ...said }) };
}

/** As `keep_anchors` in the program: a page does not say where a stage was left, and then that stays. */
function keepLeft(places: readonly SessionPlace[], before: readonly SessionPlace[]): SessionPlace[] {
  const known = new Map(before.map((place) => [listOf(place), place.stages]));
  return places.map((place) => {
    const old = known.get(listOf(place));
    if (!place.stages || !old) return place;
    const stages = place.stages.map((stage) => {
      const left = old.find(({ id }) => id === stage.id);
      if (!left || stage.anchor || stage.fraction > 0) return stage;
      return { ...stage, ...(left.anchor && { anchor: left.anchor }), fraction: left.fraction };
    });
    return { ...place, stages };
  });
}

/** Says which list of which file it is. */
const listOf = ({ file, container }: SessionPlace): string => JSON.stringify([file, container]);
const nameOf = (path: string): string => path.slice(path.lastIndexOf('/') + 1);
/** Over the capital letters, one by one, as the program does it: two small ones can have the same. */
const folded = (name: string) =>
  [...name].flatMap((letter) => [...letter.toUpperCase()].map((one) => one.toLowerCase())).join('');
const isSameName = (one: string, other: string) => folded(one) === folded(other);
const storedFile = (path: string): StoredFile => ({
  ...{ path, missing: null, held: null, indexed: [] },
  isChanged: false,
});

/** The name of the folder: the letters and digits of the name, and 8 hex digits. */
function folderName(name: string, count: number): SessionId {
  let hash = 0x811c9dc5;
  for (const char of `${count}/${name}`) hash = Math.imul(hash ^ (char.codePointAt(0) ?? 0), 0x01000193);
  const digits = (hash >>> 0).toString(16).padStart(8, '0');
  const words = name.toLowerCase().match(/[a-z0-9]+/g) ?? [];
  return [...(words.length > 0 ? [words.join('-').slice(0, 32)] : []), digits].join('-');
}

export class DemoSessions {
  readonly folder = FOLDER;
  /** An export runs, so that leaving a session is refused without `force`. */
  isExporting: boolean;
  /** Made-up sizes of what lies outside of sessions. */
  readonly outside = { cache: 310 * MB, copies: 12 * MB };
  readonly #server: DemoServer;
  #all: Stored[] = [];
  #current: Stored | null = null;
  #made = 0;
  #switches = 0;
  #lastUse = 0;

  constructor(server: DemoServer, sessions: readonly DemoSession[], isExporting: boolean) {
    this.#server = server;
    this.isExporting = isExporting;
    const now = Date.now();
    for (const {
      name,
      files,
      held = [],
      links = [],
      changed = [],
      state = 'free',
      view = NO_VIEW,
      age = 0,
      ...sizes
    } of sessions) {
      this.#all.push({
        ...{ id: this.#newId(name), name, view, history: [], queries: [], usedAt: now - age },
        state: state === 'open' ? 'free' : state,
        files: files.map((path) => ({
          ...storedFile(path),
          ...{
            held: held.includes(path) ? 'held' : links.includes(path) ? 'link' : null,
            isChanged: changed.includes(path),
          },
        })),
        copies: sizes.copies ?? 0,
        leftover: sizes.leftover ?? 0,
        isCleared: false,
      });
    }
    this.#lastUse = now;
  }

  // ----------------------------------------------------------- what is open

  /** Whether a session is open. */
  get isOpen(): boolean {
    return this.#current !== null;
  }

  /** What holds the histories of the open session. */
  get current(): { history: HistoryEntry[]; queries: HistoryEntry[] } | null {
    return this.#current;
  }

  /** The open session, as the page is told about it. */
  get opened(): OpenSession | null {
    if (!this.#current) return null;
    const { id, name, view, files } = this.#current;
    const missing = files.flatMap((file) => (file.missing ? [file.missing] : []));
    const changed = files.filter((file) => file.isChanged && !file.missing).map(({ path }) => path);
    return { id, name, view, missing, ...(changed.length > 0 && { changed }) };
  }

  /** Another one after each switch: what is asked before one is about what was open then. */
  get openNow(): string {
    return `${this.#switches} ${this.#current?.id}`;
  }

  /** What the open session keeps about a file. */
  fileAt(path: string): StoredFile | null {
    return this.#current?.files.find((file) => file.path === path) ?? null;
  }

  /** A file was opened: it belongs to the open session. Says whether it was missing there. */
  added(path: string): boolean {
    const known = this.fileAt(path);
    if (!known) this.#current?.files.push(storedFile(path));
    const wasMissing = Boolean(known?.missing);
    if (known) Object.assign(known, { missing: null, held: null });
    return wasMissing;
  }

  /** The user has read a file again, and knows it. */
  readAgain(path: string): void {
    const file = this.fileAt(path);
    if (file) file.isChanged = false;
  }

  /**
   * A file was saved: what the session knows of it goes along, its indexes are built again.
   * The records have other ids, so a place keeps only its share of the bytes.
   */
  followSave(from: string, to: string, follow: (container: ContainerPath) => ContainerPath | null): void {
    const session = this.#current;
    const file = this.fileAt(from);
    if (!session || !file) return;
    // What was at the new path is another file now.
    session.files = session.files.filter((other) => other === file || other.path !== to);
    Object.assign(file, { path: to, isChanged: false });
    file.indexed = file.indexed.flatMap(({ path, fields }) => {
      const now = follow(path);
      const again = fields.map(({ names }) => ({
        names,
        state: 'building' as const,
        step: 0,
        builtAt: null,
      }));
      return now ? [{ path: now, run: null, fields: again }] : [];
    });
    const { active, places, chosen, wanted } = session.view;
    session.view = broughtTogether({
      active: active === from ? to : active,
      ...wantedOf({ chosen: chosen?.map((path) => (path === from ? to : path)), wanted }),
      places: places.flatMap((place) => {
        if (place.file !== from) return place.file === to ? [] : [place];
        const container = follow(place.container);
        if (!container) return [];
        const { anchor: _, stages, ...rest } = place;
        const settled = stages?.map(({ anchor: __, ...stage }) => stage);
        return [{ ...rest, file: to, container, ...(settled && { stages: settled }) }];
      }),
    });
  }

  /** A file was closed: the session has it no longer. */
  removed(path: string): void {
    const session = this.#current;
    if (!session) return;
    session.files = session.files.filter((file) => file.path !== path);
    const { active, places, chosen, wanted } = session.view;
    session.view = broughtTogether({
      active: active === path ? null : active,
      ...wantedOf({ chosen: chosen?.filter((file) => file !== path), wanted }),
      places: places.filter(({ file }) => file !== path),
    });
  }

  /** `id` is the session that the tab means. It may not have heard yet that another one is open. */
  save(view: SessionView, id?: SessionId): void {
    if (!this.#current) throw new Refusal('no_session', texts.noneOpen);
    if (id !== undefined && id !== this.#current.id) return;
    const { files, view: old } = this.#current;
    const open = new Set(this.#server.files.map(({ path }) => path));
    const isKnown = (path: string) => open.has(path) && files.some((file) => file.path === path);
    const isMissing = (path: string) => files.some((file) => file.path === path && file.missing);
    // The trees in the same three steps as in the program.
    const { stages } = this.#server;
    const places = keepLeft(stages.fill(view).places.map(searchedPlace), old.places).filter(({ file }) =>
      isKnown(file),
    );
    const named = new Set(places.map(({ file }) => file));
    const lists = new Set(places.map(listOf));
    // A tab never names a file that is missing, and it can have missed that one was
    // opened. So the places of a file that it does not name stay. Nor does it name a list
    // that only another tab has shown: it stays when it has a tree.
    const others = old.places
      .map((place) => stages.putInto(place))
      .filter((place) => !named.has(place.file) || (place.stages?.length && !lists.has(listOf(place))));
    const all = stages.addMissing([...places, ...others]);
    const active = view.active !== null && isKnown(view.active) ? view.active : null;
    this.#current.view = broughtTogether({
      active: active ?? (old.active !== null && isMissing(old.active) ? old.active : null),
      ...wantedOf({ chosen: view.chosen?.filter(isKnown), wanted: view.wanted }),
      places: all.filter((place) => files.some(({ path }) => path === place.file)),
    });
  }

  // ------------------------------------------------------- opening, leaving

  /** Says whether anything has changed. */
  open(id: SessionId | null, force: boolean, tab?: DemoTab): boolean {
    const next = id === null ? null : this.#usable(id);
    if (next === this.#current) return false;
    this.#leave(force, tab);
    this.#switchTo(next);
    return true;
  }

  /** Opens a session at the start of the server. */
  openByName(name: string): void {
    const found = this.#all.find((session) => isSameName(session.name, name));
    if (found) this.#switchTo(found);
  }

  create(given: string, files: SessionFiles, force: boolean, tab?: DemoTab): void {
    const name = this.#freeName(given);
    const before = this.#current;
    if (files === 'none') this.#leave(force, tab);
    const { history, queries } = before ?? this.#server.prefs;
    const made: Stored = {
      ...{ id: this.#newId(name), name, state: 'free', files: [], view: NO_VIEW, copies: 0, leftover: 0 },
      history: history.filter(({ starred }) => starred),
      queries: queries.filter(({ starred }) => starred),
      usedAt: this.#now(),
      isCleared: false,
    };
    this.#all.push(made);
    if (files === 'none') {
      this.#switchTo(made);
      return;
    }
    // Nothing is closed. The fields are indexed anew.
    made.files = before ? copyOf(before.files) : this.#server.files.map(({ path }) => storedFile(path));
    if (before) made.view = before.view;
    this.#current = made;
    this.#server.fields.resume();
  }

  #switchTo(next: Stored | null): void {
    if (this.#current) this.#current.usedAt = this.#now();
    this.#switches += 1;
    // Without a session, so that closing a file takes it out of none.
    this.#current = null;
    for (const { id } of this.#server.files) this.#server.closeFile(id);
    this.#current = next;
    if (!next) return;
    next.usedAt = this.#now();
    next.isCleared = false;
    next.view = ofOneTime(next.view);
    for (const file of next.files) this.#openFile(file, file.path);
    this.#server.fields.resume();
  }

  /** Opens a file of the session, or notes why that cannot be done. */
  #openFile(file: StoredFile, path: string): boolean {
    file.missing = null;
    if (file.held) {
      const message = file.held === 'link' ? files.linkLeadsOut : files.madeByAnother;
      file.missing = { path: file.path, name: nameOf(file.path), why: file.held, message };
      return false;
    }
    try {
      this.#server.openFile(path);
      return true;
    } catch (error) {
      if (!(error instanceof Refusal)) throw error;
      const { code: why, message } = error;
      file.missing = { path: file.path, name: nameOf(file.path), why, message };
      return false;
    }
  }

  mend(paths: readonly string[], how: MendHow, to: string | undefined): void {
    const session = this.#current;
    if (!session) throw new Refusal('no_session', texts.noneOpen);
    if ((to !== undefined) !== (how === 'move') || (how === 'move' && paths.length !== 1)) {
      throw new Refusal('bad_request', terminal.messageUnreadable(texts.pathOnlyWithMove));
    }
    const files = paths.map((path) => {
      const file = session.files.find((known) => known.path === path && known.missing);
      if (!file) throw new Refusal('not_found', texts.notMissing);
      return file;
    });
    const isOpen = (path: string) => this.#server.files.some((open) => open.path === path);
    for (const file of files) {
      if (how === 'remove') {
        this.removed(file.path);
        continue;
      }
      file.held = null;
      const path = how === 'move' && to !== undefined ? to : file.path;
      if (isOpen(path)) {
        this.removed(file.path);
      } else if (this.#openFile(file, path) && path !== file.path) {
        const { active, places, chosen, wanted } = session.view;
        session.view = broughtTogether({
          active: active === file.path ? path : active,
          ...wantedOf({ chosen: chosen?.map((one) => (one === file.path ? path : one)), wanted }),
          places: places.map((place) => (place.file === file.path ? { ...place, file: path } : place)),
        });
        file.path = path;
      }
    }
    this.#server.fields.resume();
  }

  // ------------------------------------------------------- the list of them

  /** The one that was used last comes first. */
  list(): SessionInfo[] {
    return this.#sorted().map((session) => {
      const { id, usedAt } = session;
      // What a damaged one has in it, nobody can read.
      const files = session.state === 'damaged' ? [] : session.files;
      const { recordIndexes, fieldIndexes, copies, name, state } = this.#storageOf(session);
      return {
        ...{ id, name, state, usedAt, files: files.length },
        first: files.slice(0, 3).map(({ path }) => nameOf(path)),
        piped: 0,
        bytes: recordIndexes + fieldIndexes + copies + STATE_BYTES,
      };
    });
  }

  /** Says whether it is the open one. */
  rename(id: SessionId, given: string): boolean {
    const name = this.#freeName(given, this.#find(id));
    const session = this.#usable(id);
    session.name = name;
    return session === this.#current;
  }

  duplicate(id: SessionId, given: string): SessionId {
    this.#find(id);
    const name = this.#freeName(given);
    const session = this.#usable(id);
    const { view, history, queries, copies } = session;
    const made: Stored = {
      ...{ id: this.#newId(name), name, state: 'free', view, copies, leftover: 0 },
      files: copyOf(session.files),
      history: [...history],
      queries: [...queries],
      usedAt: this.#now(),
      isCleared: true, // they are built when it is opened
    };
    this.#all.push(made);
    return made.id;
  }

  delete(id: SessionId): void {
    const session = this.#find(id);
    if (session === this.#current) {
      throw new Refusal('busy', texts.isOpen(session.name));
    }
    if (session.state !== 'damaged') this.#usable(id);
    this.#all = this.#all.filter((other) => other !== session);
  }

  // ---------------------------------------------------------------- storage

  storage(): SessionStorage[] {
    return this.#sorted().map((session) => this.#storageOf(session));
  }

  /** Bytes of indexes that nobody needs. */
  get unused(): number {
    return this.#all.reduce((sum, session) => {
      const { recordIndexes, fieldIndexes } = this.#storageOf(session);
      // `recordIndexes` has what is left over.
      return sum + (this.#isUnused(session) ? recordIndexes + fieldIndexes : session.leftover);
    }, 0);
  }

  clearUnused(): void {
    for (const session of this.#all) {
      session.leftover = 0;
      if (!this.#isUnused(session)) continue;
      session.isCleared = true;
      session.files = copyOf(session.files); // the fields are indexed again when it is opened
    }
  }

  #isUnused(session: Stored): boolean {
    const isFree = session.state === 'free' && session !== this.#current;
    return isFree && this.#lastUse - session.usedAt > SESSION_UNUSED_AGE;
  }

  #storageOf(session: Stored): SessionStorage {
    const { id, name, state, usedAt, files, copies, leftover } = session;
    const isDamaged = state === 'damaged';
    const sum = (sizes: number[]) => sizes.reduce((all, size) => all + size, 0);
    const recordIndexes = session.isCleared
      ? 0
      : sum(files.map(({ path }) => this.recordIndexBytes(this.#server.sizeOf(path))));
    const fieldIndexes = sum(files.map((file) => this.#server.fields.bytesOf(file)));
    return {
      ...{ id, name: isDamaged ? id : name, state: session === this.#current ? 'open' : state, usedAt },
      ...{ recordIndexes: recordIndexes + leftover, fieldIndexes, copies },
    };
  }

  /** What the index of the records of a container takes in a session. */
  recordIndexBytes(size: number): number {
    return size < SESSION_INDEX_FILE_BYTES ? 0 : Math.round(size / RECORD_INDEX_SHARE);
  }

  // ----------------------------------------------------------------- checks

  #sorted(): Stored[] {
    return this.#all.toSorted((a, b) => b.usedAt - a.usedAt);
  }

  #find(id: SessionId): Stored {
    const session = this.#all.find((known) => known.id === id);
    if (!session) throw new Refusal('not_found', texts.noSuchSession);
    return session;
  }

  /** A session that can be opened or changed here. */
  #usable(id: SessionId): Stored {
    const session = this.#find(id);
    if (session.state === 'elsewhere') {
      throw new Refusal('session_busy', texts.openElsewhere(session.name));
    }
    if (session.state === 'damaged') {
      throw new Refusal('session_damaged', texts.cannotBeRead(id, texts.noFormat));
    }
    return session;
  }

  /** The name without white space around it. `itself` may have it already. */
  #freeName(given: string, itself?: Stored): string {
    const name = given.trim();
    if (name === '' || [...name].length > SESSION_NAME_CHARS || /[/\\\p{Cc}]/u.test(name)) {
      throw new Refusal('bad_name', texts.nameLength(SESSION_NAME_CHARS));
    }
    const isTaken = this.#all.some((other) => other !== itself && isSameName(other.name, name));
    if (isTaken) throw new Refusal('exists', texts.nameTaken(name));
    return name;
  }

  /**
   * Before all files are closed: one question with every reason.
   * Without a tab nobody is asked about changes.
   */
  #leave(force: boolean, tab?: DemoTab): void {
    const { pending } = this.#server;
    if (tab) pending.mayLeave(tab, force, this.isExporting);
    else if (!force && this.isExporting) throw new Refusal('busy', texts.exportRunning);
    pending.stopSaves();
    this.isExporting = false;
  }

  #newId(name: string): SessionId {
    this.#made += 1;
    return folderName(name, this.#made);
  }

  /** No two uses are at the same time, so the order is certain. */
  #now(): number {
    this.#lastUse = Math.max(Date.now(), this.#lastUse + 1);
    return this.#lastUse;
  }
}

/**
 * The files with the names of their indexed fields. The indexes themselves are built
 * anew, and nobody can tell whether the files have changed.
 */
function copyOf(files: readonly StoredFile[]): StoredFile[] {
  return files.map((file) => ({
    ...file,
    isChanged: false,
    indexed: file.indexed.map(({ path, fields }) => ({
      path,
      run: null,
      fields: fields.map(({ names }) => ({ names, state: 'building', step: 0, builtAt: null })),
    })),
  }));
}
