// Editing in the rows: a value in place, a record as JSON, and what the row actions do with
// whole records.
//
// The field of a value is no part of its row. Rows are drawn again whenever something comes from
// the server, and leave the page when they are scrolled away; an element that is taken out of the
// page loses the focus, and a word that is being typed. So the field stands over the row, and
// follows it with each frame.
import { $ } from './dom.ts';
import { h, say } from './doors.ts';
import type { FileTab, LineRef, Place } from './files.ts';
import { keyOf } from './folds.ts';
import { CHANGE_TEXT_MAX_BYTES } from './limits.ts';
import type { RecordId, ValuePath, ViewRecord } from './protocol/index.ts';
import type { RecordEditor } from './recordeditor.ts';
import { findValue } from './rowactions.ts';
import type { Session } from './session.ts';
import { type Text, told } from './text.ts';
import * as editing from './texts/editing.ts';
import * as files from './texts/files.ts';
import type { Windows } from './windows.ts';

export interface Editing {
  /**
   * Ends an edit that is open in a row, as `Enter` does. Resolves when the server has the
   * change. `false`: the text is not valid, or was refused, so nothing may be saved now.
   */
  commit(): Promise<boolean>;
  /** `Enter`, a double-click, or `Edit`: a scalar in place, everything else as JSON. */
  edit(line: LineRef, path: ValuePath): void;
  editRecord(line: LineRef): void;
  insertBelow(line: LineRef): void;
  insertAbove(line: LineRef): void;
  duplicate(line: LineRef): void;
  rename(line: LineRef, path: ValuePath): void;
  remove(line: LineRef): void;
  restore(line: LineRef): void;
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

/** A value that is being edited in place. */
interface Field {
  readonly line: LineRef;
  readonly path: ValuePath;
  readonly place: Place;
  /** A place gets other folds exactly when its ids lead to other records: after a save. */
  readonly folds: Place['folds'];
  windows: Windows | null;
  /** The connection was lost: another view comes that knows the same ids. */
  isCut: boolean;
  /** The JSON text of before. */
  readonly before: string;
  readonly input: HTMLInputElement;
  readonly note: HTMLElement;
  /** What stands in the row under the field. */
  value: HTMLElement | null;
  /** The record as it was looked at last. */
  record: ViewRecord | null;
  /** The change state for which the server was asked whether the record is there. */
  asked: number;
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

/**
 * Which of several values with the same path a line shows: see `LineRef.key`. On the one line of a
 * closed record nobody can tell, so it counts as the first.
 */
const timeOf = ({ key, path }: LineRef): number => Number(key.slice(keyOf(path).length + 1)) || 1;

export function mountEditing(session: Session, editor: RecordEditor): Editing {
  const viewport = $('viewport');
  const { changes, client } = session;
  let field: Field | null = null;
  /** The value of a field that was left, until the server has it. */
  let leaving: Promise<boolean> | null = null;
  /** The newest value that was asked for. */
  let wanted: symbol | null = null;

  // ---------------------------------------------------------- the field itself

  function open(line: LineRef, path: ValuePath, before: string): void {
    const { place } = session;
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
      // A row that is out of date says nothing of its record.
      asked: place.windows && !place.windows.isOutdated ? place.windows.rev : UNKNOWN,
      ...{ isAway: false, sending: null },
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
      event.stopPropagation();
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
        tellNote(own, told(session.notice ?? ''));
        if (own.isAway) session.view.showLine?.(own.line);
      }
      return isMade;
    });
    return own.sending;
  }

  async function add({ line, path, place }: Field, text: string): Promise<boolean> {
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

  function lose(own: Field, reason: Text): void {
    close(own);
    session.tell(reason);
  }

  function check(): void {
    const own = field;
    if (!own) return;
    // Another place, or none, has other folds, too.
    if (session.place?.folds !== own.folds) {
      lose(own, editing.draftLost);
      return;
    }
    const { windows } = own.place;
    if (windows !== own.windows) {
      // The file was saved or read again, also by another tab: its ids can lead to other records.
      if (!own.isCut) {
        lose(own, editing.draftLost);
        return;
      }
      if (!windows) return;
      own.windows = windows;
      own.isCut = false;
    }
    if (!windows) return;
    const record = windows.record(own.line.id);
    if (record?.state === 'deleted') {
      lose(own, editing.draftLost);
    } else if (!record) {
      if (own.asked !== windows.rev) void askFor(own, windows.rev);
    } else if (record !== own.record) {
      own.record = record;
      if (!windows.isOutdated) own.asked = windows.rev;
      if (!isThere(own, record)) lose(own, editing.valueGone);
    }
  }

  /** Whether the record still has a value at the path. When it is cut nobody knows. */
  function isThere({ line, path }: Field, record: ViewRecord): boolean {
    if (path.length === 0 || record.cut || record.valid === false) return record.valid !== false;
    return findValue(session, { ...line, kind: 'compact', path: [] }, path).value !== null;
  }

  /** It can be scrolled far away, or be a new record that was taken back. */
  async function askFor(own: Field, rev: number): Promise<void> {
    own.asked = rev;
    const { file, path: container } = own.place;
    const fields = { file: file.info.id, container, record: own.line.id };
    const code = await client.request('record.get', fields).then(
      () => null,
      (error) => error.code,
    );
    if (code === 'bad_id' && field === own) lose(own, editing.draftLost);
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
  async function wholeText({ id }: LineRef, path: ValuePath): Promise<string | null> {
    const { place } = session;
    if (!place) return null;
    const fields = { file: place.file.info.id, container: place.path, record: id, path };
    const ask = (more: { full?: true }) => client.request('record.get', { ...fields, ...more });
    try {
      // Above the limit for copying the size alone is told.
      const answer = await ask({ full: true }).catch((error) => {
        if (error.code !== 'too_large') throw error;
        return ask({});
      });
      if (answer.bytes > limit()) session.tell(files.tooLarge(answer.bytes, limit()));
      else if ('text' in answer && !answer.cut) return answer.text.trim();
    } catch (error) {
      session.tell((error as Error).message);
    }
    return null;
  }

  async function editValue(line: LineRef, path: ValuePath): Promise<void> {
    const own = Symbol('value');
    wanted = own;
    const { value, times, isUnclear } = findValue(session, line, path);
    if (!value) return; // behind the end of a line that is cut
    const isOther = timeOf(line) !== times;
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
    const { place } = session;
    const folds = place?.folds;
    const before = document.activeElement;
    const text = await wholeText(line, path);
    // The user can have gone elsewhere meanwhile, or begun something else.
    const isHere = session.place === place && place?.folds === folds && wanted === own;
    if (text === null || !isHere || document.activeElement !== before) return;
    if (changes.mayEdit(line.id)) open(line, path, text);
  }

  // -------------------------------------------------------------- whole records

  function mayChange(): boolean {
    if (session.readOnly || !session.active) return false;
    if (session.active.pending.saving === null) return true;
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

  async function remove(line: LineRef): Promise<void> {
    const { active: file, place } = session;
    if (!file || !place || !changes.mayEdit(line.id)) return;
    if (place.windows?.record(line.id)?.state === 'inserted') {
      // It was never in the file, so it is taken back, with all that was changed in it.
      const seq = await insertOf(file, line.id);
      if (session.active !== file) return;
      if (seq === null) session.tell(editing.noSuchChange);
      else await changes.revert(seq);
    } else {
      await changes.add({ kind: 'delete', container: place.path, id: line.id }, line);
    }
    session.view.sayCurrent?.();
  }

  async function duplicate(line: LineRef): Promise<void> {
    const { place } = session;
    if (!place || !changes.mayEdit(line.id)) return;
    const id = await changes.add({ kind: 'duplicate', container: place.path, id: line.id }, line);
    if (id !== null) session.tell(editing.duplicated);
  }

  async function restore(line: LineRef): Promise<void> {
    await changes.restore(line.id);
    session.view.sayCurrent?.();
  }

  return {
    commit() {
      wanted = null; // no field opens while the file is saved
      return field ? send(field) : (leaving ?? Promise.resolve(true));
    },
    edit(line, path) {
      if (NOT_EDITED.has(line.kind) || !changes.mayEdit(line.id)) return;
      if (line.kind === 'lazy') session.tell(editing.zoomToEdit);
      else void editValue(line, path);
    },
    editRecord(line) {
      if (changes.mayEdit(line.id)) editor.open(line);
    },
    insertBelow(line) {
      if (mayChange()) editor.insert(line, false);
    },
    insertAbove(line) {
      if (mayChange()) editor.insert(line, true);
    },
    rename(line, path) {
      if (changes.mayEdit(line.id)) editor.rename(line, path);
    },
    duplicate: (line) => void duplicate(line),
    remove: (line) => void remove(line),
    restore: (line) => void restore(line),
  };
}
