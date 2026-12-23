import type { RequestMessage } from '../protocol/index.ts';
import type { ConnectionState, ServerMessage, Transport } from '../transport.ts';
import { DemoServer, DemoTab } from './server.ts';

/**
 * A connection to a demo server. Two transports on the same server are two tabs
 * on the same bigjson: they share the open files, but not the views.
 */
export function createDemoTransport(server: DemoServer = new DemoServer()): Transport {
  return new DemoTransport(server);
}

class DemoTransport implements Transport {
  state: ConnectionState = 'connecting';
  #tab: DemoTab | null = null;
  #waiting: string[] = [];
  readonly #messageListeners = new Set<(message: ServerMessage) => void>();
  readonly #stateListeners = new Set<(state: ConnectionState) => void>();

  constructor(server: DemoServer) {
    setTimeout(() => {
      if (this.state === 'closed') return;
      const tab = new DemoTab(server, (text) => this.#receive(text));
      this.#tab = tab;
      for (const text of this.#waiting) tab.receive(text);
      this.#waiting = [];
      this.#setState('open');
    });
  }

  send(message: RequestMessage): void {
    if (this.state === 'closed') throw new Error('The connection is closed.');
    const text = JSON.stringify(message);
    if (this.#tab) this.#tab.receive(text);
    else this.#waiting.push(text);
  }

  onMessage(listener: (message: ServerMessage) => void): () => void {
    this.#messageListeners.add(listener);
    return () => this.#messageListeners.delete(listener);
  }

  onState(listener: (state: ConnectionState) => void): () => void {
    this.#stateListeners.add(listener);
    return () => this.#stateListeners.delete(listener);
  }

  close(): void {
    if (this.state === 'closed') return;
    this.#tab?.close();
    this.#waiting = [];
    this.#setState('closed');
  }

  #receive(text: string): void {
    for (const listener of this.#messageListeners) {
      if (this.state === 'closed') return; // an earlier listener closed it
      listener(JSON.parse(text) as ServerMessage); // each gets a copy of its own
    }
  }

  #setState(state: ConnectionState): void {
    this.state = state;
    for (const listener of this.#stateListeners) listener(state);
  }
}
