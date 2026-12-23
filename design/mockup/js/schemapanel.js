// Schema check: the bar that replaces the filter input, and the drawer with the
// schema text and the list of violation kinds.
import { $, h } from './dom.js';
import { formatCount, formatMatches } from './format.js';
import { SUPPORTED } from './schema.js';

const APPLY_AFTER = 300; // ms after the last key in the schema text

export function setupSchemaPanel(session, drawers) {
  let tab = 'schema';
  let timer = 0;

  // ----------------------------------------------------------------- the bar

  function showBar() {
    const { place } = session;
    if (!place || place.mode !== 'schema') return;
    const fields = place.profile?.fields.length;
    $('schema-name').textContent = place.schema ? `${place.schemaEdited ? 'Edited' : 'Inferred'} schema · ${fields} fields` : 'Reading a sample…';
    for (const show of ['violations', 'matches']) $(`show-${show}`).setAttribute('aria-pressed', String(!place.kind && place.show === show));
    $('schema-kind').hidden = !place.kind;
    $('schema-kind-name').textContent = place.kind ?? '';
    const { count } = place;
    const verb = place.show === 'violations' || place.kind ? 'with violations' : 'match';
    $('schema-summary').textContent = count && !count.cancelled ? formatMatches(count, verb) : '';
  }

  $('show-violations').onclick = () => session.showOnly({ show: 'violations' });
  $('show-matches').onclick = () => session.showOnly({ show: 'matches' });
  $('schema-kind-clear').onclick = () => session.showOnly({ kind: null });
  $('edit-schema').onclick = () => drawers.toggle('schema');

  // -------------------------------------------------------------- the drawer

  function tabs() {
    const button = (name, label) => h('button', { 'aria-pressed': String(tab === name), onclick: () => {
      tab = name;
      showDrawer();
    } }, label);
    return h('div.seg', { role: 'group', 'aria-label': 'Drawer view' }, button('schema', 'Schema'), button('violations', 'Violations'));
  }

  function showDrawer() {
    drawers.fill('Schema', tab === 'schema' ? schemaTab() : violationsTab(), { tabs: tabs() });
  }

  function schemaTab() {
    const { place } = session;
    const status = h('span.form-note', { id: 'schema-status', role: 'status' });
    const area = h('textarea.schema-text', { value: place.schemaText, spellcheck: false, 'aria-label': 'Schema', wrap: 'off' });
    area.addEventListener('input', () => {
      clearTimeout(timer);
      timer = setTimeout(() => session.editSchema(area.value), APPLY_AFTER);
    });
    const reset = h('button.btn', { onclick: () => {
      session.resetSchema();
      showDrawer();
    } }, 'Reset to inferred');
    queueMicrotask(showStatus); // once the status line is in the page
    return h('div.schema-tab', {}, area, h('div.drawer-row', {}, status, h('span.grow'), reset), h('p.form-note', {}, `Preview supports: ${SUPPORTED}`));
  }

  function showStatus() {
    const el = $('schema-status');
    if (!el) return;
    const { schemaError } = session.place;
    el.textContent = schemaError ? `Not valid JSON: ${schemaError.slice(0, 80)}` : 'Valid schema';
    el.classList.toggle('bad', Boolean(schemaError));
  }

  function violationsTab() {
    const { count, kind } = session.place;
    const kinds = Object.entries(count?.kinds ?? {}).sort((a, b) => b[1] - a[1]);
    if (!kinds.length) return h('p.empty-note', {}, count?.running ? 'Counting…' : 'Every record counted so far fits the schema.');
    return h('div.menu', {}, ...kinds.map(([name, hits]) => h('button.item', {
      'aria-pressed': String(name === kind), onclick: () => session.showOnly({ show: 'violations', kind: name === kind ? null : name }),
    }, h('span.text.mono', {}, name), h('span.hint', {}, formatCount(hits)))));
  }

  // ------------------------------------------------------------------ wiring

  function followCount() {
    showBar();
    if (!drawers.isOpen('schema') || tab !== 'violations') return;
    const at = [...$('drawer').querySelectorAll('.item')].indexOf(document.activeElement);
    showDrawer(); // the counts climb; keep the keyboard where it was
    $('drawer').querySelectorAll('.item')[at]?.focus();
  }

  drawers.onOpen('schema', showDrawer);
  session.on('count', followCount);
  session.on('filter', () => {
    showBar();
    showStatus();
    if (session.place.mode !== 'schema' && drawers.isOpen('schema')) drawers.close();
  });
  session.on('profile', showBar);
  session.on('place', () => {
    showBar();
    if (!drawers.isOpen('schema')) return;
    if (session.place.mode === 'schema') showDrawer();
    else drawers.close();
  });
}
