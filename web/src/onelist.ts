// The files in view as one list: what `joined.ts` needs to know of each, and which views stay open.
// The rows themselves are made by `dataview.ts`.

import type { FileTab, LineRef, Place } from './files.ts';
import { Joined, type JoinedHost, type Part } from './joined.ts';
import { UI_VIEWS_KEPT } from './limits.ts';
import type { RecordId } from './protocol/index.ts';
import { placeBehind, type RowKey, rowKey, splitKey } from './rowkey.ts';
import type { Source } from './scroller.ts';
import type { Session } from './session.ts';
import type { Text } from './text.ts';
import { fileFailed } from './texts/files_in_view.ts';
import type { Windows } from './windows.ts';

/** The records of one file, as the list has them. */
export interface PartRows extends Source {
  readonly windows: Windows;
  /** Something in the cache is new. */
  changed(): void;
  /** Other rows are shown instead of these. */
  stop(): void;
}

/** Makes the rows of a file. `name` gives the id that their lines have. */
export type MakeRows<R> = (place: Place, windows: Windows, name: (id: RecordId) => RowKey) => R;

export class ListPart<R extends PartRows> implements Part {
  readonly key: string;
  readonly file: FileTab;
  readonly place: Place;
  readonly #session: Session;
  /** They stay when the view is dropped for one with another filter: until then they are shown. */
  rows: R | null = null;

  constructor(session: Session, file: FileTab) {
    this.key = `${file.info.id}`;
    this.file = file;
    this.place = file.place;
    this.#session = session;
  }
  get source(): R | null {
    return this.rows;
  }
  get bytes(): number {
    return this.file.info.size;
  }
  get reading(): string {
    const { info, pending, readings } = this.file;
    return `${pending.rev} ${readings} ${info.kind}`;
  }
  /** A record that was changed stays listed, also when it does not match any more. */
  get isEmpty(): boolean {
    const { count, rev } = this.file.pending;
    const says = this.#session.tallies.of(this.file.info.id);
    return says?.is === 'known' && says.matched === 0 && count === 0 && rev === 0;
  }
  get records(): number | null {
    const says = this.#session.tallies.of(this.file.info.id);
    if (says) return says.is === 'known' ? says.matched : null;
    return this.file.indexed < 1 ? null : this.file.found;
  }
  get isCounting(): boolean {
    const says = this.#session.tallies.of(this.file.info.id);
    return says?.is === 'counting' && says.matched === 0;
  }
  get failed(): Text | null {
    const { windows, failed, file } = this.place;
    return windows || !failed ? null : fileFailed(file.info.name, failed.message);
  }
  open(): void {
    this.#session.openPart(this.place);
  }
}

export class OneList<R extends PartRows> {
  readonly parts: readonly ListPart<R>[];
  readonly joined: Joined;
  readonly #session: Session;
  readonly #make: MakeRows<R>;
  readonly #byKey: ReadonlyMap<string, ListPart<R>>;
  /** Those with rows, the one that was opened last at the end. */
  readonly #opened = new Set<ListPart<R>>();
  #isOver = false;

  /** @param before  its rows go on when they are still those of the views */
  constructor(session: Session, make: MakeRows<R>, host: JoinedHost, before: OneList<R> | null) {
    this.#session = session;
    this.#make = make;
    this.parts = session.inView.map((file) => new ListPart<R>(session, file));
    this.#byKey = new Map(this.parts.map((part) => [part.key, part]));
    this.joined = new Joined(this.parts, host);
    before?.stop();
    for (const part of this.parts) this.#take(part);
  }

  partOf(key: RowKey): ListPart<R> | null {
    return this.#byKey.get(splitKey(key).file) ?? null;
  }
  keyOf({ file, id }: Pick<LineRef, 'file' | 'id'>, active: Place | null): RowKey {
    return `${file ?? active?.file.info.id}/${id}`;
  }

  /** Whether these are still the files in view, in the same order. */
  isOf(files: readonly FileTab[]): boolean {
    return (
      files.length === this.parts.length && files.every((file, at) => this.parts[at]?.place === file.place)
    );
  }

  /** The view of a file is there, has gone, or could not be opened. */
  look(place: Place): void {
    const part = this.parts.find((one) => one.place === place);
    if (!part || this.#isOver) return;
    this.#take(part);
    this.#trim();
    this.joined.changed();
  }

  #take(part: ListPart<R>): void {
    const { windows } = part.place;
    if (windows === (part.rows?.windows ?? null)) return;
    part.rows?.stop();
    this.#opened.delete(part);
    part.rows = null;
    if (!windows) return;
    const rows = this.#make(part.place, windows, (id) => rowKey(part, id));
    part.rows = rows;
    this.#opened.add(part);
    const tell = () => {
      if (this.#isOver || part.rows !== rows) return;
      rows.changed();
      this.joined.changed();
    };
    windows.onChange(tell);
    windows.onFailure(tell); // which nobody else tells the list
  }

  /** Closes the views that were opened first, but none that is on the screen, comes next or has an editor. */
  #trim(): void {
    for (const part of this.#opened) {
      if (this.#opened.size <= UI_VIEWS_KEPT) return;
      if (this.joined.needs(part) || this.#isHeld(part.place)) continue;
      part.rows?.stop();
      part.rows = null;
      this.#opened.delete(part);
      this.#session.closePart(part.place);
    }
  }

  /** What is typed in a file would be lost with its view. */
  #isHeld(place: Place): boolean {
    const { editors } = this.#session;
    return Boolean(
      place === this.#session.place ||
        place.editor ||
        editors?.editing.holds(place) ||
        editors?.editor.holds(place),
    );
  }

  /** The key at which the list goes on when it was at this one in other files. `null`: at its end. */
  placeFor(key: RowKey, before: readonly string[]): RowKey | null {
    const { file } = splitKey(key);
    if (this.#byKey.has(file)) return key;
    const next = this.parts[placeBehind(file, before, [...this.#byKey.keys()])];
    // No record has this id. It leads to the first one of the file.
    return next ? rowKey(next, 'unread') : null; // not a text: an id
  }

  get keys(): readonly string[] {
    return [...this.#byKey.keys()];
  }

  stop(): void {
    this.#isOver = true;
    for (const { rows } of this.parts) rows?.stop();
  }
}
