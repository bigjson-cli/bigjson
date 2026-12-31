// What one search and one filter narrow: all open files, or one list inside of a file (design of the
// simple view, section 7). A file that is one object is no exception. No DOM, no requests.
//
// `CheckView` of a schema check belongs into `Scope` too, once there is one.

import type { AppliedFilter, Pause, Refused } from './files.ts';
import type { FilterDraft } from './filterdraft.ts';
import type { SearchIn, SessionWanted } from './protocol/index.ts';
import { isSameField } from './searchfield.ts';
import type { Search } from './wanted.ts';

/** A filter as it holds for every file: what has no index is another thing in each. */
type ScopeFilter = Omit<AppliedFilter, 'unindexed'>;

/** A longer search is not sent: the server makes one expression of it, which has a limit too. */
export const SEARCH_MAX = 50_000;

export class Scope {
  /** What stands in the search field. */
  search = '';
  /**
   * The one field that it looks in, as the user has chosen it: see `fieldIn`. `null`: everywhere. It
   * stays when the text goes.
   */
  searchIn: SearchIn | null = null;
  /** `null`: the search in the field is applied, or on its way. */
  pause: Pause | null = null;
  /** `null`: all records are shown. */
  filter: ScopeFilter | null = null;
  /** The lists that had a view with this filter: the server can refuse it in another one alone. */
  readonly shownBy = new Set<InScope>();
  /** The draft of the filter popup. */
  filterDraft: FilterDraft | null = null;
  /** Why the server has not read the draft with this text. */
  unread: { readonly text: string; readonly message: string } | null = null;
  /** The words of an applied filter, once the draft has them from the server: see `wordsOf`. */
  known: { readonly filter: string; readonly words: string } | null = null;
  /** What was typed for a filter, applied or not. */
  draft = '';
  /** Why the newest filter was not applied. */
  refused: Refused | null = null;
  /** One of its lists shows another search or filter: the views of the others are old now. */
  onApplied: (by: InScope, before: ScopeFilter | null) => void = () => {};

  /** What a session remembers of it. */
  restore({ search = '', searchIn, filter = '' }: SessionWanted): void {
    this.clear();
    Object.assign(this, { search, searchIn: searchIn ?? null, draft: filter });
    if (!filter && !search.trim()) return;
    const found = search.trim() && { search, ...(searchIn && { searchIn }) };
    this.filter = { text: filter, ...found, highlights: [] };
  }

  /** As at first. A search that waits for a key ends. */
  clear(): void {
    const { pause } = this;
    clearTimeout(pause?.timer);
    Object.assign(this, { search: '', searchIn: null, pause: null });
    Object.assign(this, { filter: null, filterDraft: null });
    this.shownBy.clear();
    Object.assign(this, { unread: null, known: null, draft: '', refused: null });
    pause?.end(false);
  }
}

/** The scope as one list sees it. The records of a file are in that of the view. */
export class InScope {
  readonly scope: Scope;
  /** The search that the server has refused here, and why. It is not asked again. */
  refusedSearch: (Search & { readonly message: string }) | null = null;
  /**
   * The filter with what is of this list alone, as long as it is that of the scope. Not `#own`: a
   * test that compares places looks at copies of them.
   */
  private own: { readonly of: ScopeFilter | null; readonly filter: AppliedFilter | null } = {
    ...{ of: null, filter: null },
  };

  /** `scope`: that of the open files. Without it the list has its own. */
  constructor(scope = new Scope()) {
    this.scope = scope;
  }

  get search(): string {
    return this.scope.search;
  }
  set search(text: string) {
    this.scope.search = text;
  }

  get searchIn(): SearchIn | null {
    return this.scope.searchIn;
  }
  set searchIn(field: SearchIn | null) {
    this.scope.searchIn = field;
  }

  /** The search of the next view. While one stands in the field that cannot be, it is the one of before. */
  get nextSearch(): Search {
    const { search, searchIn } = this;
    const { search: text = '', searchIn: field = null } = this.scope.filter ?? {};
    const typed = { search, searchIn };
    if (this.canSearch(typed)) return typed;
    const before = { search: text, searchIn: field };
    return this.isShownElsewhere || this.canSearch(before) ? before : { search: '', searchIn: null };
  }
  /** Another list has a view of what is applied. So it stays, whatever the server says of it here. */
  get isShownElsewhere(): boolean {
    return [...this.scope.shownBy].some((one) => one !== this);
  }
  canSearch({ search, searchIn = null }: Search): boolean {
    const { refusedSearch: no } = this;
    const isRefused = no?.search === search && isSameField(no.searchIn ?? null, searchIn);
    return search.length <= SEARCH_MAX && !isRefused;
  }
  /** What the server has said of a search in a field. `null`: it is only the length that is wrong. */
  get fieldFault(): string | null {
    const { search, searchIn, refusedSearch } = this;
    return searchIn && search.length <= SEARCH_MAX ? (refusedSearch?.message ?? null) : null;
  }

  get pause(): Pause | null {
    return this.scope.pause;
  }
  set pause(pause: Pause | null) {
    this.scope.pause = pause;
  }

  get filterDraft(): FilterDraft | null {
    return this.scope.filterDraft;
  }
  set filterDraft(draft: FilterDraft | null) {
    this.scope.filterDraft = draft;
  }

  get unread(): Scope['unread'] {
    return this.scope.unread;
  }
  set unread(why: Scope['unread']) {
    this.scope.unread = why;
  }

  get known(): Scope['known'] {
    return this.scope.known;
  }
  set known(words: Scope['known']) {
    this.scope.known = words;
  }

  get draft(): string {
    return this.scope.draft;
  }
  set draft(text: string) {
    this.scope.draft = text;
  }

  get refused(): Refused | null {
    return this.scope.refused;
  }
  set refused(why: Refused | null) {
    this.scope.refused = why;
  }

  /** What the view of this list shows, or its next one. */
  get filter(): AppliedFilter | null {
    const of = this.scope.filter;
    // Another file has set it, and the view of this one has not answered yet.
    if (this.own.of !== of) this.own = { of, filter: of && { ...of, unindexed: [] } };
    return this.own.filter;
  }
  set filter(filter: AppliedFilter | null) {
    const { scope } = this;
    const before = scope.filter;
    if (!filter) scope.filter = null;
    // The same again is the answer for one more file.
    else if (
      before?.text !== filter.text ||
      before.search !== filter.search ||
      !isSameField(before.searchIn ?? null, filter.searchIn ?? null)
    ) {
      const { unindexed: _, ...ofAll } = filter;
      scope.filter = ofAll;
    }
    this.own = { of: scope.filter, filter };
    if (scope.filter !== before) scope.shownBy.clear();
    if (filter) scope.shownBy.add(this);
    if (scope.filter !== before) scope.onApplied(this, before);
  }
}
