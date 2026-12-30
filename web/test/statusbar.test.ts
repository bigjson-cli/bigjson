// @vitest-environment happy-dom
// The status bar and "Go to".
import { afterEach, describe, expect, it, vi } from 'vitest';
import { layOut } from '../src/demo/containers.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { type DemoOptions, DemoServer, Stepper } from '../src/demo/server.ts';
import { $, h } from '../src/dom.ts';
import type { AppliedFilter } from '../src/files.ts';
import { Marks } from '../src/marks.ts';
import type { ViewCount, ViewRecord } from '../src/protocol/index.ts';
// biome-ignore lint/suspicious/noShadowRestrictedNames: the plan of phase 1 fixes this name.
import type { DataView, GoTarget } from '../src/session.ts';
import * as common from '../src/texts/common.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import { failure, until } from './backend.ts';
import { noteChains, putOnStage } from './chains.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage, press, text } from './panels-page.ts';
import { fileOf } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

it('the count', async () => {
  const { backend, session } = await openPage({
    samples: [events],
    indexing: { steps: 2, every: 1_000_000 },
  });
  const size = session.active?.info.size ?? 0;
  const progress = (bytes: number, records: number, done: boolean) =>
    backend.push({ ev: 'index.progress', file: 1, container: [], bytes, records, done });
  progress(size * 0.001234, 1234, false);
  expect([text('st-format'), text('st-records'), text('st-size'), text('st-index')]).toEqual([
    'JSONL',
    statusBar.records(1_234),
    '560 MB',
    statusBar.indexingPercent(0),
  ]);
  progress(size, 1_000_000, true);
  expect([text('st-records'), text('st-index')]).toEqual([statusBar.records(1_000_000), statusBar.indexed]);
  closePages();
  await openPage({ samples: [orders] });
  expect([text('st-records'), text('st-index')]).toEqual([statusBar.members(3), statusBar.indexed]);
});

it('the position', async () => {
  let top: DataView['top'] = null;
  const { session } = await openPage({ samples: [events] });
  Object.defineProperty(session.view, 'top', { get: () => top });
  const show = (record: Partial<ViewRecord>) => {
    top = { record: record as ViewRecord, fraction: 0.03 };
    session.emit('frame');
    return text('st-position');
  };
  expect(show({ number: 12 })).toBe(statusBar.recordAt(12, 0.03));
  expect(show({ number: null, estimate: 12 })).toBe(statusBar.recordAbout(12, 0.03));
  expect(show({ number: null })).toBe('3%');
  closePages();
  const members = await openPage({ samples: [orders] });
  Object.defineProperty(members.session.view, 'top', { get: () => top });
  top = { record: { number: 2 } as ViewRecord, fraction: 0.5 };
  members.session.emit('frame');
  expect(text('st-position')).toBe(statusBar.memberAt(2, 0.5));
});

const goToInput = () => document.querySelector('.goto input') as HTMLInputElement;
const submit = () =>
  (document.querySelector('.goto') as HTMLFormElement).dispatchEvent(
    new Event('submit', { cancelable: true }),
  );

it('go to reads its input', async () => {
  const goTo = vi.fn<(target: GoTarget) => void>();
  const { session } = await openPage({ samples: [events] }, undefined, { goTo });
  const jump = vi.spyOn(session, 'goTo');
  const enter = (value: string) => {
    $('st-position').click();
    goToInput().value = value;
    submit();
  };
  for (const value of ['1,204,331', '1 204 331', '60%', '12.5%', 'first', 'last', '100%']) enter(value);
  expect(jump.mock.calls.map(([target]) => target)).toEqual([
    { number: 1204331 },
    { number: 1204331 },
    { fraction: 0.6 },
    { fraction: 0.125 },
    'first',
    'last',
    'last',
  ]);
  expect(document.querySelector('.goto')).toBeNull();
  jump.mockClear();
  for (const value of ['abc', '101%']) {
    enter(value);
    const note = document.querySelector('.goto .form-note');
    expect(note?.textContent).toBe(statusBar.goBad);
    expect(note?.classList.contains('bad')).toBe(true);
    press('Escape');
    expect(document.querySelector('.goto')).toBeNull();
  }
  expect(jump).not.toHaveBeenCalled();
  $('st-position').click();
  expect(document.querySelector('.goto .form-note')?.textContent).toBe(statusBar.goHintUpTo(1_000_000));
  expect(document.activeElement).toBe(goToInput());
});

it('waiting for the index', async () => {
  const { session } = await openPage({ samples: [events], indexing: { steps: 2, every: 1_000_000 } });
  const stop = vi.spyOn(session, 'stopGoing');
  const waiting = () => document.querySelector('.statusbar .going:not([hidden])');
  expect(waiting()).toBeNull();
  session.goTo({ number: 900_000 });
  await until(() => waiting() !== null);
  expect(waiting()?.textContent).toBe(`${statusBar.lookingFor(900_000)}${common.cancel}`);
  button(common.cancel, waiting() as ParentNode).click();
  expect(stop).toHaveBeenCalled();
  expect(waiting()).toBeNull();
});

it('a zoomed container that is indexed shows its count', async () => {
  const { backend, session } = await openPage({
    samples: [orders],
    indexing: { steps: 2, every: 1_000_000 },
  });
  // The id of the member `orders`, whose list is indexed when it is opened.
  const id = layOut(orders).root.record(2).id;
  session.zoomTo([id]);
  await until(() => Boolean(session.place?.windows), 'the view');
  const progress = (bytes: number, records: number, done: boolean) =>
    backend.push({ ev: 'index.progress', file: 1, container: [id], bytes, records, done });
  expect([text('st-records'), text('st-index')]).toEqual(['', statusBar.indexing]);
  progress(1_000, 4_321, false);
  expect([text('st-records'), text('st-index')]).toEqual([statusBar.records(4_321), statusBar.indexing]);
  progress(2_000, 9_999, false);
  expect(text('st-records')).toBe(statusBar.records(9_999));
});

it('a reload forgets the count of a zoomed container', async () => {
  const { backend, session } = await openPage({
    samples: [orders],
    indexing: { steps: 2, every: 1_000_000 },
  });
  const id = layOut(orders).root.record(2).id;
  session.zoomTo([id]);
  await until(() => Boolean(session.place?.windows), 'the view');
  backend.push({ ev: 'index.progress', file: 1, container: [id], bytes: 1_000, records: 4_321, done: false });
  expect(text('st-records')).toBe(statusBar.records(4_321));
  // The file is read anew, and nothing of the new index is known yet.
  const old = session.place?.windows;
  await session.reload(session.files[0] as never);
  await until(() => Boolean(session.place?.windows) && session.place?.windows !== old, 'the new view');
  expect([text('st-records'), text('st-index')]).toEqual(['', statusBar.indexing]);
});

/** A page with a filter whose count is told by the test. */
async function counting() {
  // The passes of the demo never go on by themselves.
  const filtering = { records: 1, step: new Stepper() };
  const { backend, session } = await openPage({ samples: [events], filtering });
  await session.setFilter('level == "error"');
  const facts = { matched: 0, checked: 0, total: null, share: 0, done: false, skipped: 0, broken: 0 };
  const tell = (count: Partial<ViewCount>) => {
    const view = session.place?.windows?.view.id;
    backend.push({ ev: 'view.count', view, elapsed: 0, ticks: [], ...facts, ...count });
    return text('st-count');
  };
  return { backend, session, tell };
}
const DONE = { matched: 1_234, checked: 102_833, total: 102_833, share: 1, done: true, elapsed: 3_100 };

it('the status bar counts', async () => {
  const { backend, session, tell } = await counting();
  const isRunning = () => !$('st-cancel').hidden;
  expect(tell({ share: 0.4099, matched: 500, checked: 40_000 })).toBe(statusBar.counting(40));
  expect([$('st-filter').hidden, isRunning()]).toEqual([false, true]);
  expect($('st-cancel').textContent).toBe('Stop');
  $('st-cancel').click();
  await until(() => session.place?.count?.cancelled === true, 'the stop');
  expect(backend.count('cancel')).toBe(1);
  expect(tell({ share: 0.4, matched: 500, checked: 40_000, cancelled: true })).toBe(statusBar.stoppedAt(0.4));
  expect(isRunning()).toBe(false);
  expect(tell(DONE)).toBe(`${statusBar.matches(1_234)} · 1.2% · ${statusBar.countedIn(3_100)}`);
  expect(isRunning()).toBe(false);
  await session.setFilter('');
  expect($('st-filter').hidden).toBe(true);
});

it('records too large are told', async () => {
  const { tell } = await counting();
  expect(tell({ ...DONE, skipped: 2 })).toBe(
    `${statusBar.matches(1_234)} · 1.2% · ${statusBar.countedIn(3_100)} · ${statusBar.tooLarge(2)}`,
  );
  expect(tell({ ...DONE, skipped: 1 })?.endsWith(` · ${statusBar.tooLarge(1)}`)).toBe(true);
  expect(tell(DONE)).not.toContain(statusBar.tooLarge(2).replace('2 ', ''));
});

it('a rare match is not nothing', async () => {
  const { tell } = await counting();
  const rare = { ...DONE, checked: 1_000_000, total: 1_000_000 };
  expect(tell({ ...rare, matched: 1 })?.startsWith(`${statusBar.matches(1)} · <0.01% · `)).toBe(true);
  expect(tell({ ...rare, matched: 0 })?.startsWith(`${statusBar.matches(0)} · 0% · `)).toBe(true);
});

it('the line under the bar shows the progress', async () => {
  const { session, tell } = await counting();
  const line = $('count-progress');
  tell({ share: 0.4 });
  expect([line.hidden, line.style.width]).toEqual([false, '40%']);
  tell({ share: 0.4, cancelled: true });
  expect(line.hidden).toBe(true);
  tell({ share: 0.9 });
  expect([line.hidden, line.style.width]).toEqual([false, '90%']);
  tell(DONE);
  expect(line.hidden).toBe(true);
  tell({ share: 0.9 });
  await session.setFilter('');
  expect(line.hidden).toBe(true);
});

it('the status bar says that a pattern is not marked', async () => {
  const { session, tell } = await counting();
  await session.setFilter('msg matches /a/');
  tell(DONE);
  const said = () =>
    [...$('st-filter').querySelectorAll<HTMLElement>(':scope > :not([hidden])')]
      .map(({ textContent }) => textContent)
      .join(' ');
  expect(said()).not.toContain(statusBar.unmarked);
  const marks = new Marks(session.place?.filter as AppliedFilter, () => {
    throw new Error('no worker here');
  });
  const value = h('div.flow', {}, h('span.raw'));
  marks.put(value.firstElementChild as HTMLElement, 'a', marks.newLine());
  marks.look(value);
  session.emit('frame');
  expect(said()).toContain(statusBar.unmarked);
  await session.setFilter('msg matches /b/');
  expect(said()).not.toContain(statusBar.unmarked);
});

it('a zoomed container shows a percentage', async () => {
  const indexing = { steps: 2, every: 1_000_000 };
  const { backend, session } = await openPage({ samples: [orders], indexing });
  const id = layOut(orders).root.record(2).id;
  session.zoomTo([id]);
  await until(() => Boolean(session.place?.windows), 'the view');
  const tell = (facts: object) => {
    backend.push({ ev: 'index.progress', file: 1, container: [id], records: 5, done: false, ...facts });
    return text('st-index');
  };
  expect(tell({ bytes: 400 })).toBe(statusBar.indexing);
  expect(tell({ bytes: 400, size: 1_000 })).toBe(statusBar.indexingPercent(40));
  expect(session.place?.indexed).toBe(0.4);
  expect(tell({ bytes: 1_000, size: 1_000, done: true })).toBe(statusBar.indexed);
});

// ------------------------------------------------------------ what indexes did

const logLine = (n: number) => JSON.stringify({ level: n % 2 ? 'info' : 'error', msg: `m${n}` });
const LOG: SampleFile = {
  ...fileOf(Array.from({ length: 100 }, (_, n) => logLine(n))),
  name: 'log.jsonl',
};

describe.each([
  ['the events in the turn of their answer', false],
  ['each message in a turn of its own', true],
])('%s', (_, inTurns) => {
  /** A page with a session and an applied filter whose count is done. */
  async function filtered(text: string, more: DemoOptions = {}) {
    const shown = await openPage(
      {
        ...{ samples: [LOG], indexableFrom: 100 },
        sessions: [{ name: 'work', files: ['/log.jsonl'], state: 'open' }],
        ...more,
      },
      (backend) => {
        backend.inTurns = inTurns;
      },
    );
    const { session, backend } = shown;
    const apply = async (filter: string) => {
      await session.setFilter(filter);
      await until(() => !filter || session.place?.count?.done === true, 'the count');
      await until(() => session.indexes !== null, 'the indexes');
      await settle();
    };
    await apply(text);
    /** The server says what it has counted, with these facts. */
    const counted = (facts: { [K in keyof ViewCount]?: ViewCount[K] | undefined }) =>
      backend.push({ ...session.place?.count, ...facts, ev: 'view.count' });
    const indexes = (fields: { path: string; state: string; share?: number }[], refused?: string) =>
      backend.push({
        ev: 'index.updated',
        ...{ file: session.active?.info.id, container: [] },
        records: { state: 'ready', share: 1, bytes: 0, builtAt: null },
        fields: fields.map((one) => ({ share: 1, ...one, bytes: 1, builtAt: null })),
        ...(refused && { refused }),
      });
    return { ...shown, apply, counted, indexes };
  }

  const offer = () => $('st-index-hint');
  const fromIndex = () => $('st-from-index');

  it('the count says that an index helped', async () => {
    const { counted, indexes } = await filtered('level == "error" and msg contains "level"');
    const built = (path: string, state: string, share: number) => ({ path, state, share });
    indexes([built('level', 'ready', 1), built('latency_ms', 'ready', 1)]);
    const seen: (string | null)[] = [];
    for (const share of [1, 0.5, 0.49, undefined]) {
      counted({ fromIndex: share });
      await settle();
      seen.push(fromIndex().hidden ? null : (fromIndex().textContent ?? ''));
    }
    expect(seen).toEqual([statusBar.indexMark, statusBar.indexMark, null, null]);
    counted({ fromIndex: 1 });
    await settle();
    expect(fromIndex().title).toBe(statusBar.fromIndexOn('level'));
    const titled = async (fields: ReturnType<typeof built>[], title: string) => {
      indexes(fields);
      await until(() => fromIndex().title === title, title);
    };
    const both = statusBar.fromIndexesOn('level, msg');
    await titled([built('level', 'ready', 1), built('msg', 'ready', 1)], both);
    // What is built answers too, whatever stopped the rest.
    await titled([built('level', 'building', 0.9), built('msg', 'ready', 1)], both);
    await titled([built('level', 'building', 0), built('msg', 'stopped', 0.3)], statusBar.fromIndexOn('msg'));
    await titled([built('level', 'failed', 0.2), built('msg', 'failed', 0)], statusBar.fromIndexOn('level'));
    // None that the filter reads is built: none is named.
    await titled([built('level', 'building', 0), built('latency_ms', 'ready', 1)], statusBar.fromIndexes);
    // Not before the count is done.
    counted({ fromIndex: 1, done: false });
    await settle();
    expect(fromIndex().hidden).toBe(true);
  });

  it('a slow filter offers an index', async () => {
    const { apply, counted } = await filtered('level == "error"');
    counted({ elapsed: 1_000 });
    await settle();
    expect(offer().hidden).toBe(true);
    counted({ elapsed: 1_001 });
    await until(() => !offer().hidden, 'the offer');
    expect(offer().textContent).toBe(statusBar.indexField('level'));
    // It stays while the count is the same one.
    counted({ elapsed: 1_200 });
    await settle();
    expect(offer().hidden).toBe(false);

    await apply('level == "error" and msg == "m2"');
    counted({ elapsed: 1_001 });
    await until(() => offer().textContent === statusBar.indexFields(2), 'two fields');
    expect(offer().hidden).toBe(false);

    await apply('');
    await apply('level == "error"');
    counted({ elapsed: 2_000 });
    await settle();
    expect(offer().hidden).toBe(true);
  });

  it('the offer is once for each filter of each file', async () => {
    const other = { ...LOG, name: 'other.jsonl' };
    const { apply, counted, session } = await filtered('level == "error"', {
      samples: [LOG, other],
      sessions: [{ name: 'work', files: ['/log.jsonl', '/other.jsonl'], state: 'open' }],
    });
    counted({ elapsed: 2_000 });
    await until(() => !offer().hidden, 'the offer');
    session.activate(session.files[1] as NonNullable<(typeof session.files)[number]>);
    await until(() => session.place?.windows != null, 'the other file');
    await apply('level == "error"');
    counted({ elapsed: 2_000 });
    await until(() => !offer().hidden, 'the offer again');
  });

  it('a zoomed list has its own offer', async () => {
    const list = `[${Array.from({ length: 100 }, (_, n) => logLine(n)).join(', ')}]`;
    const document: SampleFile = {
      ...{ dir: '/', name: 'lists.json', kind: 'json', sizeLabel: '' },
      content: [
        { key: 'a', value: list },
        { key: 'b', value: list },
      ],
    };
    const root = new DemoServer({ samples: [document] }).rootOf('/lists.json');
    const { apply, counted, session } = await filtered('', {
      samples: [document],
      sessions: [{ name: 'work', files: ['/lists.json'], state: 'open' }],
    });
    for (const [at, key] of ['a', 'b'].entries()) {
      session.zoomTo([root?.record(at).id ?? ''], key);
      await until(() => session.place?.windows != null, key);
      await apply('level == "error"');
      counted({ elapsed: 2_000 });
      await until(() => !offer().hidden, `the offer in ${key}`);
    }
  });

  it('the indexes of a chain are named', async () => {
    const { session, backend, counted, indexes } = await filtered('');
    noteChains(backend);
    const stages = [
      { id: 1, text: 'level == "error"' },
      // A pattern at the start is no division: what is in it is no field.
      { id: 2, parent: 1, text: '/msg/ and exists(service)', rest: true },
      { id: 3, parent: 1, text: 'service == "pay"' },
    ];
    const on = async (stage: number) => {
      await putOnStage(session, stages, stage);
      await settle();
    };
    await on(2);
    const ready = (...paths: string[]) => paths.map((path) => ({ path, state: 'ready' }));
    indexes(ready('msg', 'service', 'level'));
    counted({ fromIndex: 1, elapsed: 2_000 });
    await until(() => !fromIndex().hidden, 'the credit');
    expect(fromIndex().title).toBe(statusBar.fromIndexesOn('service, level'));
    expect(offer().hidden).toBe(true);

    /** What is offered on a stage whose count was slow. */
    const offered = async (stage: number) => {
      await on(stage);
      indexes(ready('level'));
      counted({ elapsed: 2_000 });
      await settle();
      return offer().hidden ? null : offer().textContent;
    };
    expect(await offered(2)).toBe(statusBar.indexField('service'));
    // Each stage has its own offer, and has it once.
    expect(await offered(3)).toBe(statusBar.indexField('service'));
    expect(await offered(2)).toBeNull();
  });

  it('the offer goes away when the index is made', async () => {
    const { counted, indexes } = await filtered('level == "error" and msg == "m2"');
    counted({ elapsed: 2_000 });
    await until(() => !offer().hidden, 'the offer');
    offer().focus();
    indexes([{ path: 'level', state: 'building' }]);
    await until(() => offer().textContent === statusBar.indexField('msg'), 'one is left');
    indexes([
      { path: 'level', state: 'ready' },
      { path: 'msg', state: 'ready' },
    ]);
    await until(() => offer().hidden === true, 'gone');
    expect(document.activeElement).toBe($('viewport'));
  });

  it('nothing is offered where nothing can be indexed', async () => {
    const { counted, indexes, session } = await filtered('level == "error"');
    counted({ elapsed: 2_000, cancelled: true });
    await settle();
    expect(offer().hidden).toBe(true);
    indexes([], 'small');
    counted({ elapsed: 2_000, cancelled: false });
    await settle();
    expect(offer().hidden).toBe(true);
    indexes([], 'inside');
    counted({ elapsed: 2_100, cancelled: false });
    await settle();
    expect(offer().hidden).toBe(true);
    indexes(Array.from({ length: 16 }, (_, n) => ({ path: `f${n}`, state: 'ready' })));
    counted({ elapsed: 2_200, cancelled: false });
    await settle();
    expect(offer().hidden).toBe(true);
    expect(session.place?.filter?.unindexed).toEqual(['level']);
    indexes([]);
    await until(() => !offer().hidden, 'the offer');
  });

  it('a program that knows no indexes is offered none', async () => {
    const shown = await openPage({ samples: [LOG], indexableFrom: 100 }, (backend) => {
      backend.inTurns = inTurns;
      backend.reply = (message) => (message.op === 'index.list' ? failure('internal') : undefined);
    });
    await shown.session.setFilter('level == "error"');
    await until(() => shown.session.place?.count?.done === true, 'the count');
    shown.backend.push({ ...shown.session.place?.count, ev: 'view.count', elapsed: 2_000, fromIndex: 1 });
    await settle();
    expect(offer().hidden).toBe(true);
    expect(fromIndex().title).toBe(statusBar.fromIndexes);
  });
});
