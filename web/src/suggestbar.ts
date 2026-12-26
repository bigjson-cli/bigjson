// The strip of suggested conditions, and the popover with all of them. In an
// object container it first offers the lists and objects to zoom into.
import { cut } from './completion.ts';
import { $ } from './dom.ts';
import { h, openPopover, say, sayAs } from './doors.ts';
import type { Place } from './files.ts';
import { applyFilter } from './filterbar.ts';
import { formatCount, formatPercent } from './format.ts';
import { arrowKeys, closePopover, togglePopover } from './layers.ts';
import type { Member, ProfileGetAnswer, Suggestion, SuggestionGroup } from './protocol/index.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as suggested from './texts/suggestions.ts';

/** So many conditions are in the strip … */
const IN_STRIP = 14;
/** … and so many in the popover. A wide file can have far more. */
const IN_POPOVER = 1_000;
/** So much of a condition is shown. */
const SHOWN = 200;

/** The headings, in the order in which the groups are offered. */
const GROUPS: [SuggestionGroup, Text][] = [
  ['values', suggested.values],
  ['missing', suggested.missingFields],
  ['types', suggested.typeOutliers],
  ['formats', suggested.formatOutliers],
  ['numbers', suggested.numbers],
  ['empties', suggested.nullsAndEmpties],
  ['broken', suggested.brokenLines],
  ['large', suggested.largeRecords],
];

/**
 * How many records a condition matches, for reading: a percentage, or a count
 * when the share is tiny. `≈` unless the sample holds every record and the
 * condition does not rest on an estimated number.
 */
export function shareWriter(profile: ProfileGetAnswer, total: number): (suggestion: Suggestion) => string {
  const estimated = new Set(profile.fields.filter((f) => f.numbers?.estimated).map((f) => f.path));
  return ({ group, text, share, field }) => {
    // `path > p95`: the sample is whole, but its p95 is not.
    const rests = group === 'numbers' && field !== null && estimated.has(field);
    const exact = profile.whole && !(rests && text.startsWith(`${field} > `));
    const written =
      share < 0.001 ? formatCount(Math.max(1, Math.round(share * total))) : formatPercent(share);
    return exact ? written : `≈${written}`;
  };
}

/** The records of the container, as far as they are known. */
export const totalOf = (place: Place): number => Math.max(place.found, place.profile?.sampled ?? 0);

/**
 * The conditions of each group that the popover lists. When there are too many, the
 * small groups stay whole and the large ones share the rest.
 */
function byGroup(all: readonly Suggestion[]): [Text, Suggestion[]][] {
  const groups = GROUPS.map(([group, title]) => ({
    title,
    items: all.filter((suggestion) => suggestion.group === group),
  })).filter(({ items }) => items.length > 0);
  let room = IN_POPOVER;
  let left = groups.length;
  const takes = new Map<string, number>();
  for (const { title, items } of [...groups].sort((a, b) => a.items.length - b.items.length)) {
    const take = Math.min(items.length, Math.floor(room / left));
    takes.set(title, take);
    room -= take;
    left -= 1;
  }
  return groups.map(({ title, items }) => [title, items.slice(0, takes.get(title))]);
}

/** One of each group in turn. */
function pick(all: readonly Suggestion[]): Suggestion[] {
  const queues = new Map(GROUPS.map(([group]) => [group, [] as Suggestion[]]));
  for (const suggestion of all) {
    const queue = queues.get(suggestion.group);
    if (queue && queue.length < IN_STRIP) queue.push(suggestion);
  }
  const picked: Suggestion[] = [];
  for (let turn = 0; turn < IN_STRIP; turn++) {
    for (const queue of queues.values()) {
      const next = queue[turn];
      if (next && picked.length < IN_STRIP) picked.push(next);
    }
  }
  return picked;
}

export function mountSuggestBar(session: Session): void {
  const strip = $('suggest');
  const list = $('chips');
  const fold = $('fold-strip');
  /** What the chips on screen were made from. */
  let drawn: { place: Place | null; profile: ProfileGetAnswer | null } | null = null;
  /** The estimates on screen: they follow the number of records. */
  let estimates: { element: HTMLElement; suggestion: Suggestion }[] = [];

  const click = (text: string) => (event: MouseEvent) => {
    closePopover();
    void applyFilter(session, text, event.shiftKey);
  };

  function chip(suggestion: Suggestion, write: (suggestion: Suggestion) => string): HTMLElement {
    const element = h('span.est', {}, data(write(suggestion)));
    estimates.push({ element, suggestion });
    return h(
      'button.chip',
      {
        type: 'button',
        title: filterBar.clickToUse,
        onclick: click(suggestion.text),
      },
      h('span.text', {}, data(cut(suggestion.text, SHOWN))),
      element,
    );
  }

  function zoomChip(place: Place, { id, key, children }: Member): HTMLElement {
    const path = place.path.length === 0 ? [id] : [...place.path, key];
    const zoom = children === null ? suggested.zoomIn : suggested.itemsZoomIn(children);
    return h(
      'button.chip',
      { type: 'button', onclick: () => session.zoomTo(path, key) },
      h('span.text', {}, data(cut(key, SHOWN))),
      h('span.est', {}, zoom),
    );
  }

  function render(): void {
    const place = session.place;
    const profile = place?.profile ?? null;
    if (drawn && drawn.place === place && drawn.profile === profile) return;
    drawn = { place, profile };
    estimates = [];
    const hadFocus = list.contains(document.activeElement);
    list.replaceChildren(...(place ? chipsOf(place) : []));
    list.scrollLeft = 0;
    if (hadFocus) list.querySelector<HTMLElement>('button')?.focus();
  }

  function chipsOf(place: Place): HTMLElement[] {
    const { profile } = place;
    if (!profile) return [h('span.side-note', {}, suggested.readingSample)];
    const zooms = (profile.members ?? [])
      .filter(({ type }) => type === 'array' || type === 'object')
      .map((member) => zoomChip(place, member));
    const write = shareWriter(profile, totalOf(place));
    const chips = [...zooms, ...pick(profile.suggestions).map((suggestion) => chip(suggestion, write))];
    if (profile.suggestions.length > 0) {
      const more: HTMLButtonElement = h(
        'button.chip.more',
        { type: 'button', onclick: () => togglePopover(more, () => openAll(more)) },
        suggested.moreSuggestions,
      );
      chips.push(more);
    }
    return chips;
  }

  function updateEstimates(): void {
    const place = session.place;
    if (!place?.profile) return;
    const write = shareWriter(place.profile, totalOf(place));
    for (const { element, suggestion } of estimates) say(element, data(write(suggestion)));
  }

  function openAll(anchor: HTMLElement): void {
    const place = session.place;
    if (!place?.profile) return;
    const { suggestions } = place.profile;
    const write = shareWriter(place.profile, totalOf(place));
    let shown = 0;
    const sections = byGroup(suggestions).map(([title, items]) => {
      shown += items.length;
      const examples = items.map((suggestion) =>
        h(
          'button.example',
          { type: 'button', onclick: click(suggestion.text) },
          h('code', {}, data(cut(suggestion.text, SHOWN))),
          h('span', {}, data(write(suggestion))),
        ),
      );
      return h('section', {}, h('h3', {}, title), ...examples);
    });
    const rest = suggestions.length - shown;
    const all = h('div.all-suggestions', {}, ...sections);
    const body = h('div', {}, all, rest > 0 ? h('p.form-note', {}, suggested.notListed(rest)) : null);
    arrowKeys(body);
    openPopover(anchor, body, { align: 'right', width: 640, label: suggested.allSuggestions });
  }

  function showFold(): void {
    const isFolded = session.isStripFolded;
    strip.classList.toggle('closed', isFolded);
    fold.setAttribute('aria-expanded', String(!isFolded));
    sayAs(fold, 'title', isFolded ? suggested.showSuggestions : suggested.hideSuggestions);
  }

  fold.onclick = () => session.foldStrip(!session.isStripFolded);
  showFold();
  session.on('look', showFold);
  session.on('place profile files', render);
  session.on('index', updateEstimates);
}
