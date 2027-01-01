// @vitest-environment happy-dom
// The top bar, the tab title, the empty screen and the sidebar on a narrow window.
import { readFile } from 'node:fs/promises';
import { afterEach, expect, it } from 'vitest';
import { START_COMMAND } from '../src/banner.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import * as layout from '../src/texts/layout.ts';
import * as topBar from '../src/texts/top_bar.ts';
import { until } from './backend.ts';
import { button, closePages, openPage, setWidth, text } from './panels-page.ts';

const [events] = SAMPLE_FILES as [SampleFile];

afterEach(() => {
  closePages();
  setWidth(1024);
});

it('the tab title', async () => {
  const { session } = await openPage({ samples: [events] });
  expect(document.title).toBe(topBar.tabTitle('events-2026-12.jsonl'));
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
  expect(empty).toContain(layout.dropHere);
  expect(empty).toContain(layout.openFilesButton);
  expect(empty).toContain(`${layout.orRun} ${START_COMMAND} big.jsonl`);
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
  button('events-2026-12.jsonl1,000,000 records · 560 MB').click();
  expect(open()).toBe(false);
  setWidth(1000);
  await until(open, 'the sidebar to open');
  expect($('toggle-side').getAttribute('aria-expanded')).toBe('true');
});

it.each([{}, { shiftKey: true }, { ctrlKey: true }, { metaKey: true }])(
  'a narrow window: a click with %o on a name closes the list, one on a box does not',
  async (keys) => {
    setWidth(800);
    await openPage({ samples: [events, { ...events, name: 'other.jsonl' }] });
    const open = () => !$('main').classList.contains('no-side');
    const click = (selector: string) =>
      document
        .querySelectorAll(selector)[1]
        ?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...keys }));
    $('toggle-side').click();
    click('#files .file .tickbox');
    expect(open()).toBe(true);
    click('#files .file .open');
    expect(open()).toBe(false);
    // Also when it chooses nothing new.
    $('toggle-side').click();
    click('#files .file .open');
    expect(open()).toBe(false);
  },
);

it('900 pixels are narrow, 901 are not', async () => {
  setWidth(901);
  await openPage({ samples: [events] });
  const open = () => !$('main').classList.contains('no-side');
  expect(open()).toBe(true);
  setWidth(900);
  await until(() => !open(), 'the sidebar to close');
});

it('the top bar fits in 380 pixels', async () => {
  // No layout here: the test looks at the rules, and an end-to-end test measures the boxes.
  const css = await readFile('src/styles/layout.css', 'utf8');
  const rule = (selector: string, from = css) =>
    from
      .slice(from.indexOf(`${selector} {`))
      .slice(0, from.slice(from.indexOf(`${selector} {`)).indexOf('}'));
  await openPage({ samples: [events] });
  for (const width of [380, 320]) {
    setWidth(width);
    // The path is what gives way, and says so with `…`; the name is in the tooltip.
    expect($('file-name').closest('.top-path')).not.toBeNull();
    expect($('file-name').closest<HTMLElement>('.top-path')?.title).toBe(
      '/var/log/shop/events-2026-12.jsonl',
    );
  }
  expect(rule('.top-file')).toContain('min-width: 0');
  expect(rule('.top-path')).toContain('min-width: 0');
  const name = rule('.top-path strong');
  for (const part of ['min-width: 0', 'overflow: hidden', 'text-overflow: ellipsis']) {
    expect(name).toContain(part);
  }
  // Everything else keeps its size, and what nobody needs there is gone.
  for (const fixed of ['.icon-btn', '.btn', '.badge', '.vr']) expect(rule(fixed)).toContain('flex: none');
  const narrow = css.slice(css.indexOf('@media (max-width: 480px)'));
  expect(narrow).toMatch(/\.topbar :is\(\.vr, \.btn kbd\)[^{]*\{\s*display: none;/);
});
