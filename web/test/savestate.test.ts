// What a session remembers of the places of a tab.
import { describe, expect, it } from 'vitest';
import { TabFile } from '../src/files.ts';
import type { OpenFile, SessionView, SessionWanted } from '../src/protocol/index.ts';
import { placesFor, SESSION_VIEW_MAX_BYTES, viewOf, wantedOf } from '../src/savestate.ts';
import { Scope } from '../src/scope.ts';

const file = (id: number, name: string): TabFile => {
  const info: OpenFile = {
    ...{ id, path: `/${name}`, name, kind: 'json', holds: 'list', size: 1_000, pending: 0, records: 10 },
  };
  return new TabFile(info, 2);
};

/** Shows a container of a file, as the session does. */
function look(tab: TabFile, path: (string | number)[], id = '7'): void {
  const place = tab.placeAt(path, 2);
  place.anchor = { id, line: 1, px: 2.5 };
  place.fraction = 0.25;
  tab.place = place;
}

/** Two files; the second one has 25 lists that were looked at, and was shown first. */
function tabs(): [TabFile, TabFile] {
  const [one, two] = [file(1, 'one.json'), file(2, 'two.json')];
  look(one, []);
  one.place.filter = { text: 'a == 1', highlights: [], unindexed: ['a'] };
  one.place.draft = 'a == 1 and';
  for (let n = 0; n < 25; n++) look(two, ['0', n], String(n));
  two.place.draft = 'only typed';
  look(two, ['0', 10], '10'); // back to an older one
  return [one, two];
}

it('a view of all places', () => {
  const [one, two] = tabs();
  const view = viewOf([one, two], two, [one, two]);
  expect(view).toMatchObject({ active: '/two.json', chosen: ['/one.json', '/two.json'], wanted: {} });
  // The filter is that of the files in view, and not of this one.
  const ofOne = { file: '/one.json', container: [], fraction: 0.25, anchor: { id: '7', line: 1, px: 2.5 } };
  expect(view.places[0]).toEqual(ofOne);
  expect(viewOf([one, two], one)).toMatchObject({
    ...{ active: '/one.json', chosen: ['/one.json'], wanted: { filter: 'a == 1' } },
    places: [{ ...ofOne, filter: 'a == 1' }, ...view.places.slice(1)],
  });
  const inTwo = view.places.slice(1);
  expect(inTwo.map(({ container }) => container[1])).toEqual([
    10, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14, 13, 12, 11, 9, 8, 7, 6, 5,
  ]);
  expect(new Set(inTwo.map((place) => place.file))).toEqual(new Set(['/two.json']));
  expect(JSON.stringify(view)).not.toMatch(/typed|and/);
});

it('an object has a filter of its own, for which the state has room when the lists have none', () => {
  const lists = new Scope();
  const info: OpenFile = { ...file(1, 'one.json').info, holds: 'object' };
  const one = new TabFile(info, 2, lists);
  one.place.filter = { text: '$key == "y"', highlights: [], unindexed: [] };
  const said = (wanted: SessionWanted) => {
    lists.restore(wanted);
    const { chosen, wanted: sent, places } = viewOf([one], one);
    return [chosen, sent, places[0]?.filter];
  };
  expect(said({})).toEqual([undefined, undefined, '$key == "y"']);
  expect(said({ filter: 'a == 1' })).toEqual([['/one.json'], { filter: 'a == 1' }, 'a == 1']);
  expect(said({ search: 'Ann' })).toEqual([['/one.json'], { search: 'Ann' }, undefined]);
  // Beside another file on the screen it is only its own.
  const two = new TabFile(file(2, 'two.json').info, 2, lists);
  lists.restore({ filter: 'a == 1' });
  expect(viewOf([one, two], two).places.map(({ filter }) => filter)).toEqual(['$key == "y"', 'a == 1']);
});

it('an object has a search of its own, with the same room as its filter', () => {
  const lists = new Scope();
  const info: OpenFile = { ...file(1, 'one.json').info, holds: 'object' };
  const one = new TabFile(info, 2, lists);
  const said = (wanted: SessionWanted) => {
    lists.restore(wanted);
    const { chosen, wanted: sent, places } = viewOf([one], one);
    return [chosen, sent, places[0]?.filter, places[0]?.search];
  };
  one.place.filter = { text: '', search: ' red', highlights: [], unindexed: [] };
  expect(said({})).toEqual([undefined, undefined, undefined, ' red']);
  one.place.filter = { text: '$key == "y"', search: ' red', highlights: [], unindexed: [] };
  expect(said({})).toEqual([undefined, undefined, '$key == "y"', ' red']);
  const view = viewOf([one], one);
  // The lists get nothing of it.
  expect(wantedOf(view, '/one.json', () => true)).toEqual({ wanted: {}, others: [] });
  const after = new TabFile(info, 2, new Scope());
  after.restore(view.places, 2);
  expect(after.place).toMatchObject({ search: ' red', filter: { text: '$key == "y"', search: ' red' } });
  expect(after.view.filter).toBeNull();
  expect(viewOf([after], after)).toEqual(view);
  // There is room for one of the file on the screen: that of the lists. The other goes as a whole.
  expect(said({ search: 'Ann' })).toEqual([['/one.json'], { search: 'Ann' }, undefined, undefined]);
  // Beside another file on the screen both are kept.
  const two = new TabFile(file(2, 'two.json').info, 2, lists);
  const { places } = viewOf([one, two], two);
  expect(places[0]).toMatchObject({ file: '/one.json', filter: '$key == "y"', search: ' red' });
  // An object that was only searched, and in which nobody has moved.
  one.place.filter = { text: '', search: ' red', highlights: [], unindexed: [] };
  expect(viewOf([one, two], two).places[0]).toMatchObject({ file: '/one.json', search: ' red' });
});

it('a list that was only searched is kept', () => {
  const one = file(1, 'one.json');
  one.placeAt(['0', 'list'], 2).scope.restore({ search: 'Ann' });
  expect(viewOf([one], one).places).toMatchObject([{ container: [] }, { search: 'Ann' }]);
});

it('the state of a place stays readable', () => {
  const [one, two] = [file(1, 'one.json'), file(2, 'two.json')];
  look(one, []);
  const before = viewOf([one, two], one);
  // Pending work is not kept in a session: neither the editor nor its draft.
  one.place.editor = { id: '7', isNew: false, text: '{"half": ' };
  two.placeAt([], 2).editor = { id: null, isNew: true, text: '{"new": ' };
  const view = viewOf([one, two], one);
  expect(view).toEqual(before);
  expect(view.places).toHaveLength(1);
  expect(JSON.stringify(view)).not.toMatch(/editor|half|new/);
});

it('it comes back as it was', () => {
  const [one, two] = tabs();
  const view = viewOf([one, two], one);
  for (const before of [one, two]) {
    const after = file(9, before.info.name);
    expect(after.restore(placesFor(view, before.info.path), 2)).toBe(true);
    expect(after.place.path).toEqual(before.place.path);
    const places = view.places.filter((place) => place.file === before.info.path);
    expect(placesFor(view, before.info.path)).toEqual(places);
    after.view.restore(before === one ? { filter: 'a == 1' } : {});
    expect(viewOf([after], before === one ? after : null).places).toEqual(places);
  }
  expect(placesFor(view, '/three.json')).toEqual([]);
});

it('a file that nobody has looked at is left out', () => {
  const [one, two] = [file(1, 'one.json'), file(2, 'two.json')];
  expect(viewOf([one, two], one)).toEqual({
    ...{ active: '/one.json', places: [], chosen: ['/one.json'], wanted: {} },
  });
  expect(viewOf([one, two], null)).toEqual({ active: null, places: [] });
  // But the file itself is told when it is what a file shows, and a list was looked at.
  look(two, ['0']);
  two.place = two.placeAt([], 2);
  expect(viewOf([one, two], null).places.map(({ container }) => container)).toEqual([[], ['0']]);
});

it('a query goes with its place', () => {
  const tab = file(1, 'one.json');
  look(tab, ['0']);
  tab.place.query = '$.map(r => r.a)';
  // Nothing but a query.
  tab.place = tab.placeAt(['1'], 2);
  tab.place.query = '$.map(r => r.b)';
  tab.place.queryDraft = '$.map(r => r.b.c)';
  // Nothing but a draft, which stays in the tab.
  tab.place = tab.placeAt(['2'], 2);
  tab.place.queryDraft = 'only typed';
  tab.place = tab.placeAt([], 2);

  const view = viewOf([tab], tab);
  expect(view.places).toEqual([
    { file: '/one.json', container: [], fraction: 0 },
    { file: '/one.json', container: ['1'], query: '$.map(r => r.b)', fraction: 0 },
    {
      ...{ file: '/one.json', container: ['0'], query: '$.map(r => r.a)', fraction: 0.25 },
      anchor: { id: '7', line: 1, px: 2.5 },
    },
  ]);
  expect(JSON.stringify(view)).not.toMatch(/typed|r\.b\.c/);

  const after = file(9, 'one.json');
  expect(after.restore(placesFor(view, '/one.json'), 2)).toBe(true);
  const queries = after.places.map(({ path, query, queryDraft }) => [path, query, queryDraft]);
  expect(queries).toEqual([
    [['0'], '$.map(r => r.a)', ''],
    [['1'], '$.map(r => r.b)', ''],
    [[], null, ''],
  ]);
  expect(viewOf([after], after)).toEqual(view);
});

it('a search goes with its list, and only the applied one', () => {
  const tab = file(1, 'one.json');
  look(tab, ['0']);
  tab.place.filter = { text: '', search: ' red', highlights: [], unindexed: [] };
  tab.place.search = ' red and more';
  const view = viewOf([tab], tab);
  const anchor = { id: '7', line: 1, px: 2.5 };
  expect(view.places).toEqual([
    { file: '/one.json', container: ['0'], search: ' red', fraction: 0.25, anchor },
  ]);
  const after = file(9, 'one.json');
  after.restore(view.places, 2);
  expect(after.place).toMatchObject({ search: ' red', filter: { text: '', search: ' red' }, draft: '' });
  expect(viewOf([after], after)).toEqual(view);

  // With a filter both are there. Without a search none is told.
  after.place.filter = { text: 'a == 1', search: ' red', highlights: [], unindexed: [] };
  expect(viewOf([after], after).places[0]).toMatchObject({ filter: 'a == 1', search: ' red' });
  after.place.filter = { text: 'a == 1', highlights: [], unindexed: [] };
  expect(viewOf([after], after).places[0]).not.toHaveProperty('search');
  // Anybody can have written the state: blanks alone are none.
  after.restore([{ file: '/one.json', container: ['0'], search: '  ', fraction: 0.5 }], 2);
  expect(after.place).toMatchObject({ search: '  ', filter: null });
});

it('a search of whole files is that of the files in view', () => {
  const tab = file(1, 'one.json');
  look(tab, []);
  tab.place.filter = { text: 'a == 1', search: ' red', highlights: [], unindexed: [] };
  const view = viewOf([tab], tab);
  expect(view.wanted).toEqual({ search: ' red', filter: 'a == 1' });
  expect(view.places[0]).toMatchObject({ filter: 'a == 1' });
  expect(view.places[0]).not.toHaveProperty('search');
  // Also while a list inside of the file is on the screen.
  look(tab, ['0']);
  const inside = viewOf([tab], tab);
  expect(inside.wanted).toEqual({ search: ' red', filter: 'a == 1' });
  expect(inside.places.map(({ container, filter }) => [container, filter])).toEqual([
    [['0'], undefined],
    [[], 'a == 1'],
  ]);
  const after = file(9, 'one.json');
  after.restore(view.places, 2);
  expect(after.place.filter).toBeNull();
});

it('the filter of the file is never dropped, or an older bigjson has changed it', () => {
  const tab = file(1, 'one.json');
  tab.place.filter = { text: 'a == 1', highlights: [], unindexed: [] };
  for (let n = 0; n < 25; n++) look(tab, ['0', n]);
  const whole = (view: SessionView) => view.places.filter(({ container }) => container.length === 0);
  expect(viewOf([tab], tab).places).toHaveLength(20);
  expect(whole(viewOf([tab], tab))).toMatchObject([{ filter: 'a == 1' }]);
});

it('what a session wants of the files in view', () => {
  const place = (name: string, more: object) => ({ file: name, container: [], fraction: 0, ...more });
  const places = [
    place('/one.json', { filter: 'a == 1', search: 'x' }),
    place('/two.json', { filter: 'b == 1' }),
    place('/three.json', { filter: 'b == 1' }),
    place('/four.json', { filter: 'a == 1' }),
    { file: '/two.json', container: ['0'], filter: 'c == 1', fraction: 0 },
  ];
  const before: SessionView = { active: '/one.json', places };
  expect(wantedOf(before, '/one.json')).toEqual({
    ...{ wanted: { search: 'x', filter: 'a == 1' }, others: ['b == 1'] },
  });
  expect(wantedOf(before, null)).toEqual({ wanted: {}, others: ['a == 1', 'b == 1'] });
  const wanted = { filter: 'd == 1' };
  expect(wantedOf({ ...before, wanted }, '/one.json')).toEqual({ wanted, others: [] });
});

it('the filter of the file comes before its other lists when there is no room for all', () => {
  const tab = file(1, 'one.json');
  const large = { text: `a ==${'\v'.repeat(1024 * 1024 - 100)}1`, highlights: [], unindexed: [] };
  tab.place.filter = large;
  for (let n = 0; n < 7; n++) {
    look(tab, [String(n)]);
    tab.place.filter = large;
  }
  // The one that is shown takes the first place, and the whole file, looked at first, the second.
  const { places } = viewOf([tab], tab);
  expect(places[0]?.container).toEqual(['6']);
  const last = places.at(-1);
  expect([last?.container, last?.filter?.length]).toEqual([[], large.text.length]);
  expect(places.length).toBeLessThan(7);
});

it('a tree is not named, and its stage only until it is joined', () => {
  const at = { id: '7', line: 1, px: 2.5 };
  const stages = [
    { id: 1, text: '', anchor: at, fraction: 0.25 },
    { id: 4, text: '', fraction: 0.5 },
  ];
  const shown = { file: '/one.json', container: ['0'], filter: 'a > 1', fraction: 0.5, stage: 4 };
  // Nothing but the stage speaks for this one.
  const other = { file: '/one.json', container: ['1'], fraction: 0, stage: 1 };
  const onlyTree = { file: '/one.json', container: ['2'], fraction: 0 };
  const tab = file(1, 'one.json');
  tab.restore(
    [shown, other, onlyTree].map((place) => ({ ...place, stages })),
    2,
  );
  expect(tab.place).toMatchObject({ joins: 4, filter: { text: 'a > 1' }, draft: 'a > 1' });
  expect(viewOf([tab], tab).places).toEqual([shown, other]);
  tab.place.joins = null;
  const { stage: _, ...joined } = shown;
  expect(viewOf([tab], tab).places).toEqual([joined, other]);
});

it('of many lists the newest are named', () => {
  const tab = file(1, 'one.json');
  // The last one is shown, so the newest comes first: 0, 1, 2 …
  for (let n = 24; n >= 0; n--) look(tab, ['0', n], String(n));
  const numbers = viewOf([tab], tab).places.map(({ container }) => container[1]);
  expect(numbers).toEqual(Array.from({ length: 20 }, (_, n) => n));
});

it('a stage that is not in the tree is not on the screen', () => {
  const place = { file: '/one.json', container: [], fraction: 0.5 };
  const stages = [{ id: 1, text: 'a == 1', fraction: 0 }];
  for (const more of [{ stage: 9 }, { stage: 9, stages }, { stage: 9, filter: 'a == 1' }]) {
    const tab = file(1, 'one.json');
    tab.restore([{ ...place, ...more }], 2);
    tab.view.restore('filter' in more ? { filter: more.filter } : {});
    expect(tab.place.joins).toBeNull();
    expect(tab.place.filter?.text).toBe('filter' in more ? 'a == 1' : undefined);
    expect(viewOf([tab], tab).places[0]).not.toHaveProperty('stage');
  }
});

describe('a save fits into a message', () => {
  // Each of these blanks takes six bytes in JSON.
  const text = `a ==${'\v'.repeat(1024 * 1024 - 100)}1`;
  /** A file with lists that were looked at, the last one of them last. */
  const withLists = (id: number, name: string, large: readonly boolean[]) => {
    const tab = file(id, name);
    for (const [n, isLarge] of large.entries()) {
      look(tab, [String(n)]);
      if (isLarge) Object.assign(tab.place, { filter: { text, highlights: [], unindexed: [] } });
    }
    return tab;
  };
  const named = (view: SessionView) => view.places.map(({ file, container }) => `${file} ${container[0]}`);
  const bytesOf = (view: SessionView) => new TextEncoder().encode(JSON.stringify(view)).length;

  it('a file is named with all of its places, or not at all', () => {
    const one = withLists(1, 'one.json', [true, false, true]);
    const two = withLists(2, 'two.json', [true, true, true, false]);
    const three = withLists(3, 'three.json', [false]);
    const view = viewOf([one, two, three], two);
    expect(bytesOf(view)).toBeLessThan(SESSION_VIEW_MAX_BYTES);
    // The two large ones of the first file fit, too.
    expect(named(view).filter((name) => name.startsWith('/one'))).toHaveLength(3);
    // In the first file they do not, and in the last one nothing is large.
    const more = viewOf([withLists(4, 'four.json', [true, true, true]), two, three], two);
    expect(named(more)).toEqual([
      '/two.json 3',
      '/two.json 2',
      '/two.json 1',
      '/two.json 0',
      '/three.json 0',
    ]);
  });

  it('of the file on the screen, the list on it comes first, and what has no room is left out', () => {
    const lists = [false, ...Array.from({ length: 7 }, () => true), false, true];
    const view = viewOf([withLists(1, 'one.json', lists)], null);
    expect(view.places).toEqual([]); // nothing is on the screen
    const tab = withLists(1, 'one.json', lists);
    expect(named(viewOf([tab], tab))).toEqual([9, 8, 7, 6, 5, 4, 0].map((n) => `/one.json ${n}`));
  });
});

it('the file on the screen comes first also when it stands last', () => {
  const text = `a ==${'\v'.repeat(1024 * 1024 - 100)}1`;
  const tabs = ['one.json', 'two.json'].map((name, at) => {
    const tab = file(at + 1, name);
    for (let n = 0; n < 4; n++) {
      look(tab, [String(n)]);
      Object.assign(tab.place, { filter: { text, highlights: [], unindexed: [] } });
    }
    return tab;
  }) as [TabFile, TabFile];
  const [, two] = tabs;
  // The newest list is shown first, whatever has room.
  two.place = two.placeAt(['1'], 2);
  const { places } = viewOf(tabs, two);
  expect(places.map(({ file, container }) => `${file} ${container[0]}`)).toEqual([
    ...['/two.json 1', '/two.json 3', '/two.json 2', '/two.json 0'],
  ]);
});

it('the field of a search is kept with it', () => {
  const searchIn = { path: 'colour' };
  const lists = new Scope();
  const one = new TabFile(file(1, 'one.json').info, 2, lists);
  lists.restore({ search: 'red', searchIn });
  expect(viewOf([one], one).wanted).toEqual({ search: 'red', searchIn });
  // Also while nothing is typed: the page comes back as it was.
  lists.restore({ searchIn });
  expect(viewOf([one], one).wanted).toEqual({ searchIn });

  const inside = one.placeAt(['0', 'list'], 2);
  inside.scope.restore({ search: 'Ann', searchIn });
  const [, saved] = viewOf([one], one).places;
  expect(saved).toMatchObject({ search: 'Ann', searchIn });
  inside.scope.restore({ searchIn });
  const { places } = viewOf([one], one);
  expect(places[1]).toMatchObject({ container: ['0', 'list'], searchIn });
  expect(places[1]).not.toHaveProperty('search');

  const after = file(9, 'one.json');
  after.restore(places, 2);
  expect(after.placeAt(['0', 'list'], 2).searchIn).toEqual(searchIn);
});

it('the field of an object is kept as its search is', () => {
  const info: OpenFile = { ...file(1, 'one.json').info, holds: 'object' };
  const one = new TabFile(info, 2, new Scope());
  for (const narrows of [{ searchIn: { key: 'archive' } }, { search: 'red', searchIn: { path: 'colour' } }]) {
    one.place.scope.restore(narrows);
    const view = viewOf([one], one);
    expect(view.places).toMatchObject([{ container: [], ...narrows }]);
    const after = new TabFile(info, 2, new Scope());
    after.restore(view.places, 2);
    expect(after.place.scope).toMatchObject(narrows);
  }
});
