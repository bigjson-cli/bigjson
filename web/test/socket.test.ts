// The product's connection and upload, on a `WebSocket` and a `fetch` made by hand.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { serverBackend } from '../src/backend.ts';
import { RequestError } from '../src/client.ts';
import type { ServerMessage } from '../src/transport.ts';

class FakeSocket {
  static newest: FakeSocket;
  readonly url: string;
  readonly sent: string[] = [];
  readonly close = vi.fn();
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;

  constructor(url: string) {
    this.url = url;
    FakeSocket.newest = this;
  }
  send(text: string): void {
    this.sent.push(text);
  }
}

beforeEach(() => {
  vi.stubGlobal('location', { host: 'localhost:9999' });
  vi.stubGlobal('WebSocket', FakeSocket);
});
afterEach(() => vi.unstubAllGlobals());

it('the address is that of the page', () => {
  serverBackend().connect();
  expect(FakeSocket.newest.url).toBe('ws://localhost:9999/ws');
});

describe('the socket keeps the promises of a transport', () => {
  it('a request before it is open is kept, and goes before later ones', () => {
    const transport = serverBackend().connect();
    transport.onState(() => transport.send({ id: 2, op: 'hello' }));
    transport.send({ id: 1, op: 'hello' });
    expect(FakeSocket.newest.sent).toEqual([]);
    FakeSocket.newest.onopen?.();
    expect(transport.state).toBe('open');
    expect(FakeSocket.newest.sent).toEqual(['{"id":1,"op":"hello"}', '{"id":2,"op":"hello"}']);
  });

  it('messages arrive as objects until it is closed', () => {
    const transport = serverBackend().connect();
    const messages: ServerMessage[] = [];
    const states: string[] = [];
    transport.onMessage((message) => messages.push(message));
    transport.onState((state) => states.push(state));
    FakeSocket.newest.onopen?.();
    FakeSocket.newest.onmessage?.({ data: '{"re":1}' });
    transport.close();
    expect(states).toEqual(['open', 'closed']);
    FakeSocket.newest.onmessage?.({ data: '{"re":2}' });
    FakeSocket.newest.onclose?.();
    transport.close();
    expect(messages).toEqual([{ re: 1 }]);
    expect(states).toEqual(['open', 'closed']);
    expect(FakeSocket.newest.close).toHaveBeenCalled();
    expect(() => transport.send({ id: 3, op: 'hello' })).toThrow('closed');
  });

  it('a connection that cannot be made is closed', () => {
    const transport = serverBackend().connect();
    FakeSocket.newest.onclose?.();
    expect(transport.state).toBe('closed');
  });
});

describe('uploads', () => {
  const answer = (status: number, body: string) => vi.fn(async () => new Response(body, { status }));

  it('an upload sends the name encoded', async () => {
    const fetched = answer(200, '{"path":"/cache/copies/1.json"}');
    vi.stubGlobal('fetch', fetched);
    const file = new File(['{}'], 'ä b.json');
    expect(await serverBackend().upload(file)).toBe('/cache/copies/1.json');
    expect(fetched).toHaveBeenCalledWith('/upload', {
      method: 'POST',
      headers: { 'X-File-Name': '%C3%A4%20b.json' },
      body: file,
    });
  });

  it('a failed upload has its reason', async () => {
    vi.stubGlobal('fetch', answer(500, '{"code":"upload","message":"The disk is full."}'));
    const failed = await serverBackend()
      .upload(new File([], 'a.json'))
      .catch((error) => error);
    expect(failed).toBeInstanceOf(RequestError);
    expect(failed).toMatchObject({ code: 'upload', message: 'The disk is full.' });
  });

  it('a refusal without JSON is a failed upload', async () => {
    vi.stubGlobal('fetch', answer(403, 'Forbidden'));
    await expect(serverBackend().upload(new File([], 'a.json'))).rejects.toMatchObject({ code: 'upload' });
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')));
    await expect(serverBackend().upload(new File([], 'a.json'))).rejects.toMatchObject({ code: 'upload' });
  });

  it('an upload can be stopped', async () => {
    let given: AbortSignal | undefined;
    vi.stubGlobal('fetch', (_: string, { signal }: { signal: AbortSignal }) => {
      given = signal;
      return new Promise((_resolve, reject) => {
        signal.addEventListener('abort', () => reject(signal.reason));
      });
    });
    const stop = new AbortController();
    const copy = serverBackend().upload(new File([], 'a.json'), stop.signal);
    stop.abort();
    await expect(copy).rejects.toMatchObject({ code: 'cancelled' });
    expect(given?.aborted).toBe(true);
  });
});
