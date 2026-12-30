// The style sheets of the design, made from those of the product, so that the designed screens and
// the design system cannot look different from it. `test/design.test.ts` compares and writes them.
import { readFileSync } from 'node:fs';

const DESIGN = new URL('../../design/', import.meta.url);

type Value = { dark: string; light: string };
type Token<V> = { name: string; value: V };
type TextStyle = { name: string; fontSize: string; lineHeight: number | string; fontWeight: number };
export type Tokens = {
  color: { themes: { id: 'dark' | 'light' }[]; tokens: Token<Value>[] };
  shadow: { tokens: Token<Value>[] };
  type: { families: Record<string, string>; groups: { family: string; styles: TextStyle[] }[] };
} & Record<
  'spacing' | 'radius' | 'size' | 'opacity' | 'layer' | 'breakpoint',
  { tokens: Token<string | number>[] }
>;

export const read = (path: string) => readFileSync(new URL(path, DESIGN), 'utf8');
export const tokens = (): Tokens => JSON.parse(read('system/tokens.json'));

/** The style sheets in the order of the page, without comments and empty lines. */
function sheets(): { name: string; css: string }[] {
  const page = read('../web/index.html');
  return [...page.matchAll(/styles\/([a-z]+)\.css/g)].map(([, name = '']) => ({
    name,
    css: read(`../web/src/styles/${name}.css`)
      .replace(/\/\*.*?\*\//gs, '')
      .replace(/\n\s*\n+/g, '\n')
      .trim(),
  }));
}

/** Like `replace`, but what is looked for has to be there: else the style sheets have changed their form. */
function change(
  css: string,
  from: RegExp,
  to: string | ((all: string, ...parts: string[]) => string),
): string {
  if (css.search(from) < 0)
    throw new Error(`web/design/styles.ts no longer finds ${from} in the style sheets`);
  return typeof to === 'string' ? css.replace(from, to) : css.replace(from, to);
}

const RADIUS: Record<string, string> = {
  '2px': 'var(--radius-mark)',
  '3px': 'var(--radius-small)',
  '5px': 'var(--radius-control)',
  '8px': 'var(--radius-float)',
};
const bindCorners = (css: string) =>
  css.replace(
    /(border-radius:\s*)([^;]+);/g,
    (_, start: string, sizes: string) =>
      `${start}${sizes
        .split(' ')
        .map((size) => RADIUS[size] ?? size)
        .join(' ')};`,
  );

/** What a theme sets beside the tokens: the controls of the browser, and the arrow of a dropdown, which is a picture. */
function besideTokens(): string {
  const css = read('../web/src/styles/tokens.css');
  const [dark, light] = [...css.matchAll(/--icon-down: url\("[^"]*"\);/g)].map(([rule]) => rule);
  return `:root, [data-theme="dark"] { color-scheme: dark; ${dark} }\n[data-theme="light"] { color-scheme: light; ${light} }`;
}

/** `system/components/bundle.css`: the style sheets for the parts of the design system. */
export function bundle(): string {
  const parts = sheets()
    .filter(({ name }) => name !== 'tokens')
    .map(({ name, css }) => {
      let own = css;
      if (name === 'layout') {
        own = change(own, /html,\s*body\s*\{[^}]*\}/, 'body { margin: 0; }');
        own = change(
          own,
          /(?<=\n)body \{(\s*display: grid[^}]*)\}/,
          (_, inner) =>
            `body {${inner.replace(/\s*(display: grid|grid-template-rows: [^;]*|overflow: hidden);/g, '')}}`,
        );
      }
      return `/* ${name} */\n${bindCorners(own)}`;
    });
  return [
    '/* Made from the style sheets of the product by `web/design/styles.ts`. Corners are bound to the radius tokens. */',
    ...parts,
    besideTokens(),
    `/* schema check, not built yet */\n${bindCorners(read('parts/schema.css').trim())}`,
    read('system/examples.css').trim(),
    '',
  ].join('\n');
}

/** Everything that the pointer or the keyboard changes can also be shown in a picture that stands still. */
function standStill(css: string): string {
  return css
    .replaceAll(':focus-within', ':is(:focus-within, :has([data-focus]))')
    .replaceAll(':focus-visible', ':is(:focus-visible, [data-focus=visible])')
    .replace(/:focus(?![-\w])/g, ':is(:focus, [data-focus])')
    .replace(/(?<!\()(?<!not\():hover\b/g, ':is(:hover, [data-hover])');
}

/** `screens/screens.css`: the style sheets, bound to the box `.bj` of a screen in place of the page. */
export function screens(): string {
  const parts = sheets().map(({ name, css }) => {
    let own = css;
    if (name === 'layout') {
      own = change(own, /html,\s*body\s*\{[^}]*\}/, '');
      own = change(own, /(?<=\n)body \{/, '.bj {');
    }
    own = own
      .replace(/(?<![\w-])body(?=[.: ,{])/g, '.bj')
      .replaceAll('../fonts/', '../../web/src/fonts/')
      .replaceAll(':root[data-theme', '[data-theme')
      .replaceAll('.dialog::backdrop', '.bj-backdrop');
    return `/* ${name} */\n${standStill(own).trim()}`;
  });
  return [
    '/* Made from the style sheets of the product by `web/design/styles.ts`. */',
    ...parts,
    `/* schema check, not built yet */\n${read('parts/schema.css').trim()}`,
    `/* generate records, not built yet */\n${read('parts/generate.css').trim()}`,
    read('screens/still.css').trim(),
    '',
  ].join('\n');
}

/** `screens/FilterPopup.css`: the styles of the working preview, for the two screens that show it. */
export function filterPopup(): string {
  const css = /<style>\n(.*?)<\/style>/s.exec(read('parts/FilterPopup.html'))?.[1] ?? '';
  const own = change(
    css,
    /html,body\{height:100%;margin:0\}\nbody\{/,
    'body{margin:0}\n.bj{position:relative;',
  )
    .replaceAll(':root[data-theme', '[data-theme')
    .replace(/:hover\b/g, ':is(:hover,[data-hover])');
  return `/* Made from \`parts/FilterPopup.html\` by \`web/design/styles.ts\`. */\n${own}`;
}

/** `system/tokens.css`: every token as a variable, and the styles of text as classes. */
export function tokenSheet(): string {
  const all = tokens();
  const { color, shadow, type } = all;
  const themes = color.themes.map(({ id }) => {
    const values = [...color.tokens, ...shadow.tokens].map(({ name, value }) => `  --${name}: ${value[id]};`);
    return `${id === 'dark' ? ':root,\n' : ''}[data-theme="${id}"] {\n${values.join('\n')}\n}`;
  });
  const fixed = (['spacing', 'radius', 'size', 'opacity', 'layer', 'breakpoint'] as const)
    .flatMap((family) => all[family].tokens)
    .map(({ name, value }) => `  --${name}: ${value};`);
  const families = Object.entries(type.families).map(([name, value]) => `  --font-${name}: ${value};`);
  const styles = type.groups.flatMap(({ family, styles }) =>
    styles.map(
      ({ name, fontSize, lineHeight, fontWeight }) =>
        `.${name} { font: ${fontWeight} ${fontSize} / ${lineHeight} var(--font-${family}); }`,
    ),
  );
  const faces = [...read('../web/src/styles/tokens.css').matchAll(/@font-face \{.*?\n\}/gs)].map(([face]) =>
    face.replace('../fonts/', '../../web/src/fonts/'),
  );
  return [
    '/* Made from `tokens.json` by `web/design/styles.ts`. */',
    ...faces,
    ...themes,
    `:root {\n${[...fixed, ...families].join('\n')}\n}`,
    ...styles,
    '',
  ].join('\n');
}
