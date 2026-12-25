// What a session remembers of the places of a tab.
import { expect, it } from 'vitest';
import { TabFile } from '../src/files.ts';
import type { OpenFile } from '../src/protocol/index.ts';
import { placesFor, viewOf } from '../src/savestate.ts';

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
