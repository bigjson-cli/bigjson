// The changes of one file as a list, for the drawer `Changes`.
import { h, icon, say, sayAs } from './dom.ts';
import type { FileTab } from './files.ts';
import { formatCount, shownText } from './format.ts';
import { nameAmong, pathText } from './paths.ts';
import type { ChangeEntry } from './protocol/index.ts';
import { shownName } from './saveas.ts';
import { searchSaid } from './searchbar.ts';
import { data, type Text } from './text.ts';
import { restOf } from './texts/filter_bar.ts';
import * as pending from './texts/pending.ts';
import * as records from './texts/records.ts';

/** So many characters of a value, a path or a filter are shown. The server cuts them there, too. */
const SHOWN = 400;

const NONE: readonly ChangeEntry[] = [];

const shown = (text: string): Text => data(shownText(text, SHOWN));

/** The record of a change. Of a new one, its number is that of the record which it follows. */
function recordOf({ id, number }: { id: string; number: number | null }): Text {
  if (!id.includes('+')) return number === null ? records.unnumbered : records.numbered(number);
  if (id.startsWith('start+')) return pending.newRecordFirst;
  return number === null ? pending.newRecord : pending.newRecordAfter(number);
}

function titleOf(entry: ChangeEntry): Text {
  if (entry.kind === 'bulk') {
    const { action, count } = entry;
    if (action.op === 'delete') return pending.bulkDelete(count);
    const path = shown(action.path);
    if (action.op === 'set') return pending.bulkSet(count, path, shown(action.text));
    if (action.op === 'remove') return pending.bulkRemove(count, path);
    return pending.bulkRename(count, shown(action.to), path);
  }
  const record = recordOf(entry);
  const { kind } = entry;
  if (kind === 'insert' || kind === 'duplicate') return record;
  if (kind === 'delete') return pending.whatChanged(record, pending.recordDeleted);
  const path = kind === 'replace' || entry.path.length === 0 ? null : shown(pathText(entry.path));
  if (kind !== 'rename') return pending.whatChanged(record, path ?? pending.wholeRecord);
  return pending.whatChanged(record, path === null ? pending.recordRenamed : pending.keyRenamed(path));
}

/** The search and the filters of a bulk change, from the top stage on. */
function filtersOf(entry: ChangeEntry): Text[] {
  if (entry.kind !== 'bulk') return [];
  const { where } = entry;
  const within = (where.within ?? []).map(({ text, rest, search, in: field }) => {
    if (search) return searchSaid(text, field, SHOWN);
    return rest ? restOf(shown(text)) : shown(text);
  });
  return where.mode === 'filter' && where.text !== '' ? [...within, shown(where.text)] : within;
}

/** A change that stands for one record. */
export type OfRecord = Exclude<ChangeEntry, { kind: 'bulk' }>;

/** What a press in the list does. */
export interface ListActions {
  goTo(file: FileTab, entry: OfRecord): void;
  /** `rev`: the change state of the answer that has brought the change. */
  revert(file: FileTab, seq: number, rev: number | undefined): void;
  showOlder(list: ChangeList): void;
}

interface Row {
  el: HTMLLIElement;
  revert: HTMLButtonElement;
  /** The entry that it shows, as JSON text. */
  of: string;
  rev: number | undefined;
}

export class ChangeList {
  readonly file: FileTab;
  readonly list = h('ul.changes');
  readonly older: HTMLButtonElement;
  /** The state of the changes that was asked for last. */
  asked = '';
  readonly #actions: ListActions;
  readonly #rows = new Map<number, Row>();
  /** The entries that the rows show. A save tells its progress many times, and changes none. */
  #listed: readonly ChangeEntry[] | null = null;
  #areOff = false;

  constructor(file: FileTab, actions: ListActions) {
    this.file = file;
    this.#actions = actions;
    this.older = h(
      'button.btn',
      { type: 'button', hidden: true, onclick: () => actions.showOlder(this) },
      pending.showOlder,
    );
  }

  get state(): string {
    const { info, pending } = this.file;
    return `${info.id} ${pending.rev} ${pending.count}`;
  }
  /** The rows are not those of now, and nobody has asked for these. */
  get isBehind(): boolean {
    const { count, entries } = this.file.pending;
    return count > 0 && entries === null && this.asked !== this.state;
  }
  /** Whether `show` has something to do. Until new entries are there, what was there before stays. */
  get isOld(): boolean {
    return this.#wanted !== this.#listed;
  }
  get #wanted(): readonly ChangeEntry[] | null {
    const { count, entries } = this.file.pending;
    return count === 0 ? NONE : (entries ?? this.#listed);
  }

  /** Brings the rows in line. Those that stay keep their element, so the focus stays. */
  show(): void {
    const entries = this.#wanted;
    if (!entries || entries === this.#listed) return;
    this.#listed = entries;
    const wanted = new Set(entries.map(({ seq }) => seq));
    for (const [seq, { el }] of this.#rows) {
      if (wanted.has(seq)) continue;
      el.remove();
      this.#rows.delete(seq);
    }
    // The newest are on top: who is there wants to see them.
    let next: Element | null = this.list.firstElementChild;
    for (const entry of entries.toReversed()) {
      const { el } = this.#rowOf(entry);
      if (el === next) next = el.nextElementSibling;
      else this.list.insertBefore(el, next);
    }
  }

  /** What stands below the rows, and whether they can be used. */
  turn(areOff: boolean): void {
    const { count, older } = this.file.pending;
    this.older.hidden = count === 0 || older === 0;
    if (this.#areOff === areOff && !areOff) return;
    this.#areOff = areOff;
    for (const { revert } of this.#rows.values()) revert.disabled = areOff;
  }

  get reverts(): HTMLButtonElement[] {
    // not a text: a selector of elements
    return [...this.list.querySelectorAll<HTMLButtonElement>('.change-head .icon-btn')];
  }

  #rowOf(entry: ChangeEntry): Row {
    const { seq } = entry;
    const text = JSON.stringify(entry);
    const known = this.#rows.get(seq);
    const rev = this.file.pending.entriesRev;
    if (known) known.rev = rev;
    if (known?.of === text) return known;
    const made: Row = known ?? {
      el: h('li.change'),
      revert: h(
        'button.icon-btn',
        {
          type: 'button',
          'aria-label': pending.revertChange,
          title: pending.revert,
          onclick: () => this.#actions.revert(this.file, seq, made.rev),
        },
        icon('revert'),
      ),
      ...{ of: text, rev },
    };
    made.of = text;
    this.#fill(made, entry);
    this.#rows.set(seq, made);
    return made;
  }

  #fill(row: Row, entry: ChangeEntry): void {
    const title = titleOf(entry);
    const part = (kind: string, text: string) => h(`code.${kind}`, {}, shown(text));
    row.el.replaceChildren(
      h(
        'div.change-head',
        {},
        entry.kind === 'bulk'
          ? h('span.change-title', {}, title)
          : h(
              'button.change-title',
              {
                ...{ type: 'button', title: pending.goToRecord },
                onclick: () => this.#actions.goTo(this.file, entry),
              },
              title,
            ),
        row.revert,
      ),
      ...filtersOf(entry).map((text) => h('code.where', {}, text)),
      ...('before' in entry ? [part('before', entry.before)] : []),
      ...('after' in entry ? [part('after', entry.after)] : []),
      ...(entry.rests ? [h('p.form-note', {}, pending.rests)] : []),
    );
  }
}

/** The changes of one of several files, under its name and their number. */
export class FileSection {
  readonly changes: ChangeList;
  readonly el: HTMLElement;
  readonly #name = h('h3');
  readonly #count = h('span.changes-count');

  constructor(file: FileTab, actions: ListActions) {
    this.changes = new ChangeList(file, actions);
    const { list, older } = this.changes;
    this.el = h(
      'section.changes-file',
      {},
      h('div.changes-head', {}, this.#name, this.#count),
      ...[list, older],
    );
  }

  /** Its name can be another one after Save as, or when a file with the same name is opened. */
  name(open: readonly FileTab[]): void {
    const { info, pending } = this.changes.file;
    const name = shownName(nameAmong(this.changes.file, open));
    const path = data(info.path);
    sayAs(this.#name, 'title', path);
    if (this.#name.textContent !== name) {
      say(this.#name, name);
      sayAs(this.changes.list, 'aria-label', name);
    }
    say(this.#count, data(formatCount(pending.count)));
  }
}
