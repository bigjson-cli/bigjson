// What narrows a list: of all files in view it is one, and a list inside a file has its own.
import { describe, expect, it } from 'vitest';
import { InScope, Scope } from '../src/scope.ts';

const applied = (text: string, unindexed: string[] = []) => ({ text, highlights: [], unindexed });

it('search and filter stay when another file is in view', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(view), new InScope(view)];
  orders.search = 'Ann';
  orders.draft = 'level ==';
  orders.refused = { message: 'A value is missing' };
  orders.filter = applied('status is missing');
  expect(users).toMatchObject({
    ...{ search: 'Ann', draft: 'level ==', refused: { message: 'A value is missing' } },
    filter: applied('status is missing'),
  });
  users.filter = null;
  users.refused = null;
  expect([orders.filter, orders.refused]).toEqual([null, null]);
});

it('a list inside a file has its own, and the files keep theirs', () => {
  const view = new Scope();
  const [file, inside, other] = [view, undefined, undefined].map((scope) => new InScope(scope));
  if (!file || !inside || !other) throw new Error('three places');
  file.search = 'Ann';
  expect(inside.search).toBe('');
  inside.search = 'blue';
  inside.filter = applied('size > 3');
  expect([file.search, file.filter]).toEqual(['Ann', null]);
  expect([other.search, other.filter]).toEqual(['', null]);
});

it('it is known whether another file has a view of what is applied', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(view), new InScope(view)];
  const known = () => [orders.isShownElsewhere, users.isShownElsewhere];
  expect(known()).toEqual([false, false]);
  orders.filter = applied('a == 1');
  expect(known()).toEqual([false, true]);
  users.filter = applied('a == 1', ['a']);
  expect(known()).toEqual([true, true]);
  // Of another one nobody knows it, nor of one that a session brings.
  users.filter = applied('b == 1');
  expect(known()).toEqual([true, false]);
  view.restore({ filter: 'b == 1' });
  expect(known()).toEqual([false, false]);
});

it('the fields without an index are those of each file', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(view), new InScope(view)];
  orders.filter = applied('a == 1 and b == 2', ['a', 'b']);
  // Its own view has not answered yet.
  expect(users.filter?.unindexed).toEqual([]);
  users.filter = applied('a == 1 and b == 2', ['b']);
  expect(orders.filter?.unindexed).toEqual(['a', 'b']);
  expect(users.filter?.unindexed).toEqual(['b']);
  users.filter = applied('c == 3', ['c']);
  expect(orders.filter).toEqual(applied('c == 3'));
});

it('the same filter is the same object, so that nobody draws it again', () => {
  const [orders, users] = [new Scope()].flatMap((view) => [new InScope(view), new InScope(view)]);
  if (!orders || !users) throw new Error('two places');
  orders.filter = applied('a == 1', ['a']);
  expect(orders.filter).toBe(orders.filter);
  expect(users.filter).toBe(users.filter);
});

it('a search beside the same filter is another filter', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(view), new InScope(view)];
  orders.filter = applied('a == 1', ['a']);
  users.filter = { ...applied('a == 1', ['a']), search: 'Ann' };
  expect(orders.filter).toEqual({ ...applied('a == 1'), search: 'Ann' });
});

it('who has applied something new is told, and nobody for the same again', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(view), new InScope(view)];
  const told: InScope[] = [];
  view.onApplied = (by) => told.push(by);
  orders.filter = applied('a == 1');
  users.filter = applied('a == 1', ['a']);
  expect(told).toEqual([orders]);
  users.filter = null;
  orders.filter = null;
  expect(told).toEqual([orders, users]);
});

it('another session begins with nothing', () => {
  const view = new Scope();
  const orders = new InScope(view);
  let ended = false;
  const timer = setTimeout(() => {}, 1e6);
  orders.pause = { timer, isOpen: Promise.resolve(false), end: () => (ended = true) };
  orders.search = 'Ann';
  orders.draft = 'a';
  orders.filter = applied('a == 1');
  orders.refused = { message: 'no' };
  orders.known = { filter: 'a == 1', words: 'a == 1' };
  view.clear();
  const { search, draft, filter, refused, known, pause, filterDraft } = orders;
  expect([search, draft, filter, refused, known, pause, filterDraft, ended]).toEqual([
    ...['', '', null, null, null, null, null, true],
  ]);
});

describe('the field of the search', () => {
  const searchIn = { path: 'colour' };

  it('is that of all files, and a list inside of one has its own', () => {
    const view = new Scope();
    const [orders, users, inside] = [new InScope(view), new InScope(view), new InScope()];
    orders.searchIn = searchIn;
    expect([users.searchIn, inside.searchIn]).toEqual([searchIn, null]);
    inside.searchIn = { key: 'archive' };
    expect(orders.searchIn).toEqual(searchIn);
  });

  it('makes the same text another search', () => {
    const view = new Scope();
    const one = new InScope(view);
    one.filter = { ...applied(''), search: 'red' };
    one.filter = { ...applied(''), search: 'red', searchIn };
    expect(one.filter).toEqual({ ...applied(''), search: 'red', searchIn });
    expect(view.filter?.searchIn).toEqual(searchIn);
  });

  it('comes back with a session, also without a text', () => {
    const view = new Scope();
    view.restore({ search: 'red', searchIn });
    expect(view).toMatchObject({ search: 'red', searchIn, filter: { search: 'red', searchIn } });
    view.restore({ searchIn });
    expect(view).toMatchObject({ search: '', searchIn, filter: null });
    view.clear();
    expect(view.searchIn).toBeNull();
  });

  it('is left with the text when the program has refused the two', () => {
    const one = new InScope();
    one.filter = { ...applied(''), search: 'red' };
    Object.assign(one, { search: 'blue', searchIn });
    expect(one.nextSearch).toEqual({ search: 'blue', searchIn });
    one.refusedSearch = { search: 'blue', searchIn, message: 'no' };
    expect(one.nextSearch).toEqual({ search: 'red', searchIn: null });
    // The text alone was not refused, and nor was another field.
    one.searchIn = null;
    expect(one.nextSearch).toEqual({ search: 'blue', searchIn: null });
  });

  it('that is refused in one file is asked for in the others, and stays when it is applied there', () => {
    const view = new Scope();
    const [orders, users] = [new InScope(view), new InScope(view)];
    Object.assign(view, { search: 'blue', searchIn });
    orders.refusedSearch = { search: 'blue', searchIn, message: 'no' };
    expect([orders.nextSearch.search, users.nextSearch.search]).toEqual(['', 'blue']);
    users.filter = { ...applied(''), search: 'blue', searchIn };
    expect(orders.nextSearch).toEqual({ search: 'blue', searchIn });
  });
});
