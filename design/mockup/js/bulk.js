// Bulk edit: changes to every record the current filter matches, and Export.
// Each dialog shows how many records it affects and what the first look like.
import { applyBulkEdit } from './changes.js';
import { valueAt } from './conditions.js';
import { $, h } from './dom.js';
import { formatCount } from './format.js';
import { openDialog, openMenu, toast, togglePopover } from './layers.js';
import { EACH, formatPath, parsePath } from './query-parse.js';

const PREVIEW_RECORDS = 3;
const PREVIEW_MS = 250; // longest search for records to preview
const LONGEST = 160; // characters of a value in the preview

const show = (value) => {
  if (value === undefined) return '(missing)';
  const text = JSON.stringify(value);
  return text.length > LONGEST ? `${text.slice(0, LONGEST)}…` : text;
};

export function setupBulkEdit(session) {
  /** The first records the filter matches, from the start of the file. */
  function firstMatches() {
    const { view } = session.place;
    const deadline = performance.now() + PREVIEW_MS;
    const out = [];
    let found = view.seek(0, 1, deadline);
    while (!found.wait && out.length < PREVIEW_RECORDS) {
      // Some listed records are left alone: deleted ones, and those that no longer match.
      if (view.inspect(found.id)?.pass) out.push({ id: found.id, rec: view.record(found.id) });
      found = view.next(found.id, 1, deadline);
    }
    return out;
  }

  /** Exact once every record was counted; until then projected from those that were. */
  function affected() {
    const { count: { matched, visited }, view: { total } } = session.place;
    if (visited >= total) return { count: matched, approximate: false };
    return { count: Math.round((matched * total) / visited), approximate: true };
  }

  const affectedText = () => {
    const { count, approximate } = affected();
    const suffix = session.place.count.running ? ', still counting' : '';
    return `${approximate ? '≈' : ''}${formatCount(count)} ${count === 1 ? 'record' : 'records'} affected${suffix}`;
  };

  /**
   * @param fields  inputs of the form: { name, label, placeholder, list }
   * @param read    (values) -> the parts of the change, or throws with a message for the user
   * @param compare (rec, parts) -> [before, after] texts for the preview
   */
  function openBulkDialog({ title, action, fields, read, compare }) {
    const samples = firstMatches();
    const where = session.place.applied.text;
    const inputs = Object.fromEntries(fields.map(({ name, placeholder, list }) => [name, h('input.text-input.mono', {
      placeholder, id: `bulk-${name}`, autocomplete: 'off', spellcheck: false, ...(list ? { list } : {}),
    })]));
    const problem = h('p.form-note.bad', { role: 'alert', hidden: true });
    const countLine = h('p.affected', {}, affectedText());
    const preview = h('div.preview');

    const readParts = () => read(Object.fromEntries(Object.entries(inputs).map(([name, input]) => [name, input.value.trim()])));
    const refresh = () => {
      let parts = null;
      let message = '';
      try {
        parts = readParts();
      } catch (error) {
        message = error.message;
      }
      const isEmpty = Object.values(inputs).some((input) => !input.value.trim());
      problem.textContent = message;
      problem.hidden = !message || isEmpty; // nobody needs telling that an empty form is empty
      dialog.buttons[1].disabled = !parts;
      preview.replaceChildren(...samples.map(({ id, rec }) => {
        const [before, after] = parts ? compare(rec, parts) : [rec.valid ? show(rec.value) : rec.text, null];
        return h('div.preview-record', {}, h('span.muted', {}, `Record ${formatCount(Math.floor(id) + 1)}`),
          h(`code${after === '' ? '.before' : ''}`, {}, before), after ? h('code.after', {}, after) : null);
      }));
    };

    const body = h('div.form', {},
      h('p.where-line', {}, 'Where ', h('code', {}, where)),
      ...fields.map(({ name, label }) => h('label', {}, h('span', {}, label), inputs[name])),
      pathOptions(), problem, countLine, h('h3', {}, samples.length === 1 ? 'The record' : `First ${samples.length} records`), preview);
    const dialog = openDialog({
      title, body, cls: 'wide',
      actions: [{ label: 'Cancel' }, { label: 'Add to pending changes', primary: true, run: () => {
        session.edit({ type: 'bulk', action, where, ...affected(), ...readParts() });
        toast('Added to pending changes');
      } }],
    });
    for (const input of Object.values(inputs)) input.addEventListener('input', refresh);
    dialogCount = () => countLine.isConnected && (countLine.textContent = affectedText());
    refresh();
    (Object.values(inputs)[0] ?? dialog.buttons[1]).focus();
  }

  let dialogCount = null; // keeps the open dialog's number up to date
  session.on('count', () => dialogCount?.());

  /** Field names for the path inputs, completed by the browser. */
  const pathOptions = () => h('datalist', { id: 'field-paths' }, ...session.place.profile.fields.map((field) => h('option', { value: field.path })));

  const readPath = (text) => {
    parsePath(text); // throws "Expected a field path such as user.email"
    return text.replace(/^\.(?=[^"])/, '');
  };
  const readName = (text) => {
    if (!/^[^\s.[\]"]+$/.test(text)) throw new Error('The new name is one word, without dots or brackets');
    return text;
  };
  const readJson = (text) => {
    try {
      return JSON.parse(text);
    } catch {
      throw new Error('The value must be JSON: text needs double quotes');
    }
  };

  /** Before and after of the smallest part that shows the change. */
  const compare = (action) => (rec, parts) => {
    const steps = parsePath(parts.path);
    const each = steps.indexOf(EACH);
    if (action === 'set' || each >= 0) {
      const at = each < 0 ? steps : steps.slice(0, each); // for items[].price show all of items
      return [show(valueAt(rec.value, at)), show(valueAt(applyBulkEdit({ action, ...parts }, rec.value), at))];
    }
    const value = valueAt(rec.value, steps);
    if (value === undefined) return [show(value), null];
    const renamed = action === 'rename' && formatPath([...steps.slice(0, -1), parts.to]);
    return [`${parts.path}: ${show(value)}`, renamed ? `${renamed}: ${show(value)}` : ''];
  };

  const pathField = { name: 'path', label: 'Field', placeholder: 'user.plan', list: 'field-paths' };
  const DIALOGS = {
    remove: { title: 'Delete matching records', action: 'delete', fields: [], read: () => ({}), compare: (rec) => [show(rec.valid ? rec.value : rec.text), ''] },
    set: {
      title: 'Set a field', action: 'set', fields: [pathField, { name: 'value', label: 'Value as JSON', placeholder: '"pro", 12, true, null' }],
      read: ({ path, value }) => ({ path: readPath(path), value: readJson(value) }), compare: compare('set'),
    },
    drop: { title: 'Remove a field', action: 'remove', fields: [pathField], read: ({ path }) => ({ path: readPath(path) }), compare: compare('remove') },
    rename: {
      title: 'Rename a field', action: 'rename', fields: [pathField, { name: 'to', label: 'New name', placeholder: 'tier' }],
      read: ({ path, to }) => ({ path: readPath(path), to: readName(to) }), compare: compare('rename'),
    },
  };

  function openExport() {
    const { active } = session;
    const base = active.dataset.name.replace(/\.jsonl?$/, '');
    const path = h('input.text-input.mono', { value: `${active.dataset.dir}${base}.filtered.jsonl`, spellcheck: false, autocomplete: 'off' });
    const format = h('select.text-input', { onchange: () => {
      path.value = path.value.replace(/\.jsonl?$/, format.value === 'jsonl' ? '.jsonl' : '.json');
    } }, h('option', { value: 'jsonl' }, 'JSONL, one record per line'), h('option', { value: 'json' }, 'JSON array'));
    openDialog({
      title: 'Export matching records',
      body: h('div.form', {}, h('p.where-line', {}, 'Where ', h('code', {}, session.place.applied.text)),
        h('label', {}, h('span', {}, 'Write to'), path), h('label', {}, h('span', {}, 'Format'), format), h('p.affected', {}, affectedText().replace('affected', 'to export'))),
      actions: [{ label: 'Cancel' }, { label: 'Export', primary: true, run: () => toast('Preview only: no file was written') }],
    });
  }

  $('bulk-edit').onclick = () => togglePopover($('bulk-edit'), () => openMenu($('bulk-edit'), [
    { label: 'Set a field…', run: () => openBulkDialog(DIALOGS.set) },
    { label: 'Remove a field…', run: () => openBulkDialog(DIALOGS.drop) },
    { label: 'Rename a field…', run: () => openBulkDialog(DIALOGS.rename) },
    { label: 'Delete matching records…', danger: true, run: () => openBulkDialog(DIALOGS.remove) },
    '-',
    { label: 'Export matching records…', run: openExport },
  ], { align: 'right', label: 'Bulk edit' }));
}
