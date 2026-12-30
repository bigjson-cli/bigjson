// What a session remembers of the places of a tab.
import { describe, expect, it } from 'vitest';
import { TabFile } from '../src/files.ts';
import type { OpenFile, SessionView, Stage } from '../src/protocol/index.ts';
import { placesFor, SESSION_VIEW_MAX_BYTES, viewOf, wantedOf } from '../src/savestate.ts';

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
  // Also with more trees than there is room for.
  for (const place of tab.places) if (place.path.length > 0) place.stages = [{ id: 1, text: 'b == 1' }];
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

it('what is saved has the tree', () => {
  const tab = file(1, 'one.json');
  look(tab, ['0'], '70');
  const { place } = tab;
  place.stages = [
    { id: 1, text: 'a == 1', name: 'ones' },
    { id: 4, parent: 1, text: 'b == 2', rest: true },
    { id: 5, text: 'never shown' },
  ];
  place.stage = 4;
  place.filter = { text: '', highlights: [], unindexed: [] };
  place.query = '$.length';
  place.left.set(1, { anchor: { id: '20', line: 2, px: 1 }, fraction: 0.5 });
  // Where it was before it was shown again.
  place.left.set(4, { anchor: { id: '30', line: 0, px: 0 }, fraction: 0.75 });
  place.left.set(null, { anchor: { id: '10', line: 0, px: 0 }, fraction: 0.1 });
  const anchor = { id: '70', line: 1, px: 2.5 };
  const [saved] = viewOf([tab], tab).places;
  expect(saved).toEqual({
    ...{ file: '/one.json', container: ['0'], query: '$.length', anchor, fraction: 0.25, stage: 4 },
    stages: [
      { id: 1, text: 'a == 1', name: 'ones', anchor: { id: '20', line: 2, px: 1 }, fraction: 0.5 },
      { id: 4, parent: 1, text: 'b == 2', rest: true, anchor, fraction: 0.25 },
      { id: 5, text: 'never shown', fraction: 0 },
    ],
  });

  const after = file(9, 'one.json');
  after.restore(placesFor(viewOf([tab], tab), '/one.json'), 2);
  expect(after.place).toMatchObject({ stages: place.stages, stage: null, joins: 4, filter: null, draft: '' });
  expect(after.place.query).toBe('$.length');
  expect(after.place.stages[0]).not.toHaveProperty('fraction');
  expect(viewOf([after], after)).toEqual(viewOf([tab], tab));

  // A tree alone is worth a place, also at the top and where nobody has moved.
  const other = file(2, 'two.json');
  other.placeAt(['1'], 2).stages = [{ id: 1, text: 'a == 1' }];
  expect(viewOf([other], other).places).toEqual([
    { file: '/two.json', container: [], fraction: 0 },
    {
      ...{ file: '/two.json', container: ['1'], fraction: 0 },
      stages: [{ id: 1, text: 'a == 1', fraction: 0 }],
    },
  ]);
});

it('a tree is not dropped for a place', () => {
  const TREE: Stage[] = [{ id: 1, text: 'a == 1' }];
  const shownFirst = (withTree: (n: number) => boolean) => {
    const tab = file(1, 'one.json');
    // The last one is shown, so the newest comes first: 0, 1, 2 …
    for (let n = 24; n >= 0; n--) {
      look(tab, ['0', n], String(n));
      if (withTree(n)) tab.place.stages = TREE;
    }
    return viewOf([tab], tab).places.map(({ container }) => container[1]);
  };
  const numbers = (from: number, to: number) => Array.from({ length: to - from }, (_, at) => from + at);
  expect(shownFirst((n) => n >= 22)).toEqual([...numbers(0, 17), 22, 23, 24]);
  // What the file shows stays, with more trees than there is room for.
  expect(shownFirst((n) => n > 0)).toEqual(numbers(0, 20));
  expect(shownFirst(() => false)).toEqual(numbers(0, 20));
});

it('nor is a tree whose filters were not told', () => {
  const places = Array.from({ length: 25 }, (_, n) => ({
    ...{ file: '/one.json', container: ['0', n], fraction: 0.5 },
    ...(n >= 22 && { stages: [{ id: 1, text: '', fraction: 0 }] }),
  }));
  const tab = file(1, 'one.json');
  tab.restore(places, 2);
  const numbers = viewOf([tab], tab).places.map(({ container }) => container[1]);
  expect(numbers).toEqual([...Array.from({ length: 17 }, (_, n) => n), 22, 23, 24]);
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
  const withLists = (id: number, name: string, trees: readonly boolean[]) => {
    const tab = file(id, name);
    for (const [n, hasTree] of trees.entries()) {
      look(tab, [String(n)]);
      if (hasTree) Object.assign(tab.place, { stages: [{ id: 1, text }], stage: 1 });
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
    // The two trees of the first file fit, too.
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

  it('of the file on the screen, the list on it comes first, and trees last', () => {
    const lists = [false, ...Array.from({ length: 7 }, () => true), false, true];
    const view = viewOf([withLists(1, 'one.json', lists)], null);
    expect(view.places).toEqual([]); // nothing is on the screen
    const tab = withLists(1, 'one.json', lists);
    expect(named(viewOf([tab], tab))).toEqual([9, 8, 7, 6, 5, 4, 0].map((n) => `/one.json ${n}`));
  });

  it('the list on the screen comes before those without a tree', () => {
    const tab = withLists(1, 'one.json', [false, false, false, false, false, false, true]);
    // Together they have no room.
    for (const place of tab.places.filter(({ stages, path }) => stages.length === 0 && path.length > 0)) {
      Object.assign(place, { filter: { text, highlights: [], unindexed: [] } });
    }
    expect(named(viewOf([tab], tab))).toEqual([6, 5, 4, 3, 2].map((n) => `/one.json ${n}`));
  });
});

it('stages whose filters were not told go back as they came', () => {
  const at = { id: '7', line: 1, px: 2.5 };
  const stages = [
    { id: 1, text: '', anchor: at, fraction: 0.25 },
    { id: 4, text: '', fraction: 0.5 },
  ];
  const shown = { file: '/one.json', container: ['0'], filter: 'a > 1', fraction: 0.5, stages, stage: 4 };
  // Nothing but the stages speaks for this one.
  const other = {
    file: '/one.json',
    container: ['1'],
    fraction: 0,
    stages: [{ id: 1, text: '', fraction: 0 }],
  };
  const tab = file(1, 'one.json');
  tab.restore([shown, other], 2);
  // Nobody sees a stage without a filter.
  expect(tab.places.map((place) => place.stages.length)).toEqual([0, 0, 0]);
  expect(tab.place).toMatchObject({ stage: null, joins: 4, filter: { text: 'a > 1' } });
  expect(viewOf([tab], tab).places).toEqual([shown, other]);
});

it('the file on the screen comes first also when it stands last', () => {
  const text = `a ==${'\v'.repeat(1024 * 1024 - 100)}1`;
  const tabs = ['one.json', 'two.json'].map((name, at) => {
    const tab = file(at + 1, name);
    for (let n = 0; n < 4; n++) {
      look(tab, [String(n)]);
      Object.assign(tab.place, { stages: [{ id: 1, text }] });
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
