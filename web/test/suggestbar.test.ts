// @vitest-environment happy-dom
// The strip of suggested conditions and the popover with all of them.
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import type { Field, ProfileGetAnswer, Suggestion, SuggestionGroup } from '../src/protocol/index.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import * as suggested from '../src/texts/suggestions.ts';
import { until } from './backend.ts';
import { closePages, openPage } from './panels-page.ts';
import { fileOf } from './view.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

const suggestion = (
  group: SuggestionGroup,
  text: string,
  share = 0.5,
  field: string | null = 'a',
): Suggestion => ({ group, text, share, field });

const profile = (suggestions: Suggestion[], more: Partial<ProfileGetAnswer> = {}): ProfileGetAnswer => ({
  fields: [],
  suggestions,
  sampled: 100,
  whole: false,
  ...more,
});

const few = () => fileOf(Array.from({ length: 10 }, (_, n) => JSON.stringify({ a: n })));

const withProfile = (answer: ProfileGetAnswer, sample: SampleFile = few()) =>
  openPage({ samples: [sample] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? answer : undefined);
  });

const chips = () => [...$('chips').querySelectorAll<HTMLButtonElement>('button.chip')];
const conditions = () => chips().filter((chip) => !chip.classList.contains('more'));
const textOf = (chip: Element) => chip.querySelector('.text')?.textContent;
const estimateOf = (chip: Element) => chip.querySelector('.est')?.textContent;
const shown = () => until(() => chips().length > 0, 'the chips');
const popover = () =>
  document.querySelector<HTMLElement>(`.popover[aria-label="${suggested.allSuggestions}"]`);
const click = (element: Element | null | undefined, shiftKey = false) =>
  element?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, shiftKey }));

/** Twelve values, three missing fields, one broken line: in the order of the groups. */
const MANY = [
  ...Array.from({ length: 12 }, (_, i) => suggestion('values', `a == ${i}`)),
  ...Array.from({ length: 3 }, (_, i) => suggestion('missing', `missing(f${i})`)),
  suggestion('broken', '$valid == false', 0.01, null),
];

it('at most fourteen, one group in turn', async () => {
  await withProfile(profile(MANY));
  await shown();
  expect(conditions()).toHaveLength(14);
  expect(conditions().slice(0, 7).map(textOf)).toEqual([
    'a == 0',
    'missing(f0)',
    '$valid == false',
    'a == 1',
    'missing(f1)',
    'a == 2',
    'missing(f2)',
  ]);
  expect(chips().at(-1)?.textContent).toBe(suggested.moreSuggestions);
  expect(conditions()[0]?.title).toBe(filterBar.clickToUse);
});

it('more shows all by group', async () => {
  await withProfile(profile(MANY));
  await shown();
  click(chips().at(-1));
  const sections = [...(popover()?.querySelectorAll('section') ?? [])];
  expect(sections.map((section) => section.querySelector('h3')?.textContent)).toEqual([
    suggested.values,
    suggested.missingFields,
    suggested.brokenLines,
  ]);
  expect(sections.map((section) => section.querySelectorAll('button.example').length)).toEqual([12, 3, 1]);
  // The arrow keys walk them.
  expect(document.activeElement).toBe(popover()?.querySelector('button.example'));
});

it('a share below a tenth of a percent is a count', async () => {
  await withProfile(profile([suggestion('values', 'a == 1', 0.0005)]), events);
  await shown();
  await until(() => estimateOf(conditions()[0] as Element) === '≈500', 'the count');
});

it('an exact share has no sign', async () => {
  const both = [suggestion('values', 'a == 1', 0.5), suggestion('values', 'a == 2', 0.0005)];
  await withProfile(profile(both, { whole: true, sampled: 4_000 }));
  await shown();
  expect(conditions().map(estimateOf)).toEqual(['50%', '2']);
  closePages();
  await withProfile(profile(both, { sampled: 4_000 }));
  await shown();
  expect(conditions().map(estimateOf)).toEqual(['≈50%', '≈2']);
});

it('an estimated p95 has the sign', async () => {
  const field: Field = {
    path: 'a',
    inArray: false,
    presence: 1,
    types: [{ type: 'integer', share: 1 }],
    top: [],
    numbers: { min: '0', median: '4', p95: '9', max: '9', estimated: true },
  };
  const all = [suggestion('numbers', 'a > 9', 0.05), suggestion('numbers', 'a == 0', 0.1)];
  await withProfile(profile(all, { whole: true, sampled: 10, fields: [field] }));
  await shown();
  expect(conditions().map(estimateOf)).toEqual(['≈5%', '10%']);
});

it('the strip folds and stays folded', async () => {
  const { session, backend } = await withProfile(profile(MANY));
  const fold = $('fold-strip');
  const state = () => [
    $('suggest').classList.contains('closed'),
    fold.getAttribute('aria-expanded'),
    fold.title,
  ];
  expect(state()).toEqual([false, 'true', suggested.hideSuggestions]);
  fold.click();
  expect(state()).toEqual([true, 'false', suggested.showSuggestions]);
  await until(() => backend.count('prefs.set') === 1, 'the preference');
  expect(backend.requests('prefs.set')[0]).toMatchObject({ key: 'stripFolded', value: true });
  expect(session.isStripFolded).toBe(true);
  closePages();
  await openPage({ samples: [few()] }, (next) => {
    next.reply = ({ op }) =>
      op === 'prefs.get'
        ? { theme: null, wrap: false, colours: true, depth: 2, stripFolded: true, history: [], queries: [] }
        : undefined;
  });
  expect($('suggest').classList.contains('closed')).toBe(true);
  expect($('fold-strip').getAttribute('aria-expanded')).toBe('false');
});

it('an object offers to zoom', async () => {
  const { session } = await openPage({ samples: [orders] });
  await shown();
  const zooms = () => chips().filter((chip) => chip.textContent?.endsWith(suggested.zoomIn));
  const members = session.place?.profile?.members?.filter(
    ({ type }) => type === 'array' || type === 'object',
  );
  expect(members?.length).toBeGreaterThan(0);
  expect(zooms().map((chip) => [textOf(chip), estimateOf(chip)])).toEqual(
    members?.map(({ key, children }) => [key, suggested.itemsZoomIn(children ?? 0)]),
  );
  // The suggestions come after them.
  const others = conditions().filter((chip) => !zooms().includes(chip));
  expect(others.length).toBeGreaterThan(0);
  expect(chips().indexOf(others[0] as HTMLButtonElement)).toBe(zooms().length);
  const at = members?.findIndex(({ key }) => key === 'orders') ?? -1;
  click(zooms()[at]);
  expect(session.place?.crumbs.map(({ label }) => label)).toEqual(['orders.json', 'orders']);
});

it('waits for the sample', async () => {
  await openPage({ samples: [few()] }, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? 'hold' : undefined);
  });
  expect($('chips').textContent).toBe(suggested.readingSample);
});

it('a chip is applied, with shift added', async () => {
  const { session } = await withProfile(profile([suggestion('values', 'a == 1')]));
  const set = vi.spyOn(session, 'setFilter');
  const use = vi.spyOn(session, 'useCondition');
  await shown();
  click(conditions()[0]);
  expect(set).toHaveBeenLastCalledWith('a == 1');
  await until(() => session.place?.filter?.text === 'a == 1', 'the filter');
  click(conditions()[0], true);
  expect(use).toHaveBeenLastCalledWith('a == 1', true);
  // From the popover it goes the same way, and the popover closes.
  click(chips().at(-1));
  click(popover()?.querySelector('button.example'));
  expect(popover()).toBeNull();
  expect(set).toHaveBeenLastCalledWith('a == 1');
});

it('very many suggestions are cut', async () => {
  const long = `a == "${'x'.repeat(1_000_000)}"`;
  const all = [
    suggestion('values', long),
    ...Array.from({ length: 100_000 }, (_, i) => suggestion('values', `a == ${i}`)),
  ];
  const { session } = await withProfile(profile(all));
  const set = vi.spyOn(session, 'setFilter').mockResolvedValue(true);
  await shown();
  expect(conditions()).toHaveLength(14);
  expect($('chips').textContent?.length).toBeLessThan(2_000);
  click(conditions()[0]);
  expect(set).toHaveBeenLastCalledWith(long);
  click(chips().at(-1));
  expect(popover()?.querySelectorAll('button.example')).toHaveLength(1_000);
  expect(popover()?.textContent).toContain(suggested.notListed(99_001));
});

it('every group has its share of the popover', async () => {
  const all = [
    ...Array.from({ length: 100_000 }, (_, i) => suggestion('values', `a == ${i}`)),
    suggestion('missing', 'missing(a)'),
    suggestion('missing', 'missing(b)'),
    ...Array.from({ length: 5_000 }, (_, i) => suggestion('numbers', `a > ${i}`)),
    suggestion('broken', '$valid == false', 0.01, null),
  ];
  await withProfile(profile(all));
  await shown();
  click(chips().at(-1));
  const sections = [...(popover()?.querySelectorAll('section') ?? [])];
  expect(
    sections.map((section) => [
      section.querySelector('h3')?.textContent,
      section.querySelectorAll('button.example').length,
    ]),
  ).toEqual([
    [suggested.values, 499],
    [suggested.missingFields, 2],
    [suggested.numbers, 498],
    [suggested.brokenLines, 1],
  ]);
  expect(popover()?.textContent).toContain(suggested.notListed(104_003));
});
