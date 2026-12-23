// The sidebar: open files, the fields of the current container, and the card
// with details that a field shows on hover or focus.
import { $, h, icon } from './dom.js';
import { formatCount, formatEstimate, formatPercent, formatShare, plural } from './format.js';
import { confirmDialog } from './layers.js';
import { suggestForField } from './profile.js';
import { typeBadge } from './query-complete.js';

const CARD_DELAY = 350; // ms of rest on a field before its card opens
const CARD_LEAVE = 200; // ms to get from the field to its card
const CARD_VALUES = 6;
const CARD_CONDITIONS = 4;
const TYPE_NAMES = { str: 'string', num: 'number', int: 'integer', bool: 'boolean', arr: 'array', obj: 'object', null: 'null' };

/** Billions are written short: the full number does not fit the sidebar. */
const shortCount = (count) => (count >= 1e9 ? `${count / 1e9} billion` : formatCount(count));

/** @param filterBar  { insert(path), focus() } */
export function setupSidebar(session, filterBar) {
  // ----------------------------------------------------------------- files

  const rows = new Map(); // file -> its list item, kept so that focus survives

  function fileRow(file) {
    const { dataset } = file;
    const row = h('li.file', {},
      h('button.open', { onclick: () => session.activate(file), title: dataset.dir + dataset.name },
        h('span.name', {}, h('span', {}, dataset.name), h('i.changed', { title: 'Has pending changes', hidden: true })), h('span.info')),
      h('i.progress'),
      h('button.icon-btn.close', { onclick: () => close(file), 'aria-label': `Close ${dataset.name}`, title: 'Close' }, icon('close')));
    rows.set(file, row);
    return row;
  }

  function close(file) {
    const count = file.changes.pending.length;
    if (!count) return session.close(file);
    return confirmDialog({
      title: `Close ${file.dataset.name}?`, text: `Its ${plural(count, 'pending change')} will be lost. The file on disk stays as it is.`,
      action: 'Close without saving', run: () => session.close(file),
    });
  }

  function showFiles() {
    const { files } = session;
    $('file-count').textContent = files.length;
    const wanted = files.map((file) => rows.get(file) ?? fileRow(file));
    for (const row of [...$('files').children]) if (!wanted.includes(row)) row.remove();
    for (const row of wanted) if (!row.isConnected) $('files').append(row);
    showFileStates();
  }

  function showFileStates() {
    for (const file of session.files) {
      const row = rows.get(file);
      const { dataset, indexed } = file;
      const isActive = file === session.active;
      row.classList.toggle('active', isActive);
      row.querySelector('.open').setAttribute('aria-current', String(isActive));
      row.querySelector('.changed').hidden = !file.changes.pending.length;
      row.querySelector('.progress').style.width = indexed < 1 ? `${indexed * 100}%` : '0';
      const state = indexed < 1 ? `indexing ${Math.floor(indexed * 100)}%` : `${shortCount(dataset.records)} records · ${dataset.sizeLabel}`;
      row.querySelector('.info').textContent = `${dataset.format.toUpperCase()} · ${state}`;
    }
  }

  // ---------------------------------------------------------------- fields

  function showFields() {
    closeCard();
    const { profile, isList } = session.place ?? { profile: { fields: [] } };
    const search = $('field-search').value.trim().toLowerCase();
    const fields = (profile?.fields ?? []).filter((field) => field.path.toLowerCase().includes(search));
    $('field-count').textContent = profile ? profile.fields.length : '';
    $('fields').replaceChildren(...fields.map((field) => fieldRow(field, isList)));
    if (!fields.length && session.active) $('fields').append(h('li.side-note', {}, profile ? 'No matching field' : 'Reading a sample…'));
  }

  function fieldRow(field, isList) {
    const badge = typeBadge(field);
    const share = field.presence < 1 ? formatShare(field.presence) : '';
    const button = h('button.field', { onclick: () => (isList ? filterBar.insert(field.path) : session.scroller.goTo(field.id, { select: true })) },
      h('span.path', {}, field.path), h(`span.type${badge === 'mix' ? '.mix' : ''}`, {}, badge), h('span.share', {}, share));
    if (isList) followPointer(button, field);
    return h('li', {}, button);
  }

  // ------------------------------------------------------- the field card

  let card = null;
  let timer = 0;

  const closeCard = () => {
    clearTimeout(timer);
    card?.remove();
    card = null;
  };
  const leave = () => {
    clearTimeout(timer);
    timer = setTimeout(closeCard, CARD_LEAVE);
  };

  function followPointer(button, field) {
    const enter = () => {
      clearTimeout(timer);
      timer = setTimeout(() => openCard(button, field), card ? 80 : CARD_DELAY);
    };
    button.addEventListener('pointerenter', enter);
    button.addEventListener('pointerleave', leave);
    button.addEventListener('focus', () => button.matches(':focus-visible') && enter());
    button.addEventListener('blur', (event) => !card?.contains(event.relatedTarget) && leave());
    button.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') closeCard();
      if (event.key !== 'ArrowRight' || !card) return;
      event.preventDefault();
      card.querySelector('button')?.focus();
    });
  }

  function openCard(button, field) {
    closeCard();
    if (!button.isConnected) return;
    card = h('div.popover.field-card', { role: 'dialog', 'aria-label': `About ${field.path}` }, ...cardContent(field));
    card.addEventListener('pointerenter', () => clearTimeout(timer));
    card.addEventListener('pointerleave', leave);
    card.addEventListener('focusout', (event) => !card?.contains(event.relatedTarget) && leave());
    card.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' && event.key !== 'ArrowLeft') return;
      event.stopPropagation();
      button.focus();
      closeCard();
    });
    document.body.append(card);
    const at = button.getBoundingClientRect();
    card.style.left = `${at.right + 6}px`;
    card.style.top = `${Math.max(8, Math.min(at.top - 6, window.innerHeight - card.offsetHeight - 8))}px`;
  }

  function cardContent(field) {
    const { place } = session;
    const use = (text) => (event) => {
      closeCard();
      if (event.shiftKey) session.addCondition(text);
      else session.setFilter(text);
    };
    const row = (label, value) => h('div.fact', {}, h('span', {}, label), h('span.mono', {}, value));
    const example = (text, share) => h('button.example', { onclick: use(text) }, h('code', {}, text), h('span', {}, share));
    const section = (title, parts) => (parts.length ? h('section', {}, h('h3', {}, title), ...parts) : null);
    const types = Object.entries(field.types).map(([type, share]) => row(TYPE_NAMES[type], formatShare(share)));
    const { numbers, format, inArray } = field;
    const facts = [
      ...(numbers ? [['minimum', numbers.min], ['median', numbers.median], ['p95', numbers.p95], ['maximum', numbers.max]].map(([label, value]) => row(label, formatCountOr(value))) : []),
      ...(format ? [h('p.form-note', {}, `≈${formatPercent(format.share)} ${field.types.str < 1 ? 'of the strings ' : ''}look like ${format.name}`)] : []),
    ];
    const values = field.top.slice(0, CARD_VALUES).map(({ value, share }) => example(`${field.path} == ${JSON.stringify(value)}`, formatShare(share)));
    const conditions = suggestForField(field).filter((item) => item.group !== 'Values').slice(0, CARD_CONDITIONS)
      .map((item) => example(item.text, formatEstimate(item.share, place.view.total)));
    if (conditions.length < 2) conditions.push(example(inArray ? `${field.path} is not null` : `exists(${field.path})`, ''), example(`missing(${field.path})`, ''));
    return [h('h2.mono', {}, field.path), section('Types seen', types), section('In numbers', facts), section('Top values', values), section('Conditions', conditions)]
      .filter(Boolean);
  }

  $('field-search').oninput = showFields;
  $('fields').addEventListener('scroll', closeCard);
  session.on('files', showFiles);
  session.on('index changes', showFileStates);
  session.on('place profile files', showFields);
}

const formatCountOr = (value) => (Number.isInteger(value) ? formatCount(value) : String(value));
