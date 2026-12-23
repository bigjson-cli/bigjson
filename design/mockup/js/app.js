// Entry point: creates the session, hands it to the panels, and owns the parts
// too small for a file of their own (top bar, breadcrumb, view toolbar, theme).
import { $, h, keyLabel } from './dom.js';
import { setupBulkEdit } from './bulk.js';
import { setupDrawers } from './drawers.js';
import { setupEditing } from './editing.js';
import { setupFilterBar } from './filterbar.js';
import { formatCount } from './format.js';
import { setupShortcuts } from './help.js';
import { setupOpenFiles } from './openfiles.js';
import { setupPending } from './pending.js';
import { setupRowActions } from './rowactions.js';
import { setupSchemaPanel } from './schemapanel.js';
import { Session } from './session.js';
import { setupSidebar } from './sidebar.js';
import { setupStatusBar } from './statusbar.js';
import { setupSuggestBar } from './suggestbar.js';

const NARROW = '(max-width: 900px)'; // the sidebar overlays the data below this width

const session = new Session($('viewport'));
const drawers = setupDrawers();
const filterBar = setupFilterBar(session);
setupSidebar(session, filterBar);
setupSuggestBar(session);
setupRowActions(session, setupEditing(session));
setupBulkEdit(session);
setupSchemaPanel(session, drawers);
const pending = setupPending(session, drawers);
const statusBar = setupStatusBar(session);
const { openBrowser } = setupOpenFiles(session);

// --------------------------------------------------- top bar and breadcrumb

function showFile() {
  const { active } = session;
  document.body.classList.toggle('no-file', !active);
  $('content').hidden = !active;
  $('empty').hidden = Boolean(active);
  if (!active) {
    drawers.close();
    return;
  }
  $('file-dir').textContent = active.dataset.dir;
  $('file-name').textContent = active.dataset.name;
  $('file-format').textContent = active.dataset.format.toUpperCase();
}

function showPlace() {
  const { active, place } = session;
  // Wide enough for the longest record number, plus room to breathe.
  $('viewport').style.setProperty('--digits', Math.max(3, formatCount(place.view.total).length));
  const crumbs = [h('button', { onclick: () => session.zoomTo('') }, active.dataset.name)];
  if (active.path) crumbs.push(h('span', {}, '›'), h('button', { 'aria-current': 'true' }, active.path));
  $('crumbs').replaceChildren(...crumbs);
  showLook();
}

// ------------------------------------------------------------- view toolbar

const depthOf = (button) => (button.dataset.depth === 'all' ? Infinity : Number(button.dataset.depth));

function showLook() {
  const { look, place } = session;
  $('viewport').classList.toggle('wrap', look.wrap);
  $('viewport').classList.toggle('plain', !look.colours);
  $('toggle-wrap').setAttribute('aria-pressed', look.wrap);
  $('toggle-colours').setAttribute('aria-pressed', look.colours);
  for (const button of $('depth').children) button.setAttribute('aria-pressed', depthOf(button) === place.folds.depth);
}

$('collapse-all').onclick = () => session.foldAll(false);
$('expand-all').onclick = () => session.foldAll(true);
$('depth').onclick = ({ target }) => target.dataset.depth && session.foldAll(true, depthOf(target));
$('toggle-colours').onclick = () => session.toggleLook('colours');
$('toggle-wrap').onclick = () => session.toggleLook('wrap');

// ---------------------------------------------------- when nothing is shown

const nothing = h('div.nothing', { hidden: true }, h('span'), h('button.btn', { onclick: () => {
  if (session.place.mode === 'schema') session.setMode('filter');
  else session.setFilter('');
} }));
$('viewport').append(nothing);

function showNothing() {
  const reason = session.place && session.scroller.nothing;
  nothing.hidden = !reason;
  if (!reason) return;
  const { mode, show } = session.place;
  const limit = ' within 2,000,000 records of here (preview limit)';
  const text = mode === 'schema' ? `No record ${show === 'violations' ? 'breaks' : 'fits'} the schema` : 'No record matches the filter';
  nothing.firstChild.textContent = text + (reason === 'limit' ? limit : '');
  nothing.lastChild.textContent = mode === 'schema' ? 'Back to the filter' : 'Clear the filter';
}

// ---------------------------------------------------------- theme, sidebar

function toggleTheme() {
  const root = document.documentElement;
  root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark';
  try {
    localStorage.setItem('bigjson-theme', root.dataset.theme);
  } catch {
    // Private windows may refuse storage; the choice then lasts until reload.
  }
  session.scroller.bar.drawDensity(); // a canvas does not follow the tokens by itself
}

function setSidebar(open) {
  $('main').classList.toggle('no-side', !open);
  $('toggle-side').setAttribute('aria-expanded', open);
}

$('toggle-theme').onclick = toggleTheme;
$('toggle-side').onclick = () => setSidebar($('main').classList.contains('no-side'));
$('open-key').textContent = keyLabel('O');
$('files').addEventListener('click', (event) => event.target.closest('.open') && matchMedia(NARROW).matches && setSidebar(false));
matchMedia(NARROW).addEventListener('change', (event) => setSidebar(!event.matches));
setSidebar(!matchMedia(NARROW).matches);

setupShortcuts({
  focusFilter: () => session.active && filterBar.focus(),
  goTo: statusBar.goTo,
  open: openBrowser,
  save: pending.save,
  undo: () => session.undo(),
  redo: () => session.redo(),
  up: () => session.active?.path && session.zoomTo(''),
});

session.on('files', showFile);
session.on('place', showPlace);
session.on('look', showLook);
session.on('frame', showNothing);
session.activate(session.files[0]);
