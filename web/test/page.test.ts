// @vitest-environment happy-dom
import { beforeEach, expect, it } from 'vitest';
import { runDemo } from '../src/demo/page.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type { OpenFile, RequestMessage, ViewRecord } from '../src/protocol/index.ts';
import type { ServerMessage, Transport } from '../src/transport.ts';
import { settle } from './connect.ts';

let root: HTMLElement;
beforeEach(() => {
  root = document.createElement('main');
  document.body.replaceChildren(root);
});

const lines = () => [...root.querySelectorAll('.records li')].map((line) => line.textContent);

async function click(label: string): Promise<void> {
  const found = [...root.querySelectorAll('button')].find((button) => button.textContent === label);
  if (!found) throw new Error(`no button "${label}"`);
  found.click();
  await settle();
}

async function start(transport: Transport): Promise<void> {
  runDemo(root, transport);
  await settle();
}

it('shows the four files, and the records of the chosen one as text', async () => {
  await start(createDemoTransport());
  const names = [...root.querySelectorAll('.files button')].map((button) => button.textContent);
  expect(names).toEqual(['events-2026-12.jsonl', 'orders.json', 'users.jsonl', 'clickstream-2026.jsonl']);

  await click('users.jsonl');
  expect(lines()).toHaveLength(50);
  expect(lines()[0]).toMatch(/^1\{"id":1,"name":/);
});

it('shows the next window after the first', async () => {
  await start(createDemoTransport());
  await click('users.jsonl');
  await click('Next records');
  expect(lines()).toHaveLength(100);
  expect(lines()[50]).toMatch(/^51\{"id":51,/);
});

it('leads into `orders` and back', async () => {
  await start(createDemoTransport());
  await click('orders.json');
  expect(lines()).toHaveLength(3);
  const zoom = root.querySelectorAll<HTMLButtonElement>('.records li:last-child button');
  expect(zoom).toHaveLength(1);
  zoom[0]?.click();
  await settle();
  expect(lines()).toHaveLength(50);
  expect(lines()[0]).toMatch(/^1\{"id":700000,/);

  await click('Back to the file');
  expect(lines()).toHaveLength(3);
});

it('shows the file that was clicked last', async () => {
  await start(createDemoTransport());
  await click('events-2026-12.jsonl');
  const buttons = [...root.querySelectorAll<HTMLButtonElement>('.files button')];
  buttons[3]?.click();
  buttons[1]?.click();
  buttons[2]?.click();
  await settle();
  expect(root.querySelector('.place .name')?.textContent).toBe('users.jsonl');
  expect(lines()).toHaveLength(50);
  expect(root.querySelector('.note')?.textContent).toBe('');
});

it('shows HTML in names, keys and values as text and creates no element', async () => {
  const html = '<script>alert(1)</script><b>bold</b><img src=x onerror=alert(1)>';
  await start(transportWith(html));
  await click(html);
  expect(lines()).toEqual([`1${html}: ${html}: ${JSON.stringify(html)}`]);
  expect(root.querySelectorAll('script, b, img')).toHaveLength(0);
});

/** A transport that answers with one record, with `html` in every text. */
function transportWith(html: string): Transport {
  const file: OpenFile = {
    id: 1,
    path: html,
    name: html,
    kind: 'json',
    size: 1,
    pending: 0,
    records: 1,
  };
  const record: ViewRecord = {
    id: '0',
    at: 0,
    number: 1,
    key: html,
    bytes: 1,
    valid: false,
    reason: html,
    text: JSON.stringify(html),
  };
  const answers: Record<string, object> = {
    hello: { files: [file] },
    'view.open': { view: { id: 1, kind: 'object', records: 1, start: 0, end: 1 } },
    'view.window': { rev: 0, records: [record], end: 'end', checked: 0 },
  };
  const listeners = new Set<(message: ServerMessage) => void>();
  return {
    state: 'open',
    send({ id, op }: RequestMessage) {
      setTimeout(() => {
        for (const listener of listeners) listener({ re: id, ...answers[op] } as ServerMessage);
      });
    },
    onMessage(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    onState: () => () => {},
    close() {},
  };
}
