// The demo server behind a `Backend` that notes every request, and that can hold
// back or replace answers.
import type { Backend } from '../src/backend.ts';
import { type Client, createClient } from '../src/client.ts';
import type { DemoServer } from '../src/demo/server.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type { ErrorCode, RequestMessage } from '../src/protocol/index.ts';
import type { ConnectionState, Op, ServerMessage, Transport } from '../src/transport.ts';

/** `hold` keeps the request back until `release`; an object is the answer to it. */
type Reply = 'hold' | object | undefined;
type RequestTo<O extends Op> = Extract<RequestMessage, { op: O }>;

export class TestBackend implements Backend {
  readonly server: DemoServer;
  /** All requests of all connections, in order. */
  readonly sent: RequestMessage[] = [];
  /** Says what happens with a request. `undefined`: the demo server answers it. */
  reply: (message: RequestMessage) => Reply = () => undefined;
  /** Each message reaches the page in a turn of its own, as over a WebSocket. */
  inTurns = false;
  /** Says which messages of the server wait until `letIn`. Those that come later overtake them. */
  keepsBack: (message: ServerMessage) => boolean = () => false;
  #kept: (() => void)[] = [];
  upload = async (_file: File): Promise<string> => '/copy';
  #held: (() => void)[] = [];
  #newest: TestTransport | null = null;

  constructor(server: DemoServer) {
    this.server = server;
  }

  connect(): Transport {
    this.#newest = new TestTransport(this, createDemoTransport(this.server));
    return this.#newest;
  }

  hold(send: () => void): void {
    this.#held.push(send);
  }
  /** Lets go of the requests that were held back. */
  release(): void {
    this.reply = () => undefined;
    for (const send of this.#held.splice(0)) send();
  }
  keep(deliver: () => void): void {
    this.#kept.push(deliver);
  }
  /** Lets the messages in that were kept back. */
  letIn(): void {
    this.keepsBack = () => false;
    for (const deliver of this.#kept.splice(0)) deliver();
  }
  /** A message from the server. */
  push(message: object): void {
    this.#newest?.deliver(message);
  }
  /** The connection breaks. */
  lose(): void {
    this.#newest?.close();
  }
  requests<O extends Op>(op: O): RequestTo<O>[] {
    return this.sent.filter((message): message is RequestTo<O> => message.op === op);
  }
  count(op: Op): number {
    return this.requests(op).length;
  }
}

export const failure = (code: ErrorCode, message = `The server says ${code}.`) => ({
  ev: 'error',
  code,
  message,
});

class TestTransport implements Transport {
  readonly #backend: TestBackend;
  readonly #inner: Transport;
  readonly #listeners = new Set<(message: ServerMessage) => void>();

  constructor(backend: TestBackend, inner: Transport) {
    this.#backend = backend;
    this.#inner = inner;
    inner.onMessage((message) => {
      const deliver = () => this.deliver(message);
      if (backend.keepsBack(message)) backend.keep(deliver);
      else if (backend.inTurns) setTimeout(deliver);
      else deliver();
    });
  }
  get state(): ConnectionState {
    return this.#inner.state;
  }
  send(message: RequestMessage): void {
    this.#backend.sent.push(message);
    const forward = () => {
      if (this.state !== 'closed') this.#inner.send(message);
    };
    const reply = this.#backend.reply(message);
    if (reply === undefined) forward();
    else if (reply === 'hold') this.#backend.hold(forward);
    else setTimeout(() => this.deliver({ re: message.id, ...(reply as object) }));
  }
  deliver(message: object): void {
    if (this.state === 'closed') return;
    for (const listener of this.#listeners) listener(message as ServerMessage);
  }
  onMessage(listener: (message: ServerMessage) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }
  onState(listener: (state: ConnectionState) => void): () => void {
    return this.#inner.onState(listener);
  }
  close(): void {
    this.#inner.close();
  }
}

/** A client whose page never reloads. */
export function testClient(backend: Backend): Client {
  return createClient(backend, {
    version: '',
    reload: () => {},
    storage: { getItem: () => null, setItem: () => {} },
  });
}

/** Waits until something is true, turn by turn of the event loop. */
export async function until(isTrue: () => boolean, what = 'the condition'): Promise<void> {
  for (const end = Date.now() + 4_000; !isTrue(); ) {
    if (Date.now() > end) throw new Error(`Waited too long for ${what}.`);
    await new Promise((resolve) => setTimeout(resolve));
  }
}
