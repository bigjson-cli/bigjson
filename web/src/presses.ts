// What a click of the mouse was: a press and nothing else, the end of a drag, or a click that only
// takes a selection away. The browser tells of all three as `click`.
import { type Selected, selected } from './touch.ts';

/** The pointer has moved so many pixels while the button was down: that is a drag. */
const DRAG = 8;

/**
 * `click`: nothing was selected, and nothing is. `drag`: the pointer was moved, and can have selected
 * text. `deselect`: there was a selection, and the click has ended it.
 */
export type Press = 'click' | 'drag' | 'deselect';

export interface Presses {
  /** To be asked once for each click, and with it the selection that it ends is gone. */
  of(click: MouseEvent): Press;
}

export function mountPresses(host: HTMLElement): Presses {
  /** Where the button went down, and what was selected in here then. */
  let down: { x: number; y: number; selected: Selected; isDrag: boolean } | null = null;

  /** One that is elsewhere on the page has nothing to do with the rows. */
  function selectedHere(): Selected {
    const { anchorNode, focusNode } = getSelection() ?? {};
    const isHere = [anchorNode, focusNode].some((node) => node && host.contains(node));
    return isHere ? selected() : null;
  }

  // Before the browser takes the selection away.
  host.addEventListener(
    'mousedown',
    ({ clientX: x, clientY: y }) => {
      down = { x, y, selected: selectedHere(), isDrag: false };
    },
    true,
  );
  host.addEventListener(
    'mousemove',
    ({ clientX, clientY, buttons }) => {
      if (down && buttons !== 0 && Math.hypot(clientX - down.x, clientY - down.y) >= DRAG) down.isDrag = true;
    },
    true,
  );

  return {
    of() {
      const before = down;
      down = null; // a click of a screen reader comes without a button
      const now = selectedHere();
      // Over the numbers the browser leaves a selection where it was.
      const isNew = now?.some((end, at) => end !== before?.selected?.[at]) ?? false;
      if (isNew || before?.isDrag) return 'drag';
      if (!before?.selected) return 'click';
      if (now) getSelection()?.removeAllRanges();
      return 'deselect';
    },
  };
}
