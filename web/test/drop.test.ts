// @vitest-environment happy-dom
// Files that are dropped on the page.
import { afterEach, expect, it, vi } from 'vitest';
import { RequestError } from '../src/client.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { button, closePages, openPage } from './panels-page.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];
const EVENTS = events.dir + events.name;
const ORDERS = orders.dir + orders.name;

afterEach(closePages);

function drag(type: string, files: File[], types = ['Files']): Event {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(event, 'dataTransfer', { value: { types, files } });
  window.dispatchEvent(event);
  return event;
}

const file = (content = 'abcdefghij', name = 'events-2026-12.jsonl') =>
  new File([content], name, { lastModified: 1234 });

const dialog = () => document.querySelector('dialog.dropped');
const shown = () => dialog()?.textContent?.replace(/\s+/g, ' ') ?? '';
const pathField = () => dialog()?.querySelector('input[aria-label="Full path"]') as HTMLInputElement | null;

type Matches = { path: string }[];

/** The page, with an answer to `fs.locate` and no file open. */
async function start(matches: Matches, sure = true) {
  const page = await openPage({ samples: [events, orders] }, (backend) => {
    backend.reply = ({ op }) => (op === 'fs.locate' ? { matches, sure } : undefined);
  });
  const openFiles = vi.spyOn(page.session, 'openFiles');
  return { ...page, openFiles };
}

it('the overlay follows the drag', async () => {
  await start([]);
  const overlay = $('drop-overlay');
  drag('dragenter', []);
  drag('dragenter', []);
  expect(overlay.hidden).toBe(false);
  expect(drag('dragover', []).defaultPrevented).toBe(true);
  drag('dragleave', []);
  expect(overlay.hidden).toBe(false);
  drag('dragleave', []);
  expect(overlay.hidden).toBe(true);
  drag('dragenter', []);
  expect(drag('drop', [file()]).defaultPrevented).toBe(true);
  expect(overlay.hidden).toBe(true);
});

it('a sure match opens', async () => {
  const { backend, openFiles } = await start([{ path: ORDERS }]);
  drag('drop', [file()]);
  await until(() => openFiles.mock.calls.length > 0, 'the file to open');
  expect(openFiles).toHaveBeenCalledExactlyOnceWith([ORDERS]);
  const [locate] = backend.requests('fs.locate');
  expect(locate).toMatchObject({ name: 'events-2026-12.jsonl', size: 10, mtime: 1234 });
  // SHA-256 of `abcdefghij`.
  const hash = '72399361da6a7754fec986dca5b7cbaf1c810a28ded4abaf56b2106d06cb78b0';
  expect([locate?.head, locate?.tail]).toEqual([hash, hash]);
  await until(() => dialog() === null, 'the dialog to close');
});

it('both hashes of a short file', async () => {
  const { backend } = await start([]);
  drag('drop', [file('0123456789', 'short.json')]);
  await until(() => backend.count('fs.locate') === 1, 'the request');
  const [locate] = backend.requests('fs.locate');
  expect(locate?.head).toMatch(/^[0-9a-f]{64}$/);
  expect(locate?.tail).toBe(locate?.head);
});

it('the hashes cover the start and the end', async () => {
  const { backend } = await start([]);
  const part = 64 * 1024;
  drag('drop', [file(`${'a'.repeat(part)}${'b'.repeat(part)}`)]);
  await until(() => backend.count('fs.locate') === 1, 'the request');
  drag('drop', [file('a'.repeat(part))]);
  await until(() => backend.count('fs.locate') === 2, 'the request');
  drag('drop', [file('b'.repeat(part))]);
  await until(() => backend.count('fs.locate') === 3, 'the request');
  const [both, first, last] = backend.requests('fs.locate');
  expect(both?.head).toBe(first?.head);
  expect(both?.tail).toBe(last?.tail);
  expect(both?.head).not.toBe(both?.tail);
});

it('several matches are offered', async () => {
  const { openFiles } = await start([{ path: EVENTS }, { path: ORDERS }]);
  drag('drop', [file()]);
  await until(() => shown().includes(ORDERS), 'the list');
  expect(shown()).toContain(EVENTS);
  expect(openFiles).not.toHaveBeenCalled();
  button(ORDERS, dialog() as Element).click();
  expect(openFiles).toHaveBeenCalledExactlyOnceWith([ORDERS]);
  await until(() => dialog() === null, 'the dialog to close');
});

it('without hashes the user confirms', async () => {
  const { backend, openFiles } = await start([{ path: ORDERS }], false);
  vi.stubGlobal('crypto', { randomUUID: () => 'x' }); // as on a page over plain HTTP
  drag('drop', [file()]);
  await until(() => shown().includes(ORDERS), 'the match');
  const [locate] = backend.requests('fs.locate');
  expect(locate).not.toHaveProperty('head');
  expect(locate).not.toHaveProperty('tail');
  expect(openFiles).not.toHaveBeenCalled();
  button('Open', dialog() as Element).click();
  expect(openFiles).toHaveBeenCalledExactlyOnceWith([ORDERS]);
});

it('no match', async () => {
  const { openFiles } = await start([]);
  drag('drop', [file()]);
  await until(() => pathField() !== null, 'the path field');
  expect(shown()).toContain('Opening the dropped file');
  expect(shown()).toContain('Could not find this file. Browsers do not reveal where a dropped file lives.');
  expect(shown()).toContain('Open a copy (needs 10 B free)');
  expect(shown()).toContain('Changes go to the copy, not to your file.');
  expect(pathField()?.placeholder).toBe('Paste its full path');
  const field = pathField() as HTMLInputElement;
  field.value = ORDERS;
  field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
  expect(openFiles).toHaveBeenCalledExactlyOnceWith([ORDERS]);
});

it('a path that does not open says why', async () => {
  await start([]);
  drag('drop', [file()]);
  await until(() => pathField() !== null, 'the path field');
  (pathField() as HTMLInputElement).value = '/nowhere.json';
  button('Open', dialog() as Element).click();
  await until(() => shown().includes('No file at `/nowhere.json`'), 'the reason');
  expect(pathField()).not.toBeNull();
});

it('two dropped files', async () => {
  await start([]);
  drag('drop', [file('a', 'one.json'), file('b', 'two.json')]);
  await until(() => (dialog()?.querySelectorAll('input').length ?? 0) === 2, 'both rows');
  expect(shown()).toContain('Opening 2 dropped files');
});

it('a copy', async () => {
  const { backend, openFiles } = await start([]);
  const upload = vi.fn(async (_file: File) => ORDERS);
  backend.upload = upload;
  const dropped = file();
  drag('drop', [dropped]);
  await until(() => pathField() !== null, 'the path field');
  button('Open a copy (needs 10 B free)', dialog() as Element).click();
  await until(() => openFiles.mock.calls.length > 0, 'the copy to open');
  expect(upload).toHaveBeenCalledOnce();
  expect(upload.mock.calls[0]?.[0]).toBe(dropped);
  expect(openFiles).toHaveBeenCalledExactlyOnceWith([ORDERS]);

  backend.upload = async () => {
    throw new RequestError('upload', 'The disk is full.');
  };
  drag('drop', [file()]);
  await until(() => pathField() !== null, 'the path field');
  button('Open a copy (needs 10 B free)', dialog() as Element).click();
  await until(() => shown().includes('The disk is full.'), 'the reason');
  expect(pathField()).not.toBeNull();
});

it('a copy can be stopped', async () => {
  const { backend, session, openFiles } = await start([]);
  let signal: AbortSignal | undefined;
  session.client.upload = (_file, given) =>
    new Promise((_, reject) => {
      signal = given;
      given?.addEventListener('abort', () => reject(new RequestError('cancelled', 'The copy was stopped.')));
    });
  drag('drop', [file()]);
  await until(() => pathField() !== null, 'the path field');
  button('Open a copy (needs 10 B free)', dialog() as Element).click();
  expect(shown()).toContain('Copying');
  expect(pathField()).toBeNull();
  button('Cancel', dialog() as Element).click();
  expect(signal?.aborted).toBe(true);
  await settle();
  expect(pathField()).not.toBeNull();
  expect(shown()).not.toContain('The copy was stopped.');
  expect(openFiles).not.toHaveBeenCalled();
  expect(backend.count('file.open')).toBe(0);

  // Closing the dialog stops a copy too.
  button('Open a copy (needs 10 B free)', dialog() as Element).click();
  button('Done', dialog() as Element).click();
  expect(signal?.aborted).toBe(true);
});

it('what is not a file is ignored', async () => {
  const { backend } = await start([]);
  drag('dragenter', [], ['text/plain']);
  expect($('drop-overlay').hidden).toBe(true);
  expect(drag('drop', [], ['text/plain']).defaultPrevented).toBe(false);
  drag('drop', []);
  await settle();
  expect(dialog()).toBeNull();
  expect(backend.count('fs.locate')).toBe(0);
});
