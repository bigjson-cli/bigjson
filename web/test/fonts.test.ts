// The fonts of the look are in the build, and their licence goes along with them.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, it } from 'vitest';
import { buildPages, web } from './build.ts';

const FONTS = ['poppins-400', 'poppins-600', 'lora-400'];
const LICENCES = ['poppins-OFL', 'lora-OFL'];

it('the build has the fonts and their licences', async () => {
  const { files } = await buildPages();
  const names = [...files.keys()];
  /** The one file of the build that comes from this file of `src/fonts/`. */
  const built = (name: string, ending: string) => {
    const found = names.filter((one) => new RegExp(`^assets/${name}-[\\w-]{8}\\.${ending}$`).test(one));
    expect(found, `${name}.${ending}`).toHaveLength(1);
    return `/${found[0]}`;
  };
  const page = files.get('index.html') ?? '';
  const styles = names.filter((one) => one.endsWith('.css')).map((one) => files.get(one) ?? '');

  for (const font of FONTS) {
    const path = built(font, 'woff2');
    expect(
      styles.some((css) => css.includes(path)),
      `a style sheet names ${path}`,
    ).toBe(true);
  }
  for (const licence of LICENCES) {
    const path = built(licence, 'txt');
    const source = await readFile(join(web, `src/fonts/${licence}.txt`), 'utf8');
    expect(source).toContain('SIL OPEN FONT LICENSE Version 1.1');
    expect(files.get(path.slice(1))).toBe(source);
    expect(page).toContain(`href="${path}"`);
  }
  // Both files of the interface are asked for before the style sheet is read.
  const preloaded = [...page.matchAll(/<link rel="preload" href="([^"]*)" as="font"[^>]*crossorigin/g)];
  expect(preloaded.map((one) => one[1]).sort()).toEqual(
    [built('poppins-400', 'woff2'), built('poppins-600', 'woff2')].sort(),
  );
}, 60_000);

it('both tokens name their font first', async () => {
  const css = await readFile(join(web, 'src/styles/tokens.css'), 'utf8');
  expect(css).toMatch(/--font-ui: Poppins,/);
  expect(css).toMatch(/--font-text: Lora,/);
});
