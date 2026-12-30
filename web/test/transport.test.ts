// What `src/transport.ts` promises, checked on the demo transport.
import { describe, expect, it, vi } from 'vitest';
import { DemoServer, DemoTab } from '../src/demo/server.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type { RequestMessage } from '../src/protocol/index.ts';
import * as terminal from '../src/texts/terminal.ts';
import type { ConnectionState, ServerMessage, Transport } from '../src/transport.ts';
import { connect, settle } from './connect.ts';

function record(transport: Transport): { messages: ServerMessage[]; states: ConnectionState[] } {
  const messages: ServerMessage[] = [];
  const states: ConnectionState[] = [];
  transport.onMessage((message) => messages.push(message));
  transport.onState((state) => states.push(state));
  return { messages, states };
}

const ids = (messages: ServerMessage[]) => messages.map((message) => ('re' in message ? message.re : null));

describe('answers', () => {
  it('an answer carries the `re` of its request', async () => {
    const transport = createDemoTransport();
    const { messages } = record(transport);
    transport.send({ id: 41, op: 'hello' });
    transport.send({ id: 7, op: 'hello' });
    await settle();
    expect(ids(messages)).toEqual([41, 7]);
  });

  it('an answer never arrives in the turn of its request', async () => {
    const transport = createDemoTransport();
    const { messages } = record(transport);
    await settle();
    transport.send({ id: 1, op: 'hello' });
    await Promise.resolve();
    expect(messages).toEqual([]);
    await settle();
    expect(ids(messages)).toEqual([1]);
  });

  it('answers can come in another order than their requests', async () => {
    const server = new DemoServer({ delay: (message) => (message.id === 1 ? 20 : 0) });
    const transport = createDemoTransport(server);
    const { messages } = record(transport);
    transport.send({ id: 1, op: 'hello' });
    transport.send({ id: 2, op: 'hello' });
    await vi.waitUntil(() => messages.length === 2);
    expect(ids(messages)).toEqual([2, 1]);
  });

  it('`hello` answers with the open files', async () => {
    const { ask } = connect();
    const hello = await ask('hello', {});
    expect(hello.files.map(({ name, kind, records, pending }) => [name, kind, records, pending])).toEqual([
      ['events-2026-12.jsonl', 'jsonl', 1_000_000, 0],
      ['orders.json', 'json', 3, 0],
      ['users.jsonl', 'jsonl', 48_210, 0],
      ['clickstream-2026.jsonl', 'jsonl', 1_200_000_000, 0],
    ]);
    expect(hello.limits.windowRecords).toBe(200);
    expect(hello).toMatchObject({ readOnly: false, roots: [] });
    expect(hello.run).not.toBe((await connect().ask('hello', {})).run);
  });
});

describe('failed requests', () => {
  it('an `op` without a handler gets the error `internal`, as in the program', async () => {
    const { ask, lastId } = connect();
    const error = await ask('schema.infer', { file: 1, container: [] }).catch((event) => event);
    expect(error).toMatchObject({ ev: 'error', re: lastId(), code: 'internal' });
    expect(error.message).toBe(terminal.notYet);
  });

  it.each([
    ['no JSON', '{"id": 1', undefined],
    ['no object', 'null', undefined],
    ['no `id`', '{"op": "hello"}', undefined],
    ['no `op`', '{"id": 3}', 3],
  ])('a message with %s gets the error `bad_request`', async (_, text, re) => {
    const received: string[] = [];
    new DemoTab(new DemoServer(), (answer) => received.push(answer)).receive(text);
    expect(received).toEqual([]);
    await settle();
    expect(received.map((answer) => JSON.parse(answer))).toEqual([
      { ev: 'error', code: 'bad_request', message: expect.any(String), ...(re !== undefined && { re }) },
    ]);
  });
});

describe('messages cross as JSON text', () => {
  it('a value without JSON text cannot be sent', () => {
    const transport = createDemoTransport();
    const message = { id: 1n, op: 'hello' } as unknown as RequestMessage;
    expect(() => transport.send(message)).toThrow(TypeError);
  });

  it('a change to a message after sending, or to an answer, does not reach the other side', async () => {
    const { ask, transport } = connect();
    const { messages } = record(transport);
    const message: RequestMessage = { id: 900, op: 'hello' };
    transport.send(message);
    message.id = 901;
    await settle();
    expect(ids(messages)).toEqual([900]);

    (await ask('hello', {})).files.length = 0;
    expect((await ask('hello', {})).files).toHaveLength(4);
  });
});

describe('the state of the connection', () => {
  it('is `connecting`, then `open`, then `closed`', async () => {
    const transport = createDemoTransport();
    const { states } = record(transport);
    expect(transport.state).toBe('connecting');
    await settle();
    expect(transport.state).toBe('open');
    transport.close();
    expect(transport.state).toBe('closed');
    transport.close();
    expect(states).toEqual(['open', 'closed']);
  });

  it('a request sent before it is open is kept, and goes before later ones', async () => {
    const transport = createDemoTransport();
    const { messages } = record(transport);
    transport.onState((state) => {
      if (state === 'open') transport.send({ id: 2, op: 'hello' });
    });
    transport.send({ id: 1, op: 'hello' });
    await settle();
    expect(ids(messages)).toEqual([1, 2]);
  });

  it('a request sent after it is closed throws', () => {
    const transport = createDemoTransport();
    transport.close();
    expect(() => transport.send({ id: 1, op: 'hello' })).toThrow('closed');
  });

  it('nothing comes after `closed`, also when it never opened', async () => {
    const early = createDemoTransport();
    const seen = record(early);
    early.send({ id: 1, op: 'hello' });
    early.close();
    const open = createDemoTransport();
    const seenOpen = record(open);
    await settle();
    open.send({ id: 1, op: 'hello' });
    open.close();
    await settle();
    expect([seen.messages, seen.states]).toEqual([[], ['closed']]);
    expect([seenOpen.messages, seenOpen.states]).toEqual([[], ['open', 'closed']]);
  });

  it('a listener can be taken away', async () => {
    const transport = createDemoTransport();
    const messages: ServerMessage[] = [];
    const stop = transport.onMessage((message) => messages.push(message));
    stop();
    transport.send({ id: 1, op: 'hello' });
    await settle();
    expect(messages).toEqual([]);
  });
});
