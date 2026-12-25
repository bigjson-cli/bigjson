// The keyboard shortcuts: the global ones are handled here, all are listed here.
// The keys of the records are handled by the data view.
import { $, h, isMac, keyLabel } from './dom.ts';
import { openDialog } from './layers.ts';
import type { Session } from './session.ts';

const shortcuts = (): [string, [string, string][]][] => [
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
      [isMac ? '⌥ click' : 'Alt click', 'Unfold a record fully'],
    ],
  ],
  [
    'General',
    [
      [keyLabel('O'), 'Open files'],
      [keyLabel('Enter'), 'Export, in the export dialog'],
      ['Shift S', 'All sessions'],
      ['I', 'Indexes of the container on screen'],
      ['?', 'This list'],
      ['Shift click', 'Add a condition with "and"'],
      ['Esc', 'Close a menu, dialog or card'],
      ['↑ ↓ Home End', 'Move in a menu or the file list'],
      ['→ ←', 'Into the card of a field and back'],
    ],
  ],
];

function openHelp(): void {
  openDialog({
    title: 'Keyboard shortcuts',
    cls: 'wide',
    body: h(
      'div.shortcuts',
      {},
      ...shortcuts().map(([title, keys]) =>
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

/** What `help.ts` gets besides `openFiles` and `goTo`, for the keys `Shift S`, `I`, `N` and `T`. */
export interface HelpActions {
  openSessions(): void;
  openIndexes(): void;
  nextStage(): void;
  focusStages(): void;
}

function focusFilter(): void {
  const input = $('query') as HTMLInputElement;
  input.focus();
  input.select();
}

export function mountHelp(session: Session, actions: Actions & HelpActions, signal: AbortSignal): void {
  $('show-help').onclick = openHelp;

  /** What a key does; `null` when it is left to the browser. */
  function actionOf(event: KeyboardEvent): (() => void) | null {
    if (event.metaKey || event.ctrlKey) {
      return !event.altKey && event.key.toLowerCase() === 'o' ? actions.openFiles : null;
    }
    if (event.altKey || isTyping(event.target)) return null;
    if (event.key === '?') return openHelp;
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
