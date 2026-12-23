// The state of the page and everything that can be done to it. Panels call
// these actions and listen for topics; they never talk to each other.
//
// Topics: files (list or active file)   index (indexing progress)
//         place (another container)     profile   filter   count   changes
//         look (wrap, colours, depth)   frame     current
import { DATASETS } from './data.js';
import { OpenFile } from './files.js';
import { formatCount } from './format.js';
import { infer } from './schema.js';
import { compile } from './query.js';
import { makeMarker, renderLine } from './render.js';
import { Scroller } from './scroller.js';

const COUNT_LIMIT = 1_000_000; // as in worker.js
const SAVE_MS = 2000;

export class Session {
  constructor(host) {
    this.listeners = new Map();
    this.files = DATASETS.map((dataset) => new OpenFile(dataset));
    this.active = null;
    this.look = { wrap: false, colours: true };
    this.history = []; // [{ text, starred }], newest first
    this.jobs = new Map(); // worker requests waiting for an answer
    this.lastJob = 0;
    this.drawEditor = null; // set by editing.js
    this.worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    this.worker.onmessage = ({ data }) => this.#answer(data);
    this.host = host;
    this.scroller = new Scroller(host, { frame: () => this.emit('frame'), current: () => this.emit('current') });
  }

  on(topics, run) {
    for (const topic of topics.split(' ')) this.listeners.set(topic, [...(this.listeners.get(topic) ?? []), run]);
  }

  emit(topic) {
    for (const run of this.listeners.get(topic) ?? []) run();
  }

  get place() {
    return this.active?.place;
  }

  // ---------------------------------------------------------------- worker

  #ask(job, details, onAnswer) {
    const id = ++this.lastJob;
    const { active, place } = this;
    this.jobs.set(id, onAnswer);
    this.worker.postMessage({ id, job, dataset: active.dataset.id, scope: place.path, changes: active.changes.toJSON(), ...details });
    return id;
  }

  #answer({ id, result, done }) {
    this.jobs.get(id)?.(result, done);
    if (done) this.jobs.delete(id);
  }

  // ----------------------------------------------------------------- files

  /** Remembers where we are before another container is shown. */
  #leave() {
    if (!this.active) return;
    this.place.anchor = { ...this.scroller.anchor };
    this.place.current = this.scroller.current;
  }

  activate(file) {
    if (file === this.active) return;
    this.#leave();
    this.active = file;
    const isNew = file.indexingSince === null;
    if (isNew) file.startIndexing();
    this.emit('files');
    this.#showPlace();
    if (isNew) this.#watchIndexing(file);
  }

  /** Opens one of the sample files again after it was closed. */
  openDataset(dataset) {
    let file = this.files.find((other) => other.dataset === dataset);
    if (!file) this.files.push((file = new OpenFile(dataset)));
    this.activate(file);
  }

  close(file) {
    const at = this.files.indexOf(file);
    this.files.splice(at, 1);
    if (file === this.active) {
      this.active = null;
      this.worker.postMessage({ job: 'cancel' });
      if (this.files.length) return this.activate(this.files[Math.min(at, this.files.length - 1)]);
    }
    return this.emit('files');
  }

  zoomTo(path) {
    if (path === this.active.path) return;
    this.#leave();
    this.active.path = path;
    this.#showPlace();
  }

  #watchIndexing(file) {
    this.emit('index');
    if (file.indexed < 1) setTimeout(() => this.#watchIndexing(file), 80);
  }

  #showPlace() {
    const { active, place, look } = this;
    place.rebuild();
    place.refreshCount(); // records may have been edited from another container
    this.mark = makeMarker(place.terms);
    this.scroller.show({
      get view() {
        return place.view;
      },
      get wrap() {
        return look.wrap;
      },
      get isEmpty() {
        return place.isEmpty;
      },
      lines: (id) => place.lines(id),
      draw: (id, line) => this.#draw(place, id, line),
    }, place);
    this.emit('place');
    if (!place.profile) this.#loadProfile(active, place);
    if (place.spec && !place.count?.done) this.startCount();
    this.emit('count');
  }

  #draw(place, id, line) {
    if (line.kind === 'editor') return this.drawEditor(line);
    return renderLine(place.view.record(id), line, {
      id,
      wrap: this.look.wrap,
      isFull: (path) => place.folds.isFull(id, path),
      mark: this.mark,
      errors: place.errors(id),
      isStray: place.view.isStray(id),
    });
  }

  #loadProfile(file, place) {
    this.#ask('profile', {}, (profile) => {
      place.profile = profile;
      if (place.mode === 'schema' && !place.schema) this.#adoptInferredSchema(place);
      if (place !== this.place) return;
      this.emit('profile');
      if (place.mode === 'schema') this.refilter();
    });
  }

  // --------------------------------------------------------------- filters

  /** Takes the text while it is typed: it is checked, but the view stays as it is. */
  draftFilter(text) {
    const { place } = this;
    place.text = text;
    place.error = text.trim() ? compile(text).error ?? null : null;
    place.refused = false;
    this.emit('filter');
  }

  /**
   * Applies a filter. Text that does not compile leaves the previous results in
   * place and sets `place.error`.
   * @param options  { pin } as in Scroller.update
   */
  setFilter(text, { pin = null } = {}) {
    const { place } = this;
    if (!place?.isList) return;
    const changedMode = place.mode !== 'filter';
    place.mode = 'filter';
    place.text = text;
    const source = text.trim();
    const query = source ? compile(text) : null;
    place.error = query?.error ?? null;
    place.refused = Boolean(place.error);
    if (!place.error) {
      if (source) this.remember(source);
      if (changedMode || place.isDraft) {
        place.applied = source ? { text: source, terms: query.textTerms } : null;
        this.refilter(pin);
      } else {
        place.settle(); // the same filter again: the count stands, the list is tidied
        this.#redraw(pin);
      }
    }
    this.emit('filter');
  }

  /** Adds a condition to the current filter with "and". */
  addCondition(condition) {
    const current = this.place.applied?.text;
    if (!current) return this.setFilter(condition);
    const guarded = /\bor\b|\|\|/i.test(current) ? `(${current})` : current;
    return this.setFilter(`${guarded} and ${condition}`);
  }

  remember(text) {
    const known = this.history.find((entry) => entry.text === text);
    this.history = [known ?? { text, starred: false }, ...this.history.filter((entry) => entry !== known)];
  }

  /** Rebuilds the view after a change of filter or schema, keeping the place. */
  refilter(pin = null) {
    this.place.settle();
    this.#redraw(pin);
    this.startCount();
  }

  #redraw(pin) {
    const { place } = this;
    this.scroller.update(() => {
      place.rebuild();
      this.mark = makeMarker(place.terms);
    }, pin);
  }

  // -------------------------------------------------------------- counting

  startCount() {
    const { place } = this;
    const { spec } = place;
    if (!spec) {
      this.worker.postMessage({ job: 'cancel' });
      place.dropCount();
      this.emit('count');
      return;
    }
    const target = Math.min(place.view.total, COUNT_LIMIT);
    // The kinds stay listed while a narrower view is counted again.
    place.beginCount({ matched: 0, visited: 0, target, elapsed: 0, running: true, ticks: null, kinds: place.count?.kinds ?? {} });
    place.countJob = this.#ask('count', { spec }, (result, done) => {
      if (place.countJob !== job) return;
      place.takeCount({ ...result, running: !done, done });
      if (place !== this.place) return;
      this.emit('count');
      if (place.isEmpty) this.scroller.schedule(); // a running search can stop
    });
    const job = place.countJob;
    this.emit('count');
  }

  cancelCount() {
    this.worker.postMessage({ job: 'cancel' });
    this.place.countJob = null;
    this.place.takeCount({ ...this.place.raw, running: false, cancelled: true });
    this.emit('count');
  }

  // ---------------------------------------------------------- schema check

  setMode(mode) {
    const { place } = this;
    if (!place?.isList || place.mode === mode) return;
    place.mode = mode;
    if (mode === 'schema' && !place.schema && place.profile) this.#adoptInferredSchema(place);
    place.dropCount();
    this.refilter();
    this.emit('filter');
  }

  #adoptInferredSchema(place) {
    place.schema = infer(place.profile);
    place.schemaText = JSON.stringify(place.schema, null, 2);
    place.schemaError = null;
    place.schemaEdited = false;
  }

  resetSchema() {
    this.#adoptInferredSchema(this.place);
    this.refilter();
    this.emit('filter');
  }

  /** Takes edited schema text; a text that does not parse keeps the last good schema. */
  editSchema(text) {
    const { place } = this;
    place.schemaText = text;
    try {
      const schema = JSON.parse(text);
      if (schema === null || typeof schema !== 'object' || Array.isArray(schema)) throw new Error('A schema is a JSON object');
      place.schemaError = null;
      place.schema = schema;
      place.schemaEdited = true;
      place.kind = null;
      this.refilter();
    } catch (error) {
      place.schemaError = error.message;
    }
    this.emit('filter');
  }

  showOnly({ show = this.place.show, kind = null }) {
    Object.assign(this.place, { show, kind });
    this.refilter();
    this.emit('filter');
  }

  // --------------------------------------------------------------- editing

  /** Adds a pending change. `pin` keeps that line where it is on screen. */
  edit(change, pin = null) {
    const { active, place } = this;
    this.#change(active, (changes) => changes.add({ scope: place.path, ...change }), { pin });
    if (change.type === 'bulk') this.#loadProfile(active, place);
  }

  /**
   * Runs `act` on the changes of a file and brings everything up to date. Counts
   * are adjusted for the records it touched; only a bulk change counts again.
   * @param options  { pin, settle } `settle` when no change is pending any more
   */
  #change(file, act, { pin = null, settle = false } = {}) {
    const before = file.changes.pending;
    act(file.changes);
    if (file.changes.pending === before) return; // nothing to undo or redo
    for (const place of file.places.values()) {
      place.noteChanges(before, file.changes.pending);
      if (settle) place.settle();
    }
    if (file === this.active) {
      this.#redraw(pin);
      if (this.place.spec && !this.place.raw) this.startCount();
      else this.place.refreshCount();
      this.emit('count');
    }
    this.emit('changes');
  }

  undo() {
    if (this.active && this.active.saving === null) this.#change(this.active, (changes) => changes.undo());
  }

  redo() {
    if (this.active && this.active.saving === null) this.#change(this.active, (changes) => changes.redo());
  }

  revert(change) {
    this.#change(this.active, (changes) => changes.revert(change));
  }

  discardAll() {
    this.#change(this.active, (changes) => changes.discardAll(), { settle: true });
  }

  /** Simulated: shows progress for a while, then stops calling the changes pending. */
  save(onDone) {
    const file = this.active;
    if (!file?.changes.pending.length || file.saving !== null) return;
    const started = performance.now();
    const tick = () => {
      const progress = (performance.now() - started) / SAVE_MS;
      if (progress < 1) {
        file.saving = progress;
        setTimeout(tick, 60);
        return this.emit('changes');
      }
      file.saving = null;
      this.#change(file, (changes) => changes.markSaved(), { settle: true });
      return onDone();
    };
    tick();
  }

  /** Opens or closes the JSON editor of a record. `editor`: { id, text, isNew } or null. */
  setEditor(editor, pin = null) {
    this.place.editor = editor;
    this.#redraw(pin);
  }

  // ------------------------------------------------------ folding and look

  #refold(change, pin) {
    const { place } = this;
    this.scroller.update(() => {
      change(place.folds);
      place.forgetLines();
    }, pin);
  }

  toggleFold(id, line, fully = false) {
    const { lazy } = this.place.view.record(id);
    if (lazy) return this.zoomTo(lazy.childKey);
    const change = (folds) => (fully && !line.depth ? folds.openFully(id) : folds.setOpen(id, line.path, line.kind !== 'open'));
    return this.#refold(change, { id, line });
  }

  foldAll(expanded, depth) {
    this.#refold((folds) => folds.setAll(expanded, depth), null);
    this.emit('look');
  }

  showInFull(id, line) {
    this.#refold((folds) => folds.showInFull(id, line.path), { id, line });
  }

  toggleLook(name) {
    this.look[name] = !this.look[name];
    this.scroller.update(() => this.emit('look'));
  }

  // ------------------------------------------------------------- positions

  /** Clears the filter but leaves the record where it is on screen. */
  showInContext(id, line) {
    if (this.place.mode === 'schema') {
      this.place.mode = 'filter';
      this.place.applied = null;
      this.place.text = '';
      this.refilter({ id, line });
      this.emit('filter');
    } else {
      this.setFilter('', { pin: { id, line } });
    }
    this.scroller.flash(id);
  }

  /** "record 1,204" or "member 2", for labels. */
  nameOf(id) {
    return `${this.place.isList ? 'record' : 'member'} ${formatCount(Math.floor(id) + 1)}`;
  }
}
