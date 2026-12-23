// Opening files: the simulated file browser, and what happens on a drop. No
// real file is ever read; both end with a note that says so.
import { DATASETS } from './data.js';
import { $, h, icon } from './dom.js';
import { formatBytes } from './format.js';
import { arrowKeys, openDialog, toast } from './layers.js';

// ------------------------------------------------------- a small fake disk

const file = (name, size, date) => ({ name, size, date });
const TREE = {
  '/': ['data', 'mnt', 'Users', 'var'],
  '/data': ['exports'],
  '/data/exports': [file('orders.json', '312 MB', '20 Dec 2026'), file('users.jsonl', '19 MB', '20 Dec 2026'), file('refunds-2026.jsonl', '4.1 MB', '18 Dec 2026'), file('export.log', '88 KB', '20 Dec 2026')],
  '/mnt': ['archive'],
  '/mnt/archive': [file('clickstream-2025.jsonl', '388 GB', '2 Jan 2026'), file('clickstream-2026.jsonl', '412 GB', '21 Dec 2026'), file('README.txt', '1.2 KB', '9 Mar 2025')],
  '/Users': ['you'],
  '/Users/you': ['Downloads', 'projects'],
  '/Users/you/Downloads': [file('response.json', '2.3 MB', '19 Dec 2026'), file('embeddings.ndjson', '7.8 GB', '11 Dec 2026'), file('invoice.pdf', '212 KB', '3 Dec 2026')],
  '/Users/you/projects': [file('fixtures.json', '640 KB', '15 Dec 2026')],
  '/var': ['log'],
  '/var/log': ['shop'],
  '/var/log/shop': [file('events-2026-10.jsonl', '498 MB', '1 Nov 2026'), file('events-2026-11.jsonl', '541 MB', '1 Dec 2026'), file('events-2026-12.jsonl', '560 MB', '21 Dec 2026'), file('nginx.conf', '6 KB', '14 Aug 2026')],
};
const RECENT = [['/var/log/shop', 'events-2026-12.jsonl'], ['/data/exports', 'orders.json'], ['/Users/you/Downloads', 'embeddings.ndjson'], ['/mnt/archive', 'clickstream-2026.jsonl']];
const isJson = (name) => /\.(json|jsonl|ndjson)$/i.test(name);
const join = (dir, name) => (dir === '/' ? `/${name}` : `${dir}/${name}`);

/** Folders and files whose full path starts with the text, for the path input. */
function pathOptions(text) {
  const all = Object.entries(TREE).flatMap(([dir, entries]) => entries.map((entry) => (typeof entry === 'string' ? `${join(dir, entry)}/` : join(dir, entry.name))));
  return all.filter((path) => path.startsWith(text) && path !== text).slice(0, 20);
}

export function setupOpenFiles(session) {
  // ------------------------------------------------------------- the dialog

  function openBrowser() {
    let dir = '/var/log/shop';
    let onlyJson = true;
    const chosen = new Set(); // full paths
    const input = h('input.text-input.mono', { 'aria-label': 'Path', autocomplete: 'off', spellcheck: false, list: 'path-options' });
    const options = h('datalist', { id: 'path-options' });
    const crumbs = h('nav.crumbs', { 'aria-label': 'Folder' });
    const list = h('div.browser-list', { role: 'listbox', 'aria-multiselectable': 'true', 'aria-label': 'Files' });
    const kinds = h('select.text-input', { 'aria-label': 'Which files', onchange: () => {
      onlyJson = kinds.value === 'json';
      render();
    } }, h('option', { value: 'json' }, 'JSON files'), h('option', { value: 'all' }, 'All files'));
    const recent = h('div.browser-recent', {}, h('h3', {}, 'Recent'), ...RECENT.map(([folder, name]) => h('button.item', {
      type: 'button', title: join(folder, name), onclick: () => {
        chosen.clear();
        chosen.add(join(folder, name));
        go(folder);
      },
    }, h('span.text', {}, name))));

    const go = (to) => {
      dir = to;
      input.value = to === '/' ? '/' : `${to}/`;
      render();
    };

    function render() {
      const parts = dir.split('/').filter(Boolean);
      const steps = [['/', '/'], ...parts.map((part, i) => [part, `/${parts.slice(0, i + 1).join('/')}`])];
      crumbs.replaceChildren(...steps.flatMap(([label, to], i) => [i > 1 ? h('span', {}, '/') : null, h('button', { type: 'button', onclick: () => go(to) }, label)]).filter(Boolean));
      options.replaceChildren(...pathOptions(input.value).map((value) => h('option', { value })));
      const entries = TREE[dir].filter((entry) => typeof entry === 'string' || !onlyJson || isJson(entry.name));
      list.replaceChildren(...entries.map((entry) => (typeof entry === 'string' ? folderRow(entry) : fileRow(entry))));
      const [, open] = dialog.buttons;
      open.disabled = !chosen.size;
      open.textContent = chosen.size > 1 ? `Open ${chosen.size} files` : 'Open file';
    }

    const folderRow = (name) => h('button.browser-row', { type: 'button', role: 'option', 'aria-selected': 'false', onclick: () => go(join(dir, name)) },
      icon('folder'), h('span.text', {}, name), h('span'), h('span'));

    function fileRow({ name, size, date }) {
      const path = join(dir, name);
      return h('button.browser-row', {
        type: 'button', role: 'option', 'aria-selected': String(chosen.has(path)),
        onclick: (event) => {
          const at = [...list.children].indexOf(event.currentTarget);
          if (!chosen.delete(path)) chosen.add(path);
          render();
          list.children[at].focus();
        },
        ondblclick: () => {
          chosen.add(path);
          dialog.close();
          open();
        },
      }, icon(chosen.has(path) ? 'check' : 'file'), h('span.text', {}, name), h('span.hint', {}, size), h('span.hint', {}, date));
    }

    function open() {
      const known = DATASETS.filter((dataset) => chosen.has(dataset.dir + dataset.name));
      for (const dataset of known) session.openDataset(dataset);
      if (known.length < chosen.size) toast('Preview only: just the sample files can be opened');
    }

    input.addEventListener('input', () => {
      const path = input.value.replace(/(.)\/$/, '$1');
      if (TREE[path]) dir = path;
      const [folder, name] = [path.slice(0, path.lastIndexOf('/')) || '/', path.slice(path.lastIndexOf('/') + 1)];
      if (TREE[folder]?.some((entry) => entry.name === name)) {
        dir = folder;
        chosen.clear();
        chosen.add(path);
      }
      render();
    });
    arrowKeys(list);
    const dialog = openDialog({
      title: 'Open files', cls: 'browser',
      body: h('div.browser-body', {}, input, options, h('div.browser-main', {}, recent, h('div.browser-pane', {}, h('div.browser-bar', {}, crumbs, h('span.grow'), kinds), list))),
      actions: [{ label: 'Cancel' }, { label: 'Open file', primary: true, run: open }],
    });
    go(dir);
    input.focus();
  }

  // --------------------------------------------------------------- dropping

  const hasFiles = (event) => event.dataTransfer?.types.includes('Files');
  let depth = 0; // dragenter and dragleave also fire for every child element
  const overlay = $('drop-overlay');
  const stop = () => {
    depth = 0;
    overlay.hidden = true;
  };

  window.addEventListener('dragenter', (event) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    depth++;
    overlay.hidden = false;
  });
  window.addEventListener('dragover', (event) => hasFiles(event) && event.preventDefault());
  window.addEventListener('dragleave', (event) => {
    if (hasFiles(event) && --depth <= 0) stop();
  });
  window.addEventListener('drop', (event) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    stop();
    const dropped = [...event.dataTransfer.files].map(({ name, size }) => ({ name, size }));
    if (dropped.length) showDrop(dropped);
  });

  /** Walks through what the real tool does to find a dropped file on disk. */
  function showDrop(dropped) {
    const rows = dropped.map(({ name, size }) => {
      const state = h('div.drop-state', {}, `Locating ${name} on disk…`);
      return { name, size, state, el: h('div.drop-file', {}, h('div', {}, h('strong', {}, name), ' ', h('span.muted', {}, formatBytes(size))), state) };
    });
    openDialog({
      title: dropped.length === 1 ? 'Opening the dropped file' : `Opening ${dropped.length} dropped files`,
      body: h('div.form', {}, ...rows.map((row) => row.el), h('p.form-note', {}, 'Preview only: nothing was opened.')),
      actions: [{ label: 'Done', primary: true }],
    });
    rows.forEach((row, i) => setTimeout(() => row.state.replaceWith(i % 2 ? notFound(row) : found(row)), 1000 + i * 350));
  }

  const found = ({ name }) => h('div.drop-state.ok', {}, icon('check'), h('span', {}, 'Found: ', h('code', {}, `/Users/you/Downloads/${name}`)));

  const notFound = ({ size }) => h('div.drop-state', {},
    h('span', {}, 'Could not find this file. Browsers do not reveal where a dropped file lives.'),
    h('div.drawer-row', {},
      h('input.text-input.mono', { placeholder: 'Paste its full path', 'aria-label': 'Full path', autocomplete: 'off', spellcheck: false }),
      h('button.btn', { type: 'button', onclick: () => toast('Preview only: nothing was copied') }, `Copy it in instead (needs ${formatBytes(size)} free)`)));

  for (const id of ['open-files', 'add-file', 'empty-open']) $(id).onclick = openBrowser;
  return { openBrowser };
}
