// The keyboard shortcuts: the global ones are handled here, all are listed here.
// The keys of the records are handled by the data view.
import { $, isMac, keyLabel } from './dom.ts';
import { h, openDialog } from './doors.ts';
import type { Editing } from './editing.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as helpDialog from './texts/help_dialog.ts';
import * as pending from './texts/pending.ts';

type Group = [Text, [Text, Text][]];

const shortcuts = (canEdit: boolean): Group[] => [
  [
    helpDialog.groupFilter,
    [
      [data('/'), helpDialog.goToSearch], // not a text: the name of a key
      [data('Enter'), helpDialog.searchToRecords], // not a text: the name of a key
      [data('F'), helpDialog.openFilter], // not a text: the name of a key
      [data(keyLabel('Enter')), helpDialog.applyFilter], // not a text: the name of a key
      [data('Tab'), helpDialog.acceptCompletion], // not a text: the name of a key
      [data('↓'), helpDialog.openCompletion], // not a text: the name of a key
      [data('Ctrl Space'), helpDialog.openCompletion], // not a text: the name of a key
      [data('↑ ↓ Enter'), helpDialog.moveInCompletions], // not a text: the names of keys
      [data('N'), helpDialog.makeStage], // not a text: the name of a key
    ],
  ],
  [
    helpDialog.groupMove,
    [
      [data('↑ ↓'), helpDialog.previousNextLine], // not a text: the names of keys
      [data('. ,'), helpDialog.nextValue], // not a text: the name of a key
      [data('Space'), helpDialog.pageDown], // not a text: the name of a key
      [data('PgUp PgDn'), helpDialog.pageUpDown], // not a text: the names of keys
      [data('Home End'), helpDialog.firstLast], // not a text: the names of keys
      [data('G'), helpDialog.goTo], // not a text: the name of a key
      [data('Backspace'), helpDialog.backToParent], // not a text: the name of a key
      [data('T'), helpDialog.treeOfStages], // not a text: the name of a key
    ],
  ],
  [
    helpDialog.groupFold,
    [
      [data('→ ←'), helpDialog.unfoldFold], // not a text: the names of keys
      [data('Shift →'), helpDialog.unfoldRecord], // not a text: the name of a key
      [isMac ? helpDialog.optionClick : helpDialog.altClick, helpDialog.unfoldRecord],
    ],
  ],
  ...(canEdit ? [editing()] : []),
  [
    helpDialog.groupGeneral,
    [
      [data(keyLabel('O')), helpDialog.openFiles], // not a text: the name of a key
      [data(keyLabel('Enter')), helpDialog.exportKeys], // not a text: the name of a key
      [data('Shift S'), helpDialog.allSessions], // not a text: the name of a key
      [data('I'), helpDialog.indexes], // not a text: the name of a key
      [data('?'), helpDialog.thisList], // not a text: the name of a key
      [helpDialog.shiftClick, helpDialog.addConditionWithAnd],
      [data('Shift Enter'), helpDialog.addWithAnd], // not a text: the name of a key
      [data('Esc'), helpDialog.closeMenu], // not a text: the name of a key
      [data('↑ ↓ Home End'), helpDialog.moveInMenu], // not a text: the names of keys
      [data('→ ←'), helpDialog.intoCard], // not a text: the names of keys
    ],
  ],
];

/** Only where the page offers editing. */
const editing = (): Group => [
  helpDialog.edit,
  [
    [data('Enter'), helpDialog.editCurrent], // not a text: the name of a key
    [helpDialog.doubleClick, helpDialog.editValue],
    [data('Enter'), helpDialog.applyValue], // not a text: the name of a key
    [data('Esc'), helpDialog.leaveValue], // not a text: the name of a key
    [data(keyLabel('Enter')), helpDialog.applyRecord], // not a text: the name of a key
    [data('Esc'), helpDialog.leaveRecord], // not a text: the name of a key
    [data(keyLabel('Z')), pending.undo], // not a text: the name of a key
    [data(keyLabel('Z', true)), pending.redo], // not a text: the name of a key
    [data(keyLabel('Y')), pending.redo], // not a text: the name of a key
    [data(keyLabel('S')), pending.save], // not a text: the name of a key
  ],
];

function openHelp(canEdit: boolean): void {
  openDialog({
    title: helpDialog.title,
    cls: 'wide',
    body: h(
      'div.shortcuts',
      {},
      ...shortcuts(canEdit).map(([title, keys]) =>
        h(
          'section',
          {},
          h('h3', {}, title),
          ...keys.map(([key, meaning]) => h('div.shortcut', {}, h('span', {}, meaning), h('kbd', {}, key))),
        ),
      ),
      h('p', {}, helpDialog.queryFilterAlone),
      h('p', {}, helpDialog.queryFilterName),
      h('p', {}, helpDialog.queryFunctions),
      h('p', {}, helpDialog.queryItemItself),
    ),
    actions: [{ label: common.close, primary: true }],
  });
}

const isTyping = (target: EventTarget | null): boolean =>
  // not a text: a selector of elements
  target instanceof HTMLElement && (target.matches('input, textarea, select') || target.isContentEditable);

export interface Actions {
  openFiles(): void;
  goTo(): void;
}

/**
 * What `help.ts` gets besides `openFiles` and `goTo`, for the keys `F`, `Shift S`, `I`, `N`, `T` and
 * `⌘S`. Undo and redo are asked of the session.
 */
export interface HelpActions {
  openFilter(): void;
  openSessions(): void;
  openIndexes(): void;
  nextStage(): void;
  focusStages(): void;
  /** `⌘S` / `Ctrl S`, also while typing and without a file. Never where the page offers no editing. */
  save(): void;
  /** `Enter` on the current line stays with the data view, which finds it in the session. */
  editing: Editing;
}

function focusSearch(): void {
  const input = $('search') as HTMLInputElement;
  input.focus();
  input.select();
}

export function mountHelp(session: Session, actions: Actions & HelpActions, signal: AbortSignal): void {
  const showHelp = () => openHelp(session.canEdit);
  $('show-help').onclick = showHelp;

  /** The same for a key with `⌘` or `Ctrl`. */
  function commandOf(event: KeyboardEvent): (() => void) | null {
    if (event.altKey) return null;
    const { shiftKey } = event;
    const key = event.key.toLowerCase();
    if (key === 'o') return actions.openFiles;
    // Otherwise the browser saves the page, also when nothing can be saved here.
    if (key === 's' && !shiftKey) return session.canEdit ? actions.save : () => {};
    // An input has an undo of its own.
    if (isTyping(event.target) || !session.active) return null;
    // Without editing they do nothing: the browser would take back what was typed into a field before.
    if (!session.canEdit) return key === 'z' || (key === 'y' && !shiftKey) ? () => {} : null;
    if (key === 'z') return () => void (shiftKey ? session.changes.redo() : session.changes.undo());
    return key === 'y' && !shiftKey ? () => void session.changes.redo() : null;
  }

  /** What a key does; `null` when it is left to the browser. */
  function actionOf(event: KeyboardEvent): (() => void) | null {
    if (event.metaKey || event.ctrlKey) return commandOf(event);
    if (event.altKey || isTyping(event.target)) return null;
    if (event.key === '?') return showHelp;
    // With Caps Lock, `Shift S` gives a small letter.
    if (event.key.toLowerCase() === 's' && event.shiftKey) return actions.openSessions;
    if (event.key === 'i' || event.key === 'I') return session.active ? actions.openIndexes : null;
    if (event.key === '/') return session.active ? focusSearch : null;
    if (event.key === 'f' || event.key === 'F') return session.active ? actions.openFilter : null;
    if (event.key === 'g' || event.key === 'G') return session.active ? actions.goTo : null;
    if (event.key === 'n' || event.key === 'N') return session.active ? actions.nextStage : null;
    if (event.key === 't' || event.key === 'T') {
      return session.place?.stages.length ? actions.focusStages : null;
    }
    const isZoomed = (session.place?.path.length ?? 0) > 0;
    return event.key === 'Backspace' && isZoomed ? () => session.up() : null;
  }

  document.addEventListener(
    'keydown',
    (event) => {
      // With a modal dialog open, the keys are those of the dialog and of the browser.
      if (event.defaultPrevented || document.querySelector('dialog[open]')) return;
      const run = actionOf(event);
      if (!run) return;
      event.preventDefault();
      run();
    },
    { signal },
  );
}
