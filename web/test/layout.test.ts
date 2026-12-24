// @vitest-environment happy-dom
// The start of the page: what `boot` and `buildLayout` do.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import previewPage from '../../design/mockup/index.html?raw';
import demoPage from '../demo.html?raw';
import page from '../index.html?raw';
import { boot } from '../src/boot.ts';
import { h } from '../src/dom.ts';
import { buildLayout } from '../src/layout.ts';

const root = document.documentElement;
const systemPrefers = (theme: 'light' | 'dark') =>
  vi
    .spyOn(window, 'matchMedia')
    .mockImplementation(
      (query) => ({ matches: query === `(prefers-color-scheme: ${theme})` }) as MediaQueryList,
    );

beforeEach(() => {
  delete root.dataset.theme;
  document.body.replaceChildren();
});

it('the token leaves the address bar', () => {
  systemPrefers('dark');
  const replace = vi.spyOn(history, 'replaceState');
  history.pushState(null, '', '/?t=abc');
  boot();
  expect(replace).toHaveBeenCalledExactlyOnceWith(null, '', '/');
  expect(location.search).toBe('');
  history.pushState(null, '', '/?a=1&t=abc#x');
  boot();
  expect(replace).toHaveBeenLastCalledWith(null, '', '/?a=1#x');
  boot();
  expect(replace).toHaveBeenCalledTimes(2);
});

it('the theme of the system counts without a choice', () => {
  systemPrefers('light');
  boot();
  expect(root.dataset.theme).toBe('light');
  root.dataset.theme = 'dark'; // written by the server
  boot();
  expect(root.dataset.theme).toBe('dark');
  delete root.dataset.theme;
  systemPrefers('dark');
  boot();
  expect(root.dataset.theme).toBe('dark');
});

describe('the layout', () => {
  const LATER = ['modes', 'schema-bar', 'edit-schema', 'pending', 'drawer'];

  it('the page has every element', () => {
    const preview = new DOMParser().parseFromString(
      previewPage.slice(previewPage.indexOf('<body>')), // its head wants to load files
      'text/html',
    );
    for (const later of preview.querySelectorAll('#modes, .schema-bar, #pending, #drawer')) later.remove();
    const wanted = [...preview.querySelectorAll('[id]')].map(({ id }) => id);
    expect(wanted.length).toBeGreaterThan(55);

    buildLayout(document.body);
    const ids = [...document.querySelectorAll('[id]')].map(({ id }) => id);
    const added = ['empty-command', 'file-search', 'close-listed'];
    expect(ids.toSorted()).toEqual([...wanted, ...added].toSorted());
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of LATER) expect(ids).not.toContain(id);
    expect(document.getElementById('empty-command')).toMatchObject({ tagName: 'CODE', textContent: '' });
    expect(document.body.textContent).not.toMatch(/preview/i);
  });

  it('the button for the export waits', () => {
    buildLayout(document.body);
    expect(document.getElementById('bulk-edit')).toMatchObject({ textContent: 'Export…', disabled: true });
    for (const id of ['st-filter', 'filter-error', 'count-progress', 'filter-clear']) {
      expect(document.getElementById(id), id).toMatchObject({ hidden: true });
    }
  });

  it('has no style attribute and no script', () => {
    buildLayout(document.body);
    expect(document.body.querySelectorAll('[style], script, style')).toHaveLength(0);
  });
});

it('the tag for the theme is there once', () => {
  expect(page.split('<html lang="en">')).toHaveLength(2);
});

it('both pages link the six style sheets, in the same order', () => {
  const sheets = ['tokens', 'layout', 'data', 'panels', 'filter', 'layers'].map(
    (name) => `/src/styles/${name}.css`,
  );
  for (const html of [page, demoPage]) {
    expect([...html.matchAll(/<link rel="stylesheet" href="([^"]+)">/g)].map(([, href]) => href)).toEqual(
      sheets,
    );
  }
});

it('`h` sets properties, attributes and texts, and makes no HTML out of a text', () => {
  const onclick = vi.fn();
  const text = '<img src=x onerror=alert(1)>';
  const button = h(
    'button.btn.primary',
    { onclick, disabled: false, 'aria-label': text, title: null },
    text,
    null,
  );
  button.click();
  expect(onclick).toHaveBeenCalledOnce();
  expect([button.className, button.getAttribute('aria-label')]).toEqual(['btn primary', text]);
  expect([button.childElementCount, button.textContent]).toEqual([0, text]);
  expect(button.hasAttribute('title')).toBe(false);
});
