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
.chart { flex: 1; min-width: 0; max-height: calc(100vh - 100px); overflow: auto; background: var(--bg-raised); border: 1px solid var(--border); border-radius: 8px; }
svg { display: block; margin: 0 auto; }
.edge { fill: none; stroke: var(--border-field); stroke-width: 1.5; }
.tip { fill: var(--border-field); }
.label rect { fill: var(--bg-raised); stroke: var(--border-strong); }
text { fill: var(--text); text-anchor: middle; font-family: var(--font-ui); }
.on-edge { fill: var(--text-muted); font-size: 11px; }
.name { font-size: 13px; font-weight: 600; }
.detail { fill: var(--text-muted); font-size: 11px; }
.card { fill: var(--bg-float); stroke: var(--border-strong); }
.decision .card { stroke: var(--border-field); stroke-dasharray: 5 3; }
.node, .stub, .come { cursor: pointer; }
.hit { fill: transparent; stroke: none; }
.node:hover .hit { fill: var(--bg-hover); }
.stub rect { fill: var(--bg-raised); stroke: var(--border); }
.come rect { fill: transparent; stroke: none; }
.count { fill: var(--accent); font-size: 11px; }
.stub:hover rect, .come:hover rect { fill: var(--bg-hover); stroke: var(--border-field); }
[role="button"]:focus { outline: none; }
[role="button"]:focus-visible rect { stroke: var(--focus); stroke-width: 2.5; }
.step.chosen .card { fill: var(--accent-soft); stroke: var(--accent); stroke-width: 2; }
.faded { opacity: 0.22; }
.dim { opacity: 0.18; }
.head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 16px; margin-bottom: 8px; }
.head h2 { margin: 0; }
.sizes { display: flex; gap: 4px; }
.size, .close { padding: 3px 9px; background: var(--bg-raised); border: 1px solid var(--border-strong); border-radius: 5px; color: var(--text); font: inherit; cursor: pointer; }
.size[aria-pressed="true"] { background: var(--accent-soft); border-color: var(--accent); }
.ui { font-weight: 600; }
.ways h3 { margin-top: 10px; color: var(--text-muted); font-size: 11px; }
.ways ul { margin-top: 3px; padding: 0; list-style: none; }
.ways li + li { margin-top: 3px; }
.goto { width: 100%; padding: 3px 8px; background: transparent; border: 1px solid var(--border-strong); border-radius: 5px; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
.goto b { font-weight: 600; }
.goto:hover { background: var(--bg-hover); }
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
.close { position: absolute; top: 12px; right: 12px; }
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
    for (const step of flow.querySelectorAll('.step')) {
      const out = !step.dataset.types.split(' ').some((type) => on.has(type));
      step.classList.toggle('faded', out);
      if (out) faded.add(step.dataset.node);
    }
    for (const part of flow.querySelectorAll('svg [data-from]')) {
      part.classList.toggle('faded', faded.has(part.dataset.from) || faded.has(part.dataset.to));
    }
  }
}
for (const box of boxes) box.addEventListener('change', filter);
filter();

const closers = [];
for (const flow of document.querySelectorAll('.flow')) {
  const chart = flow.querySelector('.chart');
  const svg = chart.querySelector('svg');
  const details = flow.querySelector('.details');
  const body = details.querySelector('.body');
  const templates = new Map([...flow.querySelectorAll('template')].map((t) => [t.dataset.for, t]));
  const steps = new Map([...svg.querySelectorAll('.step')].map((step) => [step.dataset.node, step]));
  const lines = [...svg.querySelectorAll('[data-from]')];
  const { width, height } = svg.viewBox.baseVal;
  let chosen = null;
  let opener = null;
  let whole = false;

  const size = () => {
    let scale = 1;
    if (whole) {
      const most = parseFloat(getComputedStyle(chart).maxHeight) || innerHeight;
      scale = Math.min(1, (chart.clientWidth - 2) / width, (most - 2) / height);
    }
    svg.setAttribute('width', Math.floor(width * scale));
    svg.setAttribute('height', Math.floor(height * scale));
    for (const button of flow.querySelectorAll('.size')) button.setAttribute('aria-pressed', String((button.dataset.size === 'whole') === whole));
  };
  // The lines of a step and the steps at their other ends keep their colour.
  const light = (id) => {
    const near = new Set([id]);
    for (const line of lines) {
      const mine = line.dataset.from === id || line.dataset.to === id;
      if (mine) near.add(line.dataset.from).add(line.dataset.to);
      line.classList.toggle('dim', id !== null && !mine);
    }
    for (const [name, step] of steps) {
      step.classList.toggle('dim', id !== null && !near.has(name));
      step.classList.toggle('chosen', name === id);
    }
  };
  const inFrame = (step) => {
    const card = step.querySelector('.card').getBoundingClientRect();
    const frame = chart.getBoundingClientRect();
    return card.left >= frame.left && card.right <= frame.left + chart.clientWidth && card.top >= frame.top && card.bottom <= frame.top + chart.clientHeight;
  };
  const center = (step) => {
    const card = step.querySelector('.card').getBoundingClientRect();
    const frame = chart.getBoundingClientRect();
    const down = card.height > chart.clientHeight
      ? card.top - frame.top - 8
      : card.top + card.height / 2 - frame.top - chart.clientHeight / 2;
    chart.scrollBy(card.left + card.width / 2 - frame.left - chart.clientWidth / 2, down);
  };
  const close = (back) => {
    if (chosen === null) return;
    details.hidden = true;
    chosen = null;
    light(null);
    size();
    if (back) opener?.focus();
  };
  const open = (id, from, far) => {
    chosen = id;
    opener = from;
    body.replaceChildren(templates.get(id).content.cloneNode(true));
    for (const button of body.querySelectorAll('.goto')) {
      button.addEventListener('click', () => open(button.dataset.goto, steps.get(button.dataset.goto).querySelector('.node'), true));
    }
    details.hidden = false;
    details.scrollTop = 0;
    light(id);
    size();
    body.querySelector('h2').focus({ preventScroll: true });
    // A step from afar is brought to the middle; so is one that the panel now covers in part.
    if (far || !inFrame(steps.get(id))) center(steps.get(id));
    if (matchMedia('(max-width: 860px)').matches) details.scrollIntoView({ block: 'start' });
  };
  for (const part of svg.querySelectorAll('[role="button"]')) {
    const act = () => {
      if (!part.classList.contains('stub')) return open(part.dataset.node, part, false);
      const to = part.dataset.to;
      open(to, steps.get(to).querySelector('.node'), true);
    };
    part.addEventListener('click', act);
    part.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      event.preventDefault();
      act();
    });
  }
  for (const button of flow.querySelectorAll('.size')) {
    button.addEventListener('click', () => {
      whole = button.dataset.size === 'whole';
      size();
      if (!whole) center(steps.get(chosen ?? steps.keys().next().value));
    });
  }
  details.querySelector('.close').addEventListener('click', () => close(true));
  addEventListener('resize', size);
  closers.push({ close, keeps: [details, flow.querySelector('.sizes')] });
  chart.scrollLeft = Number(svg.dataset.root) - chart.clientWidth / 2;
}
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') for (const { close } of closers) close(true);
});
// A click beside an open step ends it. The path is taken as it was when the click began.
document.addEventListener('click', (event) => {
  const path = event.composedPath().filter((part) => part instanceof Element);
  if (path.some((part) => part.matches('[role="button"], header, header *'))) return;
  for (const { close, keeps } of closers) if (!path.some((part) => keeps.includes(part))) close(false);
});
`;
