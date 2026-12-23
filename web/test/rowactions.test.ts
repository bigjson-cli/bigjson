// @vitest-environment happy-dom
// The row actions. The rows are those of a stand-in for the data view, built as
// "Clicks inside a row" of the plan says.
import { readFile } from 'node:fs/promises';
import { afterEach, expect, it, vi } from 'vitest';
import type { SampleFile } from '../src/demo/data.ts';
import { $, h } from '../src/dom.ts';
import type { LineKind, LineRef } from '../src/files.ts';
import { keyOf } from '../src/folds.ts';
import type { ValuePath } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { button, closePages, openPage, press } from './panels-page.ts';

afterEach(closePages);

const RECORD = '{"user":{"email":"a@example.com"},"list":[1,2],"empty":[],"none":{},"n":5,"s":"[1]"}';

const sample: SampleFile = {
  dir: '/',
  name: 'rows.jsonl',
  kind: 'jsonl',
  sizeLabel: '',
  content: { count: 1, recordBytes: 200, make: () => ({ text: RECORD, valid: true }) },
};

/** The page with one row on screen, of one line, and a `lineAt` that reads it. */
async function withRow(kind: LineKind = 'compact', options: { lines?: boolean; file?: SampleFile } = {}) {
  const row = h('div.row');
  const lines = new Map<Element, LineRef>();
  const page = await openPage({ samples: [options.file ?? sample] }, undefined, {
    lineAt: (element) =>
      options.lines === false ? null : (lines.get(element.closest('.row') as Element) ?? null),
    elementOf: (line) => [...lines].find(([, known]) => known.key === line.key)?.[0] as HTMLElement | null,
  });
  let id = '';
  page.session.place?.windows?.seek({ fraction: 0 }, 1, (record) => {
    id = record?.id ?? '';
  });
  await until(() => id !== '', 'the record');
  const value = (path: ValuePath, text: string) => {
    const span = h('span', {}, text);
    span.dataset.path = keyOf(path);
    return span;
  };
  const fold = h('button', {}, '>');
  fold.dataset.act = 'fold';
  row.append(
    fold,
    value(['user', 'email'], '"a@example.com"'),
    value(['list'], '[1,2]'),
    value(['empty'], '[]'),
    value(['none'], '{}'),
    value(['n'], '5'),
    value(['s'], '"[1]"'),
  );
  lines.set(row, { id, key: '[]', path: [], kind });
  $('viewport').append(row);
  const hover = (element: Element = row) =>
    element.dispatchEvent(new Event('pointermove', { bubbles: true }));
  /** Hovers the row and picks a value in it by a click. */
  const pick = (path: ValuePath) => {
    const element = row.querySelector(`[data-path='${keyOf(path)}']`) as HTMLElement;
    hover(element);
    element.click();
  };
  const group = () => document.querySelector('.row-actions:not([hidden])') as HTMLElement | null;
  const menu = () => {
    button('More', group() as HTMLElement).click();
    return [...document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')];
  };
  const entry = (label: string) =>
    menu().find((item) => item.querySelector('.text')?.textContent === label) as HTMLButtonElement;
  return { ...page, row, id, fold, hover, pick, group, menu, entry };
}

it('copy value, path and record', async () => {
  const { session, id, pick, group, entry } = await withRow();
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  const copyText = vi.spyOn(session, 'copyText').mockResolvedValue();
  pick(['user', 'email']);
  button('Copy value', group() as HTMLElement).click();
  expect(copyValue).toHaveBeenLastCalledWith(id, ['user', 'email'], 'value');
  const path = entry('Copy path');
  expect(path.querySelector('.hint')?.textContent).toBe('user.email');
  path.click();
  expect(copyText).toHaveBeenCalledExactlyOnceWith('user.email');
  entry('Copy record as JSON').click();
  expect(copyValue).toHaveBeenLastCalledWith(id, [], 'json');
  expect(copyValue).toHaveBeenCalledTimes(2);
});

it('the whole record has no path', async () => {
  const { hover, entry } = await withRow();
  hover();
  expect(entry('Copy path').disabled).toBe(true);
});

it('no rows, no actions', async () => {
  const { hover, group, session } = await withRow('compact', { lines: false });
  expect(() => hover()).not.toThrow();
  session.emit('frame');
  expect(group()).toBeNull();
});

it('a click on an action of the row picks nothing', async () => {
  const { session, id, fold, hover, group, pick } = await withRow();
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  pick(['n']);
  hover(fold);
  fold.click();
  button('Copy value', group() as HTMLElement).click();
  expect(copyValue).toHaveBeenLastCalledWith(id, ['n'], 'value');
});

it('zoom in', async () => {
  const { session, pick, menu } = await withRow();
  const zoomIn = vi.spyOn(session, 'zoomIn').mockImplementation(() => {});
  const offers = (path: ValuePath) => {
    pick(path);
    const items = menu();
    const found = items.find((item) => item.textContent === 'Zoom in');
    button('More').click(); // closes the menu
    return found;
  };
  const list = offers(['list']);
  expect(list).toBeDefined();
  list?.click();
  expect(zoomIn).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ path: ['list'] }));
  expect(offers(['user', 'email'])).toBeUndefined();
  expect(offers(['empty'])).toBeUndefined();
  expect(offers(['none'])).toBeUndefined();
  expect(offers(['n'])).toBeUndefined();
  expect(offers(['s'])).toBeUndefined();
});

it('a list to zoom into is not copied', async () => {
  const { session, hover, group, entry } = await withRow('lazy');
  const copyValue = vi.spyOn(session, 'copyValue').mockResolvedValue();
  hover();
  button('Copy value', group() as HTMLElement).click();
  expect(copyValue).not.toHaveBeenCalled();
  expect(session.notice).toBe('Zoom in to copy from this list');
  expect(entry('Copy record as JSON').disabled).toBe(true);
});

it('lines that are no values have no actions', async () => {
  for (const kind of ['waiting', 'more', 'syntax-error'] as const) {
    const { hover, group } = await withRow(kind);
    hover();
    expect(group()).toBeNull();
    closePages();
  }
});

it('the actions follow the current line and hide while the wheel turns', async () => {
  const { session, row, group } = await withRow();
  if (session.place) session.place.current = session.view.lineAt(row);
  session.emit('current');
  expect(group()).not.toBeNull();
  vi.useFakeTimers();
  $('viewport').dispatchEvent(new Event('wheel'));
  expect(group()).toBeNull();
  vi.advanceTimersByTime(139);
  expect(group()).toBeNull();
  vi.advanceTimersByTime(1);
  expect(group()).not.toBeNull();
  // They come back when the data view has replaced all that was in the viewport.
  $('viewport').replaceChildren(row);
  session.emit('frame');
  expect(group()).not.toBeNull();
});

it('no control of a later phase', async () => {
  const { hover, menu } = await withRow();
  hover();
  menu();
  const controls = () =>
    [...document.querySelectorAll('button, [role="menuitem"]')].flatMap((control) => [
      control.textContent?.trim(),
      control.getAttribute('aria-label'),
      control.getAttribute('title'),
    ]);
  const later = ['Filter', 'Schema check', 'Bulk edit', 'Save', 'Undo', 'Delete record', 'Edit value'];
  const check = () => {
    for (const name of later) expect(controls()).not.toContain(name);
  };
  check();
  button('More', $('files')).click();
  check();
  $('show-help').click();
  check();
  $('open-files').click();
  check();
});

it('a press on an action does not reach the keys of the records', async () => {
  const { hover, group } = await withRow();
  const keys = vi.fn();
  $('viewport').addEventListener('keydown', keys);
  hover();
  const copy = button('Copy value', group() as HTMLElement);
  for (const key of [' ', 'Enter']) press(key, copy);
  expect(keys).not.toHaveBeenCalled();
  press('ArrowDown', copy);
  expect(keys).toHaveBeenCalledOnce();
});

it('in an object the path starts with the name of the member', async () => {
  const file: SampleFile = { ...sample, kind: 'json', content: [{ key: 'meta', value: RECORD }] };
  const { session, hover, pick, entry } = await withRow('compact', { file });
  const copyText = vi.spyOn(session, 'copyText').mockResolvedValue();
  hover();
  expect(entry('Copy path').querySelector('.hint')?.textContent).toBe('meta');
  pick(['user', 'email']);
  entry('Copy path').click();
  expect(copyText).toHaveBeenCalledExactlyOnceWith('meta.user.email');
});

it('the picked value has the accent outline', async () => {
  const { row, pick } = await withRow();
  pick(['n']);
  expect([...row.querySelectorAll('.picked')].map((value) => value.textContent)).toEqual(['5']);
  const css = await readFile('src/styles/panels.css', 'utf8');
  expect(/\.picked \{([^}]*)\}/.exec(css)?.[1]).toMatch(/outline: 1px solid var\(--accent\)/);
});
