// The filter input: colouring, errors, completion, history and the cheat sheet.
import { Completion, replaceText } from './completion.js';
import { $, h, icon } from './dom.js';
import { formatMatches } from './format.js';
import { arrowKeys, closePopover, openPopover, togglePopover } from './layers.js';
import { tokenize } from './query.js';

const PATIENCE = 800; // ms before an unfinished condition is called an error

export function setupFilterBar(session) {
  const input = $('query');
  const mirror = $('query-mirror');
  const completion = new Completion(input, () => session.place?.profile);
  let errorTimer = 0;

  // -------------------------------------------------------------- applying
  // Typing only checks and completes; the view follows on Enter.

  input.addEventListener('input', () => session.draftFilter(input.value));
  input.addEventListener('scroll', followScroll);
  document.addEventListener('selectionchange', followScroll);
  input.addEventListener('blur', () => showError(true));
  input.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    if (event.key === 'Enter') {
      session.setFilter(input.value);
      showError(true);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      if (session.place.isDraft) putText(session.place.applied?.text ?? '');
      else $('viewport').focus();
    }
  });

  /** Replaces the whole text as typing would, so the browser's undo brings it back. */
  function putText(text) {
    replaceText(input, 0, input.value.length, text);
    completion.close();
  }

  function clear() {
    putText('');
    session.setFilter('');
  }

  // -------------------------------------------------------------- painting

  /** The input's own text is transparent; this coloured copy lies behind it. */
  function paint() {
    const text = input.value;
    const error = session.place?.error;
    const wrong = error && visibleSpan(text, error);
    const parts = [];
    let at = 0;
    const add = (from, to, cls) => {
      if (from >= to) return;
      const isWrong = wrong && from < wrong.end && to > wrong.start;
      parts.push(h(`span${cls}${isWrong ? '.wrong' : ''}`, {}, text.slice(from, to)));
    };
    for (const token of tokenize(text)) {
      add(at, token.start, '');
      add(token.start, token.end, `.t-${token.type}`);
      at = token.end;
    }
    add(at, text.length, '');
    mirror.replaceChildren(...parts);
    $('filter-clear').hidden = !text && !session.place?.applied;
    followScroll();
  }

  function followScroll() {
    mirror.style.transform = `translateX(${-input.scrollLeft}px)`;
  }

  function showError(now) {
    const error = session.place?.error;
    clearTimeout(errorTimer);
    const show = () => {
      $('filter-error').textContent = error ? `${error.message} (column ${error.start + 1})` : '';
      $('filter-error').hidden = !error;
      $('query-box').classList.toggle('invalid', Boolean(error));
      paint();
    };
    // Half a condition is not a mistake while it is still being typed.
    const unfinished = error && error.start >= input.value.trimEnd().length - 1 && document.activeElement === input;
    if (now || !unfinished) show();
    // An open completion list already says what may come next.
    else errorTimer = setTimeout(() => (completion.isOpen ? showError(false) : show()), PATIENCE);
  }

  function showState() {
    const { place } = session;
    if (!place) return;
    if (input.value !== place.text) input.value = place.text;
    input.disabled = !place.isList;
    input.placeholder = place.isList ? 'Filter records, e.g. level == "error" and latency_ms > 500' : 'Zoom into a list to filter its records';
    for (const id of ['mode-filter', 'mode-schema', 'filter-history', 'filter-help']) $(id).disabled = !place.isList;
    $('mode-filter').setAttribute('aria-pressed', place.mode === 'filter');
    $('mode-schema').setAttribute('aria-pressed', place.mode === 'schema');
    $('query-box').hidden = place.mode !== 'filter';
    $('schema-bar').hidden = place.mode !== 'schema';
    $('bulk-edit').hidden = place.mode !== 'filter';
    $('viewport').classList.toggle('stale', place.mode === 'filter' ? place.refused : Boolean(place.schemaError));
    paint();
    showError(false);
    showCount();
  }

  function showCount() {
    const { place } = session;
    const count = place?.count;
    const isFilter = place?.mode === 'filter';
    const result = isFilter && count && !count.cancelled ? formatMatches(count) : '';
    $('filter-summary').textContent = place?.isDraft ? 'Enter to apply' : result;
    $('bulk-edit').disabled = !(isFilter && place.applied && count?.matched > 0); // its dialogs name the filter they use
    $('count-progress').hidden = !count?.running;
    $('count-progress').style.width = count?.running ? `${(100 * count.visited) / count.target}%` : '0';
  }

  // -------------------------------------------------------------- popovers

  function openHistory() {
    const list = h('div.menu');
    const fill = () => {
      const entries = [...session.history].sort((a, b) => Number(b.starred) - Number(a.starred));
      list.replaceChildren(...entries.map((entry) => h('div.item-row', {},
        h('button.item', { onclick: (event) => use(entry.text, event) }, h('span.text.mono', {}, entry.text)),
        h(`button.icon-btn.star${entry.starred ? '.on' : ''}`, {
          'aria-label': entry.starred ? 'Remove star' : 'Star', title: entry.starred ? 'Remove star' : 'Keep at the top', 'aria-pressed': String(entry.starred),
          onclick: () => {
            entry.starred = !entry.starred;
            fill();
          },
        }, icon('star')))));
      if (!entries.length) list.append(h('div.empty-note', {}, 'Filters you use appear here.'));
    };
    fill();
    arrowKeys(list, 'button.item');
    openPopover($('filter-history'), list, { align: 'right', width: 420, cls: 'has-menu', label: 'Recent filters' });
  }

  function use(text, event) {
    closePopover();
    if (event.shiftKey) session.addCondition(text);
    else session.setFilter(text);
  }

  function openCheatSheet() {
    const groups = CHEAT_SHEET.map(([title, examples]) => h('section', {}, h('h3', {}, title), ...examples.map(([text, meaning]) => h('button.example', {
      onclick: (event) => use(text, event), title: 'Click to use, Shift-click to add with "and"',
    }, h('code', {}, text), h('span', {}, meaning)))));
    openPopover($('filter-help'), h('div.cheat', {}, ...groups), { align: 'right', width: 680, label: 'Filter syntax' });
  }

  $('filter-clear').onclick = clear;
  $('filter-history').onclick = () => togglePopover($('filter-history'), openHistory);
  $('filter-help').onclick = () => togglePopover($('filter-help'), openCheatSheet);
  $('mode-filter').onclick = () => session.setMode('filter');
  $('mode-schema').onclick = () => session.setMode('schema');
  session.on('filter', showState);
  session.on('count', showCount);
  session.on('place', () => {
    completion.close();
    showState();
  });

  return {
    focus: () => {
      input.focus();
      input.select();
    },
    /** Puts a path where the cursor is, with a space where one is needed. */
    insert: (path) => {
      const { selectionStart: from, selectionEnd: to, value } = input;
      const before = from > 0 && !/[\s(,[]/.test(value[from - 1]) ? ' ' : '';
      const after = /^[\s),\]]/.test(value.slice(to)) ? '' : ' ';
      replaceText(input, from, to, before + path + after);
    },
  };
}

/** An error at the very end has no characters of its own: underline the last word. */
function visibleSpan(text, { start, end }) {
  if (end > start) return { start, end };
  const last = text.trimEnd();
  return { start: Math.max(0, last.search(/\S+$/)), end: last.length };
}

const CHEAT_SHEET = [
  ['Compare', [['level == "error"', 'equals'], ['status != 200', 'is not, or is missing'], ['latency_ms > 500', 'also >= < <='], ['ts >= 2026-12-15', 'dates need no quotes']]],
  ['Text', [['msg contains "timed out"', 'icontains ignores case'], ['path startswith "/v1/orders"', 'also endswith'], ['msg matches /time(d)? ?out/i', 'regular expression'], ['"connection reset"', 'anywhere in the record']]],
  ['Sets', [['status in [500, 502, 503]', 'one of these'], ['service not in ["auth"]', 'none of these']]],
  ['Existence and types', [['missing(trace_id)', 'also exists(…)'], ['user.plan == null', 'present, but null'], ['latency_ms is string', 'type of the value'], ['type(tags) == "array"', 'type as text']]],
  ['Formats', [['not (user.email is email)', 'also uuid, date-time, url'], ['trace_id is not uuid', 'also ipv4, json, int']]],
  ['Arrays', [['items[*].price > 100', 'any element'], ['any(items, price > 100 and qty >= 2)', 'one element, both'], ['count(items, qty > 1) >= 2', 'how many elements'], ['tags contains "beta"', 'holds this value'], ['len(tags) == 0', 'length']]],
  ['Combine', [['level == "warn" or level == "error"', 'either'], ['not (level == "info")', 'opposite'], ['(status >= 500 or latency_ms > 5000) and service == "api"', 'group']]],
  ['Record info', [['$line > 500000', 'record number'], ['$bytes > 900', 'size of the record'], ['$valid == false', 'broken lines'], ['$raw contains "retry"', 'the raw text']]],
];
