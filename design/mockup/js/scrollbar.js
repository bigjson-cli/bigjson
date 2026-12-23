// The custom scrollbar. It speaks in fractions of the file (0 to 1) and knows
// nothing about records; the scroller decides what a fraction means.

const MIN_THUMB = 28;
const TICK_WIDTH = 3; // px, as in app.css
const STRONGEST_TICK = 0.55; // opacity where matches are densest
const FAINTEST_TICK = 0.12; // a single hit must stay visible

export class Scrollbar {
  /**
   * @param track    the element to live in
   * @param handlers { onSeek(fraction), onPage(direction), onRelease(), label(fraction) }
   */
  constructor(track, handlers) {
    this.track = track;
    this.handlers = handlers;
    this.fraction = 0;
    this.thumbHeight = MIN_THUMB;
    this.drag = null; // distance from the thumb's top to the pointer while dragging
    this.canvas = track.appendChild(document.createElement('canvas'));
    this.density = null;
    this.thumb = track.appendChild(document.createElement('div'));
    this.thumb.className = 'thumb';
    this.tip = track.appendChild(document.createElement('div'));
    this.tip.className = 'thumb-tip';
    this.tip.hidden = true;
    track.addEventListener('pointerdown', (event) => this.#down(event));
    track.addEventListener('pointermove', (event) => this.#move(event));
    track.addEventListener('pointerup', () => this.#up());
    track.addEventListener('pointercancel', () => this.#up());
  }

  /** @param share  part of the file on screen, which sets the thumb's height */
  update(fraction, share, hidden) {
    this.track.classList.toggle('off', hidden);
    const height = this.track.clientHeight;
    this.thumbHeight = Math.min(height, Math.max(MIN_THUMB, height * share));
    // While dragging the thumb belongs to the pointer, not to the record found.
    if (this.drag === null) this.fraction = Math.min(1, Math.max(0, fraction));
    this.#paint();
  }

  /** Draws where matches are: a number of hits for each equal part of the file, or null. */
  setDensity(density) {
    this.density = density;
    this.drawDensity();
  }

  drawDensity() {
    const { canvas, density, track } = this;
    canvas.hidden = !density;
    if (!density) return;
    const height = track.clientHeight;
    const context = canvas.getContext('2d');
    canvas.width = TICK_WIDTH;
    canvas.height = height;
    context.fillStyle = getComputedStyle(track).getPropertyValue('--accent');
    const most = Math.max(...density);
    density.forEach((hits, i) => {
      if (!hits) return;
      // A share of the fullest part, so an even spread is a calm band.
      context.globalAlpha = Math.max(FAINTEST_TICK, STRONGEST_TICK * (hits / most));
      const y = Math.floor((i / density.length) * height);
      context.fillRect(0, y, TICK_WIDTH, Math.max(1, Math.ceil(height / density.length)));
    });
  }

  #paint() {
    const top = this.fraction * (this.track.clientHeight - this.thumbHeight);
    this.thumb.style.height = `${this.thumbHeight}px`;
    this.thumb.style.transform = `translateY(${top}px)`;
    if (this.drag === null) return;
    this.tip.textContent = this.handlers.label(this.fraction);
    this.tip.style.top = `${top + this.thumbHeight / 2}px`;
  }

  #down(event) {
    if (event.button !== 0) return;
    event.preventDefault();
    const y = event.clientY - this.track.getBoundingClientRect().top;
    const top = this.fraction * (this.track.clientHeight - this.thumbHeight);
    if (y < top || y > top + this.thumbHeight) {
      this.handlers.onPage(y < top ? -1 : 1);
      return;
    }
    this.track.setPointerCapture(event.pointerId);
    this.drag = y - top;
    this.tip.hidden = false;
    this.track.classList.add('dragging');
    this.#paint();
  }

  #move(event) {
    if (this.drag === null) return;
    const y = event.clientY - this.track.getBoundingClientRect().top;
    const room = Math.max(1, this.track.clientHeight - this.thumbHeight);
    this.fraction = Math.min(1, Math.max(0, (y - this.drag) / room));
    this.#paint();
    this.handlers.onSeek(this.fraction);
  }

  #up() {
    if (this.drag === null) return;
    this.drag = null;
    this.tip.hidden = true;
    this.track.classList.remove('dragging');
    this.handlers.onRelease();
  }
}
