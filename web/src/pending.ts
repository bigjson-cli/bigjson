// The pending bar below the records, and the drawer `Changes`.
import { ChangeList, FileSection, type ListActions, type OfRecord } from './changelist.ts';
import { $, h, icon, keyLabel, say, sayAs } from './dom.ts';
import type { DrawerPanel, Drawers } from './drawers.ts';
import type { FileTab } from './files.ts';
import type { StepKind } from './filesteps.ts';
import { type Dialog, openDialog, untilNoDialog } from './layers.ts';
import { nameOfFile, ownSaves, runSave, saveFailed, sayProgress, tellOf, writing } from './saveas.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import { waitForSave } from './texts/editing.ts';
import * as filesInView from './texts/files_in_view.ts';
import * as pending from './texts/pending.ts';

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
  /** The same before a save of several files, and for a new name that is being typed. */
  commitAll(): Promise<boolean>;
  /** `RecordEditor.hasDraft`: a save does not take that text, and says so. */
  hasDraft(file: FileTab): boolean;
}

/** Milliseconds after the last answer to an undo or redo, in which its new state is there. */
const MOMENT = 200;

/** Undos and redos of which nothing was said yet: of one file, or of several in view. */
interface Steps {
  readonly of: FileTab | 'several';
  /** The state of the changes before them. */
  readonly from: string;
  /** So many are not answered. */
  waiting: number;
  /** The last one that the server has taken. */
  made: StepKind | null;
}

/** A save of several files, one after the other. */
interface Run {
  readonly files: readonly FileTab[];
  /** The bytes of all of them, and of those that are done. */
  readonly size: number;
  done: number;
  current: FileTab | null;
  isStopped: boolean;
}

/** What the bar and the drawer speak of: the files in view. */
interface Shown {
  readonly isSeveral: boolean;
  /** Those with pending changes, in the order of the list of files. */
  readonly changed: readonly FileTab[];
  readonly count: number;
  /** The pending changes of files that are not in view. Only told beside several. */
  readonly away: number;
  readonly undoable: boolean;
  readonly redoable: boolean;
  /** From 0 to 1 while a save runs. */
  readonly saving: number | null;
  readonly canStop: boolean;
  /** What is said of that save. */
  readonly said: Text | '';
}

const countOf = (files: readonly FileTab[]): number =>
  files.reduce((sum, { pending: { count } }) => sum + count, 0);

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
  let run: Run | null = null;

  // ----------------------------------------------------------------- the save

  /** A value that is being typed is committed. Until that is done, another press does nothing. */
  let isCommitting = false;

  async function save(): Promise<void> {
    const file = session.active;
    if (!file || isCommitting) return;
    const { isOneOfSeveral } = session;
    isCommitting = true;
    const isCommitted = await (isOneOfSeveral ? actions.commitAll() : actions.commit()).finally(() => {
      isCommitting = false;
    });
    if (!isCommitted) return;
    if (isOneOfSeveral) await writeAll();
    else await write(file);
  }

  async function write(file: FileTab, force = false): Promise<void> {
    try {
      const isWritten = await runSave(session, file, () => session.changes.save(file, force));
      const hasDraft = actions.hasDraft(file);
      if (isWritten) tellOf(session, file, hasDraft ? pending.savedWithoutDraft : pending.saved);
      else if (hasDraft) tellOf(session, file, pending.draftNotSaved);
    } catch (error) {
      failed(file, error);
    }
  }

  /** Gives the save that the user has chosen in the question, when there is one. */
  function failed(file: FileTab, error: unknown): { again: Promise<void> | null } {
    const asked: { again: Promise<void> | null } = { again: null };
    const saveAnyway = () => {
      asked.again = write(file, true);
    };
    saveFailed(session, file, error, { saveAs: actions.saveAs, saveAnyway });
    return asked;
  }

  const isInView = (file: FileTab) => session.inView.includes(file);

  /** Every file in view that has changes. One that cannot be written does not stop the others. */
  async function writeAll(): Promise<void> {
    if (run) {
      session.tell(waitForSave);
      return;
    }
    const own: Run = { files: [], size: 0, done: 0, current: null, isStopped: false };
    run = own;
    const written: FileTab[] = [];
    const refused: { file: FileTab; error: unknown }[] = [];
    const inView = session.inView;
    // From now on until each is written nothing is typed in it that the save would take away.
    const letGo = session.changes.holdForSave(inView);
    try {
      await session.changes.untilMade(inView);
      const files = inView.filter((file) => session.changes.hasChanges(file));
      const size = files.reduce((sum, { info }) => sum + info.size, 0);
      Object.assign(own, { files, size });
      const waiting = new Set(files);
      letGo(inView.filter((file) => !waiting.has(file)));
      for (const file of files) {
        if (own.isStopped) break;
        // Nobody sees any more what would be written.
        if (!isInView(file)) {
          letGo([file]);
          continue;
        }
        const { size } = file.info;
        own.current = file;
        try {
          if (await runSave(session, file, () => session.changes.save(file))) written.push(file);
        } catch (error) {
          const { code } = error as { code?: string };
          // The user has stopped it, or nothing can be written any more, and that was told.
          if (code === 'cancelled') break;
          refused.push({ file, error });
          if (code === 'disconnected') break;
        }
        letGo([file]);
        own.done += size;
      }
    } finally {
      run = null;
      letGo();
      session.emit('changes');
    }
    tellWritten(written, refused.length > 0 || own.isStopped);
    for (const { file, error } of refused) {
      if (!session.files.includes(file)) continue;
      const asked = failed(file, error);
      // The next question comes when this one is answered, with all that the answer leads to.
      await untilNoDialog();
      await asked.again;
      await untilNoDialog();
    }
  }

  function tellWritten(written: readonly FileTab[], isOverElse: boolean): void {
    const { edited } = session.changes;
    const isDraft = edited !== null && isInView(edited.file) && actions.hasDraft(edited.file);
    const [first] = written;
    if (!first) {
      if (isDraft && !isOverElse && edited) tellOf(session, edited.file, pending.draftNotSaved);
    } else if (written.length === 1) {
      tellOf(session, first, isDraft ? pending.savedWithoutDraft : pending.saved);
    } else {
      const { length } = written;
      session.tell(isDraft ? pending.savedFilesWithoutDraft(length) : pending.savedFiles(length));
    }
  }

  function stop(): void {
    if (run && session.isOneOfSeveral) {
      run.isStopped = true;
      if (run.current) session.changes.stopSaving(run.current);
      return;
    }
    const file = saved();
    if (file) session.changes.stopSaving(file);
  }

  // --------------------------------------------------------- before they are lost

  function discard(): void {
    const files = shown().changed;
    const [first] = files;
    if (!first) return;
    const asked = new Map(files.map((file) => [file, file.pending.rev]));
    const count = countOf(files);
    let isOutdated = false;
    question = openDialog({
      title: pending.discardTitle,
      body: h(
        'p',
        {},
        files.length === 1
          ? pending.discardText(count, nameOfFile(session, first))
          : pending.discardInFiles(count, files.length),
      ),
      actions: [
        { label: common.cancel },
        {
          label: pending.discardAll,
          run: () => {
            const now = shown().changed;
            // Other files can have come to the screen: their changes were not asked about.
            const isSame = files.filter(isInView);
            if (isSame.length === 0) return;
            isOutdated =
              isSame.some((file) => file.pending.rev !== asked.get(file)) ||
              now.some((file) => !asked.has(file));
            if (!isOutdated) for (const file of isSame) void session.changes.discard(file);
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

  // -------------------------------------------------------------- undo and redo

  /** What the steps have done is said here: the bar goes with the last change, and its number with it. */
  const voice = h('div.said', { role: 'status' });
  /** The state of which it speaks. */
  let spoken: string | null = null;
  /** Steps that come fast are one: only what they lead to is said. */
  let steps: Steps | null = null;
  let toSay: ReturnType<typeof setTimeout> | undefined;

  const nowIn = (): Steps['of'] | null => (session.isOneOfSeveral ? 'several' : session.active);
  /** Another text when the changes of what is in view are others. */
  function stateNow(): string {
    const { isOneOfSeveral, active } = session;
    const files = isOneOfSeveral ? session.changedFiles.inView : active ? [active] : [];
    const revs = files.map(({ info, pending: { rev, count } }) => [info.id, rev, count]);
    return JSON.stringify([isOneOfSeveral, revs]);
  }

  async function step(kind: StepKind): Promise<void> {
    const of = nowIn();
    if (!of) return;
    if (of === 'several' && run) {
      session.tell(waitForSave);
      return;
    }
    const take = () =>
      of === 'several'
        ? session.changes.stepAmong(kind, () => (session.isOneOfSeveral ? session.inView : []))
        : session.changes[kind]();
    let own = steps?.of === of ? steps : null;
    const { undoable, redoable } = shown();
    // As long as a step is on its way, nobody knows here whether there will be one more to make.
    if (!(kind === 'undo' ? undoable : redoable) && !own?.waiting) {
      await take();
      return;
    }
    clearTimeout(toSay);
    if (!own) {
      own = { of, from: stateNow(), waiting: 0, made: null };
      steps = own;
      say(voice, ''); // the same sentence twice would be silent the second time
    }
    own.waiting += 1;
    const isTaken = Boolean(await take());
    own.waiting -= 1;
    if (isTaken) own.made = kind;
    if (own.waiting > 0 || steps !== own) return;
    // The state after the last one comes right behind its answer, or none does: there was no more to do.
    toSay = setTimeout(sayStep, MOMENT);
  }

  function sayStep(): void {
    if (!steps) return;
    const { of, from, made } = steps;
    steps = null;
    if (of !== nowIn() || made === null || stateNow() === from) return;
    const text = made === 'undo' ? pending.undoDone : pending.redoDone;
    const { count, away } = shown();
    say(voice, count + away === 0 ? pending.noneLeft(text) : text);
    spoken = stateNow();
    // Whoever is on a line hears what has become of it.
    if (document.activeElement === $('viewport')) session.view.sayCurrent?.();
  }

  /** What was said is not true any more after another change, or of other files. */
  function forgetSpoken(): void {
    if (spoken === null || spoken === stateNow()) return;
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

  /** The file whose save is shown, when it is none of `run`. */
  function saved(): FileTab | null {
    const isSaved = ({ pending: { saving } }: FileTab) => saving !== null;
    if (session.isOneOfSeveral) return session.changedFiles.inView.find(isSaved) ?? null;
    return session.active && isSaved(session.active) ? session.active : null;
  }

  function shown(): Shown {
    const { isOneOfSeveral: isSeveral, active, changedFiles } = session;
    const files = isSeveral ? changedFiles.inView : active ? [active] : [];
    const changed = files.filter(({ pending: { count } }) => count > 0);
    const isAll = isSeveral && run !== null && run.size + run.files.length > 0;
    const file = saved();
    let saving = file?.pending.saving ?? null;
    let said: Text | '' = '';
    if (isAll && run) {
      const now = (run.current?.pending.saving ?? 0) * (run.current?.info.size ?? 0);
      saving = run.size > 0 ? Math.min(1, (run.done + now) / run.size) : 0;
      said = writing(saving);
    } else if (file && saving !== null) {
      said = isSeveral ? pending.barOf(nameOfFile(session, file), writing(saving)) : writing(saving);
    }
    return {
      ...{ isSeveral, changed, count: countOf(changed), saving, said },
      away: isSeveral ? countOf(changedFiles.away) : 0,
      undoable: files.some((one) => one.pending.undoable),
      redoable: files.some((one) => one.pending.redoable),
      canStop: isAll || (file !== null && own.has(file)),
    };
  }

  /** What the bar says of the changes. */
  function counted({ isSeveral, changed, count, away }: Shown): Text {
    const [first] = changed;
    if (!isSeveral) return pending.barCount(count);
    if (!first) return filesInView.outOfView(away);
    const here =
      changed.length === 1
        ? pending.changesInFile(count, nameOfFile(session, first))
        : pending.changesInFiles(count, changed.length);
    return away > 0 ? filesInView.andOutOfView(away, here) : here;
  }

  function showBar(now: Shown): void {
    const { isSeveral, count, away, saving, canStop, said } = now;
    const hadFocus = bar.contains(document.activeElement);
    bar.hidden = count + away === 0 && saving === null;
    const text = $('pending-text');
    const line = said || counted(now);
    sayProgress(text, line, saving !== null && !progress.hidden);
    // It can be cut.
    if (isSeveral) sayAs(text, 'title', line);
    else text.removeAttribute('title');
    progress.hidden = saving === null;
    progress.style.width = `${(saving ?? 0) * 100}%`;
    // Of several files nothing is left here when only others have changes.
    const isNone = saving !== null || (isSeveral && count === 0);
    review.disabled = saving !== null;
    undo.disabled = isNone || !now.undoable;
    redo.disabled = isNone || !now.redoable;
    discardAll.hidden = canStop;
    discardAll.disabled = isNone;
    stopButton.hidden = !canStop;
    saveButton.disabled = isNone;
    if (!hadFocus || isUsable(document.activeElement)) return;
    const next = usable([stopButton, review, undo, redo, discardAll, saveButton]);
    if (next) next.focus();
    else session.view.focus();
  }

  // ---------------------------------------------------------------- the drawer

  const drawer = $('drawer');
  /** The newest click on a title. */
  let way: symbol | null = null;
  const inList: ListActions = {
    goTo: (file, entry) => void goTo(file, entry),
    revert: (file, seq, rev) => void session.changes.revert(seq, rev, file),
    showOlder: (list) => void showOlder(list),
  };
  /** With one file in view: its changes. */
  let single: ChangeList | null = null;
  /** With several: those of each that has some. */
  const sections = new Map<FileTab, FileSection>();
  /** The one whose changes are on their way. */
  let coming: ChangeList | null = null;

  const nothing = h('p.empty-note', {}, pending.nothing);
  const others = h('p.changes-away', { hidden: true });
  const body = h('div.drawer-body.changes-body', { onscroll: () => askForSeen() }, nothing, others);
  new ResizeObserver(() => askForSeen()).observe(body);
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

  async function goTo(file: FileTab, { container, id }: OfRecord): Promise<void> {
    const newest = Symbol('change');
    way = newest;
    const isThere = await session.goToRecord(container, id, file);
    const isHere = session.isOneOfSeveral ? isInView(file) : session.active === file;
    if (isThere || way !== newest || !isHere || session.client.state !== 'open') return;
    // When the list is gone, the session has said so and shows the one around it.
    const isInList = JSON.stringify(file.place.path) === JSON.stringify(container);
    if (isInList) session.tell(pending.recordNotShown);
  }

  const lists = (): ChangeList[] =>
    single ? [single] : [...sections.values()].map(({ changes }) => changes);

  /** What is at the top of the view stays there, whatever comes above it. */
  function keepPlace(change: () => void): void {
    const { scrollTop } = body;
    const seen = (selector: string) =>
      [...body.querySelectorAll<HTMLElement>(selector)]
        .map((el) => ({ el, top: el.offsetTop, height: el.offsetHeight }))
        .filter(({ top, height }) => top + height > scrollTop);
    // not a text: selectors of elements
    const before = scrollTop > 0 ? [...seen('.change'), ...seen('.changes-file')] : [];
    change();
    const top = before.find(({ el }) => el.isConnected);
    if (top) body.scrollTop = top.el.offsetTop - (top.top - scrollTop);
  }

  /** The list of the one file, or a section for each of several. */
  function arrange({ isSeveral, changed }: Shown): void {
    const file = isSeveral ? null : session.active;
    if (single && single.file !== file) {
      for (const el of [single.list, single.older]) el.remove();
      single = null;
    }
    if (file && !single) {
      single = new ChangeList(file, inList);
      others.before(single.list, single.older);
    }
    const wanted = new Set(isSeveral ? changed : []);
    for (const [one, { el }] of sections) {
      if (wanted.has(one)) continue;
      el.remove();
      sections.delete(one);
    }
    let next: Element = nothing;
    for (const one of wanted) {
      const section = sections.get(one) ?? new FileSection(one, inList);
      sections.set(one, section);
      section.name(session.files);
      if (next.nextElementSibling !== section.el) next.after(section.el);
      next = section.el;
    }
  }

  const isArranged = ({ isSeveral, changed }: Shown): boolean =>
    isSeveral
      ? !single && sections.size === changed.length && changed.every((file) => sections.has(file))
      : single?.file === session.active;

  /** Asks for the changes that somebody sees, one file after the other. */
  function askForSeen(): void {
    if (coming || !drawers.isOpen(panel)) return;
    const { scrollTop, clientHeight } = body;
    const isSeen = (file: FileTab) => {
      const { offsetTop = 0, offsetHeight = 0 } = sections.get(file)?.el ?? {};
      return offsetTop <= scrollTop + clientHeight && offsetTop + offsetHeight >= scrollTop;
    };
    const next = lists().find((list) => list.isBehind && (list === single || isSeen(list.file)));
    if (!next) return;
    next.asked = next.state;
    coming = single ? null : next;
    void session.changes.list(next.file).then(() => {
      if (coming !== next) return;
      coming = null;
      askForSeen();
    });
  }

  function showDrawer(now: Shown): void {
    const { count, saving, canStop, said, away, isSeveral } = now;
    if (!session.active) {
      drawers.close(panel);
      return;
    }
    if (!drawers.isOpen(panel)) return;
    const focused = document.activeElement;
    const hadFocus = drawer.contains(focused);
    const changeOf = (button: Element) => button.closest('.change');
    const revertsNow = () => lists().flatMap((list) => list.reverts);
    const at = hadFocus ? revertsNow().findIndex((button) => changeOf(button)?.contains(focused)) : -1;
    const arrangeAll = () => {
      arrange(now);
      for (const list of lists()) list.show();
    };
    if (!isArranged(now) || lists().some((list) => list.isOld)) keepPlace(arrangeAll);
    else arrangeAll();
    for (const list of lists()) list.turn(saving !== null);
    nothing.hidden = count + away > 0;
    others.hidden = away === 0;
    say(
      others,
      away === 0 ? '' : count === 0 ? filesInView.outOfView(away) : filesInView.moreOutOfView(away),
    );
    say(footer.text, said);
    footer.discard.hidden = canStop;
    footer.stop.hidden = !canStop;
    footer.discard.disabled = saving !== null || count === 0;
    footer.save.disabled = saving !== null || count === 0;
    askForSeen();
    if (!hadFocus || (isUsable(document.activeElement) && drawer.contains(document.activeElement))) return;
    const reverts = revertsNow();
    const beside = at < 0 ? undefined : reverts[Math.min(at, reverts.length - 1)];
    usable([footer.stop, ...(beside ? [beside] : []), closeButton])?.focus();
    if (isSeveral) askForSeen(); // the browser can have scrolled to it
  }

  /** The button goes when there are no more: the focus goes to the first one that it has brought. */
  async function showOlder(of: ChangeList): Promise<void> {
    const { length } = of.list.children;
    const { older } = of;
    const hadFocus = document.activeElement === older;
    older.disabled = true;
    await session.changes.list(of.file, true);
    older.disabled = false;
    if (!hadFocus || ![document.body, closeButton, older].includes(document.activeElement as HTMLElement))
      return;
    const first = of.list.children[length]?.querySelector<HTMLElement>('.icon-btn');
    if (first) first.focus();
    else if (!older.hidden) older.focus();
  }

  const panel: DrawerPanel = {
    label: pending.changes,
    show() {
      drawer.replaceChildren(...content);
      review.setAttribute('aria-expanded', 'true');
      for (const list of lists()) list.asked = '';
      coming = null;
      showDrawer(shown());
      closeButton.focus();
    },
    leave() {
      review.setAttribute('aria-expanded', 'false');
      question?.close();
    },
  };

  /** What was shown last of several files. While it is the same, there is nothing to look at. */
  let last: readonly unknown[] = [];

  function show(): void {
    const { isOneOfSeveral, chosen, changedVersion, client } = session;
    const now = isOneOfSeveral
      ? [chosen, changedVersion, client.state, own.size, run, run?.files, run?.done]
      : [];
    if (isOneOfSeveral && now.length === last.length && now.every((one, at) => one === last[at])) return;
    last = now;
    forgetSpoken();
    const all = shown();
    showBar(all);
    showDrawer(all);
    if (isOneOfSeveral) void session.changes.know(session.changedFiles.inView);
  }
  session.on('files', () => {
    last = []; // a name can be another one
  });
  session.on('changes place files connection', show);
  show();
  return { save: () => void save(), undo: () => void step('undo'), redo: () => void step('redo') };
}
