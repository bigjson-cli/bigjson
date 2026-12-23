// The keyboard shortcuts: the global ones are handled here, all are listed here.
import { $, h, isMac, keyLabel } from './dom.js';
import { openDialog } from './layers.js';

const SHORTCUTS = [
  ['Filter', [['/', 'Focus the filter'], ['Enter', 'Apply the filter'], ['Tab', 'Accept a completion'], ['↓', 'Open completion'], ['Esc', 'Back to the applied filter']]],
  ['Move', [['↑ ↓', 'Previous, next line'], ['Space', 'Page down (Shift: up)'], ['PgUp PgDn', 'Page up, down'], ['Home End', 'First, last record'], ['G', 'Go to a record or percentage'], ['Backspace', 'Back to the parent list']]],
  ['Fold', [['→ ←', 'Unfold, fold'], [isMac ? '⌥ click' : 'Alt click', 'Unfold a record fully']]],
  ['Edit', [['Enter', 'Edit the current value'], ['Double-click', 'Edit a value'], [keyLabel('Z'), 'Undo'], [keyLabel('Z', true), 'Redo'], [keyLabel('S'), 'Save']]],
  ['General', [[keyLabel('O'), 'Open files'], ['?', 'This list'], ['Shift click', 'Add a condition with "and"']]],
];

function openHelp() {
  openDialog({
    title: 'Keyboard shortcuts', cls: 'wide',
    body: h('div.shortcuts', {}, ...SHORTCUTS.map(([title, keys]) => h('section', {}, h('h3', {}, title),
      ...keys.map(([key, meaning]) => h('div.shortcut', {}, h('span', {}, meaning), h('kbd', {}, key)))))),
    actions: [{ label: 'Close', primary: true }],
  });
}

const isTyping = (el) => el instanceof Element && (el.matches('input, textarea, select') || el.isContentEditable);

/** @param actions  { focusFilter, goTo, open, save, undo, redo, up } */
export function setupShortcuts(actions) {
  $('show-help').onclick = openHelp;
  document.addEventListener('keydown', (event) => {
    if (document.querySelector('dialog[open]')) return;
    const typing = isTyping(event.target);
    const run = event.metaKey || event.ctrlKey ? commandKey(event, typing) : !typing && !event.altKey && PLAIN[event.key];
    if (!run) return;
    event.preventDefault();
    run();
  });

  const PLAIN = { '/': actions.focusFilter, '?': openHelp, g: actions.goTo, G: actions.goTo, Backspace: actions.up };

  function commandKey(event, typing) {
    const key = event.key.toLowerCase();
    if (key === 'o') return actions.open;
    if (key === 's') return actions.save;
    if (typing) return null; // inputs have their own undo
    if (key === 'z') return event.shiftKey ? actions.redo : actions.undo;
    return key === 'y' ? actions.redo : null;
  }
}
