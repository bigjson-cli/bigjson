// The design in `design/` follows the page. After a change of a style sheet, `npx vitest run
// test/design.test.ts -u` writes the made files again. See `design/README.md`.
import { existsSync, readdirSync } from 'node:fs';
import { expect, it } from 'vitest';
import { partsPage, screensPage, sections } from '../design/gallery.ts';
import { bundle, filterPopup, read, screens, tokenSheet, tokens } from '../design/styles.ts';

const DESIGN = '../../design';

it.each([
  ['system/tokens.css', tokenSheet],
  ['system/components/bundle.css', bundle],
  ['system/index.html', partsPage],
  ['screens/screens.css', screens],
  ['screens/FilterPopup.css', filterPopup],
  ['index.html', screensPage],
])('%s is up to date', async (path, make) => {
  await expect(make()).toMatchFileSnapshot(`${DESIGN}/${path}`);
});

it.each(['dark', 'light'] as const)('the design system has the colours of the page: %s', (theme) => {
  const css = read('../web/src/styles/tokens.css');
  const [, rules = ''] = new RegExp(`:root\\[data-theme="${theme}"\\] \\{(.*?)\\n\\}`, 's').exec(css) ?? [];
  const page = [...rules.matchAll(/--([a-z-]+): ([^;]+);/g)].map(([, name, value]) => [name, value]);
  const { color, shadow } = tokens();
  const designed = [...color.tokens, ...shadow.tokens].map(({ name, value }) => [name, value[theme]]);
  // The arrow of a dropdown is a picture.
  expect(Object.fromEntries(page.filter(([name]) => name !== 'icon-down'))).toEqual(
    Object.fromEntries(designed),
  );
});

it('each screen of the list is there, and no other', () => {
  const listed = sections().flatMap(({ screens }) => screens.map(({ name }) => `${name}.html`));
  const files = readdirSync(new URL('screens/', new URL(`${DESIGN}/`, import.meta.url)));
  expect(files.filter((file) => file.endsWith('.html')).sort()).toEqual(listed.sort());
});

it('each part of the design system has its rules', () => {
  const parts = new URL(`${DESIGN}/system/components/`, import.meta.url);
  const without = readdirSync(parts, { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && !existsSync(new URL(`${entry.name}/README.md`, parts)))
    .map(({ name }) => name);
  expect(without).toEqual(['Cover']);
});
