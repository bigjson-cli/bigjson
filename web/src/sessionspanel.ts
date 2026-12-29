// The session button with its menu, and the dialogs of sessions: UI reference 15. Also
// what other panels need of them: how a session is opened from anywhere, and how one is
// deleted.
import { RequestError } from './client.ts';
import { $, h, icon } from './dom.ts';
import { formatBytes, formatCount, plural } from './format.ts';
import { type MenuItem, openDialog, openMenu, toast } from './layers.ts';
import type { SessionId, SessionInfo, SessionState } from './protocol/index.ts';
import { sentence } from './saveas.ts';
import type { Session } from './session.ts';
import { data } from './text.ts';
import * as pending from './texts/pending.ts';

/** A session's name has so many characters at most: design spec, section 14a. */
const NAME_CHARS = 64;
const NAME_RULE = 'A name has 1 to 64 characters, without / and \\';
const PIPE_QUESTION = 'Data is still coming through the pipe. Save without it?';
/** The menu offers so many sessions, the ones used last. */
const MENU_SESSIONS = 5;
/** With so many sessions, they can be found by name. */
const FIND_FROM = 8;

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const DATE = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

/** `now`, `5 minutes`, `2 days`, `3 weeks`, then the date. */
export function lastUsed(usedAt: number, now = Date.now()): string {
  const age = now - usedAt;
  if (age < MINUTE) return 'now';
  if (age < HOUR) return plural(Math.floor(age / MINUTE), 'minute');
  if (age < DAY) return plural(Math.floor(age / HOUR), 'hour');
  if (age < 7 * DAY) return plural(Math.floor(age / DAY), 'day');
  if (age < 35 * DAY) return plural(Math.floor(age / (7 * DAY)), 'week');
  return DATE.format(usedAt);
}

export const STATES: Record<SessionState, string> = {
  free: '',
  open: 'open',
  elsewhere: 'open elsewhere',
  damaged: 'cannot be read',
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
  if (error.code === 'session_busy') session.tell(`The session ${name} is open in another bigjson.`);
  else if (error.code !== 'bad_request') session.tell(error.message);
}

/**
 * Whether the open session cannot be written, so that leaving it loses something. A server from
 * before the code `unsaved` says `busy`, and only its sentence tells.
 */
const isUnsaved = ({ code, message }: RequestError): boolean =>
  code === 'unsaved' || (code === 'busy' && message.includes(' cannot be saved: '));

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
  const ofPipe = [
    'Opening another session ends the reading.',
    ...(isLost ? ['What was piped in is deleted. It cannot be opened again.'] : []),
  ];
  const [aboutChanges, discard] = isAgain
    ? [pending.switchAnywayTitle, pending.switchAnyway]
    : isSaving
      ? [pending.switchWhileSaving, pending.stopAndSwitch]
      : [pending.switchWithChanges, pending.discardAndSwitch];
  const [title, texts, label] = isUnsaved(error)
    ? ['The session cannot be saved', [sentence(error.message)], 'Switch anyway']
    : isPending
      ? [aboutChanges, [sentence(error.message), ...(isArriving || isLost ? ofPipe : [])], discard]
      : isArriving || isLost
        ? ['Standard input is open', ofPipe, 'Switch']
        : ['An export is running', ['Opening another session stops it.'], 'Stop it and switch'];
  openDialog({
    title,
    body: h('div.form', {}, ...texts.map((text) => h('p', {}, text))),
    actions: [{ label: 'Cancel' }, { label, primary: true, run: go }],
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
      if (!to && left) toast(`Left ${left.name}.${force ? '' : ' Everything in it is saved.'}`);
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
  title: string;
  body: Node[];
  primary: string;
  destructive?: boolean;
  /** Returns `null` when it has said itself why nothing was sent. */
  send(complain: (message: string) => void): Promise<void> | null;
  /** The sentence for a failure; `null` when nothing is left to say. */
  explain?(error: RequestError): string | null;
  onClose?: () => void;
}

/** A dialog that stays open until its request is done, with the reason when it is not. */
function openForm(session: Session, { title, body, primary, destructive, send, explain, onClose }: Form) {
  const error = h('p.dialog-error', { role: 'alert', hidden: true });
  const complain = (message: string) => {
    error.textContent = message;
    error.hidden = message === '';
  };
  let isRunning = false;
  let isClosed = false;
  const dialog = openDialog({
    title,
    body: h('div.form', {}, ...body, error),
    actions: [
      { label: 'Cancel' },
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
      const message = explain ? explain(thrown) : thrown.message;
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
function nameField(value = '') {
  const input = h('input.text-input', {
    type: 'text',
    value,
    autocomplete: 'off',
    spellcheck: false,
    autofocus: true,
  });
  return {
    label: h('label', {}, h('span', {}, 'Name'), input),
    input,
    /** The name; `null` when it cannot be one, which is told. */
    read(complain: (message: string) => void): string | null {
      const name = input.value.trim();
      if (name !== '' && [...name].length <= NAME_CHARS && !/[/\\\p{Cc}]/u.test(name)) return name;
      complain(NAME_RULE);
      return null;
    },
    explain(error: RequestError): string {
      if (error.code === 'bad_name') return NAME_RULE;
      if (error.code === 'exists') return `There is a session ${input.value.trim()} already`;
      return error.message;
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
  const field = nameField(withoutExtension(session.active?.info.name ?? ''));
  const copying = h('p.form-note', { role: 'status', hidden: true });
  const question = h('p', { role: 'status', hidden: true });
  /** The data that still comes through the pipe is left out. */
  let force = false;
  const form = openForm(session, {
    title: 'Save as session',
    body: [
      field.label,
      h('p.form-note', {}, 'Remembers the open files, their filters and places.'),
      copying,
      question,
    ],
    primary: 'Save',
    send(complain) {
      const name = field.read(complain);
      if (name === null) return null;
      const copies = session.files.filter(({ info }) => isCopy(info)).length;
      copying.textContent = `Copying ${plural(copies, 'file')}…`;
      copying.hidden = copies === 0;
      return session
        .createSession(name, 'current', force)
        .then(() => toast(`Session ${name} was saved`))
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
      question.textContent = PIPE_QUESTION;
      question.hidden = false;
      form.button.textContent = 'Save without it';
      return null;
    },
  });
  field.select();
}

function openNewSession(session: Session): void {
  const field = nameField();
  const radio = (value: 'current' | 'none', text: Text, checked: boolean) => {
    const input = h('input', { type: 'radio', name: 'start', value, checked, onchange: () => showForce() });
    return { input, label: h('label.choice', {}, input, text) };
  };
  const keptText = document.createTextNode('');
  const kept = radio('current', keptText, true);
  const empty = radio('none', document.createTextNode('Start empty'), false);
  const choices = h('div.choices', {}, kept.label, empty.label);
  const question = h('p', { role: 'status', hidden: true }, PIPE_QUESTION);
  /** What the request that is out, or the last one, has asked for. */
  let sent: 'current' | 'none' = 'current';
  /** The open files are kept, without the data that still comes through the pipe. */
  let force = false;
  let button: HTMLButtonElement | null = null;
  const chosen = () => (!choices.hidden && kept.input.checked ? 'current' : 'none');
  const showForce = () => {
    const isAsked = force && chosen() === 'current';
    question.hidden = !isAsked;
    if (button) button.textContent = isAsked ? 'Save without it' : 'Create';
  };
  const showChoices = () => {
    const count = session.files.length;
    choices.hidden = count === 0;
    keptText.textContent = count === 1 ? 'Keep the open file' : `Keep the ${formatCount(count)} open files`;
    showForce();
  };
  showChoices();
  const stop = session.on('files', showChoices);
  const form = openForm(session, {
    title: 'New session',
    body: [field.label, choices, question],
    primary: 'Create',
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
  const field = nameField(name);
  openForm(session, {
    title: 'Rename session',
    body: [field.label],
    primary: 'Rename',
    send(complain) {
      const next = field.read(complain);
      if (next === null) return null;
      return session.renameSession(id, next).then(() => {
        toast(`Renamed to ${next}`);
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
  const field = nameField(`${name} copy`);
  openForm(session, {
    title: 'Duplicate session',
    body: [field.label, h('p.form-note', {}, 'Indexes are built again when it is opened.')],
    primary: 'Duplicate',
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
  const pipes = h('p', {
    textContent: `It also deletes ${piped === 1 ? '1 copy' : `${piped} copies`} of data that came through a pipe. There is no other copy.`,
    hidden: piped === 0,
  });
  let isClosed = false;
  openForm(session, {
    title: `Delete ${name}?`,
    body: [
      h(
        'p',
        {},
        `This deletes the session, its filters, indexes and copies (${formatBytes(bytes)}). Your files stay as they are.`,
      ),
      pipes,
    ],
    primary: 'Delete',
    destructive: true,
    onClose: () => {
      isClosed = true;
    },
    send: () =>
      session.deleteSession(id).then(() => {
        toast(`Deleted ${name}`);
        done();
      }),
  });
  // Only three files are named. A pipe can be among the others.
  if (piped > 0 || files <= first.length) return;
  session.storage().then(
    ({ sessions }) => {
      if (isClosed || !sessions.some((each) => each.id === id && each.copies > 0)) return;
      pipes.textContent =
        'It also deletes its copies. For data that came through a pipe there is no other copy.';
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
    'aria-label': 'Find a session',
    placeholder: 'Find a session',
    autocomplete: 'off',
    spellcheck: false,
    hidden: true,
  });
  const options = h('div.session-options', { role: 'listbox', 'aria-label': 'Sessions' });
  const buttons = h('div.session-buttons');
  const list = h('div.session-list', {}, options, buttons);
  const note = h('p.form-note', { hidden: true });
  const folder = h('p.form-note.session-folder', { hidden: true });
  const error = h('p.dialog-error', { role: 'alert', hidden: true });

  const dialog = openDialog({
    title: 'Sessions',
    cls: 'wide',
    body: h('div.sessions', {}, search, list, note, folder, error),
    actions: [
      {
        label: 'New session…',
        run: () => {
          dialog.close();
          openNewSession(session);
          return false;
        },
      },
      {
        label: 'Open',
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
    const remove: MenuItem = {
      label: 'Delete…',
      disabled: isOpen,
      ...(isOpen && { hint: 'leave it first' }),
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
    const items: (MenuItem | '-')[] =
      info.state === 'damaged'
        ? [remove]
        : [
            { label: 'Open', disabled: !canOpen(session, info), run: () => openRow(row) },
            { label: 'Rename…', run: () => openRename(session, info, () => change(info.id)) },
            { label: 'Duplicate…', run: () => openDuplicate(session, info, change) },
            '-',
            remove,
          ];
    const menu = openMenu(more, items, { align: 'right', label: 'More' });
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
      { type: 'button', 'aria-label': 'More', title: 'More', 'aria-haspopup': 'menu', tabIndex: -1 },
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
    const names = info.first.join(', ') + (info.files > info.first.length ? ', …' : '');
    parts.name.textContent = info.name;
    parts.name.title = info.name;
    parts.state.textContent = STATES[info.state];
    parts.count.textContent = isDamaged ? '' : plural(info.files, 'file');
    parts.names.textContent = isDamaged ? '' : names;
    parts.size.textContent = isDamaged ? '' : formatBytes(info.bytes);
    parts.used.textContent = isDamaged ? '' : lastUsed(info.usedAt);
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
    note.textContent =
      order.length === 0
        ? 'No sessions yet. A session remembers files, filters, places and indexes.'
        : 'No matching session';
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
      folder.textContent = `In ${path}`;
      folder.hidden = false;
      show(sessions);
    } catch (failure) {
      if (own !== asked || isClosed) return;
      error.textContent = asError(failure).message;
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
    const shown = name ?? 'No session';
    label.textContent = shown;
    label.classList.toggle('muted', name === null);
    button.title = shown;
    // It holds what is seen: who speaks to the page says that.
    button.setAttribute('aria-label', name === null ? shown : `Session: ${name}`);
    opening.hidden = switching.opening === null;
    opening.textContent = switching.opening === null ? '' : `Opening ${switching.opening}…`;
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
    const head: MenuItem[] = [];
    if (saved) {
      const open = { id: saved.id, name: saved.name };
      head.push(
        { label: 'Rename…', run: () => openRename(session, open) },
        { label: 'Duplicate…', run: () => openDuplicate(session, open) },
        { label: 'Leave the session', run: () => void switchTo(session, null) },
      );
    } else if (session.files.length > 0) {
      head.push({ label: 'Save as session…', run: () => openSaveAs(session) });
    }
    const others: MenuItem[] = sessions
      .filter(({ id }) => id !== saved?.id)
      .slice(0, MENU_SESSIONS)
      .map((info) => {
        const isShut = info.state === 'elsewhere' || info.state === 'damaged';
        return {
          label: info.name,
          disabled: isShut,
          ...(isShut && { hint: STATES[info.state] }),
          run: () => void switchTo(session, info),
        };
      });
    const tail: MenuItem[] = [
      { label: 'New session…', run: () => openNewSession(session) },
      { label: 'All sessions…', run: open },
      { label: 'Storage…', run: to.openStorage },
    ];
    const items = [head, others, tail]
      .filter((part) => part.length > 0)
      .flatMap((part, index): (MenuItem | '-')[] => (index === 0 ? part : ['-', ...part]));
    button.setAttribute('aria-expanded', 'true');
    menu = openMenu(button, items, {
      label: 'Session',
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
