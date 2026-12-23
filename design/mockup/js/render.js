// Display line -> DOM element. Lines are built as escaped HTML strings, which
// is the fastest way to create the few dozen rows a frame can need.
import { formatBytes, formatCount, plural } from './format.js';
import { keyOf } from './lines.js';
import { utf8Length } from './record.js';

const LONG_STRING = 400; // characters shown before "Show more"
const COMPACT_LIMIT = { clipped: 700, wrapped: 6000 }; // characters of a collapsed record

const ESCAPES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' };
export const escapeHtml = (text) => text.replace(/[&<>"]/g, (char) => ESCAPES[char]);

const span = (cls, html, attrs = '') => `<span class="${cls}"${attrs}>${html}</span>`;
const punct = (text) => span('p', text);

function scalarClass(value) {
  if (value === null) return 'z';
  return { string: 's', number: 'n', boolean: 'b' }[typeof value];
}

/**
 * One line of a record as an element.
 * @param opts  { id, wrap, isFull(path), mark(text) -> html, errors, isStray }
 */
export function renderLine(rec, line, opts) {
  const row = document.createElement('div');
  const isFirst = line.depth === 0 && line.kind !== 'close';
  const reason = reasonFor(line, opts.errors);
  const classes = ['row', `k-${line.kind}`];
  if (rec?.state === 'deleted') classes.push('deleted');
  if (isFirst && opts.errors.length) classes.push('violates');
  row.className = classes.join(' ');
  row.setAttribute('role', 'listitem');
  row.innerHTML = gutter(rec, line, opts, isFirst) + code(rec, line, opts) + (reason ? span('why', escapeHtml(reason)) : '')
    + (isFirst && opts.isStray ? span('stray', 'no longer matches', ' title="Stays listed until the filter is applied again"') : '');
  return row;
}

// ------------------------------------------------------------------ gutter

function gutter(rec, line, opts, isFirst) {
  const number = Number.isInteger(opts.id) ? formatCount(opts.id + 1) : 'new';
  return `<div class="gut"><i class="bar ${barFor(rec, line, isFirst)}"></i><i class="dot"></i>`
    + `<span class="num">${isFirst ? number : ''}</span>${isFirst ? foldArrow(line) : ''}</div>`;
}

/** The change bar marks the edited lines, and always the first line of the record. */
function barFor(rec, line, isFirst) {
  if (!rec?.state) return '';
  if (isFirst || rec.state !== 'modified') return rec.state;
  const touched = rec.changedPaths.some((path) => path.every((step, i) => line.path[i] === step));
  return touched ? 'modified' : '';
}

function foldArrow(line) {
  if (!line.foldable) return '<i class="fold none"></i>';
  return `<i class="fold${line.kind === 'open' ? ' open' : ''}" data-act="fold"><svg class="i"><use href="#i-chevron"/></svg></i>`;
}

// -------------------------------------------------------------------- code

function code(rec, line, opts) {
  const guides = Array.from({ length: line.depth }, (_, i) => `<i class="guide" style="left:${i * 2}ch"></i>`).join('');
  const arrow = line.depth && line.foldable ? foldArrow(line) : '';
  return `<div class="code" style="--d:${line.depth}">${guides}${arrow}${CONTENT[line.kind](line, rec, opts)}</div>`;
}

const nameOf = (line) => (line.name === undefined ? '' : span('k', escapeHtml(JSON.stringify(line.name))) + punct(': '));
const comma = (line) => (line.comma ? punct(',') : '');
const bracket = (value, at) => punct((Array.isArray(value) ? '[]' : '{}')[at]);
const dataPath = (path) => ` data-path="${escapeHtml(keyOf(path))}"`;

const CONTENT = {
  gone: () => '',
  compact: (line, rec, opts) => nameOf(line) + compactHtml(line.value, opts),
  raw: (line, rec, opts) => span('raw', opts.mark(rec.text)),
  open: (line) => nameOf(line) + bracket(line.value, 0),
  close: (line) => bracket(line.value, 1) + comma(line),
  folded: (line) => {
    const list = Array.isArray(line.value);
    return nameOf(line) + span('p stub', list ? '[…]' : '{…}', ' data-act="fold"') + comma(line)
      + span('note', plural(line.size, list ? 'item' : 'key'));
  },
  lazy: (line) => nameOf(line) + span('p stub', '[…]', ' data-act="fold"') + span('note', `${formatCount(line.size)} items`),
  value: (line, rec, opts) => nameOf(line) + valueHtml(line, opts) + comma(line),
};

function valueHtml({ value, path }, opts) {
  if (value !== null && typeof value === 'object') return bracket(value, 0) + bracket(value, 1);
  const text = JSON.stringify(value);
  if (typeof value !== 'string' || value.length <= LONG_STRING || opts.isFull(path)) return scalar(value, text, path, opts);
  const rest = formatBytes(utf8Length(value.slice(LONG_STRING)));
  return scalar(value, JSON.stringify(value.slice(0, LONG_STRING)).slice(0, -1), path, opts)
    + `<span class="note">… +${rest}</span><button class="link" data-act="more" tabindex="-1">Show more</button>`;
}

const scalar = (value, text, path, opts) => span(scalarClass(value), opts.mark(text), dataPath(path));

/** Compact JSON of a record, coloured, up to about the limit of characters. */
function compactHtml(root, opts) {
  let left = opts.wrap ? COMPACT_LIMIT.wrapped : COMPACT_LIMIT.clipped;
  const parts = [];
  const put = (html, length) => {
    parts.push(html);
    left -= length;
  };
  const visit = (value, path) => {
    if (left <= 0) return;
    if (value === null || typeof value !== 'object') {
      const text = JSON.stringify(value).slice(0, left);
      put(scalar(value, text, path, opts), text.length);
      return;
    }
    const list = Array.isArray(value);
    const steps = list ? value.keys() : Object.keys(value);
    put(bracket(value, 0), 1);
    let first = true;
    for (const step of steps) {
      if (left <= 0) return;
      if (!first) put(span('p gap', ','), 1);
      first = false;
      if (!list) {
        const name = JSON.stringify(step);
        put(span('k', escapeHtml(name)) + span('p gap', ':'), name.length + 1);
      }
      visit(value[step], [...path, step]);
    }
    if (left > 0) put(bracket(value, 1), 1);
  };
  visit(root, []);
  if (left <= 0) parts.push(punct('…'));
  return parts.join('');
}

// ------------------------------------------------------- marks and reasons

/** Returns text -> HTML with the filter's text terms marked. */
export function makeMarker(terms) {
  const sources = terms.filter((term) => term.regex || term.text).map((term) => (term.regex
    ? new RegExp(term.regex.source, `${term.regex.flags}g`)
    : new RegExp(term.text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), term.ignoreCase ? 'gi' : 'g')));
  if (!sources.length) return escapeHtml;
  return (text) => {
    const hits = sources.flatMap((regex) => [...text.matchAll(regex)].map((hit) => [hit.index, hit.index + hit[0].length]));
    let out = '';
    let at = 0;
    for (const [start, end] of hits.sort((a, b) => a[0] - b[0])) {
      if (start < at || end === start) continue; // overlaps an earlier hit, or empty
      out += `${escapeHtml(text.slice(at, start))}<mark>${escapeHtml(text.slice(start, end))}</mark>`;
      at = end;
    }
    return out + escapeHtml(text.slice(at));
  };
}

/** What is wrong with a line. A closed line answers for everything inside it. */
function reasonFor(line, errors) {
  if (line.kind === 'raw') return 'not valid JSON'; // with or without a schema
  if (!errors.length || line.kind === 'close') return '';
  if (line.kind === 'compact') return `${errors[0].path}: ${errors[0].message}`;
  if (line.kind === 'folded') {
    const inside = errors.find((error) => line.path.every((step, i) => error.at[i] === step));
    return inside ? `${inside.path}: ${inside.message}` : '';
  }
  return errors.filter((error) => keyOf(error.at) === line.key).map((error) => error.message).join('; ');
}
