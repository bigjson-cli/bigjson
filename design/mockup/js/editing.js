// Editing records: a value in place, a whole record as JSON, and inserting,
// duplicating and deleting. Everything becomes a pending change.
import { valueAt } from './conditions.js';
import { $, h } from './dom.js';
import { deepEqual } from './formats.js';
import { toast } from './layers.js';
import { keyOf } from './lines.js';

/** @returns {{ ok: true, value } | { ok: false, message }} */
function parseJson(text) {
  try {
    return { ok: true, value: JSON.parse(text) };
  } catch (error) {
    // Engines word this differently and some quote the whole text: keep it short.
    return { ok: false, message: `Not valid JSON: ${error.message.split('\n')[0].slice(0, 90)}` };
  }
}

export function setupEditing(session) {
  const { scroller } = session;
  const viewport = $('viewport');
  const recordOf = (id) => session.place.view.record(id);
  const canEdit = (id) => {
    if (session.active.saving !== null) toast('Wait until the save is done');
    else if (recordOf(id)?.state === 'deleted') toast('Restore the record before editing it');
    else return true;
    return false;
  };

  // ------------------------------------------------------ a value in place

  /** Turns the value on screen into an input that holds its JSON text. */
  function editValue(id, line, path) {
    if (!canEdit(id)) return;
    const row = scroller.elementOf(id, line);
    const key = keyOf(path);
    const span = [...(row?.querySelectorAll('[data-path]') ?? [])].find((el) => el.dataset.path === key);
    if (!span) return;
    const before = JSON.stringify(valueAt(recordOf(id).value, path));
    const note = h('div.edit-note', { role: 'alert', hidden: true });
    const input = h('input.value-input', { value: before, 'aria-label': 'New value as JSON', spellcheck: false, autocomplete: 'off' });
    let closed = false;

    const fit = () => (input.style.width = `${Math.min(80, Math.max(8, input.value.length + 2))}ch`);
    const close = () => {
      if (closed) return;
      closed = true;
      const hadFocus = document.activeElement === input;
      note.remove();
      input.replaceWith(span);
      row.classList.remove('editing');
      if (hadFocus) viewport.focus({ preventScroll: true });
    };
    const commit = () => {
      const parsed = parseJson(input.value);
      if (!parsed.ok) return false;
      close();
      if (JSON.stringify(parsed.value) !== before) session.edit({ type: 'set', id, path, value: parsed.value, before }, { id, line });
      return true;
    };
    const complain = () => {
      const parsed = parseJson(input.value);
      input.classList.toggle('invalid', !parsed.ok);
      note.hidden = parsed.ok;
      if (parsed.ok) return;
      note.textContent = 'Not valid JSON. Text needs double quotes, as in "warn".';
      const box = input.getBoundingClientRect();
      const frame = viewport.getBoundingClientRect();
      note.style.left = `${box.left - frame.left}px`;
      note.style.top = `${box.bottom - frame.top + 2}px`;
    };

    input.addEventListener('input', () => {
      fit();
      if (input.classList.contains('invalid')) complain();
    });
    input.addEventListener('keydown', (event) => {
      event.stopPropagation();
      if (event.isComposing) return;
      if (event.key === 'Enter' && !commit()) complain();
      if (event.key === 'Escape') close();
    });
    // Leaving the field keeps a valid value, and drops an invalid one.
    input.addEventListener('blur', () => {
      if (!closed && !commit()) close();
    });
    fit();
    row.classList.add('editing');
    span.replaceWith(input);
    viewport.append(note);
    input.focus();
    input.select();
  }

  // ----------------------------------------------------- a record as JSON

  function openEditor(id, text, isNew) {
    session.setEditor({ id, text, isNew }, { id, line: session.place.lines(id)[0] });
    scroller.schedule();
    // The next frame draws the editor; only then can it be shown in full and
    // take the focus. The scroller does the scrolling, never the browser.
    requestAnimationFrame(() => requestAnimationFrame(() => {
      scroller.select(id, session.place.lines(id)[0]);
      viewport.querySelector('.record-editor textarea')?.focus({ preventScroll: true });
    }));
  }

  function editRecord(id) {
    if (!canEdit(id)) return;
    const rec = recordOf(id);
    if (rec.lazy) return;
    openEditor(id, rec.valid ? JSON.stringify(rec.value, null, 2) : rec.text, false);
  }

  function closeEditor() {
    session.setEditor(null);
    viewport.focus({ preventScroll: true });
  }

  function applyEditor(value) {
    const { id, isNew } = session.place.editor;
    const rec = recordOf(id);
    const pin = { id, line: session.place.lines(id)[0] };
    session.setEditor(null);
    if (isNew) {
      session.edit({ type: 'insert', id, value }, pin);
    } else if (!rec.valid || !deepEqual(rec.value, value)) {
      session.edit({ type: 'set', id, path: [], value, before: rec.text }, pin);
    }
    viewport.focus({ preventScroll: true });
  }

  /** The element for a line of kind 'editor'; its text lives in the place, not here. */
  session.drawEditor = (line) => {
    const { editor } = session.place;
    const status = h('span.form-note');
    const area = h('textarea', { value: editor.text, rows: line.rows, spellcheck: false, 'aria-label': 'Record as JSON', wrap: 'off' });
    const apply = h('button.btn.primary', { onclick: () => applyEditor(JSON.parse(area.value)) }, 'Apply');
    const check = () => {
      const parsed = parseJson(area.value);
      editor.text = area.value;
      apply.disabled = !parsed.ok;
      status.textContent = parsed.ok ? 'Valid JSON' : parsed.message;
      status.classList.toggle('bad', !parsed.ok);
    };
    area.addEventListener('input', check);
    area.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') closeEditor();
      else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && !apply.disabled) apply.click();
      else return;
      event.preventDefault();
      event.stopPropagation();
    });
    check();
    return h('div.row.record-editor', { style: `height:${line.height}px` }, h('div.editor-box', {}, area,
      h('div.editor-bar', {}, status, h('span.grow'), h('button.btn', { onclick: closeEditor }, 'Cancel'), apply)));
  };

  // ------------------------------------------------------- whole records

  const slotBelow = (id) => session.active.changes.slotAfter(session.place.path, id);

  /** The record only becomes a change once its text is applied. */
  function insertBelow(id) {
    openEditor(slotBelow(id), '{\n  \n}', true);
  }

  function duplicate(id, pin) {
    session.edit({ type: 'insert', id: slotBelow(id), value: structuredClone(recordOf(id).value) }, pin);
    toast('Duplicated below');
  }

  function remove(id, pin) {
    const { changes } = session.active;
    const inserted = changes.pending.find((change) => change.type === 'insert' && change.id === id && change.scope === session.place.path);
    if (inserted) session.revert(inserted); // never existed on disk: just take it back
    else session.edit({ type: 'delete', id }, pin);
  }

  function restore(id) {
    const own = session.active.changes.pending.findLast((change) => change.type === 'delete' && change.id === id && change.scope === session.place.path);
    if (own) session.revert(own);
    else toast('A bulk change deletes this record. Revert it in Review');
  }

  return { editValue, editRecord, insertBelow, duplicate, remove, restore };
}
