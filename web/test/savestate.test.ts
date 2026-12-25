// What a session remembers of the places of a tab.
import { expect, it } from 'vitest';
import { TabFile } from '../src/files.ts';
import type { OpenFile, Stage } from '../src/protocol/index.ts';
import { placesFor, SESSION_VIEW_MAX_BYTES, viewOf } from '../src/savestate.ts';

const file = (id: number, name: string): TabFile => {
  const info: OpenFile = {
    ...{ id, path: `/${name}`, name, kind: 'json', size: 1_000, pending: 0, records: 10 },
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
  const view = viewOf([one, two], two);
  expect(view.active).toBe('/two.json');
  expect(view.places[0]).toEqual({
    ...{ file: '/one.json', container: [], filter: 'a == 1', fraction: 0.25 },
    anchor: { id: '7', line: 1, px: 2.5 },
  });
  const inTwo = view.places.slice(1);
  expect(inTwo.map(({ container }) => container[1])).toEqual([
    10, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14, 13, 12, 11, 9, 8, 7, 6, 5,
  ]);
  expect(new Set(inTwo.map((place) => place.file))).toEqual(new Set(['/two.json']));
  expect(JSON.stringify(view)).not.toMatch(/typed|and/);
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
    expect(viewOf([after], null).places).toEqual(places);
  }
  expect(placesFor(view, '/three.json')).toEqual([]);
});

it('a file that nobody has looked at is left out', () => {
  const [one, two] = [file(1, 'one.json'), file(2, 'two.json')];
  expect(viewOf([one, two], one)).toEqual({ active: '/one.json', places: [] });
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
  expect(after.place).toMatchObject({ stages: place.stages, stage: 4, filter: { text: '' }, draft: '' });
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

it('a stage that is not in the tree is not on the screen', () => {
  const place = { file: '/one.json', container: [], fraction: 0.5 };
  const stages = [{ id: 1, text: 'a == 1', fraction: 0 }];
  for (const more of [{ stage: 9 }, { stage: 9, stages }, { stage: 9, filter: 'a == 1' }]) {
    const tab = file(1, 'one.json');
    tab.restore([{ ...place, ...more }], 2);
    expect(tab.place.stage).toBeNull();
    expect(tab.place.filter?.text).toBe('filter' in more ? 'a == 1' : undefined);
    expect(viewOf([tab], tab).places[0]).not.toHaveProperty('stage');
  }
});

it('a save fits into a message', () => {
  // Each of these blanks takes six bytes in JSON.
  const text = `a ==${'\v'.repeat(1024 * 1024 - 100)}1`;
  const names = ['one.json', 'two.json', 'three.json'];
  const [one, two, three] = names.map((name, at) => {
    const tab = file(at + 1, name);
    for (let n = 0; n < 4; n++) {
      look(tab, [String(n)]);
      Object.assign(tab.place, { stages: [{ id: 1, text }], stage: 1 });
    }
    return tab;
  }) as [TabFile, TabFile, TabFile];
  const view = viewOf([one, two, three], two);
  const bytes = new TextEncoder().encode(JSON.stringify(view)).length;
  expect(bytes).toBeGreaterThan(SESSION_VIEW_MAX_BYTES - 7 * 1024 * 1024);
  expect(bytes).toBeLessThan(SESSION_VIEW_MAX_BYTES + 1_000);
  // The file on the screen is there with all of its lists; of each other one, those in front.
  const named = view.places.map(({ file, container }) => `${file} ${container[0]}`);
  const two_ = ['/two.json 3', '/two.json 2', '/two.json 1', '/two.json 0'];
  expect(named).toEqual(['/one.json 3', ...two_]);
});
