import type { AnswerMessage, Answers, ClientRequest, RequestMessage, ServerEvent } from './protocol/index.ts';

/** The name of a request. */
export type Op = ClientRequest['op'];

// `Omit` alone turns a union into one type with only the common fields, so
// `prefs.set` would lose the tie between `key` and `value`. `T extends unknown`
// applies it to each member of the union by itself.
type WithoutOp<T> = T extends unknown ? Omit<T, 'op'> : never;

/** The fields of a request, without `id` and `op`. */
export type Fields<O extends Op> = WithoutOp<Extract<ClientRequest, { op: O }>>;

/** The name of an event. */
export type EventName = ServerEvent['ev'];

/** An event by its name. */
export type EventOf<E extends EventName> = Extract<ServerEvent, { ev: E }>;

/**
 * What the server sends. Look for `ev` first: only a message without it is an
 * answer, because the events `error` and `view.records` can have a `re` too.
 */
export type ServerMessage = ServerEvent | AnswerMessage<Answers[Op]>;

/**
 * - `connecting`: the state at the start.
 * - `open`: messages go both ways.
 * - `closed`: the end, whether the page closed it, the connection was lost, or
 *   it could never be made. It never opens again: to connect again, make a new
 *   transport.
 */
export type ConnectionState = 'connecting' | 'open' | 'closed';

/**
 * One connection between the page and the server: a pipe for messages. It does
 * not know what they mean. Matching answers to requests is the client's work.
 *
 * Every message crosses as JSON text. The receiver gets a copy, never the
 * sender's object, and only what JSON can carry.
 *
 * **Order.** Requests reach the server in the order of the calls to `send`.
 * Messages of the server reach the listeners in the order in which it sent
 * them. But the server works on several requests at once, so answers can come in
 * another order than their requests: only `re` says what an answer belongs to.
 *
 * **One end for each request.** While the connection is open, the server ends
 * every request with exactly one of these: an answer with its `re`, or the event
 * `error` with its `re`. One request can get both: a `view.window` that was
 * answered with the end `pending` goes on in `view.records` events, and an
 * `error` can still end those.
 *
 * **Never at once.** No listener is called from inside `send`, or in the same
 * turn of the event loop as the request it answers. No message and no `open`
 * comes in the turn in which the transport was made, so listeners added right
 * then miss nothing.
 */
export interface Transport {
  /** The state now. */
  readonly state: ConnectionState;

  /**
   * Sends a request. The caller chooses `id`, a different one for each request
   * of this transport.
   *
   * - While `connecting`, the request is kept and sent when the connection opens,
   *   before any later one. If it never opens, the request is lost.
   * - When `closed`, it throws an `Error` and sends nothing.
   * - A value that has no JSON text, such as a `bigint`, throws a `TypeError`.
   */
  send(message: RequestMessage): void;

  /**
   * Calls `listener` with every message of the server, answers and events alike.
   * A failed request is not an exception: it comes as the event `error`.
   *
   * @returns stops the calls
   */
  onMessage(listener: (message: ServerMessage) => void): () => void;

  /**
   * Calls `listener` after each change of `state`, not with the state it has now.
   *
   * After `closed` no message comes. Requests that have no answer by then never
   * get one, so the client gives them up here.
   *
   * @returns stops the calls
   */
  onState(listener: (state: ConnectionState) => void): () => void;

  /**
   * Closes the connection. `state` is `closed`, and its listeners have been
   * called, when this returns. A second call does nothing.
   */
  close(): void;
}
