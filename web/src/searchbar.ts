// The bar above the records: the search with its count, and `Filter`. Below it, only
// while there is something to say, the line of the breadcrumb and the line with the filter.
import { RequestError } from './client.ts';
import { cut, replaceText } from './completion.ts';
import { $, h, icon, say, sayAs } from './dom.ts';
import type { Place, Refused } from './files.ts';
import type { FilterPopup } from './filterpopup.ts';
import { onOneLine, wordsOf } from './filtertext.ts';
import { shownText } from './format.ts';
import { closePopover, openMenu, toast, togglePopover } from './layers.ts';
import type { Member, SearchIn, Token } from './protocol/index.ts';
import { nameOf } from './searchfield.ts';
import type { Session } from './session.ts';
import { data, type Text, told } from './text.ts';
import * as filesInView from './texts/files_in_view.ts';
import * as layout from './texts/layout.ts';
import * as records from './texts/records.ts';
import * as viewBar from './texts/view_bar.ts';
import { isSameSearch } from './wanted.ts';

/** So much of a filter is drawn: the line has no room for more, and each word is an element. */
const SHOWN_FILTER = 2_000;
/** A longer one is not coloured, as everywhere. */
const COLOURED_LENGTH = 20_000;
/** So much of a name is shown in the menu of the lists. */
const SHOWN_NAME = 200;
/** So much of a message of the server is shown. */
const SHOWN_MESSAGE = 300;
/** A question that a newer one has replaced is asked again after this time. In milliseconds. */
const ASK_AGAIN = 200;

/** Whether the records are the members of one object. Known at once of a whole file, else when the view is open. */
export function isObject(place: Place | null): boolean {
  const { holds } = place?.path.length === 0 ? place.file.info : {};
  return (place?.windows?.view.kind ?? holds) === 'object';
}

/** Whether the search in the field is not that of the records yet. Blanks alone are none. */
const isSearchWaiting = ({ search, searchIn, filter }: Place): boolean =>
  !isSameSearch({ search, searchIn }, { search: filter?.search ?? '', searchIn: filter?.searchIn ?? null });

/** What a control says that looks in one field, by its name: see `nameOf`. */
export const searchInWords = (name: string): Text => viewBar.searchIn(shownText(name, SHOWN_NAME));

/** What was looked for, and in which field, for whoever says which records something is about. */
export function searchSaid(search: string, field: SearchIn | null | undefined, length: number): Text {
  const text = shownText(search, length);
  return field ? viewBar.wasSearchedIn(shownText(nameOf(field), length), text) : viewBar.wasSearched(text);
}

/** Puts the caret into the search, and selects what stands there. */
export function focusSearch(): void {
  const input = $('search') as HTMLInputElement;
  input.focus();
  input.select();
}

/**
 * What the count says. Nothing while nothing is narrowed, and until the records are those of what
 * was typed or applied: the count of before would stand beside a search to which it does not belong.
 */
function countOf(session: Session): Text | '' {
  const { place, isOneOfSeveral } = session;
  if (place && isOneOfSeveral) {
    const sum = place.applying !== null || isSearchWaiting(place) ? null : session.countInView;
    if (!sum) return '';
    const { matched, checked, isWhole, hasFailed } = sum;
    if (isWhole && hasFailed) return filesInView.matched(matched);
    return isWhole ? viewBar.matched(matched, matched / Math.max(1, checked)) : viewBar.soFar(matched);
  }
  if (!place?.count || place.isBroken || place.applying !== null) return '';
  if (isSearchWaiting(place)) return '';
  const { matched, checked, done, cancelled } = place.count;
  if (cancelled) return '';
  return done ? viewBar.matched(matched, matched / Math.max(1, checked)) : viewBar.soFar(matched);
}

/** A filter on one line, with the colours of its words. */
function painted(text: string, tokens: readonly Token[]): HTMLElement[] {
  const line = onOneLine(text, tokens);
  const parts: HTMLElement[] = [];
  let at = 0;
  for (const { start, end, type } of tokens) {
    if (at >= SHOWN_FILTER) break;
    // No word begins with a blank, so a blank here is one between two words.
    if (line[at] === ' ') {
      parts.push(h('span', {}, data(' '))); // not a text: the blank between two words of a filter
      at += 1;
    }
    const word = line.slice(at, at + end - start);
    parts.push(h(`span.t-${type}`, {}, data(cut(word, SHOWN_FILTER))));
    at += word.length;
  }
  return parts;
}

export function mountSearchBar(session: Session, popup: FilterPopup): void {
  const input = h('input.search-input', {
    id: 'search',
    type: 'search',
    placeholder: viewBar.search,
    'aria-label': viewBar.searchName,
    ...{ autocomplete: 'off', autocapitalize: 'off', autocorrect: 'off', spellcheck: false },
  });
  // A reader hears the count when it is done, and not each step on the way: `aria-busy`.
  const count = h('span.search-count', { id: 'search-count', role: 'status' });
  const clear = h(
    'button.icon-btn',
    {
      id: 'search-clear',
      type: 'button',
      'aria-label': viewBar.clearSearch,
      title: viewBar.clearSearch,
      hidden: true,
    },
    icon('close'),
  );
  const filter = h(
    'button.btn',
    {
      id: 'filter-button',
      type: 'button',
      'aria-haspopup': 'dialog',
      'aria-expanded': 'false',
      title: viewBar.filterHint('F'), // not a text: the name of a key
    },
    icon('filter'),
    h('span', {}, viewBar.filterButton),
  );
  const fieldName = h('bdi');
  const everywhere = h(
    'button',
    {
      id: 'search-everything',
      type: 'button',
      'aria-label': viewBar.searchEverything,
      title: viewBar.searchEverything,
    },
    icon('close'),
  );
  const chip = h('span.search-in', { id: 'search-in', hidden: true }, fieldName, everywhere);
  const progress = h('i.count-progress', { id: 'count-progress', hidden: true });
  const field = h('div.search-field', {}, icon('search'), chip, input, count, clear);
  $('search-bar').append(field, filter, progress);

  const crumbs = h('nav.crumbs', { id: 'crumbs', 'aria-label': layout.placeInFile });
  const lists = h(
    'button.btn',
    {
      id: 'zoom-into',
      type: 'button',
      title: viewBar.zoomInto,
      'aria-haspopup': 'menu',
      'aria-expanded': 'false',
      hidden: true,
    },
    h('span', {}, viewBar.zoom),
    icon('down'),
  );
  const placeLine = h('div.place-line', { id: 'place-line', hidden: true }, crumbs, lists);
  const applied = h('button.filter-text', {
    id: 'filter-applied',
    type: 'button',
    title: viewBar.editFilter,
  });
  const differs = h('button.btn', { id: 'filter-differs', type: 'button' }, viewBar.notApplied);
  const remove = h(
    'button.icon-btn',
    {
      id: 'filter-remove',
      type: 'button',
      'aria-label': viewBar.removeFilter,
      title: viewBar.removeFilter,
    },
    icon('close'),
  );
  const filterLine = h(
    'div.filter-line',
    { id: 'filter-line', hidden: true },
    h('span.muted', {}, viewBar.filterLine),
    applied,
    differs,
    remove,
  );
  $('lines').append(placeLine, filterLine);

  // -------------------------------------------------------------- the search

  function showSearch(): void {
    const { place } = session;
    // An object has a search of its own: see `Scope`.
    const typed = place?.search ?? '';
    input.value = typed;
    const isMembers = isObject(place);
    const name = place?.searchIn ? nameOf(place.searchIn) : null;
    chip.hidden = name === null;
    if (name === null) {
      sayAs(input, 'placeholder', isMembers ? viewBar.searchInObject : viewBar.search);
      input.removeAttribute('aria-description');
    } else {
      say(fieldName, data(shownText(name, SHOWN_NAME)));
      sayAs(fieldName, 'title', data(name));
      const words = searchInWords(name);
      sayAs(input, 'placeholder', words);
      sayAs(input, 'aria-description', words);
    }
    sayAs(input, 'aria-label', isMembers ? viewBar.searchInObject : viewBar.searchName);
    clear.hidden = typed === '';
    say(count, countOf(session));
    const isCounting = session.isOneOfSeveral
      ? session.countInView?.isCounting
      : place?.count && !place.count.done && !place.count.cancelled;
    count.setAttribute('aria-busy', String(Boolean(isCounting)));
  }

  /** Empties the field as typing would, and gives it the focus, so that the undo of the browser brings the text back. */
  function empty(): void {
    replaceText(input, 0, input.value.length, '');
    void session.setSearch('', { isNow: true });
  }

  /** Looks everywhere again, for the text that is there. */
  function leaveField(): void {
    void session.setSearch(input.value, { isNow: true, searchIn: null });
    input.focus(); // the button is gone
  }

  input.addEventListener('input', () => {
    // Half a character cannot be sent. What is shown is what is looked for, so it is replaced here.
    const whole = input.value.replace(/\p{Surrogate}/gu, '\ufffd');
    if (whole !== input.value) {
      const { selectionStart, selectionEnd } = input;
      input.value = whole; // as long as before
      input.setSelectionRange(selectionStart, selectionEnd);
    }
    void session.setSearch(whole);
  });
  input.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      void session.setSearch(input.value, { isNow: true });
      session.view.focus();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      if (input.value) empty();
      else if (session.place?.searchIn) leaveField();
      else session.view.focus();
    } else if (event.key === 'Backspace' && !event.repeat && !input.value && session.place?.searchIn) {
      // Not while it is held down: that takes the letters away, and stops at the field.
      event.preventDefault();
      leaveField();
    }
  });
  clear.onclick = empty;
  everywhere.onclick = leaveField;

  // -------------------------------------------------------------- the filter

  /** The words of the applied filter, of which the server has told what they are. */
  let read: { place: Place; text: string; tokens: readonly Token[] | null } | null = null;

  /**
   * The words of a filter, `null` until they are here. The popup knows them when its draft is that
   * filter. Else they are asked for past the session, which keeps the newest question alone.
   */
  function tokensOf(place: Place, text: string): readonly Token[] | null {
    const draft = place.filterDraft;
    if (draft?.answer && draft.text === text) return draft.answer.tokens;
    if (read?.place === place && read.text === text) return read.tokens;
    read = { place, text, tokens: null };
    if (text.length <= COLOURED_LENGTH) void ask(read);
    return null;
  }

  async function ask(wanted: NonNullable<typeof read>): Promise<void> {
    const { place, text } = wanted;
    const fields = { file: place.file.info.id, text, cursor: 0 };
    try {
      const answer = await session.ofList(place, (container) =>
        session.client.request('analyze', { ...fields, container }),
      );
      if (answer) {
        wanted.tokens = answer.tokens;
        showFilter();
      } else if (read === wanted) read = null;
    } catch (error) {
      if (read !== wanted) return;
      // The server answers only the newest question of its kind, and the lists of the popup ask too.
      const isReplaced = error instanceof RequestError && error.code === 'cancelled';
      if (isReplaced) setTimeout(() => read === wanted && void ask(wanted), ASK_AGAIN);
      // Anything else is asked again with the next news about the filter. It has no colours until then.
      else read = null;
    }
  }

  /** Whether the popup was open when the bar was drawn last. */
  let wasOpen = false;

  function showFilter(): void {
    const { place } = session;
    const isLeft = wasOpen && !popup.isOpen;
    wasOpen = popup.isOpen;
    // Who closes the popup does not wait for the filter that is on its way: the one of before stays.
    if (isLeft && place?.applying) session.callBackFilter();
    const text = place?.filter?.text ?? '';
    const tokens = place && text ? tokensOf(place, text) : [];
    const draft = place?.filterDraft ?? null;
    // Not known yet, for one of the two: nothing is said before it is certain.
    const isOther = tokens !== null && draft !== null && draft.isApplied(wordsOf(text, tokens)) === false;

    filter.classList.toggle('on', text !== '');
    filter.setAttribute('aria-expanded', String(popup.isOpen));

    const hadFocus = filterLine.contains(document.activeElement);
    applied.hidden = text === '';
    if (tokens) applied.replaceChildren(...painted(text, tokens));
    else say(applied, data(cut(text, SHOWN_FILTER)));
    // Without its words nobody knows which white space may go: the browser draws it as one line.
    applied.classList.toggle('plain', tokens === null);
    differs.hidden = !isOther || popup.isOpen;
    filterLine.hidden = applied.hidden && differs.hidden;
    // What had the focus is gone.
    if (hadFocus && document.activeElement?.closest('[hidden]')) filter.focus();
  }

  /** The newest refusal that somebody was told of. */
  let toldOf: Refused | null = null;

  /**
   * A filter that was refused while no popup says why, such as one of `Filter by this`, or one that
   * a session brings. The records stay those of the filter that is applied, so nothing else is left
   * of it than its text, for who has no other draft.
   */
  function showRefusal(): void {
    const { place } = session;
    const refused = place?.refused ?? null;
    if (!place || !refused) return;
    const isTold = refused === toldOf;
    toldOf = refused;
    if (popup.isOpen) return;
    const { draft: text, filterDraft: draft } = place;
    const applied = place.filter?.text ?? '';
    session.draftFilter(applied);
    if (isTold) return;
    if (!draft || draft.text.trim() === applied) void session.draftOf(place).setText(text);
    toast(told(cut(refused.message, SHOWN_MESSAGE)));
  }

  const open = () => popup.open();
  filter.onclick = () => (popup.isOpen ? popup.close() : open());
  applied.onclick = open;
  differs.onclick = open;
  remove.onclick = () => {
    const { place } = session;
    // It goes as a whole: also what was typed and is not applied. As a step of its own, so that the
    // popup can take it back.
    void place?.filterDraft?.setTree({ not: false, join: 'and', nodes: [] });
    void session.setFilter('');
  };

  // --------------------------------------------------------------- the place

  function showPlace(): void {
    const { place } = session;
    const steps = place?.crumbs ?? [];
    const hadFocus = placeLine.contains(document.activeElement);
    crumbs.replaceChildren(
      ...steps.flatMap(({ label, path }, index) => {
        const isHere = index === steps.length - 1;
        const button = h(
          'button',
          { type: 'button', onclick: () => isHere || session.zoomTo(path) },
          data(label),
        );
        if (isHere) button.setAttribute('aria-current', 'true');
        // not a text: the sign between two steps of a path
        return index === 0 ? [button] : [h('span', {}, data('›')), button];
      }),
    );
    placeLine.hidden = !place || (place.path.length === 0 && !isObject(place));
    showLists();
    // The buttons are new ones, so none of them has the focus any more.
    if (!hadFocus || document.activeElement === lists) return;
    if (placeLine.hidden) session.view.focus();
    else crumbs.querySelector<HTMLElement>('[aria-current]')?.focus();
  }

  function showLists(): void {
    const hadFocus = document.activeElement === lists;
    lists.hidden = insidesOf(session.place).length === 0;
    if (hadFocus && (lists.hidden || placeLine.hidden)) session.view.focus();
  }

  function zoom(place: Place, { id, key }: Member): void {
    session.zoomTo(place.path.length === 0 ? [id] : [...place.path, key], key);
  }

  lists.onclick = () =>
    togglePopover(lists, () => {
      const { place } = session;
      if (!place) return;
      // Its lists have other ids when the file was read again or saved, here or in another tab.
      const { readings } = place.file;
      const stop = session.on('files', () => {
        if (place.file.readings !== readings) closePopover();
      });
      const items = insidesOf(place).map((member) => ({
        label: data(cut(member.key, SHOWN_NAME)),
        ...(member.children !== null && { hint: sizeOf(member, member.children) }),
        run: () => zoom(place, member),
      }));
      lists.setAttribute('aria-expanded', 'true');
      openMenu(lists, items, {
        cls: 'has-menu zoom-lists',
        label: viewBar.zoomInto,
        onClose: () => {
          stop();
          lists.setAttribute('aria-expanded', 'false');
        },
      });
    });

  session.on('filter count counts place files', showSearch);
  session.on('filter place files', showFilter);
  session.on('filter place', showRefusal);
  session.on('place files', showPlace);
  session.on('profile', showLists);
  showSearch();
  showFilter();
  showPlace();
}

/** How much is in a list or an object. */
const sizeOf = ({ type }: Member, children: number): Text =>
  type === 'object' ? records.keyCount(children) : records.itemCount(children);

/** The lists and objects in an object, to zoom into. */
const insidesOf = (place: Place | null): Member[] =>
  isObject(place)
    ? (place?.profile?.members ?? []).filter(({ type }) => type === 'array' || type === 'object')
    : [];
