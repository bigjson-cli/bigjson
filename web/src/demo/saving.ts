// Save in the demo server. Nothing is written in truth: the records with their changes become
// the file, in memory, and each gets the place that it would have.
import type { Anchor, ContainerPath, OpenFile, RecordId, SaveAnswer } from '../protocol/index.ts';
import type { Text } from '../text.ts';
import * as editing from '../texts/editing.ts';
import * as files from '../texts/files.ts';
import * as saving from '../texts/saving.ts';
import type { Container } from './containers.ts';
import { type Call, Refusal, TAB_CLOSED } from './handler.ts';
import { diskOf } from './handlers/fs.ts';
import { follow } from './handlers/view.ts';
import { type IndexingOptions, nextStep } from './indexing.ts';
import { type Layered, layered } from './layered.ts';
import { type DemoRows, type Key, type Overlay, pathTo, rangeNow } from './overlay.ts';
import type { DemoFile, DemoServer, DemoTab, DemoView } from './server.ts';

/** A save tells how far it is in this many steps, `every` milliseconds apart, or when the test calls `step`. */
export type SavingOptions = IndexingOptions;

/** What a save does, one after the other: `SaveStep` in the core, up to the one that cannot fail. */
export type SaveStep =
  | 'compare'
  | 'allow'
  | 'clear'
  | 'room'
  | 'create'
  | 'write'
  | 'sync'
  | 'reopen'
  | 'compareAgain'
  | 'lastLook'
  | 'rename';

const BEFORE_WRITING: readonly SaveStep[] = ['compare', 'allow', 'clear', 'room', 'create'];
const AFTER_WRITING: readonly SaveStep[] = ['write', 'sync', 'reopen', 'compareAgain', 'lastLook', 'rename'];

/** Why a save fails in a step, when a test wants it to. */
function faultAt(step: SaveStep, { path, size }: OpenFile): Refusal {
  switch (step) {
    case 'compare':
    case 'compareAgain':
    case 'lastLook':
      return new Refusal('changed', files.changed);
    case 'allow':
      return new Refusal('cannot_replace', saving.hasNames(2));
    case 'room':
      return new Refusal('no_space', saving.tooLittleSpace(Math.floor(size / 2), size));
    case 'rename':
      return new Refusal('locked', saving.locked);
    default:
      // not a text: the words of a system
      return new Refusal('write_failed', files.cannotBeWritten(path, 'Input/output error (os error 5)'));
  }
}

/** What the user has chosen in Save as. */
interface Target {
  path: string;
  overwrite: boolean;
}

/** Before anything is written. */
function look(server: DemoServer, file: DemoFile, force: boolean, target: Target | null): void {
  const { onDisk, info } = file;
  // What was opened can still be read when the file is gone, so it can be saved elsewhere.
  if (onDisk === 'changed' || (onDisk === 'gone' && !target)) throw new Refusal('changed', files.changed);
  if (onDisk === 'grown' && !target && !force) throw new Refusal('busy', saving.stillGrowing(info.name));
  if (!target) return;
  const { path, overwrite } = target;
  const refuse = (text: Text) => new Refusal('write_failed', text);
  if (path === info.path) throw new Refusal('cannot_replace', saving.ownName);
  const open = server.files.find((other) => other.path === path);
  if (open) throw refuse(saving.targetIsOpen(open.name));
  const disk = diskOf(server);
  // not a text: the words of a system
  const [isFolder, noFolder] = ['Is a directory (os error 21)', 'No such file or directory (os error 2)'];
  if (disk.folders.has(path)) throw refuse(files.cannotBeWritten(path, isFolder));
  const folder = path.slice(0, path.lastIndexOf('/')) || '/';
  if (!path.startsWith('/') || !disk.folders.has(folder)) throw refuse(files.cannotBeWritten(path, noFolder));
  if (disk.files.has(path) && !overwrite) throw new Refusal('exists', files.exists(nameOf(path)));
}

const nameOf = (path: string): string => path.slice(path.lastIndexOf('/') + 1);

/** `save`, and with a `target` `save.as`. */
export async function saveFile(
  file: DemoFile,
  { force, target }: { force: boolean; target: Target | null },
  call: Call,
): Promise<SaveAnswer> {
  const { server, tab, signal } = call;
  if (file.saving) throw new Refusal('saving', editing.waitForSave);
  const { pending } = server;
  const overlay = pending.overlayOf(file);
  if (pending.count(file) === 0 && !target) {
    // Nothing is written, so the file on the disk does not matter. For the pages it ends as every save does.
    const anchors = anchorsIn(server, file, sameAnchor);
    server.closeViews(file);
    call.afterAnswer(() => tellDone(server, file, anchors));
    return { ...factsOf(server, file), anchors: anchors.get(tab) ?? [] };
  }
  look(server, file, force, target);

  let stop = () => {};
  const stopped = new Promise<never>((_, reject) => {
    stop = () => reject(new Refusal('cancelled', files.stopped));
  });
  stopped.catch(() => {}); // it may come when nobody waits any more
  // The user asked for it, so it goes on without the tab.
  const onAbort = () => signal.reason !== TAB_CLOSED && stop();
  signal.addEventListener('abort', onAbort);
  file.saving = { stop };
  const reach = (step: SaveStep) => {
    if (server.failSaveAt !== step) return;
    server.failSaveAt = null;
    throw faultAt(step, file.info);
  };
  const { size: total } = file.info;
  const tell = (share: number) =>
    server.sendToAll({
      ...{ ev: 'save.progress', file: file.info.id, written: Math.floor(total * share), total, done: false },
    });
  const tellFailed = () => {
    const facts = { file: file.info.id, written: 0, total, done: true, failed: true };
    // After the answer to the tab that asked.
    setTimeout(() => server.isOpen(file) && server.sendToAll({ ev: 'save.progress', ...facts }));
  };
  let root: Layered;
  try {
    for (const step of BEFORE_WRITING) reach(step);
    const { saves } = server;
    for (let step = 0; saves && step < saves.steps; step++) {
      tell(step / saves.steps);
      await Promise.race([nextStep(saves), stopped]);
    }
    root = await written(overlay, stopped);
    for (const step of AFTER_WRITING) reach(step);
    file.saving = null;
    look(server, file, force, target);
  } catch (error) {
    file.saving = null;
    tellFailed();
    throw error;
  } finally {
    signal.removeEventListener('abort', onAbort);
  }

  // From here on nothing waits, so nobody sees a half of it.
  let anchors: ReturnType<typeof anchorsIn>;
  try {
    const moved = new Moved(overlay, root);
    anchors = anchorsIn(server, file, (view) => moved.anchorOf(view));
    server.takeSaved(file, root, target?.path ?? null, (path) => moved.pathOf(path));
  } catch (error) {
    // Only a fault of the demo comes here. No page may wait for ever.
    tellFailed();
    throw error;
  }
  const tellAll = () => {
    tellDone(server, file, anchors);
    server.tellFiles();
    server.fields.resume();
    pending.tellProfiles(file);
  };
  if (signal.aborted) tellAll();
  else call.afterAnswer(tellAll);
  return { ...factsOf(server, file), anchors: anchors.get(tab) ?? [] };
}

/** Where each view on a file leads after a save, for each tab. */
function anchorsIn(server: DemoServer, file: DemoFile, anchorOf: (view: DemoView) => Anchor) {
  return new Map<DemoTab, Anchor[]>(
    [...server.tabs].map((tab) => [
      tab,
      [...tab.views.values()].filter((view) => view.file === file).map(anchorOf),
    ]),
  );
}

/** Every tab waits for this end of a save, whoever has asked for it. */
function tellDone(server: DemoServer, file: DemoFile, anchors: ReadonlyMap<DemoTab, Anchor[]>): void {
  const { id, size } = file.info;
  for (const tab of server.tabs) {
    const own = anchors.get(tab) ?? [];
    tab.send({ ev: 'save.progress', file: id, written: size, total: size, done: true, anchors: own });
  }
}

/** The records with their changes. Many are worked out in the pace of the event loop. */
async function written({ root }: Overlay, stopped: Promise<never>): Promise<Layered> {
  const work = layered(root, root.container.start);
  for (;;) {
    const step = work.next();
    if (step.done) return step.value;
    await Promise.race([new Promise((resolve) => setTimeout(resolve)), stopped]);
  }
}

function factsOf(server: DemoServer, file: DemoFile): Omit<SaveAnswer, 'anchors'> {
  const { size } = file.info;
  // Made up: the demo has no bytes. They are others after each save.
  const hash = (salt: number) => (size * 31 + file.rev * 7 + salt).toString(16).padStart(64, '0');
  return {
    file: server.infoOf(file),
    identity: { size, mtime: Date.now(), head: hash(1), tail: hash(2) },
  };
}

/** Of a save that had nothing to do. */
function sameAnchor({ id, path, hint: { anchor, keep } }: DemoView): Anchor {
  return { view: id, container: path, anchor, ids: Object.fromEntries(keep.map((one) => [one, one])) };
}

/** Where everything is after a save. */
class Moved {
  readonly #overlay: Overlay;
  readonly #root: Layered;

  constructor(overlay: Overlay, root: Layered) {
    this.#overlay = overlay;
    this.#root = root;
  }

  /** The path of a container. `null`: it is gone. */
  pathOf(path: ContainerPath): ContainerPath | null {
    const { unit, index, inner } = this.#overlay.place(path);
    if (unit.isGone) return null;
    const list = unit.parent && this.#root.positionOf(unit.parent.index);
    if (unit.parent && list === null) return null;
    const above = list === null ? [] : [this.#root.record(list).id];
    if (index === null || !inner) return above;
    const layer = list === null ? this.#root : (this.#root.record(list).inside() as Layered);
    // A list that nobody has touched is the same one: its map, if it has one, is of an older save.
    const position = layer === unit.container ? index : layer.positionOf(index);
    if (position === null) return null;
    const now = unit.now(index);
    let steps: ContainerPath | null = inner.steps;
    if (now) {
      const range = now.has(inner) ? rangeNow(now.splices, inner.from, inner.to) : null;
      steps = range && pathTo(now.text, range.from);
    }
    return steps && [...above, list === null ? layer.record(position).id : position, ...steps];
  }

  anchorOf({ id: view, path, hint }: DemoView): Anchor {
    const container = this.pathOf(path);
    if (!container) return { view, container, anchor: null, ids: {} };
    const rows = this.#overlay.rowsOf(this.#overlay.place(path));
    const idOf = this.#idsIn(rows, follow(this.#root, container));
    const ids: Partial<Record<RecordId, RecordId>> = {};
    for (const old of hint.keep) {
      const cursor = rows.find(old);
      const found = cursor && idOf(cursor.id ?? cursor.index);
      if (found) ids[old] = found;
    }
    return { view, container, anchor: hint.anchor && beside(rows, hint.anchor, idOf), ids };
  }

  /** The new id of a record of a container. `null`: it was deleted. */
  #idsIn(rows: DemoRows, now: Container): (key: Key) => RecordId | null {
    if (now === rows.container) return (key) => (typeof key === 'number' ? now.record(key).id : null);
    if ('positionOf' in now) {
      const layer = now as Layered;
      return (key) => {
        const position = layer.positionOf(key);
        return position === null ? null : layer.record(position).id;
      };
    }
    // Inside a record: those that are left, one after the other.
    const ids = new Map<Key, RecordId>();
    for (let at = rows.end(1); at.index < rows.container.count; at = rows.beside(at, 1)) {
      const row = rows.rowAt(at);
      if (row && row.state !== 'deleted') ids.set(row.key, now.record(ids.size).id);
    }
    return (key) => ids.get(key) ?? null;
  }
}

/** The new id of a record, or of the nearest one that is left: below it, else above. */
function beside(rows: DemoRows, id: RecordId, idOf: (key: Key) => RecordId | null): RecordId | null {
  const start = rows.find(id);
  if (!start) return null;
  for (const dir of [1, -1] as const) {
    for (let at = start; ; at = rows.beside(at, dir)) {
      const row = rows.rowAt(at);
      if (!row) break;
      const found = idOf(row.key);
      if (found) return found;
    }
  }
  return null;
}
