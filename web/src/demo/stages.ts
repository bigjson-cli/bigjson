// The trees of stages of the demo server, and what a chain of them means.
import type {
  ContainerPath,
  FileId,
  SessionPlace,
  SessionView,
  Stage,
  StageChange,
  StageFilter,
  StagesAnswer,
} from '../protocol/index.ts';
import { type Condition, compile } from './evaluate.ts';
import { Refusal } from './handler.ts';
import { FILTER_BYTES } from './limits.ts';
import { QueryError } from './query.ts';
import type { DemoFile, DemoServer } from './server.ts';
import { isBlank, utf8Length } from './text.ts';

const notYet = () => new Refusal('internal', 'This version of bigjson cannot do this yet.');

/** The trees of the open files, by the id of the file and the path of the container. */
export class DemoStages {
  // biome-ignore lint/complexity/noUselessConstructor: the bodies of package w need the server.
  constructor(_server: DemoServer) {}

  /** Takes the tree of the open session at the first question. */
  get(_file: DemoFile, _container: ContainerPath): Stage[] {
    throw notYet();
  }

  /** Throws a `Refusal`. */
  change(_file: DemoFile, _container: ContainerPath, _change: StageChange): StagesAnswer {
    throw notYet();
  }

  forget(_file: FileId): void {}

  /** As `Trees::fill` in the program: only in the places that `view` names. */
  fill(view: SessionView): SessionView {
    return view;
  }

  /** As `KnownTrees::put_into`, for a place of the state that stays. */
  putInto(place: SessionPlace): SessionPlace {
    return place;
  }

  /** As `KnownTrees::add_missing`. */
  addMissing(places: readonly SessionPlace[]): SessionPlace[] {
    return [...places];
  }
}

/** The condition of `view.open`. `null`: all records. Throws a `Refusal`, with `link`. */
export function conditionOf(text: string, within: readonly StageFilter[]): Condition | null {
  if (utf8Length(text) > FILTER_BYTES) throw new Refusal('filter', 'This filter is too long');
  if (within.length > 0) throw notYet();
  if (isBlank(text)) return null;
  try {
    return compile(text);
  } catch (error) {
    if (!(error instanceof QueryError)) throw error;
    const { code, message, start, end } = error;
    throw new Refusal(code, message, { start, end });
  }
}

/** As `joined_text` in the core. */
export function joinedText(_within: readonly StageFilter[]): string {
  throw notYet();
}
