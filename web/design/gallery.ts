// The two pages that show the whole design in a browser, without a server.
import { readdirSync } from 'node:fs';
import { read } from './styles.ts';

export type Section = {
  section: string;
  screens: { name: string; title: string; width?: number; height?: number }[];
};

export const sections = (): Section[] => JSON.parse(read('screens/screens.json'));

const escaped = (text: string) =>
  text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function page(title: string, folder: string, intro: string, body: string): string {
  return `<!doctype html>
<!-- Made by \`web/design/gallery.ts\`. -->
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<link rel="stylesheet" href="${folder}system/tokens.css">
<link rel="stylesheet" href="${folder}gallery.css">
<script src="${folder}theme.js"></script>
</head>
<body>
<header>
<h1>${title}</h1>
<p>${intro}</p>
<nav><a href="?theme=dark">Dark</a> <a href="?theme=light">Light</a></nav>
</header>
${body}
<script src="${folder}gallery.js"></script>
</body>
</html>
`;
}

/** `design/index.html`: every screen. */
export function screensPage(): string {
  const body = sections().map(({ section, screens }) => {
    const cards = screens.map(
      ({ name, title, width = 1280, height = 800 }) =>
        `<a class="screen" href="screens/${name}.html" style="--w: ${width}; --h: ${height}"><iframe loading="lazy" tabindex="-1" title="${escaped(title)}" src="screens/${name}.html"></iframe><span>${escaped(title)}</span></a>`,
    );
    return `<h2>${escaped(section)}</h2>\n<div class="screens">\n${cards.join('\n')}\n</div>`;
  });
  const intro =
    'Every screen of bigjson. The parts are in the <a href="system/index.html">design system</a>.';
  return page('bigjson: screens', '', intro, body.join('\n'));
}

/** `design/system/index.html`: every part, with its rules. */
export function partsPage(): string {
  const names = readdirSync(new URL('../../design/system/components/', import.meta.url), {
    withFileTypes: true,
  })
    .filter((entry) => entry.isDirectory() && entry.name !== 'Cover')
    .map(({ name }) => name)
    .sort();
  const groups = new Map<string, string[]>();
  for (const name of names) {
    const preview = read(`system/components/${name}/preview.html`);
    const [, group = '', height = '200', width = '960'] =
      /@dsCard group="([^"]*)" height=(\d+)(?: width=(\d+))?/.exec(preview) ?? [];
    const styled = preview.replace(
      '<head>',
      '<head>\n<link rel="stylesheet" href="tokens.css">\n<link rel="stylesheet" href="components/bundle.css">',
    );
    const rules = read(`system/components/${name}/README.md`).replace(/^# .*\n+/, '');
    const card = `<section id="${name}">\n<h3>${name}</h3>\n<iframe loading="lazy" tabindex="-1" title="${name}" style="width: ${width}px; height: ${height}px" srcdoc="${escaped(styled)}"></iframe>\n<pre>${escaped(rules.trim())}</pre>\n</section>`;
    groups.set(group, [...(groups.get(group) ?? []), card]);
  }
  const order = ['Frame', 'Data', 'Controls', 'Layers', 'Planned'];
  const body = order.map((group) => `<h2>${group}</h2>\n${(groups.get(group) ?? []).join('\n')}`);
  const intro =
    'Every part of bigjson, with its rules. The principles are in <a href="README.md">README.md</a>, the values in <a href="tokens.json">tokens.json</a>, the whole pages among the <a href="../index.html">screens</a>.';
  return page('bigjson: design system', '../', intro, body.join('\n'));
}
