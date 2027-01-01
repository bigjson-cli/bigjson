// Editing in the rows: a value in place, a record as JSON, and what the row actions do with
// whole records.
//
// The field of a value is no part of its row. Rows are drawn again whenever something comes from
// the server, and leave the page when they are scrolled away; an element that is taken out of the
// page loses the focus, and a word that is being typed. So the field stands over the row, and
// follows it with each frame.
import { messageOf } from './client.ts';
import { $, h, say } from './dom.ts';
import type { FileTab, LineRef, Place } from './files.ts';
import { keyOf } from './folds.ts';
import { bytesApart } from './format.ts';
import { CHANGE_TEXT_MAX_BYTES } from './limits.ts';
import { occurrenceOf } from './lines.ts';
import type { RecordId, ValuePath, ViewRecord } from './protocol/index.ts';
import type { RecordEditor } from './recordeditor.ts';
import { findValue } from './rowactions.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as editing from './texts/editing.ts';
import * as files from './texts/files.ts';
import type { Windows } from './windows.ts';

export interface Editing {
  /**
   * Ends an edit that is open in a row, as `Enter` does. Resolves when the server has the
   * change. `false`: the text is not valid, or was refused, so nothing may be saved now.
   */
  commit(): Promise<boolean>;
  /** A value is being typed, or is on its way. */
  readonly isOpen: boolean;
  /**
   * `Enter`, a double-click, or `Edit`: a scalar in place, everything else as JSON. `isOfMenu`: the
   * line was kept when a menu was opened, so it can be older than the file.
   */
  edit(line: LineRef, path: ValuePath, isOfMenu?: boolean): void;
  editRecord(line: LineRef): void;
  insertBelow(line: LineRef): void;
  /** `null`: into a list without a record. */
  insertAbove(line: LineRef | null): void;
  duplicate(line: LineRef): void;
  rename(line: LineRef, path: ValuePath): void;
  remove(line: LineRef): void;
  restore(line: LineRef): void;
  /** Whether a value of a record of this place is being typed, or is on its way. */
  holds(place: Place): boolean;
}

/** What the data view and the row actions ask `Session.editors` for. */
export interface Editors {
  readonly editing: Editing;
  readonly editor: RecordEditor;
}

/** The field is so many characters wide, at least and at most. */
const NARROW = 8;
const WIDE = 80;
/** The border and the space beside its text, in pixels: the text stands where the value stood. */
const EDGE = 5;
/** Pixels at the right that belong to the scrollbar. */
const BAR = 14;

/** No change state has this number. */
const UNKNOWN = -1;

/** Lines without a value of their own. */
const NOT_EDITED: ReadonlySet<LineRef['kind']> = new Set([
  ...(['waiting', 'more', 'gone', 'syntax-error', 'editor'] as const),
]);

/** Where a field was opened. */
export interface Held {
  readonly place: Place;
  /** A place gets other folds exactly when its ids lead to other records: after a save. */
  readonly folds: Place['folds'];
  windows: Windows | null;
  /** The connection was lost: another view comes that knows the same ids. */
  isCut: boolean;
}

/**
 * The file was saved or read again, also by another tab: the ids of now can lead to other
 * records. Another place, or none, has other folds, too.
 */
export const isMoved = (session: Session, { place, folds, windows, isCut }: Held): boolean =>
  !session.isShown(place) || place.folds !== folds || (place.windows !== windows && !isCut);

/** Why the text of a field is lost when its record is not there, or when `isMoved`. */
export function reasonOf(session: Session, own: Held): Text {
  if (!isMoved(session, own)) return editing.draftGone;
  const { place, folds, windows, isCut } = own;
  if (place.folds !== folds) return editing.draftLost;
  // Its file is closed, or its list is gone: nobody has saved or read anything.
  const isThere = session.files.includes(place.file) && place.file.places.includes(place);
  if (!isThere) return editing.draftGone;
  // Its own place is as it was, so the user has gone from it.
  return place.windows === windows || isCut ? editing.draftLeft : editing.draftLost;
}

/** A value that is being edited in place. */
interface Field extends Held {
  readonly line: LineRef;
  readonly path: ValuePath;
  /** The JSON text of before. */
  readonly before: string;
  readonly input: HTMLInputElement;
  readonly note: HTMLElement;
  /** What stands in the row under the field. */
  value: HTMLElement | null;
  /** The record as it was looked at last. */
  record: ViewRecord | null;
  /** The change state for which it is known, or is being asked, whether the value is there. */
  asked: number;
  asking: Promise<void> | null;
  /** The record or the value is gone, which was told. */
  isGone: boolean;
  isAway: boolean;
  /** Its value is on its way to the server. */
  sending: Promise<boolean> | null;
}

function isJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

export function mountEditing(session: Session, editor: RecordEditor): Editing {
  const viewport = $('viewport');
  const { changes, client } = session;
  let field: Field | null = null;
  /** The value of a field that was left, until the server has it. */
  let leaving: Promise<boolean> | null = null;
  /** Where that was. */
  let left: Place | null = null;
  /** The newest value that was asked for. */
  let wanted: symbol | null = null;

  // ---------------------------------------------------------- the field itself

  /**
   * The change state that the row of a record shows. A row that is out of date tells nothing, nor
   * does one of a record that is cut: its text can have come before the last change.
   */
  function knownFor({ windows }: Place, id: RecordId): number {
    const record = windows?.record(id);
    return !windows || !record || record.cut || windows.isOutdated ? UNKNOWN : windows.rev;
  }

  function open(line: LineRef, path: ValuePath, before: string): void {
    const place = session.placeOf(line);
    if (!place) return;
    if (field) leave(field);
    const note = h('div.edit-note', { role: 'alert', id: 'edit-note', hidden: true });
    const input = h('input.value-input', {
      ...{ type: 'text', spellcheck: false, autocomplete: 'off' },
      ...{ 'aria-label': editing.newValue, 'aria-describedby': note.id },
    });
    input.value = before;
    const own: Field = {
      ...{ line, path, place, folds: place.folds, windows: place.windows, isCut: false },
      ...{ before, input, note, value: null, record: null },
      ...{ asked: knownFor(place, line.id), asking: null, isGone: false, isAway: false, sending: null },
    };
    field = own;
    input.addEventListener('input', () => {
      if (!note.hidden) complain(own);
      setWidth(own);
      follow();
      if (own.isAway) session.view.showLine?.(line);
    });
    input.addEventListener('keydown', (event) => {
      if (event.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return;
      event.preventDefault();
      if (event.key === 'Enter' && !event.repeat) void send(own);
      // What is on its way cannot be called back.
      if (event.key === 'Escape' && !own.sending) close(own);
    });
    input.addEventListener('blur', () => {
      // Another window of the system has the focus: here it is still the active element.
      if (field === own && document.activeElement !== input) leave(own);
    });
    viewport.append(input, note);
    setWidth(own);
    follow();
    input.focus({ preventScroll: true });
    input.select();
  }

  /** The one end of each field. Nobody hears of it as the active one while it goes. */
  function close(own: Field): void {
    if (field !== own) return;
    field = null;
    const hadFocus = document.activeElement === own.input;
    uncover(own);
    own.input.remove();
    own.note.remove();
    if (!hadFocus) return;
    viewport.focus({ preventScroll: true });
    session.view.sayCurrent?.();
  }

  /** The user has gone elsewhere: a valid value counts, any other one is dropped. */
  function leave(own: Field): void {
    const text = own.input.value.trim();
    const isWanted = own.sending !== null || (text !== own.before && isJson(text));
    const sent = isWanted ? (own.sending ?? add(own, text)) : null;
    close(own);
    if (!sent) return;
    leaving = sent;
    left = own.place;
    void sent.then(() => {
      if (leaving === sent) leaving = null;
    });
  }

  /** `Enter`. The field stays until the server has the value, and when it refuses it. */
  function send(own: Field): Promise<boolean> {
    if (own.sending) return own.sending;
    const text = own.input.value.trim();
    if (text === own.before) {
      close(own);
      return Promise.resolve(true);
    }
    if (!isJson(text)) {
      complain(own);
      if (own.isAway) session.view.showLine?.(own.line);
      return Promise.resolve(false);
    }
    own.input.readOnly = true;
    own.sending = add(own, text).then((isMade) => {
      own.sending = null;
      own.input.readOnly = false;
      if (isMade) close(own);
      else if (field === own) {
        // It was told just now, and stays here for as long as the text does.
        tellNote(own, session.notice ?? data('')); // not a text: nothing
        if (own.isAway) session.view.showLine?.(own.line);
      }
      return isMade;
    });
    return own.sending;
  }

  /**
   * To a name that is not there the server would add a new value. So nothing is sent before it is
   * known that the value is still there; most often that is so already, and it is sent at once.
   */
  async function add(own: Field, text: string): Promise<boolean> {
    const { line, path, place } = own;
    const isOpen = () => !own.isGone && !isMoved(session, own);
    for (let rev = place.windows?.rev; isOpen() && rev !== undefined; rev = place.windows?.rev) {
      if (!own.asking && own.asked === rev) break;
      own.asking ??= askFor(own, rev);
      await own.asking;
    }
    if (!isOpen()) {
      lose(own, reasonOf(session, own));
      return false;
    }
    const change = { kind: 'set' as const, container: place.path, id: line.id, path, text };
    return (await changes.add(change, line)) !== null;
  }

  function complain(own: Field): void {
    if (isJson(own.input.value)) {
      own.input.removeAttribute('aria-invalid');
      own.input.classList.remove('invalid');
      own.note.hidden = true;
    } else {
      tellNote(own, editing.noValue);
    }
  }

  function tellNote({ input, note }: Field, text: Text): void {
    input.setAttribute('aria-invalid', 'true');
    input.classList.add('invalid');
    if (note.textContent !== text) say(note, text);
    note.hidden = false;
    follow();
  }

  // ------------------------------------------------------- where the field stands

  function setWidth({ input }: Field): void {
    const width = Math.min(WIDE, Math.max(NARROW, input.value.length + 2));
    input.style.width = `calc(${width}ch + ${2 * EDGE}px)`;
  }

  function uncover(own: Field): void {
    own.value?.classList.remove('covered');
    own.value?.style.removeProperty('width');
    own.value = null;
  }

  /** The element of the value in its row. A row that was drawn anew has another one. */
  function valueIn(row: Element, path: ValuePath): HTMLElement | null {
    const key = keyOf(path);
    const parts = [...row.querySelectorAll<HTMLElement>('[data-path]')];
    return parts.find(({ dataset }) => dataset.path === key) ?? null;
  }

  function follow(): void {
    const own = field;
    if (!own) return;
    const { input, note } = own;
    const row = session.view.elementOf(own.line);
    const value = row && valueIn(row, own.path);
    if (value !== own.value) {
      uncover(own);
      own.value = value;
      value?.classList.add('covered');
    }
    const frame = viewport.getBoundingClientRect();
    const { width, height } = input.getBoundingClientRect();
    if (value) value.style.width = `${width}px`;
    const under = value ?? row?.querySelector('.code');
    const at = under && (under.getClientRects()[0] ?? under.getBoundingClientRect());
    const top = at ? at.top + (at.height - height) / 2 - frame.top : 0;
    own.isAway = !at || top + height <= 0 || top >= frame.height;
    input.classList.toggle('away', own.isAway);
    // It keeps the focus where it cannot be seen, and the browser must not scroll to it.
    const y = own.isAway ? 0 : top;
    const beside = at && value ? at.left - frame.left - EDGE : 0;
    const x = Math.max(0, Math.min(beside, frame.width - BAR - width));
    input.style.top = `${y}px`;
    input.style.left = `${x}px`;
    if (note.hidden) return;
    note.classList.toggle('away', own.isAway);
    const size = note.getBoundingClientRect();
    const below = y + height + 2;
    const isRoom = below + size.height <= frame.height;
    note.style.top = `${isRoom ? below : y - size.height - 2}px`;
    note.style.left = `${Math.max(0, Math.min(x, frame.width - BAR - size.width))}px`;
  }

  // -------------------------------------------------- when its record goes away

  /** Also of a field that was left, and whose value waits. */
  function lose(own: Field, reason: Text): void {
    close(own);
    if (own.isGone) return;
    own.isGone = true;
    session.tell(reason);
  }

  function check(): void {
    const own = field;
    if (!own) return;
    if (isMoved(session, own)) {
      lose(own, reasonOf(session, own));
      return;
    }
    const { windows } = own.place;
    if (!windows) return;
    if (windows !== own.windows) Object.assign(own, { windows, isCut: false, asked: UNKNOWN });
    const record = windows.record(own.line.id);
    if (record?.state === 'deleted') {
      lose(own, editing.draftGone);
    } else if (!record || record.cut) {
      // It can be scrolled far away, or be a new one that was taken back; or it is not here whole.
      if (own.asked !== windows.rev) own.asking = askFor(own, windows.rev);
    } else if (!windows.isOutdated) {
      own.asked = windows.rev;
      if (record !== own.record && !isThere(own, record)) lose(own, editing.valueGone);
      own.record = record;
    }
  }

  /** Whether a record that is here whole still has a value at the path. */
  function isThere({ line, path }: Field, record: ViewRecord): boolean {
    if (path.length === 0 || record.valid === false) return record.valid !== false;
    return findValue(session, { ...line, kind: 'compact', path: [] }, path).value !== null;
  }

  /** Asks whether the value is there, and when it is not, whether its record is. */
  function askFor(own: Field, rev: number): Promise<void> {
    own.asked = rev;
    const { file, path: container } = own.place;
    const fields = { file: file.info.id, container, record: own.line.id };
    const isKnown = (more: { path?: ValuePath }) =>
      client.request('record.get', { ...fields, ...more }).then(
        () => true,
        (error) => error.code !== 'bad_id',
      );
    const asking = isKnown(own.path.length > 0 ? { path: own.path } : {}).then(async (isStill) => {
      if (!isStill && !own.isGone) {
        const hasRecord = own.path.length > 0 && (await isKnown({}));
        lose(own, hasRecord ? editing.valueGone : reasonOf(session, own));
      }
      if (own.asking === asking) own.asking = null;
    });
    return asking;
  }

  client.onState((state) => {
    if (state !== 'open' && field) field.isCut = true;
  });
  session.on('changes place', check);
  session.on('frame', () => {
    check();
    follow();
  });

  // ------------------------------------------------------------- what is edited

  const limit = () => client.hello?.limits.rawEdit ?? CHANGE_TEXT_MAX_BYTES;

  /** The JSON text of a value that is not here as a whole. `null`: it was told why there is none. */
  async function wholeText(line: LineRef, path: ValuePath): Promise<string | null> {
    const { id } = line;
    const place = session.placeOf(line);
    if (!place) return null;
    const fields = { file: place.file.info.id, container: place.path, record: id, path };
    const ask = (more: { full?: true }) => client.request('record.get', { ...fields, ...more });
    try {
      // Above the limit for copying the size alone is told.
      const answer = await ask({ full: true }).catch((error) => {
        if (error.code !== 'too_large') throw error;
        return ask({});
      });
      if (answer.bytes > limit()) session.tell(files.tooLarge(...bytesApart(answer.bytes, limit())));
      else if ('text' in answer && !answer.cut) return answer.text.trim();
    } catch (error) {
      session.tell(messageOf(error));
    }
    return null;
  }

  async function editValue(line: LineRef, path: ValuePath): Promise<void> {
    const own = Symbol('value');
    wanted = own;
    const { value, times, isUnclear } = findValue(session, line, path);
    if (!value) return; // behind the end of a line that is cut
    const isOther = occurrenceOf(line) !== times;
    const isPart = value.is === 'part' && value.kind !== 'string';
    const isFull = value.is === 'text' && /^[[{]/.test(value.text);
    if (value.is === 'broken' || isPart || isFull || isUnclear || isOther) {
      editor.open(line);
      return;
    }
    if (value.is === 'text') {
      open(line, path, value.text);
      return;
    }
    const place = session.placeOf(line);
    const windows = place?.windows;
    const before = document.activeElement;
    const text = await wholeText(line, path);
    // The user can have gone elsewhere meanwhile, or begun something else. After a save or a reload
    // there is another view, and the id can be that of another record.
    const isHere = place && session.isShown(place) && place.windows === windows && wanted === own;
    if (text === null || !isHere || document.activeElement !== before) return;
    if (mayEdit(line)) open(line, path, text);
  }

  // -------------------------------------------------------------- whole records

  const mayEdit = (line: LineRef): boolean => changes.mayEdit(line);

  /** Without a line it is about the place itself. Of several files nobody knows which one is meant. */
  function mayChange(line: LineRef | null): boolean {
    const ofAll = session.isOneOfSeveral ? null : session.place;
    const place = line ? session.placeOf(line) : ofAll;
    if (!place) return false;
    if (!changes.isSaving(place.file)) return true;
    session.tell(editing.waitForSave);
    return false;
  }

  /** The change that has made a new record. `null`: it is not pending any more. */
  async function insertOf(file: FileTab, id: RecordId): Promise<number | null> {
    for (let known = -1; ; ) {
      // The newest ones first: it is most often among them.
      await changes.list(file, known >= 0);
      const { entries, older } = file.pending;
      const own = entries?.find(
        (entry) => (entry.kind === 'insert' || entry.kind === 'duplicate') && entry.id === id,
      );
      if (own) return own.seq;
      // When they cannot be read, that was told, and there are no more than before.
      if (!entries || older === 0 || entries.length <= known) return null;
      known = entries.length;
    }
  }

  /**
   * The file was read again or saved since the line was seen: its id can be that of another record,
   * or of none. That was told. To be asked first: nobody finds such a record to tell more of it.
   */
  function isOld(line: LineRef): boolean {
    const { rev } = line;
    if (rev === undefined || session.placeOf(line)?.windows?.isOfThis(rev)) return false;
    session.tell(editing.menuOutdated);
    return true;
  }

  /** A file is named only where there are several. */
  const ofList = <T>({ file }: LineRef, own: T): [T?] => (file === undefined ? [] : [own]);

  /** When a new record goes that was the current one, the record beside it is current. */
  function moveOnFrom(id: RecordId, place: Place): void {
    const { windows } = place;
    const beside =
      windows && [windows.next(id, 1), windows.next(id, -1)].find((one) => typeof one === 'object');
    if (!beside) return;
    const stop = windows.onChange(() => {
      if (windows.record(id)) return;
      stop();
      if (!session.isShown(place) || place.current?.id !== id) return;
      session.view.select?.({
        ...{ id: beside.id, key: keyOf([]), path: [], kind: 'compact' },
        ...session.fileIn(place),
      });
      session.view.sayCurrent?.();
    });
  }

  async function remove(line: LineRef): Promise<void> {
    const place = session.placeOf(line);
    if (!place || !mayEdit(line)) return;
    const { file } = place;
    if (place.windows?.record(line.id)?.state === 'inserted') {
      // It was never in the file, so it is taken back, with all that was changed in it.
      const seq = await insertOf(file, line.id);
      if (!session.isShown(place)) return;
      if (seq === null) {
        session.tell(editing.noSuchChange);
        return;
      }
      moveOnFrom(line.id, place);
      await changes.revert(seq, line.rev, ...ofList(line, file));
      return;
    }
    await changes.add({ kind: 'delete', container: place.path, id: line.id }, line);
    session.view.sayCurrent?.();
  }

  async function duplicate(line: LineRef): Promise<void> {
    const place = session.placeOf(line);
    if (!place || !mayEdit(line)) return;
    const id = await changes.add({ kind: 'duplicate', container: place.path, id: line.id }, line);
    if (id !== null) session.tell(editing.duplicated);
  }

  async function restore(line: LineRef): Promise<void> {
    const place = session.placeOf(line);
    if (place) await changes.restore(line.id, line.rev, ...ofList(line, place));
    session.view.sayCurrent?.();
  }

  /**
   * Of members with one name only the one that was clicked is renamed. A path cannot lead to one in
   * the first of two objects with the same name: there the record is edited.
   */
  function rename(line: LineRef, path: ValuePath): void {
    const { times, isUnclear } = findValue(session, line, path);
    if (isUnclear) {
      editor.open(line);
      return;
    }
    const isCut = session.placeOf(line)?.windows?.record(line.id)?.cut ?? false;
    const { nth = occurrenceOf(line), ...one } = line;
    // Of a record that is not here whole nobody knows whether the name comes once more.
    const isOneOfMany = path.length > 0 && (times > 1 || nth > 1 || isCut);
    editor.rename(isOneOfMany ? { ...one, nth } : one, path);
  }

  return {
    commit() {
      wanted = null; // no field opens while the file is saved
      return field ? send(field) : (leaving ?? Promise.resolve(true));
    },
    get isOpen() {
      return field !== null || leaving !== null;
    },
    edit(line, path, isOfMenu) {
      if (NOT_EDITED.has(line.kind) || (isOfMenu && isOld(line)) || !mayEdit(line)) return;
      if (line.kind === 'lazy') session.tell(editing.zoomToEdit);
      else void editValue(changes.seen(line), path);
    },
    editRecord(line) {
      if (!isOld(line) && mayEdit(line)) editor.open(changes.seen(line));
    },
    insertBelow(line) {
      if (mayChange(line) && !isOld(line)) editor.insert(changes.seen(line), false);
    },
    insertAbove(line) {
      if (mayChange(line) && !(line && isOld(line))) editor.insert(line && changes.seen(line), true);
    },
    rename(line, path) {
      if (!isOld(line) && mayEdit(line)) rename(changes.seen(line), path);
    },
    duplicate(line) {
      if (!isOld(line)) void duplicate(changes.seen(line));
    },
    remove(line) {
      if (!isOld(line)) void remove(changes.seen(line));
    },
    restore(line) {
      if (!isOld(line)) void restore(changes.seen(line));
    },
    holds: (place) => field?.place === place || (leaving !== null && left === place),
  };
}
