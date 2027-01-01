// The JSON editor in place of a record, or as a new one, and the field for a new name.
//
// The text of a record is never made from parsed values: a number above 2^53 or `1.0` would
// change. It is indented from its tokens, and sent without the space outside its strings,
// because the server does the spacing.
import type { Editor } from './changes.ts';
import { messageOf } from './client.ts';
import { $, h, say } from './dom.ts';
import { type Held, isMoved, reasonOf } from './editing.ts';
import type { FileTab, LineRef, Place } from './files.ts';
import { keyOf } from './folds.ts';
import { bytesApart, shownText } from './format.ts';
import { tokensOf } from './jsontext.ts';
import { openPopover, type Popover } from './layers.ts';
import { CHANGE_TEXT_MAX_BYTES } from './limits.ts';
import type { Change, RecordId, ValuePath, ViewRecord } from './protocol/index.ts';
import { findValue } from './rowactions.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as editing from './texts/editing.ts';
import * as files from './texts/files.ts';
import * as recordEditor from './texts/record_editor.ts';

export interface RecordEditor {
  /** Asks for the text of the record, then opens on it. */
  open(line: LineRef): void;
  /** Opens a new record. With `before` it goes in front of the first one. */
  insert(line: LineRef | null, before: boolean): void;
  /** The element for a line of the kind `editor`. The same one as long as the editor is open. */
  element(): HTMLElement;
  /** Asks for the new name of a member, beside its line. */
  rename(line: LineRef, path: ValuePath): void;
  /** Whether it is open in a list of this file, on a text that was changed and not applied. */
  hasDraft(file: FileTab): boolean;
  /** Ends a new name that is being typed, as `Enter` does. `false`: it was refused, or waits. */
  commitName(): Promise<boolean>;
  readonly isNaming: boolean;
  /** Whether a name in a record of this place is being typed. */
  holds(place: Place): boolean;
}

/** The text area is as high as its lines, at least and at most so many. */
const FEW_LINES = 5;
const MANY_LINES = 22;
/** So much of the message of a fault stands below the text. */
const FAULT_SHOWN = 90;
/** An indented text longer than so many times the limit of a change stays as it is. */
const GROWTH = 4;
/** Nor is a text indented to more lines: the browser lays out all of them, with each key. */
const INDENT_LINES = 10_000;
const NEW_RECORD = '{\n  \n}';
/** Where the cursor stands in `NEW_RECORD`: at the end of the blank line. */
const NEW_CURSOR = 4;

const encoder = new TextEncoder();
const bytesOf = (text: string): number => encoder.encode(text).length;

/**
 * A valid text indented by two. One that would grow beyond `cap` characters, or have too many
 * lines, stays as it is; has it too many lines as it is, it is shown in one.
 */
function indented(text: string, cap: number): string {
  let out = '';
  let lines = 1;
  let depth = 0;
  /** A bracket was opened, and nothing stands in it yet. */
  let isEmpty = false;
  const line = () => {
    lines += 1;
    return `\n${'  '.repeat(depth)}`;
  };
  for (const { kind, text: token } of tokensOf(text)) {
    if (kind === 'space') continue;
    if (kind === 'close') {
      depth -= 1;
      if (!isEmpty) out += line();
    } else if (isEmpty) {
      out += line();
    }
    isEmpty = kind === 'open';
    out += kind === 'colon' ? ': ' : token;
    if (kind === 'open') depth += 1;
    else if (kind === 'comma') out += line();
    if (out.length > cap || lines > INDENT_LINES) {
      return text.split('\n').length > INDENT_LINES ? compact(text) : text;
    }
  }
  return out;
}

/** Half of a surrogate pair, which the program reads only as an escape. */
const LONE = /\p{Surrogate}/gu;

/** A valid text without the space outside its strings, as it can be sent. */
function compact(text: string): string {
  const parts: string[] = [];
  for (const token of tokensOf(text)) if (token.kind !== 'space') parts.push(token.text);
  return parts.join('').replace(LONE, (half) => `\\u${half.charCodeAt(0).toString(16)}`);
}

/** What is wrong with a text; `null`: it is JSON. */
function faultOf(text: string): string | null {
  try {
    JSON.parse(text);
    return null;
  } catch (error) {
    // A browser quotes a part of the text, with its line breaks.
    return (error as Error).message.replace(/\s+/g, ' ');
  }
}

function linesOf(text: string): number {
  let lines = 1;
  for (let at = text.indexOf('\n'); at >= 0 && lines < MANY_LINES; at = text.indexOf('\n', at + 1)) {
    lines += 1;
  }
  return Math.max(FEW_LINES, lines);
}

const recordLine = (id: RecordId): LineRef => ({ id, key: keyOf([]), path: [], kind: 'compact' });

export function mountRecordEditor(session: Session): RecordEditor {
  const viewport = $('viewport');
  const { changes, client } = session;
  const limit = () => client.hello?.limits.rawEdit ?? CHANGE_TEXT_MAX_BYTES;

  // ------------------------------------------------------------- the element

  const area = h('textarea.record-text', {
    ...{ spellcheck: false, wrap: 'off', autocomplete: 'off', autocapitalize: 'off' },
    'aria-label': recordEditor.recordAsJson,
  });
  const status = h('span.form-note', { role: 'status' });
  const refusal = h('p.form-note.bad.refusal', { role: 'alert', hidden: true });
  const number = h('span.new-number', { hidden: true }, editing.newNumber);
  const cancelButton = h('button.btn', { type: 'button', onclick: () => cancel() }, common.cancel);
  const applyButton = h(
    'button.btn.primary',
    { type: 'button', onclick: () => void apply() },
    recordEditor.apply,
  );
  const root = h(
    'div.record-editor',
    {},
    number,
    h('div.editor-box', {}, area, h('div.editor-bar', {}, status, h('span.grow'), cancelButton, applyButton)),
    refusal,
  );

  /** The editor whose draft stands in the text area. */
  let shown: Editor | null = null;
  /** Another one with each editor that is opened here. */
  let opened = 0;
  /** The text of the record that an editor of a place was opened on. */
  const originals = new WeakMap<Place, string>();
  /** The newest record whose text was asked for. */
  let wanted: symbol | null = null;
  let isSending = false;
  /** The editor was opened, and its text area has not had the focus yet. */
  let wantsFocus = false;
  let isAway = false;
  let scrolled = { top: 0, left: 0 };

  function check(): void {
    const text = area.value;
    area.rows = linesOf(text);
    let fault = faultOf(text);
    let said = fault === null ? recordEditor.validJson : editing.notJson(data(shownText(fault, FAULT_SHOWN)));
    // The indent does not count; most texts are short enough with it.
    const isLong = text.length * 3 > limit() && bytesOf(text) > limit();
    // An escape is longer than what it stands for.
    if (fault === null && (isLong || text.search(LONE) >= 0)) {
      const bytes = bytesOf(compact(text));
      if (bytes > limit()) fault = said = files.tooLarge(...bytesApart(bytes, limit()));
    }
    if (status.textContent !== said) say(status, said);
    status.classList.toggle('bad', fault !== null);
    applyButton.disabled = isSending || fault !== null;
  }

  /** The place on the screen where the editor is open; in a list it can be that of any file. */
  function editedPlace(): Place | null {
    const { edited } = session.changes;
    return edited && session.isShown(edited) ? edited : null;
  }

  /** The draft of the editor on the screen, if there is one, stands in the text area. */
  function sync(): void {
    const editor = editedPlace()?.editor ?? null;
    if (!editor || editor === shown) return;
    shown = editor;
    number.hidden = !editor.isNew;
    // Setting a value moves the cursor, so only another text is set.
    if (area.value !== editor.text) {
      area.value = editor.text;
      refusal.hidden = true;
    }
    check();
  }

  const isDrawn = (): boolean => viewport.querySelector('.flow')?.contains(root) ?? false;

  function focusArea(): void {
    if (!wantsFocus || !isDrawn()) return;
    wantsFocus = false;
    area.focus({ preventScroll: true });
  }

  area.addEventListener('input', () => {
    // A save puts another object into the place, so it is asked for each time.
    const editor = editedPlace()?.editor;
    if (editor) editor.text = area.value;
    refusal.hidden = true;
    check();
  });
  area.addEventListener('scroll', () => {
    scrolled = { top: area.scrollTop, left: area.scrollLeft };
  });
  root.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    const isApply = event.key === 'Enter' && (event.ctrlKey || event.metaKey);
    if (!isApply && event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    if (isApply) void apply();
    else cancel();
  });

  // ------------------------------------------------------------- what it does

  /** The record is the current line, and the data view has the focus. */
  function back(id: RecordId | null, place: Place): void {
    if (id !== null) session.view.select?.({ ...recordLine(id), ...session.fileIn(place) });
    session.view.focus();
    session.view.sayCurrent?.();
  }

  function cancel(): void {
    const place = editedPlace();
    if (!place?.editor || isSending) return;
    const { id } = place.editor;
    changes.closeEditor();
    back(id, place);
  }

  /** A new record is the current line as soon as it is here. */
  function goToNew(place: Place, id: RecordId): void {
    const { windows } = place;
    session.view.focus();
    if (!windows) return;
    const isThere = () => {
      if (!session.isShown(place) || place.windows !== windows) return true;
      if (!windows.record(id)) return false;
      back(id, place);
      return true;
    };
    if (isThere()) return;
    const stop = windows.onChange(() => {
      if (isThere()) stop();
    });
  }

  /** Makes a change. `said`: what was told meanwhile, never a sentence from before. */
  async function make(
    change: () => Promise<RecordId | null>,
  ): Promise<{ made: RecordId | null; said: Text }> {
    let notice: Text | null = null;
    const stop = session.on('notice', () => {
      notice = session.notice;
    });
    const made = await change();
    stop();
    return { made, said: notice || recordEditor.notMade };
  }

  async function apply(): Promise<void> {
    const place = editedPlace();
    const editor = place?.editor;
    if (!place || !editor || applyButton.disabled) return;
    const { id, isNew } = editor;
    const text = area.value;
    // Nothing was changed here, so a change of another tab is not undone.
    if (!isNew && text === originals.get(place)) {
      cancel();
      return;
    }
    const sent = { container: place.path, text: compact(text) };
    const change: Change = isNew
      ? { kind: 'insert', after: id, ...sent }
      : { kind: 'replace', id: id as RecordId, ...sent };
    const own = opened;
    isSending = true;
    area.readOnly = true;
    applyButton.disabled = true;
    refusal.hidden = true;
    const { made, said } = await make(() => addTo(place, change, id));
    isSending = false;
    area.readOnly = false;
    check();
    if (own !== opened) return;
    if (made === null) {
      // It stays here until the text changes.
      say(refusal, said);
      refusal.hidden = false;
      return;
    }
    const isHere = session.isShown(place);
    changes.closeEditor();
    if (!isHere) return;
    if (isNew) goToNew(place, made);
    else back(id, place);
  }

  function addTo(place: Place, change: Change, id: RecordId | null): Promise<RecordId | null> {
    const inList = session.fileIn(place);
    const line = id === null ? undefined : { ...recordLine(id), ...inList };
    return inList.file === undefined ? changes.add(change, line) : changes.add(change, line, place);
  }

  function show(id: RecordId | null, text: string, isNew: boolean, place: Place | null): void {
    if (!place) return;
    wanted = null;
    opened += 1;
    if (isNew) originals.delete(place);
    else originals.set(place, text);
    // The one before it can be of the same text, and its refusal is not this one's.
    shown = null;
    refusal.hidden = true;
    wantsFocus = true;
    scrolled = { top: 0, left: 0 };
    changes.openEditor(id, text, isNew, place);
    sync();
    const cursor = isNew ? NEW_CURSOR : 0;
    area.setSelectionRange(cursor, cursor);
    area.scrollTop = 0;
    area.scrollLeft = 0;
    focusArea();
  }

  const tooLarge = (bytes: number) =>
    session.tell(recordEditor.tooLargeToEdit(...bytesApart(bytes, limit())));

  async function open(line: LineRef): Promise<void> {
    const place = session.placeOf(line);
    if (!place) return;
    const size = place.windows?.record(line.id)?.bytes ?? 0;
    if (size > limit()) {
      tooLarge(size);
      return;
    }
    const own = Symbol('record');
    wanted = own;
    const { windows, path: container, file } = place;
    const before = document.activeElement;
    const fields = { file: file.info.id, container, record: line.id, full: true };
    const answer = await client.request('record.get', fields).catch((error: Error) => {
      session.tell(messageOf(error));
      return null;
    });
    // The user can have gone elsewhere meanwhile, or begun something else. After a save or a
    // reload there is another view, and the id can lead to another record.
    const isHere = session.isShown(place) && place.windows === windows && wanted === own;
    const now = document.activeElement;
    // What the user types into meanwhile is not left. A button that goes, or a row, is no reason.
    // not a text: a selector of elements
    const isElsewhere = now !== before && now?.matches('input, textarea, select, dialog *');
    if (!answer || !isHere || isElsewhere) return;
    if (answer.bytes > limit()) {
      tooLarge(answer.bytes);
      return;
    }
    if (!('text' in answer) || answer.cut || !changes.mayEdit(line)) return;
    // A text area knows one kind of line end.
    const raw = answer.text.replace(/\r\n?/g, '\n');
    const text = answer.valid === false ? raw : indented(raw.trim(), GROWTH * limit());
    show(line.id, text, false, place);
  }

  // ------------------------------------------------------------- the new name

  interface Naming extends Held {
    readonly popover: Popover;
    readonly id: RecordId;
    /** Of the record when the field was opened. Which of several equal names is meant, only it tells. */
    readonly text: string;
    /** The line and the value whose name is changed. */
    readonly line: LineRef;
    readonly path: ValuePath;
    /** The change state in which it was looked at last. */
    rev: number;
    /** Something has changed the record, or nobody knows, and it was not looked at since. */
    isTouched: boolean;
    /** The view is another one, and what has changed meanwhile was not told. */
    isBack: boolean;
    isSending: boolean;
    /** The user has confirmed it while the record was read again. */
    isWanted: boolean;
    send(): Promise<void>;
  }
  let naming: Naming | null = null;

  function rename(line: LineRef, path: ValuePath): void {
    const place = session.placeOf(line);
    const record = place?.windows?.record(line.id);
    const name = path.length === 0 ? record?.key : path.at(-1);
    const row = session.view.elementOf(line);
    if (!place || !record || typeof name !== 'string' || !row) return;
    // A field of one line would lose the line breaks of such a name. The editor of a record
    // shows the names in it, but not that of the record itself.
    if (path.length > 0 && /[\r\n]/.test(name)) {
      void open(line);
      return;
    }
    const input = h('input.new-key', {
      ...{ type: 'text', spellcheck: false, autocomplete: 'off', autocapitalize: 'off' },
      'aria-label': recordEditor.newKey,
    });
    input.value = name;
    // Without the line breaks that such a field leaves out.
    const before = input.value;
    const note = h('p.form-note.bad', { role: 'alert', hidden: true });
    const confirm = h('button.btn.primary', { type: 'button', onclick: () => void send() }, common.rename);
    const close = h('button.btn', { type: 'button', onclick: () => popover.close() }, common.cancel);
    const content = h('div.rename-key', {}, input, note, h('div.rename-bar', {}, close, confirm));
    const anchor = row.querySelector('.code') ?? row;
    const popover = openPopover(anchor, content, {
      label: recordEditor.renameKey,
      onClose: () => {
        if (naming === own) naming = null;
      },
    });
    const { windows } = place;
    const own: Naming = {
      ...{ popover, place, folds: place.folds, windows, id: line.id, text: record.text, line, path },
      ...{ rev: windows?.rev ?? 0, isTouched: windows?.isOutdated ?? false, isBack: false },
      ...{ isCut: false, isSending: false, isWanted: false, send },
    };
    naming = own;
    input.select();
    input.addEventListener('input', () => {
      note.hidden = true;
      waits(false);
    });
    input.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' || event.isComposing) return;
      event.preventDefault();
      if (!event.repeat) void send();
    });

    /** The user sees that the name was taken and waits for the record. */
    function waits(isWanted: boolean): void {
      own.isWanted = isWanted;
      confirm.disabled = isWanted;
      input.setAttribute('aria-busy', String(isWanted));
    }

    async function send(): Promise<void> {
      if (naming !== own || input.readOnly) return;
      const to = input.value;
      if (to === before) {
        done();
        return;
      }
      checkNaming();
      if (naming !== own) return;
      waits(own.isTouched || own.isBack);
      if (own.isWanted) return;
      own.isSending = true;
      input.readOnly = true;
      confirm.disabled = true;
      const known = own.place.windows?.record(line.id) ?? null;
      const { made, said } = await make(() => changes.rename(line, path, to));
      own.isSending = false;
      input.readOnly = false;
      confirm.disabled = false;
      if (naming !== own) return;
      if (made === null) {
        say(note, said);
        note.hidden = false;
        checkNaming();
        return;
      }
      done();
      // The line of a record has no name of its own.
      if (path.length === 0) session.view.select?.(line);
      else goToRenamed(own.place, line, [...path.slice(0, -1), to], known);
    }

    function done(): void {
      popover.close();
      session.view.focus();
      session.view.sayCurrent?.();
    }
  }

  /**
   * The line keeps being the current one under its new name. The record comes with it only after
   * the answer, and until then no line has that name. `before`: the record with the old one.
   */
  function goToRenamed(place: Place, line: LineRef, to: ValuePath, before: ViewRecord | null): void {
    const { windows } = place;
    if (!windows) return;
    const isThere = () => {
      if (place.windows === windows && windows.record(line.id) === before) return false;
      // Without a line of the old name the one around it is current. Who has gone elsewhere stays there.
      const { current } = place;
      const isAround =
        !current || (current.id === line.id && current.path.every((step, at) => step === line.path[at]));
      if (session.isShown(place) && isAround) session.view.select?.({ ...line, path: to, key: keyOf(to) });
      return true;
    };
    if (isThere()) return;
    const stop = windows.onChange(() => {
      if (isThere()) stop();
    });
  }

  function loseNaming(own: Naming, reason: Text): void {
    own.popover.close();
    session.view.focus();
    session.tell(reason);
  }

  /** Whether the field still is about the name for which it was opened. */
  function checkNaming(): void {
    const own = naming;
    if (!own) return;
    if (isMoved(session, own)) {
      loseNaming(own, reasonOf(session, own));
      return;
    }
    const { windows } = own.place;
    if (!windows) return;
    if (windows !== own.windows) Object.assign(own, { windows, isCut: false, isBack: true });
    // What is on its way can be the change itself.
    if (own.isSending || windows.isOutdated) return;
    const rev = windows.seenRev(own.id);
    if (own.isBack && rev === undefined) return;
    if (own.isBack && rev !== own.rev) own.isTouched = true;
    const record = windows.record(own.id);
    // Of one that is not here whole, nobody sees what has changed.
    const isUnseen = own.isTouched && (!record || record.cut);
    if (isUnseen || (record && record.text !== own.text)) {
      // Only a record that is here whole can tell that the member is not there any more.
      const isGone = record && !record.cut && findValue(session, own.line, own.path).value === null;
      loseNaming(own, isGone ? editing.valueGone : recordEditor.nameLost);
      return;
    }
    const { isWanted } = own;
    Object.assign(own, { isTouched: false, isBack: false, isWanted: false, rev: windows.rev });
    if (isWanted) void own.send();
  }

  client.on('changes.updated', ({ file, touched }) => {
    if (naming?.place.file.info.id !== file) return;
    if (!touched || touched.includes(naming.id)) naming.isTouched = true;
  });
  client.onState((state) => {
    if (state !== 'open' && naming) naming.isCut = true;
  });
  session.on('changes place', () => {
    checkNaming();
    sync();
  });
  session.on('frame', () => {
    checkNaming();
    if (!isDrawn()) {
      isAway = true;
      return;
    }
    // A text area that was out of the page begins at its top again.
    if (isAway) Object.assign(area, { scrollTop: scrolled.top, scrollLeft: scrolled.left });
    isAway = false;
    focusArea();
  });

  return {
    open: (line) => void open(line),
    insert(line, before) {
      const place = line ? session.placeOf(line) : session.place;
      show(before || !line ? null : line.id, NEW_RECORD, true, place);
    },
    element() {
      sync();
      return root;
    },
    rename,
    get isNaming() {
      return naming !== null;
    },
    async commitName() {
      const own = naming;
      await own?.send();
      return own === null || naming !== own;
    },
    holds: (place) => naming?.place === place,
    hasDraft: ({ places }) =>
      places.some((place) => {
        const { editor } = place;
        return editor && editor.text !== (editor.isNew ? NEW_RECORD : originals.get(place));
      }),
  };
}
