// What a click of the mouse was: a press and nothing else, the end of a drag, or a click that only
// takes a selection away. The browser tells of all three as `click`.
//
// And a press whose row was drawn anew before the button was let go. Its element has left the page,
// and the browser tells of no click at all. A value that is being typed is taken by such a press, and
// then the rows are drawn. So the click is made here, on the same part of the same line.
import type { LineRef } from './files.ts';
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

export interface PressedRows {
  lineAt(element: Element): LineRef | null;
  elementOf(line: LineRef): HTMLElement | null;
}

/** The button went down on this part of a row. */
interface Pressed {
  readonly line: LineRef;
  /** The way from the row to the element, by the positions among the children. */
  readonly steps: readonly number[];
  readonly act: string | undefined;
  readonly path: string | undefined;
  readonly top: number;
}

const actOf = (element: Element) => element.closest<HTMLElement>('[data-act]')?.dataset.act;
const pathAt = (element: Element) => element.closest<HTMLElement>('[data-path]')?.dataset.path;

export function mountPresses(host: HTMLElement, rows: PressedRows): Presses {
  let pressed: Pressed | null = null;
  /** What the browser has told since the button was let go. */
  let told = { click: false, dblclick: false };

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

  function pressedAt(target: Element): Pressed | null {
    const row = target.closest('.row');
    const line = row && rows.lineAt(row);
    if (!row || !line) return null;
    const steps: number[] = [];
    for (let at = target; at !== row && at.parentElement; at = at.parentElement)
      steps.unshift([...at.parentElement.children].indexOf(at));
    const { top } = row.getBoundingClientRect();
    return { line, steps, act: actOf(target), path: pathAt(target), top };
  }

  /** The same part of the line as it is drawn now. */
  function partNow({ line, steps, act, path }: Pressed): Element | null {
    const row = rows.elementOf(line);
    if (!row || rows.lineAt(row)?.kind !== line.kind) return null;
    let part: Element | undefined = row;
    for (const step of steps) part = part?.children[step];
    if (part && actOf(part) === act && pathAt(part) === path) return part;
    return act === undefined && path === undefined ? row : null;
  }

  host.addEventListener(
    'mousedown',
    ({ target, button }) => {
      pressed = button === 0 ? pressedAt(target as Element) : null;
    },
    true,
  );
  // The user has taken the row away from under the pointer.
  host.addEventListener(
    'wheel',
    () => {
      pressed = null;
    },
    { capture: true, passive: true },
  );
  for (const type of ['click', 'dblclick'] as const) {
    host.addEventListener(
      type,
      ({ target }) => {
        // On what is around the rows when the button was let go over another one: this row has moved.
        const own = pressed && rows.elementOf(pressed.line);
        const isOver = (target as Element).closest('.row') !== null;
        const hasMoved = own && Math.abs(own.getBoundingClientRect().top - (pressed?.top ?? 0)) >= 1;
        told[type] = isOver || !hasMoved;
      },
      true,
    );
  }
  host.addEventListener(
    'mouseup',
    (event) => {
      const own = pressed;
      if (!own || event.button !== 0 || down?.isDrag) return;
      const now = { click: false, dblclick: false };
      told = now;
      // The browser tells of a click in the same turn.
      setTimeout(() => {
        if (pressed !== own) return;
        const { detail, clientX, clientY, altKey, ctrlKey, metaKey, shiftKey } = event;
        const init = { detail, clientX, clientY, altKey, ctrlKey, metaKey, shiftKey };
        const make = (type: 'click' | 'dblclick') => {
          if (now[type]) return;
          // Without its part it is still the next one of a series.
          const part = partNow(own) ?? host;
          part.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, ...init }));
        };
        make('click');
        if (detail === 2) make('dblclick');
        pressed = null;
      });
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
