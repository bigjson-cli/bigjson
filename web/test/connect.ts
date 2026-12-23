import { DemoServer } from '../src/demo/server.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type { Answers, ErrorReport, ServerEvent } from '../src/protocol/index.ts';
import type { EventName, EventOf, Fields, Op, Transport } from '../src/transport.ts';

/** One tab of a demo server, as a test uses it. */
export interface TestTab {
  transport: Transport;
  /** Everything that is no answer, in order. */
  events: ServerEvent[];
  /** The id that `ask` used last. */
  lastId: () => number;
  /** Resolves with the answer, or rejects with the event `error`. */
  ask: <O extends Op>(op: O, fields: Fields<O>) => Promise<Answers[O]>;
  /** The next event with this name. */
  next: <E extends EventName>(ev: E) => Promise<EventOf<E>>;
}

export function connect(server: DemoServer = new DemoServer()): TestTab {
  const transport = createDemoTransport(server);
  const events: ServerEvent[] = [];
  const waiting = new Map<
    number,
    { resolve: (answer: never) => void; reject: (error: ErrorReport) => void }
  >();
  let id = 0;
  transport.onMessage((message) => {
    if (!('ev' in message)) {
      waiting.get(message.re)?.resolve(message as never);
      return;
    }
    events.push(message);
    if (message.ev === 'error' && message.re !== undefined) waiting.get(message.re)?.reject(message);
  });
  return {
    transport,
    events,
    lastId: () => id,
    ask: (op, fields) =>
      new Promise((resolve, reject) => {
        id += 1;
        waiting.set(id, { resolve, reject });
        transport.send({ id, op, ...fields } as Parameters<Transport['send']>[0]);
      }),
    next: (ev) =>
      new Promise((resolve) => {
        const stop = transport.onMessage((message) => {
          if (!('ev' in message) || message.ev !== ev) return;
          stop();
          resolve(message as never);
        });
      }),
  };
}

/**
 * Waits until everything that was asked for has been answered. It counts turns of
 * the event loop, not time, so it is long enough on a busy computer too: opening a
 * connection and answering a request take one turn each.
 */
export async function settle(): Promise<void> {
  for (let turn = 0; turn < 40; turn++) await new Promise((resolve) => setTimeout(resolve));
}
