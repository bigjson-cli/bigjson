// The one drawer at the right, for several panels: one of them has it at a time.
import { $ } from './dom.ts';
import { sayAs } from './doors.ts';
import type { Text } from './text.ts';

/** A panel that shows itself in the drawer. */
export interface DrawerPanel {
  /** The label of the drawer. */
  readonly label: Text;
  /** Fills the drawer and puts the focus into it. Called each time the panel gets the drawer. */
  show(): void;
  /** Another panel gets the drawer, or it closes. What was opened from the panel closes here. */
  leave(): void;
}

export interface Drawers {
  /** Gives the drawer to a panel, or closes it when this one has it. */
  toggle(panel: DrawerPanel): void;
  /** Nothing is shown anew for a panel that has the drawer already. */
  open(panel: DrawerPanel): void;
  /** Only when this panel has the drawer. The focus goes back to where it was before. */
  close(panel: DrawerPanel): void;
  isOpen(panel: DrawerPanel): boolean;
}

/** Where the drawer overlays the data, the sidebar would lie over it. */
const NARROW = '(max-width: 900px)'; // not a text: a media query

/** Of a page. `Esc` in the drawer closes it, unless its panel has used the key itself. */
export function makeDrawers(): Drawers {
  let shown: DrawerPanel | null = null;
  /** What had the focus when a panel was opened from outside of the drawer. */
  let before: HTMLElement | null = null;
  const element = $('drawer');

  function makeRoom(): void {
    const hasSidebar = !$('main').classList.contains('no-side');
    if (hasSidebar && matchMedia(NARROW).matches) $('toggle-side').click();
  }

  const drawers: Drawers = {
    isOpen: (panel) => shown === panel,
    open(panel) {
      if (shown === panel) {
        makeRoom();
        return;
      }
      // Neither the page itself nor what stands in the drawer is a place to go back to: then the
      // one of before stays.
      const focused = document.activeElement as HTMLElement | null;
      if (focused !== document.body && !element.contains(focused)) before = focused;
      // First: a panel that closes itself in `leave` is told only once.
      const last = shown;
      shown = panel;
      last?.leave();
      // `leave` can have given the drawer to another one.
      if (shown !== panel) return;
      sayAs(element, 'aria-label', panel.label);
      element.hidden = false;
      makeRoom();
      panel.show();
    },
    close(panel) {
      if (shown !== panel) return;
      const hadFocus = element.contains(document.activeElement);
      shown = null;
      panel.leave();
      // As above.
      if (shown) return;
      element.hidden = true;
      const back = before;
      before = null;
      if (!hadFocus) return;
      const isThere = back?.isConnected && !back.closest('[hidden]');
      (isThere ? back : $('viewport'))?.focus();
    },
    toggle(panel) {
      if (shown === panel) drawers.close(panel);
      else drawers.open(panel);
    },
  };

  element.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || event.defaultPrevented || !shown) return;
    event.preventDefault();
    drawers.close(shown);
  });
  return drawers;
}
