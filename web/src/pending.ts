// The pending bar below the records, and the drawer `Changes`.
import { $, h, icon, keyLabel, say } from './dom.ts';
import type { DrawerPanel, Drawers } from './drawers.ts';
import type { FileTab } from './files.ts';
import { shownText } from './format.ts';
import { type Dialog, openDialog } from './layers.ts';
import { pathText } from './paths.ts';
import type { ChangeEntry } from './protocol/index.ts';
import { ownSaves, runSave, saveFailed, sayProgress, shownName, tellOf, writing } from './saveas.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import { restOf } from './texts/filter_bar.ts';
import * as pending from './texts/pending.ts';
import * as records from './texts/records.ts';
import { wasSearched } from './texts/view_bar.ts';

/** So many characters of a value, a path or a filter are shown. The server cuts them there, too. */
const SHOWN = 400;

export interface PendingActions {
  /**
   * Opens the dialog `Save as`, with the reason why Save cannot do it, if there is one. Without
   * `file` it is for the one on the screen; a save can fail when that is another one.
   */
  saveAs(reason?: string, file?: FileTab): void;
  /** The drawer `Changes` is one of its panels. */
  readonly drawers: Drawers;
  /** Before a save: `Editing.commit`. With `false` nothing is saved. */
  commit(): Promise<boolean>;
  /** `RecordEditor.hasDraft`: a save does not take that text, and says so. */
  hasDraft(file: FileTab): boolean;
}

/** Milliseconds after the last answer to an undo or redo, in which its new state is there. */
const MOMENT = 200;

/** Undos and redos of a file of which nothing was said yet. */
interface Steps {
  readonly file: FileTab;
  /** The state of the changes before them. */
  readonly from: number;
  /** So many are not answered. */
  waiting: number;
  /** The last one that the server has taken. */
  made: 'undo' | 'redo' | null;
}

const NONE: readonly ChangeEntry[] = [];

const shown = (text: string): Text => data(shownText(text, SHOWN));

/** The record of a change. Of a new one, its number is that of the record which it follows. */
function recordOf({ id, number }: { id: string; number: number | null }): Text {
  if (!id.includes('+')) return number === null ? records.unnumbered : records.numbered(number);
  if (id.startsWith('start+')) return pending.newRecordFirst;
  return number === null ? pending.newRecord : pending.newRecordAfter(number);
}

function titleOf(entry: ChangeEntry): Text {
  if (entry.kind === 'bulk') {
    const { action, count } = entry;
    if (action.op === 'delete') return pending.bulkDelete(count);
    const path = shown(action.path);
    if (action.op === 'set') return pending.bulkSet(count, path, shown(action.text));
    if (action.op === 'remove') return pending.bulkRemove(count, path);
    return pending.bulkRename(count, shown(action.to), path);
  }
  const record = recordOf(entry);
  const { kind } = entry;
  if (kind === 'insert' || kind === 'duplicate') return record;
  if (kind === 'delete') return pending.whatChanged(record, pending.recordDeleted);
  const path = kind === 'replace' || entry.path.length === 0 ? null : shown(pathText(entry.path));
  if (kind !== 'rename') return pending.whatChanged(record, path ?? pending.wholeRecord);
  return pending.whatChanged(record, path === null ? pending.recordRenamed : pending.keyRenamed(path));
}

/** The search and the filters of a bulk change, from the top stage on. */
function filtersOf(entry: ChangeEntry): Text[] {
  if (entry.kind !== 'bulk') return [];
  const { where } = entry;
  const within = (where.within ?? []).map(({ text, rest, search }) => {
    if (search) return wasSearched(shown(text));
    return rest ? restOf(shown(text)) : shown(text);
  });
  return where.mode === 'filter' && where.text !== '' ? [...within, shown(where.text)] : within;
}

/** Whether something with the focus can still be used. */
const isUsable = (element: Element | null): boolean =>
  element !== null &&
  element !== document.body &&
  element.isConnected &&
  !element.closest('[hidden]') &&
  !element.matches(':disabled');

/** What can be pressed among these, the first one. */
const usable = (buttons: readonly HTMLButtonElement[]): HTMLButtonElement | undefined =>
  buttons.find(isUsable);

interface Row {
  el: HTMLLIElement;
  revert: HTMLButtonElement;
  /** The entry that it shows, as JSON text. */
  of: string;
  /** The change state of the answer that brought it. */
  rev: number | undefined;
}

/** What a key does as well as a button. */
export interface PendingKeys {
  save(): void;
  undo(): void;
  redo(): void;
}

export function mountPending(session: Session, actions: PendingActions): PendingKeys {
  const { drawers } = actions;
  const own = ownSaves(session);
  let question: Dialog | null = null;

  /** A value that is being typed is committed. Until that is done, another press does nothing. */
  let isCommitting = false;

  async function save(): Promise<void> {
    const file = session.active;
    if (!file || !session.canEdit || isCommitting) return;
    isCommitting = true;
    const isCommitted = await actions.commit().finally(() => {
      isCommitting = false;
    });
    if (isCommitted) await write(file);
  }

  async function write(file: FileTab, force = false): Promise<void> {
    try {
      const isWritten = await runSave(session, file, () => session.changes.save(file, force));
      const hasDraft = actions.hasDraft(file);
      if (isWritten) tellOf(session, file, hasDraft ? pending.savedWithoutDraft : pending.saved);
      else if (hasDraft) tellOf(session, file, pending.draftNotSaved);
    } catch (error) {
      const { saveAs } = actions;
      saveFailed(session, file, error, { saveAs, saveAnyway: () => void write(file, true) });
    }
  }

  function discard(): void {
    const file = session.active;
    if (!file || file.pending.count === 0) return;
    const { count, rev } = file.pending;
    let isOutdated = false;
    question = openDialog({
      title: pending.discardTitle,
      body: h('p', {}, pending.discardText(count, shownName(file.info.name))),
      actions: [
        { label: common.cancel },
        {
          label: pending.discardAll,
          run: () => {
            // Another file can have come to the screen: its changes were not asked about.
            if (session.active !== file) return;
            isOutdated = file.pending.rev !== rev;
            if (!isOutdated) void session.changes.discard();
          },
        },
      ],
      onClose: () => {
        question = null;
        // Nor were those that came while the dialog was open.
        if (isOutdated) discard();
      },
    });
    question.buttons[1]?.classList.add('destructive');
  }

  const stop = () => {
    if (session.active) session.changes.stopSaving(session.active);
  };

  // -------------------------------------------------------------- undo and redo

  /** What the steps have done is said here: the bar goes with the last change, and its number with it. */
  const voice = h('div.said', { role: 'status' });
  /** The state of which it speaks. */
  let spoken: { file: FileTab; rev: number } | null = null;
  /** Steps that come fast are one: only what they lead to is said. */
  let steps: Steps | null = null;
  let toSay: ReturnType<typeof setTimeout> | undefined;

  async function step(kind: 'undo' | 'redo'): Promise<void> {
    const file = session.active;
    if (!file) return;
    const { undoable, redoable, rev } = file.pending;
    let own = steps?.file === file ? steps : null;
    // As long as a step is on its way, nobody knows here whether there will be one more to make.
    if (!(kind === 'undo' ? undoable : redoable) && !own?.waiting) {
      await session.changes[kind]();
      return;
    }
    clearTimeout(toSay);
    if (!own) {
      own = { file, from: rev, waiting: 0, made: null };
      steps = own;
      say(voice, ''); // the same sentence twice would be silent the second time
    }
    own.waiting += 1;
    const isTaken = await session.changes[kind]();
    own.waiting -= 1;
    if (isTaken) own.made = kind;
    if (own.waiting > 0 || steps !== own) return;
    // The state after the last one comes right behind its answer, or none does: there was no more to do.
    toSay = setTimeout(sayStep, MOMENT);
  }

  function sayStep(): void {
    if (!steps) return;
    const { file, from, made } = steps;
    steps = null;
    const { rev, count } = file.pending;
    if (file !== session.active || made === null || rev === from) return;
    const text = made === 'undo' ? pending.undoDone : pending.redoDone;
    say(voice, count === 0 ? pending.noneLeft(text) : text);
    spoken = { file, rev };
    // Whoever is on a line hears what has become of it.
    if (document.activeElement === $('viewport')) session.view.sayCurrent?.();
  }

  /** What was said is not true any more after another change, or of another file. */
  function forgetSpoken(): void {
    if (!spoken || (spoken.file === session.active && spoken.file.pending.rev === spoken.rev)) return;
    spoken = null;
    say(voice, '');
  }

  // ------------------------------------------------------------------- the bar

  const bar = $('pending');
  const [review, undo, redo, discardAll, stopButton, saveButton] = (
    ['review', 'undo', 'redo', 'discard', 'stop', 'save'] as const
  ).map((name) => $(`pending-${name}`) as HTMLButtonElement) as [
    HTMLButtonElement,
    HTMLButtonElement,
    HTMLButtonElement,
    HTMLButtonElement,
    HTMLButtonElement,
    HTMLButtonElement,
  ];
  const progress = $('pending-progress');
  say(saveButton.querySelector('kbd') as Element, data(keyLabel('S'))); // not a text: the name of a key
  review.setAttribute('aria-expanded', 'false');
  review.onclick = () => drawers.toggle(panel);
  undo.onclick = () => void step('undo');
  redo.onclick = () => void step('redo');
  bar.after(voice);
  discardAll.onclick = discard;
  stopButton.onclick = stop;
  saveButton.onclick = () => void save();

  /** What a file has that can be shown. Where the page offers no editing there is nothing. */
  function state() {
    const file = session.canEdit ? session.active : null;
    const { count = 0, saving = null } = file?.pending ?? {};
    const canStop = saving !== null && file !== null && own.has(file);
    return { file, count, saving, canStop, said: saving === null ? '' : writing(saving) } as const;
  }

  function showBar(): void {
    const { file, count, saving, canStop, said } = state();
    const hadFocus = bar.contains(document.activeElement);
    bar.hidden = count === 0 && saving === null;
    const doing = said || pending.barCount(count);
    const line = file && session.isOneOfSeveral ? pending.barOf(file.info.name, doing) : doing;
    sayProgress($('pending-text'), line, saving !== null && !progress.hidden);
    progress.hidden = saving === null;
    progress.style.width = `${(saving ?? 0) * 100}%`;
    review.disabled = saving !== null;
    undo.disabled = saving !== null || !file?.pending.undoable;
    redo.disabled = saving !== null || !file?.pending.redoable;
    discardAll.hidden = canStop;
    discardAll.disabled = saving !== null;
    stopButton.hidden = !canStop;
    saveButton.disabled = saving !== null;
    if (!hadFocus || isUsable(document.activeElement)) return;
    const next = usable([stopButton, review, undo, redo, discardAll, saveButton]);
    if (next) next.focus();
    else session.view.focus();
  }

  // ---------------------------------------------------------------- the drawer

  const drawer = $('drawer');
  const rows = new Map<number, Row>();
  /** The file whose changes the rows are. */
  let of: FileTab | null = null;
  /** The entries that the rows show. A save tells its progress many times, and changes none. */
  let listed: readonly ChangeEntry[] | null = null;
  /** The state of the changes that was asked for last. */
  let asked = '';
  /** The newest click on a title. */
  let way: symbol | null = null;

  const list = h('ul.changes');
  const nothing = h('p.empty-note', {}, pending.nothing);
  const older = h('button.btn', { type: 'button', onclick: () => void showOlder() }, pending.showOlder);
  const body = h('div.drawer-body.changes-body', {}, nothing, list, older);
  const closeButton = h(
    'button.icon-btn',
    {
      type: 'button',
      'aria-label': common.close,
      title: common.close,
      onclick: () => drawers.close(panel),
    },
    icon('close'),
  );
  const footer = {
    text: h('span.form-note'),
    discard: h('button.btn', { type: 'button', onclick: discard }, pending.discardAll),
    stop: h('button.btn', { type: 'button', onclick: stop, hidden: true }, common.stop),
    save: h('button.btn.primary', { type: 'button', onclick: () => void save() }, common.save),
  };
  const content = [
    h('header', {}, h('h2', {}, pending.changes), h('span.grow'), closeButton),
    body,
    h('footer.changes-footer', {}, footer.text, h('span.grow'), footer.discard, footer.stop, footer.save),
  ];

  async function goTo({ container, id }: Exclude<ChangeEntry, { kind: 'bulk' }>): Promise<void> {
    const file = session.active;
    const newest = Symbol('change');
    way = newest;
    const isThere = await session.goToRecord(container, id);
    if (isThere || way !== newest || session.active !== file || session.client.state !== 'open') return;
    // When the list is gone, the session has said so and shows the one around it.
    const isInList = JSON.stringify(session.place?.path) === JSON.stringify(container);
    if (isInList) session.tell(pending.recordNotShown);
  }

  function fill(row: Row, entry: ChangeEntry): void {
    const title = titleOf(entry);
    const part = (kind: string, text: string) => h(`code.${kind}`, {}, shown(text));
    row.el.replaceChildren(
      h(
        'div.change-head',
        {},
        entry.kind === 'bulk'
          ? h('span.change-title', {}, title)
          : h(
              'button.change-title',
              { type: 'button', title: pending.goToRecord, onclick: () => void goTo(entry) },
              title,
            ),
        row.revert,
      ),
      ...filtersOf(entry).map((text) => h('code.where', {}, text)),
      ...('before' in entry ? [part('before', entry.before)] : []),
      ...('after' in entry ? [part('after', entry.after)] : []),
      ...(entry.rests ? [h('p.form-note', {}, pending.rests)] : []),
    );
  }

  function rowOf(entry: ChangeEntry): Row {
    const { seq } = entry;
    const text = JSON.stringify(entry);
    const known = rows.get(seq);
    const rev = of?.pending.entriesRev;
    if (known) known.rev = rev;
    if (known?.of === text) return known;
    const made: Row = known ?? {
      el: h('li.change'),
      revert: h(
        'button.icon-btn',
        {
          type: 'button',
          'aria-label': pending.revertChange,
          title: pending.revert,
          onclick: () => void session.changes.revert(seq, made.rev),
        },
        icon('revert'),
      ),
      ...{ of: text, rev },
    };
    made.of = text;
    fill(made, entry);
    rows.set(seq, made);
    return made;
  }

  /** Brings the rows in line. Those that stay keep their element, so the focus and the place stay. */
  function showRows(entries: readonly ChangeEntry[]): void {
    if (entries === listed) return;
    listed = entries;
    const wanted = new Set(entries.map(({ seq }) => seq));
    const before = [...rows].filter(([seq]) => wanted.has(seq)).map(([, { el }]) => el);
    const { scrollTop } = body;
    // The newest are on top: who is there wants to see them.
    const top = before
      .filter((el) => scrollTop > 0 && el.offsetTop + el.offsetHeight > scrollTop)
      .reduce<HTMLElement | null>(
        (first, el) => (first && first.offsetTop < el.offsetTop ? first : el),
        null,
      );
    const cut = top ? top.offsetTop - scrollTop : 0;
    for (const [seq, { el }] of rows) {
      if (wanted.has(seq)) continue;
      el.remove();
      rows.delete(seq);
    }
    let next: Element | null = list.firstElementChild;
    for (const entry of entries.toReversed()) {
      const { el } = rowOf(entry);
      if (el === next) next = el.nextElementSibling;
      else list.insertBefore(el, next);
    }
    if (top) body.scrollTop = top.offsetTop - cut;
  }

  function showDrawer(): void {
    const { file, count, saving, canStop, said } = state();
    if (!file) {
      drawers.close(panel);
      return;
    }
    if (!drawers.isOpen(panel)) return;
    const focused = document.activeElement;
    const hadFocus = drawer.contains(focused);
    const at = [...list.children].findIndex((el) => el.contains(focused));
    if (of !== file) {
      of = file;
      asked = '';
      listed = null;
      rows.clear();
      list.replaceChildren();
    }
    const { entries, rev } = file.pending;
    if (count === 0) showRows(NONE);
    else if (entries) showRows(entries);
    else {
      // Until they are there, what was there before stays.
      const wanted = `${file.info.id} ${rev} ${count}`;
      if (asked !== wanted) {
        asked = wanted;
        void session.changes.list(file);
      }
    }
    nothing.hidden = count > 0;
    older.hidden = count === 0 || file.pending.older === 0;
    say(
      footer.text,
      session.isOneOfSeveral ? pending.barOf(file.info.name, said || pending.barCount(count)) : said,
    );
    footer.discard.hidden = canStop;
    footer.stop.hidden = !canStop;
    footer.discard.disabled = saving !== null || count === 0;
    footer.save.disabled = saving !== null || count === 0;
    const reverts = [...list.children].map((el) => el.querySelector('.icon-btn') as HTMLButtonElement);
    for (const button of reverts) button.disabled = saving !== null;
    if (!hadFocus || (isUsable(document.activeElement) && drawer.contains(document.activeElement))) return;
    const beside = at < 0 ? undefined : reverts[Math.min(at, reverts.length - 1)];
    usable([footer.stop, ...(beside ? [beside] : []), closeButton])?.focus();
  }

  /** The button goes when there are no more: the focus goes to the first one that it has brought. */
  async function showOlder(): Promise<void> {
    if (!of) return;
    const { length } = list.children;
    const hadFocus = document.activeElement === older;
    older.disabled = true;
    await session.changes.list(of, true);
    older.disabled = false;
    if (!hadFocus || ![document.body, closeButton, older].includes(document.activeElement as HTMLElement))
      return;
    const first = list.children[length]?.querySelector<HTMLElement>('.icon-btn');
    if (first) first.focus();
    else if (!older.hidden) older.focus();
  }

  const panel: DrawerPanel = {
    label: pending.changes,
    show() {
      drawer.replaceChildren(...content);
      review.setAttribute('aria-expanded', 'true');
      asked = '';
      showDrawer();
      closeButton.focus();
    },
    leave() {
      review.setAttribute('aria-expanded', 'false');
      question?.close();
    },
  };

  const show = () => {
    forgetSpoken();
    showBar();
    showDrawer();
  };
  session.on('changes place files connection', show);
  show();
  return { save: () => void save(), undo: () => void step('undo'), redo: () => void step('redo') };
}
