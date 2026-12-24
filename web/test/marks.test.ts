// @vitest-environment happy-dom
// What the filter looks for, marked in the records. Plain texts are looked for on
// the page, patterns in a worker, for which the tests have a stand-in.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppliedFilter } from '../src/files.ts';
import { isGivenUp, type MarkJob, Marks, type MarkWorker, marksIn } from '../src/marks.ts';
import type { Highlight } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { drawn, fileOf, giveSizes, type Shown, showView } from './view.ts';

const plain = (text: string, ignoreCase = false): Highlight => ({ kind: 'text', text, ignoreCase });
const pattern = (source: string, flags = ''): Highlight => ({ kind: 'pattern', pattern: source, flags });
/** The marked parts of a text. */
const partsOf = (text: string, ...highlights: Highlight[]) =>
  marksIn(text, highlights).map(({ start, end }) => text.slice(start, end));

describe('plain texts', () => {
  it('plain text', () => {
    expect(marksIn('"an error, no error"', [plain('error')])).toEqual([
      { start: 4, end: 9 },
      { start: 14, end: 19 },
    ]);
    expect(partsOf('"Error"', plain('error'))).toEqual([]);
    // As it is written in JSON.
    expect(partsOf('"say \\"hi\\"\\nyou"', plain('"hi"\nyou'))).toEqual(['\\"hi\\"\\nyou']);
    expect(partsOf('12.50', plain('.5'))).toEqual(['.5']);
    // What means something in a pattern means nothing here.
    expect(partsOf('"a.c abc A.C"', plain('a.c', true))).toEqual(['a.c', 'A.C']);
    expect(partsOf('"a"', plain(''))).toEqual([]);
    expect(partsOf('"aaa"', pattern('a'))).toEqual([]); // not here
  });

  it('case ignored', () => {
    expect(partsOf('"Timeout TIMEOUT time"', plain('timeOut', true))).toEqual(['Timeout', 'TIMEOUT']);
    // A letter that is longer in the other case does not move the places after it.
    expect(partsOf('"İİ Größe GRÖßE"', plain('größe', true))).toEqual(['Größe', 'GRÖßE']);
  });

  it('marks that touch are one', () => {
    expect(partsOf('"aaaa b"', plain('a'))).toEqual(['aaaa']);
    expect(partsOf(`"${'a'.repeat(4_000)}"`, plain('a'))).toEqual(['a'.repeat(4_000)]); // one place, not 4,000
    expect(partsOf(`"${'aA'.repeat(2_000)}"`, plain('a', true))).toEqual(['aA'.repeat(2_000)]);
    expect(partsOf('"abcd bc"', plain('bcd'), plain('ab'), plain('bc'))).toEqual(['abcd', 'bc']);
  });

  it('at most 1,000 places in a line', () => {
    const text = 'a '.repeat(5_000);
    expect(marksIn(text, [plain('a')])).toHaveLength(1_000);
    const marks = new Marks(filterOf(plain('a')), noWorker);
    const line = marks.newLine();
    const elements = [0, 1].map(() => document.createElement('span'));
    marks.put(elements[0] as HTMLElement, 'a '.repeat(700), line);
    marks.put(elements[1] as HTMLElement, 'a '.repeat(700), line);
    expect(elements.map((element) => element.querySelectorAll('mark').length)).toEqual([700, 300]);
    expect(elements[1]?.textContent).toBe('a '.repeat(700));
  });
});

const filterOf = (...highlights: Highlight[]): AppliedFilter => ({ text: 'a filter', highlights });
const noWorker = (): MarkWorker => {
  throw new Error('no worker is wanted');
};

/** Stands in for a worker: it answers when the test says so. */
class StandIn implements MarkWorker {
  static all: StandIn[] = [];
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly jobs: MarkJob[] = [];
  terminate = vi.fn();
  constructor() {
    StandIn.all.push(this);
  }
  postMessage(job: MarkJob): void {
    this.jobs.push(job);
  }
  say(data: object): void {
    this.onmessage?.({ data } as MessageEvent);
  }
  load(): void {
    this.say({ ready: true });
  }
  /** Answers a job with the places of `part` in its text. */
  answer(part: string, job = this.jobs.at(-1) as MarkJob): void {
    const start = job.text.indexOf(part);
    this.say({ id: job.id, places: start < 0 ? [] : [[start, start + part.length]] });
  }
  static get newest(): StandIn {
    return StandIn.all.at(-1) as StandIn;
  }
}

describe('patterns on the page', () => {
  const open: Shown[] = [];
  beforeEach(() => {
    giveSizes();
    StandIn.all = [];
    vi.stubGlobal('Worker', StandIn);
  });
  afterEach(() => {
    for (const { client } of open.splice(0)) client.close();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  const LONG = 'a'.repeat(4_000);
  async function show(...texts: string[]) {
    const shown = await showView({ samples: [fileOf(texts)] });
    open.push(shown);
    await drawn(shown);
    const marked = () => [...shown.host.querySelectorAll('.flow mark')].map(({ textContent }) => textContent);
    const filter = async (text: string) => {
      expect(await shown.session.setFilter(text)).toBe(true);
      await drawn(shown);
    };
    const applied = () => shown.session.place?.filter as AppliedFilter;
    return { ...shown, marked, filter, applied };
  }

  it('a pattern runs only in the worker', async () => {
    const sources: string[] = [];
    const real = RegExp;
    const { filter, marked } = await show('{"msg":"caab"}', '"b"');
    vi.stubGlobal(
      'RegExp',
      class extends real {
        constructor(source: string | RegExp, flags?: string) {
          super(source, flags);
          sources.push(String(source));
        }
      },
    );
    // Not through the demo: its server runs patterns too, and here that is the same thread.
    const put = document.createElement('span');
    const marks = new Marks(filterOf(pattern('a+', 'i'), plain('b')), () => new StandIn());
    const host = document.createElement('div');
    host.className = 'flow';
    put.dataset.path = '["msg"]';
    host.append(put);
    marks.put(put, '"caab"', marks.newLine());
    marks.look(host);
    const worker = StandIn.newest;
    expect(worker.jobs).toEqual([]); // it is not loaded yet
    worker.load();
    expect(worker.jobs).toEqual([
      { id: expect.any(Number), text: '"caab"', patterns: [{ pattern: 'a+', flags: 'i' }] },
    ]);
    expect(put.innerHTML).toBe('"caa<mark>b</mark>"');
    worker.answer('aa');
    expect(put.innerHTML).toBe('"c<mark>aab</mark>"');
    expect(sources).not.toContain('a+');
    vi.stubGlobal('RegExp', real);
    // And the whole way, from the filter to the row.
    await filter('msg matches /a+/');
    StandIn.newest.load();
    expect(StandIn.newest.jobs.map(({ text }) => text)).toEqual(['"caab"']);
    StandIn.newest.answer('aa');
    expect(marked()).toEqual(['aa']);
  });

  it('a pattern that takes too long is given up', async () => {
    const { filter, marked, applied, notes, session } = await show(`"${LONG}"`, '"ab"');
    const frame = vi.fn();
    // In this order: the demo server runs the pattern itself, here, where nothing could stop it.
    await filter('. contains "a" or . matches /.*.*.*.*x/');
    const worker = StandIn.newest;
    vi.useFakeTimers();
    session.on('frame', frame);
    vi.advanceTimersByTime(5_000); // loading may take its time
    expect(worker.terminate).not.toHaveBeenCalled();
    worker.load();
    expect(worker.jobs).toHaveLength(1);
    vi.advanceTimersByTime(199);
    expect(worker.terminate).not.toHaveBeenCalled();
    expect(isGivenUp(applied())).toBe(false);
    vi.advanceTimersByTime(1);
    vi.advanceTimersByTime(1); // a last turn for an answer that is there already
    expect(worker.terminate).toHaveBeenCalledOnce();
    expect(isGivenUp(applied())).toBe(true);
    expect(frame).toHaveBeenCalled(); // the status bar looks again
    vi.useRealTimers();
    expect(marked()).toHaveLength(2); // the plain text
    session.toggleLook('wrap'); // all rows are drawn anew
    await settle();
    expect(marked()).toHaveLength(2);
    expect([worker.jobs.length, StandIn.all.length]).toEqual([1, 1]);
    expect(notes()).toEqual([]);
  });

  it('an answer in time is not given up', async () => {
    const { filter } = await show('"a1"', '"a2"', '"a3"');
    await filter('. matches /a/');
    const worker = StandIn.newest;
    vi.useFakeTimers();
    worker.load();
    for (const text of ['"a1"', '"a2"', '"a3"']) {
      expect(worker.jobs.at(-1)?.text).toBe(text);
      vi.advanceTimersByTime(150); // together they take longer than one may
      worker.answer('a');
    }
    vi.advanceTimersByTime(10_000);
    expect(worker.jobs).toHaveLength(3);
    expect(worker.terminate).not.toHaveBeenCalled();
  });

  it('a late answer changes nothing', async () => {
    const texts = Array.from({ length: 200 }, (_, i) => `"a${i} b"`);
    const { filter, marked, session, numbers } = await show(...texts);
    await filter('. matches /a/');
    const first = StandIn.newest;
    first.load();
    const [job] = first.jobs;
    expect(job?.text).toBe('"a0 b"');
    session.goTo({ number: 150 });
    await until(() => numbers()[0] === '150', 'the jump');
    await settle();
    first.answer('a', job);
    expect(marked()).toEqual([]); // the rows show other records now
    expect(first.jobs.at(-1)?.text).toBe('"a149 b"'); // nobody waits for the rows between
    first.answer('a', job); // once more, while another text is tried
    expect(marked()).toEqual([]);
    first.answer('a');
    expect(marked()).toEqual(['a']);

    const old = first.jobs.at(-1);
    await filter('. matches /b/');
    expect(first.terminate).toHaveBeenCalledOnce();
    first.answer('a', old);
    expect(marked()).toEqual([]);
    StandIn.newest.load();
    first.answer('a', StandIn.newest.jobs[0]);
    expect(marked()).toEqual([]);
  });

  it('a new filter gets a new worker', async () => {
    const { filter, marked, applied } = await show(`"${LONG}"`);
    await filter('. matches /.*/');
    const first = StandIn.newest;
    vi.useFakeTimers();
    first.load();
    vi.advanceTimersByTime(201);
    vi.useRealTimers();
    const before = applied();
    expect(isGivenUp(before)).toBe(true);
    await filter('. matches /a+/');
    expect(StandIn.all).toHaveLength(2);
    expect(isGivenUp(applied())).toBe(false);
    StandIn.newest.load();
    StandIn.newest.answer('aaa');
    expect(marked()).toEqual(['aaa']);
  });

  it('a worker that does not load is given up', async () => {
    const { filter, applied, session } = await show('"a"');
    const notice = vi.fn();
    session.on('notice', notice);
    await filter('. matches /a/');
    const event = new Event('error', { cancelable: true });
    StandIn.newest.onerror?.(event);
    expect(event.defaultPrevented).toBe(true); // it is no fault of the page
    expect(isGivenUp(applied())).toBe(true);
    // Nor is a browser without workers.
    vi.stubGlobal('Worker', undefined);
    await filter('. matches /a$/');
    expect(isGivenUp(applied())).toBe(true);
    expect(notice).not.toHaveBeenCalled();
  });

  it('long texts are not sent', async () => {
    const texts = [`"${'é'.repeat(2_047)}"`, `"${'é'.repeat(2_047)}a"`];
    const marks = new Marks(filterOf(pattern('a')), () => new StandIn());
    const host = document.createElement('div');
    host.className = 'flow';
    for (const text of texts) {
      const element = document.createElement('span');
      element.className = 'raw';
      marks.put(element, text, marks.newLine());
      host.append(element);
    }
    marks.look(host);
    const worker = StandIn.newest;
    worker.load();
    worker.answer('x');
    expect(worker.jobs.map(({ text }) => text)).toEqual([texts[0]]); // 4,096 bytes
  });
});
