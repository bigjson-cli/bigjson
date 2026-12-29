// The scrollbar. It speaks in fractions of the container (0 to 1) and knows
// nothing about records; the data view decides what a fraction means. Behind the
// thumb it marks the parts in which the filter has found something.
import { h, say } from './doors.ts';
import type { Text } from './text.ts';

const MIN_THUMB = 28; // pixels
const MARK_WIDTH = 3; // pixels, as in data.css
/** The opacity of the part with the most matches … */
const STRONGEST_MARK = 0.55;
/** … and of one with hardly any: a single match must be seen. */
const FAINTEST_MARK = 0.12;

export interface ScrollbarEvents {
  /** The thumb was dragged to this fraction. */
  seek(fraction: number): void;
  /** The track was pressed above (-1) or below (1) the thumb. */
  page(dir: 1 | -1): void;
  release(): void;
  /** What stands beside the thumb while it is dragged. */
  tip(fraction: number): Text;
}

export class Scrollbar {
  readonly #track: HTMLElement;
  /** Not one element for each mark: the thumb moves over them with every frame. */
  readonly #marks = h('canvas', { hidden: true, 'aria-hidden': 'true' });
  readonly #thumb = h('div.thumb');
  readonly #tip = h('div.thumb-tip', { hidden: true });
  readonly #on: ScrollbarEvents;
  #fraction = 0;
  #thumbHeight = MIN_THUMB;
  #ticks: readonly number[] | null = null;
  /** The height for which the marks were painted. */
  #marksHeight = 0;
  /** From the top of the thumb to the pointer, while it is dragged. */
  #grip: number | null = null;

  constructor(track: HTMLElement, on: ScrollbarEvents) {
    this.#track = track;
    this.#on = on;
    // It has no name and takes no key: the keys of the records and "Go to" lead to every place.
    track.setAttribute('aria-hidden', 'true');
    track.append(this.#marks, this.#thumb, this.#tip);
    track.addEventListener('pointerdown', (event) => this.#press(event));
    track.addEventListener('pointermove', (event) => this.#move(event));
    track.addEventListener('pointerup', () => this.#release());
    track.addEventListener('pointercancel', () => this.#release());
  }

  /**
   * @param share     the part of the container that is on screen
   * @param isHidden  everything is on screen
   */
  update(fraction: number, share: number, isHidden: boolean): void {
    this.#track.classList.toggle('off', isHidden);
    const height = this.#track.clientHeight;
    this.#thumbHeight = Math.min(height, Math.max(MIN_THUMB, height * share));
    // A dragged thumb belongs to the pointer, not to the record that was found.
    if (this.#grip === null) this.#fraction = Math.min(1, Math.max(0, fraction));
    this.#paint();
    if (height !== this.#marksHeight) this.drawTicks();
  }

  /** The number of matches in each of the equal parts of the container; `null` without a filter. */
  setTicks(ticks: readonly number[] | null): void {
    if (ticks === this.#ticks) return;
    this.#ticks = ticks;
    this.drawTicks();
  }

  /** Paints the marks. To be called again when the theme has changed. */
  drawTicks(): void {
    const canvas = this.#marks;
    const ticks = this.#ticks;
    canvas.hidden = ticks === null;
    const height = this.#track.clientHeight;
    this.#marksHeight = height;
    if (!ticks || height === 0) return;
    const ratio = window.devicePixelRatio || 1;
    canvas.width = Math.round(MARK_WIDTH * ratio);
    canvas.height = Math.round(height * ratio);
    canvas.style.height = `${height}px`;
    const pen = canvas.getContext('2d');
    if (!pen) return;
    pen.clearRect(0, 0, canvas.width, canvas.height);
    pen.fillStyle = getComputedStyle(canvas).color;
    const most = ticks.reduce((a, b) => Math.max(a, b), 0);
    marksOf(ticks, canvas.height).forEach((count, y) => {
      if (count === 0) return;
      // A share of the fullest part, so that an even spread is a calm band.
      pen.globalAlpha = Math.max(FAINTEST_MARK, (STRONGEST_MARK * count) / most);
      pen.fillRect(0, y, canvas.width, 1);
    });
  }

  /** The pixels that the thumb can move. */
  get #room(): number {
    return Math.max(0, this.#track.clientHeight - this.#thumbHeight);
  }

  #paint(): void {
    const top = this.#fraction * this.#room;
    this.#thumb.style.height = `${this.#thumbHeight}px`;
    this.#thumb.style.transform = `translateY(${top}px)`;
    if (this.#grip === null) return;
    say(this.#tip, this.#on.tip(this.#fraction));
    this.#tip.style.top = `${top + this.#thumbHeight / 2}px`;
  }

  #press(event: PointerEvent): void {
    if (event.button !== 0 || this.#track.classList.contains('off')) return;
    event.preventDefault(); // no text is selected
    const y = event.clientY - this.#track.getBoundingClientRect().top;
    const top = this.#fraction * this.#room;
    if (y < top || y > top + this.#thumbHeight) {
      this.#on.page(y < top ? -1 : 1);
      return;
    }
    this.#track.setPointerCapture(event.pointerId);
    this.#grip = y - top;
    this.#tip.hidden = false;
    this.#track.classList.add('dragging');
    this.#paint();
  }

  #move(event: PointerEvent): void {
    if (this.#grip === null) return;
    const y = event.clientY - this.#track.getBoundingClientRect().top;
    this.#fraction = Math.min(1, Math.max(0, (y - this.#grip) / Math.max(1, this.#room)));
    this.#paint();
    this.#on.seek(this.#fraction);
  }

  #release(): void {
    if (this.#grip === null) return;
    this.#grip = null;
    this.#tip.hidden = true;
    this.#track.classList.remove('dragging');
    this.#on.release();
  }
}

/** The matches for each row of pixels. Where parts share a row, the fullest one counts. */
function marksOf(ticks: readonly number[], height: number): number[] {
  const rows = new Array<number>(height).fill(0);
  ticks.forEach((count, part) => {
    if (count === 0) return;
    const from = Math.floor((part / ticks.length) * height);
    const to = Math.max(from + 1, Math.floor(((part + 1) / ticks.length) * height));
    for (let y = from; y < to; y++) rows[y] = Math.max(rows[y] ?? 0, count);
  });
  return rows;
}
