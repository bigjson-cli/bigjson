// Simulated indexing. The demo knows every record at once; with the option
// `indexing` it behaves like the real server, which finds them bit by bit.
import type { Container } from './containers.ts';
import type { Stepper } from './passes.ts';

/** A container is indexed in this many steps, `every` milliseconds apart, or when the test calls `step`. */
export type IndexingOptions = { steps: number; every: number } | { steps: number; step: Stepper };

/** Resolves when the next step may be done. */
export function nextStep(options: IndexingOptions): Promise<void> {
  if ('step' in options) return options.step.wait();
  return new Promise((resolve) => setTimeout(resolve, options.every));
}

/** How far a container is indexed. */
export class Index {
  readonly #container: Container;
  readonly #steps: number;
  #step = 0;
  #isStopped = false;
  #timer: ReturnType<typeof setInterval> | undefined;
  readonly #waiting = new Set<() => void>();

  /** @param options  absent: the index is complete from the start */
  constructor(container: Container, options?: IndexingOptions, onStep: (index: Index) => void = () => {}) {
    this.#container = container;
    this.#steps = options?.steps ?? 0;
    if (!options) return;
    const advance = () => {
      this.#step += 1;
      if (this.done) this.stop();
      onStep(this);
      for (const wake of [...this.#waiting]) wake();
    };
    if ('every' in options) this.#timer = setInterval(advance, options.every);
    else void this.#follow(options.step, advance);
  }

  async #follow(step: Stepper, advance: () => void): Promise<void> {
    while (!this.#isStopped) {
      await step.wait();
      if (!this.#isStopped) advance();
    }
  }

  get done(): boolean {
    return this.#step >= this.#steps;
  }

  /** The bytes of the container that are indexed. */
  get bytes(): number {
    const { start, end } = this.#container;
    return this.done ? end - start : Math.floor(((end - start) * this.#step) / this.#steps);
  }

  /** The offset in the file up to which the container is indexed. */
  get reached(): number {
    return this.#container.start + this.bytes;
  }

  /** The records that begin in the indexed part. */
  get records(): number {
    return this.done ? this.#container.count : this.#container.indexFrom(this.reached);
  }

  /** Resolves after the next step. Rejects when `signal` is aborted. */
  next(signal: AbortSignal): Promise<void> {
    return new Promise((resolve, reject) => {
      const wake = () => {
        this.#waiting.delete(wake);
        signal.removeEventListener('abort', give);
        resolve();
      };
      const give = () => {
        this.#waiting.delete(wake);
        reject(signal.reason);
      };
      this.#waiting.add(wake);
      signal.addEventListener('abort', give, { once: true });
    });
  }

  stop(): void {
    this.#isStopped = true;
    clearInterval(this.#timer);
  }
}
