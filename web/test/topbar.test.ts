// @vitest-environment happy-dom
// The top bar, the tab title, the empty screen and the sidebar on a narrow window.
import { afterEach, expect, it } from 'vitest';
import { START_COMMAND } from '../src/banner.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import { until } from './backend.ts';
import { button, closePages, openPage, setWidth, text } from './panels-page.ts';

const [events] = SAMPLE_FILES as [SampleFile];

afterEach(() => {
  closePages();
  setWidth(1024);
});

it('the tab title', async () => {
  const { session } = await openPage({ samples: [events] });
  expect(document.title).toBe('events-2026-12.jsonl · bigjson');
  expect([text('file-dir'), text('file-name'), text('file-format')]).toEqual([
    '/var/log/shop/',
    'events-2026-12.jsonl',
    'JSONL',
  ]);
  await session.close(session.files[0] as never);
  expect(document.title).toBe('bigjson');
});

it('the theme button switches', async () => {
  const { backend, session } = await openPage();
  expect(session.theme).toBe('dark');
  $('toggle-theme').click();
  expect([session.theme, document.documentElement.dataset.theme]).toEqual(['light', 'light']);
  $('toggle-theme').click();
  expect(session.theme).toBe('dark');
  expect(backend.requests('prefs.set').map(({ value }) => value)).toEqual(['light', 'dark']);
});

it('no file is open', async () => {
  const { session } = await openPage({ samples: [events] });
  await session.close(session.files[0] as never);
  expect($('empty').hidden).toBe(false);
  expect($('content').hidden).toBe(true);
  expect(document.body.classList.contains('no-file')).toBe(true);
  const empty = $('empty').textContent?.replace(/\s+/g, ' ');
  expect(empty).toContain('Drop JSON or JSONL files here');
  expect(empty).toContain('Open files…');
  expect(empty).toContain(`or run: ${START_COMMAND} big.jsonl`);
  expect($('fields').childElementCount).toBe(0);
  // The group of the count is hidden, and has a button.
  const groups = [...document.querySelectorAll<HTMLElement>('.statusbar > :not([hidden])')];
  expect(groups.map(({ textContent }) => textContent.trim()).join('')).toBe('');

  await session.openFiles([events.dir + events.name]);
  await until(() => Boolean(session.place?.windows), 'the view');
  expect($('empty').hidden).toBe(true);
  expect($('content').hidden).toBe(false);
  expect(document.body.classList.contains('no-file')).toBe(false);
  expect(text('st-format')).toBe('JSONL');
});

it('a narrow window', async () => {
  setWidth(1000);
  await openPage({ samples: [events] });
  const main = $('main');
  const open = () => !main.classList.contains('no-side');
  expect(open()).toBe(true);
  setWidth(800);
  await until(() => !open(), 'the sidebar to close');
  expect($('toggle-side').getAttribute('aria-expanded')).toBe('false');
  $('toggle-side').click();
  expect(open()).toBe(true);
  // Opening a file from the list closes it again.
  button('events-2026-12.jsonlJSONL · 1,000,000 records · 560 MB').click();
  expect(open()).toBe(false);
  setWidth(1000);
  await until(open, 'the sidebar to open');
  expect($('toggle-side').getAttribute('aria-expanded')).toBe('true');
});

it('900 pixels are narrow, 901 are not', async () => {
  setWidth(901);
  await openPage({ samples: [events] });
  const open = () => !$('main').classList.contains('no-side');
  expect(open()).toBe(true);
  setWidth(900);
  await until(() => !open(), 'the sidebar to close');
});
