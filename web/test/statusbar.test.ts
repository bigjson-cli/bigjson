// @vitest-environment happy-dom
// The status bar and "Go to".
import { afterEach, expect, it, vi } from 'vitest';
import { layOut } from '../src/demo/containers.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { ViewRecord } from '../src/protocol/index.ts';
// biome-ignore lint/suspicious/noShadowRestrictedNames: the plan of phase 1 fixes this name.
import type { DataView, GoTarget } from '../src/session.ts';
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
    '1,234 records',
    '560 MB',
    'indexing 0%',
  ]);
  progress(size, 1_000_000, true);
  expect([text('st-records'), text('st-index')]).toEqual(['1,000,000 records', 'indexed']);
  closePages();
  await openPage({ samples: [orders] });
  expect([text('st-records'), text('st-index')]).toEqual(['3 members', 'indexed']);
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
  expect(show({ number: 12 })).toBe('record 12 · 3%');
  expect(show({ number: null, estimate: 12 })).toBe('record ≈12 · 3%');
  expect(show({ number: null })).toBe('3%');
  closePages();
  const members = await openPage({ samples: [orders] });
  Object.defineProperty(members.session.view, 'top', { get: () => top });
  top = { record: { number: 2 } as ViewRecord, fraction: 0.5 };
  members.session.emit('frame');
  expect(text('st-position')).toBe('member 2 · 50%');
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
    expect(note?.textContent).toBe('Enter a number, a percentage, first or last');
    expect(note?.classList.contains('bad')).toBe(true);
    press('Escape');
    expect(document.querySelector('.goto')).toBeNull();
  }
  expect(jump).not.toHaveBeenCalled();
  $('st-position').click();
  expect(document.querySelector('.goto .form-note')?.textContent).toBe(
    'A record number up to 1,000,000, a percentage, first or last',
  );
  expect(document.activeElement).toBe(goToInput());
});

it('waiting for the index', async () => {
  const { session } = await openPage({ samples: [events], indexing: { steps: 2, every: 1_000_000 } });
  const stop = vi.spyOn(session, 'stopGoing');
  const waiting = () => document.querySelector('.statusbar .going:not([hidden])');
  expect(waiting()).toBeNull();
  session.goTo({ number: 900_000 });
  await until(() => waiting() !== null);
  expect(waiting()?.textContent).toBe('Looking for record 900,000…Cancel');
  button('Cancel', waiting() as ParentNode).click();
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
  expect([text('st-records'), text('st-index')]).toEqual(['', 'indexing']);
  progress(1_000, 4_321, false);
  expect([text('st-records'), text('st-index')]).toEqual(['4,321 records', 'indexing']);
  progress(2_000, 9_999, false);
  expect(text('st-records')).toBe('9,999 records');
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
  expect(text('st-records')).toBe('4,321 records');
  // The file is read anew, and nothing of the new index is known yet.
  const old = session.place?.windows;
  await session.reload(session.files[0] as never);
  await until(() => Boolean(session.place?.windows) && session.place?.windows !== old, 'the new view');
  expect([text('st-records'), text('st-index')]).toEqual(['', 'indexing']);
});
