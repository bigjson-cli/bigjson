// @vitest-environment happy-dom
// The bar above the records: the search, its count, the two buttons, and the lines below it.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { LineRef, Place } from '../src/files.ts';
import { resetLayers } from '../src/layers.ts';
import type { SearchIn, ViewCount } from '../src/protocol/index.ts';
import type { Session } from '../src/session.ts';
import * as records from '../src/texts/records.ts';
import * as viewBar from '../src/texts/view_bar.ts';
import { failure, until } from './backend.ts';
import { closeBars, filterBy, openBar, viewOf } from './bar-page.ts';
import { settle } from './connect.ts';
import { button, press, text } from './panels-page.ts';
import { fileOf } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(() => {
  closeBars();
  vi.restoreAllMocks();
});

const search = () => $('search') as HTMLInputElement;
const toasts = () => [...document.querySelectorAll('.toast')].map((toast) => toast.textContent);
const isOff = (id: string) =>
  ($(id) as HTMLButtonElement).disabled || $(id).getAttribute('aria-disabled') === 'true';
const isShown = (id: string) => $(id).closest('[hidden]') === null;
const draftOf = (session: Session) => session.draftOf(session.place as Place);
/** What was asked of the search, in order. */
const searches = (session: Session) => vi.spyOn(session, 'setSearch');

function type(value: string): void {
  search().focus();
  search().value = value;
  search().dispatchEvent(new InputEvent('input', { bubbles: true }));
}

/** 1,000 records, of which one has the level `error`. */
const thousand = () =>
  fileOf(Array.from({ length: 1_000 }, (_, at) => `{"n":${at},"level":"${at === 7 ? 'error' : 'info'}"}`));

it('nothing is on at the start', async () => {
  await openBar({ samples: [events] });
  expect(text('search-count')).toBe('');
  expect(['search-clear', 'filter-line', 'place-line'].filter(isShown)).toEqual([]);
  expect(isOff('search') || isOff('filter-button')).toBe(false);
  expect($('filter-button').classList.contains('on')).toBe(false);
  expect($('filter-button').title).toBe('Filter (F)');
  // The check comes with a later release.
  // The schema check comes with Release 3, and its button with it.
  const names = [...$('search-bar').querySelectorAll('button')].map((it) => it.title);
  expect(names).toEqual([
    ...[viewBar.searchEverywhere, viewBar.clearSearch, viewBar.filterHint('F'), viewBar.more],
  ]);
  expect(isShown('search-in')).toBe(false);
});

it('the count in the field', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'level == "error"');
  expect(text('search-count')).toBe('1 match · 0.1%');
  expect($('search-count').getAttribute('aria-busy')).toBe('false');
  await session.setFilter('');
  expect(text('search-count')).toBe('');
});

it('the count climbs, and is gone after a stop', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'level == "error"');
  const told = { ...(session.place?.count as ViewCount), ev: 'view.count', matched: 1_204 };
  backend.push({ ...told, done: false });
  expect(text('search-count')).toBe('1,204 so far');
  expect($('search-count').getAttribute('aria-busy')).toBe('true');
  backend.push({ ...told, done: false, cancelled: true });
  expect(text('search-count')).toBe('');
  expect($('search-count').getAttribute('aria-busy')).toBe('false');
});

it('the count of the view before is not shown beside another filter', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'level == "error"');
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const applied = session.setFilter('n < 10');
  await until(() => backend.requests('view.open').length === 3, 'the request');
  expect(text('search-count')).toBe('');
  backend.release();
  await applied;
  await until(() => text('search-count') === '10 match · 1%', 'the new count');
});

it('a fault of the count shows none', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'level == "error"');
  backend.push({ ...failure('internal'), view: session.place?.count?.view });
  await until(() => Boolean(session.place?.isBroken), 'the fault');
  session.emit('count');
  expect(text('search-count')).toBe('');
});

it('what is typed goes to the session', async () => {
  const { session } = await openBar({ samples: [events] });
  const calls = searches(session);
  type('time');
  type('timed');
  expect(calls.mock.calls).toEqual([['time'], ['timed']]);
  expect(isShown('search-clear')).toBe(true);
});

it('half a character is replaced in the field, and the caret stays', async () => {
  const { session } = await openBar({ samples: [events] });
  const calls = searches(session);
  search().value = 'a\ud83db \u{1f600}c';
  search().setSelectionRange(2, 2);
  search().dispatchEvent(new Event('input', { bubbles: true }));
  expect(search().value).toBe('a\ufffdb \u{1f600}c');
  expect(search().selectionStart).toBe(2);
  expect(calls.mock.calls).toEqual([['a\ufffdb \u{1f600}c']]);
});

it('search keys: Enter applies at once and goes to the records', async () => {
  const { session } = await openBar({ samples: [events] });
  type('timed out');
  const calls = searches(session);
  press('Enter', search());
  expect(calls.mock.calls).toEqual([['timed out', { isNow: true }]]);
  expect(document.activeElement).toBe($('viewport'));
});

it('search keys: Esc empties the field, then goes to the records', async () => {
  const { session } = await openBar({ samples: [events] });
  type('timed out');
  const calls = searches(session);
  press('Escape', search());
  expect(search().value).toBe('');
  expect(calls).toHaveBeenLastCalledWith('', { isNow: true });
  expect(document.activeElement).toBe(search());
  press('Escape', search());
  expect(document.activeElement).toBe($('viewport'));
});

it('a key that belongs to an input method is left alone', async () => {
  const { session } = await openBar({ samples: [events] });
  type('かな');
  const calls = searches(session);
  for (const key of ['Enter', 'Escape']) {
    search().dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, isComposing: true }));
  }
  expect(calls).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(search());
});

it('the button in the field empties it and leaves the caret there', async () => {
  const { session } = await openBar({ samples: [events] });
  type('timed out');
  const calls = searches(session);
  $('search-clear').click();
  expect(search().value).toBe('');
  expect(calls).toHaveBeenLastCalledWith('', { isNow: true });
  expect(document.activeElement).toBe(search());
  expect(isShown('search-clear')).toBe(false);
});

it('a search stays when another file is shown', async () => {
  const { session } = await openBar({ samples: [events, thousand()] });
  type('timed out');
  session.activate(session.files.find((file) => file !== session.active) as never);
  await viewOf(session);
  expect(search().value).toBe('timed out');
  session.activate(session.files.find((file) => file !== session.active) as never);
  await viewOf(session);
  expect(search().value).toBe('timed out');
});

it('news about the filter do not move the caret', async () => {
  const { session } = await openBar({ samples: [events] });
  type('timed out');
  search().setSelectionRange(2, 2);
  session.emit('filter');
  expect(search().selectionStart).toBe(2);
});

it('the second line has the filter on one line, in its colours', async () => {
  const { session, popup } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'level == "a  b"\n  or (\n    n < 3\n  )');
  await until(() => $('filter-applied').children.length > 0, 'the colours');
  expect(isShown('filter-line')).toBe(true);
  expect(text('filter-applied')).toBe('level == "a  b" or (n < 3)');
  const colours = [...$('filter-applied').children].map((it) => [it.textContent, it.className]);
  expect(colours.filter(([, name]) => name)).toEqual([
    ['level', 't-field'],
    ['==', 't-op'],
    ['"a  b"', 't-string'],
    ['or', 't-keyword'],
    ['(', 't-punct'],
    ['n', 't-field'],
    ['<', 't-op'],
    ['3', 't-number'],
    [')', 't-punct'],
  ]);
  $('filter-applied').click();
  expect(popup.opened).toEqual([undefined]);
});

it('a filter whose words cannot be had is shown without colours', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  backend.reply = ({ op }) => (op === 'analyze' ? failure('internal') : undefined);
  await filterBy(session, 'n < 3');
  await settle();
  expect(text('filter-applied')).toBe('n < 3');
  expect($('filter-applied').children).toHaveLength(0);
  backend.reply = () => undefined;
  session.emit('filter');
  await until(() => $('filter-applied').children.length > 0, 'the colours');
});

it('the words of one filter never colour the next', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  await filterBy(session, 'n < 3');
  await filterBy(session, 'level == "info"');
  backend.release();
  await until(() => $('filter-applied').children.length > 0, 'the colours');
  expect(text('filter-applied')).toBe('level == "info"');
});

it('a question that was replaced is asked again', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  let left = 2;
  backend.reply = ({ op }) => (op === 'analyze' && left-- > 0 ? failure('cancelled') : undefined);
  await filterBy(session, 'n < 3');
  await settle();
  // Until then it stands there as it is.
  expect($('filter-applied').className).toContain('plain');
  await until(() => $('filter-applied').children.length > 0, 'the colours');
  expect($('filter-applied').className).not.toContain('plain');
  expect(backend.count('analyze')).toBe(3);
});

it('it takes the words from the draft, when that is the filter', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  const draft = draftOf(session);
  await draft.setText('n < 3');
  await filterBy(session, 'n < 3');
  expect($('filter-applied').children).toHaveLength(5);
  // Only the draft has asked, which wants the tree.
  expect(backend.requests('analyze').filter(({ tree }) => !tree)).toEqual([]);
  // Another draft says nothing about the filter that is applied.
  await draft.setText('n < 4 and n > 1');
  await until(() => $('filter-applied').children.length === 5, 'the colours');
  expect(text('filter-applied')).toBe('n < 3');
});

it('it asks once for one filter', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  await settle();
  for (let at = 0; at < 3; at++) session.emit('filter');
  await settle();
  expect(backend.count('analyze')).toBe(1);
});

it('a long filter is cut, and one that is too long is not asked about', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  const list = (length: number) => `n in [${Array.from({ length }, (_, at) => 100_000 + at).join(', ')}]`;
  await filterBy(session, list(1_000));
  await until(() => $('filter-applied').children.length > 0, 'the colours');
  expect(text('filter-applied').length).toBeLessThan(2_020);
  const asked = backend.count('analyze');
  await filterBy(session, list(4_000));
  await settle();
  expect(backend.count('analyze')).toBe(asked);
  expect(text('filter-applied').length).toBe(2_001);
});

it('one long word is cut too', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, `level == "${'x'.repeat(5_000)}"`);
  await until(() => $('filter-applied').children.length > 0, 'the colours');
  expect(text('filter-applied').length).toBeLessThan(2_020);
});

it('the cross removes the filter and what was not applied', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  const draft = draftOf(session);
  await draft.setText('n < 4');
  await until(() => isShown('filter-differs'), 'the changes');
  $('filter-remove').click();
  await until(() => session.place?.filter === null, 'the filter to go');
  expect(draft.text).toBe('');
  expect(isShown('filter-line')).toBe(false);
  // The popup can take it back.
  await draft.undo();
  expect(draft.text).toBe('n < 4');
});

it('the focus goes to the button when the line goes', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  $('filter-remove').focus();
  $('filter-remove').click();
  await until(() => !isShown('filter-line'), 'the line to go');
  expect(document.activeElement).toBe($('filter-button'));
});

it('changes that are not applied', async () => {
  const { session, popup } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  const draft = draftOf(session);
  await settle();
  expect(isShown('filter-differs')).toBe(false);
  // White space does not count.
  await draft.setText('n  <\n3');
  await settle();
  expect(isShown('filter-differs')).toBe(false);
  await draft.setText('n < 4');
  await until(() => isShown('filter-differs'), 'the changes');
  $('filter-differs').click();
  expect(popup.opened).toEqual([undefined]);
  // The popup says it itself.
  expect(isShown('filter-differs')).toBe(false);
  popup.close();
  expect(isShown('filter-differs')).toBe(true);
  await session.setFilter('n < 4');
  await settle();
  expect(isShown('filter-differs')).toBe(false);
});

it('nothing is said of a draft before it is certain', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  await settle();
  const draft = draftOf(session);
  await settle();
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  const written = draft.setText('n < 4');
  await settle();
  expect(isShown('filter-differs')).toBe(false);
  backend.release();
  await written;
  expect(isShown('filter-differs')).toBe(true);
});

it('a draft without an applied filter has the line too', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await draftOf(session).setText('n < 4');
  expect(isShown('filter-line')).toBe(true);
  expect(isShown('filter-applied')).toBe(false);
  expect(isShown('filter-differs')).toBe(true);
});

it('a search is found, counted, and removed again', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  type('ERROR');
  press('Enter', search());
  await until(() => text('search-count') === '1 match · 0.1%', 'the count');
  // It is no filter.
  expect($('filter-button').classList.contains('on')).toBe(false);
  expect(isShown('filter-line')).toBe(false);
  // The count is not that of the next search, which waits for a pause.
  type('ERRO');
  expect(text('search-count')).toBe('');
  type('ERROR');
  expect(text('search-count')).toBe('1 match · 0.1%');
  press('Escape', search());
  await until(() => session.place?.filter === null, 'all records');
  expect(text('search-count')).toBe('');
});

it('blanks alone are no search', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  type('  ');
  expect(text('search-count')).toBe('3 match · 0.3%');
});

it('a refusal that no popup shows is a toast, and the filter stays', async () => {
  const { session, popup } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  expect(await session.useCondition('n ==', true)).toBe(false);
  expect(toasts()).toHaveLength(1);
  // Nothing on the screen is old: the records are those of the filter in the line.
  expect(session.place).toMatchObject({ refused: null, filter: { text: 'n < 3' }, isDraft: false });
  // Its text is the draft, where it can be mended.
  expect(session.place?.filterDraft?.text).toBe('n < 3 and n ==');
  await until(() => isShown('filter-differs'), 'the changes');
  // Another one does not take the place of that.
  resetLayers();
  expect(await session.useCondition('n !=', false)).toBe(false);
  expect(toasts()).toHaveLength(1);
  expect(session.place?.filterDraft?.text).toBe('n < 3 and n ==');
  // The popup says why itself, and nobody says it again when it closes.
  resetLayers();
  popup.open();
  expect(await session.setFilter('n >')).toBe(false);
  expect(session.place?.refused).not.toBeNull();
  popup.close();
  expect(session.place?.refused).toBeNull();
  expect(toasts()).toEqual([]);
});

it('a long reason of a refusal is cut', async () => {
  const { session, backend } = await openBar({ samples: [thousand()] });
  backend.reply = ({ op }) => (op === 'view.open' ? failure('filter', 'x'.repeat(5_000)) : undefined);
  expect(await session.useCondition('n == 1', false)).toBe(false);
  expect(toasts()).toEqual([`${'x'.repeat(300)}…`]);
});

it('who closes the popup calls a filter back that is on its way', async () => {
  const { session, backend, popup } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  popup.open();
  backend.reply = ({ op }) => (op === 'view.open' ? 'hold' : undefined);
  const applied = session.setFilter('n < 5');
  await until(() => session.place?.applying === 'n < 5', 'the request');
  popup.close();
  expect(session.place?.applying).toBeNull();
  backend.release();
  expect(await applied).toBe(false);
  expect(session.place?.filter?.text).toBe('n < 3');
});

it('a record shown in context stays where it is when the line above goes', async () => {
  const { session } = await openBar({ samples: [thousand()] });
  await filterBy(session, 'n < 3');
  await draftOf(session).setText('n < 3');
  const top = () => ({ top: isShown('filter-line') ? 134 : 100 });
  vi.spyOn(session.view, 'elementOf').mockReturnValue({ getBoundingClientRect: top } as never);
  const update = vi.spyOn(session.view, 'update');
  let id = '';
  session.place?.windows?.seek({ fraction: 0 }, 1, (record) => {
    id = record?.id ?? '';
  });
  await until(() => id !== '', 'a record');
  const line: LineRef = { id, key: '[]', path: [], kind: 'compact' };
  await session.showInContext(line);
  expect(isShown('filter-line')).toBe(false);
  expect(update).toHaveBeenLastCalledWith(expect.any(Function), line, 34);
});

it('the buttons say what is on', async () => {
  const { session, popup } = await openBar({ samples: [thousand()] });
  const filter = $('filter-button');
  expect(filter.getAttribute('aria-expanded')).toBe('false');
  filter.click();
  expect(popup.isOpen).toBe(true);
  expect(filter.getAttribute('aria-expanded')).toBe('true');
  filter.click();
  expect(popup.isOpen).toBe(false);
  expect(filter.getAttribute('aria-expanded')).toBe('false');
  await filterBy(session, 'n < 3');
  expect(filter.classList.contains('on')).toBe(true);
  await session.setFilter('');
  expect(filter.classList.contains('on')).toBe(false);
});

/** What the field says of itself: its name for a reader, and its words when it is empty. */
const saidOfSearch = () => [search().getAttribute('aria-label'), search().placeholder];

it('an object container has a search, a filter and the menu of its lists', async () => {
  const { session } = await openBar({ samples: [orders] });
  expect(['search', 'filter-button'].map(isOff)).toEqual([false, false]);
  expect(search().readOnly).toBe(false);
  expect(saidOfSearch()).toEqual([viewBar.searchInObject, viewBar.searchInObject]);
  // Also at the root, where the file is the object.
  expect(isShown('place-line')).toBe(true);
  expect(text('crumbs')).toBe('orders.json');
  await until(() => isShown('zoom-into'), 'the lists');
  // The button says one word, and its tooltip what it does.
  expect([$('zoom-into').textContent, $('zoom-into').title]).toEqual([viewBar.zoom, viewBar.zoomInto]);
  $('zoom-into').click();
  expect($('zoom-into').getAttribute('aria-expanded')).toBe('true');
  const items = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  const members = session.place?.profile?.members ?? [];
  const inside = members.filter(({ type }) => type === 'array' || type === 'object');
  expect(inside.length).toBeGreaterThan(0);
  expect(inside.length).toBeLessThan(members.length);
  expect(items.map((item) => item.querySelector('.text')?.textContent)).toEqual(inside.map(({ key }) => key));
  const list = inside.findIndex(({ key }) => key === 'orders');
  const { id, children } = inside[list] as (typeof inside)[number];
  expect(items[list]?.querySelector('.hint')?.textContent).toBe(records.itemCount(children as number));
  // An object has keys, not items.
  const object = inside.findIndex(({ type }) => type === 'object');
  const keys = inside[object]?.children as number;
  expect(items[object]?.querySelector('.hint')?.textContent).toBe(records.keyCount(keys));
  const zoomTo = vi.spyOn(session, 'zoomTo');
  items[list]?.click();
  expect(zoomTo).toHaveBeenCalledExactlyOnceWith([id], 'orders');
  await viewOf(session);
  expect(['search', 'filter-button'].map(isOff)).toEqual([false, false]);
  expect(saidOfSearch()).toEqual([viewBar.searchName, viewBar.search]);
  expect(isShown('zoom-into')).toBe(false);
});

describe('a search and an object', () => {
  /** One object with the list `orders` in it. */
  const orders: SampleFile = {
    ...{ dir: '/', name: 'orders.json', kind: 'json', sizeLabel: '' },
    content: [
      { key: 'by', value: '"Ann"' },
      { key: 'count', value: '2' },
      { key: 'orders', value: '[{"a":1},{"b":2}]' },
    ],
  };
  const field = () => [search().value, isShown('search-clear')];
  const open = (session: Session, isDocument: boolean) => {
    const file = session.files.find(({ info }) => (info.name === 'orders.json') === isDocument);
    session.activate(file as never);
  };
  const isCounted = (session: Session) =>
    until(() => Boolean(session.place?.count?.done && text('search-count')), 'the count');

  it('it finds the members, and the count is that of them', async () => {
    const { session } = await openBar({ samples: [orders] });
    type('ann');
    expect(text('search-count')).toBe('');
    await until(() => session.place?.filter?.search === 'ann', 'the search');
    await isCounted(session);
    expect(text('search-count')).toBe('1 match · 33.3%');
    // The count of before is not said of what is typed now.
    type('ann b');
    expect(text('search-count')).toBe('');
    press('Escape', search());
    expect(field()).toEqual(['', false]);
    await until(() => session.place?.filter === null, 'all members');
    expect(text('search-count')).toBe('');
  });

  it('the count climbs as in a list', async () => {
    const { session, backend } = await openBar({ samples: [orders] });
    await session.setSearch('ann', { isNow: true });
    await isCounted(session);
    const told = { ...(session.place?.count as ViewCount), ev: 'view.count', matched: 1_204 };
    backend.push({ ...told, done: false });
    expect(text('search-count')).toBe('1,204 so far');
  });

  it('Enter looks at once and goes to the records', async () => {
    const { session } = await openBar({ samples: [orders] });
    const calls = searches(session);
    type('ann');
    press('Enter', search());
    expect(calls).toHaveBeenLastCalledWith('ann', { isNow: true });
    expect(document.activeElement).toBe($('viewport'));
  });

  it('a search that is too long is refused', async () => {
    const { session } = await openBar({ samples: [orders] });
    await session.setSearch('ann', { isNow: true });
    const tell = vi.spyOn(session, 'tell');
    await session.setSearch('x'.repeat(50_001), { isNow: true });
    expect(tell).toHaveBeenCalledWith(viewBar.searchTooLong);
    expect(session.place?.filter?.search).toBe('ann');
  });

  it('the text stays between an object and a list, and the count is that of the file', async () => {
    const { session } = await openBar({ samples: [thousand(), orders] });
    open(session, false);
    await viewOf(session);
    await session.setSearch('ann', { isNow: true });
    open(session, true);
    // At once, also before the view of the object is open. What is said of the field is about the keys.
    expect([...field(), ...saidOfSearch(), text('search-count')]).toEqual([
      ...['ann', true],
      ...[viewBar.searchInObject, viewBar.searchInObject, ''],
    ]);
    await isCounted(session);
    expect(text('search-count')).toBe('1 match · 33.3%');
    await session.setSearch('error', { isNow: true });
    open(session, false);
    expect([...field(), ...saidOfSearch()]).toEqual([
      ...['error', true],
      ...[viewBar.searchName, viewBar.search],
    ]);
    await isCounted(session);
    expect(session.place?.filter?.search).toBe('error');
    expect(text('search-count')).toBe('1 match · 0.1%');
  });

  it('the field of the search says the same in both', async () => {
    const { session } = await openBar({ samples: [thousand(), orders] });
    open(session, true);
    await session.setSearch('ann', { isNow: true, searchIn: { key: 'by' } });
    const said = () => [$('search-in').textContent, search().placeholder];
    const inBoth = said();
    open(session, false);
    await isCounted(session);
    expect(said()).toEqual(inBoth);
    expect(inBoth).toEqual(['by', 'Search in by']);
  });

  it('an object and a list in it each have their own', async () => {
    const { session } = await openBar({ samples: [orders] });
    await until(() => isShown('zoom-into'), 'the lists');
    const member = session.place?.profile?.members?.find(({ key }) => key === 'orders');
    const zoomIn = async () => {
      session.zoomTo([member?.id ?? ''], 'orders');
      await viewOf(session);
    };
    await session.setSearch('ann', { isNow: true });
    await zoomIn();
    expect(field()).toEqual(['', false]);
    await session.setSearch('a', { isNow: true });
    session.up();
    await viewOf(session);
    expect(field()).toEqual(['ann', true]);
    await zoomIn();
    expect(field()).toEqual(['a', true]);
  });
});

it('an object can be filtered by its names', async () => {
  const { session } = await openBar({ samples: [orders] });
  await filterBy(session, '$key == "orders"');
  expect(isShown('filter-line')).toBe(true);
  expect(isOff('filter-applied')).toBe(false);
  expect(text('search-count')).toBe('1 match · 33.3%');
});

it('the breadcrumb leads back, and has the focus while it is there', async () => {
  const { session } = await openBar({ samples: [orders] });
  await until(() => isShown('zoom-into'), 'the lists');
  const member = session.place?.profile?.members?.find(({ key }) => key === 'orders');
  session.zoomTo([member?.id ?? ''], 'orders');
  await viewOf(session);
  const crumbs = () => [...$('crumbs').querySelectorAll('button')];
  expect(crumbs().map((crumb) => crumb.textContent)).toEqual(['orders.json', 'orders']);
  expect(crumbs().map((crumb) => crumb.getAttribute('aria-current'))).toEqual([null, 'true']);
  const zoomTo = vi.spyOn(session, 'zoomTo');
  crumbs()[1]?.click();
  expect(zoomTo).not.toHaveBeenCalled();
  crumbs()[0]?.focus();
  crumbs()[0]?.click();
  expect(zoomTo).toHaveBeenCalledExactlyOnceWith([]);
  await viewOf(session);
  expect(document.activeElement).toBe($('crumbs').querySelector('[aria-current]'));
});

it('the focus goes to the records when the menu of the lists goes', async () => {
  const { session } = await openBar({ samples: [events, orders] });
  session.activate(session.files.find(({ info }) => info.name === 'orders.json') as never);
  await until(() => isShown('zoom-into'), 'the lists');
  $('zoom-into').focus();
  session.activate(session.files.find(({ info }) => info.name !== 'orders.json') as never);
  await viewOf(session);
  expect(document.activeElement).toBe($('viewport'));
});

it('a list at the root has no line for the place', async () => {
  const { session } = await openBar({ samples: [events, orders] });
  session.activate(session.files.find(({ info }) => info.name === 'orders.json') as never);
  await viewOf(session);
  expect(isShown('place-line')).toBe(true);
  $('crumbs').querySelector('button')?.focus();
  session.activate(session.files.find(({ info }) => info.name !== 'orders.json') as never);
  await viewOf(session);
  expect(isShown('place-line')).toBe(false);
  expect(document.activeElement).toBe($('viewport'));
});

it('every control has a name', async () => {
  await openBar({ samples: [orders] });
  expect(search().getAttribute('aria-label')).toBe(viewBar.searchInObject);
  for (const name of [viewBar.clearSearch, viewBar.filterButton, viewBar.removeFilter]) {
    expect(button(name)).toBeTruthy();
  }
});

describe('a search in one field', () => {
  const colours = () =>
    fileOf(Array.from({ length: 30 }, (_, n) => JSON.stringify({ n, colour: ['red', 'blue'][n % 2] })));
  const searchIn = { path: 'colour' };
  const chip = () => $('search-in');
  const open = async (field: SearchIn = searchIn, words = '') => {
    const page = await openBar({ samples: [colours()] });
    await page.session.setSearch(words, { isNow: true, searchIn: field });
    return page;
  };

  it('the field stands before the text, and the empty input and a reader say it', async () => {
    const { session } = await openBar({ samples: [colours()] });
    expect(isShown('search-in')).toBe(false);
    expect(search().hasAttribute('aria-description')).toBe(false);
    await session.setSearch('', { isNow: true, searchIn });
    expect(isShown('search-in')).toBe(true);
    expect([chip().textContent, chip().querySelector('bdi')?.title]).toEqual(['colour', 'colour']);
    expect(chip().nextElementSibling).toBe(search());
    expect(search().placeholder).toBe('Search in colour');
    expect(search().getAttribute('aria-description')).toBe('Search in colour');
    const button = $('search-everywhere');
    expect([button.title, button.getAttribute('aria-label')]).toEqual(Array(2).fill('Search everywhere'));
  });

  it('a long name is cut, and its tooltip has all of it', async () => {
    const name = 'x'.repeat(1_000);
    await open({ path: name });
    expect(chip().textContent).toBe(`${'x'.repeat(200)}…`);
    expect(chip().querySelector('bdi')?.title).toBe(name);
  });

  it('its button goes back to everywhere, with the text, and the focus is in the input', async () => {
    const { session } = await open(searchIn, 'red');
    expect(session.place?.filter).toMatchObject({ search: 'red', searchIn });
    $('viewport').focus();
    $('search-everywhere').click();
    expect(document.activeElement).toBe(search());
    expect([search().value, isShown('search-in')]).toEqual(['red', false]);
    await until(() => session.place?.filter?.searchIn === undefined, 'the search everywhere');
    expect(session.place?.filter?.search).toBe('red');
    expect(search().placeholder).toBe(viewBar.search);
    expect(search().hasAttribute('aria-description')).toBe(false);
  });

  it.each(['Backspace', 'Escape'])('%s in the empty input takes it away', async (key) => {
    const { session } = await open(searchIn, 'red');
    search().focus();
    press(key, search());
    // Of a text a letter goes, or all of it, and the field stays.
    expect(session.place?.searchIn).toEqual(searchIn);
    if (key === 'Backspace') $('search-clear').click();
    expect([search().value, isShown('search-in')]).toEqual(['', true]);
    press(key, search());
    expect(session.place?.searchIn).toBeNull();
    expect(isShown('search-in')).toBe(false);
    expect(document.activeElement).toBe(search());
  });

  it('a Backspace that is held down stops at the field', async () => {
    const { session } = await open();
    search().focus();
    const held = { key: 'Backspace', repeat: true, bubbles: true, cancelable: true };
    search().dispatchEvent(new KeyboardEvent('keydown', held));
    expect(session.place?.searchIn).toEqual(searchIn);
  });

  it('what is typed is looked for in it, and the button in the input keeps it', async () => {
    const { session } = await open();
    type('blue');
    press('Enter', search());
    await until(() => session.place?.filter?.search === 'blue', 'the search');
    expect(session.place?.filter?.searchIn).toEqual(searchIn);
    $('search-clear').click();
    expect(session.place).toMatchObject({ search: '', searchIn });
    expect(isShown('search-in')).toBe(true);
  });

  it('the count of another field is not shown beside one that was refused', async () => {
    const { session, backend } = await open(searchIn, 'red');
    await until(() => text('search-count') !== '', 'the count');
    backend.reply = ({ op }) => (op === 'view.open' ? { ...failure('filter'), link: 0 } : undefined);
    await session.setSearch('red', { isNow: true, searchIn: { path: 'n' } });
    expect(session.place?.filter?.searchIn).toEqual(searchIn);
    expect(text('search-count')).toBe('');
  });

  it('in an object it can be a key, by its name', async () => {
    const { session } = await openBar({ samples: [orders] });
    await session.setSearch('', { isNow: true, searchIn: { key: 'a.b' } });
    expect(chip().textContent).toBe('"a.b"');
    expect([search().placeholder, search().getAttribute('aria-label')]).toEqual([
      ...['Search in "a.b"', viewBar.searchInObject],
    ]);
  });
});
