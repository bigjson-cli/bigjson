// The client on a transport made by hand, with fake timers.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Backend } from '../src/backend.ts';
import { type ClientState, createClient, RequestError, type WindowPart } from '../src/client.ts';
import type { HelloAnswer, RequestMessage, ViewRecord } from '../src/protocol/index.ts';
import type { ConnectionState, ServerMessage, Transport } from '../src/transport.ts';

/** A connection whose server is the test. */
class HandMade implements Transport {
  state: ConnectionState = 'connecting';
  readonly sent: RequestMessage[] = [];
  readonly madeAt = Date.now();
  readonly #messages = new Set<(message: ServerMessage) => void>();
  readonly #states = new Set<(state: ConnectionState) => void>();

  send(message: RequestMessage): void {
    if (this.state === 'closed') throw new Error('The connection is closed.');
    this.sent.push(message);
  }
  onMessage(listener: (message: ServerMessage) => void): () => void {
    this.#messages.add(listener);
    return () => this.#messages.delete(listener);
  }
  onState(listener: (state: ConnectionState) => void): () => void {
    this.#states.add(listener);
    return () => this.#states.delete(listener);
  }
  close(): void {
    if (this.state !== 'closed') this.become('closed');
  }

  become(state: ConnectionState): void {
    this.state = state;
    for (const listener of this.#states) listener(state);
  }
  receive(message: object): void {
    for (const listener of this.#messages) listener(message as ServerMessage);
  }
  /** Opens, and answers `hello`. */
  welcome(hello: Partial<HelloAnswer> = {}): void {
    this.become('open');
    this.receive({ re: this.sent[0]?.id, version: '1.0.0', run: 'one', files: [], ...hello });
  }
  get ops(): string[] {
    return this.sent.map(({ op }) => op);
  }
}

const connections: HandMade[] = [];
const newest = () => connections.at(-1) as HandMade;
const backend: Backend = {
  connect: () => {
    connections.push(new HandMade());
    return newest();
  },
  upload: async () => '/copy',
};
const storage = new Map<string, string>();
const page = {
  version: '1.0.0',
  reload: vi.fn(),
  storage: {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
  },
};
const start = () => createClient(backend, page);

/** A client that is `open`, and its connection. */
function opened() {
  const client = start();
  const states: ClientState[] = [];
  client.onState((state) => states.push(state));
  newest().welcome();
  return { client, connection: newest(), states };
}

const record = (id: string): ViewRecord => ({ id, at: 0, number: 1, bytes: 1, valid: true, text: '1' });
const windowFields = { view: 1, from: { fraction: 0 }, dir: 1, count: 5, inclusive: true } as const;

beforeEach(() => {
  vi.useFakeTimers();
  connections.length = 0;
  storage.clear();
  page.reload.mockClear();
});
afterEach(() => vi.useRealTimers());

it('hello comes first', async () => {
  const client = start();
  const answer = client.request('fs.recent', {});
  expect(client.state).toBe('connecting');
  expect(newest().ops).toEqual(['hello', 'fs.recent']);
  newest().welcome();
  expect([client.state, client.hello?.run]).toEqual(['open', 'one']);
  newest().receive({ re: newest().sent[1]?.id, files: [] });
  expect(await answer).toMatchObject({ files: [] });
});

it('answers find their request', async () => {
  const { client, connection } = opened();
  const first = client.request('fs.complete', { prefix: 'a' });
  const second = client.request('fs.complete', { prefix: 'b' });
  const [, one, two] = connection.sent;
  connection.receive({ re: two?.id, paths: ['b'] });
  connection.receive({ re: one?.id, paths: ['a'] });
  expect([(await first).paths, (await second).paths]).toEqual([['a'], ['b']]);
});

it('an error with re rejects', async () => {
  const { client, connection } = opened();
  const errors = vi.fn();
  client.on('error', errors);
  const answer = client.request('file.open', { path: '/a' });
  const failed = expect(answer).rejects.toMatchObject({ code: 'not_found', message: 'No file at `/a`' });
  connection.receive({
    ev: 'error',
    re: connection.sent[1]?.id,
    code: 'not_found',
    message: 'No file at `/a`',
  });
  await failed;
  await expect(answer).rejects.toBeInstanceOf(RequestError);
  expect(errors).not.toHaveBeenCalled();

  connection.receive({ ev: 'error', code: 'internal', message: 'Something went wrong.' });
  expect(errors).toHaveBeenCalledOnce();
});

it('an abort sends cancel', async () => {
  const { client, connection } = opened();
  const stop = new AbortController();
  const answer = client.request('fs.recent', {}, stop.signal);
  const target = connection.sent[1]?.id;
  stop.abort();
  stop.abort();
  await expect(answer).rejects.toMatchObject({ code: 'cancelled' });
  expect(connection.sent.slice(2)).toEqual([{ id: expect.any(Number), op: 'cancel', target }]);
  connection.receive({ ev: 'error', re: target, code: 'cancelled', message: '' });

  await expect(client.request('fs.recent', {}, stop.signal)).rejects.toMatchObject({ code: 'cancelled' });
  expect(connection.sent).toHaveLength(3);
});

describe('a request whose end is waited for', () => {
  /** An export that was sent and then stopped, and what became of it. */
  function stopped() {
    const { client, connection } = opened();
    const stop = new AbortController();
    const fields = { view: 1, format: 'jsonl' } as const;
    const ended = vi.fn();
    const answer = client.request('export', fields, stop.signal, { waitsForEnd: true });
    answer.then(ended, ended);
    const target = connection.sent[1]?.id;
    stop.abort();
    expect(connection.sent.slice(2)).toEqual([{ id: expect.any(Number), op: 'cancel', target }]);
    return { client, connection, stop, answer, ended, target };
  }

  it('gives the answer that came all the same', async () => {
    const { connection, answer, ended, target } = stopped();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(ended).not.toHaveBeenCalled(); // still waiting
    connection.receive({ re: connection.sent[2]?.id }); // that of the `cancel`
    connection.receive({ re: target, records: 5, skipped: 0, failed: 0, path: '/a' });
    expect(await answer).toMatchObject({ records: 5, path: '/a' });
  });

  it('rejects when the server has stopped it', async () => {
    const { connection, answer, target } = stopped();
    connection.receive({ ev: 'error', re: target, code: 'cancelled', message: 'It was stopped.' });
    await expect(answer).rejects.toMatchObject({ code: 'cancelled', message: 'It was stopped.' });
  });

  it('rejects when the connection is lost', async () => {
    const { connection, answer } = stopped();
    connection.close();
    await expect(answer).rejects.toMatchObject({ code: 'disconnected' });
  });

  it('is not sent when it was stopped before', async () => {
    const { client, connection } = opened();
    const answer = client.request('fs.recent', {}, AbortSignal.abort(), { waitsForEnd: true });
    await expect(answer).rejects.toMatchObject({ code: 'cancelled' });
    expect(connection.ops).toEqual(['hello']);
  });
});

it('an error keeps its span', async () => {
  const { client, connection } = opened();
  const answer = client.openView({ file: 1, container: [], spec: { mode: 'filter', text: 'a ==' } });
  const refused = expect(answer).rejects.toMatchObject({ code: 'filter', span: { start: 4, end: 4 } });
  const re = connection.sent[1]?.id;
  connection.receive({ ev: 'error', re, code: 'filter', message: 'No.', span: { start: 4, end: 4 } });
  await refused;
  const other = client.request('fs.recent', {}).catch((error: RequestError) => error);
  connection.receive({ ev: 'error', re: connection.sent[2]?.id, code: 'internal', message: 'No.' });
  expect(await other).toMatchObject({ code: 'internal', span: undefined });
});

it('a refusal names its link', async () => {
  const { client, connection } = opened();
  const errors: Promise<RequestError>[] = [];
  for (const link of [0, undefined]) {
    errors.push(
      client.request('fs.recent', {}).then(
        () => expect.unreachable(),
        (error: RequestError) => error,
      ),
    );
    const re = connection.sent.at(-1)?.id;
    connection.receive({
      ev: 'error',
      re,
      code: 'filter',
      message: 'No.',
      ...(link !== undefined && { link }),
    });
  }
  const [first, second] = await Promise.all(errors);
  expect(first?.link).toBe(0);
  expect(second?.link).toBeUndefined();
});

it('a count can be stopped as long as the connection lives', async () => {
  const { client, connection } = opened();
  const answer = client.openView({ file: 1, container: [], spec: null });
  const target = connection.sent[1]?.id;
  connection.receive({ re: target, view: { id: 9, kind: 'list', records: 1, start: 0, end: 5 } });
  const { view, stopCount } = await answer;
  expect(view).toMatchObject({ id: 9 });
  stopCount();
  expect(connection.sent.at(-1)).toEqual({ id: expect.any(Number), op: 'cancel', target });
  connection.close(); // the view is gone with it
  stopCount();
  vi.advanceTimersByTime(1_000);
  newest().welcome();
  stopCount();
  expect(newest().ops).toEqual(['hello']);
});

describe('windows', () => {
  /** Asks for a window and notes what comes. */
  function ask() {
    const { client, connection } = opened();
    const parts: WindowPart[] = [];
    const failed = vi.fn();
    const stop = client.window(windowFields, { part: (part) => parts.push(part), failed });
    const re = connection.sent[1]?.id;
    const later = (id: string, end: 'pending' | 'end' | null) =>
      connection.receive({ ev: 'view.records', view: 1, re, records: [record(id)], end, checked: 0, rev: 0 });
    return { connection, parts, failed, stop, re, later };
  }

  it('late records belong to their window', () => {
    const { connection, parts, failed, re, later } = ask();
    connection.receive({ re, records: [], end: 'pending', checked: 0, rev: 0 });
    vi.advanceTimersByTime(500);
    later('a', 'pending');
    connection.receive({ ev: 'view.records', view: 1, re: 999, records: [record('x')], end: null });
    later('b', 'end');
    later('c', 'end'); // after the end: not a part of it
    expect(parts.map(({ records, end }) => [records.map(({ id }) => id), end])).toEqual([
      [[], 'pending'],
      [['a'], 'pending'],
      [['b'], 'end'],
    ]);
    expect(failed).not.toHaveBeenCalled();
  });

  it('records that come before the answer is read are kept', async () => {
    const { connection, parts, re, later } = ask();
    connection.receive({ re, records: [record('a')], end: 'pending', checked: 0, rev: 0 });
    later('b', 'pending');
    later('c', null);
    await Promise.resolve();
    expect(parts.flatMap(({ records }) => records.map(({ id }) => id))).toEqual(['a', 'b', 'c']);
  });

  it('a window can fail after its first part', () => {
    const { connection, failed, re, later } = ask();
    connection.receive({ re, records: [], end: 'pending', checked: 0, rev: 0 });
    connection.receive({ ev: 'error', re, code: 'read_failed', message: 'The file cannot be read.' });
    later('a', null);
    expect(failed.mock.calls).toEqual([[expect.objectContaining({ code: 'read_failed' })]]);
  });

  it('a stopped window is silent', () => {
    const { connection, parts, failed, stop, re, later } = ask();
    connection.receive({ re, records: [], end: 'pending', checked: 0, rev: 0 });
    stop();
    stop();
    later('a', 'end');
    connection.receive({ ev: 'error', re, code: 'cancelled', message: '' });
    expect(parts).toHaveLength(1);
    expect(failed).not.toHaveBeenCalled();
    expect(connection.ops).toEqual(['hello', 'view.window', 'cancel']);
  });
});

describe('a lost connection', () => {
  it('a lost connection is tried again', async () => {
    const { client, connection, states } = opened();
    const answer = client.request('fs.recent', {});
    const failed = expect(answer).rejects.toMatchObject({ code: 'disconnected' });
    const windowFailed = vi.fn();
    client.window(windowFields, { part: vi.fn(), failed: windowFailed });
    vi.advanceTimersByTime(60_000);
    const lostAt = Date.now();
    connection.close();
    await failed;
    expect(windowFailed).toHaveBeenCalledOnce();
    expect(client.state).toBe('reconnecting');
    newest().close();
    vi.advanceTimersByTime(1_000);
    newest().close();
    vi.advanceTimersByTime(1_000);
    expect(connections.slice(1).map(({ madeAt }) => madeAt - lostAt)).toEqual([0, 1_000, 2_000]);
    newest().welcome();
    expect(states).toEqual(['open', 'reconnecting', 'open']);
    vi.advanceTimersByTime(60_000);
    expect(connections).toHaveLength(4);
    expect(client.state).toBe('open');
  });

  it('another run stops the page', () => {
    const { client, connection, states } = opened();
    vi.advanceTimersByTime(60_000); // so that the first try comes at once
    connection.close();
    expect(newest()).not.toBe(connection);
    newest().welcome({ run: 'two' });
    // Now, and not only after the five seconds.
    expect([client.state, states.at(-1), client.hello?.run]).toEqual(['stopped', 'stopped', 'one']);
    expect(newest().state).toBe('closed');
    vi.advanceTimersByTime(60_000);
    expect(connections).toHaveLength(2);
  });

  it('after five seconds it stops', () => {
    const { client, connection } = opened();
    connection.close();
    for (let time = 0; time < 5_000; time += 100) {
      expect(client.state).toBe('reconnecting');
      newest().close();
      vi.advanceTimersByTime(100);
    }
    expect(client.state).toBe('stopped');
    const tries = connections.length;
    vi.advanceTimersByTime(60_000);
    expect(connections).toHaveLength(tries);
  });

  it('a try without an answer ends with the five seconds', () => {
    const { client, connection } = opened();
    vi.advanceTimersByTime(60_000);
    connection.close();
    newest().become('open'); // but `hello` is never answered
    vi.advanceTimersByTime(5_000);
    expect([client.state, newest().state]).toEqual(['stopped', 'closed']);
    expect(connections).toHaveLength(2);
  });

  it('a server that is not there at the start is tried again too', () => {
    const client = start();
    newest().close();
    expect(client.state).toBe('reconnecting');
    vi.advanceTimersByTime(1_000);
    newest().welcome();
    expect(client.state).toBe('open');
  });

  it('an old connection is not read any more', () => {
    const { client, connection } = opened();
    vi.advanceTimersByTime(60_000);
    connection.close();
    newest().welcome();
    const updated = vi.fn();
    client.on('files.updated', updated);
    connection.receive({ ev: 'files.updated', files: [] });
    expect(updated).not.toHaveBeenCalled();
    newest().receive({ ev: 'files.updated', files: [] });
    expect(updated).toHaveBeenCalledOnce();
  });

  it('a request without a connection is refused', async () => {
    const { client, connection } = opened();
    vi.advanceTimersByTime(60_000);
    connection.close();
    expect(newest()).not.toBe(connection);
    const refused = expect(client.request('fs.recent', {})).rejects.toMatchObject({ code: 'disconnected' });
    expect(newest().ops).toEqual(['hello']);
    await refused;
    client.close();
    expect(client.state).toBe('stopped');
    await expect(client.request('fs.recent', {})).rejects.toMatchObject({ code: 'disconnected' });
    const failed = vi.fn();
    client.window(windowFields, { part: vi.fn(), failed });
    expect(failed).not.toHaveBeenCalled(); // never from inside the call
    await Promise.resolve();
    expect(failed).toHaveBeenCalledOnce();
  });
});

it('another version reloads once', () => {
  start();
  newest().welcome({ version: '2.0.0' });
  expect(page.reload).toHaveBeenCalledOnce();
  start(); // the page after the reload
  newest().welcome({ version: '2.0.0' });
  expect(page.reload).toHaveBeenCalledOnce();
});
