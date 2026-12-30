// What one search and one filter narrow: all files in view, or one list inside of a file (design
// of the simple view, section 7). No DOM, no requests.
//
// `CheckView` of a schema check belongs into `Scope` too, once there is one, and the draft of the
// filter popup: `filterDraft`.
import type { AppliedFilter, Refused } from './files.ts';
import type { ContainerPath } from './protocol/index.ts';

/** A filter as it holds for every file: what has no index is another thing in each. */
type ScopeFilter = Omit<AppliedFilter, 'unindexed'>;

export class Scope {
  /** What stands in the search field. */
  search = '';
  /** `null`: all records are shown. */
  filter: ScopeFilter | null = null;
  /** What was typed for a filter, applied or not. */
  draft = '';
  /** Why the newest filter was not applied. */
  refused: Refused | null = null;
}

/** The scope as one list sees it. The records of a file are in that of the view. */
export class InScope {
  readonly scope: Scope;
  /** The filter with what is of this file alone, as long as it is that of the scope. */
  #own: { readonly of: ScopeFilter; readonly filter: AppliedFilter } | null = null;

  constructor(view: Scope, path: ContainerPath) {
    this.scope = path.length === 0 ? view : new Scope();
  }

  get search(): string {
    return this.scope.search;
  }
  set search(text: string) {
    this.scope.search = text;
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

  get filter(): AppliedFilter | null {
    const of = this.scope.filter;
    if (!of) return null;
    // Another file has set it, and the view of this one has not answered yet.
    if (this.#own?.of !== of) this.#own = { of, filter: { ...of, unindexed: [] } };
    return this.#own.filter;
  }
  set filter(filter: AppliedFilter | null) {
    if (!filter) {
      this.scope.filter = null;
      return;
    }
    const { text, highlights } = filter;
    // The same text again is the answer for one more file.
    if (this.scope.filter?.text !== text) this.scope.filter = { text, highlights };
    this.#own = { of: this.scope.filter as ScopeFilter, filter };
  }
}
