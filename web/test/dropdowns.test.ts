// A dropdown keeps the arrow of the page's own buttons: the one that a browser draws is
// heavier, stands on the edge and is another one in each browser.
import { readdir, readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { expect, it } from 'vitest';

const web = fileURLToPath(new URL('..', import.meta.url));
const read = (path: string) => readFile(`${web}/${path}`, 'utf8');

it('every dropdown has the class with our arrow', async () => {
  const files = (await readdir(`${web}/src`)).filter((name) => name.endsWith('.ts'));
  const texts = await Promise.all(files.map((name) => read(`src/${name}`)));
  const made = texts.flatMap((text) => [...text.matchAll(/['"`<](select(?![\w-])[^'"`\s>]*)/g)]);
  const dropdowns = made.map((one) => one[1]).filter((name) => name !== 'select');
  expect(dropdowns.sort()).toEqual([
    'select.text-input',
    'select.text-input.format',
    'select.text-input.missing',
  ]);
  // Without a class at all: `h('select', …)`, or in a markup text.
  expect(texts.filter((text) => /\bh\(\s*['"`]select['"`]|<select\b/.test(text))).toEqual([]);

  const css = await read('src/styles/layers.css');
  const rule = /^select\.text-input \{([^}]*)\}/m.exec(css)?.[1];
  expect(rule).toContain('appearance: none;');
  expect(rule).toContain('background-image: var(--icon-down);');

  // The fields with a list of names, where Chromium draws its triangle as a list marker.
  const field = /^\.text-input\[list\]::-webkit-calendar-picker-indicator \{([^}]*)\}/m.exec(css)?.[1];
  expect(field).toContain('background-image: var(--icon-down);');
  expect(field).toContain('color: transparent;');
});

it('the arrow has the colour of muted text and the shape of the icon, in both themes', async () => {
  const css = await read('src/styles/tokens.css');
  const shape = /<symbol id="i-down"[^>]*><path d="([^"]*)"/.exec(await read('src/layout.ts'))?.[1];
  expect(shape).toBeDefined();
  for (const theme of ['dark', 'light']) {
    const tokens = css.split(`:root[data-theme="${theme}"] {`)[1]?.split('\n}')[0] ?? '';
    const muted = /--text-muted: #([0-9a-f]{6});/.exec(tokens)?.[1];
    expect(muted).toBeDefined();
    expect(tokens).toContain(`stroke='%23${muted}'`);
    expect(tokens).toContain(`d='${shape}'`);
  }
});
