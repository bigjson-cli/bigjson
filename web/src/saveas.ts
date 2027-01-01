// The dialog `Save as`, why a save has failed, and the questions before pending changes are lost.
import { RequestError } from './client.ts';
import { h, say } from './dom.ts';
import type { FileTab } from './files.ts';
import { shownText } from './format.ts';
import { type Dialog, type DialogAction, openDialog } from './layers.ts';
import { nameAmong } from './paths.ts';
import type { OpenFile } from './protocol/index.ts';
import type { Asked, Session } from './session.ts';
import { data, type Text, told } from './text.ts';
import { ofFile, reload } from './texts/banners.ts';
import * as common from './texts/common.ts';
import { waitForSave } from './texts/editing.ts';
import * as pending from './texts/pending.ts';

/** So much of a name, and of a sentence of the server, is shown. */
const SHOWN_NAME = 200;
const SHOWN_SENTENCE = 2_000;
/** So many files are named in a question. */
const NAMED_FILES = 3;
/** So often a refusal is taken for a change that was gone again before anybody could ask about it. */
const TRIES = 3;

export const shownName = (name: string): Text => data(shownText(name, SHOWN_NAME));

/** The name of a file, with a folder when another open one has the same. */
export const nameOfFile = ({ files }: Session, file: FileTab): Text => shownName(nameAmong(file, files));

/** A sentence of the server. A name in it can hold anything. */
export const sentence = (message: string): Text => told(shownText(message, SHOWN_SENTENCE));

const asError = (error: unknown): RequestError =>
  error instanceof RequestError ? error : new RequestError('internal', data(String(error)));

/** The last part of a path, with either separator. */
const nameOf = (path: string) => path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1);

/** A file is named when it is not the only one on the screen. */
function isNamed(session: Session, file: FileTab): boolean {
  return session.isOneOfSeveral || file !== session.active;
}
export function tellOf(session: Session, file: FileTab, text: Text): void {
  session.tell(isNamed(session, file) ? ofFile(nameOfFile(session, file), text) : text);
}

// --------------------------------------------------------------- saves of this tab

/** The files of which this tab runs a save: only that one it can stop. */
const saves = new WeakMap<Session, Set<FileTab>>();

export function ownSaves(session: Session): Set<FileTab> {
  const known = saves.get(session) ?? new Set();
  saves.set(session, known);
  return known;
}

/** Runs a save of this tab. Says whether there was something to write. Rejects as `save`. */
export async function runSave(session: Session, file: FileTab, save: () => Promise<void>): Promise<boolean> {
  const own = ownSaves(session);
  // The one that runs stays the one that can be stopped.
  if (own.has(file)) throw new RequestError('saving', waitForSave);
  let hasRun = false;
  const stopLooking = session.on('changes', () => {
    hasRun ||= file.pending.saving !== null;
  });
  own.add(file);
  try {
    await save();
    return hasRun;
  } catch (error) {
    // The yes of another tab, which goes to another session, or the end of bigjson.
    const hasEnded = ['cancelled', 'not_open'].includes(asError(error).code);
    if (hasEnded && !session.changes.hasStopped(file)) {
      session.tell(pending.closedWhileSaving(nameOfFile(session, file)));
    }
    throw error;
  } finally {
    stopLooking();
    own.delete(file);
    session.emit('changes'); // one of another tab can go on
  }
}

/** Where the dialog of a save that has failed leads to. */
interface Ways {
  saveAs(reason?: string, file?: FileTab): void;
  /** For a file that has grown since it was opened. */
  saveAnyway?(): void;
}

/** Says why a file was not saved, and what can be done: design spec, section 17. */
export function saveFailed(session: Session, file: FileTab, thrown: unknown, to: Ways): void {
  const { code, message } = asError(thrown);
  // The user has stopped it, or the file is closed. `bad_request` the client has logged.
  if (code === 'cancelled' || code === 'not_open' || code === 'bad_request') return;
  if (code === 'disconnected') {
    session.tell(message);
    return;
  }
  if (code === 'saving') {
    tellOf(session, file, message);
    return;
  }
  const name = nameOfFile(session, file);
  if (code === 'no_space' || code === 'cannot_replace' || code === 'locked') {
    to.saveAs(session.isOneOfSeveral ? ofFile(name, message) : message, file);
    return;
  }
  const ask = (title: Text, texts: readonly Text[], actions: DialogAction[]) =>
    openDialog({ title, body: h('div.form', {}, ...texts.map((text) => h('p', {}, text))), actions });
  const { saveAnyway } = to;
  if (code === 'busy' && saveAnyway) {
    ask(
      pending.saveAnywayTitle(name),
      [sentence(message)],
      [{ label: common.cancel }, { label: pending.saveAnyway, primary: true, run: saveAnyway }],
    );
  } else if (code === 'changed') {
    ask(
      pending.notSaved(name),
      [sentence(message)],
      [
        { label: common.cancel },
        // Only as long as the bytes of before can be read.
        ...(file.disk?.canSaveAs ? [{ label: pending.saveAs, run: () => to.saveAs(undefined, file) }] : []),
        { label: pending.exportChanges, run: () => void session.changes.exportChanges(file) },
        { label: reload, primary: true, run: () => reloadFile(session, file) },
      ],
    );
  } else {
    const isUnchanged = code === 'write_failed';
    ask(
      pending.notSaved(name),
      [sentence(message), ...(isUnchanged ? [pending.stillPending] : [])],
      [{ label: common.close, primary: true }],
    );
  }
}

// ------------------------------------------------------------------------ Save as

/** A copy lies in a folder of the program, so for that it is only a name. */
const suggestedPath = ({ path, name }: OpenFile): string => (nameOf(path) === name ? path : name);

/** `hasDraft`: `RecordEditor.hasDraft`. That text is not in the new file either, and it is said. */
export function mountSaveAs(
  session: Session,
  hasDraft: (file: FileTab) => boolean,
): { open(file?: FileTab, reason?: string): void } {
  function open(file: FileTab | null = session.active, reason?: string): void {
    if (!file) return;
    let isRunning = false;
    let isStopped = false;
    let isClosed = false;
    /** The path of a file that is there already, and of which the user knows. */
    let replacing: string | null = null;
    const input = h('input.text-input', {
      type: 'text',
      value: data(suggestedPath(file.info)),
      autocomplete: 'off',
      spellcheck: false,
    });
    const state = h('p.form-note', { role: 'status', hidden: true });
    const problem = h('p.dialog-error', { role: 'alert', hidden: true });
    /** What becomes of piped data. */
    const piped = h('p', { hidden: true });

    const dialog = openDialog({
      title: pending.saveAsTitle,
      body: h(
        'div.form',
        {},
        reason === undefined ? null : h('p', {}, sentence(reason)),
        piped,
        h('label', {}, h('span', {}, pending.path), input),
        ...[state, problem],
      ),
      actions: [
        {
          label: common.cancel,
          run: () => {
            if (!isRunning) return true;
            // It ends when the server says so: the new file can be there by now.
            isStopped = true;
            showState();
            return false;
          },
        },
        {
          label: common.save,
          primary: true,
          run: () => {
            void write();
            return false;
          },
        },
      ],
      onClose: () => {
        isClosed = true;
        for (const stop of stops) stop();
      },
    });
    const [cancelButton, saveButton] = dialog.buttons as [HTMLButtonElement, HTMLButtonElement];

    function complain(text: Text | null): void {
      say(problem, text ?? '');
      problem.hidden = text === null;
    }

    function showState(): void {
      const { saving = null } = file?.pending ?? {};
      // It waits for the changes before it. Only when it has begun can it be stopped.
      if (file && isRunning && isStopped && saving !== null) session.changes.stopSaving(file);
      sayProgress(state, isRunning ? writing(saving ?? 0) : '', isRunning && !state.hidden);
      state.hidden = !isRunning;
      input.disabled = isRunning;
      saveButton.disabled = isRunning;
      cancelButton.disabled = isRunning && isStopped;
      say(cancelButton, isRunning ? common.stop : common.cancel);
      say(saveButton, replacing === null ? common.save : pending.replace);
    }

    function showPiped(): void {
      const { input: state } = (file as FileTab).info;
      piped.hidden = state === undefined;
      const text = state === 'arriving' ? pending.endsReading : pending.deletesCopy;
      if (piped.textContent !== text) say(piped, text);
    }

    async function write(): Promise<void> {
      if (isRunning || !file) return;
      const path = input.value.trim();
      if (path === '') {
        complain(pending.pathMissing);
        input.focus();
        return;
      }
      complain(null);
      isRunning = true;
      isStopped = false;
      showState();
      cancelButton.focus(); // what is turned off cannot have the focus
      try {
        const overwrite = replacing === path;
        const isWritten = await runSave(session, file, () => session.changes.saveAs(file, path, overwrite));
        isRunning = false;
        dialog.close();
        const word = hasDraft(file) ? pending.savedWithoutDraft : pending.savedAs(shownName(nameOf(path)));
        if (isWritten) tellOf(session, file, word);
      } catch (error) {
        isRunning = false;
        failed(asError(error), path);
      }
    }

    function failed(error: RequestError, path: string): void {
      const { code, message } = error;
      if (code === 'changed') {
        dialog.close();
        saveFailed(session, file as FileTab, error, { saveAs: (why, of) => open(of, why) });
        return;
      }
      // Who has closed the dialog hears of it as of any save.
      if (isClosed) {
        if (code !== 'cancelled' && code !== 'not_open') open(file, message);
        return;
      }
      replacing = code === 'exists' ? path : null;
      showState();
      if (code === 'exists') complain(pending.replaceFile(shownName(nameOf(path))));
      else if (code !== 'cancelled') complain(sentence(message));
      if (code === 'exists') saveButton.focus();
      else input.focus();
    }

    input.addEventListener('input', () => {
      replacing = null;
      complain(null);
      showState();
    });
    const stops = [
      session.on('changes', showState),
      session.on('files', () => {
        if (!session.files.includes(file)) dialog.close();
        else showPiped();
      }),
    ];
    showPiped();
    input.focus();
    // The name without its ending: what is typed takes its place.
    const { value } = input;
    const start = value.length - nameOf(value).length;
    const dot = value.lastIndexOf('.');
    input.setSelectionRange(start, dot > start ? dot : value.length);
  }
  return { open: (file, reason) => open(file, reason) };
}

/** "Writing a new copy… 42%": whole percents, so that it is not said again for each part of one. */
export const writing = (share: number): Text => pending.writing(Math.floor(share * 100) / 100);

/**
 * Puts a sentence that a save changes into an element with the role `status`. `isGoingOn`: the
 * begin of this save was said there. A reader does not hear the percents after it, but what comes
 * at the end.
 */
export function sayProgress(element: Element, text: Text | '', isGoingOn: boolean): void {
  if (element.textContent === text) return; // else it would be said again, or not at all
  element.setAttribute('aria-live', isGoingOn ? 'off' : 'polite');
  say(element, text);
}

// ---------------------------------------------------------- before changes are lost

/** What becomes of the changes when the user says yes. */
export type Loss = 'close' | 'reload' | 'rebuild';

/** What is said of the pending changes of some files. */
export interface Lost {
  title: Text;
  texts: HTMLElement[];
  /** The same for a dialog in which nothing else says what is not lost. */
  whole: HTMLElement[];
  /** On the button. */
  label: Text;
}

/** While a save runs, the server refuses, so nobody is asked: the changes may be in the file soon. */
const hasChanges = ({ pending: { count, saving } }: FileTab): boolean => count > 0 && saving === null;

/** `null`: as far as the page knows, nothing would be lost. */
function lostOf(files: readonly FileTab[], loss: Loss): Lost | null {
  const [first, ...others] = files.filter(hasChanges);
  if (!first) return null;
  const isClose = loss === 'close';
  // What was deleted on the disk is only here.
  const stays = isClose && !files.some(({ disk }) => disk?.what === 'gone');
  const label = isClose ? pending.closeWithoutSaving : pending.discardAndReload;
  if (files.length === 1) {
    const name = shownName(first.info.name);
    const texts = [h('p', {}, pending.willBeLost(first.pending.count))];
    return {
      title: isClose ? pending.closeFile(name) : pending.readAgain(name),
      texts,
      whole: stays ? [h('p', {}, pending.lostButNotTheFile(first.pending.count))] : texts,
      label,
    };
  }
  const unsaved = [first, ...others];
  const count = unsaved.reduce((sum, file) => sum + file.pending.count, 0);
  const named = unsaved
    .slice(0, NAMED_FILES)
    .map(({ info }) => h('li', {}, h('bdi', {}, shownName(info.name))));
  const more = unsaved.length - named.length;
  const texts = [
    h('p', {}, pending.lostInFiles(count, unsaved.length)),
    h('ul.lost-names', {}, ...named, more > 0 ? h('li', {}, pending.moreFiles(more)) : null),
  ];
  return {
    title: pending.closeFiles(files.length),
    texts,
    whole: stays ? [...texts, h('p', {}, pending.filesStay)] : texts,
    label,
  };
}

/** How the user is asked, and what happens then. */
export interface Drop {
  loss: Loss;
  /**
   * Opens one dialog for all that is lost, or calls `yes` at once and gives `null`. `lost`: `null`
   * without changes.
   */
  ask(lost: Lost | null, files: readonly FileTab[], yes: () => void): Pick<Dialog, 'el' | 'close'> | null;
  /** Sends the request with what the user was asked about. */
  run(files: readonly FileTab[], asked: Asked): void;
}

/**
 * Asks before the pending changes of these files are lost. What the page knows of them can be
 * behind. So without changes it is sent without a yes, and when the server says `busy`, the user
 * is asked about those that are there now; as often as others come between a question and its yes.
 */
export async function dropChanges(
  session: Session,
  files: readonly FileTab[],
  drop: Drop,
  tries = 0,
): Promise<void> {
  const open = files.filter((file) => session.files.includes(file));
  // Nobody has told their state yet, and a yes to an unknown one is worth nothing.
  for (const file of open) if (file.pending.rev === 0 && hasChanges(file)) await session.changes.list(file);
  if (open.length === 0) return;
  const lost = lostOf(open, drop.loss);
  // Those of the question: what comes while it is open was not asked about, nor were the changes
  // of a file whose save runs and can still fail.
  const revs = new Map(open.filter(hasChanges).map(({ info, pending: { rev } }) => [info.id, rev]));
  const busy = async (refused: readonly FileTab[]) => {
    for (const file of refused) await session.changes.list(file);
    await dropChanges(session, refused, drop, lost ? 0 : tries + 1);
  };
  const dialog = drop.ask(lost, open, () => {
    // Without `busy` the server's own sentence is told, so this comes to an end.
    const isStuck = !lost && tries >= TRIES;
    drop.run(open, { ...(lost && { revs }), ...(!isStuck && { busy: (some) => void busy(some) }) });
  });
  if (!dialog) return;
  // Another tab, or the yes to an earlier question, can close what it is about.
  const stop = session.on('files', () => {
    const isOpen = dialog.el.isConnected;
    if (isOpen && open.some((file) => session.files.includes(file))) return;
    stop();
    if (isOpen) dialog.close();
  });
}

/** The question about pending changes alone. */
export function askToDrop(lost: Lost | null, yes: () => void): Dialog | null {
  if (!lost) {
    yes();
    return null;
  }
  const { title, whole, label } = lost;
  return openDialog({
    title,
    body: h('div.form', {}, ...whole),
    actions: [{ label: common.cancel }, { label, primary: true, run: yes }],
  });
}

/** Reads a file again, also as another kind. */
export function reloadFile(session: Session, file: FileTab, as?: OpenFile['kind']): void {
  void dropChanges(session, [file], {
    loss: 'reload',
    ask: (lost, _, yes) => askToDrop(lost, yes),
    run: (_, asked) => void session.reload(file, as, asked),
  });
}

/** Whether the browser has to ask before the page is left. Once bigjson has stopped they are lost. */
export const wouldLoseChanges = ({ client, files }: Session): boolean =>
  client.state !== 'stopped' && files.some(({ pending: { count } }) => count > 0);
