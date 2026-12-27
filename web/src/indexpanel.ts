// The drawer `Indexes`, for the container on the screen (UI reference 16), and what
// the field card and the file row say about indexes.
import { RequestError } from './client.ts';
import { $, h, icon } from './dom.ts';
import type { DrawerPanel, Drawers } from './drawers.ts';
import type { FileTab, Place } from './files.ts';
import { formatBytes } from './format.ts';
import { closePopover, type Dialog, type MenuItem, openDialog, openMenu, type Popover } from './layers.ts';
import type { ContainerIndexes, FieldIndexInfo, IndexInfo, IndexRefused } from './protocol/index.ts';
import { dropChanges } from './saveas.ts';
import type { Session } from './session.ts';
import { conditionsOf } from './stages.ts';
import { title } from './texts/index_panel.ts';

/** Most indexed fields of one container: FIELD_INDEXES_MAX. */
export const FIELDS_MAX = 16;

const REASONS: Record<IndexRefused, string> = {
  session: 'Indexes are kept in a session.',
  small: 'This file is small: filters on it are fast without an index.',
  inside: 'A list inside a record cannot be indexed. Go back to the file.',
};
const FULL = `${FIELDS_MAX} fields are indexed. Delete one to add another.`;
const UNKNOWN = 'Nothing is known about the indexes yet.';
const EXPLANATION =
  'An index makes filters on its field fast, also when the file is larger than your memory. ' +
  'Filters that search the whole record do not use it.';

// ------------------------------------------------------------------ fields

/** An index on `indexed` answers tests of `path`: that field, or something in it. */
const serves = (indexed: string, path: string): boolean =>
  path === indexed || path.startsWith(`${indexed}.`) || path.startsWith(`${indexed}[`);

/** The index that serves a field, the one that is the most use first. */
function indexOf(indexes: ContainerIndexes, path: string): FieldIndexInfo | undefined {
  const all = indexes.fields.filter((field) => serves(field.path, path));
  return (
    all.find(({ state }) => state === 'ready') ?? all.find(({ state }) => state === 'building') ?? all[0]
  );
}

/** The list that a field inside one belongs to; `null` for any other field. */
function listOf(path: string): string | null {
  const at = path.indexOf('[');
  const list = path.slice(0, at);
  // Not a bracket in a quoted name.
  return at > 0 && list.split('"').length % 2 === 1 ? list : null;
}

/** Those of `fields` that no index of the container serves. */
export const notIndexed = (indexes: ContainerIndexes, fields: readonly string[]): string[] =>
  fields.filter((path) => !indexOf(indexes, path));

/**
 * The tokens of a filter that decide what a `/` is, and what is no field: a text, a
 * name or number, and any other sign (Conditions reference, 2.1 and 14.1).
 */
const TOKEN = /"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[\p{L}\p{N}_$]+|\S/gu;
const PATTERN = /\/(?:\\.|\[(?:\\.|[^\]\\])*\]|[^/\\[])*\/[a-z]*/y;
/** After these words, in any case, no operand has ended. */
const KEYWORDS = new Set('and or not in is contains icontains startswith endswith matches'.split(' '));

/** A filter without its texts and patterns. A name in quotes stays. */
function withoutTexts(filter: string): string {
  let code = '';
  let done = 0;
  /** The token before ends an operand: then `/` divides, else it starts a pattern. */
  let isOperand = false;
  const tokens = new RegExp(TOKEN);
  for (let match = tokens.exec(filter); match; match = tokens.exec(filter)) {
    const [token] = match;
    const at = match.index;
    const isName = filter[at - 1] === '.';
    let isText = token.length > 1 && /^["']/.test(token) && !isName;
    let end = tokens.lastIndex;
    if (token === '/' && !isOperand) {
      PATTERN.lastIndex = at;
      if (PATTERN.test(filter)) {
        isText = true;
        end = PATTERN.lastIndex;
        tokens.lastIndex = end;
      }
    }
    if (isText) {
      code += `${filter.slice(done, at)} `;
      done = end;
    }
    isOperand =
      isText ||
      isName ||
      token === ')' ||
      token === ']' ||
      (/^["'\p{L}\p{N}_$]/u.test(token) && !KEYWORDS.has(token.toLowerCase()));
  }
  return code + filter.slice(done);
}

/** Whether the text of a filter reads a field. */
export function mentions(filter: string, path: string): boolean {
  const code = withoutTexts(filter);
  // Before a pattern is made: a file can have thousands of fields.
  if (!code.includes(path)) return false;
  const escaped = path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const name = new RegExp(`(?<![\\p{L}\\p{N}_.$])${escaped}(?![\\p{L}\\p{N}_])`, 'u');
  return name.test(code);
}

const percent = (share: number): number => Math.floor(share * 100);

/** "3 MB": a whole number of them is written without a decimal. */
const size = (bytes: number): string => formatBytes(bytes).replace(/\.0(?= )/, '');

/** "today, 14:02", "yesterday, 09:30", or the date. */
function when(time: number): string {
  const date = new Date(time);
  const two = (value: number) => String(value).padStart(2, '0');
  const day = (of: Date) => `${of.getFullYear()}-${two(of.getMonth() + 1)}-${two(of.getDate())}`;
  const yesterday = new Date();
  yesterday.setDate(yesterday.getDate() - 1);
  let name = day(date);
  if (name === day(new Date())) name = 'today';
  else if (name === day(yesterday)) name = 'yesterday';
  return `${name}, ${two(date.getHours())}:${two(date.getMinutes())}`;
}

/** The second line of an index. `share` counts while it is being built. */
function stateLine({ state, bytes, builtAt, message }: IndexInfo, share: number): string {
  const taken = bytes > 0 ? size(bytes) : null;
  const facts = (...parts: (string | null)[]) => parts.filter((part) => part !== null).join(' · ');
  if (state === 'building') return facts(`building ${percent(share)}%`, taken);
  if (state === 'ready') return facts('ready', taken, builtAt === null ? null : when(builtAt));
  if (state === 'stopped') {
    return `${facts(`stopped at ${percent(share)}%`, taken)}. The built part is used.`;
  }
  return message ?? 'The index could not be built.';
}

// ------------------------------------------------------- for the sidebar

const panels = new WeakMap<Session, IndexPanel>();

export interface IndexPanel {
  /** Opens the drawer, or closes it. */
  open(): void;
  /** Opens the drawer and indexes fields. Without a session it asks for one first. */
  add(fields: readonly string[]): void;
}

/** The panel that `mountIndexes` has made for a session. */
export function indexPanel(session: Session): IndexPanel {
  const panel = panels.get(session);
  if (!panel) throw new Error('The indexes are not mounted.');
  return panel;
}

/** `Index this field`, `Indexed` or `Indexing 40%` for the field card. `null`: nothing. */
export function indexEntry(session: Session, path: string): HTMLElement | null {
  const { indexes, saved } = session;
  // `.` is the record itself, and a path that starts with a position names no field.
  if (!saved || !indexes || indexes.refused || path === '.' || path.startsWith('[')) return null;
  const index = indexOf(indexes, path);
  if (index?.state === 'ready') return h('p.form-note.idx-entry', {}, 'Indexed');
  if (index?.state === 'building') {
    return h('p.form-note.idx-entry', {}, `Indexing ${percent(index.share)}%`);
  }
  return h(
    'button.btn.idx-entry',
    { type: 'button', onclick: () => indexPanel(session).add([path]) },
    'Index this field',
  );
}

/** `indexing level 40%` for the row of a file. `null` when nothing is being built. */
export function buildingText(_session: Session, file: FileTab): string | null {
  // The index of the records comes first.
  if (file.indexed < 1) return null;
  const places: Place[] = [file.place, ...file.places];
  for (const place of places) {
    const field = place.indexes?.fields.find(({ state }) => state === 'building');
    if (field) return `indexing ${field.path} ${percent(field.share)}%`;
  }
  return null;
}

// --------------------------------------------------------------- the drawer

/** A line with the state of one index, and its progress bar. */
function progressOf(label: string) {
  const state = h('p.idx-state.form-note');
  const fill = h('i');
  const bar = h(
    'div.idx-bar',
    { role: 'progressbar', 'aria-label': label, 'aria-valuemin': '0', 'aria-valuemax': '100', hidden: true },
    fill,
  );
  function show(index: IndexInfo, share = index.share): void {
    const line = stateLine(index, share);
    if (state.textContent !== line) state.textContent = line;
    state.classList.toggle('bad', index.state === 'failed');
    bar.hidden = index.state !== 'building';
    bar.setAttribute('aria-valuenow', String(percent(share)));
    fill.style.width = `${percent(share)}%`;
  }
  return { state, bar, show };
}

interface Row {
  el: HTMLLIElement;
  more: HTMLButtonElement;
  show(index: FieldIndexInfo): void;
}

/** What the drawer shows: a session, a file and a container. */
function keyOf(session: Session): string {
  const { active, place, saved } = session;
  return active && place ? JSON.stringify([saved?.id ?? null, active.info.path, place.path]) : '';
}

/** `add` opens the drawer and indexes fields. Without a session it asks for one first. */
export function mountIndexes(
  session: Session,
  to: { openStorage(): void; saveAs(): void; drawers: Drawers },
): IndexPanel {
  const { drawers } = to;
  const drawer = $('drawer');

  /** What the drawer shows now. */
  let key = '';
  const rows = new Map<string, Row>();
  let menu: Popover | null = null;
  let question: Dialog | null = null;
  /** The fields that are being built, or that were asked for here: their end is told. */
  const awaited = new Set<string>();
  /** For what the sizes of the footer were asked. */
  let counted = '';
  let asked: symbol | null = null;
  /** The last answer, and what the fields on the screen took then. */
  let used: { all: number; max: number; here: number } | null = null;
  /** Fields that wait for a session. */
  let pending: { path: string; container: string; fields: string[] } | null = null;
  let stopWaiting = () => {};

  // ------------------------------------------------------------ the elements

  const fileName = h('p.idx-file');
  const records = progressOf('Where each record starts');
  const recordsPart = h(
    'section.idx-records',
    {},
    h('h3', {}, 'Records'),
    h('p', {}, 'Where each record starts'),
    records.state,
    records.bar,
  );
  const count = h('span.idx-count');
  const list = h('ul.idx-rows');
  const names = h('datalist', { id: 'idx-names' });
  const input = h('input.text-input.mono', {
    'aria-label': 'Field to index',
    placeholder: 'Field to index',
    autocomplete: 'off',
    autocapitalize: 'off',
    spellcheck: false,
  });
  input.setAttribute('list', 'idx-names');
  const note = h('p.idx-note.form-note', { hidden: true });
  const form = h(
    'form.idx-add',
    {
      onsubmit: (event: Event) => {
        event.preventDefault();
        add();
      },
    },
    h('div.drawer-row', {}, input, h('button.btn', { type: 'submit' }, 'Add')),
    note,
    names,
  );
  const reason = h('p');
  const saveAs = h('button.btn', { type: 'button', onclick: () => to.saveAs() }, 'Save as session…');
  const refused = h('div.idx-refused.form-note', {}, reason, saveAs);
  const fieldsPart = h('section.idx-fields', {}, h('div.idx-head', {}, h('h3', {}, 'Fields'), count), list);
  const status = h('p.idx-status', { role: 'status' });

  const rebuild = h('button.btn', { type: 'button', onclick: () => ask() }, 'Rebuild all…');
  const usage = h('span.idx-usage.form-note');
  const closeButton = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': 'Close', title: 'Close', onclick: () => drawers.close(own) },
    icon('close'),
  );
  /** It stands in the drawer while this panel has it, and afterwards until another one comes. */
  const content = [
    h('header', {}, h('h2', {}, title), h('span.grow'), closeButton),
    h(
      'div.drawer-body',
      {},
      fileName,
      recordsPart,
      fieldsPart,
      form,
      refused,
      h('p.form-note.idx-explanation', {}, EXPLANATION),
      status,
    ),
    h(
      'footer',
      {},
      rebuild,
      h(
        'div.idx-usage-row',
        {},
        usage,
        h('button.idx-storage', { type: 'button', onclick: () => to.openStorage() }, 'Storage…'),
      ),
    ),
  ];

  // ----------------------------------------------------------------- actions

  const tell = (error: unknown) => {
    if (error instanceof RequestError && error.code === 'bad_request') return;
    session.tell(error instanceof Error ? error.message : String(error));
  };

  /** The end of these is told, also when it is there before anything was seen of it. */
  function expectEnd(fields: readonly string[]): string[] {
    const ids = fields.map((field) => `${key}${listOf(field) ?? field}`);
    for (const id of ids) awaited.add(id);
    return ids;
  }

  function create(fields: readonly string[], failed: () => void = () => {}): void {
    const ids = expectEnd(fields);
    session.createIndex(fields).catch((error) => {
      for (const id of ids) awaited.delete(id);
      failed();
      tell(error);
    });
  }

  function add(): void {
    const value = input.value.trim();
    if (!value) return;
    const at = key;
    input.value = '';
    note.hidden = true;
    input.focus();
    create([value], () => {
      // Back into the input, unless something else is there by now.
      if (at === key && input.value === '') input.value = value;
    });
  }

  input.oninput = () => {
    const value = input.value.trim();
    const inside = listOf(value);
    note.hidden = !inside;
    note.textContent = inside ? `${inside} is indexed: ${value} is a part of it.` : '';
  };
  input.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    add();
  });

  function ask(): void {
    const { active } = session;
    if (!active) return;
    const at = key;
    void dropChanges(session, [active], {
      loss: 'rebuild',
      // One question: with pending changes it says also what becomes of them.
      ask(lost, _, yes) {
        if (at !== key) return null;
        question = openDialog({
          title: lost?.title ?? `Rebuild the indexes of ${active.info.name}?`,
          body: h(
            'div.form',
            {},
            h(
              'p',
              {},
              'bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong.',
            ),
            ...(lost?.texts ?? []),
          ),
          actions: [{ label: 'Cancel' }, { label: lost?.label ?? 'Rebuild', primary: true, run: yes }],
          onClose: () => {
            question = null;
          },
        });
        return question;
      },
      run(_, { revs, busy }) {
        if (at !== key) return;
        session.rebuildIndexes(revs?.get(active.info.id)).catch((error) => {
          if (busy && error instanceof RequestError && error.code === 'busy') busy([active]);
          else tell(error);
        });
      },
    });
  }

  function openFieldMenu(anchor: HTMLElement, path: string): void {
    const index = session.indexes?.fields.find((field) => field.path === path);
    if (!index) return;
    // An entry of a menu that stayed open while something else came does nothing.
    const at = key;
    const here = (run: () => void) => () => {
      if (at === key) run();
    };
    const items: (MenuItem | '-')[] = [];
    if (index.state === 'building') {
      items.push({ label: 'Stop', run: here(() => session.stopIndexes().catch(tell)) });
    }
    if (index.state === 'stopped' || index.state === 'failed') {
      items.push({ label: 'Go on', run: here(() => create([path])) });
    }
    if (items.length > 0) items.push('-');
    items.push({ label: 'Delete', run: here(() => session.deleteIndex([path]).catch(tell)) });
    menu = openMenu(anchor, items, { align: 'right', label: `More for ${path}` });
    [...menu.el.querySelectorAll('button')].at(-1)?.classList.add('danger');
  }

  function makeRow(path: string): Row {
    const progress = progressOf(path);
    const more = h(
      'button.icon-btn',
      { type: 'button', 'aria-label': `More for ${path}`, title: 'More', 'aria-haspopup': 'menu' },
      icon('more'),
    );
    more.onclick = () => openFieldMenu(more, path);
    const el = h(
      'li.idx-row',
      {},
      h('div.idx-head', {}, h('span.idx-path.mono', {}, path), more),
      progress.state,
      progress.bar,
    );
    return { el, more, show: (index) => progress.show(index) };
  }

  // ----------------------------------------------------------------- showing

  /** Brings the rows in line, and keeps those that stay. */
  function showRows(fields: readonly FieldIndexInfo[]): void {
    const focused = [...list.children].findIndex((row) => row.contains(document.activeElement));
    for (const [path, row] of rows) {
      if (fields.some((field) => field.path === path)) continue;
      row.el.remove();
      rows.delete(path);
    }
    fields.forEach((field, at) => {
      const row = rows.get(field.path) ?? makeRow(field.path);
      rows.set(field.path, row);
      row.show(field);
      if (list.children[at] !== row.el) list.insertBefore(row.el, list.children[at] ?? null);
    });
    if (focused < 0 || drawer.contains(document.activeElement)) return;
    // The next row, or the input.
    const next = fields[focused];
    if (next) rows.get(next.path)?.more.focus();
    else focusFirst();
  }

  function focusFirst(): void {
    if (!form.hidden) input.focus();
    else if (!refused.hidden && !saveAs.hidden) saveAs.focus();
    else closeButton.focus();
  }

  /** The names of the fields, those of the applied filter first. */
  function showNames(indexes: ContainerIndexes): void {
    const { place } = session;
    const profile = place?.profile;
    // Not the members of an object: they are records, and their names are no paths.
    const all = profile?.fields.map(({ path }) => path) ?? [];
    const filter = place ? conditionsOf(place) : '';
    const free = notIndexed(indexes, all);
    const first = free.filter((path) => mentions(filter, path));
    const wanted = [...first, ...free.filter((path) => !first.includes(path))];
    const shown = [...names.children].map((option) => (option as HTMLOptionElement).value);
    if (JSON.stringify(shown) === JSON.stringify(wanted)) return;
    names.replaceChildren(...wanted.map((value) => h('option', { value })));
  }

  function showPanel(): void {
    const { active, place, indexes, saved } = session;
    if (!active || !place) return;
    const crumbs = place.crumbs.map(({ label }) => label).join(' › ');
    fileName.textContent = crumbs;
    fileName.title = active.info.path;

    recordsPart.hidden = !indexes;
    if (indexes) {
      // While it is built, the progress of the file says more than the last answer.
      const own = place.indexed;
      records.show(indexes.records, own !== null && own < 1 ? own : indexes.records.share);
    }

    const fields = indexes?.fields ?? [];
    fieldsPart.hidden = !indexes;
    count.textContent = `${fields.length} of ${FIELDS_MAX}`;

    let why = indexes ? null : UNKNOWN;
    if (indexes?.refused) why = REASONS[indexes.refused];
    else if (fields.length >= FIELDS_MAX) why = FULL;
    const hadFocus = form.contains(document.activeElement) || refused.contains(document.activeElement);
    form.hidden = why !== null;
    refused.hidden = why === null;
    reason.textContent = why ?? '';
    saveAs.hidden = indexes?.refused !== 'session';
    showRows(fields);
    if (indexes) showNames(indexes);
    if (hadFocus && document.activeElement?.closest('[hidden]')) focusFirst();

    const hadRebuild = document.activeElement === rebuild;
    rebuild.hidden = !saved;
    if (hadRebuild && rebuild.hidden) focusFirst();
    showUsage();
  }

  /** What the indexes on fields of this container take. */
  const bytesHere = () => (session.indexes?.fields ?? []).reduce((sum, { bytes }) => sum + bytes, 0);

  /**
   * What all indexes take: asked again when an index changes its state. While one grows,
   * what it has gained since is added.
   */
  function showUsage(): void {
    if (session.client.state !== 'open') {
      counted = '';
      return;
    }
    const states = session.indexes?.fields.map(({ path, state }) => [path, state]) ?? [];
    const now = JSON.stringify([key, states]);
    if (now === counted) {
      writeUsage();
      return;
    }
    counted = now;
    const request = Symbol('storage.get');
    asked = request;
    // Until the answer is there, the fields may be those of another container.
    used = null;
    session.storage().then(
      ({ fieldIndexes, fieldIndexesMax }) => {
        if (asked !== request) return;
        used = { all: fieldIndexes, max: fieldIndexesMax, here: bytesHere() };
        writeUsage();
      },
      () => {
        if (asked === request) usage.textContent = '';
      },
    );
  }

  function writeUsage(): void {
    if (!used) return;
    const grown = Math.max(0, bytesHere() - used.here);
    usage.textContent = `${size(used.all + grown)} of ${size(used.max)} used`;
  }

  /** Says once that an index is ready, whether the drawer is open or not. */
  function announce(): void {
    const ended: string[] = [];
    for (const { path, state } of session.indexes?.fields ?? []) {
      const id = `${key}${path}`;
      if (state === 'building') {
        if (!awaited.has(id)) status.textContent = '';
        awaited.add(id);
      } else if (state === 'ready' && awaited.delete(id)) ended.push(path);
    }
    if (ended.length > 0) status.textContent = ended.map((path) => `${path} is indexed`).join(', ');
  }

  // ------------------------------------------------------- without a session

  function forget(): void {
    pending = null;
    stopWaiting();
  }

  /** The session that was asked for is there: the fields are indexed now. */
  function goOn(): void {
    if (!pending) return;
    const { active, place, saved } = session;
    const isSame = active?.info.path === pending.path && JSON.stringify(place?.path) === pending.container;
    if (!isSame) forget();
    else if (saved) {
      const { fields } = pending;
      forget();
      create(fields);
    }
  }

  /**
   * `saveAs` does not say how it ends. Who goes on beside its dialog has given it
   * up: nothing is indexed later by surprise.
   */
  function waitFor(fields: readonly string[]): void {
    const { active, place } = session;
    if (!active || !place) return;
    forget();
    pending = { path: active.info.path, container: JSON.stringify(place.path), fields: [...fields] };
    const look = (event: Event) => {
      if (!(event.target as Element).closest?.('dialog')) forget();
    };
    const events = ['pointerdown', 'keydown'] as const;
    for (const type of events) document.addEventListener(type, look, true);
    stopWaiting = () => {
      for (const type of events) document.removeEventListener(type, look, true);
    };
    to.saveAs();
  }

  // ---------------------------------------------------------- open and close

  function show(): void {
    if (!session.active) return;
    const isOpen = drawers.isOpen(own);
    drawers.open(own);
    if (isOpen) focusFirst();
  }

  const own: DrawerPanel = {
    label: title,
    show() {
      drawer.replaceChildren(...content);
      status.textContent = '';
      counted = '';
      showPanel();
      focusFirst();
    },
    leave() {
      menu?.close(false);
      question?.close();
    },
  };

  function update(): void {
    const now = keyOf(session);
    if (now !== key) {
      key = now;
      // What was opened for another container is gone with it.
      menu?.close(false);
      question?.close();
      menu = null;
      const hadFocus = drawer.contains(document.activeElement);
      for (const row of rows.values()) row.el.remove();
      rows.clear();
      input.value = '';
      note.hidden = true;
      status.textContent = '';
      if (hadFocus && !drawer.contains(document.activeElement)) closeButton.focus();
    }
    announce();
    goOn();
    if (!session.active) drawers.close(own);
    else if (drawers.isOpen(own)) showPanel();
  }

  session.on('indexes place files session profile filter index', update);
  session.on('connection', () => {
    counted = '';
    update();
  });

  const panel: IndexPanel = {
    open() {
      const focused = document.activeElement;
      // A menu gives the focus back to its button before it runs a choice.
      const isChoice = focused?.getAttribute('aria-haspopup') === 'menu' && !drawer.contains(focused);
      if (!drawers.isOpen(own) || isChoice) show();
      else drawers.close(own);
    },
    add(fields) {
      if (!session.active || fields.length === 0) return;
      closePopover(false);
      show();
      if (session.saved) create(fields);
      else waitFor(fields);
    },
  };
  panels.set(session, panel);
  return panel;
}
