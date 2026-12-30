// The protocol over a connection: it finds the answer to each request, and
// connects again when the connection is lost.
import { version } from '../package.json';
import type { Backend } from './backend.ts';
import { RECONNECT_INTERVAL, RECONNECT_TIME_MAX } from './limits.ts';
import type {
  AnswerMessage,
  Answers,
  DocumentError,
  ErrorCode,
  HelloAnswer,
  RequestMessage,
  TextRange,
  View,
  ViewRecord,
  ViewWindowAnswer,
  WindowEnd,
} from './protocol/index.ts';
import { data, type Text, told } from './text.ts';
import * as common from './texts/common.ts';
import * as files from './texts/files.ts';
import type { EventName, EventOf, Fields, Op, ServerMessage, Transport } from './transport.ts';

export class RequestError extends Error {
  /** A sentence for the user: one of the catalogue, or what the server has said. */
  declare readonly message: Text;
  /** `disconnected`: the connection was lost before the answer came. */
  readonly code: ErrorCode | 'disconnected';
  /** With `filter` and `regex`: what to underline in the text that was sent. */
  readonly span?: TextRange;
  /** The place in `within` of the filter that is wrong. */
  readonly link?: number;

  constructor(code: ErrorCode | 'disconnected', message: Text, span?: TextRange, link?: number) {
    super(message);
    this.name = 'RequestError';
    this.code = code;
    if (span) this.span = span;
    if (link !== undefined) this.link = link;
  }
}

/** What to tell of a request that failed, or of a fault of the page. */
export const messageOf = (error: unknown): Text =>
  error instanceof RequestError
    ? error.message
    : data(error instanceof Error ? error.message : String(error));

/** `stopped` is final: the server is gone, or it is another run. */
export type ClientState = 'connecting' | 'open' | 'reconnecting' | 'stopped';

/** One answer to a window, the first or a later one. */
export interface WindowPart {
  records: ViewRecord[];
  /** `pending`: more parts follow. */
  end: WindowEnd | null;
  checked: number;
  rev: number;
  syntaxError?: DocumentError;
}

export interface WindowListener {
  part(part: WindowPart): void;
  failed(error: RequestError): void;
}

export interface Client {
  readonly state: ClientState;
  /** The newest answer to `hello`. `null` before the first one. */
  readonly hello: HelloAnswer | null;
  /**
   * Rejects with a `RequestError`. An aborted `signal` sends `cancel`; the promise
   * then rejects with `cancelled`. While there is no connection, a request is
   * refused with `disconnected`; only one from before the first `hello` waits.
   *
   * With `waitsForEnd` an abort sends `cancel` too, but the promise settles only with
   * what the server says: the answer, if the request was done all the same, or its error.
   */
  request<O extends Op>(
    op: O,
    fields: Fields<O>,
    signal?: AbortSignal,
    options?: { waitsForEnd?: boolean },
  ): Promise<Answers[O]>;
  /** Like `request('view.open')`; `stopCount` works as long as the view is open. */
  openView(fields: Fields<'view.open'>): Promise<{ view: View; stopCount(): void }>;
  /**
   * `view.window` with its late records. `failed` ends it. The returned function
   * cancels it; no call comes after that.
   */
  window(fields: Fields<'view.window'>, on: WindowListener): () => void;
  /** `Backend.upload`. */
  upload(file: File, signal?: AbortSignal): Promise<string>;
  /**
   * Returns a function that stops the calls. Also for `error` events without `re`;
   * those with `re` are never passed on.
   */
  on<E extends EventName>(ev: E, listener: (event: EventOf<E>) => void): () => void;
  /** After each change of `state`. `open` after `reconnecting` means the same run, with no views. */
  onState(listener: (state: ClientState) => void): () => void;
  close(): void;
}

/** What the client needs to know of the page it runs in. */
export interface PageFacts {
  /** The version that the page was built for. */
  version: string;
  reload(): void;
  /** Survives a reload. */
  storage: Pick<Storage, 'getItem' | 'setItem'>;
}

/** Connects at once and sends `hello` first on every connection. */
export function createClient(backend: Backend, page: PageFacts = thisPage()): Client {
  return new ProtocolClient(backend, page);
}

const thisPage = (): PageFacts => ({
  version,
  reload: () => location.reload(),
  // Looked up late: a browser that refuses storage throws at the name already.
  storage: {
    getItem: (key) => sessionStorage.getItem(key),
    setItem: (key, value) => sessionStorage.setItem(key, value),
  },
});

const RELOADED_FOR = 'bigjson-reloaded-for';

/** A request that has no answer yet, or a window that waits for more records. */
interface Waiting {
  answer(message: AnswerMessage<Answers[Op]>): void;
  /** Only for a window. */
  later?(part: WindowPart): void;
  failed(error: RequestError): void;
}

const disconnected = () => new RequestError('disconnected', common.connectionLost);

class ProtocolClient implements Client {
  state: ClientState = 'connecting';
  hello: HelloAnswer | null = null;
  readonly #backend: Backend;
  readonly #page: PageFacts;
  #transport: Transport | null = null;
  #lastId = 0;
  readonly #waiting = new Map<number, Waiting>();
  readonly #listeners = new Map<EventName, Set<(event: never) => void>>();
  readonly #stateListeners = new Set<(state: ClientState) => void>();
  /** When the newest connection was started. */
  #startedAt = 0;
  #retry: ReturnType<typeof setTimeout> | undefined;
  #deadline: ReturnType<typeof setTimeout> | undefined;

  constructor(backend: Backend, page: PageFacts) {
    this.#backend = backend;
    this.#page = page;
    this.#connect();
  }

  request<O extends Op>(
    op: O,
    fields: Fields<O>,
    signal?: AbortSignal,
    options: { waitsForEnd?: boolean } = {},
  ): Promise<Answers[O]> {
    return new Promise((resolve, reject) => {
      const cancelled = () => reject(new RequestError('cancelled', files.stopped));
      if (signal?.aborted) {
        cancelled();
        return;
      }
      const stop = () => {
        if (options.waitsForEnd) {
          this.#sendCancel(id);
          return;
        }
        this.#cancel(id);
        cancelled();
      };
      const settled = () => signal?.removeEventListener('abort', stop);
      const id = this.#send(op, fields, {
        answer: (message) => {
          settled();
          resolve(message as unknown as Answers[O]);
        },
        failed: (error) => {
          settled();
          reject(error);
        },
      });
      signal?.addEventListener('abort', stop, { once: true });
    });
  }

  openView(fields: Fields<'view.open'>): Promise<{ view: View; stopCount(): void }> {
    const transport = this.#transport;
    return new Promise((resolve, reject) => {
      const target = this.#send('view.open', fields, {
        answer: (message) => {
          const { view } = message as unknown as Answers['view.open'];
          // With its connection the view is gone, and its count.
          const stopCount = () => {
            if (this.#transport === transport) this.#sendCancel(target);
          };
          resolve({ view, stopCount });
        },
        failed: reject,
      });
    });
  }

  window(fields: Fields<'view.window'>, on: WindowListener): () => void {
    const id = this.#send('view.window', fields, {
      // `#receive` reads both kinds of parts in the order in which they come.
      answer: (message) => on.part(message as unknown as ViewWindowAnswer),
      later: (part) => on.part(part),
      failed: (error) => on.failed(error),
    });
    return () => this.#cancel(id);
  }

  upload(file: File, signal?: AbortSignal): Promise<string> {
    return this.#backend.upload(file, signal);
  }

  on<E extends EventName>(ev: E, listener: (event: EventOf<E>) => void): () => void {
    let listeners = this.#listeners.get(ev);
    if (!listeners) {
      listeners = new Set();
      this.#listeners.set(ev, listeners);
    }
    listeners.add(listener);
    return () => listeners.delete(listener);
  }

  onState(listener: (state: ClientState) => void): () => void {
    this.#stateListeners.add(listener);
    return () => this.#stateListeners.delete(listener);
  }

  close(): void {
    this.#stop();
  }

  // ------------------------------------------------------------- one request

  #send<O extends Op>(op: O, fields: Fields<O>, waiting: Waiting): number {
    this.#lastId += 1;
    const id = this.#lastId;
    this.#waiting.set(id, waiting);
    const transport = this.#transport;
    const canSend = this.state === 'open' || this.state === 'connecting' || op === 'hello';
    if (canSend && transport && transport.state !== 'closed') {
      transport.send({ id, op, ...fields } as unknown as RequestMessage);
    } else {
      // Never from inside the call, as with a real answer.
      queueMicrotask(() => this.#fail(id, disconnected()));
    }
    return id;
  }

  /** Forgets a request, and tells the server unless it has answered. */
  #cancel(target: number): void {
    if (this.#waiting.delete(target)) this.#sendCancel(target);
  }

  #sendCancel(target: number): void {
    // While it connects again, nothing that was asked for has reached the server.
    if (this.state === 'reconnecting' || !this.#transport || this.#transport.state === 'closed') return;
    this.#lastId += 1;
    this.#transport.send({ id: this.#lastId, op: 'cancel', target });
  }

  #fail(id: number, error: RequestError): void {
    const waiting = this.#waiting.get(id);
    this.#waiting.delete(id);
    waiting?.failed(error);
  }

  #receive(message: ServerMessage): void {
    if (!('ev' in message)) {
      const waiting = this.#waiting.get(message.re);
      const goesOn = waiting?.later && (message as unknown as ViewWindowAnswer).end === 'pending';
      if (!goesOn) this.#waiting.delete(message.re);
      waiting?.answer(message);
      return;
    }
    if (message.ev === 'error') {
      // The user cannot do anything about it: it is a fault of the page.
      if (message.code === 'bad_request') console.error(`bigjson: ${message.message}`);
      if (message.re !== undefined) {
        this.#fail(
          message.re,
          new RequestError(message.code, told(message.message), message.span, message.link),
        );
        return;
      }
    }
    if (message.ev === 'view.records') {
      const waiting = this.#waiting.get(message.re);
      if (message.end !== 'pending') this.#waiting.delete(message.re);
      waiting?.later?.(message);
    }
    for (const listener of [...(this.#listeners.get(message.ev) ?? [])]) {
      (listener as (event: ServerMessage) => void)(message);
    }
  }

  // ---------------------------------------------------------- the connection

  #connect(): void {
    this.#startedAt = Date.now();
    const transport = this.#backend.connect();
    this.#transport = transport;
    transport.onMessage((message) => {
      if (transport === this.#transport) this.#receive(message);
    });
    transport.onState((state) => {
      if (state === 'closed' && transport === this.#transport) this.#lost();
    });
    this.#send(
      'hello',
      {},
      {
        answer: (message) => this.#welcome(message as unknown as HelloAnswer),
        // A server that cannot even say hello is as good as none.
        failed: () => transport.close(),
      },
    );
  }

  #welcome(hello: HelloAnswer): void {
    if (this.hello && this.hello.run !== hello.run) {
      this.#stop();
      return;
    }
    this.hello = hello;
    clearTimeout(this.#deadline);
    this.#deadline = undefined;
    this.#checkVersion(hello.version);
    this.#setState('open');
  }

  /** A page of another version than the server is loaded again, once. */
  #checkVersion(version: string): void {
    const { storage, reload } = this.#page;
    if (version === this.#page.version) return;
    try {
      if (storage.getItem(RELOADED_FOR) === version) return;
      storage.setItem(RELOADED_FOR, version);
    } catch {
      return; // Without a memory it could reload for ever.
    }
    reload();
  }

  #lost(): void {
    this.#transport = null;
    this.#deadline ??= setTimeout(() => this.#stop(), RECONNECT_TIME_MAX);
    const wait = this.#startedAt + RECONNECT_INTERVAL - Date.now();
    const wasReconnecting = this.state === 'reconnecting';
    this.state = 'reconnecting';
    this.#failAll();
    if (!wasReconnecting) this.#tellState();
    if (this.state !== 'reconnecting') return; // a listener has closed the client
    clearTimeout(this.#retry);
    if (wait <= 0) this.#connect();
    else this.#retry = setTimeout(() => this.#connect(), wait);
  }

  #stop(): void {
    if (this.state === 'stopped') return;
    clearTimeout(this.#retry);
    clearTimeout(this.#deadline);
    this.state = 'stopped';
    const transport = this.#transport;
    this.#transport = null;
    transport?.close();
    this.#failAll();
    this.#tellState();
  }

  #failAll(): void {
    for (const id of [...this.#waiting.keys()]) this.#fail(id, disconnected());
  }

  #setState(state: ClientState): void {
    if (this.state === state) return;
    this.state = state;
    this.#tellState();
  }

  #tellState(): void {
    for (const listener of [...this.#stateListeners]) listener(this.state);
  }
}
