// The fields of all files in view (design of the simple view, section 7). The program samples the
// files together: the page never adds up profiles, because a share of a share would not be right.
// No DOM.

import type { RequestError } from './client.ts';
import { TALLY_FILES_MAX } from './limits.ts';
import type { FileId, ProfileGetAnswer } from './protocol/index.ts';
import type { Text } from './text.ts';

/** ms without another click before the fields of a new choice are asked for. */
export const CHOICE_REST = 200;

export interface FieldsHost {
  /** `profile.get` of these files, in this order. Rejects with a `RequestError`. */
  get(files: readonly FileId[], signal: AbortSignal): Promise<ProfileGetAnswer>;
  /** `shown` is another one. */
  changed(): void;
}

/** A profile, and the files that it is about. */
interface Common {
  readonly files: readonly FileId[];
  readonly profile: ProfileGetAnswer;
}

/** Whether two profiles of a file say the same, with the types, the values and the suggestions. */
export function isSameProfile(one: ProfileGetAnswer, other: ProfileGetAnswer): boolean {
  if (one.sampled !== other.sampled || one.fields.length !== other.fields.length) return false;
  const saysOf = ({ sampled, whole, partly, fields, suggestions }: ProfileGetAnswer) =>
    JSON.stringify([sampled, whole, partly, fields, suggestions]);
  return saysOf(one) === saysOf(other);
}

export class CommonFields {
  readonly #host: FieldsHost;
  #files: readonly FileId[] = [];
  #shown: Common | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** The request that is on its way. */
  #asked: AbortController | null = null;
  /** One of the files has another profile since the request was sent. */
  #isOld = false;
  #refused: Text | null = null;

  constructor(host: FieldsHost) {
    this.#host = host;
  }

  /**
   * The newest fields that are known, with the files that they are of. After another choice these
   * are the ones before, until the program has answered. `null`: fewer than two files are in view,
   * nothing is known yet, or the program has refused the fields of this choice.
   */
  get shown(): Common | null {
    return this.#shown;
  }

  /** The files in view, when there are several. `analyze` names the same ones in the same order. */
  get files(): readonly FileId[] {
    return this.#files;
  }

  /** Several files are in view. */
  get isWanted(): boolean {
    return this.#files.length > 0;
  }

  /** These files are in view, in the order of the list. One file has the profile of its place. */
  look(files: readonly FileId[]): void {
    const next = files.length > 1 ? files.slice(0, TALLY_FILES_MAX) : [];
    if (next.length === this.#files.length && next.every((file, at) => file === this.#files[at])) return;
    this.#files = next;
    this.#refused = null;
    this.stop();
    if (next.length > 0) {
      this.#askSoon();
    } else if (this.#shown) {
      this.#shown = null;
      this.#host.changed();
    }
  }

  /** Why the program could give no fields of this choice when it was asked last. */
  get refused(): Text | null {
    return this.#refused;
  }

  /** `profile.ready` of a whole file: the common one can be another one, too. */
  heard(file: FileId): void {
    if (!this.#files.includes(file)) return;
    // The request goes on: files that grow all the time would let none come to its end.
    if (this.#asked) this.#isOld = true;
    else this.#askSoon();
  }

  /** The connection is there again: what was on its way is lost, and news as well. */
  again(): void {
    this.stop();
    if (this.#files.length > 0) this.#askSoon();
  }

  /** Nothing is asked for any more until something changes. */
  stop(): void {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    this.#asked?.abort();
    this.#asked = null;
  }

  /** News do not put it off: with many files they come one after the other. */
  #askSoon(): void {
    this.#timer ??= setTimeout(() => {
      this.#timer = undefined;
      void this.#ask();
    }, CHOICE_REST);
  }

  async #ask(): Promise<void> {
    const files = this.#files;
    const asked = new AbortController();
    this.#asked = asked;
    this.#isOld = false;
    const profile = await this.#host.get(files, asked.signal).catch((error: RequestError) => error);
    if (this.#asked !== asked) return;
    this.#asked = null;
    if (this.#isOld) this.#askSoon();
    if (profile instanceof Error) {
      // Nobody has refused it: it is asked for again when the connection is back.
      if (profile.code === 'disconnected') return;
      // The page goes on with what it has of these files, but not with the fields of others:
      // nothing would tell whose they are.
      if (this.#shown?.files !== files) this.#shown = null;
      this.#refused = profile.message;
    } else {
      this.#shown = { files, profile };
      this.#refused = null;
    }
    this.#host.changed();
  }
}
