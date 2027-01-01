// A finger on the records. There is no element that the browser could scroll (see scroller.ts),
// so a swipe is told to the scroller in pixels, as the wheel is, and what a phone does with a
// finger that leaves fast is done here.
//
// data.css leaves the rest to the browser: zooming with two fingers and everything sideways. When
// it takes a finger for that, or for a selection, it says so with `pointercancel`.

/** A finger that has moved so many pixels swipes. Less is a tap, or the start of a long press. */
const SWIPE = 8;
/** Milliseconds before a finger leaves in which its speed is taken. */
const SPEED_TIME = 100;
/** Pixels in a millisecond below which the rows stay where the finger has left them. */
const SLOWEST = 0.1;
/** Milliseconds in which the speed falls to a third, or more exactly by the factor e. */
const FADING = 325;
/** Milliseconds within which the click of a finger comes after it has left. */
const CLICK_TIME = 500;

/** Pixels in a millisecond that nobody sees: half a pixel in a frame. */
const UNSEEN = 0.03;
/** Milliseconds for which rows that go on may stand still, because the next ones are not read yet. */
const PATIENCE = 150;
/** Milliseconds that count for one frame at most: after a pause of the page the rows take no leap. */
const FRAME_MAX = 50;

/** A row as it was drawn, and where. */
interface Drawn {
  id: string;
  line: { key: string };
  y: number;
}

export interface TouchEvents {
  moveBy(pixels: number): void;
  /** What the rows were moved by, and could not follow yet, is given up. */
  stop(): void;
  /** The rows on the screen. */
  rows(): readonly Drawn[];
}

/** Whether what is drawn now stands where it stood before, or less than `slack` pixels beside it. */
function isStill(before: readonly Drawn[], now: readonly Drawn[], slack: number): boolean {
  const row = now[now.length >> 1];
  const same = before.find(({ id, line }) => id === row?.id && line.key === row.line.key);
  return row === undefined || (same !== undefined && Math.abs(same.y - row.y) < slack);
}

/** The ends of a selection. `null`: no text is selected. */
export type Selected = readonly unknown[] | null;

export function selected(): Selected {
  const now = getSelection();
  if (!now || now.isCollapsed) return null;
  return [now.anchorNode, now.anchorOffset, now.focusNode, now.focusOffset];
}

interface Finger {
  id: number;
  x: number;
  y: number;
  isSwipe: boolean;
  /** It goes up or down, and not sideways. */
  isUpright: boolean;
  /** What was selected when it came. */
  selected: Selected;
  /** Where it was in the last moments. */
  recent: { y: number; at: number }[];
}

export class Touch {
  readonly #host: HTMLElement;
  readonly #on: TouchEvents;
  #finger: Finger | null = null;
  /** The movement that goes on without a finger. Another one, or `null`, ends it. */
  #glide: object | null = null;
  /** The rows really move with it. They do not at an end of the list, or where records are missing. */
  #isMoving = false;
  /** This finger has moved the rows, has stopped them, or is one of two: it clicks on nothing. */
  #isNoTap = false;
  /** When it has left. */
  #leftAt = 0;

  constructor(host: HTMLElement, on: TouchEvents) {
    this.#host = host;
    this.#on = on;
    // Whatever the user does, anywhere on the page, is meant for the rows that are seen now. This
    // comes before the listener of the records.
    const options = { capture: true, passive: true };
    document.addEventListener(
      'pointerdown',
      ({ pointerType, isPrimary }) => {
        this.#isNoTap = pointerType === 'touch' && ((this.#glide !== null && this.#isMoving) || !isPrimary);
        this.#halt();
      },
      options,
    );
    for (const type of ['keydown', 'wheel']) document.addEventListener(type, () => this.#halt(), options);
    host.addEventListener('pointerdown', (event) => this.#press(event));
    host.addEventListener('pointermove', (event) => this.#move(event));
    host.addEventListener('pointerup', (event) => this.#leave(event));
    host.addEventListener('pointercancel', () => this.#drop());
    // `touch-action` keeps Chromium from scrolling, but not from waiting for a scrolling of its own to
    // run out: for two seconds after a fast swipe a tap would be no click.
    const own = (event: Event) => {
      if (this.#finger?.isUpright) event.preventDefault();
    };
    host.addEventListener('touchmove', own, { passive: false });
    host.addEventListener('contextmenu', () => this.#drop());
    host.addEventListener('click', (event) => this.#click(event), true);
  }

  /** The rows do not go on by themselves any more: others are shown. */
  stop(): void {
    this.#glide = null;
  }

  #halt(): void {
    if (!this.#glide) return;
    this.#glide = null;
    this.#on.stop();
  }

  #press(event: PointerEvent): void {
    // Of two fingers the second one is not `isPrimary`, and neither moves the rows from then on.
    const target = event.target as Element;
    // not a text: a selector of elements
    const isOurs = event.isPrimary && !target.closest('textarea, .popover, .track');
    const { pointerId: id, clientX: x, clientY: y, timeStamp: at } = event;
    this.#drop();
    if (event.pointerType !== 'touch' || !isOurs) return;
    this.#on.stop(); // the rows under a finger do not run away when others are read
    this.#finger = {
      id,
      x,
      y,
      isSwipe: false,
      isUpright: false,
      selected: selected(),
      recent: [{ y, at }],
    };
  }

  #move({ pointerId, clientX: x, clientY: y, timeStamp: at }: PointerEvent): void {
    const finger = this.#finger;
    if (!finger || finger.id !== pointerId) return;
    if (!finger.isSwipe) {
      if (Math.hypot(x - finger.x, y - finger.y) < SWIPE) return;
      // A long press has selected text, or the finger moves an end of it. The event that tells of
      // this can come after the finger has moved.
      if (selected()?.some((end, i) => end !== finger.selected?.[i])) {
        this.#drop();
        return;
      }
      finger.isSwipe = true;
      finger.isUpright = Math.abs(y - finger.y) > Math.abs(x - finger.x);
      this.#isNoTap = true;
      // The row under the finger can leave the screen. Not before: a tap clicks on what has the finger.
      this.#host.setPointerCapture(pointerId);
    }
    const before = finger.recent.at(-1)?.y ?? y;
    finger.recent = finger.recent.filter((place) => at - place.at <= SPEED_TIME);
    finger.recent.push({ y, at });
    this.#on.moveBy(before - y);
  }

  #leave({ pointerId, timeStamp: at }: PointerEvent): void {
    this.#leftAt = at;
    const finger = this.#finger;
    if (!finger || finger.id !== pointerId) return;
    this.#finger = null;
    const recent = finger.recent.filter((place) => at - place.at <= SPEED_TIME);
    const [first, last] = [recent[0], recent.at(-1)];
    if (!finger.isSwipe || !first || !last || at <= first.at) return;
    const speed = (first.y - last.y) / (at - first.at);
    // not a text: a media query
    if (Math.abs(speed) < SLOWEST || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    this.#goOn(speed);
  }

  /** The finger does something else, or the browser has taken it. */
  #drop(): void {
    this.#finger = null;
  }

  #goOn(speed: number): void {
    const glide = {};
    this.#glide = glide;
    this.#isMoving = true;
    let last = performance.now();
    let [time, movedAt] = [0, 0];
    let rows: readonly Drawn[] = [];
    const way = speed * FADING;
    let done = 0;
    const step = () => {
      if (this.#glide !== glide) return;
      const now = performance.now();
      const frame = Math.min(FRAME_MAX, now - last);
      last = now;
      time += frame;
      const before = rows;
      rows = this.#on.rows();
      this.#isMoving = !isStill(before, rows, UNSEEN * frame);
      if (this.#isMoving) movedAt = time;
      // It has run out, or has met an end or records that cannot be read. What is left of the way must not come later.
      if (time - movedAt > PATIENCE) {
        this.#halt();
        return;
      }
      const reached = way * (1 - Math.exp(-time / FADING));
      this.#on.moveBy(reached - done);
      done = reached;
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  #click(event: MouseEvent): void {
    // A click by a key has no `detail`, and one of a screen reader can come without any finger.
    if (!this.#isNoTap || event.detail === 0 || event.timeStamp - this.#leftAt > CLICK_TIME) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }
}
