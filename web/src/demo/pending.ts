// The pending changes of the demo server. It holds its records in memory, so nothing has to be
// read, and a step is made in one go; `overlay.ts` says how a record looks after them. The
// rules of the texts are those of the program, by the cases of
// `crates/bigjson-core/tests/edits/cases.json`.
import type {
  BulkAction,
  BulkPreviewAnswer,
  BulkSample,
  BulkWhere,
  Change,
  ChangeEntry,
  ChangeListAnswer,
  ContainerPath,
  FileId,
  RecordId,
  ValuePath,
} from '../protocol/index.ts';
import type { Text } from '../text.ts';
import * as editing from '../texts/editing.ts';
import * as files from '../texts/files.ts';
import * as filters from '../texts/filters.ts';
import * as quitting from '../texts/quitting.ts';
import * as sessionTexts from '../texts/sessions.ts';
import * as terminal from '../texts/terminal.ts';
import { type DemoRecord, wholeText } from './containers.ts';
import {
  act,
  actOf,
  applied,
  faultOf,
  indentOf,
  isSameButForSpace,
  pathOf,
  respaced,
  type Style,
  styleOf,
  valueIn,
} from './edits.ts';
import { Refusal } from './handler.ts';
import {
  BULK_CHANGES,
  BULK_PREVIEW,
  CHANGE_LIST,
  CHANGE_TEXT_BYTES,
  CHANGE_TEXT_CHARS,
  LIMITS,
  PENDING_CHANGES,
  TESTED_BYTES,
  TOUCHED_IDS,
} from './limits.ts';
import {
  type Cursor,
  type DemoRow,
  type DemoRows,
  type Effect,
  gone,
  type Insert,
  isAmong,
  type Key,
  KeySet,
  Overlay,
  type Place,
  type Target,
  valueAt,
  type What,
} from './overlay.ts';
import { TESTED_AT_ONCE } from './passes.ts';
import { EACH, type Step } from './query.ts';
import type { DemoFile, DemoServer, DemoTab, DemoView } from './server.ts';
import { utf8Length, wellFormed } from './text.ts';

/** A change of the list. */
interface Listed {
  entry: ChangeEntry;
  effects: Effect[];
  /** The new record that it makes, or changes. */
  isInsert: boolean;
  about: RecordId | null;
  /** About what it takes in memory. */
  bytes: number;
}

/** What undo takes back in one go. */
interface Made {
  added: readonly Listed[];
  removed: readonly Listed[];
}

/** The changes of one file. */
class FileChanges {
  overlay: Overlay;
  /** Oldest first. */
  list: Listed[] = [];
  undo: Made[] = [];
  redo: Made[] = [];
  /** Those for undo and redo included. */
  bytes = 0;
  /** No number is used twice, also not after a save or a reload: each change has raised `rev`. */
  lastSeq: number;
  lastNew = 0;
  /** The `rev` with which this state of the file began. Its ids lead to the records of now since then. */
  readonly firstRev: number;
  /** The rows of the containers that somebody has asked for since the last step. */
  readonly rows = new Map<string, DemoRows>();
  /** The containers whose profile somebody has asked for. */
  readonly profiled = new Map<string, ContainerPath>();

  constructor(file: DemoFile) {
    this.overlay = new Overlay(file.root);
    this.firstRev = file.rev;
    this.lastSeq = file.rev;
  }
}

export interface Answered<T> {
  answer: T;
  /** Tells the tabs, after the answer. */
  tell: () => void;
}
const quiet = () => {};

const refused = (text: Text) => new Refusal('change_refused', text);
const isDeletedText = () => refused(editing.isDeleted);
/** The id of a record of the file, or of a new one. */
export const IS_ID = /^(?:\d+|(?:\d+|start)\+\d+)$/;
const badId = (place: string) => new Refusal('bad_id', files.badId(place));
// not a text: only a page with a fault asks for a bulk change without a filter
const noFilter = () => new Refusal('bad_request', terminal.messageUnreadable('no filter'));
const tooLarge = (bytes: number, limit: number) => new Refusal('too_large', files.tooLarge(bytes, limit));

/** Without the white space around it. A value on one line stays as it was typed. */
function trimmed(text: string): string {
  const { from, to } = valueIn(text);
  return text.slice(from, to);
}

/** The value to which a path leads is not there: the program names it by the last step. */
const badPath = (path: ValuePath) => {
  const last = path.at(-1);
  return badId(last === undefined ? '[]' : cut(typeof last === 'string' ? wellFormed(last) : `${last}`));
};

/** Nothing can be changed in a record that is marked deleted. */
function checkAround({ unit, index }: Place): void {
  if (index === null ? unit.isDeleted : unit.now(index)?.isDeleted) throw isDeletedText();
}

/** What a change takes besides its texts. */
const CHANGE_BYTES = 256;

function cut(text: string): string {
  // Two units are at most one character.
  const start = [...text.slice(0, 2 * CHANGE_TEXT_CHARS + 2)];
  return start.length > CHANGE_TEXT_CHARS ? `${start.slice(0, CHANGE_TEXT_CHARS).join('')}…` : text;
}

function checkText(text: string): void {
  const bytes = utf8Length(text);
  if (bytes > CHANGE_TEXT_BYTES) throw tooLarge(bytes, CHANGE_TEXT_BYTES);
}

function checkJson(text: string): void {
  checkText(text);
  const fault = faultOf(text);
  if (fault) throw refused(editing.notJson(fault));
}

/** What a tab was asked before the files were to be closed. */
interface Asked {
  /** `null`: a yes without a question before it. */
  openNow: string | null;
  /** The `rev` of each file with changes. */
  files: ReadonlyMap<FileId, number>;
  /** The same of those that are being saved. */
  saves: ReadonlyMap<FileId, number>;
  /** It was asked about the export that runs, too. */
  isExport: boolean;
}

/** The yes of a page that was asked nothing. */
const YES: Asked = { openNow: null, files: new Map(), saves: new Map(), isExport: true };

/** Why the user is asked before all files are closed. */
interface Reason {
  /** The question, when it is the only one. */
  alone: Text;
  /** Its part of the sentence about several. The first is never the export, which begins small. */
  fact: Text;
}

/** One sentence that names all of them, as the program says it. */
function questionAbout(reasons: readonly Reason[]): Text {
  const [first, ...others] = reasons as [Reason, ...Reason[]];
  const last = others.pop();
  if (!last) return first.alone;
  const before = others.reduce((all, { fact }) => quitting.listed(all, fact), first.fact);
  const how = others.length === 0 ? sessionTexts.loseBoth : quitting.loseAll;
  return quitting.asked(quitting.andLast(before, last.fact), how);
}

/**
 * Is told of the records of a whole file that a step has touched, and gives what tells its tab.
 * `null`: all of them are others now, or the file is closed.
 */
export type Follower = (file: FileId, touched: KeySet | null) => (() => void) | undefined;

export class DemoPending {
  /** Who looks after files without a view. */
  readonly followers = new Set<Follower>();
  readonly #server: DemoServer;
  readonly #files = new Map<FileId, FileChanges>();
  readonly #asked = new WeakMap<DemoTab, Asked>();

  constructor(server: DemoServer) {
    this.#server = server;
  }

  #of(file: DemoFile): FileChanges {
    let changes = this.#files.get(file.info.id);
    if (!changes) {
      changes = new FileChanges(file);
      this.#files.set(file.info.id, changes);
    }
    return changes;
  }

  // ------------------------------------------------------------ what is there

  count(file: DemoFile): number {
    return this.#files.get(file.info.id)?.list.length ?? 0;
  }

  /** The records of a container as they look now. Throws a `Refusal` when it is not there. */
  rowsOf(file: DemoFile, path: ContainerPath): DemoRows {
    const { overlay, rows } = this.#of(file);
    const key = JSON.stringify(path);
    let known = rows.get(key);
    if (!known) {
      known = overlay.rowsOf(overlay.place(path));
      rows.set(key, known);
    }
    return known;
  }

  /** The same, and a container that a change has taken away is refused. */
  rowsThere(file: DemoFile, path: ContainerPath): DemoRows {
    this.#server.checkReached(file, path);
    const rows = this.rowsOf(file, path);
    if (rows.isGone) throw gone();
    return rows;
  }

  /** The records of this moment, for a reader that takes its time. */
  copyOf(file: DemoFile, path: ContainerPath): DemoRows {
    const copy = this.#of(file).overlay.copy();
    return copy.rowsOf(copy.place(path));
  }

  /**
   * Throws `not_open` when a page has seen a record, or a change, before the file was read again or
   * saved: the same id can be another record by now. A step since then does not matter. `rev`: that
   * of the answer in which it was; a page that does not say it is taken at its word.
   */
  checkSeen(file: DemoFile, rev: number | undefined): void {
    if (typeof rev === 'number' && rev < this.#of(file).firstRev) {
      throw new Refusal('not_open', files.listNotOpen);
    }
  }

  overlayOf(file: DemoFile): Overlay {
    return this.#of(file).overlay;
  }

  list(file: DemoFile, before = Number.POSITIVE_INFINITY): ChangeListAnswer {
    const { list, undo, redo } = this.#of(file);
    const wanted = list.filter(({ entry }) => entry.seq < before);
    const older = Math.max(0, wanted.length - CHANGE_LIST);
    return {
      changes: wanted
        .slice(older)
        .map((one) => (this.#rests(list, one) ? { ...one.entry, rests: true } : one.entry)),
      ...(older > 0 && { older }),
      rev: file.rev,
      undoable: undo.length > 0,
      redoable: redo.length > 0,
    };
  }

  /** Whether the value or the record is gone to which a change belongs, so that a save leaves it out. */
  #rests(list: readonly Listed[], { entry, effects, about }: Listed): boolean {
    const [effect] = effects;
    if (!effect) return false;
    if (entry.kind !== 'bulk') return restsNow(effect);
    if (isListGone(effect)) return true;
    const records = effect.inner?.records ?? effect.records;
    if (!(records instanceof KeySet)) return false;
    const isDelete = effect.what.do === 'delete';
    // What it has deleted itself is no reason: it does that.
    if (isDelete && records.size > records.news.size) return false;
    const made = new Set(isDelete ? list.flatMap((one) => (one.isInsert ? [one.about] : [])) : []);
    for (const id of records.news) if (isDelete ? made.has(id) : isRecordThere(effect, id)) return false;
    for (const index of records.positions()) if (isRecordThere(effect, index)) return false;
    return about === null;
  }

  /** The path in the file of a value that is shown in a record. */
  find(file: DemoFile, container: ContainerPath, record: RecordId, path: ValuePath): ContainerPath {
    const { overlay } = this.#of(file);
    const place = overlay.place(container);
    const rows = this.rowsThere(file, container);
    const cursor = rows.find(record);
    if (!cursor) throw badId(record);
    const found = overlay.pathInFile(place, cursor.id ?? cursor.index, path);
    if (!found) throw gone();
    return found;
  }

  /** Somebody has asked for a profile, so it is told when there is a better one. */
  noteProfile(file: DemoFile, path: ContainerPath): void {
    this.#of(file).profiled.set(JSON.stringify(path), path);
  }

  tellProfiles(file: DemoFile): void {
    // That of the file is always taken.
    const profiled = new Map([...this.#of(file).profiled, ['[]', []]]);
    for (const container of profiled.values()) {
      this.#server.sendToAll({ ev: 'profile.ready', file: file.info.id, container });
    }
  }

  // ----------------------------------------------------------- before a loss

  /** Throws `busy` when changes would be lost of which `drop` does not know. */
  mayBeDropped(file: DemoFile, drop: number | undefined): void {
    if (file.saving) throw new Refusal('saving', editing.waitForSave);
    const count = this.count(file);
    if (count > 0 && drop !== file.rev) {
      throw new Refusal('busy', editing.wouldBeLost(count, file.info.name));
    }
  }

  /**
   * Before all files are closed: one question that names every reason. `force` says yes to
   * what this tab was asked, and to nothing else. Without a question before it, the yes of a
   * page can only be for the export.
   */
  mayLeave(tab: DemoTab, force: boolean, isExporting: boolean): void {
    const { openNow } = this.#server.sessions;
    const known = force ? (this.#asked.get(tab) ?? YES) : null;
    const isAbout = known !== null && (known.openNow === null || known.openNow === openNow);
    const open = this.#server.files.map(({ id }) => this.#server.file(id));
    const saves = open.filter(({ saving }) => saving);
    const unsaved = open.filter((file) => !file.saving && this.count(file) > 0);
    const reasons: Reason[] = [];
    const [save, ...otherSaves] = saves;
    if (save) {
      const { name } = save.info;
      const all = quitting.nameAndOthers(name, otherSaves.length);
      const isOne = otherSaves.length === 0;
      const fact = isOne ? quitting.isSaved(name) : quitting.areSaved(all);
      const withChanges = isOne ? editing.stopSaveAndSwitch(name) : quitting.stopAllAndSwitch(all);
      // A save as can be under way without any change.
      const isChanged = saves.some((file) => this.count(file) > 0);
      reasons.push({ alone: isChanged ? withChanges : quitting.asked(fact, quitting.stopAndSwitch), fact });
    }
    const [first, ...others] = unsaved;
    if (first) {
      const { name } = first.info;
      reasons.push(
        others.length > 0
          ? {
              alone: editing.discardAllAndSwitch(name, others.length),
              fact: quitting.haveChanges(quitting.nameAndOthers(name, others.length)),
            }
          : { alone: editing.discardAndSwitch(name), fact: quitting.hasChanges(name) },
      );
    }
    if (isExporting) {
      reasons.push({ alone: sessionTexts.exportRunning, fact: quitting.anExportRuns });
    }
    if (reasons.length === 0) return;
    // Who wants a save to be stopped knows that its changes are lost.
    const isSaveKnown = ({ info, rev }: DemoFile) => known?.saves.get(info.id) === rev;
    const isKnown = (file: DemoFile) => isSaveKnown(file) || known?.files.get(file.info.id) === file.rev;
    if (isAbout && saves.every(isSaveKnown) && unsaved.every(isKnown) && (known.isExport || !isExporting)) {
      return;
    }
    const revs = (all: DemoFile[]) => new Map(all.map(({ info, rev }) => [info.id, rev]));
    this.#asked.set(tab, { openNow, files: revs(unsaved), saves: revs(saves), isExport: isExporting });
    throw new Refusal('busy', questionAbout(reasons));
  }

  stopSaves(): void {
    for (const { id } of this.#server.files) this.#server.file(id).saving?.stop();
  }

  /** The changes of a file are gone: it is closed, was read again, or was saved. */
  forget(id: FileId): void {
    const old = this.#files.get(id);
    this.#files.delete(id);
    if (this.#server.has(id)) {
      const file = this.#server.file(id);
      file.rev += 1;
      for (const [key, path] of old?.profiled ?? []) this.#of(file).profiled.set(key, path);
    }
    for (const follow of this.followers) follow(id, null);
  }

  // ------------------------------------------------------------------- steps

  #mayStep(file: DemoFile): FileChanges {
    if (file.saving) throw new Refusal('saving', editing.waitForSave);
    if (file.onDisk === 'changed') throw new Refusal('changed', files.changed);
    return this.#of(file);
  }

  /** Throws a `Refusal`. `seq` 0: only the spacing would have changed. */
  add(file: DemoFile, change: Change, view: DemoView | null): Answered<{ seq: number; id?: RecordId }> {
    const changes = this.#mayStep(file);
    const seq = changes.lastSeq + 1;
    const made =
      change.kind === 'bulk'
        ? view && this.#bulk(file, view, change.action, seq)
        : this.#single(file, changes, change, seq);
    if (!made) return { answer: { seq: 0 }, tell: quiet };
    const { pendingBytes } = this.#server;
    let bytes = made.bytes;
    for (const one of this.#files.values()) bytes += one.bytes;
    if (changes.list.length >= PENDING_CHANGES || bytes > pendingBytes) throw refused(editing.noRoom);
    changes.lastSeq = seq;
    if (made.isInsert) changes.lastNew += 1;
    for (const { added } of changes.redo) for (const { bytes } of added) changes.bytes -= bytes;
    changes.redo = [];
    changes.bytes += made.bytes;
    const step: Made = { added: [made], removed: [] };
    changes.undo.push(step);
    const id = made.isInsert ? made.about : null;
    return { answer: { seq, ...(id !== null && { id }) }, tell: this.#follow(file, changes, step) };
  }

  /** Gives what tells the tabs. */
  step(
    file: DemoFile,
    step: 'undo' | 'redo' | 'discard' | { undo: number } | { revert: number },
  ): () => void {
    const changes = this.#mayStep(file);
    if (typeof step === 'object' && 'undo' in step) {
      // Only the step that has made this change. One that has reverted changes has made none.
      const [made] = changes.undo.at(-1)?.added ?? [];
      if (made?.entry.seq !== step.undo) throw refused(editing.noSuchChange);
      return this.step(file, 'undo');
    }
    if (step === 'undo') {
      const last = changes.undo.pop();
      if (!last) return quiet;
      changes.redo.push(last);
      return this.#follow(file, changes, { added: last.removed, removed: last.added });
    }
    if (step === 'redo') {
      const last = changes.redo.pop();
      if (!last) return quiet;
      changes.undo.push(last);
      return this.#follow(file, changes, last);
    }
    let removed = [...changes.list];
    if (step !== 'discard') {
      const reverted = changes.list.find(({ entry }) => entry.seq === step.revert);
      if (!reverted) throw refused(editing.noSuchChange);
      // What was made of a new record goes with it.
      const isAbout = ({ about }: Listed) => reverted.isInsert && about === reverted.about;
      removed = changes.list.filter((one) => one === reverted || isAbout(one));
    }
    if (removed.length === 0) return quiet;
    const made: Made = { added: [], removed };
    changes.undo.push(made);
    for (const { added } of changes.redo) for (const { bytes } of added) changes.bytes -= bytes;
    changes.redo = [];
    return this.#follow(file, changes, made);
  }

  /** Takes a step in and brings all views on the file up to date. Gives what tells the tabs. */
  #follow(file: DemoFile, changes: FileChanges, step: Made): () => void {
    const { overlay } = changes;
    const moved = [...step.added, ...step.removed];
    const effects = moved.flatMap((one) => one.effects);
    const views = [...this.#server.tabs].flatMap((tab) =>
      [...tab.views.values()].filter((view) => view.file === file),
    );
    // Each container that somebody looks at, and those in which the changes were made.
    const paths = new Map<string, ContainerPath>([['[]', []]]);
    for (const { path } of views) paths.set(JSON.stringify(path), path);
    for (const { entry } of moved) paths.set(JSON.stringify(entry.container), entry.container);
    let copy: Overlay | null = null;
    const looks = [...paths].map(([key, path]) => {
      const place = overlay.place(path);
      const look = new Look(place, effects);
      const here = views.filter((view) => JSON.stringify(view.path) === key);
      const before = look.before(overlay.rowsOf(place));
      for (const { kept } of here) {
        if (!kept || before.size === 0) continue;
        // Many are looked at later, when the records are others.
        if (before.size > TESTED_AT_ONCE) copy ??= overlay.copy();
        const read = copy ?? overlay;
        kept.note(before, read.rowsOf(read.place(path)));
      }
      const news = [...before.news].filter((id) => overlay.rowsOf(place).newRow(id));
      return { place, look, here, news: new Set(news), wasGone: overlay.rowsOf(place).isGone };
    });

    const wasPending = changes.list.length > 0;
    // The newest first: of new records at one place it goes without a look at the others.
    for (const { effects } of step.removed.toReversed()) {
      for (const effect of effects) effect.unit.change(effect, false);
    }
    for (const { effects } of step.added) for (const effect of effects) effect.unit.change(effect, true);
    const removed = new Set(step.removed);
    while (removed.delete(changes.list.at(-1) as Listed)) changes.list.pop();
    if (removed.size > 0) changes.list = changes.list.filter((one) => !removed.has(one));
    const last = changes.list.at(-1)?.entry.seq ?? 0;
    const isInOrder = step.added.every(({ entry }) => entry.seq > last);
    for (const one of step.added) changes.list.push(one);
    if (!isInOrder) changes.list.sort((a, b) => a.entry.seq - b.entry.seq);
    changes.rows.clear();
    file.rev += 1;
    // Nothing is pending any more, by "Discard all" or because the only change was reverted.
    const isSettled = changes.list.length === 0 && changes.undo.length > 0 && changes.redo.length === 0;

    const ids = new Set<RecordId>();
    let areFew = true;
    const reports: (() => void)[] = [];
    for (const { place, look, here, news, wasGone } of looks) {
      const rows = overlay.rowsOf(place);
      const touched = look.after(rows);
      areFew &&= touched.size <= TOUCHED_IDS;
      // All of a list that somebody looks at has gone, or has come back.
      areFew &&= here.length === 0 || rows.isGone === wasGone;
      // Of a list that nobody looks at no record is named, but of the file itself.
      if (areFew && (here.length > 0 || rows === overlay.root))
        for (const id of idsOf(touched, rows, news)) ids.add(id);
      for (const { kept, count } of here) {
        if (isSettled) kept?.settle();
        if (count) reports.push(count.follow(touched));
      }
      if (rows === overlay.root) {
        for (const follow of this.followers) reports.push(follow(file.info.id, touched) ?? quiet);
      }
    }

    const { undo, redo, list } = changes;
    const { rev } = file;
    const isBulk = moved.some(({ entry }) => entry.kind === 'bulk');
    const facts = { count: list.length, rev, undoable: undo.length > 0, redoable: redo.length > 0 };
    const touched = areFew && ids.size <= TOUCHED_IDS ? [...ids] : null;
    return () => {
      this.#server.sendToAll({ ev: 'changes.updated', file: file.info.id, ...facts, touched });
      if (wasPending !== list.length > 0) this.#server.tellFiles();
      for (const report of reports) report();
      if (isBulk) this.tellProfiles(file);
    };
  }

  // ----------------------------------------------------------- one record

  #single(
    file: DemoFile,
    changes: FileChanges,
    change: Exclude<Change, { kind: 'bulk' }>,
    seq: number,
  ): Listed | null {
    const { overlay } = changes;
    const { container } = change;
    if ('text' in change) checkText(change.text);
    if ('to' in change) checkText(change.to);
    const named = change.kind === 'insert' ? change.after : change.id;
    if (named !== null && !IS_ID.test(named)) throw badId(named);
    this.#server.checkReached(file, container);
    const place = overlay.place(container);
    checkAround(place);
    const rows = overlay.rowsOf(place);
    if (rows.isGone) throw gone();
    if (change.kind === 'insert' || change.kind === 'duplicate') {
      return this.#insert(file, changes, change, place, rows, seq);
    }

    const cursor = rows.find(change.id);
    const row = cursor && rows.rowAt(cursor);
    if (!row) throw badId(change.id);
    if (row.state === 'deleted') throw isDeletedText();
    const { key, record } = row;
    const facts = { container, id: change.id, number: this.#numberOf(file, container, rows, key) };
    const listed = (entry: ChangeEntry, effects: Effect[], bytes = 0, target = key): Listed => ({
      ...{ entry, effects, isInsert: false, about: typeof target === 'string' ? target : null },
      bytes: CHANGE_BYTES + bytes,
    });
    if (change.kind === 'delete') {
      return listed({ seq, kind: 'delete', ...facts }, [effectOn(place, key, { do: 'delete' }, seq)]);
    }

    const path = change.kind === 'replace' ? [] : change.path;
    if (path.length > 0 && record.valid === false) throw refused(editing.isBroken);
    // An item of a long list is a record of that list.
    const list = place.index === null && typeof key === 'number' ? place.unit.listNow(key) : null;
    const [position, ...inItem] = path;
    if (list && position !== undefined) {
      const item = typeof position === 'number' ? list.keyAt(position) : null;
      const itemRow = item === null ? null : list.row(item);
      if (!itemRow) throw badPath(path);
      if (change.kind === 'rename' && inItem.length === 0) throw badPath([]);
      const at = { unit: list, index: null, inner: null };
      const made = this.#edit(change, inItem, at, list, itemRow, seq, true);
      if (!made) return null;
      const entry = { ...made.entry, ...facts, kind: change.kind, path } as ChangeEntry;
      return listed(entry, [made.effect], made.bytes, itemRow.key);
    }
    const made = this.#edit(change, path, place, rows, row, seq);
    return made && listed({ ...made.entry, ...facts } as ChangeEntry, [made.effect], made.bytes);
  }

  /** A new text or a new name in a record. `null`: nothing would change but the spacing. */
  #edit(
    change: Extract<Change, { kind: 'set' | 'rename' | 'replace' }>,
    path: ValuePath,
    place: Place,
    rows: DemoRows,
    { key, record }: DemoRow,
    seq: number,
    /** The change names a long list and a value in it. The item with that value is a record here only. */
    isInList = false,
  ) {
    const last = path.at(-1);
    if (change.kind === 'rename') {
      const to = wellFormed(change.to);
      const nth = change.nth ?? undefined;
      if (last === undefined) {
        if (record.key === undefined) throw badPath([]);
        // The id says which one it is. A number of another one does not belong to it.
        if (nth !== undefined && nth !== nthOf(rows, key as number, record.key)) throw badPath([record.key]);
        if (record.key === to) return null;
        if (rows.hasMember(to)) throw new Refusal('exists', editing.nameTaken);
        const entry = { seq, kind: 'rename', path, before: cut(record.key), after: cut(to) };
        return { entry, effect: effectOn(place, key, { do: 'key', to }, seq), bytes: utf8Length(to) };
      }
      if (!valueAt(record.text, path)) throw badPath(path);
      if (typeof last !== 'string') throw badPath([]);
      if (!valueAt(record.text, path, undefined, nth)) throw badPath(path);
      if (wellFormed(last) === to) return null;
      if (valueAt(record.text, [...path.slice(0, -1), to])) throw new Refusal('exists', editing.nameTaken);
      const entry = { seq, kind: 'rename', path, before: cut(last), after: cut(to) };
      const target = targetOf(place, key, path, nth);
      const isOne = nth !== undefined;
      const what: What = { do: 'act', path, act: { do: 'rename', to, ...(isOne && { isOne }) }, target };
      return { entry, effect: effectOn(place, key, what, seq), bytes: utf8Length(to) };
    }

    if (last === undefined) {
      checkJson(change.text);
      const isBroken = record.valid === false;
      // Of a list that is too large for a text only the start is compared, and shown.
      const before = wholeText(record) ?? record.text;
      if (!isBroken && isSameButForSpace(before, change.text)) return null;
      const style = isInList ? IN_LIST : styleAt(place, record, leadOf(place, key, rows));
      const text =
        isInList && !/[\r\n]/.test(change.text) ? trimmed(change.text) : respaced(change.text, style);
      const entry = {
        ...{ seq, kind: 'replace' },
        before: cut(before),
        after: cut(text),
      };
      return { entry, effect: effectOn(place, key, { do: 'replace', text }, seq), bytes: utf8Length(text) };
    }
    const value = valueAt(record.text, path);
    // Only a bulk change adds a member that is not there.
    if (!value) throw badPath(path);
    checkJson(change.text);
    const before = record.text.slice(value.from, value.to);
    const styleOfValue = () =>
      styleBefore(
        record.text,
        value.from,
        isInList ? IN_LIST : styleAt(place, record, leadOf(place, key, rows)),
      );
    if (isSameButForSpace(before, change.text)) return null;
    const text = /[\r\n]/.test(change.text) ? respaced(change.text, styleOfValue()) : trimmed(change.text);
    const entry = { seq, kind: 'set', path, before: cut(before), after: cut(text) };
    const target = targetOf(place, key, path);
    const what: What = { do: 'act', path, act: { do: 'set', text }, target };
    return { entry, effect: effectOn(place, key, what, seq), bytes: utf8Length(text) };
  }

  #insert(
    file: DemoFile,
    changes: FileChanges,
    change: Extract<Change, { kind: 'insert' | 'duplicate' }>,
    place: Place,
    rows: DemoRows,
    seq: number,
  ): Listed {
    if (rows.container.kind === 'object') throw refused(editing.isObject);
    const after = change.kind === 'insert' ? change.after : change.id;
    const cursor = after === null ? null : rows.find(after);
    const row = cursor && rows.rowAt(cursor);
    if (after !== null && !row) throw badId(after);
    const anchor = cursor?.index ?? -1;
    let text: string;
    if (change.kind === 'insert') {
      checkJson(change.text);
      const beside = row ?? (rows.container.count > 0 ? rows.at(0) : null);
      const lead = place.unit.container.form === 'lines' ? null : leadBehind(place, anchor);
      text = respaced(change.text, beside ? styleAt(place, beside.record, lead) : { isWide: false });
    } else {
      if (row?.state === 'deleted') throw isDeletedText();
      if (row?.record.valid === false) throw refused(editing.isBroken);
      text = row?.record.text ?? '';
      const bytes = utf8Length(text);
      if (bytes > LIMITS.duplicate) throw tooLarge(bytes, LIMITS.duplicate);
    }
    const before = anchor < 0 ? 'start' : rows.container.record(anchor).id;
    const id = `${before}+${changes.lastNew + 1}`;
    const { container } = change;
    const siblings = changes.overlay.placeNew(id, container, anchor, row?.key ?? null);
    const insert: Insert = { do: 'insert', id, siblings, anchor, text };
    changes.overlay.origins.set(id, insert);
    const number = anchor < 0 ? null : this.#numberOf(file, container, rows, anchor);
    const { unit, index, inner } = place;
    const effect: Effect =
      index === null || !inner
        ? { seq, unit, records: id, what: insert }
        : { seq, unit, records: index, inner: { place: inner, records: id }, what: insert };
    return {
      entry: { seq, kind: change.kind, container, id, number, after: cut(text) },
      effects: [effect],
      ...{ isInsert: true, about: id },
      bytes: CHANGE_BYTES + utf8Length(text),
    };
  }

  /** `null`: it is not known yet. Of a new record that of the one which it follows. */
  #numberOf(file: DemoFile, path: ContainerPath, rows: DemoRows, key: Key): number | null {
    const index = typeof key === 'number' ? key : (rows.find(key)?.index ?? -1);
    const known = this.#server.index(file, path, rows.container);
    return index >= 0 && index < known.records ? index + 1 : null;
  }

  // ----------------------------------------------------------- many records

  #bulk(file: DemoFile, view: DemoView, action: BulkAction, seq: number): Listed | null {
    const { overlay, list } = this.#of(file);
    const { path: container, count, spec } = view;
    if (view.file !== file) throw new Refusal('not_open', files.listNotOpen);
    if (!count || spec?.mode !== 'filter') throw noFilter();
    const fields = readAction(action);
    const set = count.freeze();
    if (!set) throw new Refusal('counting', editing.stillCounting);
    if (list.filter(({ entry }) => entry.kind === 'bulk').length >= BULK_CHANGES) {
      throw refused(editing.tooManyBulk);
    }
    this.#server.checkReached(file, container);
    const place = overlay.place(container);
    checkAround(place);
    if (overlay.rowsOf(place).isGone) throw gone();
    if (set.size === 0) return null;
    const { text } = spec;
    // Blanks alone are no search.
    const within = spec.within?.filter((link) => !link.search || link.text.trim() !== '');
    const where: BulkWhere = {
      mode: 'filter',
      text: cut(text),
      ...(within?.length && { within: within.map((link) => ({ ...link, text: cut(link.text) })) }),
    };
    const shown = Object.fromEntries(Object.entries(action).map(([name, value]) => [name, cut(value)]));
    return {
      entry: { seq, kind: 'bulk', container, action: shown as BulkAction, where, count: set.size },
      effects: bulkEffects(place, set, action, fields, seq),
      ...{ isInsert: false, about: null },
      bytes: CHANGE_BYTES + set.bytes + utf8Length(JSON.stringify(action)),
    };
  }

  /** What a bulk change would do, as far as the records are counted. */
  preview(view: DemoView, action: BulkAction): BulkPreviewAnswer {
    const { count, file, path } = view;
    if (!count) throw noFilter();
    const fields = readAction(action);
    this.#server.checkReached(file, path);
    const rows = this.rowsOf(file, path);
    const set = count.counted();
    const first: Cursor[] = [];
    for (const index of set.positions()) {
      if (first.push({ index, id: null }) === BULK_PREVIEW) break;
    }
    const news = [...set.news].flatMap((id) => rows.find(id) ?? []);
    const nth = ({ index, id }: Cursor) => (id === null ? -1 : rows.newsAfter(index).indexOf(id));
    const samples = [...first, ...news]
      .sort((a, b) => a.index - b.index || nth(a) - nth(b))
      .slice(0, BULK_PREVIEW)
      .flatMap((cursor): BulkSample[] => {
        const row = rows.rowAt(cursor);
        if (!row) return [];
        const number = cursor.id === null ? this.#numberOf(file, path, rows, row.key) : null;
        return [{ id: row.id, number, ...sampleOf(row.record.text, action, fields) }];
      });
    const complete = count.freeze() !== null;
    const isLimited = complete && action.op !== 'delete';
    return { count: set.size, complete, ...(isLimited && { tooLarge: count.large }), samples };
  }
}

// ----------------------------------------------------------------- what is touched

/** What some changes touch in a container that somebody looks at. */
class Look {
  readonly #touched: KeySet;
  /** Of a container inside a record: nobody knows before how it looks after. */
  #inside: Map<Key, string> | null = null;

  constructor({ unit, index }: Place, effects: readonly Effect[]) {
    const sets = effects.flatMap(({ unit: at, records, inner, what }): (KeySet | Key)[] => {
      if (at.parent?.unit === unit && index === null) return [at.parent.index];
      if (at !== unit) return [];
      if (index === null) return [what.do === 'insert' && !inner ? what.id : records];
      if (isAmong(records, index)) this.#inside = new Map();
      return [];
    });
    const [first] = sets;
    if (sets.length === 1 && first instanceof KeySet) {
      this.#touched = first;
      return;
    }
    this.#touched = new KeySet();
    for (const one of sets) {
      if (!(one instanceof KeySet)) this.#touched.add(one);
      else for (const key of [...one.positions(), ...one.news]) this.#touched.add(key);
    }
  }

  /** The records that may be touched. */
  before(rows: DemoRows): KeySet {
    if (!this.#inside) return this.#touched;
    this.#inside = looksOf(rows);
    const all = new KeySet();
    for (const key of this.#inside.keys()) all.add(key);
    return all;
  }

  after(rows: DemoRows): KeySet {
    if (!this.#inside) return this.#touched;
    const now = looksOf(rows);
    for (const [key, look] of this.#inside) if (now.get(key) !== look) this.#touched.add(key);
    for (const key of now.keys()) if (!this.#inside.has(key)) this.#touched.add(key);
    return this.#touched;
  }
}

/** How each record of a container looks. */
function looksOf(rows: DemoRows): Map<Key, string> {
  const looks = new Map<Key, string>();
  const note = ({ key, state, record }: DemoRow) =>
    looks.set(key, JSON.stringify([state, record.key, record.text]));
  for (let index = 0; index < rows.container.count; index++) note(rows.at(index));
  for (const row of rows.news()) note(row);
  return looks;
}

/** The ids of records. Of the new ones those that were there before, or are there now. */
function* idsOf(touched: KeySet, rows: DemoRows, before: ReadonlySet<RecordId>): Generator<RecordId, void> {
  for (const index of touched.positions()) yield rows.container.record(index).id;
  for (const id of touched.news) if (before.has(id) || rows.newRow(id)) yield id;
}

// ----------------------------------------------------------------------- effects

function effectOn({ unit, index, inner }: Place, key: Key, what: What, seq: number): Effect {
  if (index === null || !inner) return { seq, unit, records: key, what };
  return { seq, unit, records: index, inner: { place: inner, records: key }, what };
}

/**
 * The value to which a path leads now, so that a change stays with it. `nth`: which of the members
 * with the last name of the path.
 */
function targetOf({ unit, index, inner }: Place, key: Key, path: ValuePath, nth?: number): Target {
  const origin = unit.originOf(path, index ?? key, inner, key, nth);
  if (!origin) throw gone();
  return { origin };
}

/** The list of a change is gone, or the record around it. */
function isListGone({ unit, records, inner }: Effect): boolean {
  if (unit.isGone) return true;
  return inner !== undefined && unit.now(records as Key)?.has(inner.place) === false;
}

/** Whether a record of the list of a change is there, and not marked deleted. */
function isRecordThere({ unit, records, inner }: Effect, key: Key): boolean {
  if (!inner) return typeof key === 'string' ? unit.newRow(key) !== null : !unit.now(key)?.isDeleted;
  const now = unit.now(records as Key);
  return now ? now.inside(inner.place, key) !== null : typeof key === 'number';
}

/** The same for the change of one record. */
function restsNow(effect: Effect): boolean {
  const { unit, records, inner, what } = effect;
  if (isListGone(effect)) return true;
  if (what.do === 'insert') return !isRecordThere(effect, what.id);
  // It says itself that its record goes.
  if (what.do === 'delete') return false;
  if (!isRecordThere(effect, (inner?.records ?? records) as Key)) return true;
  if (what.do !== 'act' || !what.target) return false;
  return unit.now(records as Key)?.has(what.target) === false;
}

/** The path of a bulk action. Throws a `Refusal`. */
function readAction(action: BulkAction): readonly Step[] {
  if (action.op === 'delete') return [];
  checkText(action.path);
  const path = pathOf(action.path);
  if (!path) throw refused(filters.expectedFieldPath);
  if (action.op === 'set') checkJson(action.text);
  if (action.op === 'rename') checkText(action.to);
  return path;
}

function bulkEffects(
  place: Place,
  set: KeySet,
  action: BulkAction,
  path: readonly Step[],
  seq: number,
): Effect[] {
  const { unit, index, inner } = place;
  if (action.op === 'delete') {
    const what: What = { do: 'delete' };
    return index === null || !inner
      ? [{ seq, unit, records: set, what }]
      : [{ seq, unit, records: index, inner: { place: inner, records: set }, what }];
  }
  const own = actOf(action);
  // One text for all records: it has to fit into a line.
  if (own.do === 'set') own.text = respacedForAll(own.text);
  const what: What = { do: 'act', path, act: own };
  if (index !== null && inner) {
    return [{ seq, unit, records: index, inner: { place: inner, records: set }, what }];
  }
  const effects: Effect[] = [{ seq, unit, records: set, what }];
  if (unit.container.form !== 'object' || own.do !== 'set' || path.length > 0) return effects;
  // A long list has no text for an edit, and no path leads into it: only all of it can be set.
  // One that is too large for a filter to read stays as it is.
  const { text } = own;
  for (const at of set.positions()) {
    if (!unit.listNow(at) || unit.at(at).record.bytes > TESTED_BYTES) continue;
    effects.push({ seq, unit, records: at, what: { do: 'replace', text } });
  }
  return effects;
}

const respacedForAll = (text: string): string =>
  /[\r\n]/.test(text) ? respaced(text, { isWide: false }) : trimmed(text);

/** The value that a bulk action is about, before and after it. */
function sampleOf(
  text: string,
  action: BulkAction,
  path: readonly Step[],
): Pick<BulkSample, 'before' | 'after'> {
  if (action.op === 'delete') return { before: cut(text.trim()), after: null };
  // Of a path with `[]` the whole array.
  const each = path.indexOf(EACH);
  const steps = each < 0 ? path : path.slice(0, each);
  const shown = (record: string) => {
    const value = fieldAt(record, steps);
    return value === null ? null : cut(value);
  };
  const own = actOf(action);
  if (own.do === 'set') own.text = respacedForAll(own.text);
  return { before: shown(text), after: shown(applied(text, act(text, path, own))) };
}

function fieldAt(text: string, steps: readonly Step[]): string | null {
  if (faultOf(text)) return null;
  let value = text.trim();
  for (const step of steps) {
    if (step === EACH) break;
    let at = step;
    if (typeof at === 'number' && at < 0) {
      const list = JSON.parse(value) as unknown;
      at += Array.isArray(list) ? list.length : 0;
    }
    const place = valueAt(value, [at]);
    if (!place) return null;
    value = value.slice(place.from, place.to);
  }
  return value;
}

// ------------------------------------------------------------------------ texts

/** Which of the records with a name one is, from 1. */
function nthOf(rows: DemoRows, at: number, name: string): number {
  let nth = 0;
  for (let index = 0; index <= at; index++) {
    const { state, record } = rows.at(index);
    if (state !== 'deleted' && record.key === name) nth += 1;
  }
  return nth;
}

/** What the line begins with, in the file, on which something in a record starts. */
function leadInFile({ unit, inner }: Place, at: number): string {
  const start = unit.container.form === 'array' ? '    ' : '  ';
  const before = inner?.text.slice(0, at) ?? '';
  const line = before.lastIndexOf('\n');
  return indentOf(line < 0 ? start + before : before.slice(line + 1));
}

/** The same for a new record behind that at `anchor`, -1 for the start of the list. */
function leadBehind(place: Place, anchor: number): string {
  const { inner } = place;
  const separator = inner?.separatorAt(anchor) ?? '';
  const line = separator.lastIndexOf('\n');
  if (line >= 0) return indentOf(separator.slice(line + 1));
  return leadInFile(place, (anchor < 0 ? inner?.from : inner?.children[anchor]?.start) ?? 0);
}

/** What the line of a record begins with. `null`: it is in a file of lines. */
function leadOf(place: Place, key: Key, rows: DemoRows): string | null {
  if (place.unit.container.form === 'lines') return null;
  if (typeof key === 'string') return leadBehind(place, rows.find(key)?.index ?? -1);
  return leadInFile(place, place.inner?.children[key]?.start ?? 0);
}

/** A text without a `:` and a `,` of its own. */
const tellsNothing = (text: string): boolean => !/[:,]/.test(text.replace(/"(?:[^"\\]|\\.)*"/gs, ''));

/** The spacing of a record. One that tells nothing has that of the list around it. */
function styleAt(place: Place, record: DemoRecord, lead: string | null): Style {
  const own = styleOf(record.text, lead);
  const { inner } = place;
  const isKnown = 'indent' in own || own.isWide || record.valid === false || !tellsNothing(record.text);
  if (isKnown || (lead === null && !inner)) return own;
  // The members of a sample and the items of a long list stand on lines of their own.
  const around: Style = inner
    ? styleOf(inner.text.slice(inner.from, inner.to), lead === null ? null : leadInFile(place, inner.from))
    : { indent: '  ', base: '', lineEnd: '\n' };
  if (!('indent' in around)) return around;
  // Each record on a line of its own, and nothing more.
  return around.indent === '' ? { isWide: false } : { ...around, base: lead ?? '' };
}

/** The spacing of a value in a long list, each item of which begins a line. */
const IN_LIST: Style = { indent: '  ', base: '    ', lineEnd: '\n' };

/** The spacing of a new value at a place in a record: its lines begin like the one on which it stands. */
function styleBefore(text: string, at: number, style: Style): Style {
  if (!('indent' in style)) return style;
  const line = text.lastIndexOf('\n', at - 1);
  return line < 0 ? style : { ...style, base: indentOf(text.slice(line + 1)) };
}
