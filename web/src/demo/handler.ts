// What a handler of the demo server is made of. See `server.ts`.
import type { Answers, ErrorCode, ServerEvent, TextRange } from '../protocol/index.ts';
import type { Text } from '../text.ts';
import type { Fields, Op } from '../transport.ts';
import type { DemoServer, DemoTab } from './server.ts';

/** What a handler can use besides the fields of its request. */
export interface Call {
  /** The `id` of the request, for the `re` of an event. */
  readonly id: number;
  /** The open files, shared by all tabs. */
  readonly server: DemoServer;
  /** The tab that asked, with its views. */
  readonly tab: DemoTab;
  /** Aborted when the request is stopped with `cancel` or the tab is closed. */
  readonly signal: AbortSignal;
  /** Sends an event to this tab now, so before the answer. For all tabs: `server.sendToAll`. */
  send(event: ServerEvent): void;
  /**
   * Runs `work` after the answer was sent. For events that must come later than
   * the answer, such as `view.records`. The request can be stopped until `work`
   * is done. Several calls run one after the other.
   */
  afterAnswer(work: () => void | Promise<void>): void;
}

/** Answers one kind of request. To fail, it throws a `Refusal`. */
export type Handler<O extends Op> = (fields: Fields<O>, call: Call) => Answers[O] | Promise<Answers[O]>;

/** The default export of a file in `handlers/`. */
export type Handlers = { readonly [O in Op]?: Handler<O> };

/** The reason of `Call.signal` when the tab is gone, and nobody has stopped the request. */
export const TAB_CLOSED = Symbol('closed');

/** Thrown by a handler: the request is answered by the event `error`. */
export class Refusal extends Error {
  /** One of the catalogue. */
  declare readonly message: Text;
  readonly code: ErrorCode;
  /** What to underline in the text of a filter. */
  readonly span: TextRange | undefined;
  /** The place in `within` of the filter that is wrong. */
  readonly link: number | undefined;

  constructor(code: ErrorCode, message: Text, span?: TextRange, link?: number) {
    super(message);
    this.code = code;
    this.span = span;
    this.link = link;
  }
}
