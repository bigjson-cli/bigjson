// The pending changes of the open files as this tab knows them, and what the user can do
// with them. The server has them; all tabs share them.
import { type Client, RequestError } from './client.ts';
import { h } from './dom.ts';
import type { FileTab, LineRef, Place, TabFile, TabPlace } from './files.ts';
import { FileSteps, type StepKind } from './filesteps.ts';
import type {
  Answers,
  BulkAction,
  BulkPreviewAnswer,
  Change,
  ChangeEntry,
  ChangeListAnswer,
  ChangesUpdated,
  ContainerPath,
  FileId,
  OpenFile,
  RecordId,
  Anchor as SavedAnchor,
  SaveProgress,
  ValuePath,
} from './protocol/index.ts';
import { data, type Text } from './text.ts';
import * as editing from './texts/editing.ts';
import * as records from './texts/records.ts';
import type { Fields, Op } from './transport.ts';

/** What is known of the pending changes of a file. */
export interface Pending {
  readonly count: number;
  /** The newest change state that this tab has heard of. */
  readonly rev: number;
  readonly undoable: boolean;
  readonly redoable: boolean;
  /** `null`: they were not asked for since the last change. Oldest first. */
  readonly entries: readonly ChangeEntry[] | null;
  /** The change state of the answers that brought `entries`. */
  readonly entriesRev?: number;
  /** So many older ones are not in `entries`. */
  readonly older: number;
  /** From 0 to 1 while a save runs. */
  readonly saving: number | null;
}

export const NOTHING_PENDING: Pending = {
  ...{ count: 0, rev: 0, undoable: false, redoable: false, entries: null, older: 0, saving: null },
};

/** What is being written in place of a record, or as a new one. */
export interface Editor {
  /** The record, or the one that the new one will follow; `null`: before the first. */
  readonly id: RecordId | null;
  readonly isNew: boolean;
  /** The draft. It lives here, because rows come and go. */
  text: string;
}

/** What the actions need of the session. `Session` makes one; nobody else does. */
export interface ChangeHost {
  readonly client: Client;
  readonly active: TabFile | null;
  readonly place: TabPlace | null;
  /** Of a line: see `Session.placeOf`. */
  placeOf(line: LineRef | null | undefined): TabPlace | null;
  readonly files: readonly TabFile[];
  fileOf(id: FileId): TabFile | null;
  /**
   * Records are other ones now: `touched` of them, or `null` for any. What the caches of the
   * file hold of an older `rev` is asked for again; `pin` keeps its place on the screen.
   */
  refresh(file: TabFile, rev: number, touched: readonly RecordId[] | null, pin?: LineRef): void;
  /** The file was saved: its places have new ids. The views are gone. */
  moveTo(file: TabFile, anchors: readonly SavedAnchor[]): void;
  /** Nobody knows where the records of the file are now: its places keep their share of the bytes. */
  restart(file: TabFile): void;
  /** Tells the server now what each view of the file shows, and which records are to be kept. */
  hint(file: TabFile): void;
  /** Topic `changes`: the pending changes, the editor, a save. */
  changed(file: TabFile): void;
  /** Topic `changes`, when nothing about a file itself is new: other files wait for a save. */
  saving(): void;
  tell(message: Text): void;
  /** The same about one file: it is named when several are in view. */
  tellOf(file: TabFile, message: Text): void;
}

const asError = (error: unknown): RequestError =>
  error instanceof RequestError ? error : new RequestError('internal', data(String(error)));

/** A save that this tab has asked for. */
interface Saving {
  readonly stop: AbortController;
  /** The event of its end was here, and has led the places on. */
  isMoved: boolean;
  moved(): void;
  /** An event has told of a save that runs. It can be that of another tab. */
  isTold: boolean;
}

/** `save.progress` follows the answer at once. If none has come for so many milliseconds, none will. */
const EVENT_PATIENCE = 5_000;
/** The same for `changes.updated` after a step. Then there was no step to make. */
const STEP_PATIENCE = 200;
/** So many files are asked at once what they can take back. The program takes 256 requests of a tab. */
const ASKED_TOGETHER = 32;

/** What was known of a file when the connection was lost. */
interface Known {
  readonly rev: number;
  readonly info: OpenFile;
  readonly count: number;
  readonly entries: readonly ChangeEntry[] | null;
}

/** The requests that take back, or bring back, what was changed. */
type Step = Extract<Op, 'change.undo' | 'change.redo' | 'change.discard' | 'change.revert'>;

/**
 * What the page can do with changes. None of these rejects, unless it says so.
 *
 * The server numbers each change state of a file: `rev`. An answer, its event, and the events of
 * other tabs can come in any order, so of all numbers those of the highest `rev` count, and
 * nothing is guessed from an answer. Only which records are others now, each event says for itself.
 */
export class Changes {
  readonly #host: ChangeHost;
  /** The changes of this tab that the server has not answered. */
  readonly #running = new WeakMap<TabFile, Set<Promise<unknown>>>();
  /** A change of this tab was made, and its event is not there yet: the numbers are behind. */
  readonly #isBehind = new WeakSet<TabFile>();
  /** The line that keeps its place when the event of the newest change of this tab comes. */
  readonly #pins = new WeakMap<TabFile, { line: LineRef; isAnswered: boolean }>();
  /** Files whose changes were asked for without a user who wants to see them. */
  readonly #asked = new WeakMap<TabFile, Promise<void>>();
  /** What was known of a file when the connection was lost, until it is known whether that holds. */
  readonly #unproven = new WeakMap<TabFile, Known>();
  /** Whether the ids of a file are those of the server. Only while that is being asked. */
  readonly #trusts = new WeakMap<TabFile, Promise<boolean>>();
  readonly #lists = new WeakMap<TabFile, Promise<void>>();
  /** Another one after each save and reload: an answer to a question from before says nothing now. */
  readonly #eras = new WeakMap<TabFile, symbol>();
  /** So many entries were there when they were listed last. */
  readonly #listed = new WeakMap<TabFile, number>();
  readonly #saves = new WeakMap<TabFile, Saving>();
  /** Those that a save of several files will still come to. */
  readonly #inLine = new Set<FileTab>();
  /** Files whose last save this tab has stopped. */
  readonly #stopped = new WeakSet<FileTab>();
  /** The answer to a save has led on the places of these views, and its event is still to come. */
  readonly #moved = new WeakMap<TabFile, string>();
  /** In which file each step of this tab was. */
  readonly #steps = new FileSteps();
  /** The steps over several files that are not made yet. What comes after them waits. */
  #line: Promise<unknown> | null = null;
  /**
   * The change state that a file has at least by now: each step of this tab that was answered is one.
   * Its event can come before the answer or after it.
   */
  readonly #due = new WeakMap<TabFile, number>();
  /** Who waits until the events are there. */
  readonly #waiting = new WeakMap<TabFile, (() => void)[]>();
  #preview: AbortController | null = null;
  /** The place that has the editor. */
  #edited: TabPlace | null = null;
  /** The change state in which the user has seen the record of the editor. */
  #editedRev: number | undefined;

  constructor(host: ChangeHost) {
    this.#host = host;
    host.client.onState((state) => {
      if (state === 'open') return;
      // What becomes of a save, no event tells here any more.
      for (const file of host.files) {
        this.#moved.delete(file);
        if (file.pending.saving !== null) this.#setSaving(file, null);
      }
      const isLost = state === 'stopped' && host.files.some(({ pending }) => pending.count > 0);
      if (isLost) host.tell(editing.changesLost);
    });
  }

  // ------------------------------------------------------- what the server tells

  /** `changes.updated`. */
  take(event: ChangesUpdated): void {
    const file = this.#host.fileOf(event.file);
    if (!file) return;
    const { rev, count, undoable, redoable, touched } = event;
    const { rev: before } = file.pending;
    // A new step leaves nothing to bring back. Nobody here has sent one.
    const isOfOthers = this.#isTold(file) && !this.#running.get(file)?.size;
    if (isOfOthers && rev === before + 1 && !redoable) this.#steps.madeElsewhere(file.info.id);
    if (!file.isPendingKnown && before > 0 && rev > before + 1) this.#steps.forget(file.info.id);
    file.isPendingKnown = true;
    if (rev > before) {
      file.pending = { ...file.pending, rev, count, undoable, redoable, entries: null, older: 0 };
    } else if (rev === before) file.pending = { ...file.pending, count };
    this.#isBehind.delete(file);
    if (this.#isTold(file)) this.#isNow(file);
    const pin = this.#pins.get(file);
    if (pin?.isAnswered) this.#pins.delete(file);
    // Also when a list has told the numbers already: it does not say which records are others.
    this.#host.refresh(file, rev, touched, pin?.line);
    this.#host.changed(file);
    this.#lookForEdited(file, touched);
  }

  /**
   * The record of the editor, or the one before it, can be a new one that was taken back. Which
   * records there are only the server knows: the page has those near the screen.
   */
  async #lookForEdited(file: TabFile, touched: readonly RecordId[] | null): Promise<void> {
    const place = this.#edited;
    const { editor, path } = place ?? {};
    if (place?.file !== file || !path || !editor?.id) return;
    if (touched && !touched.includes(editor.id)) return;
    const isGone = async (record: RecordId): Promise<boolean> => {
      const fields = { file: file.info.id, container: path, record };
      const error = await this.#host.client.request('record.get', fields).then(() => null, asError);
      return error?.code === 'bad_id';
    };
    if (!(await isGone(editor.id)) || place.editor !== editor) return;
    // A new one goes behind the nearest record above that is there still.
    const { ids, isAll } = place.above;
    for (const id of editor.isNew ? ids : []) {
      const isAlsoGone = await isGone(id);
      if (place.editor !== editor) return;
      if (isAlsoGone) continue;
      this.#moveEditor(place, id);
      return;
    }
    if (editor.isNew && isAll) this.#moveEditor(place, null);
    else this.dropEditor(file, editing.draftGone);
  }

  #moveEditor(place: TabPlace, id: RecordId | null): void {
    if (!place.editor) return;
    place.editor = { ...place.editor, id };
    this.#editedRev = id === null ? undefined : place.windows?.seenRev(id);
    this.#host.hint(place.file);
    this.#host.changed(place.file);
  }

  /** `save.progress`. */
  progress(event: SaveProgress): void {
    const file = this.#host.fileOf(event.file);
    if (!file) return;
    const { written, total, done, failed, anchors } = event;
    const own = this.#saves.get(file);
    const moved = this.#moved.get(file);
    if (done) this.#moved.delete(file);
    if (!done) {
      // Who saves in another tab does not know what this one shows.
      this.#host.hint(file);
      if (own) own.isTold = true;
      this.#setSaving(file, total > 0 ? Math.min(1, written / total) : 0);
    } else if (failed) {
      this.#setSaving(file, null);
    } else if (moved === viewsIn(anchors)) {
      // The answer was here before. What came between them is from before the save.
      this.#forgetAll(file);
      this.#host.changed(file);
    } else {
      this.#saved(file, anchors ?? []);
      if (own) own.isMoved = true;
      own?.moved();
    }
  }

  /** The new file is there. At once: whatever is asked for with an old id leads to another record. */
  #saved(file: TabFile, anchors: readonly SavedAnchor[]): void {
    if (this.#edited?.file === file) {
      // A save makes one step, and with it the ids are others: the editor has a new one then. With
      // nothing to save nobody knows whether there is a new state; the next view tells.
      const { count, rev } = file.pending;
      this.#editedRev = count > 0 ? Math.max(rev, this.#edited.windows?.rev ?? 0) + 1 : undefined;
    }
    this.#forgetAll(file);
    this.#host.moveTo(file, anchors);
    this.#host.changed(file);
  }

  /** Nobody tells the state after a save or a reload. It is above all that was heard until now. */
  #forgetAll(file: TabFile): void {
    file.pending = { ...NOTHING_PENDING, rev: file.pending.rev };
    file.isPendingKnown = true;
    this.#eras.set(file, Symbol('era'));
    this.#steps.forget(file.info.id);
    this.#isNow(file);
    this.#pins.delete(file);
    this.#listed.delete(file);
  }

  /** What is known of the file is what the program has. */
  #isNow(file: TabFile): void {
    this.#isBehind.delete(file);
    this.#due.delete(file);
    const waiting = this.#waiting.get(file) ?? [];
    this.#waiting.delete(file);
    for (const go of waiting) go();
  }

  #isTold(file: TabFile): boolean {
    return file.pending.rev >= (this.#due.get(file) ?? 0);
  }

  /** The program has made a step. `before`: the state that was known when it was sent. */
  #awaitEvent(file: TabFile, before: number): void {
    this.#due.set(file, Math.max(before, this.#due.get(file) ?? 0) + 1);
  }

  /** The file is closed. */
  closed(file: TabFile): void {
    this.#steps.forget(file.info.id);
    this.#isNow(file);
  }

  /**
   * The connection is back. Another tab can have saved the file meanwhile, and then the ids of this
   * one lead to other records. The state of the file tells: it is another one after each change and
   * each save. `before`: what was known of the file.
   */
  isBack(file: TabFile, before: { rev: number; info: OpenFile; count: number }): void {
    const { entries } = file.pending;
    file.isPendingKnown = false;
    file.pending = { ...file.pending, count: file.info.pending, entries: null, older: 0 };
    const hasIds = file.places.some(({ anchor, editor }) => anchor !== null || editor !== null);
    if (!hasIds) return;
    // The connection can be lost again before that is known.
    const known = this.#unproven.get(file) ?? { ...before, entries };
    this.#unproven.set(file, known);
    this.trust(file, this.#isSame(file, known));
  }

  async #isSame(file: TabFile, { rev, info, count, entries }: Known): Promise<boolean> {
    await this.#ask(file);
    if (!this.#isOpen(file)) return false;
    if (this.#host.client.state !== 'open') return true; // it is asked once more
    this.#unproven.delete(file);
    const { pending } = file;
    let isSame: boolean;
    if (file.isPendingKnown) {
      // No two changes of a file ever have one number, and a save leaves none.
      const seqs = new Set(entries?.map(({ seq }) => seq));
      const isShared = Boolean(pending.entries?.some(({ seq }) => seqs.has(seq)));
      // A save, or a reload, is a step, and so is each change that is pending since.
      isSame = isShared || pending.rev - rev <= pending.count;
    } else {
      // It does not say. A draft on the wrong record is worse than one that is lost.
      isSame = file.info.size === info.size && (count === 0 || file.info.pending > 0);
    }
    if (!isSame) this.#steps.forget(file.info.id);
    if (!isSame) this.#host.restart(file);
    else if (pending.rev !== rev) void this.#lookForEdited(file, null);
    return isSame;
  }

  /**
   * As long as this is not known, no change is sent: a view of this file can be gone, because
   * another tab has read it again or saved it, and then its ids lead to other records.
   */
  trust(file: TabFile, isSure: Promise<boolean>): void {
    const before = this.#trusts.get(file) ?? Promise.resolve(true);
    const all = Promise.all([before, isSure]).then((both) => both.every(Boolean));
    this.#trusts.set(file, all);
    void all.then(() => {
      if (this.#trusts.get(file) === all) this.#trusts.delete(file);
    });
  }

  async #untilSure(file: TabFile): Promise<void> {
    // Another question can come meanwhile: the user has the file read again while a change waits.
    for (let trust = this.#trusts.get(file); trust; trust = this.#trusts.get(file)) {
      if (await trust) continue;
      throw new RequestError('not_open', this.#isOpen(file) ? editing.nothingChanged : records.notOpen);
    }
  }

  #setSaving(file: TabFile, saving: number | null): void {
    file.pending = { ...file.pending, saving };
    this.#host.changed(file);
  }

  /** Asks what is pending, when a file is shown whose changes this tab has not heard of. */
  async load(file: TabFile): Promise<void> {
    if (file.isPendingKnown || file.info.pending === 0) return;
    await this.#ask(file);
  }

  /**
   * The list of files was told. It can say that another tab has saved or read a file again: no
   * event tells that its changes are gone.
   */
  check(file: TabFile): void {
    if ((file.info.pending === 0) === (file.pending.count === 0)) return;
    this.#askAnew(file);
  }

  /** The file was read again, and its changes are gone. `rev`: the state before that was asked for. */
  forget(file: TabFile, rev: number): void {
    if (file.pending.rev === rev) {
      this.#forgetAll(file);
      this.#host.changed(file);
    } else {
      // Another tab has made one meanwhile, before that or after it.
      this.#askAnew(file);
    }
  }

  /** What was told until now, or is on its way, is from before a save or a reload. */
  #askAnew(file: TabFile): void {
    file.isPendingKnown = false;
    this.#eras.set(file, Symbol('era'));
    void this.#ask(file);
  }

  /**
   * Asks each file that has changes what can be taken back and brought back, when this tab has not heard
   * of it. Not for the changes themselves: there can be many, and nobody has asked to see them.
   */
  async know(files: readonly FileTab[]): Promise<void> {
    const unknown = files.flatMap((file) => {
      const tab = this.#host.fileOf(file.info.id);
      return tab && !tab.isPendingKnown && tab.pending.count > 0 ? [tab] : [];
    });
    for (let at = 0; at < unknown.length; at += ASKED_TOGETHER) {
      await Promise.all(unknown.slice(at, at + ASKED_TOGETHER).map((file) => this.#askState(file)));
    }
  }

  #askState(file: TabFile): Promise<void> {
    const running = this.#asked.get(file);
    if (running) return running;
    const work = this.#page(file, 0)
      .then(({ rev, undoable, redoable }) => {
        if (file.isPendingKnown || !this.#isOpen(file)) return;
        this.#lookForSteps(file, rev);
        file.isPendingKnown = true;
        file.pending = { ...file.pending, rev: Math.max(rev, file.pending.rev), undoable, redoable };
        this.#host.changed(file);
      })
      .catch(() => {})
      .finally(() => this.#asked.delete(file));
    this.#asked.set(file, work);
    return work;
  }

  /** The state of a file is known again: in another one nobody knows what became of the steps. */
  #lookForSteps(file: TabFile, rev: number): void {
    if (!file.isPendingKnown && rev !== file.pending.rev) this.#steps.forget(file.info.id);
  }

  /** Until an event tells it. What fails here is asked for again when somebody looks the next time. */
  #ask(file: TabFile): Promise<void> {
    const running = this.#asked.get(file);
    if (running) return running; // what it is told belongs to the newest era
    const work = this.#list(file, 1, () => !file.isPendingKnown)
      .catch(() => {})
      .finally(() => this.#asked.delete(file));
    this.#asked.set(file, work);
    return work;
  }

  // ----------------------------------------------------------------- the actions

  /** Whether the record can be edited now. Tells the reason when not. */
  mayEdit(line: Pick<LineRef, 'id' | 'file'>): boolean {
    const { id } = line;
    const place = this.#host.placeOf(line as LineRef);
    if (!place || !this.#mayChange(place.file)) return false;
    const record = place.windows?.record(id);
    if (record?.state === 'deleted') this.#host.tell(editing.isDeleted);
    return Boolean(record) && record?.state !== 'deleted';
  }

  /** A save of the file runs, or one of several files has not come to it yet: nothing can be changed. */
  isSaving(file: FileTab): boolean {
    return file.pending.saving !== null || this.#inLine.has(file);
  }

  /**
   * A save of several files will come to these. What is typed in one of them would be lost when its
   * records get other ids. Gives what lets some go, or all.
   */
  holdForSave(files: readonly FileTab[]): (some?: readonly FileTab[]) => void {
    for (const file of files) this.#inLine.add(file);
    this.#host.saving();
    return (some = files) => {
      for (const file of some) this.#inLine.delete(file);
      this.#host.saving();
    };
  }

  #mayChange(file: TabFile): boolean {
    if (!this.isSaving(file)) return true;
    this.#host.tell(editing.waitForSave);
    return false;
  }

  /**
   * The same line with the change state in which it is on the screen now. Whoever lets time pass
   * between what the user has chosen and the change keeps this one: the file can be read again or
   * saved meanwhile, and then the same id is another record.
   */
  seen(line: LineRef): LineRef {
    const rev = line.rev ?? this.#host.placeOf(line)?.windows?.seenRev(line.id);
    return rev === undefined ? line : { ...line, rev };
  }

  /** What the server is told of that. `undefined`: no record is named, or nobody knows. */
  #revOf(place: TabPlace | null, change: Change, line?: LineRef): number | undefined {
    if (change.kind === 'bulk') return undefined; // it names a view
    const id = change.kind === 'insert' ? change.after : change.id;
    if (id === null) return undefined;
    if (line?.rev !== undefined && line.id === id) return line.rev;
    const isOfEditor = place?.editor?.id === id && place === this.#edited;
    return (isOfEditor ? this.#editedRev : undefined) ?? place?.windows?.seenRev(id);
  }

  /**
   * Gives a member another name: only the one that the line shows, when several have its name.
   * `line` is that of `Editing.rename`. Resolves as `add`.
   */
  rename(line: LineRef, path: ValuePath, to: string): Promise<RecordId | null> {
    const place = this.#host.placeOf(line);
    if (!place) return Promise.resolve(null);
    const { id, nth } = line;
    const change = { kind: 'rename' as const, container: place.path, id, path, to };
    return this.add({ ...change, ...(nth !== undefined && { nth }) }, line);
  }

  /**
   * Adds a change to a record of the container on the screen. `pin` keeps its place, and tells when
   * the user has seen it: see `seen`. Resolves with the id of a new record, `''` for any other
   * change, and `null` when it was refused. The file is that of `pin`, or of `of` without one.
   */
  async add(change: Change, pin?: LineRef, of?: Place): Promise<RecordId | null> {
    const place = this.#ownPlace(pin, of);
    const file = place?.file;
    if (!file || !this.#mayChange(file)) return null;
    const rev = this.#revOf(place, change, pin);
    const held = pin && { line: pin, isAnswered: false };
    if (held) this.#pins.set(file, held);
    const letGo = () => {
      if (this.#pins.get(file) === held) this.#pins.delete(file);
    };
    try {
      const seq = await this.#send(file, change, rev);
      if (seq.isMade && held) held.isAnswered = true;
      else letGo();
      return seq.id;
    } catch (error) {
      letGo();
      this.#tellError(error);
      return null;
    }
  }

  #ownPlace(line?: LineRef, of?: Place): TabPlace | null {
    if (!of) return this.#host.placeOf(line);
    return this.#host.fileOf(of.file.info.id)?.places.find((place) => place === of) ?? null;
  }

  /** `isMade`: not when the text differed in its spacing only. Then no event comes. */
  async #send(file: TabFile, change: Change, rev?: number): Promise<{ id: RecordId; isMade: boolean }> {
    const fields = { file: file.info.id, change, ...(rev !== undefined && { rev }) };
    const { seq, id = '' } = await this.#run(file, this.#sent(file, 'change.add', fields));
    if (seq > 0) this.#isBehind.add(file);
    return { id, isMade: seq > 0 };
  }

  /** All that changes a file goes this way, so nothing overtakes what waits. */
  async #sent<O extends 'change.add' | Step>(file: TabFile, op: O, fields: Fields<O>): Promise<Answers[O]> {
    // The steps before it can lead to this file, and would take it back.
    if (this.#line) await this.#line;
    if (this.#trusts.has(file)) await this.#untilSure(file);
    const isNew = op !== 'change.undo' && op !== 'change.redo';
    const step = isNew ? this.#steps.begin(file.info.id) : null;
    const { rev } = file.pending;
    try {
      const answer = await this.#request(file, op, fields);
      const isMade = !('seq' in answer) || answer.seq > 0;
      if (isMade) this.#awaitEvent(file, rev);
      if (step && isMade) this.#steps.taken(step);
      else if (step) this.#steps.dropped(step);
      return answer;
    } catch (error) {
      if (step) this.#steps.dropped(step);
      throw error;
    }
  }

  /**
   * Another tab can save the file, or have it read again, just before a click here: the server
   * knows, and this tab hears of it only after the refusal. That of a closed file has the same code.
   */
  async #request<O extends 'change.add' | 'container.find' | Step>(
    file: TabFile,
    op: O,
    fields: Fields<O>,
  ): Promise<Answers[O]> {
    try {
      return await this.#host.client.request(op, fields);
    } catch (error) {
      if (asError(error).code !== 'not_open') throw error;
      const isOpen = await this.#page(file).then(
        () => true,
        () => false,
      );
      throw isOpen ? new RequestError('not_open', editing.nothingChanged) : error;
    }
  }

  /** Notes a request that changes a file, until it is answered. */
  async #run<T>(file: TabFile, request: Promise<T>): Promise<T> {
    let running = this.#running.get(file);
    if (!running) {
      running = new Set();
      this.#running.set(file, running);
    }
    running.add(request);
    try {
      return await request;
    } finally {
      running.delete(request);
    }
  }

  /** Waits for the changes that this tab has sent. A refusal was told where it was asked for. */
  async #settled(file: TabFile): Promise<void> {
    const running = this.#running.get(file);
    while (running && running.size > 0) await Promise.allSettled([...running]);
  }

  /** A bulk change of what the view on the screen counts. Rejects with a `RequestError`, for the dialog. */
  async addBulk(place: Place, action: BulkAction): Promise<void> {
    const file = this.#host.fileOf(place.file.info.id);
    if (!file) return;
    refuseWhileSaving(file);
    await this.#send(file, { kind: 'bulk', view: viewOf(place), action });
  }

  /** Rejects with a `RequestError`. A newer one makes this one end with `cancelled`. */
  async preview(place: Place, action: BulkAction): Promise<BulkPreviewAnswer> {
    this.#preview?.abort();
    const newest = new AbortController();
    this.#preview = newest;
    return this.#host.client.request('bulk.preview', { view: viewOf(place), action }, newest.signal);
  }

  /** In the file on the screen. Says whether the server has taken it, as `redo`. */
  undo(): Promise<boolean> {
    return this.#walk('undo');
  }
  redo(): Promise<boolean> {
    return this.#walk('redo');
  }
  async #walk(kind: StepKind): Promise<boolean> {
    const file = this.#host.active;
    const isThere = kind === 'undo' ? file?.pending.undoable : file?.pending.redoable;
    const isTaken = await this.#step(`change.${kind}`, {}, file ?? undefined);
    if (file && isTaken && isThere) this.#steps.walked(kind, file.info.id);
    return isTaken;
  }

  /**
   * One step over several files: that of this tab which was made last, whichever of them it was in,
   * and when there is none left, one whose order nobody knows here. The steps go one after the other,
   * each when it is known what the one before it has left: so each is made once, however fast the keys
   * come. Gives the file, or `null` when there is no step or it was refused.
   */
  stepAmong(kind: StepKind, inView: () => readonly FileTab[]): Promise<FileTab | null> {
    // What was sent before this key has to be made before. What is sent after it waits for it.
    const before = [this.#line, ...this.#host.files.flatMap((file) => [...(this.#running.get(file) ?? [])])];
    const step = Promise.allSettled(before).then(() => this.#stepNow(kind, inView));
    this.#line = step;
    void step.then(() => {
      if (this.#line === step) this.#line = null;
    });
    return step;
  }

  async #stepNow(kind: StepKind, inView: () => readonly FileTab[]): Promise<FileTab | null> {
    const open = () => inView().flatMap(({ info }) => this.#host.fileOf(info.id) ?? []);
    await Promise.all(open().map((file) => this.#untilTold(file)));
    await this.know(open());
    const states = open().map(({ info: { id }, pending: { undoable, redoable } }) => ({
      ...{ id, undoable, redoable },
    }));
    const id = this.#steps.next(kind, states);
    const file = id === null ? null : this.#host.fileOf(id);
    if (!file || !this.#mayChange(file)) return null;
    try {
      const { rev } = file.pending;
      const work = async () => {
        if (this.#trusts.has(file)) await this.#untilSure(file);
        await this.#request(file, `change.${kind}`, { file: file.info.id });
      };
      await this.#run(file, work());
      this.#steps.walked(kind, file.info.id);
      this.#awaitEvent(file, rev);
      return file;
    } catch (error) {
      this.#tellError(error, file);
      return null;
    }
  }

  /** Waits for the event of the last change that this tab has made in a file. */
  async #untilTold(file: TabFile): Promise<void> {
    if (this.#isTold(file)) return;
    let patience: ReturnType<typeof setTimeout> | undefined;
    await new Promise<void>((resolve) => {
      this.#waiting.set(file, [...(this.#waiting.get(file) ?? []), resolve]);
      patience = setTimeout(resolve, STEP_PATIENCE);
    });
    clearTimeout(patience);
    if (this.#isTold(file) || !this.#isOpen(file)) return;
    // There was nothing to do, or its event is late. The program knows what can be done now.
    const now = await this.#page(file, 0).catch(() => null);
    if (!now || this.#isTold(file) || now.rev < file.pending.rev) return;
    const { undoable, redoable } = now;
    file.pending = { ...file.pending, undoable, redoable };
    if (now.rev === file.pending.rev) this.#isNow(file);
  }

  /** In the file on the screen, or in this one. */
  async discard(of?: FileTab): Promise<void> {
    await this.#step('change.discard', {}, of);
  }
  /** `rev`: the change state in which the user has seen the change, or the record that it is about. */
  async revert(seq: number, rev?: number, of?: FileTab): Promise<void> {
    await this.#step('change.revert', { seq, ...(rev !== undefined && { rev }) }, of);
  }

  async #step(op: Step, more: { seq?: number; rev?: number } = {}, of?: FileTab): Promise<boolean> {
    const file = of ? this.#host.fileOf(of.info.id) : this.#host.active;
    if (!file || !this.#mayChange(file)) return false;
    try {
      const fields = { file: file.info.id, ...more } as { file: FileId; seq: number };
      await this.#run(file, this.#sent(file, op, fields));
      this.#isBehind.add(file);
      return true;
    } catch (error) {
      this.#tellError(error, file);
      return false;
    }
  }

  /**
   * Takes back what has deleted a record: its own change, or tells that it was a bulk one. `rev`: the
   * change state in which the user has seen the record; the entry can be of a newer file.
   */
  async restore(id: RecordId, rev?: number, of?: Place): Promise<void> {
    const place = this.#ownPlace(undefined, of);
    const file = place?.file;
    if (!file || !this.#mayChange(file)) return;
    const seen = rev ?? place.windows?.seenRev(id);
    let isBulk = false;
    try {
      await this.#untilSure(file);
      for (let before: number | undefined; ; ) {
        const { changes, older = 0 } = await this.#page(file, before);
        const own = changes.findLast((entry) => entry.kind === 'delete' && entry.id === id);
        if (own) return await this.revert(own.seq, seen, ...(of ? [file] : []));
        isBulk ||= changes.some((entry) => entry.kind === 'bulk' && entry.action.op === 'delete');
        before = changes[0]?.seq;
        if (older === 0 || before === undefined) break;
      }
    } catch (error) {
      this.#tellError(error);
      return;
    }
    this.#host.tell(isBulk ? editing.deletedInBulk : editing.noSuchChange);
  }

  // ------------------------------------------------------------------- the list

  /** Fills `Pending.entries`, with `more` by the ones before those that are there. */
  list(file: FileTab, more = false): Promise<void> {
    const tab = this.#host.fileOf(file.info.id);
    if (!tab) return Promise.resolve();
    const wanted = this.#listed.get(tab) ?? 1;
    return this.#listOnce(
      tab,
      () => this.#list(tab, more ? wanted + 1 : wanted).catch((error) => this.#tellError(error)),
      more,
    );
  }

  /** The same question is asked once. One for `more` waits for that before it. */
  #listOnce(file: TabFile, ask: () => Promise<void>, isAnother = false): Promise<void> {
    const running = this.#lists.get(file);
    if (running && !isAnother) return running;
    const work = (running ? running.then(ask) : ask()).finally(() => {
      if (this.#lists.get(file) === work) this.#lists.delete(file);
    });
    this.#lists.set(file, work);
    return work;
  }

  #page(file: TabFile, before?: number): Promise<ChangeListAnswer> {
    const fields = { file: file.info.id, ...(before !== undefined && { before }) };
    return this.#host.client.request('change.list', fields);
  }

  /** At least so many entries, if there are so many. All are of one state. */
  async #list(file: TabFile, wanted: number, isNeeded = () => true): Promise<void> {
    const { pending } = file;
    let entries = wanted > 1 ? [...(pending.entries ?? [])] : [];
    let { older, rev } = pending;
    do {
      const { rev: asked } = file.pending;
      const era = this.#eras.get(file);
      const answer = await this.#page(file, entries[0]?.seq);
      if (!this.#isOpen(file) || !isNeeded()) return;
      // An answer that is older than its question would come again. It is taken as it is.
      const isOld = answer.rev < file.pending.rev && answer.rev >= asked;
      if (isOld || era !== this.#eras.get(file) || (entries.length > 0 && answer.rev !== rev)) {
        entries = []; // the state has changed, so it begins again
        older = 1;
        continue;
      }
      entries = [...answer.changes, ...entries];
      older = answer.older ?? 0;
      rev = answer.rev;
      const { undoable, redoable } = answer;
      this.#lookForSteps(file, rev);
      file.pending = {
        ...{ ...file.pending, undoable, redoable, entries, entriesRev: rev, older },
        ...{ count: entries.length + older, rev: Math.max(rev, file.pending.rev) },
      };
      if (answer.changes.length === 0) break;
    } while (older > 0 && entries.length < wanted);
    file.isPendingKnown = true;
    this.#listed.set(file, Math.max(1, entries.length));
    this.#host.changed(file);
  }

  // -------------------------------------------------------------------- saving

  /** Whether there is something to save. A change of this tab counts as soon as it is made. */
  hasChanges(file: FileTab): boolean {
    const tab = this.#host.fileOf(file.info.id);
    return tab !== null && (tab.pending.count > 0 || !this.#isTold(tab));
  }

  /** Waits until all that this tab has changed in these files is made, and it is known what they have. */
  async untilMade(files: readonly FileTab[]): Promise<void> {
    if (this.#line) await this.#line;
    const open = files.flatMap(({ info }) => this.#host.fileOf(info.id) ?? []);
    await Promise.all(open.map((file) => this.#settled(file).then(() => this.#untilTold(file))));
  }

  /** Rejects with a `RequestError`: the dialog that follows depends on its code. */
  async save(file: FileTab, force = false): Promise<void> {
    const tab = await this.#readyToSave(file);
    if (!tab || (tab.pending.count === 0 && !this.#isBehind.has(tab))) return;
    await this.#save(tab, async (signal, own) => {
      const fields = { file: tab.info.id, ...(force && { force }) };
      const options = { waitsForEnd: true };
      const { anchors } = await this.#host.client.request('save', fields, signal, options);
      if (own.isMoved || !this.#isOpen(tab)) return;
      if (tab.pending.count === 0) {
        this.#setSaving(tab, null); // there was nothing to save any more
      } else {
        this.#moved.set(tab, viewsIn(anchors));
        this.#saved(tab, anchors);
      }
    });
  }

  /** Rejects as `save`. */
  async saveAs(file: FileTab, path: string, overwrite = false): Promise<void> {
    const tab = await this.#readyToSave(file);
    if (!tab) return;
    await this.#save(tab, async (signal, own) => {
      const isMoved = new Promise<void>((resolve) => {
        own.moved = resolve;
      });
      const fields = { file: tab.info.id, path, ...(overwrite && { overwrite }) };
      await this.#host.client.request('save.as', fields, signal, { waitsForEnd: true });
      // Where the records are, only the event tells.
      let patience: ReturnType<typeof setTimeout> | undefined;
      const isLate = new Promise<void>((resolve) => {
        patience = setTimeout(resolve, EVENT_PATIENCE);
      });
      await Promise.race([isMoved, isLate]);
      clearTimeout(patience);
      // After a lost connection nobody waits for that event any more.
      if (!own.isMoved && this.#isOpen(tab) && tab.pending.saving !== null) this.#saved(tab, []);
    });
  }

  /** Waits for what this tab has changed. `null`: the file cannot be saved here. */
  async #readyToSave(file: FileTab): Promise<TabFile | null> {
    const tab = this.#host.fileOf(file.info.id);
    if (!tab) return null;
    refuseWhileSaving(tab);
    if (this.#line) await this.#line;
    await this.#settled(tab);
    refuseWhileSaving(tab);
    return this.#isOpen(tab) ? tab : null;
  }

  #isOpen(file: TabFile): boolean {
    return this.#host.fileOf(file.info.id) === file;
  }

  async #save(file: TabFile, send: (signal: AbortSignal, own: Saving) => Promise<void>): Promise<void> {
    const own: Saving = { stop: new AbortController(), isMoved: false, moved: () => {}, isTold: false };
    this.#saves.set(file, own);
    this.#stopped.delete(file);
    this.#host.hint(file);
    this.#setSaving(file, 0);
    try {
      await send(own.stop.signal, own);
    } catch (error) {
      const refused = asError(error);
      // Another tab was faster, and its save goes on.
      const isOther = refused.code === 'saving' && own.isTold;
      if (!isOther && file.pending.saving !== null) this.#setSaving(file, null);
      throw refused;
    } finally {
      this.#saves.delete(file);
    }
  }

  /** `cancel`. Only the save itself tells how it has ended. One of another tab goes on. */
  stopSaving(file: FileTab): void {
    const tab = this.#host.fileOf(file.info.id);
    const own = tab && this.#saves.get(tab);
    if (!own) return;
    this.#stopped.add(tab);
    own.stop.abort();
  }

  /**
   * The yes to the question whether another session is opened: the saves of this tab end with it.
   * Gives what takes that back, for when the server refuses it: they go on then.
   */
  leaveSaves(): () => void {
    const left = this.#host.files.filter((file) => this.#saves.has(file) && !this.#stopped.has(file));
    for (const file of left) this.#stopped.add(file);
    return () => {
      for (const file of left) this.#stopped.delete(file);
    };
  }

  /** Whether the last save of this tab was stopped here. Another tab can do it, too. */
  hasStopped(file: FileTab): boolean {
    return this.#stopped.has(file);
  }

  /** A download of the changes as JSON. */
  async exportChanges(file: FileTab): Promise<void> {
    const tab = this.#host.fileOf(file.info.id);
    if (!tab) return;
    await this.#settled(tab);
    try {
      const { download } = await this.#host.client.request('changes.export', { file: tab.info.id });
      startDownload(download);
    } catch (error) {
      this.#tellError(error);
    }
  }

  // ------------------------------------------------------------- the editor

  /** Opens the editor of a record, or of a new one after it. The one before it is dropped. */
  openEditor(id: RecordId | null, text: string, isNew: boolean, of?: Place): void {
    const place = this.#ownPlace(undefined, of);
    if (!place) return;
    if (this.#edited) this.#edited.editor = null;
    this.#edited = place;
    this.#editedRev = id === null ? undefined : place.windows?.seenRev(id);
    place.editor = { id, isNew, text };
    // Another tab can save at any moment, and only the server can say where the record is then.
    this.#host.hint(place.file);
    this.#host.changed(place.file);
    // The event that took the record away can have come before, while its row was still there.
    const { windows } = place;
    const isShown = id !== null && windows?.record(id) && !windows.isOutdated;
    if (!isShown) void this.#lookForEdited(place.file, null);
  }

  /** Where the editor is open. There is one at the most. */
  get edited(): Place | null {
    return this.#edited?.editor ? this.#edited : null;
  }

  closeEditor(): void {
    const place = this.#edited;
    this.#edited = null;
    if (!place?.editor) return;
    place.editor = null;
    this.#host.changed(place.file);
  }

  /** Most often the file was read again: nobody knows whether its ids lead to the same records. */
  dropEditor(file: TabFile, reason: Text = editing.draftLost): void {
    if (this.#edited?.file !== file || !this.#edited.editor) return;
    this.closeEditor();
    this.#host.tell(reason);
  }

  /**
   * The path in the file of a value that is shown in a record. `null`: it is not in the file
   * yet, which was told. `rev`: the change state in which the user has seen the record.
   */
  async find(id: RecordId, path: ValuePath, rev?: number, from?: Place): Promise<ContainerPath | null> {
    const place = this.#ownPlace(undefined, from);
    if (!place) return null;
    const seen = rev ?? place.windows?.seenRev(id);
    const of = { file: place.file.info.id, container: place.path, record: id, path };
    const fields = { ...of, ...(seen !== undefined && { rev: seen }) };
    try {
      return (await this.#request(place.file, 'container.find', fields)).container;
    } catch (error) {
      if (asError(error).code === 'container_gone') this.#host.tell(editing.notInTheFile);
      else this.#tellError(error);
      return null;
    }
  }

  /** `bad_request` is a fault of the page: the client has logged it. */
  #tellError(error: unknown, file?: TabFile): void {
    const { code, message } = asError(error);
    if (code === 'bad_request') return;
    if (file) this.#host.tellOf(file, message);
    else this.#host.tell(message);
  }
}

/** A view has a number of its own: so nobody takes the event of one save for that of another. */
const viewsIn = (anchors: readonly SavedAnchor[] = []): string => anchors.map(({ view }) => view).join(' ');

function refuseWhileSaving({ pending }: FileTab): void {
  if (pending.saving !== null) throw new RequestError('saving', editing.waitForSave);
}

function viewOf({ windows }: Place): number {
  if (!windows) throw new RequestError('not_open', records.notOpen);
  return windows.view.id;
}

/** The browser saves it: the server says so with the file. */
export function startDownload(id: string): void {
  const link = h('a', { href: `/download/${encodeURIComponent(id)}`, download: '', hidden: true });
  document.body.append(link);
  link.click();
  link.remove();
}
