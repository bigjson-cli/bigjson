// The tree of the filter popup by itself, on the demo server: `npm run dev`, then
// `/test/filtertree.html?filter=level == "error"&field=status&theme=light`. It stands here until the
// popup shows it.
import { DemoServer } from '../src/demo/server.ts';
import { FilterDraft } from '../src/filterdraft.ts';
import { type FilterTree, filterTree } from '../src/filtertree.ts';
import { buildLayout } from '../src/layout.ts';
import { connect } from './connect.ts';

const query = new URLSearchParams(location.search);
document.documentElement.dataset.theme = query.get('theme') ?? 'dark';
// The icons are in the layout of the page.
buildLayout(document.body);
const sprite = document.querySelector('.sprite');

const { ask } = connect(new DemoServer());
const [file] = (await ask('hello', {})).files;
if (!file) throw new Error('The demo has no file.');
const container = { file: file.id, container: [] };
const profile = await ask('profile.get', container);

let part: FilterTree | null = null;
const text = document.createElement('pre');
const draft = new FilterDraft({
  analyze: (asked, cursor) =>
    ask('analyze', { ...container, text: asked, cursor, tree: true }).catch(() => null),
  changed: () => {
    text.textContent = `${JSON.stringify(draft.state)}\n\n${draft.text}`;
    part?.changed();
  },
});
const complete = (asked: string, cursor: number) =>
  ask('analyze', { ...container, text: asked, cursor }).catch(() => null);
await draft.start(query.get('filter') ?? '');
const field = query.get('field');
const start = performance.now();
part = filterTree(
  { session: { fields: { profile }, complete }, draft, apply: async () => {}, showCode: () => {} },
  field ? { field } : {},
);
const frame = document.createElement('div');
// As in the popup: 920px with its lists, or as wide as the window.
frame.style.cssText = 'max-width: 600px; margin: 8px; padding: 10px; background: var(--bg-float)';
frame.append(part.host);
if (!query.has('bare')) frame.append(text);
document.body.replaceChildren(...(sprite ? [sprite] : []), frame);
frame.getBoundingClientRect(); // with its layout
document.documentElement.dataset.drawn = String(performance.now() - start);
document.body.style.cssText = 'display: block; overflow: auto';
part.focus();
Object.assign(window, { draft });
