// @vitest-environment happy-dom
// The status bar and "Go to".
import { afterEach, expect, it, vi } from 'vitest';
import { layOut } from '../src/demo/containers.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { Stepper } from '../src/demo/server.ts';
import { $, h } from '../src/dom.ts';
import type { AppliedFilter } from '../src/files.ts';
import { Marks } from '../src/marks.ts';
import type { ViewCount, ViewRecord } from '../src/protocol/index.ts';
// biome-ignore lint/suspicious/noShadowRestrictedNames: the plan of phase 1 fixes this name.
import type { DataView, GoTarget } from '../src/session.ts';
import * as common from '../src/texts/common.ts';
import * as statusBar from '../src/texts/status_bar.ts';
import { until } from './backend.ts';
import { button, closePages, openPage, press, text } from './panels-page.ts';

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
