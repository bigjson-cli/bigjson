// The page's security policy (design spec, section 12, "Page safety") blocks
// inline scripts and inline styles. These tests find them before a browser does.
import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Window } from 'happy-dom';
import { beforeAll, describe, expect, it } from 'vitest';
import { type Built, buildPages, web } from './build.ts';

/** What the security policy would block in a page. */
function blockedParts(html: string): string[] {
  const page = new new Window().DOMParser().parseFromString(html, 'text/html');
  const found: string[] = [];
  for (const node of page.querySelectorAll('*')) {
    const tag = node.tagName.toLowerCase();
    if (tag === 'script' && (!node.hasAttribute('src') || node.textContent.trim() !== '')) {
      found.push('inline script');
    }
    if (tag === 'style') found.push('inline style');
    for (const name of node.getAttributeNames()) {
      if (name === 'style') found.push('style attribute');
      if (name.startsWith('on')) found.push('inline script');
      if (/^\s*javascript:/i.test(node.getAttribute(name) ?? '')) found.push('inline script');
    }
  }
  return found;
}

describe('the check itself', () => {
  it.each([
    ['<script>start()</script>', 'inline script'],
    ['<body onload="start()">', 'inline script'],
    ['<a href="javascript:start()">x</a>', 'inline script'],
    ['<style>p { color: red }</style>', 'inline style'],
    ['<p style="color: red">x</p>', 'style attribute'],
  ])('finds what is blocked in %s', (html, part) => {
    expect(blockedParts(html)).toEqual([part]);
  });

  it('accepts files of the page', () => {
    const html = '<script type="module" src="/a.js"></script><link rel="stylesheet" href="/a.css">';
    expect(blockedParts(html)).toEqual([]);
  });
});

describe('source pages', async () => {
  const pages = (await readdir(web)).filter((name) => name.endsWith('.html'));

  it('are found', () => {
    expect(pages).toContain('index.html');
  });

  it.each(pages)('%s has no inline script, inline style or style attribute', async (name) => {
    expect(blockedParts(await readFile(join(web, name), 'utf8'))).toEqual([]);
  });
});

describe('the build', () => {
  let built: Built;
  beforeAll(async () => {
    built = await buildPages();
  }, 60_000);

  it('has index.html, and everything else under assets/', () => {
    const paths = [...built.files.keys()];
    expect(paths).toContain('index.html');
    expect(paths.filter((path) => path !== 'index.html' && !path.startsWith('assets/'))).toEqual([]);
    expect(built.files.get('index.html')).toMatch(/<script [^>]*src="\/assets\/[^"]+\.js"/);
  });

  it('index.html has no inline script, inline style or style attribute', () => {
    expect(blockedParts(built.files.get('index.html') ?? '')).toEqual([]);
  });
});
