// The strip of suggested conditions, and the popover with all of them. In an
// object container it first offers the lists and objects to zoom into.
import { cut } from './completion.ts';
import { $, h } from './dom.ts';
import type { Place } from './files.ts';
import { applyFilter } from './filterbar.ts';
import { formatCount, formatPercent, plural } from './format.ts';
import { arrowKeys, closePopover, openPopover, togglePopover } from './layers.ts';
import type { Member, ProfileGetAnswer, Suggestion, SuggestionGroup } from './protocol/index.ts';
import type { Session } from './session.ts';

/** So many conditions are in the strip … */
const IN_STRIP = 14;
/** … and so many in the popover. A wide file can have far more. */
const IN_POPOVER = 1_000;
/** So much of a condition is shown. */
const SHOWN = 200;

/** The headings, in the order in which the groups are offered. */
const GROUPS: [SuggestionGroup, string][] = [
  ['values', 'Values'],
  ['missing', 'Missing fields'],
  ['types', 'Type outliers'],
  ['formats', 'Format outliers'],
  ['numbers', 'Numbers'],
  ['empties', 'Nulls and empties'],
  ['broken', 'Broken lines'],
  ['large', 'Large records'],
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
    const element = h('span.est', {}, write(suggestion));
    estimates.push({ element, suggestion });
    return h(
      'button.chip',
      {
        type: 'button',
        title: 'Click to use, Shift-click to add with "and"',
        onclick: click(suggestion.text),
      },
      h('span.text', {}, cut(suggestion.text, SHOWN)),
      element,
    );
  }

  function zoomChip(place: Place, { id, key, children }: Member): HTMLElement {
    const path = place.path.length === 0 ? [id] : [...place.path, key];
    const items = children === null ? '' : `${plural(children, 'item')} · `;
    return h(
      'button.chip',
      { type: 'button', onclick: () => session.zoomTo(path, key) },
      h('span.text', {}, cut(key, SHOWN)),
      h('span.est', {}, `${items}Zoom in`),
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
    if (!profile) return [h('span.side-note', {}, 'Reading a sample…')];
    const zooms = (profile.members ?? [])
      .filter(({ type }) => type === 'array' || type === 'object')
      .map((member) => zoomChip(place, member));
    const write = shareWriter(profile, totalOf(place));
    const chips = [...zooms, ...pick(profile.suggestions).map((suggestion) => chip(suggestion, write))];
    if (profile.suggestions.length > 0) {
      const more: HTMLButtonElement = h(
        'button.chip.more',
        { type: 'button', onclick: () => togglePopover(more, () => openAll(more)) },
        'More…',
      );
      chips.push(more);
    }
    return chips;
  }

  function updateEstimates(): void {
    const place = session.place;
    if (!place?.profile) return;
    const write = shareWriter(place.profile, totalOf(place));
    for (const { element, suggestion } of estimates) element.textContent = write(suggestion);
  }

  function openAll(anchor: HTMLElement): void {
    const place = session.place;
    if (!place?.profile) return;
    const { suggestions } = place.profile;
    const write = shareWriter(place.profile, totalOf(place));
    const shown = suggestions.slice(0, IN_POPOVER);
    const sections = GROUPS.flatMap(([group, title]) => {
      const items = shown.filter((suggestion) => suggestion.group === group);
      if (items.length === 0) return [];
      const examples = items.map((suggestion) =>
        h(
          'button.example',
          { type: 'button', onclick: click(suggestion.text) },
          h('code', {}, cut(suggestion.text, SHOWN)),
          h('span', {}, write(suggestion)),
        ),
      );
      return [h('section', {}, h('h3', {}, title), ...examples)];
    });
    const rest = suggestions.length - shown.length;
    const all = h('div.all-suggestions', {}, ...sections);
    const body = h(
      'div',
      {},
      all,
      rest > 0 ? h('p.form-note', {}, `${formatCount(rest)} more are not listed.`) : null,
    );
    arrowKeys(body);
    openPopover(anchor, body, { align: 'right', width: 640, label: 'All suggestions' });
  }

  function showFold(): void {
    const isFolded = session.isStripFolded;
    strip.classList.toggle('closed', isFolded);
    fold.setAttribute('aria-expanded', String(!isFolded));
    fold.title = isFolded ? 'Show suggestions' : 'Hide suggestions';
  }

  fold.onclick = () => session.foldStrip(!session.isStripFolded);
  showFold();
  session.on('look', showFold);
  session.on('place profile files', render);
  session.on('index', updateEstimates);
}
