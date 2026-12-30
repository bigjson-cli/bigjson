// @vitest-environment happy-dom
// The menu with the three dots: what it offers, what closes it, and what stays open.
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { ViewCount } from '../src/protocol/index.ts';
import type { Session } from '../src/session.ts';
import * as bulkEdit from '../src/texts/bulk_edit.ts';
import * as layout from '../src/texts/layout.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, until } from './backend.ts';
import { closeBars, filterBy, openBar } from './bar-page.ts';
import { press } from './panels-page.ts';
import { fileOf } from './view.ts';

const [events] = SAMPLE_FILES as [SampleFile];

afterEach(() => {
  closeBars();
  vi.restoreAllMocks();
});

const thousand = () => fileOf(Array.from({ length: 1_000 }, (_, at) => `{"n":${at}}`));

const more = () => $('view-menu');
const menu = () => document.querySelector<HTMLElement>('.view-menu');
/** An entry by the words with which it begins. */
function entry(name: string): HTMLButtonElement {
  const found = [...(menu()?.querySelectorAll('button') ?? [])].find(
    (it) => !it.closest('[hidden]') && it.textContent?.startsWith(name),
  );
  if (!found) throw new Error(`There is no entry ${name}.`);
  return found;
}
const isOff = (name: string) => entry(name).getAttribute('aria-disabled') === 'true';
const hint = (name: string) => entry(name).querySelector('.hint')?.textContent;
const checked = () =>
  [...(menu()?.querySelectorAll('.levels [aria-checked="true"]') ?? [])].map((it) => it.textContent);
const shown = () =>
  [...(menu()?.querySelectorAll('button') ?? [])]
    .filter((it) => !it.closest('[hidden]'))
    .map((it) => it.textContent);

/** A message about the count of the view on the screen. */
const told = (session: Session, facts: Partial<ViewCount>) => ({
  ...(session.place?.count as ViewCount),
  ev: 'view.count',
  ...facts,
});

it('the entries without a filter', async () => {
  await openBar({ samples: [events] });
  more().click();
  expect(shown()).toEqual([
    'Export…',
    'Bulk editsearch or filter first',
    ...['1', '2', '3', 'All'],
    'Collapse all',
    layout.colours,
    'Wrap long lines',
  ]);
  expect(isOff('Export…')).toBe(false);
  expect(isOff('Bulk edit')).toBe(true);
  // It is off, and a click opens nothing.
  entry('Bulk edit').click();
  expect(shown()).toHaveLength(9);
});

it('the entries with a filter', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  more().click();
  expect(shown().slice(0, 2)).toEqual(['Export 3 records…', 'Bulk edit 3 records']);
  expect(isOff('Bulk edit')).toBe(false);
  // The menu follows the view while it is open.
  await filterBy(session, 'n == 3');
  expect(shown().slice(0, 2)).toEqual(['Export 1 record…', 'Bulk edit 1 record']);
});

it('the entries when nothing matches', async () => {
  const { session, asked } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 0');
  more().click();
  expect(shown().slice(0, 2)).toEqual(['Export…', 'Bulk edit']);
  expect([isOff('Export…'), isOff('Bulk edit')]).toEqual([true, true]);
  entry('Export…').click();
  expect(asked).toEqual([]);
  expect(menu()).not.toBeNull();
});

it('the entries while it counts', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  more().click();
  backend.push(told(session, { done: false, matched: 0 }));
  expect([isOff('Export…'), isOff('Bulk edit')]).toEqual([true, true]);
  expect(hint('Bulk edit')).toBe(viewBar.stillCounting);
  // Something is found: it can be used, and names no number that would be too small.
  backend.push(told(session, { done: false, matched: 2 }));
  expect([isOff('Export…'), isOff('Bulk edit')]).toEqual([false, false]);
  expect(shown().slice(0, 2)).toEqual(['Export…', 'Bulk edit']);
  backend.push(told(session, { done: true, cancelled: true, matched: 2 }));
  expect(shown().slice(0, 2)).toEqual(['Export…', 'Bulk edit']);
  backend.push(told(session, { done: false, cancelled: true, matched: 0 }));
  expect(shown().slice(0, 2)).toEqual(['Export…', 'Bulk edit']);
  expect(isOff('Bulk edit')).toBe(true);
});

it('after a fault nothing is counting any more', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  more().click();
  backend.push(told(session, { done: false, matched: 0 }));
  expect(hint('Bulk edit')).toBe(viewBar.stillCounting);
  backend.push({ ...failure('internal'), view: session.place?.count?.view });
  await until(() => Boolean(session.place?.isBroken), 'the fault');
  expect(hint('Bulk edit')).toBe('');
});

it('nothing can be changed while it is saved, or where nothing may be edited', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  more().click();
  entry('Bulk edit').click();
  expect(shown()).toContain(bulkEdit.setField);
  const canEdit = vi.spyOn(session, 'canEdit', 'get').mockReturnValue(false);
  session.emit('changes');
  expect(shown().some((it) => it?.startsWith('Bulk edit'))).toBe(false);
  canEdit.mockReturnValue(true);
  const { pending } = session.place?.file ?? {};
  Object.assign(session.place?.file as object, { pending: { ...pending, saving: { share: 0 } } });
  session.emit('changes');
  expect(isOff('Bulk edit')).toBe(true);
  expect(shown()).not.toContain(bulkEdit.setField);
});

it('what stays open: the levels, collapse all, and the look', async () => {
  const { session } = await openBar({ samples: [events] });
  const stays = (name: string) => {
    entry(name).focus();
    entry(name).click();
    expect(menu(), name).not.toBeNull();
    expect(document.activeElement, name).toBe(entry(name));
  };
  more().click();
  for (const level of ['1', '3', 'All']) {
    stays(level);
    expect(checked()).toEqual([level]);
  }
  expect(session.place?.folds.depth).toBe(Number.POSITIVE_INFINITY);
  stays('Collapse all');
  expect(session.place?.folds.expanded).toBe(false);
  stays(layout.colours);
  stays('Wrap long lines');
  expect(session.look).toEqual({ wrap: true, colours: false });
  expect(entry(layout.colours).getAttribute('aria-checked')).toBe('false');
  expect(entry('Wrap long lines').getAttribute('aria-checked')).toBe('true');
});

it('the levels: none is pressed while all is collapsed', async () => {
  const { session } = await openBar({ samples: [events] });
  more().click();
  expect(checked()).toEqual([]);
  expect(isOff('Collapse all')).toBe(true);
  entry('2').click();
  expect(checked()).toEqual(['2']);
  expect(isOff('Collapse all')).toBe(false);
  entry('Collapse all').click();
  expect(checked()).toEqual([]);
  expect(isOff('Collapse all')).toBe(true);
  const foldAll = vi.spyOn(session, 'foldAll');
  entry('Collapse all').click();
  expect(foldAll).not.toHaveBeenCalled();
});

it('one record that was opened by hand can be collapsed', async () => {
  const { session } = await openBar({ samples: [events] });
  session.toggleFold({ id: '0', key: '[]', path: [], kind: 'compact' });
  more().click();
  expect(checked()).toEqual([]);
  expect(isOff('Collapse all')).toBe(false);
  entry('Collapse all').click();
  expect(session.place?.folds.isAnyOpen).toBe(false);
  expect(isOff('Collapse all')).toBe(true);
});

it('what closes it: the export and the four changes', async () => {
  const { session, asked } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  more().click();
  entry('Export 3 records…').click();
  expect(menu()).toBeNull();
  const changes = [
    bulkEdit.setField,
    bulkEdit.removeField,
    bulkEdit.renameField,
    bulkEdit.deleteMatches,
  ] as const;
  for (const change of changes) {
    more().click();
    const bulk = entry('Bulk edit');
    expect(bulk.getAttribute('aria-expanded')).toBe('false');
    bulk.click();
    expect(bulk.getAttribute('aria-expanded')).toBe('true');
    entry(change).click();
    expect(menu(), change).toBeNull();
    // From here a dialog gives the focus back to the button.
    expect(document.activeElement).toBe(more());
  }
  expect(asked).toEqual(['export', 'set', 'remove', 'rename', 'delete']);
});

it('the changes go when nothing is found any more, and the focus stays in the menu', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  more().click();
  entry('Bulk edit').click();
  entry(bulkEdit.removeField).focus();
  backend.push(told(session, { matched: 0 }));
  expect(shown()).not.toContain(bulkEdit.removeField);
  expect(document.activeElement).toBe(entry('Bulk edit'));
});

it('Esc closes it, with the focus on the button', async () => {
  await openBar({ samples: [events] });
  more().click();
  expect(more().getAttribute('aria-expanded')).toBe('true');
  expect(document.activeElement).toBe(entry('Export…'));
  press('Escape');
  expect(menu()).toBeNull();
  expect(more().getAttribute('aria-expanded')).toBe('false');
  expect(document.activeElement).toBe(more());
  more().click();
  more().click();
  expect(menu()).toBeNull();
  more().click();
  press('Tab');
  expect(menu()).toBeNull();
});

it('the arrows pass over what is not shown, and stop at what is off', async () => {
  await openBar({ samples: [events] });
  more().click();
  const walked = [];
  for (let at = 0; at < 9; at++) {
    walked.push(document.activeElement?.textContent);
    press('ArrowDown');
  }
  expect(walked).toEqual(shown());
  expect(document.activeElement).toBe(entry('Export…'));
  press('ArrowUp');
  expect(document.activeElement).toBe(entry('Wrap long lines'));
});

it('it closes with the last file', async () => {
  const { session } = await openBar({ samples: [events] });
  more().click();
  await session.closeAll(session.files);
  await until(() => session.place === null, 'the file to go');
  expect(menu()).toBeNull();
});
