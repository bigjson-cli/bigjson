// `node design/artifacts.ts <folder>` (Node 22.18 or later) writes the files of the two artifacts on
// claude.ai from `design/`: `<folder>/system/project` and `<folder>/screens/project`. It sends nothing.
import { cpSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { sections } from './gallery.ts';
import { read } from './styles.ts';

const DESIGN = fileURLToPath(new URL('../../design/', import.meta.url));
const FONTS = fileURLToPath(new URL('../src/fonts/', import.meta.url));
/** The fonts that were uploaded to the canvas. */
const UPLOADS: Record<string, string> = {
  'poppins-400.woff2': '94dc7ead9a28f09807659247d42f769e',
  'poppins-600.woff2': 'fd8d7b71b0bd7b8c7e2fd9a269059275',
  'lora-400.woff2': 'ffeba7f96c92984028a96975a3af3ac9',
};
/** The sections of the canvas in rows, with so many screens beside each other. */
const ROWS: [section: string, columns: number][][] = [
  [['Read', 9]],
  [['Find', 7]],
  [['Edit', 10]],
  [
    ['Save and export', 4],
    ['Help and narrow windows', 5],
  ],
  [
    ['Files and sessions', 6],
    ['Not built yet: simple view', 4],
    ['Not built yet: generate records', 3],
    ['Not built yet: schema check', 3],
  ],
];
const THEMES = [
  { id: 'dark', name: 'Dark', ending: '' },
  { id: 'light', name: 'Light', ending: '-light' },
];

const [out] = process.argv.slice(2);
if (!out) throw new Error('Name the folder to write to: node design/artifacts.ts <folder>');

function put(path: string, text: string): void {
  const file = join(out as string, path);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
}

const withUploads = (css: string) =>
  css.replace(/(["(])[^"()]*\/fonts\/([a-z0-9-]+\.woff2)/g, (_, start: string, font: string) => {
    const id = UPLOADS[font];
    if (!id) throw new Error(`${font} was not uploaded to the canvas`);
    return `${start}/_blob/${id}`;
  });

function writeSystem(): void {
  const to = join(out as string, 'system/project');
  const ownPages = ['index.html', 'tokens.css', 'examples.css'];
  cpSync(join(DESIGN, 'system'), to, {
    recursive: true,
    // The pictures are uploads there.
    filter: (file) =>
      !file.endsWith('.svg') && !ownPages.some((page) => file === join(DESIGN, 'system', page)),
  });
  mkdirSync(join(to, 'fonts'), { recursive: true });
  for (const font of Object.keys(UPLOADS)) cpSync(join(FONTS, font), join(to, 'fonts', font));
}

/** A screen as the canvas wants it: a component with the theme as its property. */
function board(name: string, theme: string): string {
  const screen = read(`screens/${name}.html`);
  const [, title = ''] = /<title>(.*?)<\/title>/.exec(screen) ?? [];
  const [, sheet = ''] = /<link rel="stylesheet" href="(.*?)">/.exec(screen) ?? [];
  const [, box = '', width, height, body = ''] =
    /<div class="(.*?)" style="width: (\d+)px; height: (\d+)px">\n(.*)\n<\/div>\n<\/body>/s.exec(screen) ??
    [];
  if (!body) throw new Error(`${name}.html is not a screen of \`npm run design\``);
  const properties = JSON.stringify({
    theme: { editor: 'enum', options: THEMES.map(({ id }) => id), default: theme },
    $preview: { width: Number(width), height: Number(height) },
  });
  const isShared = sheet === 'screens.css';
  // The canvas drops a text that is a line end alone, and a line of code then runs into the next one.
  const lines = body.replaceAll(/(<span[^>]*>)\n(<\/span>)/g, '$1<br>$2');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<script src="./support.js"></script>
${isShared ? '<link rel="stylesheet" href="./bigjson.css">\n' : ''}</head>
<body>
<x-dc>
<helmet>
<style>
${isShared ? 'body{margin:0}' : withUploads(read(`screens/${sheet}`)).trim()}
</style>
</helmet>
<div class="${box}" data-theme="{{ theme }}" style="width: ${width}px; height: ${height}px">
${lines.replaceAll('{{', '{&#8203;{')}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='${properties}'>
class Component extends DCLogic {
renderVals() {
return { theme: this.props.theme ?? '${theme}' };
}
}
</script>
</body>
</html>
`;
}

function writeScreens(): void {
  const listed = new Map(sections().map(({ section, screens }) => [section, screens]));
  const boards: Record<string, object> = {};
  const notes: Record<string, object> = {};
  for (const { id: page, ending } of THEMES) {
    let top = 0;
    for (const row of ROWS) {
      top += 300;
      let left = 0;
      let bottom = top;
      for (const [section, columns] of row) {
        const screens = listed.get(section) ?? [];
        if (!screens.length) throw new Error(`design/screens/screens.json has no section ${section}`);
        let y = top;
        let right = left;
        for (let at = 0; at < screens.length; at += columns) {
          let x = left;
          let tallest = 0;
          for (const { name, title, width: w = 1280, height: h = 800 } of screens.slice(at, at + columns)) {
            const file = `${name}${ending}.dc.html`;
            put(`screens/project/${file}`, board(name, page));
            boards[file] = { x, y, w, h, title, page };
            x += w + 80;
            tallest = Math.max(tallest, h);
          }
          right = Math.max(right, x - 80);
          y += tallest + 120;
        }
        const id = `s${Object.keys(notes).filter((key) => key.endsWith(page)).length + 1}-${page}`;
        notes[id] = { x: left, y: top - 240, text: section, kind: 'title1', maxW: right - left, page };
        bottom = Math.max(bottom, y);
        left = right + 400;
      }
      top = bottom;
    }
  }
  const missing = [...listed.keys()].filter((section) => !ROWS.flat().some(([name]) => name === section));
  if (missing.length) throw new Error(`design/artifacts.ts has no place for ${missing.join(', ')}`);
  const at = `${new Date().toISOString().slice(0, 19)}Z`;
  const canvas = {
    v: 3,
    // The mark of the canvas: it stays as it was when the canvas was made.
    createdOnFiles: { v: 1, at: '2026-12-29T15:42:35Z' },
    title: 'bigjson screens',
    launch: { view: 'canvas', page: 'dark' },
    pages: THEMES.map(({ id, name }) => ({ id, name })),
    boards,
    order: Object.keys(boards),
    notes,
    designSystems: [
      {
        title: 'bigjson',
        namespace: 'bigjson',
        artifact: 'https://claude.ai/artifact/PyHhyjR1LNxfrgBbT8yS8q',
        // The version of the design system that is live, from the environment.
        version: process.env.DESIGN_SYSTEM_VERSION ?? '',
        copiedAt: at,
      },
    ],
  };
  put('screens/project/canvas.json', `${JSON.stringify(canvas, null, 1)}\n`);
  put('screens/project/bigjson.css', withUploads(read('screens/screens.css')));
  put('screens/project/ds/bigjson/tokens.json', read('system/tokens.json'));
}

for (const part of ['system', 'screens']) rmSync(join(out, part), { recursive: true, force: true });
writeSystem();
writeScreens();
const count = (part: string) =>
  readdirSync(join(out, part), { recursive: true, withFileTypes: true }).filter((file) => file.isFile())
    .length;
console.log(`${count('system')} files of the design system, ${count('screens')} of the screens in ${out}`);
