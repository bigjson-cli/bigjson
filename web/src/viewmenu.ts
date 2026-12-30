// The menu with the three dots, at the end of the bar: what can be done with the records that
// are listed, how deep they are open, colours and wrap.
import { $, icon } from './dom.ts';
import { h, openPopover, type Popover, say } from './doors.ts';
import { arrowKeys, togglePopover } from './layers.ts';
import type { BulkAction } from './protocol/index.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as bulkEdit from './texts/bulk_edit.ts';
import * as editing from './texts/editing.ts';
import * as layout from './texts/layout.ts';
import * as viewBar from './texts/view_bar.ts';

/** What the menu cannot do by itself. */
export interface MenuActions {
  exportRecords(): void;
  bulkEdit(what: BulkAction['op']): void;
}

const CHANGES: [BulkAction['op'], Text][] = [
  ['set', bulkEdit.setField],
  ['remove', bulkEdit.removeField],
  ['rename', bulkEdit.renameField],
  ['delete', bulkEdit.deleteMatches],
];

const LEVELS: [number, Text][] = [
  // not a text: numbers
  ...[1, 2, 3].map((depth): [number, Text] => [depth, data(String(depth))]),
  [Number.POSITIVE_INFINITY, layout.allLevels],
];

const WIDTH = 252;

export function mountViewMenu(session: Session, actions: MenuActions): void {
  const button = h(
    'button.icon-btn',
    {
      id: 'view-menu',
      type: 'button',
      'aria-haspopup': 'menu',
      'aria-expanded': 'false',
      'aria-label': viewBar.more,
      title: viewBar.more,
    },
    icon('dots'),
  );
  $('search-bar').append(button);

  /** The menu while it is open: it closes itself, and draws what has changed. */
  let menu: { popover: Popover; draw(): void } | null = null;

  function open(): void {
    let popover: Popover | null = null;
    // What an entry opens gives the focus back to the button, also where a click does not focus one.
    button.focus();
    /** Closes the menu first, or it would take the focus from what comes. */
    const leaveFor = (run: () => void) => () => {
      popover?.close();
      run();
    };
    const { el, draw } = buildMenu(session, actions, leaveFor);
    button.setAttribute('aria-expanded', 'true');
    popover = openPopover(button, el, {
      align: 'right',
      width: WIDTH,
      cls: 'has-menu',
      label: viewBar.more,
      onClose: () => {
        menu = null;
        button.setAttribute('aria-expanded', 'false');
      },
    });
    menu = { popover, draw };
  }
  button.onclick = () => togglePopover(button, open);

  session.on('filter count place files changes look', () => {
    if (session.place) menu?.draw();
    else menu?.popover.close();
  });
}

type LeaveFor = (run: () => void) => () => void;

function buildMenu(
  session: Session,
  actions: MenuActions,
  leaveFor: LeaveFor,
): { el: HTMLElement; draw(): void } {
  /**
   * An entry. One that is off can have the focus, or a reader would not hear why it is off:
   * `aria-disabled`, and a click does nothing.
   */
  function entry(role: string, run: () => void): HTMLButtonElement {
    const it: HTMLButtonElement = h('button.item', {
      type: 'button',
      role,
      onclick: () => it.getAttribute('aria-disabled') !== 'true' && run(),
    });
    return it;
  }
  const label = () => h('span.text');
  const turn = (it: Element, isOn: boolean) => {
    if (isOn) it.removeAttribute('aria-disabled');
    else it.setAttribute('aria-disabled', 'true');
  };

  const exportLabel = label();
  const exports = entry('menuitem', leaveFor(actions.exportRecords));
  exports.append(exportLabel);
  const oneFileFirst = h('span.hint', {}, editing.oneFileFirst);

  let areChangesShown = false;
  const bulkLabel = label();
  const reason = h('span.hint');
  const bulk = entry('menuitem', () => {
    areChangesShown = !areChangesShown;
    draw();
  });
  bulk.append(bulkLabel, reason, icon('chevron'));
  const changes = h('div.menu-inside', { role: 'group', 'aria-label': viewBar.bulkEdit });
  for (const [op, text] of CHANGES) {
    const change = entry(
      'menuitem',
      leaveFor(() => actions.bulkEdit(op)),
    );
    change.append(h('span.text', {}, text));
    if (op === 'delete') change.classList.add('danger');
    changes.append(change);
  }

  const levels = LEVELS.map(([depth, text]) => {
    const level = h(
      'button',
      { type: 'button', role: 'menuitemradio', onclick: () => session.foldAll(true, depth) },
      text,
    );
    return { depth, level };
  });
  const collapse = entry('menuitem', () => session.foldAll(false));
  collapse.append(h('span.text', {}, viewBar.collapseAll));

  const looks = (
    [
      ['colours', layout.colours],
      ['wrap', viewBar.wrapLines],
    ] as const
  ).map(([name, text]) => {
    const it = entry('menuitemcheckbox', () => session.toggleLook(name));
    it.append(h('span.text', {}, text), icon('check'));
    return { name, it };
  });

  function draw(): void {
    const { place, canEdit, canEditBulk, look } = session;
    const isNarrowed = Boolean(place?.filter);
    const count = place?.count ?? null;
    const found = count?.matched ?? 0;
    // A number that still climbs is none that an entry could promise.
    const isWhole = count?.done && !count.cancelled;

    // A filter that matches nothing has nothing to write; all records of a list always have.
    // One export writes one file: of several in view it would be that of the first row, unsaid.
    const isSeveral = session.isOneOfSeveral;
    turn(exports, Boolean(!isSeveral && place?.windows && (!isNarrowed || found > 0)));
    const hasNumber = !isSeveral && isNarrowed && isWhole && found > 0;
    say(exportLabel, hasNumber ? viewBar.exportRecords(found) : viewBar.exportDialog);
    if (isSeveral) exports.append(oneFileFirst);
    else oneFileFirst.remove();

    const isSaving = Boolean(place && place.file.pending.saving !== null);
    const canChange = Boolean(canEditBulk && place?.windows && isNarrowed && found > 0 && !isSaving);
    if (!canChange) areChangesShown = false;
    bulk.hidden = !canEdit;
    turn(bulk, canChange);
    say(bulkLabel, canChange && isWhole ? viewBar.bulkEditRecords(found) : viewBar.bulkEdit);
    say(reason, reasonNow());
    bulk.setAttribute('aria-expanded', String(areChangesShown));
    const hadFocus = changes.contains(document.activeElement);
    changes.hidden = !areChangesShown;
    if (hadFocus && changes.hidden) bulk.focus();

    const folds = session.placesInView.map((one) => one.folds);
    for (const { depth, level } of levels) {
      const isPressed = folds.length > 0 && folds.every((one) => one.expanded && one.depth === depth);
      level.setAttribute('aria-checked', String(isPressed));
    }
    turn(
      collapse,
      folds.some((one) => one.isAnyOpen),
    );
    for (const { name, it } of looks) it.setAttribute('aria-checked', String(look[name]));
  }

  /** Why nothing can be changed. Not said where the reason is on the screen: nothing matches, or it is saved. */
  function reasonNow(): Text | '' {
    const { place, isOneOfSeveral } = session;
    if (isOneOfSeveral) return editing.oneFileFirst;
    if (!place?.filter) return viewBar.narrowFirst;
    const isCounting = !place.isBroken && !place.count?.done && !place.count?.cancelled;
    return isCounting && !place.count?.matched ? viewBar.stillCounting : '';
  }

  const el = h(
    'div.menu.view-menu',
    { role: 'menu', 'aria-label': viewBar.more },
    exports,
    bulk,
    changes,
    h('hr'),
    h(
      'div.levels',
      { role: 'group', 'aria-label': viewBar.expandLevels },
      h('span', { 'aria-hidden': 'true' }, viewBar.expandLevels),
      h('span.seg', { role: 'none' }, ...levels.map(({ level }) => level)),
    ),
    collapse,
    h('hr'),
    ...looks.map(({ it }) => it),
  );
  // An entry that is not shown is no step for the arrows.
  // not a text: a selector of elements
  arrowKeys(el, '.view-menu > button:not([hidden]), .view-menu > div:not([hidden]) button');
  // Tab closes the menu and goes on from its button, so the key is not stopped.
  el.addEventListener('keydown', (event) => {
    if (event.key === 'Tab') leaveFor(() => {})();
  });
  draw();
  return { el, draw };
}
