// The pending changes of the open files as this tab knows them, and what the user can do
// with them. The server has them; all tabs share them.
import type { Client, RequestError } from './client.ts';
import type { FileTab, LineRef, Place, TabFile, TabPlace } from './files.ts';
import type {
  BulkAction,
  BulkPreviewAnswer,
  Change,
  ChangeEntry,
  ChangesUpdated,
  ContainerPath,
  FileId,
  RecordId,
  Anchor as SavedAnchor,
  SaveProgress,
  ValuePath,
} from './protocol/index.ts';

/** What is known of the pending changes of a file. */
export interface Pending {
  readonly count: number;
  /** The newest change state that this tab has heard of. */
  readonly rev: number;
  readonly undoable: boolean;
  readonly redoable: boolean;
  /** `null`: they were not asked for since the last change. Oldest first. */
  readonly entries: readonly ChangeEntry[] | null;
  /** So many older ones are not in `entries`. */
  readonly older: number;
  /** From 0 to 1 while a save runs. */
  readonly saving: number | null;
}

export const NOTHING_PENDING: Pending = {
  ...{ count: 0, rev: 0, undoable: false, redoable: false, entries: null, older: 0, saving: null },
};

/** What is being written in place of a record, or as a new one. */
export interface Editor {
  /** The record, or the one that the new one will follow; `null`: before the first. */
  readonly id: RecordId | null;
  readonly isNew: boolean;
  /** The draft. It lives here, because rows come and go. */
  text: string;
}

/** What the actions need of the session. `Session` makes one; nobody else does. */
export interface ChangeHost {
  readonly client: Client;
  readonly active: TabFile | null;
  readonly place: TabPlace | null;
  fileOf(id: FileId): TabFile | null;
  /**
   * Records are other ones now: `touched` of them, or `null` for any. What the caches of the
   * file hold of an older `rev` is asked for again; `pin` keeps its place on the screen.
   */
  refresh(file: TabFile, rev: number, touched: readonly RecordId[] | null, pin?: LineRef): void;
  /** The file was saved: its places have new ids. The views are gone. */
  moveTo(file: TabFile, anchors: readonly SavedAnchor[]): void;
  /** Topic `changes`: the pending changes, the editor, a save. */
  changed(file: TabFile): void;
  tell(message: string): void;
}

/** What the page can do with changes. None of these rejects, unless it says so. */
export class Changes {
  readonly #host: ChangeHost;

  constructor(host: ChangeHost) {
    this.#host = host;
  }

  /** `changes.updated`. */
  take(_event: ChangesUpdated): void {}

  /** `save.progress`. */
  progress(_event: SaveProgress): void {}

  /** Asks what is pending, when a file is shown whose changes this tab has not heard of. */
  async load(_file: TabFile): Promise<void> {}

  /** Whether the record can be edited now. Tells the reason when not. */
  mayEdit(_id: RecordId): boolean {
    return this.#host.place !== null && false;
  }

  /**
   * Adds a change to a record of the container on the screen. `pin` keeps its place. Resolves
   * with the id of a new record, `''` for any other change, and `null` when it was refused.
   */
  async add(_change: Change, _pin?: LineRef): Promise<RecordId | null> {
    return null;
  }

  /** A bulk change of what the view on the screen counts. Rejects with a `RequestError`, for the dialog. */
  async addBulk(_place: Place, _action: BulkAction): Promise<void> {}

  /** Rejects with a `RequestError`. A newer one makes this one end with `cancelled`. */
  preview(_place: Place, _action: BulkAction): Promise<BulkPreviewAnswer> {
    return Promise.reject(new Error('not yet') as RequestError);
  }

  async undo(): Promise<void> {}
  async redo(): Promise<void> {}
  async discard(): Promise<void> {}
  async revert(_seq: number): Promise<void> {}
  /** Takes back what has deleted a record: its own change, or tells that it was a bulk one. */
  async restore(_id: RecordId): Promise<void> {}

  /** Fills `Pending.entries`, with `more` by the ones before those that are there. */
  async list(_file: FileTab, _more = false): Promise<void> {}

  /** Rejects with a `RequestError`: the dialog that follows depends on its code. */
  async save(_file: FileTab, _force = false): Promise<void> {}
  /** Rejects as `save`. */
  async saveAs(_file: FileTab, _path: string, _overwrite = false): Promise<void> {}
  stopSaving(_file: FileTab): void {}
  /** A download of the changes as JSON. */
  async exportChanges(_file: FileTab): Promise<void> {}

  // ------------------------------------------------------------- the editor

  /** Opens the editor of a record, or of a new one after it. The one before it is dropped. */
  openEditor(_id: RecordId | null, _text: string, _isNew: boolean): void {}
  closeEditor(): void {}

  /**
   * The path in the file of a value that is shown in a record. `null`: it is not in the file
   * yet, which was told.
   */
  async find(_id: RecordId, _path: ValuePath): Promise<ContainerPath | null> {
    return null;
  }
}
