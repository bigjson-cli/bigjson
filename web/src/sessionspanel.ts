// The session button with its menu, and the dialogs of sessions: UI reference 15. Also
// what other panels need of them: how a session is opened from anywhere, and how one is
// deleted.
import { RequestError } from './client.ts';
import { $, icon } from './dom.ts';
import { h, openDialog, openMenu, type StrictItem, say, sayAs, toast } from './doors.ts';
import { formatBytes } from './format.ts';
import type { SessionId, SessionInfo, SessionState } from './protocol/index.ts';
import { sentence } from './saveas.ts';
import type { Session } from './session.ts';
import { data, type Text, told } from './text.ts';
import * as common from './texts/common.ts';
import * as pending from './texts/pending.ts';
import * as texts from './texts/session_dialogs.ts';
import * as sessionTexts from './texts/sessions.ts';
import * as storage from './texts/storage.ts';
import * as topBar from './texts/top_bar.ts';

/** A session's name has so many characters at most: design spec, section 14a. */
const NAME_CHARS = 64;
const NAME_RULE = sessionTexts.nameLength(NAME_CHARS);
/** The menu offers so many sessions, the ones used last. */
const MENU_SESSIONS = 5;
/** With so many sessions, they can be found by name. */
const FIND_FROM = 8;

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const DATE = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

/** `now`, `5 minutes`, `2 days`, `3 weeks`, then the date. */
export function lastUsed(usedAt: number, now = Date.now()): Text {
  const age = now - usedAt;
  if (age < MINUTE) return texts.now;
  if (age < HOUR) return texts.minutesAgo(Math.floor(age / MINUTE));
  if (age < DAY) return texts.hoursAgo(Math.floor(age / HOUR));
  if (age < 7 * DAY) return texts.daysAgo(Math.floor(age / DAY));
  if (age < 35 * DAY) return texts.weeksAgo(Math.floor(age / (7 * DAY)));
  return data(DATE.format(usedAt));
}

export const STATES: Record<SessionState, Text | ''> = {
  free: '',
  open: texts.stateOpen,
  elsewhere: texts.stateElsewhere,
  damaged: texts.stateDamaged,
};

const asError = (error: unknown): RequestError =>
  error instanceof RequestError ? error : new RequestError('internal', data(String(error)));

// ------------------------------------------------------------------- switching

/** The switches of one tab that run, so that the page can say what is being opened. */
interface Switches {
  /** The name of the session that is being opened; `null` while none is. */
  readonly opening: string | null;
  on(run: () => void): () => void;
  /** Runs a request that opens another session. Gives why it failed, `null` when it did not. */
  during(name: string | null, request: () => Promise<void>): Promise<RequestError | null>;
}

const switches = new WeakMap<Session, Switches>();

function switchesOf(session: Session): Switches {
  const known = switches.get(session);
  if (known) return known;
  const listeners = new Set<() => void>();
  const running: { name: string | null }[] = [];
  const tell = () => {
    for (const run of listeners) run();
  };
  const made: Switches = {
    get opening() {
      return running.at(-1)?.name ?? null;
    },
    on(run) {
      listeners.add(run);
      return () => listeners.delete(run);
    },
    async during(name, request) {
      const own = { name };
      running.push(own);
      tell();
      try {
        await request();
        return null;
      } catch (error) {
        return asError(error);
      } finally {
        running.splice(running.indexOf(own), 1);
        tell();
      }
    },
  };
  switches.set(session, made);
  return made;
}

/** Says why a session was not opened, made or left. */
function tellRefusal(session: Session, error: RequestError, name: string): void {
  if (error.code === 'session_busy') session.tell(sessionTexts.openElsewhere(name));
  else if (error.code !== 'bad_request') session.tell(error.message);
}

/**
 * Whether the open session cannot be written, so that leaving it loses something. A server from
 * before the code `unsaved` says `busy`, and only its sentence tells.
 */
const isUnsaved = ({ code, message }: RequestError): boolean =>
  code === 'unsaved' || (code === 'busy' && message.includes(' cannot be saved: ')); // not a text: a part of the sentence of an older server

/** Whether the server wants to know that the user has been asked: then `force` says yes. */
const isQuestion = ({ code }: RequestError): boolean => code === 'busy' || code === 'unsaved';

/**
 * Whether changes are pending in any file. The events of other tabs can be on their way, and a
 * question about something else would lose the changes. So where the page knows of none it asks.
 */
async function hasPendingChanges({ client, files, readOnly }: Session): Promise<boolean> {
  if (readOnly) return false;
  if (files.some(({ pending: { count } }) => count > 0)) return true;
  for (const { info } of files) {
    const listed = await client.request('change.list', { file: info.id }).catch(() => null);
    if (listed && listed.changes.length > 0) return true;
  }
  return false;
}

/**
 * The question before something is lost or cut off: the server has said `busy`. When the
 * open session cannot be saved, or files have pending changes, the server's sentence says so.
 * Else the page sees from its files what it is: standard input that still arrives, or a copy of
 * it that no session has. Else it is an export. After a yes only the sentence tells what the next
 * question is about.
 */
async function askBusy(
  session: Session,
  error: RequestError,
  go: () => void,
  isAgain = false,
): Promise<void> {
  const isSaving = session.files.some(({ pending: { saving } }) => saving !== null);
  const isPending = !isUnsaved(error) && (isSaving || (await hasPendingChanges(session)));
  const piped = session.files.filter(({ info }) => info.input !== undefined);
  const isArriving = piped.some(({ info }) => info.input === 'arriving');
  const isLost = !session.saved && piped.length > 0;
  const ofPipe = [texts.readingEnds, ...(isLost ? [texts.inputDeleted] : [])];
  const [aboutChanges, discard] = isAgain
    ? [pending.switchAnywayTitle, pending.switchAnyway]
    : isSaving
      ? [pending.switchWhileSaving, pending.stopAndSwitch]
      : [pending.switchWithChanges, pending.discardAndSwitch];
  const [title, lines, label] = isUnsaved(error)
    ? [texts.notSavable, [sentence(error.message)], pending.switchAnyway]
    : isPending
      ? [aboutChanges, [sentence(error.message), ...(isArriving || isLost ? ofPipe : [])], discard]
      : isArriving || isLost
        ? [texts.inputOpen, ofPipe, texts.goOver]
        : [texts.exportRuns, [texts.exportStops], texts.stopAndSwitch];
  openDialog({
    title,
    body: h('div.form', {}, ...lines.map((text) => h('p', {}, text))),
    actions: [{ label: common.cancel }, { label, primary: true, run: go }],
  });
}

/** The sessions that a switch is out for, so that a second press sends nothing. */
const going = new WeakMap<Session, Set<SessionId | null>>();

/**
 * Opens a session from anywhere, or leaves it with `null`: it asks, and tells what fails.
 */
export async function switchTo(
  session: Session,
  to: { id: SessionId; name: string } | null,
  force = false,
): Promise<void> {
  const left = session.saved;
  if ((to?.id ?? null) === (left?.id ?? null)) return;
  const id = to?.id ?? null;
  const out = going.get(session) ?? new Set();
  going.set(session, out);
  if (out.has(id)) return;
  out.add(id);
  try {
    const open = () => session.openSession(id, force);
    const error = await switchesOf(session).during(to?.name ?? null, open);
    if (!error) {
      // By force, the server leaves it also when it cannot be written.
      if (!to && left) toast(force ? texts.left(left.name) : texts.leftSaved(left.name));
    } else if (isQuestion(error)) {
      // A yes is for the question that was asked. When something else would be lost, there is another.
      await askBusy(session, error, () => void switchTo(session, to, true), force);
    } else tellRefusal(session, error, to?.name ?? left?.name ?? '');
  } finally {
    out.delete(id);
  }
}

// ---------------------------------------------------------------------- dialogs

interface Form {
  title: Text;
  body: Node[];
  primary: Text;
  destructive?: boolean;
  /** Returns `null` when it has said itself why nothing was sent. */
  send(complain: (message: Text | '') => void): Promise<void> | null;
  /** The sentence for a failure; `null` when nothing is left to say. */
  explain?(error: RequestError): Text | null;
  onClose?: () => void;
}

/** A dialog that stays open until its request is done, with the reason when it is not. */
function openForm(session: Session, { title, body, primary, destructive, send, explain, onClose }: Form) {
  const error = h('p.dialog-error', { role: 'alert', hidden: true });
  const complain = (message: Text | '') => {
    say(error, message);
    error.hidden = message === '';
  };
  let isRunning = false;
  let isClosed = false;
  const dialog = openDialog({
    title,
    body: h('div.form', {}, ...body, error),
    actions: [
      { label: common.cancel },
      {
        label: primary,
        primary: true,
        run: () => {
          void go();
          return false;
        },
      },
    ],
    onClose: () => {
      isClosed = true;
      onClose?.();
    },
  });
  const button = dialog.buttons[1] as HTMLButtonElement;
  if (destructive) button.classList.add('destructive');

  async function go(): Promise<void> {
    if (isRunning) return;
    complain('');
    const sent = send(complain);
    if (!sent) return;
    isRunning = true;
    button.disabled = true;
    try {
      await sent;
      dialog.close();
    } catch (failure) {
      const thrown = asError(failure);
      const message = explain ? explain(thrown) : told(thrown.message);
      if (message === null) return;
      if (isClosed) session.tell(message);
      else complain(message);
    } finally {
      isRunning = false;
      button.disabled = false;
    }
  }

  return { dialog, button, complain };
}

/** `Name`, with what is wrong with it told at once. */
function nameField(value?: Text) {
  const input = h('input.text-input', {
    type: 'text',
    value,
    autocomplete: 'off',
    spellcheck: false,
    autofocus: true,
  });
  return {
    label: h('label', {}, h('span', {}, common.name), input),
    input,
    /** The name; `null` when it cannot be one, which is told. */
    read(complain: (message: Text | '') => void): string | null {
      const name = input.value.trim();
      if (name !== '' && [...name].length <= NAME_CHARS && !/[/\\\p{Cc}]/u.test(name)) return name;
      complain(NAME_RULE);
      return null;
    },
    explain(error: RequestError): Text {
      if (error.code === 'bad_name') return NAME_RULE;
      if (error.code === 'exists') return sessionTexts.nameTaken(input.value.trim());
      return told(error.message);
    },
    select(): void {
      input.focus();
      input.select();
    },
  };
}

/** A copy is stored under a name of bigjson, and shown with its own. */
export const isCopy = ({ path, name, input }: { path: string; name: string; input?: unknown }): boolean =>
  input !== undefined || path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1) !== name;

const withoutExtension = (name: string): string => {
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(0, dot) : name;
};

/**
 * The question takes the place of the dialog that has asked for a new session. Who has
 * closed that is asked nothing.
 */
function askInstead(
  session: Session,
  dialog: ReturnType<typeof openDialog>,
  error: RequestError,
  name: string,
  files: 'current' | 'none',
): void {
  if (!dialog.el.isConnected) return;
  dialog.close();
  const create = () => session.createSession(name, files, true);
  const go = async () => {
    // The page says what is being opened only when the files go.
    const failure = await (files === 'none'
      ? switchesOf(session).during(name, create)
      : create().then(() => null, asError));
    if (!failure) return;
    if (isQuestion(failure)) await askBusy(session, failure, () => void go(), true);
    else tellRefusal(session, failure, name);
  };
  void askBusy(session, error, () => void go());
}

function openSaveAs(session: Session): void {
  const field = nameField(data(withoutExtension(session.active?.info.name ?? '')));
  const copying = h('p.form-note', { role: 'status', hidden: true });
  const question = h('p', { role: 'status', hidden: true });
  /** The data that still comes through the pipe is left out. */
  let force = false;
  const form = openForm(session, {
    title: texts.saveAsTitle,
    body: [field.label, h('p.form-note', {}, texts.remembers), copying, question],
    primary: common.save,
    send(complain) {
      const name = field.read(complain);
      if (name === null) return null;
      const copies = session.files.filter(({ info }) => isCopy(info)).length;
      say(copying, texts.copying(copies));
      copying.hidden = copies === 0;
      return session
        .createSession(name, 'current', force)
        .then(() => toast(texts.wasSaved(name)))
        .finally(() => {
          copying.hidden = true;
        });
    },
    explain(error) {
      if (isUnsaved(error)) {
        askInstead(session, form.dialog, error, field.input.value.trim(), 'current');
        return null;
      }
      if (error.code !== 'busy' || force) return field.explain(error);
      force = true;
      say(question, texts.pipeQuestion);
      question.hidden = false;
      say(form.button, texts.saveWithout);
      return null;
    },
  });
  field.select();
}

/** The choice that keeps what is open. */
const keepOpen = (count: number): Text => (count === 1 ? texts.keepFile : texts.keepFiles(count));

function openNewSession(session: Session): void {
  const field = nameField();
  const radio = (value: 'current' | 'none', text: Text, checked: boolean) => {
    const input = h('input', { type: 'radio', name: 'start', checked, onchange: () => showForce() });
    // A value that the code reads, and no user.
    input.value = value;
    return { input, label: h('label.choice', {}, input, text) };
  };
  const kept = radio('current', keepOpen(session.files.length), true);
  const empty = radio('none', texts.startEmpty, false);
  const choices = h('div.choices', {}, kept.label, empty.label);
  const question = h('p', { role: 'status', hidden: true }, texts.pipeQuestion);
  /** What the request that is out, or the last one, has asked for. */
  let sent: 'current' | 'none' = 'current';
  /** The open files are kept, without the data that still comes through the pipe. */
  let force = false;
  let button: HTMLButtonElement | null = null;
  const chosen = () => (!choices.hidden && kept.input.checked ? 'current' : 'none');
  const showForce = () => {
    const isAsked = force && chosen() === 'current';
    question.hidden = !isAsked;
    if (button) say(button, isAsked ? texts.saveWithout : common.create);
  };
  const showChoices = () => {
    const count = session.files.length;
    choices.hidden = count === 0;
    // The words stand behind the button of the choice, which must stay as it is.
    kept.label.lastChild?.replaceWith(keepOpen(count));
    showForce();
  };
  showChoices();
  const stop = session.on('files', showChoices);
  const form = openForm(session, {
    title: texts.newTitle,
    body: [field.label, choices, question],
    primary: common.create,
    onClose: stop,
    send(complain) {
      const name = field.read(complain);
      if (name === null) return null;
      sent = chosen();
      if (sent === 'current') return session.createSession(name, 'current', force);
      return switchesOf(session)
        .during(name, () => session.createSession(name, 'none', false))
        .then((error) => {
          if (error) throw error;
        });
    },
    explain(error) {
      if (!isQuestion(error)) return field.explain(error);
      if (sent === 'current' && !isUnsaved(error)) {
        if (force) return field.explain(error);
        // Who has closed the dialog is asked nothing.
        if (!form.dialog.el.isConnected) return null;
        force = true;
        showForce();
        return null;
      }
      askInstead(session, form.dialog, error, field.input.value.trim(), sent);
      return null;
    },
  });
  button = form.button;
  field.select();
}

function openRename(
  session: Session,
  { id, name }: SessionInfo | { id: SessionId; name: string },
  done = () => {},
) {
  const field = nameField(data(name));
  openForm(session, {
    title: texts.renameTitle,
    body: [field.label],
    primary: common.rename,
    send(complain) {
      const next = field.read(complain);
      if (next === null) return null;
      return session.renameSession(id, next).then(() => {
        toast(texts.renamedTo(next));
        done();
      });
    },
    explain: field.explain,
  });
  field.select();
}

function openDuplicate(
  session: Session,
  { id, name }: { id: SessionId; name: string },
  done: (made: SessionId) => void = () => {},
): void {
  const field = nameField(texts.copyName(name));
  openForm(session, {
    title: texts.duplicateTitle,
    body: [field.label, h('p.form-note', {}, texts.indexesAgain)],
    primary: common.duplicate,
    send(complain) {
      const next = field.read(complain);
      if (next === null) return null;
      return session.duplicateSession(id, next).then(done);
    },
    explain: field.explain,
  });
  field.select();
}

/**
 * The question before a session is deleted. What came through a pipe is the only thing
 * that is lost with it: the list names it `stdin`.
 */
export function confirmDelete(session: Session, info: SessionInfo, done: () => void = () => {}): void {
  const { id, name, files, first, bytes } = info;
  const piped = first.filter((each) => each === 'stdin').length;
  const pipes = h('p', { hidden: piped === 0 }, texts.copiesOfPipe(piped));
  let isClosed = false;
  openForm(session, {
    title: texts.deleteTitle(name),
    body: [h('p', {}, texts.deleteText(bytes)), pipes],
    primary: common.doDelete,
    destructive: true,
    onClose: () => {
      isClosed = true;
    },
    send: () =>
      session.deleteSession(id).then(() => {
        toast(texts.deleted(name));
        done();
      }),
  });
  // Only three files are named. A pipe can be among the others.
  if (piped > 0 || files <= first.length) return;
  session.storage().then(
    ({ sessions }) => {
      if (isClosed || !sessions.some((each) => each.id === id && each.copies > 0)) return;
      say(pipes, texts.copiesMaybeOfPipe);
      pipes.hidden = false;
    },
    () => {},
  );
}

// ------------------------------------------------------------- the dialog `Sessions`

interface Row {
  option: HTMLElement;
  /** Beside the list: in a listbox there may be nothing but options. */
  more: HTMLButtonElement;
  parts: Record<'name' | 'state' | 'count' | 'names' | 'size' | 'used', HTMLElement>;
  info: SessionInfo;
}

const canOpen = (session: Session, { id, state }: SessionInfo): boolean =>
  state !== 'elsewhere' && state !== 'damaged' && id !== session.saved?.id;

/** Shows all sessions. Returns a function that ends it. */
function openList(session: Session, ended: () => void): void {
  const rows = new Map<SessionId, Row>();
  /** The rows in the order of the list. */
  let order: Row[] = [];
  let selected: SessionId | null = null;
  /** The row to go to when the list is read again: after a change, or a delete. */
  let focusNext: { id: SessionId } | { at: number } | null = null;
  let asked = 0;
  /** No list was shown yet. It can have been asked for more than once by then. */
  let isFirst = true;
  let isClosed = false;
  /** So many rows were made: each names its button. */
  let made = 0;

  const search = h('input.text-input', {
    type: 'search',
    'aria-label': texts.find,
    placeholder: texts.find,
    autocomplete: 'off',
    spellcheck: false,
    hidden: true,
  });
  const options = h('div.session-options', { role: 'listbox', 'aria-label': storage.sessions });
  const buttons = h('div.session-buttons');
  const list = h('div.session-list', {}, options, buttons);
  const note = h('p.form-note', { hidden: true });
  const folder = h('p.form-note.session-folder', { hidden: true });
  const error = h('p.dialog-error', { role: 'alert', hidden: true });

  const dialog = openDialog({
    title: storage.sessions,
    cls: 'wide',
    body: h('div.sessions', {}, search, list, note, folder, error),
    actions: [
      {
        label: texts.newSession,
        run: () => {
          dialog.close();
          openNewSession(session);
          return false;
        },
      },
      {
        label: storage.openSession,
        primary: true,
        run: () => {
          openSelected();
          return false;
        },
      },
    ],
    onClose: () => {
      isClosed = true;
      stop();
      ended();
    },
  });
  const [create, openButton] = dialog.buttons as [HTMLButtonElement, HTMLButtonElement];
  openButton.disabled = true;

  const visible = () => order.filter(({ option }) => !option.hidden);
  const current = () => visible().find(({ info }) => info.id === selected) ?? null;

  function select(row: Row | null, focus = false): void {
    selected = row?.info.id ?? null;
    for (const each of order) {
      const isIt = each === row;
      each.option.setAttribute('aria-selected', String(isIt));
      each.option.tabIndex = isIt ? 0 : -1;
      each.more.tabIndex = isIt ? 0 : -1;
    }
    openButton.disabled = !row || !canOpen(session, row.info);
    if (focus) row?.option.focus();
  }

  function openSelected(): void {
    const row = current();
    if (row) openRow(row);
  }

  function openRow(row: Row): void {
    if (!canOpen(session, row.info)) return;
    dialog.close();
    void switchTo(session, row.info);
  }

  function showMenu(row: Row, more: HTMLElement): void {
    select(row);
    const { info } = row;
    const at = () => visible().indexOf(row);
    const isOpen = info.id === session.saved?.id;
    const remove: StrictItem = {
      label: storage.deleteSession,
      disabled: isOpen,
      ...(isOpen && { hint: texts.leaveFirst }),
      run: () => {
        const index = at();
        confirmDelete(session, info, () => {
          focusNext = { at: index };
          void load();
        });
      },
    };
    const change = (id: SessionId) => {
      focusNext = { id };
      void load();
    };
    const items: (StrictItem | '-')[] =
      info.state === 'damaged'
        ? [remove]
        : [
            { label: storage.openSession, disabled: !canOpen(session, info), run: () => openRow(row) },
            { label: texts.renameAsk, run: () => openRename(session, info, () => change(info.id)) },
            { label: texts.duplicateAsk, run: () => openDuplicate(session, info, change) },
            '-',
            remove,
          ];
    const menu = openMenu(more, items, { align: 'right', label: common.more });
    [...menu.el.querySelectorAll('.item')].at(-1)?.classList.add('danger');
  }

  function makeRow(info: SessionInfo): Row {
    made += 1;
    const id = `session-name-${made}`;
    const part = (name: string) => h(`span.${name}`);
    const parts: Row['parts'] = {
      name: h('span.name', { id }),
      state: part('state'),
      count: part('count'),
      names: part('names'),
      size: part('size'),
      used: part('used'),
    };
    const option = h('div.session', { role: 'option', tabIndex: -1 }, ...Object.values(parts));
    const more = h(
      'button.icon-btn.more',
      {
        type: 'button',
        'aria-label': common.more,
        title: common.more,
        'aria-haspopup': 'menu',
        tabIndex: -1,
      },
      icon('more'),
    );
    more.setAttribute('aria-describedby', id);
    const row: Row = { option, more, parts, info };
    option.onclick = () => select(row);
    option.ondblclick = () => {
      select(row);
      openSelected();
    };
    more.onclick = () => showMenu(row, more);
    return row;
  }

  function fill({ parts, option }: Row, info: SessionInfo): void {
    const isDamaged = info.state === 'damaged';
    const first = info.first.join(', ');
    const names = info.files > info.first.length ? texts.namesAndMore(first) : data(first);
    say(parts.name, data(info.name));
    sayAs(parts.name, 'title', data(info.name));
    say(parts.state, STATES[info.state]);
    say(parts.count, isDamaged ? '' : topBar.sessionFiles(info.files));
    say(parts.names, isDamaged ? '' : names);
    say(parts.size, isDamaged ? '' : data(formatBytes(info.bytes)));
    say(parts.used, isDamaged ? '' : lastUsed(info.usedAt));
    option.classList.toggle('damaged', isDamaged);
  }

  function filter(): void {
    search.hidden = order.length < FIND_FROM;
    if (search.hidden) search.value = '';
    const wanted = search.value.trim().toLowerCase();
    for (const { option, more, info } of order) {
      const isWanted =
        wanted === '' || [info.name, ...info.first].some((text) => text.toLowerCase().includes(wanted));
      option.hidden = !isWanted;
      more.hidden = !isWanted;
    }
    say(note, order.length === 0 ? texts.noSessions : texts.noMatch);
    note.hidden = visible().length > 0;
    list.hidden = order.length === 0;
  }

  function show(sessions: readonly SessionInfo[]): void {
    const before = visible().findIndex(({ info }) => info.id === selected);
    const hadFocus = list.contains(document.activeElement);
    for (const [id, { option, more }] of rows) {
      if (sessions.some((info) => info.id === id)) continue;
      option.remove();
      more.remove();
      rows.delete(id);
    }
    // A row is changed, never made again, so that the focus and a double click survive.
    order = sessions.map((info, index) => {
      const row = rows.get(info.id) ?? makeRow(info);
      rows.set(info.id, row);
      row.info = info;
      fill(row, info);
      for (const [column, own] of [
        [options, row.option],
        [buttons, row.more],
      ] as const) {
        if (column.children[index] !== own) column.insertBefore(own, column.children[index] ?? null);
      }
      return row;
    });
    filter();
    const shown = visible();
    const next =
      focusNext && 'at' in focusNext
        ? shown[Math.min(focusNext.at, shown.length - 1)]
        : (shown.find(({ info }) => info.id === (focusNext && 'id' in focusNext ? focusNext.id : selected)) ??
          shown[Math.max(0, Math.min(before, shown.length - 1))]);
    // The first list takes the focus from the dialog itself, never from a field.
    const isFresh =
      isFirst && [null, document.body, dialog.el].includes(document.activeElement as HTMLElement);
    const isAtClose = isFirst && document.activeElement?.matches('.dialog-close');
    isFirst = false;
    const takes = focusNext !== null || hadFocus || isFresh || isAtClose;
    const isThere = next !== undefined;
    select(next ?? null, takes && isThere);
    if (takes && !isThere) create.focus();
    focusNext = null;
  }

  async function load(): Promise<void> {
    asked += 1;
    const own = asked;
    try {
      const { folder: path, sessions } = await session.sessions();
      if (own !== asked || isClosed) return;
      error.hidden = true;
      say(folder, storage.inFolder(path));
      folder.hidden = false;
      show(sessions);
    } catch (failure) {
      if (own !== asked || isClosed) return;
      say(error, told(asError(failure).message));
      error.hidden = false;
    }
  }

  search.oninput = () => {
    filter();
    select(current() ?? visible()[0] ?? null);
  };
  search.onkeydown = (event) => {
    if (event.key !== 'ArrowDown') return;
    event.preventDefault();
    current()?.option.focus();
  };
  list.addEventListener('keydown', (event) => {
    const { target } = event;
    const shown = visible();
    const beside = shown.find(({ more }) => more === target);
    if (beside && event.key === 'ArrowLeft') {
      event.preventDefault();
      beside.option.focus();
    }
    const at = shown.findIndex(({ option }) => option === target);
    if (at < 0) return;
    if (event.key === 'ArrowRight') {
      event.preventDefault();
      shown[at]?.more.focus();
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      openSelected();
      return;
    }
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: shown.length - 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    select(shown[Math.max(0, Math.min(to, shown.length - 1))] ?? null, true);
  });
  // Another tab can open, leave or rename one; a lost connection comes back.
  const stop = session.on('session files', () => {
    if (session.client.state === 'open') void load();
  });
  void load();
}

// ------------------------------------------------------------ the button and menu

/** `open` shows all sessions, `saveAs` asks for a name and makes one from the open files. */
export function mountSessions(
  session: Session,
  to: { openStorage(): void },
  signal: AbortSignal,
): { open(): void; saveAs(): void } {
  const button = $('session-button') as HTMLButtonElement;
  const label = button.querySelector('.session-name') as HTMLElement;
  const opening = h('div.opening-session', { role: 'status', hidden: true });
  $('main').append(opening);
  const switching = switchesOf(session);

  function show(): void {
    // Before `hello` nobody knows whether a session is open.
    button.hidden = !session.client.hello;
    const name = switching.opening ?? session.saved?.name ?? null;
    const shown = name === null ? texts.noSession : data(name);
    say(label, shown);
    label.classList.toggle('muted', name === null);
    sayAs(button, 'title', shown);
    // It holds what is seen: who speaks to the page says that.
    sayAs(button, 'aria-label', name === null ? shown : texts.sessionNamed(name));
    opening.hidden = switching.opening === null;
    say(opening, switching.opening === null ? '' : texts.opening(switching.opening));
  }
  const stops = [session.on('session connection', show), switching.on(show)];
  signal.addEventListener('abort', () => {
    for (const stop of stops) stop();
  });

  let isListShown = false;
  function open(): void {
    if (isListShown) return;
    isListShown = true;
    openList(session, () => {
      isListShown = false;
    });
  }

  /** The press that waits for the list of sessions; a second press takes it back. */
  let asked: symbol | null = null;
  let menu: ReturnType<typeof openMenu> | null = null;

  async function openSessionMenu(): Promise<void> {
    const own = Symbol();
    asked = own;
    let sessions: SessionInfo[] = [];
    // Who goes elsewhere while the list is read does not want the menu any more.
    const elsewhere = (event: Event) => {
      if (!button.contains(event.target as Node) && asked === own) asked = null;
    };
    const signs = ['pointerdown', 'keydown', 'focusin'] as const;
    for (const sign of signs) document.addEventListener(sign, elsewhere, true);
    try {
      sessions = (await session.sessions()).sessions;
    } catch (error) {
      if (asked === own) session.tell(asError(error).message);
    } finally {
      for (const sign of signs) document.removeEventListener(sign, elsewhere, true);
    }
    if (asked !== own || signal.aborted) return;
    asked = null;
    if (document.querySelector('dialog[open]')) return;
    const { saved } = session;
    const head: StrictItem[] = [];
    if (saved) {
      const open = { id: saved.id, name: saved.name };
      head.push(
        { label: texts.renameAsk, run: () => openRename(session, open) },
        { label: texts.duplicateAsk, run: () => openDuplicate(session, open) },
        { label: texts.leave, run: () => void switchTo(session, null) },
      );
    } else if (session.files.length > 0) {
      head.push({ label: texts.saveAsSession, run: () => openSaveAs(session) });
    }
    const others: StrictItem[] = sessions
      .filter(({ id }) => id !== saved?.id)
      .slice(0, MENU_SESSIONS)
      .map((info) => {
        const isShut = info.state === 'elsewhere' || info.state === 'damaged';
        const state = STATES[info.state];
        return {
          label: data(info.name),
          disabled: isShut,
          ...(isShut && state !== '' && { hint: state }),
          run: () => void switchTo(session, info),
        };
      });
    const tail: StrictItem[] = [
      { label: texts.newSession, run: () => openNewSession(session) },
      { label: topBar.allSessions, run: open },
      { label: texts.storage, run: to.openStorage },
    ];
    const items = [head, others, tail]
      .filter((part) => part.length > 0)
      .flatMap((part, index): (StrictItem | '-')[] => (index === 0 ? part : ['-', ...part]));
    button.setAttribute('aria-expanded', 'true');
    menu = openMenu(button, items, {
      label: texts.session,
      onClose: () => {
        menu = null;
        button.setAttribute('aria-expanded', 'false');
      },
    });
  }

  button.onclick = () => {
    if (menu) menu.close();
    else if (asked) asked = null;
    else void openSessionMenu();
  };

  return { open, saveAs: () => openSaveAs(session) };
}
