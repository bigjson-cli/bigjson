// The data view on the demo server, with sizes given by the test: happy-dom does
// not lay out the page.
import { onTestFinished, vi } from 'vitest';
import type { Client } from '../src/client.ts';
import { mountDataView } from '../src/dataview.ts';
import type { SampleFile, SampleRecord } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer } from '../src/demo/server.ts';
import type { Anchor, LineRef, Place } from '../src/files.ts';
import { type DataView as RowsView, Session } from '../src/session.ts';
import { TestBackend, testClient, until } from './backend.ts';
import { settle } from './connect.ts';

export const LINE = 22;

const screen = { width: 800, height: 20 * LINE, heightOf: (_row: HTMLElement, _width: number) => LINE };
let resized: (() => void)[] = [];

/**
 * The timers that a test starts from here on end with it. A data view waits with some, and is
 * never taken away: a page keeps its own as long as it is open. After the last test of a file
 * they would find no page any more, not even a `requestAnimationFrame`.
 */
export function endTimers(): void {
  const { setTimeout: start, clearTimeout: stop } = globalThis;
  const started = new Set<ReturnType<typeof start>>();
  const noted = Object.assign((run: (...args: unknown[]) => void, delay?: number, ...args: unknown[]) => {
    const timer = start(() => {
      started.delete(timer);
      run(...args);
    }, delay);
    started.add(timer);
    return timer;
  }, start);
  globalThis.setTimeout = noted;
  onTestFinished(() => {
    // A clock of the test that was there before this one is gone already.
    if (globalThis.setTimeout === noted) globalThis.setTimeout = start;
    for (const timer of started) stop(timer);
  });
}

/**
 * Gives the elements their sizes, and ends the timers with the test. For `beforeEach`;
 * `vi.unstubAllGlobals` and `vi.restoreAllMocks` after it.
 */
export function giveSizes(): void {
  endTimers();
  Object.assign(screen, { width: 800, height: 20 * LINE, heightOf: () => LINE });
  resized = [];
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockImplementation(() => screen.height);
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => screen.width);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const height = this.classList.contains('row') ? screen.heightOf(this, screen.width) : screen.height;
    return { top: 0, left: 0, width: screen.width, height } as DOMRect;
  });
  vi.stubGlobal('requestAnimationFrame', (run: () => void) => setTimeout(run));
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(run: () => void) {
        resized.push(run);
      }
      observe(): void {}
    },
  );
}

export interface Shown {
  backend: TestBackend;
  client: Client;
  session: Session;
  view: RowsView;
  host: HTMLElement;
  place(): Place;
  anchor(): Anchor;
  /** The code of the rows, without the gutter, from the top. */
  texts(): string[];
  /** The numbers in the gutter. */
  numbers(): string[];
  rows(): HTMLElement[];
  /** The line of a row on screen. */
  line(index: number): LineRef;
  /** Where the top of a line is, in pixels below the top of the view. */
  y(line: LineRef): number;
  thumb(): { top: number; height: number; isHidden: boolean };
  /** The notes above and below the rows. */
  notes(): string[];
  wheel(deltaY: number, more?: WheelEventInit): WheelEvent;
  key(key: string, more?: KeyboardEventInit): KeyboardEvent;
  click(element: Element | null | undefined, more?: MouseEventInit): void;
  resize(size: Partial<typeof screen>): void;
}

export async function showView(
  options: DemoOptions = {},
  sizes: Partial<typeof screen> = {},
  prepare: (backend: TestBackend) => void = () => {},
): Promise<Shown> {
  Object.assign(screen, sizes);
  const backend = new TestBackend(new DemoServer(options));
  prepare(backend);
  const client = testClient(backend);
  const session = new Session(client);
  const host = document.createElement('div');
  host.tabIndex = 0;
  document.body.replaceChildren(host);
  const view = mountDataView(host, session);
  session.attach(view);
  const rows = () => [...host.querySelectorAll<HTMLElement>('.flow .row')];
  const shown: Shown = {
    ...{ backend, client, session, view, host, rows },
    place: () => session.place as Place,
    anchor: () => session.place?.anchor as Anchor,
    // With what stands behind a text that is cut at the edge of the view.
    texts: () =>
      rows().map((row) => [...row.querySelectorAll('.code, .behind')].map((one) => one.textContent).join('')),
    numbers: () => rows().map((row) => row.querySelector('.num')?.textContent ?? ''),
    line: (index) => view.lineAt(rows()[index] as HTMLElement) as LineRef,
    y: (line) => {
      const element = view.elementOf(line);
      if (!element) throw new Error(`${line.key} is not on screen`);
      const shift = Number(/-?[\d.]+/.exec((element.closest('.flow') as HTMLElement).style.transform)?.[0]);
      const above = rows().slice(0, rows().indexOf(element));
      return above.reduce((sum, row) => sum + screen.heightOf(row, screen.width), shift);
    },
    thumb: () => {
      const thumb = host.querySelector('.thumb') as HTMLElement;
      return {
        top: Number(/-?[\d.e-]+(?=px)/.exec(thumb.style.transform)?.[0]),
        height: Number.parseFloat(thumb.style.height),
        isHidden: (thumb.parentElement as HTMLElement).classList.contains('off'),
      };
    },
    notes: () =>
      [...host.querySelectorAll<HTMLElement>('.edge-note')]
        .filter(({ hidden }) => !hidden)
        .map(({ textContent }) => textContent),
    wheel: (deltaY, more) => {
      const event = new WheelEvent('wheel', { deltaY, bubbles: true, cancelable: true, ...more });
      // happy-dom leaves it out.
      Object.defineProperty(event, 'ctrlKey', { value: more?.ctrlKey ?? false });
      host.dispatchEvent(event);
      return event;
    },
    key: (key, more) => {
      const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...more });
      host.dispatchEvent(event);
      return event;
    },
    click: (element, more) => {
      if (!element) throw new Error('nothing to click on');
      element.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...more }));
    },
    resize: (size) => {
      Object.assign(screen, size);
      for (const run of resized) run();
    },
  };
  await session.start();
  return shown;
}

/** Waits until rows are on screen and nothing is asked for any more. */
export async function drawn({ rows }: Shown): Promise<void> {
  await until(() => rows().length > 0, 'the rows');
  await settle();
}

/** A JSONL file of the texts of a test. */
export function fileOf(texts: readonly string[], valid = true): SampleFile {
  const records = texts.map(
    (text): SampleRecord =>
      valid ? { text, valid } : { text, valid: false, reason: 'the value is not complete' },
  );
  // Room for the largest block of 64 records: the demo gives every block the same size.
  const blocks = Array.from({ length: Math.ceil(texts.length / 64) }, (_, i) =>
    texts.slice(i * 64, i * 64 + 64),
  );
  const sizes = blocks.map(
    (block) => block.reduce((sum, text) => sum + new TextEncoder().encode(text).length + 1, 1) / block.length,
  );
  return {
    dir: '/',
    name: 'test.jsonl',
    kind: 'jsonl',
    sizeLabel: '',
    content: {
      count: records.length,
      recordBytes: Math.max(...sizes),
      make: (index) => records[index] as SampleRecord,
    },
  };
}
