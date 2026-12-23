import type { RequestMessage } from './protocol/index.ts';
import type { ConnectionState, ServerMessage, Transport } from './transport.ts';

/** A connection over a WebSocket. */
export function createSocketTransport(url: string): Transport {
  return new SocketTransport(url);
}

class SocketTransport implements Transport {
  state: ConnectionState = 'connecting';
  readonly #socket: WebSocket;
  #waiting: string[] = [];
  readonly #messageListeners = new Set<(message: ServerMessage) => void>();
  readonly #stateListeners = new Set<(state: ConnectionState) => void>();

  constructor(url: string) {
    this.#socket = new WebSocket(url);
    this.#socket.onopen = () => {
      if (this.state === 'closed') return;
      for (const text of this.#waiting) this.#socket.send(text);
      this.#waiting = [];
      this.#setState('open');
    };
    this.#socket.onmessage = ({ data }: MessageEvent<string>) => this.#receive(data);
    // A connection that cannot be made reports an error and then the end.
    this.#socket.onclose = () => this.#end();
  }

  send(message: RequestMessage): void {
    if (this.state === 'closed') throw new Error('The connection is closed.');
    const text = JSON.stringify(message);
    if (this.state === 'open') this.#socket.send(text);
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
    this.#end();
    this.#socket.close();
  }

  #receive(text: string): void {
    for (const listener of this.#messageListeners) {
      if (this.state === 'closed') return;
      listener(JSON.parse(text) as ServerMessage); // each gets a copy of its own
    }
  }

  #end(): void {
    if (this.state === 'closed') return;
    this.#waiting = [];
    this.#setState('closed');
  }

  #setState(state: ConnectionState): void {
    this.state = state;
    for (const listener of this.#stateListeners) listener(state);
  }
}
