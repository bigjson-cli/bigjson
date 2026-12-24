// The dialog `Storage`: what sessions, indexes and copies take. UI reference 17.
import { RequestError } from './client.ts';
import { h, icon } from './dom.ts';
import { formatBytes } from './format.ts';
import { type MenuItem, openDialog, openMenu, toast } from './layers.ts';
import type { SessionId, SessionStorage, StorageGetAnswer, StorageKind } from './protocol/index.ts';
import type { Session } from './session.ts';
import { confirmDelete, STATES, switchTo } from './sessionspanel.ts';

/** The three things that can be cleared, with the words of their rows. */
const KINDS: readonly (readonly [StorageKind, string])[] = [
  ['unused', 'Indexes not used for 30 days'],
  ['cache', 'Index cache of files without a session'],
  ['copies', 'Copies outside of sessions'],
];

/** Nothing is written `–` in a row of a session. */
const size = (bytes: number): string => (bytes === 0 ? '–' : formatBytes(bytes));
const totalOf = ({ recordIndexes, fieldIndexes, copies }: SessionStorage): number =>
  recordIndexes + fieldIndexes + copies;
const messageOf = (error: unknown): string => (error instanceof RequestError ? error.message : String(error));

interface Row {
  row: HTMLElement;
  name: HTMLElement;
  state: HTMLElement;
  indexes: HTMLElement;
  copies: HTMLElement;
  more: HTMLButtonElement;
  info: SessionStorage;
}

function showStorage(session: Session, ended: () => void): void {
  const rows = new Map<SessionId, Row>();
  /** What is being cleared. */
  const clearing = new Set<StorageKind>();
  let answer: StorageGetAnswer | null = null;
  let asked = 0;
  let isClosed = false;
  /** A question about one session is being prepared. */
  let isAsking = false;

  const waiting = h('p.form-note', {}, 'Adding up…');
  const total = h('span');
  const head = h('h3', {}, h('span', {}, 'Sessions'), total);
  const list = h('div.storage-list');
  const outside = h('div.outside');
  const fields = h('p.storage-note');
  const folder = h('p.storage-note');
  const error = h('p.dialog-error', { role: 'alert', hidden: true });
  const sizes = h('div', { hidden: true }, head, list, outside, fields, folder);

  const values = new Map<StorageKind, { value: HTMLElement; clear: HTMLButtonElement }>();
  for (const [kind, label] of KINDS) {
    const value = h('span');
    const clear = h('button.btn', { type: 'button', onclick: () => ask(kind) }, 'Clear');
    outside.append(h('span.label', {}, label), value, clear);
    values.set(kind, { value, clear });
  }

  const dialog = openDialog({
    title: 'Storage',
    cls: 'wide',
    body: h('div.storage', {}, waiting, sizes, error),
    actions: [{ label: 'Close', primary: true }],
    onClose: () => {
      isClosed = true;
      stop();
      stopWatching();
      ended();
    },
  });

  /** Why the sizes could not be read, and why something that was asked for was not done. */
  let loadFailure = '';
  let actionFailure = '';
  const tell = () => {
    error.textContent = actionFailure || loadFailure;
    error.hidden = error.textContent === '';
  };

  function ask(kind: StorageKind): void {
    if (kind !== 'copies') {
      void clear(kind);
      return;
    }
    const question = openDialog({
      title: `Delete the copies (${formatBytes(answer?.copies ?? 0)})?`,
      body: h('p', {}, 'Copies of dropped files are deleted. Your own files stay as they are.'),
      actions: [
        { label: 'Cancel' },
        {
          label: 'Delete',
          primary: true,
          run: () => {
            // First, so that the focus is back on `Clear` when clearing takes it over.
            question.close();
            void clear(kind);
            return false;
          },
        },
      ],
    });
  }

  async function clear(kind: StorageKind): Promise<void> {
    if (clearing.has(kind)) return;
    clearing.add(kind);
    actionFailure = '';
    tell();
    // A button that is disabled cannot keep the focus.
    const button = values.get(kind)?.clear;
    const close = dialog.buttons[0] as HTMLButtonElement;
    const hadFocus = document.activeElement === button;
    if (hadFocus) close.focus();
    showOutside();
    try {
      const freed = await session.clearStorage(kind);
      toast(`Freed ${formatBytes(freed)}`);
      // The row shows nothing at once; the sizes are read again after.
      if (answer) answer = { ...answer, [kind]: 0 };
    } catch (failure) {
      if (isClosed) session.tell(messageOf(failure));
      actionFailure = messageOf(failure);
      tell();
    }
    clearing.delete(kind);
    showOutside();
    if (hadFocus && !button?.disabled && document.activeElement === close) button?.focus();
    if (!isClosed) void load();
  }

  function showOutside(): void {
    for (const [kind, { value, clear: button }] of values) {
      const bytes = answer?.[kind] ?? 0;
      const isRunning = clearing.has(kind);
      value.textContent = formatBytes(bytes);
      button.textContent = isRunning ? 'Clearing…' : 'Clear';
      button.disabled = isRunning || bytes === 0;
    }
  }

  async function askDelete(id: SessionId): Promise<void> {
    if (isAsking) return;
    isAsking = true;
    try {
      // The question says what goes, which the list of sessions has.
      const found = (await session.sessions()).sessions.find((each) => each.id === id);
      if (isClosed) return;
      if (found) {
        confirmDelete(session, found, () => {
          actionFailure = '';
          void load();
        });
      } else void load();
    } catch (failure) {
      actionFailure = messageOf(failure);
      tell();
    } finally {
      isAsking = false;
    }
  }

  function showMenu(row: Row): void {
    const { id, name, state } = row.info;
    const remove: MenuItem = { label: 'Delete…', run: () => void askDelete(id) };
    const items: MenuItem[] =
      state === 'damaged'
        ? [remove]
        : [
            {
              label: 'Open',
              disabled: state === 'elsewhere',
              ...(state === 'elsewhere' && { hint: STATES.elsewhere }),
              run: () => {
                dialog.close();
                void switchTo(session, { id, name });
              },
            },
            remove,
          ];
    const menu = openMenu(row.more, items, { align: 'right', label: 'More' });
    [...menu.el.querySelectorAll('.item')].at(-1)?.classList.add('danger');
  }

  function makeRow(info: SessionStorage): Row {
    const part = (name: string) => h(`span.${name}`);
    const [name, state, indexes, copies] = [part('name'), part('state'), part('indexes'), part('copies')];
    const more = h(
      'button.icon-btn.more',
      { type: 'button', 'aria-label': 'More', title: 'More', 'aria-haspopup': 'menu' },
      icon('more'),
    );
    const row: Row = {
      row: h('div.stored', {}, name as Node, state as Node, indexes as Node, copies as Node, more),
      ...{ name, state, indexes, copies, more, info },
    };
    more.onclick = () => showMenu(row);
    return row;
  }

  function show({ sessions, folder: path, fieldIndexes, fieldIndexesMax }: StorageGetAnswer): void {
    for (const [id, { row }] of rows) {
      if (sessions.some((each) => each.id === id)) continue;
      row.remove();
      rows.delete(id);
    }
    // The largest first; a row is changed, never made again.
    sessions
      .toSorted((a, b) => totalOf(b) - totalOf(a))
      .forEach((info, index) => {
        const row = rows.get(info.id) ?? makeRow(info);
        rows.set(info.id, row);
        row.info = info;
        row.name.textContent = info.name;
        row.name.title = info.name;
        row.state.textContent = STATES[info.state];
        row.indexes.textContent = `indexes ${size(info.recordIndexes + info.fieldIndexes)}`;
        row.copies.textContent = `copies ${size(info.copies)}`;
        // The open one can be neither opened nor deleted here.
        row.more.hidden = info.state === 'open';
        if (list.children[index] !== row.row) list.insertBefore(row.row, list.children[index] ?? null);
      });
    head.hidden = sessions.length === 0;
    total.textContent = formatBytes(sessions.reduce((sum, each) => sum + totalOf(each), 0));
    fields.textContent = `Indexes on fields: ${formatBytes(fieldIndexes)} of ${formatBytes(fieldIndexesMax)}`;
    folder.textContent = `In ${path}`;
    showOutside();
  }

  async function load(): Promise<void> {
    asked += 1;
    const own = asked;
    try {
      const next = await session.storage();
      if (own !== asked || isClosed) return;
      answer = next;
      waiting.hidden = true;
      sizes.hidden = false;
      loadFailure = '';
      tell();
      show(next);
    } catch (failure) {
      if (own !== asked || isClosed) return;
      waiting.hidden = true;
      loadFailure = messageOf(failure);
      tell();
    }
  }

  // Another tab can open, rename or delete a session, and files that go change the sizes.
  const stop = session.on('session files connection', () => {
    if (session.client.state === 'open') void load();
  });
  // What a lost connection has stopped is no news once it is back.
  const stopWatching = session.client.onState((state) => {
    if (state !== 'open') return;
    actionFailure = '';
    tell();
  });
  void load();
}

export function mountStorage(session: Session): { open(): void } {
  let isShown = false;
  return {
    open() {
      if (isShown) return;
      isShown = true;
      showStorage(session, () => {
        isShown = false;
      });
    },
  };
}
