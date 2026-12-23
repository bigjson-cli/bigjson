// What the page remembers about each open file: which container is shown, and
// per container the place, folding, filter, schema and count. No DOM.
import { ChangeLog } from './changes.js';
import { containerAt } from './data.js';
import { buildLines, FoldState } from './lines.js';
import { makePredicate } from './predicate.js';
import { memberProfile } from './profile.js';
import { adjustCount, touchedRecords } from './recount.js';
import { recordErrors } from './schema.js';
import { RecordView } from './view.js';

const LINE_CACHE = 3000; // records whose lines are kept
const INDEXING_MS = 2500;

/** One container of a file as it is being looked at. */
class Place {
  constructor(file, path) {
    this.file = file;
    this.path = path;
    this.container = containerAt(file.dataset, path);
    this.folds = new FoldState();
    this.anchor = { id: 0, line: 0, px: 0 };
    this.current = null;
    this.profile = this.isList ? null : memberProfile(this.container);

    this.mode = 'filter'; // or 'schema'
    this.text = ''; // what is typed in the filter input, applied or not
    this.applied = null; // { text, terms } the filter in use
    this.error = null; // why `text` does not compile
    this.refused = false; // true after an attempt to apply such a text

    this.schema = null; // the schema in use
    this.schemaText = '';
    this.schemaError = null;
    this.schemaEdited = false;
    this.show = 'violations'; // or 'matches'
    this.kind = null; // the one kind of violation to show

    this.count = null; // the counting pass, with later edits taken into account
    this.raw = null; // the count as the worker reports it
    this.basis = null; // the view that count is about
    this.touched = new Set(); // ids of the records edited since it started
    this.countJob = null;
    this.editor = null; // { id, text, isNew } a record being edited as JSON
    this.lineCache = new Map();
    this.errorCache = new Map();
    this.settle();
    this.rebuild();
  }

  /** The members of an object are not records: nothing to filter or count. */
  get isList() {
    return !this.container.isObject;
  }

  /** True while the filter input holds something other than the filter in use. */
  get isDraft() {
    return this.text.trim() !== (this.applied?.text ?? '');
  }

  /** What the view shows, as plain data; see predicate.js. */
  get spec() {
    if (this.mode === 'schema') return this.schema && { mode: 'schema', schema: this.schema, show: this.show, kind: this.kind };
    return this.applied && { mode: 'filter', text: this.applied.text };
  }

  /** Text to mark inside values. */
  get terms() {
    return this.mode === 'filter' && this.applied ? this.applied.terms : [];
  }

  /**
   * Call before `rebuild` when a filter is applied, or the changes are saved or
   * discarded: changed records that no longer match leave the list then.
   */
  settle() {
    this.settled = this.file.changes.overlay(this.path);
  }

  /** Call after a change of filter, schema or pending edits. */
  rebuild() {
    this.view = new RecordView(this.container, this.file.changes.overlay(this.path), makePredicate(this.spec), this.settled);
    if (this.editor) this.view.keep = this.editor.id;
    if (this.editor?.isNew) this.view.inserted = [...this.view.inserted, this.editor.id].sort((a, b) => a - b);
    this.errorCache.clear();
    this.forgetLines();
  }

  // -------------------------------------------------------------- counting

  beginCount(raw) {
    this.basis = this.view;
    this.touched.clear();
    this.takeCount(raw);
  }

  takeCount(raw) {
    this.raw = raw;
    this.refreshCount();
  }

  dropCount() {
    Object.assign(this, { count: null, raw: null, basis: null, countJob: null });
  }

  /** Call after `rebuild` when records were edited. */
  refreshCount() {
    this.count = adjustCount(this.raw, this.basis, this.view, this.touched);
  }

  /** True once every record was counted and there is nothing to list. */
  get isEmpty() {
    const { count, view } = this;
    return Boolean(count?.done && !count.matched && count.visited >= view.total && !view.mayListMore);
  }

  /** Takes note of an edit; a bulk change makes the count worthless. */
  noteChanges(before, after) {
    const ids = touchedRecords(before, after, this.path);
    if (ids) for (const id of ids) this.touched.add(id);
    else this.dropCount();
  }

  // ----------------------------------------------------------------- lines

  lines(id) {
    let lines = this.lineCache.get(id);
    if (!lines) {
      if (this.lineCache.size > LINE_CACHE) this.lineCache.clear();
      lines = this.editor?.id === id ? [editorLine(this.editor)] : buildLines(id, this.view.record(id), this.folds);
      this.lineCache.set(id, lines);
    }
    return lines;
  }

  /** Call after anything that changes which lines records have. */
  forgetLines() {
    this.lineCache.clear();
  }

  /** Schema violations of a record, in schema mode. */
  errors(id) {
    if (this.mode !== 'schema' || !this.schema) return [];
    if (!this.errorCache.has(id)) {
      if (this.errorCache.size > LINE_CACHE) this.errorCache.clear();
      this.errorCache.set(id, recordErrors(this.schema, this.view.record(id)));
    }
    return this.errorCache.get(id);
  }
}

const EDITOR_CHROME = 48; // px around the text: padding, border and the button row

/** The single, tall line that stands in for a record while it is edited. */
function editorLine({ text }) {
  const rows = Math.min(22, Math.max(5, text.split('\n').length));
  return { key: '[]', path: [], depth: 0, kind: 'editor', comma: false, foldable: false, rows, height: rows * 22 + EDITOR_CHROME };
}

export class OpenFile {
  constructor(dataset) {
    this.dataset = dataset;
    this.path = '';
    this.changes = new ChangeLog();
    this.places = new Map();
    this.saving = null; // 0 to 1 while a save is simulated
    this.indexingSince = null; // set by the first activation
  }

  get place() {
    if (!this.places.has(this.path)) this.places.set(this.path, new Place(this, this.path));
    return this.places.get(this.path);
  }

  /** Simulated indexing: 0 to 1 over a short while after the first activation. */
  get indexed() {
    if (this.indexingSince === null) return 1;
    return Math.min(1, (performance.now() - this.indexingSince) / INDEXING_MS);
  }

  startIndexing() {
    this.indexingSince ??= performance.now();
  }
}
