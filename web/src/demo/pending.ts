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
  /** All changes were discarded. */
  isDiscard?: boolean;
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
  /** No number is used twice, also not after a save or a reload. */
  lastSeq = 0;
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
const badId = (place: string) => new Refusal('bad_id', files.badId(place));
const tooLarge = (bytes: number, limit: number) => new Refusal('too_large', files.tooLarge(bytes, limit));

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
  /** The `rev` of each file with changes. */
  files: Map<FileId, number>;
  saves: Set<FileId>;
  /** It was asked about the export that runs, too. */
  isExport?: boolean;
}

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

export class DemoPending {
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
    for (const container of this.#of(file).profiled.values()) {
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
    const asked = this.#asked.get(tab);
    const known = force ? asked : undefined;
    const open = this.#server.files.map(({ id }) => this.#server.file(id));
    const saves = open.filter(({ saving }) => saving);
    const unsaved = open.filter((file) => !file.saving && this.count(file) > 0);
    const reasons: Reason[] = [];
    let isNew = false;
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
      isNew = !saves.every(({ info }) => known?.saves.has(info.id));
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
      isNew ||= !unsaved.every(({ info, rev }) => known?.files.get(info.id) === rev);
    }
    if (isExporting) {
      reasons.push({ alone: sessionTexts.exportRunning, fact: quitting.anExportRuns });
      isNew ||= !(force && (!asked || asked.isExport));
    }
    if (isNew) {
      this.#asked.set(tab, {
        files: new Map(unsaved.map(({ info, rev }) => [info.id, rev])),
        saves: new Set(saves.map(({ info }) => info.id)),
        isExport: isExporting,
      });
      throw new Refusal('busy', questionAbout(reasons));
    }
    this.#asked.delete(tab);
  }

  stopSaves(): void {
    for (const { id } of this.#server.files) this.#server.file(id).saving?.stop();
  }

  /** The changes of a file are gone: it is closed, was read again, or was saved. */
  forget(id: FileId): void {
    const old = this.#files.get(id);
    this.#files.delete(id);
    if (!old || !this.#server.has(id)) return;
    const file = this.#server.file(id);
    file.rev += 1;
    const { lastSeq, lastNew } = old;
    Object.assign(this.#of(file), { lastSeq, lastNew });
    for (const [key, path] of old.profiled) this.#of(file).profiled.set(key, path);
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
  step(file: DemoFile, step: 'undo' | 'redo' | 'discard' | { revert: number }): () => void {
    const changes = this.#mayStep(file);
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
    const made: Made = { added: [], removed, isDiscard: step === 'discard' };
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
    const paths = new Map<string, ContainerPath>();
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
      return { place, look, here };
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

    const ids = new Set<RecordId>();
    let areFew = true;
    const reports: (() => void)[] = [];
    for (const { place, look, here } of looks) {
      const rows = overlay.rowsOf(place);
      const touched = look.after(rows);
      areFew &&= touched.size <= TOUCHED_IDS;
      if (areFew) for (const id of idsOf(touched, rows, overlay)) ids.add(id);
      for (const { kept, count } of here) {
        if (step.isDiscard) kept?.settle();
        if (count && touched.size > 0) reports.push(count.follow(touched));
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
    this.#server.checkReached(file, container);
    const place = overlay.place(container);
    const around = place.index === null ? place.unit.isDeleted : place.unit.now(place.index)?.isDeleted;
    if (around) throw isDeletedText();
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
      if (!itemRow || (change.kind === 'rename' && inItem.length === 0)) throw badId(change.id);
      const at = { unit: list, index: null, inner: null };
      const made = this.#edit(change, inItem, at, list, itemRow, seq);
      if (!made) return null;
      return listed({ ...made.entry, ...facts, path } as ChangeEntry, [made.effect], made.bytes, itemRow.key);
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
    { key, record, id }: DemoRow,
    seq: number,
  ) {
    const last = path.at(-1);
    if (change.kind === 'rename') {
      const to = wellFormed(change.to);
      const nth = change.nth ?? undefined;
      if (last === undefined) {
        if (record.key === undefined) throw badId(id);
        // The id says which one it is. A number of another one does not belong to it.
        if (nth !== undefined && nth !== nthOf(rows, key as number, record.key)) throw badId(id);
        if (record.key === to) return null;
        if (hasMember(rows, to)) throw new Refusal('exists', editing.nameTaken);
        const entry = { seq, kind: 'rename', path, before: cut(record.key), after: cut(to) };
        return { entry, effect: effectOn(place, key, { do: 'key', to }, seq), bytes: utf8Length(to) };
      }
      const owner = valueAt(record.text, path.slice(0, -1));
      if (typeof last !== 'string' || !owner || !valueAt(record.text, path, undefined, nth)) throw badId(id);
      if (wellFormed(last) === to) return null;
      if (valueAt(record.text, [...path.slice(0, -1), to])) throw new Refusal('exists', editing.nameTaken);
      const entry = { seq, kind: 'rename', path, before: cut(last), after: cut(to) };
      const target = targetOf(place, key, path, { ...(nth !== undefined && { nth }) });
      const isOne = nth !== undefined;
      const what: What = { do: 'act', path, act: { do: 'rename', to, ...(isOne && { isOne }) }, target };
      return { entry, effect: effectOn(place, key, what, seq), bytes: utf8Length(to) };
    }

    checkJson(change.text);
    const { kind } = change;
    if (last === undefined) {
      const isBroken = record.valid === false;
      // Of a list that is too large for a text only the start is compared, and shown.
      const before = wholeText(record) ?? record.text;
      if (!isBroken && isSameButForSpace(before, change.text)) return null;
      const text = respaced(change.text, styleAt(place, key, record));
      const entry = {
        seq,
        kind,
        ...(kind === 'set' && { path }),
        before: cut(before.trim()),
        after: cut(text),
      };
      return { entry, effect: effectOn(place, key, { do: 'replace', text }, seq), bytes: utf8Length(text) };
    }
    const value = valueAt(record.text, path);
    const owner = valueAt(record.text, path.slice(0, -1));
    // A name that its object does not have is added.
    const isNew = !value && typeof last === 'string' && owner && record.text[owner.from] === '{';
    if (!value && !isNew) throw badId(id);
    const before = value ? record.text.slice(value.from, value.to) : '';
    if (value && isSameButForSpace(before, change.text)) return null;
    const { from, to } = valueIn(change.text);
    const text = /[\r\n]/.test(change.text)
      ? respaced(change.text, styleIn(place, key, record, value?.from ?? owner?.from ?? 0))
      : change.text.slice(from, to);
    const entry = { seq, kind, path, before: cut(before), after: cut(text) };
    const target = value
      ? targetOf(place, key, path)
      : targetOf(place, key, path.slice(0, -1), { name: String(last) });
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
    let text: string;
    if (change.kind === 'insert') {
      checkJson(change.text);
      const beside = row ?? rows.rowAt(rows.end(1));
      const isUsable = beside && beside.record.valid !== false;
      const style = isUsable ? styleAt(place, beside.key, beside.record) : { isWide: false };
      text = respaced(change.text, style);
    } else {
      if (row?.state === 'deleted') throw isDeletedText();
      if (row?.record.valid === false) throw refused(editing.isBroken);
      text = row?.record.text ?? '';
      const bytes = utf8Length(text);
      if (bytes > LIMITS.duplicate) throw tooLarge(bytes, LIMITS.duplicate);
    }
    const anchor = cursor?.index ?? -1;
    const before = anchor < 0 ? 'start' : rows.container.record(anchor).id;
    const id = `${before}+${changes.lastNew + 1}`;
    const insert: Insert = { do: 'insert', id, after: row?.key ?? null, anchor, text };
    changes.overlay.origins.set(id, insert);
    const { container } = change;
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
    // not a text: only a page with a fault asks for it
    if (view.file !== file || !count || spec?.mode !== 'filter')
      throw new Refusal('bad_request', 'no filter');
    const fields = readAction(action);
    const set = count.freeze();
    if (!set) throw new Refusal('counting', editing.stillCounting);
    if (list.filter(({ entry }) => entry.kind === 'bulk').length >= BULK_CHANGES) {
      throw refused(editing.tooManyBulk);
    }
    this.rowsThere(file, container);
    if (set.size === 0) return null;
    const place = overlay.place(container);
    const { text, within } = spec;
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
    // not a text: only a page with a fault asks for it
    if (!count) throw new Refusal('bad_request', 'no filter');
    const fields = readAction(action);
    const rows = this.rowsThere(file, path);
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

/** The ids of records. With a new one comes that beside which it stands, so that a page finds it. */
function* idsOf(touched: KeySet, { container }: DemoRows, { origins }: Overlay): Generator<RecordId, void> {
  for (const index of touched.positions()) yield container.record(index).id;
  for (const id of touched.news) {
    yield id;
    const beside = Math.max(0, origins.get(id)?.anchor ?? 0);
    if (beside < container.count) yield container.record(beside).id;
  }
}

// ----------------------------------------------------------------------- effects

function effectOn({ unit, index, inner }: Place, key: Key, what: What, seq: number): Effect {
  if (index === null || !inner) return { seq, unit, records: key, what };
  return { seq, unit, records: index, inner: { place: inner, records: key }, what };
}

/**
 * The value to which a path leads now, or its new member `name`, so that a change stays with it.
 * `nth`: which of the members with the last name of the path.
 */
function targetOf(
  { unit, index, inner }: Place,
  key: Key,
  path: ValuePath,
  { name, nth }: { name?: string; nth?: number } = {},
): Target {
  const of = { isOwner: name !== undefined, ...(nth !== undefined && { nth }) };
  const origin = unit.originOf(path, index ?? key, inner, key, of);
  if (!origin) throw gone();
  return { origin, ...(name !== undefined && { name }) };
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

function respacedForAll(text: string): string {
  const { from, to } = valueIn(text);
  return /[\r\n]/.test(text) ? respaced(text, { isWide: false }) : text.slice(from, to);
}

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
  return { before: shown(text), after: shown(applied(text, act(text, path, actOf(action)))) };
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

function hasMember(rows: DemoRows, name: string): boolean {
  for (let index = 0; index < rows.container.count; index++) {
    const { state, record } = rows.at(index);
    if (state !== 'deleted' && record.key === name) return true;
  }
  return false;
}

/** Which of the records with a name one is, from 1. */
function nthOf(rows: DemoRows, at: number, name: string): number {
  let nth = 0;
  for (let index = 0; index <= at; index++) {
    const { state, record } = rows.at(index);
    if (state !== 'deleted' && record.key === name) nth += 1;
  }
  return nth;
}

/** What stands before a record on its line. `null`: it is a line itself. */
function lineStartOf({ unit, index, inner }: Place, key: Key): string | null {
  const { form } = unit.container;
  if (form === 'lines') return null;
  const start = form === 'array' ? '    ' : '  ';
  if (index === null || !inner) return start;
  const now = unit.now(index);
  const text = now?.text ?? unit.container.record(index).text;
  const at = now ? now.inside(inner, key)?.from : inner.children[key as number]?.valueStart;
  const before = text.slice(0, at ?? 0);
  const line = before.lastIndexOf('\n');
  return line < 0 ? start + before : before.slice(line + 1);
}

/** The spacing of a text in the place of a record. */
function styleAt(place: Place, key: Key, record: DemoRecord): Style {
  const lineStart = lineStartOf(place, key);
  const own = styleOf(record.text, lineStart);
  const { unit, index, inner } = place;
  if ('indent' in own || lineStart === null || index === null || !inner) return own;
  // A single value tells nothing of the document around it.
  if (/^\s*[[{]\s*[^\s\]}]/.test(record.text)) return own;
  const text = unit.now(index)?.text ?? unit.container.record(index).text;
  const around = styleOf(text, lineStartOf({ unit, index: null, inner: null }, index));
  return 'indent' in around ? { ...around, base: indentOf(lineStart) } : around;
}

/** The spacing of a new value at a place in a record. */
function styleIn(place: Place, key: Key, record: DemoRecord, at: number): Style {
  const style = styleAt(place, key, record);
  if (!('indent' in style)) return style;
  const line = record.text.lastIndexOf('\n', at - 1);
  return line < 0 ? style : { ...style, base: indentOf(record.text.slice(line + 1)) };
}
