// In which file each step of this tab was, when records of several files are changed by turns. The
// program keeps the steps of each file, and nobody there knows the order among the files. No DOM, no
// requests.
import type { FileId } from './protocol/index.ts';

export type StepKind = 'undo' | 'redo';

/** What can be taken back, or brought back, in a file now. */
export interface StepsOf {
  readonly id: FileId;
  readonly undoable: boolean;
  readonly redoable: boolean;
}

/** One step. Another object each time, so that it can be told from others in its file. */
export interface FileStep {
  readonly file: FileId;
  /** The program has made it. */
  isMade: boolean;
}

/**
 * The steps that this tab knows the order of, the newest last. It is an order of files and no more:
 * whatever a file has as its last step is what the program takes back there.
 */
export class FileSteps {
  #done: FileStep[] = [];
  #undone: FileStep[] = [];

  /** A change is sent. It has its place among the others from now on, however long the answer takes. */
  begin(file: FileId): FileStep {
    const step = { file, isMade: false };
    this.#done.push(step);
    return step;
  }

  /** The program has made it. What could be brought back in its file is gone. */
  taken(step: FileStep): void {
    step.isMade = true;
    this.#undone = this.#undone.filter(({ file }) => file !== step.file);
  }

  /** It was refused, or has changed nothing. */
  dropped(step: FileStep): void {
    this.#done = this.#done.filter((one) => one !== step);
  }

  /**
   * Another tab has made one on top of ours: it has to go before ours can. Where there is none of ours
   * below it, nobody here knows when it was, and `next` comes to it in the end.
   */
  madeElsewhere(file: FileId): void {
    const below = this.#done.findLastIndex((step) => step.file === file);
    if (below >= 0) this.#done.splice(below + 1, 0, { file, isMade: true });
    this.#undone = this.#undone.filter((step) => step.file !== file);
  }

  /** The last step of a file was taken back, or brought back. It is the first one for the way back. */
  walked(kind: StepKind, file: FileId): void {
    const [from, to] = kind === 'undo' ? [this.#done, this.#undone] : [this.#undone, this.#done];
    const at = from.findLastIndex((step) => step.file === file && step.isMade);
    const [step = { file, isMade: true }] = at < 0 ? [] : from.splice(at, 1);
    to.push(step);
  }

  /** The file was saved, read again or closed: it has no steps any more. */
  forget(file: FileId): void {
    this.#done = this.#done.filter((step) => step.file !== file);
    this.#undone = this.#undone.filter((step) => step.file !== file);
  }

  /**
   * In which of these files the next step is: that of the newest step whose order is known, else the
   * first one that has any. A step in another file is passed over, and stays. `null`: there is none.
   * `files` are as they are now: what one cannot do any more is forgotten.
   */
  next(kind: StepKind, files: readonly StepsOf[]): FileId | null {
    const open = new Map(files.map((file) => [file.id, file]));
    const isGone = (step: FileStep, can: 'undoable' | 'redoable') =>
      step.isMade && open.get(step.file)?.[can] === false;
    this.#done = this.#done.filter((step) => !isGone(step, 'undoable'));
    this.#undone = this.#undone.filter((step) => !isGone(step, 'redoable'));
    const known = kind === 'undo' ? this.#done : this.#undone;
    const newest = known.findLast((step) => step.isMade && open.has(step.file));
    if (newest) return newest.file;
    return files.find((file) => (kind === 'undo' ? file.undoable : file.redoable))?.id ?? null;
  }
}
