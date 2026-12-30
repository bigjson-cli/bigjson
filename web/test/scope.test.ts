// What narrows a list: of all files in view it is one, and a list inside a file has its own.
import { expect, it } from 'vitest';
import { InScope, Scope } from '../src/scope.ts';

const applied = (text: string, unindexed: string[] = []) => ({ text, highlights: [], unindexed });

it('search and filter stay when another file is in view', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(() => view), new InScope(() => view)];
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
  const [file, inside, other] = [view, null, null].map((shared) => new InScope(() => shared));
  if (!file || !inside || !other) throw new Error('three places');
  file.search = 'Ann';
  expect(inside.search).toBe('');
  inside.search = 'blue';
  inside.filter = applied('size > 3');
  expect([file.search, file.filter]).toEqual(['Ann', null]);
  expect([other.search, other.filter]).toEqual(['', null]);
});

it('a file that becomes one object leaves the others, and comes back to them', () => {
  const view = new Scope();
  let holds = 'list';
  const file = new InScope(() => (holds === 'list' ? view : null));
  file.filter = applied('a == 1', ['a']);
  holds = 'object';
  expect([file.filter, view.filter?.text]).toEqual([null, 'a == 1']);
  file.filter = applied('b == 1');
  holds = 'list';
  expect(file.filter).toEqual(applied('a == 1'));
});

it('the fields without an index are those of each file', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(() => view), new InScope(() => view)];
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
  const [orders, users] = [new Scope()].flatMap((view) => [new InScope(() => view), new InScope(() => view)]);
  if (!orders || !users) throw new Error('two places');
  orders.filter = applied('a == 1', ['a']);
  expect(orders.filter).toBe(orders.filter);
  expect(users.filter).toBe(users.filter);
});

it('a search beside the same filter is another filter', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(() => view), new InScope(() => view)];
  orders.filter = applied('a == 1', ['a']);
  users.filter = { ...applied('a == 1', ['a']), search: 'Ann' };
  expect(orders.filter).toEqual({ ...applied('a == 1'), search: 'Ann' });
});

it('who has applied something new is told, and nobody for the same again', () => {
  const view = new Scope();
  const [orders, users] = [new InScope(() => view), new InScope(() => view)];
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
  const orders = new InScope(() => view);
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
