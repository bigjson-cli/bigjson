// The pending changes of the demo server. It holds its records in memory, so a change is a
// new text for a record; the rules of the texts are those of the program, by the cases of
// `crates/bigjson-core/tests/edits/cases.json`.
import type { BulkAction, Change, ChangeEntry, ContainerPath, FileId, RecordId } from '../protocol/index.ts';
import type { Container, DemoRecord } from './containers.ts';
import type { DemoFile, DemoServer, DemoView } from './server.ts';

/** A record as it looks now. */
export interface DemoRow {
  id: RecordId;
  record: DemoRecord;
  state?: 'edited' | 'inserted' | 'deleted';
  changed: readonly (string | number)[][];
}

export class DemoPending {
  readonly #server: DemoServer;

  constructor(server: DemoServer) {
    this.#server = server;
  }

  /** Throws a `Refusal`. */
  add(_file: DemoFile, _change: Change, _view: DemoView | null): { seq: number; id?: RecordId } {
    throw new Error(`${this.#server.run}: not yet`);
  }

  step(_file: DemoFile, _step: 'undo' | 'redo' | 'discard' | { revert: number }): void {}

  list(_file: DemoFile): ChangeEntry[] {
    return [];
  }

  /** The rows of a container in their order. `null`: none is touched. */
  rowsOf(_file: DemoFile, _path: ContainerPath, _container: Container): DemoRow[] | null {
    return null;
  }

  forget(_file: FileId): void {}
}

/** As `overlay::text::act` in the core. */
export function acted(record: string, _action: Exclude<BulkAction, { op: 'delete' }>): string {
  return record;
}
