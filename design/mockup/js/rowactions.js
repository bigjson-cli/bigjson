// What can be done to a line: clicks and keys in the data area, and the one
// floating group of actions that follows the hovered or current line.
import { conditionsFor, valueAt } from './conditions.js';
import { $, h, icon } from './dom.js';
import { openMenu, toast } from './layers.js';
import { formatPath } from './query-parse.js';
import { keyOf } from './lines.js';

const SETTLE = 140; // ms without scrolling before the actions come back

export function setupRowActions(session, editing) {
  const { scroller } = session;
  const viewport = $('viewport');
  let target = null; // { id, line } the actions belong to
  let picked = null; // { id, key, el } a value picked inside a collapsed record
  let settling = 0;

  // ---------------------------------------------------------- the group

  const button = (name, label, run) => h('button.icon-btn', { 'aria-label': label, title: label, onclick: run }, icon(name));
  const more = button('more', 'More', () => openMore());
  const normal = [
    button('filter', 'Filter by this', () => openFilterMenu()),
    button('copy', 'Copy value', () => (recordOf().lazy ? toast('Zoom in to copy from this list') : copy(copyText()))),
    button('edit', 'Edit', () => edit()),
  ];
  const restore = h('button.btn.restore', { onclick: () => editing.restore(target.id) }, 'Restore');
  const group = h('div.row-actions', { role: 'group', 'aria-label': 'Actions for this line', hidden: true }, ...normal, restore, more);
  viewport.append(group);

  const recordOf = () => session.place.view.record(target.id);

  /** The value the actions are about: the picked one, else the whole line. */
  function pathOf() {
    if (target.line.kind === 'compact' && picked?.id === target.id) return JSON.parse(picked.key);
    return target.line.path;
  }

  function setTarget(next) {
    target = next && next.line.kind !== 'editor' && next.line.kind !== 'gone' ? next : null;
    place();
  }

  function place() {
    const el = target && !settling && !scroller.waiting &&scroller.elementOf(target.id, target.line);
    group.hidden = !el;
    if (!el) return;
    const isDeleted = recordOf()?.state === 'deleted';
    for (const one of normal) one.hidden = isDeleted && one !== normal[1];
    restore.hidden = !isDeleted;
    const top = el.getBoundingClientRect().top - viewport.getBoundingClientRect().top;
    group.style.top = `${Math.max(0, top) - 2}px`;
    // Stay left of the reason and the badge, which must remain readable.
    const notes = [...el.querySelectorAll('.why, .stray')].reduce((width, note) => width + note.offsetWidth, 0);
    group.style.right = `${18 + notes}px`;
  }

  viewport.addEventListener('pointermove', (event) => {
    if (event.target.closest('.row-actions, .track') || event.buttons) return;
    const el = event.target.closest('.row');
    const row = el && scroller.rowAt(el);
    if (row && (row.id !== target?.id || row.line.key !== target.line.key)) setTarget(row);
  });
  viewport.addEventListener('pointerleave', () => {
    if (!group.contains(document.activeElement)) setTarget(scroller.current);
  });
  viewport.addEventListener('wheel', () => {
    group.hidden = true;
    clearTimeout(settling);
    settling = setTimeout(() => {
      settling = 0;
      setTarget(scroller.current);
    }, SETTLE);
  }, { passive: true });
  session.on('current', () => setTarget(scroller.current));
  session.on('frame', place); // rows move and are drawn after the target is set
  session.on('place', () => {
    picked = null;
    setTarget(null);
  });

  // -------------------------------------------------------------- actions

  function openFilterMenu() {
    const rec = recordOf();
    if (!session.place.isList) return toast('Zoom into a list to filter its records');
    const conditions = conditionsFor(rec, pathOf());
    return openMenu(normal[0], [
      { title: 'Click to use, Shift-click to add with "and"' },
      ...conditions.map((text) => ({
        label: text, mono: true,
        run: (event) => (event.shiftKey ? session.addCondition(text) : session.setFilter(text)),
      })),
    ], { align: 'right', label: 'Filter by this' });
  }

  function copyText() {
    const rec = recordOf();
    const value = rec.valid ? valueAt(rec.value, pathOf()) : rec.text;
    return typeof value === 'string' ? value : JSON.stringify(value, null, 2);
  }

  async function copy(text) {
    try {
      await navigator.clipboard.writeText(text);
      toast('Copied');
    } catch {
      toast('The browser did not allow copying');
    }
  }

  function edit(row = target) {
    if (row.line.kind === 'lazy') return toast('Zoom in to edit this list');
    const path = row === target ? pathOf() : row.line.path;
    const value = valueAt(row === target ? recordOf().value : session.place.view.record(row.id).value, path);
    const isScalar = value !== undefined && (value === null || typeof value !== 'object');
    return isScalar ? editing.editValue(row.id, row.line, path) : editing.editRecord(row.id);
  }

  function openMore() {
    const { id, line } = target;
    const rec = recordOf();
    const { isList, spec } = session.place;
    const isDeleted = rec.state === 'deleted';
    // A member of an object is itself a field; a record of a list has no path.
    const steps = isList ? pathOf() : [session.place.lines(id)[0].name, ...pathOf()];
    const path = steps.length ? formatPath(steps) : '';
    const items = [
      { label: 'Copy path', hint: path, disabled: !path, run: () => copy(path) },
      { label: 'Copy record as JSON', disabled: Boolean(rec.lazy), run: () => copy(rec.valid ? JSON.stringify(rec.value, null, 2) : rec.text) },
      '-',
      { label: 'Edit record as JSON', disabled: isDeleted || Boolean(rec.lazy), run: () => editing.editRecord(id) },
      { label: 'Insert record below', disabled: !isList, run: () => editing.insertBelow(id) },
      { label: 'Duplicate record', disabled: !isList || !rec.valid, run: () => editing.duplicate(id, { id, line }) },
      isDeleted ? { label: 'Restore record', run: () => editing.restore(id) }
        : { label: 'Delete record', danger: true, disabled: !isList, run: () => editing.remove(id, { id, line }) },
    ];
    const views = [];
    if (rec.lazy) views.push({ label: 'Zoom in', run: () => session.zoomTo(rec.lazy.childKey) });
    if (spec) views.push({ label: 'Show in context', hint: 'clears the filter', run: () => session.showInContext(id, line) });
    openMenu(more, views.length ? [...items, '-', ...views] : items, { align: 'right', label: 'More' });
  }

  // ----------------------------------------------------- clicks and keys

  function pick(id, el) {
    picked?.el.classList.remove('picked');
    picked = el ? { id, key: el.dataset.path, el } : null;
    el?.classList.add('picked');
  }

  viewport.addEventListener('click', (event) => {
    const el = event.target.closest('.row');
    const row = el && scroller.rowAt(el);
    if (!row || row.line.kind === 'editor' || event.target.closest('input')) return;
    const action = event.target.closest('[data-act]')?.dataset.act;
    if (action === 'fold') session.toggleFold(row.id, row.line, event.altKey);
    else if (action === 'more') session.showInFull(row.id, row.line);
    else if (getSelection().isCollapsed) {
      pick(row.id, row.line.kind === 'compact' ? event.target.closest('[data-path]') : null);
      scroller.select(row.id, row.line);
    }
  });

  viewport.addEventListener('dblclick', (event) => {
    const value = event.target.closest('[data-path]');
    const row = value && scroller.rowAt(value.closest('.row'));
    if (!row) return;
    getSelection().removeAllRanges();
    editing.editValue(row.id, row.line, JSON.parse(value.dataset.path));
  });

  viewport.addEventListener('keydown', (event) => {
    if (event.target !== viewport || !scroller.current || scroller.waiting ||event.metaKey || event.ctrlKey || event.altKey) return;
    const { id, line } = scroller.current;
    const actions = {
      ArrowRight: () => line.foldable && line.kind !== 'open' && session.toggleFold(id, line),
      ArrowLeft: () => foldOrGoUp(id, line),
      Enter: () => edit(scroller.current),
    };
    if (!actions[event.key]) return;
    event.preventDefault();
    actions[event.key]();
  });

  /** Left folds an open line; on any other it goes to the line that holds it. */
  function foldOrGoUp(id, line) {
    if (line.kind === 'open') return session.toggleFold(id, line);
    if (!line.depth && line.kind !== 'close') return undefined;
    const path = line.kind === 'close' ? line.path : line.path.slice(0, -1);
    return scroller.select(id, session.place.lines(id).find((other) => other.key === keyOf(path)));
  }
}
