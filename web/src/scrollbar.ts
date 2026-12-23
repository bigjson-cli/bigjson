// The scrollbar. It speaks in fractions of the container (0 to 1) and knows
// nothing about records; the data view decides what a fraction means.
import { h } from './dom.ts';

const MIN_THUMB = 28; // pixels

export interface ScrollbarEvents {
  /** The thumb was dragged to this fraction. */
  seek(fraction: number): void;
  /** The track was pressed above (-1) or below (1) the thumb. */
  page(dir: 1 | -1): void;
  release(): void;
  /** What stands beside the thumb while it is dragged. */
  tip(fraction: number): string;
}

export class Scrollbar {
  readonly #track: HTMLElement;
  readonly #thumb = h('div.thumb');
  readonly #tip = h('div.thumb-tip', { hidden: true });
  readonly #on: ScrollbarEvents;
  #fraction = 0;
  #thumbHeight = MIN_THUMB;
  /** From the top of the thumb to the pointer, while it is dragged. */
  #grip: number | null = null;

  constructor(track: HTMLElement, on: ScrollbarEvents) {
    this.#track = track;
    this.#on = on;
    track.append(this.#thumb, this.#tip);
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
    this.#tip.textContent = this.#on.tip(this.#fraction);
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
