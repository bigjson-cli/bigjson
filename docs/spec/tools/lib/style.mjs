// The look of the flow page. Colours and fonts come from web/src/styles/tokens.css.

const FONTS = 'web/src/fonts/';

/** The variables of tokens.css: light, and dark where the system asks for it. */
export function tokensStyle(source) {
  const tokens = source.read('web/src/styles/tokens.css') ?? '';
  const block = (selector) => {
    const start = tokens.indexOf(`${selector} {`);
    return start < 0 ? '' : tokens.slice(tokens.indexOf('{', start) + 1, tokens.indexOf('}', start)).replace(/\/\*[\s\S]*?\*\//g, '').trim();
  };
  const faces = (tokens.match(/@font-face\s*\{[^}]*\}/g) ?? []).map((face) =>
    face.replace(/url\("\.\.\/fonts\/([\w.-]+)"\)/, (whole, name) => {
      const bytes = source.bytes(`${FONTS}${name}`);
      return bytes ? `url(data:font/woff2;base64,${bytes.toString('base64')})` : 'local("none")';
    }),
  );
  return [
    ...faces,
    `:root {\n  ${block(':root')}\n}`,
    `:root {\n  ${block(':root[data-theme="light"]')}\n}`,
    `@media (prefers-color-scheme: dark) {\n:root {\n  ${block(':root[data-theme="dark"]')}\n}\n}`,
  ].join('\n');
}

export const STYLE = `
* { box-sizing: border-box; }
[hidden] { display: none !important; }
body { margin: 0; background: var(--bg); color: var(--text); font: 13px / 1.4 var(--font-ui); -webkit-font-smoothing: antialiased; }
header { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 24px; padding: 10px 16px; background: var(--bg-raised); border-bottom: 1px solid var(--border); }
h1 { margin: 0; font-size: 14px; font-weight: 600; }
h2 { margin: 0 0 8px; font-size: 17px; font-weight: 600; }
h3 { margin: 0; font-size: 13px; font-weight: 600; }
.filters { display: flex; flex-wrap: wrap; gap: 4px 14px; margin: 0; padding: 0; border: 0; }
.filters legend { float: left; margin-right: 12px; padding: 0; color: var(--text-muted); }
.filters label { display: inline-flex; align-items: center; gap: 5px; }
input { accent-color: var(--accent); margin: 0; }
main { padding: 16px; }
.flow + .flow { margin-top: 28px; }
.both { display: flex; align-items: flex-start; gap: 12px; }
.chart { flex: 1; min-width: 0; max-height: calc(100vh - 90px); overflow: auto; background: var(--bg-raised); border: 1px solid var(--border); border-radius: 8px; }
svg { display: block; margin: 0 auto; }
.edge { fill: none; stroke: var(--border-field); stroke-width: 1.5; }
.tip { fill: var(--border-field); }
.label rect { fill: var(--bg-raised); stroke: var(--border-strong); }
text { fill: var(--text); text-anchor: middle; font-family: var(--font-ui); }
.on-edge { fill: var(--text-muted); font-size: 11px; }
.name { font-size: 13px; font-weight: 600; }
.detail { fill: var(--text-muted); font-size: 11px; }
.node { cursor: pointer; }
.node rect { fill: var(--bg-float); stroke: var(--border-strong); }
.node.decision rect { stroke: var(--border-field); stroke-dasharray: 5 3; }
.node:hover rect { fill: var(--bg-hover); }
.node:focus { outline: none; }
.node:focus-visible rect { stroke: var(--focus); stroke-width: 3; }
.node.chosen rect { fill: var(--accent-soft); stroke: var(--accent); stroke-width: 2; }
.faded { opacity: 0.22; }
.details { position: relative; flex: none; width: 370px; max-height: calc(100vh - 90px); overflow: auto; padding: 14px 16px; background: var(--bg-float); border: 1px solid var(--border); border-radius: 8px; overflow-wrap: anywhere; }
.details h2 { padding-right: 60px; }
.details h2:focus { outline: none; }
.details section { margin-top: 14px; padding-top: 12px; border-top: 1px solid var(--border); }
.details img { display: block; max-width: 100%; height: auto; margin-top: 14px; border: 1px solid var(--border-strong); border-radius: 5px; }
.details p { margin: 4px 0; }
.facts, .way, .no-shot { color: var(--text-muted); font-size: 12px; }
dl { margin: 8px 0 0; }
dt { margin-top: 8px; color: var(--text-muted); font-size: 11px; font-weight: 600; }
dd { margin: 2px 0 0; }
ul, ol { margin: 0; padding-left: 18px; }
li + li { margin-top: 4px; }
.if-not { display: block; color: var(--text-muted); font-family: var(--font-text); }
.close { position: absolute; top: 12px; right: 12px; padding: 3px 9px; background: var(--bg-raised); border: 1px solid var(--border-strong); border-radius: 5px; color: var(--text); font: inherit; cursor: pointer; }
:focus-visible { outline: 2px solid var(--focus); outline-offset: 1px; }
.not-shown { margin-top: 10px; color: var(--text-muted); }
.not-shown span { color: var(--text-faint); }
@media (max-width: 860px) {
  main { padding: 10px; }
  .both { flex-direction: column; align-items: stretch; }
  .chart { flex: none; max-height: 70vh; }
  .details { width: auto; max-height: none; }
}
`;

export const SCRIPT = `
const boxes = [...document.querySelectorAll('.filters input')];
function filter() {
  const on = new Set(boxes.filter((box) => box.checked).map((box) => box.value));
  for (const flow of document.querySelectorAll('.flow')) {
    const faded = new Set();
    for (const node of flow.querySelectorAll('.node')) {
      const out = !node.dataset.types.split(' ').some((type) => on.has(type));
      node.classList.toggle('faded', out);
      if (out) faded.add(node.dataset.node);
    }
    for (const part of flow.querySelectorAll('.edge, .label')) {
      part.classList.toggle('faded', faded.has(part.dataset.from) || faded.has(part.dataset.to));
    }
  }
}
for (const box of boxes) box.addEventListener('change', filter);
filter();
for (const flow of document.querySelectorAll('.flow')) {
  const chart = flow.querySelector('.chart');
  const svg = chart.querySelector('svg');
  const details = flow.querySelector('.details');
  const body = details.querySelector('.body');
  const templates = new Map([...flow.querySelectorAll('template')].map((t) => [t.dataset.for, t]));
  let chosen = null;
  const close = () => {
    details.hidden = true;
    chosen?.classList.remove('chosen');
    chosen?.focus();
    chosen = null;
  };
  const open = (node) => {
    chosen?.classList.remove('chosen');
    chosen = node;
    node.classList.add('chosen');
    body.replaceChildren(templates.get(node.dataset.node).content.cloneNode(true));
    details.hidden = false;
    details.scrollTop = 0;
    body.querySelector('h2').focus({ preventScroll: true });
    if (matchMedia('(max-width: 860px)').matches) details.scrollIntoView({ block: 'start' });
    node.scrollIntoView({ block: 'nearest', inline: 'nearest', container: 'nearest' });
  };
  for (const node of flow.querySelectorAll('.node')) {
    node.addEventListener('click', () => open(node));
    node.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      event.preventDefault();
      open(node);
    });
  }
  details.querySelector('.close').addEventListener('click', close);
  flow.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && chosen) close();
  });
  chart.scrollLeft = Number(svg.dataset.root) - chart.clientWidth / 2;
}
`;
