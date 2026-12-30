// The right side of the filter popup: its tabs, and the lists `Suggested` and `Recent`. The
// third, `Syntax`, is the help of `filterhelp.ts`. Nothing here applies a filter: it goes into the
// draft.
import { icon } from './dom.ts';
import { h, say, sayAs } from './doors.ts';
import type { Place } from './files.ts';
import { blocked, filterHelp, type Host, type Part, seen } from './filterhelp.ts';
import { stagesBefore } from './filterstages.ts';
import { formatCount, formatPercent } from './format.ts';
import type { HistoryEntry, ProfileGetAnswer, Suggestion, SuggestionGroup } from './protocol/index.ts';
import type { FieldsInView, Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as popupTexts from './texts/filter_popup.ts';
import * as suggested from './texts/suggestions.ts';

/** So many conditions are listed. A wide file can have far more. */
const LISTED = 1_000;
/** So much of a condition is shown. */
const SHOWN = 300;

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
 * How many records a condition matches, for reading: a percentage, or a count when the share
 * is tiny. `≈` unless the sample holds every record and the condition does not rest on an
 * estimated number.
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

/** The records in view, as far as they are known. */
export const totalOf = ({ profile, total }: FieldsInView): number => Math.max(total, profile?.sampled ?? 0);

/**
 * The conditions of each group that are listed. When there are too many, the small groups
 * stay whole and the large ones share the rest.
 */
export function byGroup(all: readonly Suggestion[]): [Text, Suggestion[]][] {
  const groups = GROUPS.map(([group, title]) => ({
    title,
    items: all.filter((suggestion) => suggestion.group === group),
  })).filter(({ items }) => items.length > 0);
  let room = LISTED;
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

/** `starred`: `null` for a filter that is not in the history, which has no star. */
export interface Recent {
  readonly text: string;
  readonly starred: boolean | null;
}

/** The applied filter first, then those with a star, then the others: each half newest first. */
export function recentEntries(history: readonly HistoryEntry[], applied: string): Recent[] {
  const sorted: Recent[] = [...history].sort((a, b) => Number(b.starred) - Number(a.starred));
  if (!applied) return sorted;
  const at = sorted.findIndex(({ text }) => text === applied);
  const [first] = at < 0 ? [{ text: applied, starred: null }] : sorted.splice(at, 1);
  return [first as Recent, ...sorted];
}

// ------------------------------------------------------------------ the part

type Tab = 'suggested' | 'recent' | 'syntax';

/** The list that was used last, as long as the page is open. */
const chosen = new WeakMap<Session, Tab>();

const TABS: [Tab, Text][] = [
  ['suggested', popupTexts.suggested],
  ['recent', popupTexts.recent],
  ['syntax', popupTexts.syntax],
];

/** The lists of one page each have ids of their own. */
let lists = 0;

export function filterLists(popup: Host): Part {
  lists += 1;
  const { session } = popup;
  const help = filterHelp(popup);
  const before = stagesBefore(
    popup,
    () => {
      if (tab === 'recent') showRecent();
    },
    () => refuse(),
  );
  const tabs = new Map(
    TABS.map(([tab, title]) => [
      tab,
      h(
        'button',
        { type: 'button', role: 'tab', id: `filter-tab-${lists}-${tab}`, onclick: () => choose(tab) },
        title,
      ),
    ]),
  );
  const tablist = h('div.tabs', { role: 'tablist', 'aria-label': popupTexts.addToFilter }, ...tabs.values());
  const note = h('p.lists-note', { hidden: true, role: 'status' });
  // It scrolls, so the keys have to reach it also when nothing in it takes them.
  const list = h('div.list', { role: 'tabpanel', tabIndex: 0 });
  const host = h('div.lists', {}, tablist, h('div.lists-body', {}, note, list, help.host));

  let tab: Tab = chosen.get(session) ?? 'suggested';
  /** What the list was made from, so that it is made again only when that changes. */
  let drawn: { place: Place | null; profile: ProfileGetAnswer | null; refused: Text | null } | null = null;
  let shares: { element: HTMLElement; suggestion: Suggestion }[] = [];
  /** As the server told it; `null` until it is asked for. */
  let history: readonly HistoryEntry[] | null = null;
  /** Counts the asking: an answer to an older one is dropped. */
  let asked = 0;
  /** A shift click in `Recent` could not add: the reason stands until something can. */
  let isRefused = false;
  let stops: (() => void)[] = [];

  function listen(): void {
    if (stops.length > 0) return;
    stops = [
      session.on('place profile files', () => {
        if (tab === 'suggested') showSuggested();
        else if (tab === 'recent') showRecent();
      }),
      session.on('index', updateShares),
      session.on('filter', () => {
        if (tab === 'recent') showRecent();
      }),
      session.on('history', () => {
        if (tab === 'recent') void ask();
        else history = null;
      }),
    ];
  }

  function choose(next: Tab): void {
    tab = next;
    chosen.set(session, tab);
    for (const [name, button] of tabs) {
      button.setAttribute('aria-selected', String(name === tab));
      button.tabIndex = name === tab ? 0 : -1;
    }
    isRefused = false;
    list.setAttribute('aria-labelledby', tabs.get(tab)?.id ?? '');
    list.hidden = tab === 'syntax';
    help.host.hidden = tab !== 'syntax';
    list.replaceChildren();
    list.scrollTop = 0;
    drawn = null;
    shares = [];
    if (tab === 'syntax') help.changed();
    else help.close();
    if (tab === 'recent') {
      showRecent();
      void ask();
    } else if (tab === 'suggested') showSuggested();
    showState();
  }

  tablist.addEventListener('keydown', (event) => {
    const names = TABS.map(([name]) => name);
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const next = names[(names.indexOf(tab) + step + names.length) % names.length] as Tab;
    choose(next);
    tabs.get(next)?.focus();
  });

  /**
   * While nothing can be added, `Suggested` says why. Its buttons keep the focus: one that is
   * `disabled` would drop it, and the next undo would be that of the file.
   */
  function showState(): void {
    const reason = blocked(popup);
    if (!reason) isRefused = false;
    const isShown = reason !== null && (tab === 'suggested' || (tab === 'recent' && isRefused));
    note.hidden = !isShown;
    say(note, isShown ? reason : '');
    if (tab !== 'suggested') return;
    for (const button of list.querySelectorAll('button.use')) {
      button.setAttribute('aria-disabled', String(reason !== null));
    }
  }

  function refuse(): void {
    isRefused = true;
    showState();
  }

  function add(text: string): void {
    if (blocked(popup)) refuse();
    else void popup.draft.add(text);
  }

  // -------------------------------------------------------------- Suggested

  function showSuggested(): void {
    const place = session.place;
    const { fields } = session;
    const { profile, refused } = fields;
    if (drawn?.place === place && drawn.profile === profile && drawn.refused === refused) return;
    drawn = { place, profile, refused };
    shares = [];
    if (!place || !profile) {
      list.replaceChildren(h('p.empty-note', {}, refused ?? suggested.readingSample));
      return;
    }
    const write = shareWriter(profile, totalOf(fields));
    let listed = 0;
    const sections = byGroup(profile.suggestions).map(([title, items]) => {
      listed += items.length;
      const buttons = items.map((suggestion) => {
        const share = h('span', {}, data(write(suggestion)));
        shares.push({ element: share, suggestion });
        return h(
          'button.use',
          { type: 'button', onclick: () => add(suggestion.text) },
          h('code', {}, seen(suggestion.text, SHOWN)),
          share,
        );
      });
      return h('section', {}, h('h2', {}, title), ...buttons);
    });
    if (listed === 0) sections.push(h('p.empty-note', {}, suggested.none));
    const rest = profile.suggestions.length - listed;
    const hadFocus = document.activeElement !== list && list.contains(document.activeElement);
    list.replaceChildren(...sections, ...(rest > 0 ? [h('p.rest', {}, suggested.notListed(rest))] : []));
    showState();
    if (hadFocus) (list.querySelector<HTMLElement>('button') ?? tabs.get(tab))?.focus();
  }

  /** The estimates follow the number of records. */
  function updateShares(): void {
    const { fields } = session;
    if (!fields.profile) return;
    const write = shareWriter(fields.profile, totalOf(fields));
    for (const { element, suggestion } of shares) say(element, data(write(suggestion)));
  }

  // -------------------------------------------------------------- Recent

  async function ask(): Promise<void> {
    asked += 1;
    const newest = asked;
    const entries = await session.history();
    if (newest !== asked) return;
    history = entries;
    if (tab === 'recent') showRecent();
  }

  function row({ text, starred }: Recent): HTMLElement {
    const use = h(
      'button.use',
      {
        type: 'button',
        onclick: (event: MouseEvent) => {
          if (event.shiftKey) add(text);
          else void popup.draft.replace(text);
        },
      },
      h('code', {}, seen(text, SHOWN)),
    );
    use.dataset.text = text;
    if (starred === null) return h('div.entry', {}, use);
    const star = h(
      'button.icon-btn.star',
      {
        type: 'button',
        'aria-pressed': String(starred),
        onclick: () => void session.star(text, !starred),
      },
      icon('star'),
    );
    star.dataset.text = text;
    star.classList.toggle('on', starred);
    sayAs(star, 'aria-label', starred ? filterBar.removeStar : filterBar.star);
    sayAs(star, 'title', starred ? filterBar.removeStar : filterBar.keepAtTop);
    return h('div.entry', {}, use, star);
  }

  const kindOf = (button: Element): string =>
    ['star', 'clear', 'use'].find((kind) => button.classList.contains(kind)) ?? '';

  function showRecent(): void {
    if (history === null) return;
    // The list itself, which `Tab` reaches, keeps the focus by itself when it is made again.
    const focused = document.activeElement as HTMLElement | null;
    const held = focused !== list && list.contains(focused) ? focused : null;
    /** Where it was among the buttons, for when the button is gone. */
    const at = held ? [...list.querySelectorAll('button')].indexOf(held as HTMLButtonElement) : -1;
    const entries = recentEntries(history, session.place?.filter?.text ?? '');
    const parts: HTMLElement[] = entries.map(row);
    if (entries.length === 0) parts.push(h('p.empty-note', {}, filterBar.historyEmpty));
    if (history.some(({ starred }) => !starred)) {
      parts.push(
        h(
          'button.clear',
          { type: 'button', onclick: () => void session.clearHistory() },
          filterBar.clearHistory,
        ),
      );
    }
    const stages = before.section();
    if (stages) parts.push(stages);
    list.replaceChildren(...parts);
    if (!held) return;
    // A list that is made again keeps the focus where it was.
    const buttons = [...list.querySelectorAll('button')];
    const same = buttons.find(
      (button) => kindOf(button) === kindOf(held) && button.dataset.text === held.dataset.text,
    );
    // Never onto `Clear history` by itself: the next `Enter` would delete what has no undo.
    const near = buttons.slice(0, at + 1).findLast((button) => button.matches('.use'));
    (same ?? near ?? list.querySelector<HTMLElement>('button.use') ?? tabs.get(tab))?.focus();
  }

  listen();
  choose(tab);
  return {
    host,
    changed() {
      listen();
      if (tab === 'suggested') showSuggested();
      else if (tab === 'recent' && history === null) void ask();
      else if (tab === 'syntax') help.changed();
      showState();
    },
    focus() {
      if (tab === 'syntax') help.focus();
      else (list.querySelector<HTMLElement>('button:not([aria-disabled="true"])') ?? tabs.get(tab))?.focus();
    },
    close() {
      for (const stop of stops) stop();
      stops = [];
      // It is asked again when the popup is opened again.
      history = null;
      drawn = null;
      before.close();
      list.replaceChildren();
      help.close();
    },
  };
}
