// The keyboard shortcuts: the global ones are handled here, all are listed here.
// The keys of the records are handled by the data view.
import { $, h, isMac, keyLabel } from './dom.ts';
import type { Editing } from './editing.ts';
import { openDialog } from './layers.ts';
import type { Session } from './session.ts';
import { data } from './text.ts';
import * as helpDialog from './texts/help_dialog.ts';
import * as pending from './texts/pending.ts';

type Group = [string, [string, string][]];

const shortcuts = (isReadOnly: boolean): Group[] => [
  [
    'Filter',
    [
      ['/', 'Focus the filter'],
      ['Enter', 'Apply the filter'],
      ['Tab', 'Accept a completion'],
      ['↓', 'Open completion'],
      ['Ctrl Space', 'Open completion'],
      ['↑ ↓ Enter', 'Move in the completion list, accept'],
      ['Esc', 'Back to the applied filter'],
      ['N', 'Make the filter a stage'],
      [keyLabel('Enter'), 'Apply and make it a stage'],
    ],
  ],
  [
    'Move',
    [
      ['↑ ↓', 'Previous, next line'],
      [data('. ,'), helpDialog.nextValue], // not a text: the name of a key
      ['Space', 'Page down (Shift: up)'],
      ['PgUp PgDn', 'Page up, down'],
      ['Home End', 'First, last record'],
      ['G', 'Go to a record or percentage'],
      ['Backspace', 'Back to the parent list'],
      ['T', 'The tree of stages'],
    ],
  ],
  [
    'Fold',
    [
      ['→ ←', 'Unfold, fold'],
      [data('Shift →'), helpDialog.unfoldRecord], // not a text: the name of a key
      [isMac ? '⌥ click' : 'Alt click', 'Unfold a record fully'],
    ],
  ],
  ...(isReadOnly ? [] : [editing()]),
  [
    'General',
    [
      [keyLabel('O'), 'Open files'],
      [keyLabel('Enter'), 'Export, in the export dialog'],
      ['Shift S', 'All sessions'],
      ['I', 'Indexes of the container on screen'],
      ['?', 'This list'],
      ['Shift click', 'Add a condition with "and"'],
      [data('Shift Enter'), helpDialog.addWithAnd], // not a text: the name of a key
      ['Esc', 'Close a menu, dialog or card'],
      ['↑ ↓ Home End', 'Move in a menu or the file list'],
      ['→ ←', 'Into the card of a field and back'],
    ],
  ],
];

/** With `--read-only` there is none of them. */
const editing = (): Group => [
  helpDialog.edit,
  [
    [data('Enter'), helpDialog.editCurrent], // not a text: the name of a key
    [helpDialog.doubleClick, helpDialog.editValue],
    [data('Enter'), helpDialog.applyValue], // not a text: the name of a key
    [data('Esc'), helpDialog.leaveValue], // not a text: the name of a key
    [keyLabel('Enter'), helpDialog.applyRecord],
    [data('Esc'), helpDialog.leaveRecord], // not a text: the name of a key
    [keyLabel('Z'), pending.undo],
    [keyLabel('Z', true), pending.redo],
    [keyLabel('Y'), pending.redo],
    [keyLabel('S'), pending.save],
  ],
];

function openHelp(isReadOnly: boolean): void {
  openDialog({
    title: 'Keyboard shortcuts',
    cls: 'wide',
    body: h(
      'div.shortcuts',
      {},
      ...shortcuts(isReadOnly).map(([title, keys]) =>
        h(
          'section',
          {},
          h('h3', {}, title),
          ...keys.map(([key, meaning]) => h('div.shortcut', {}, h('span', {}, meaning), h('kbd', {}, key))),
        ),
      ),
    ),
    actions: [{ label: 'Close', primary: true }],
  });
}

const isTyping = (target: EventTarget | null): boolean =>
  target instanceof HTMLElement && (target.matches('input, textarea, select') || target.isContentEditable);

export interface Actions {
  openFiles(): void;
  goTo(): void;
}

/**
 * What `help.ts` gets besides `openFiles` and `goTo`, for the keys `Shift S`, `I`, `N`, `T` and
 * `⌘S`. Undo and redo are asked of the session.
 */
export interface HelpActions {
  openSessions(): void;
  openIndexes(): void;
  nextStage(): void;
  focusStages(): void;
  /** `⌘S` / `Ctrl S`, also while typing and without a file. Never with `--read-only`. */
  save(): void;
  /** `Enter` on the current line stays with the data view, which finds it in the session. */
  editing: Editing;
}

function focusFilter(): void {
  const input = $('query') as HTMLInputElement;
  input.focus();
  input.select();
}

export function mountHelp(session: Session, actions: Actions & HelpActions, signal: AbortSignal): void {
  const showHelp = () => openHelp(session.readOnly);
  $('show-help').onclick = showHelp;

  /** The same for a key with `⌘` or `Ctrl`. */
  function commandOf(event: KeyboardEvent): (() => void) | null {
    if (event.altKey) return null;
    const { shiftKey } = event;
    const key = event.key.toLowerCase();
    if (key === 'o') return actions.openFiles;
    // Otherwise the browser saves the page, also when nothing can be saved here.
    if (key === 's' && !shiftKey) return session.readOnly ? () => {} : actions.save;
    // An input has an undo of its own.
    if (isTyping(event.target) || session.readOnly || !session.active) return null;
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
    if (event.key === '/') return session.active ? focusFilter : null;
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
