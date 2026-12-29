// The sidebar: the open files, the fields of the container on screen, and the
// card with the details of a field.
import { mendOnce } from './banner.ts';
import { RequestError } from './client.ts';
import { cut } from './completion.ts';
import { $, h, icon } from './dom.ts';
import type { FileTab, Place } from './files.ts';
import { applyFilter, insertPath } from './filterbar.ts';
import { formatBytes, formatCount, formatNumber, formatPercent, formatShare, plural } from './format.ts';
import { buildingText, indexEntry } from './indexpanel.ts';
import { arrowKeys, type Dialog, type MenuItem, openDialog, openMenu } from './layers.ts';
import { pickFile } from './openfiles.ts';
import type { Field, Member, MendHow, MissingFile, Suggestion, ValueType } from './protocol/index.ts';
import { askToDrop, dropChanges, reloadFile } from './saveas.ts';
import type { Session } from './session.ts';
import { isCopy } from './sessionspanel.ts';
import { shareWriter, totalOf } from './suggestbar.ts';
import { hasChanges } from './texts/pending.ts';
import * as sidebar from './texts/sidebar.ts';

const CARD_DELAY = 350; // ms of rest on a field before its card opens
const CARD_DELAY_AGAIN = 80; // the same, when a card is open already
const CARD_LEAVE = 200; // ms to get from the field to its card
const CARD_VALUES = 6;
const CARD_CONDITIONS = 4;
/** So much of a condition is shown. */
const SHOWN = 200;

/** With more open files than this, they can be found by name. */
const FILES_WITHOUT_SEARCH = 20;

const BADGES: Record<ValueType, string> = {
  string: 'str',
  number: 'num',
  integer: 'int',
  boolean: 'bool',
  array: 'arr',
  object: 'obj',
  null: 'null',
};

/** Billions are written short: the full number does not fit the sidebar. */
const shortCount = (count: number): string =>
  count >= 1e9 ? `${+(count / 1e9).toFixed(1)} billion` : formatCount(count);

export type SidebarActions = { openIndexes(): void };

export function mountSidebar(session: Session, to: SidebarActions): void {
  mountFiles(session, to);
  mountFields(session);
}

// ------------------------------------------------------------------- files

interface FileRow {
  item: HTMLLIElement;
  open: HTMLButtonElement;
  name: HTMLElement;
  info: HTMLElement;
  /** The dot that says that changes are pending. */
  changed: HTMLElement;
  bar: HTMLElement;
  close: HTMLButtonElement;
}

/** `2 files`, `1 file`: the plural of `index` has its own form. */
const indexesOf = (count: number): string => plural(count, 'index', 'indexes');

/**
 * What the question says about the indexes on fields that go with the files. Only
 * files that are in a session have any.
 */
function indexSentence(files: readonly FileTab[], indexed: readonly FileTab[]): string {
  const size = formatBytes(indexed.reduce((sum, { info }) => sum + (info.indexes ?? 0), 0));
  if (files.length === 1) return `Its indexes (${size}) are deleted.`;
  return `The indexes of ${formatCount(indexed.length)} of them (${size}) are deleted.`;
}

/** What is lost with the files besides pending changes, and how that is asked. */
interface Question {
  title: string;
  texts: HTMLElement[];
  label: string;
  /** Once the dialog is there. */
  opened?(dialog: Dialog): void;
}

/**
 * One question before files are closed that lose something: pending changes, what was piped in
 * and cannot be opened again, and indexes on fields. Others are only closed.
 */
function closeFiles(session: Session, files: readonly FileTab[]): void {
  void dropChanges(session, files, {
    loss: 'close',
    ask(lost, open, yes) {
      const question = questionOf(session, open);
      if (!question) return askToDrop(lost, yes);
      const { title, texts, label, opened } = question;
      const dialog = openDialog({
        title,
        body: h('div.form', {}, ...(lost?.texts ?? []), ...texts),
        actions: [{ label: 'Cancel' }, { label, primary: true, run: yes }],
      });
      opened?.(dialog);
      return dialog;
    },
    run(open, asked) {
      const before = session.active;
      // For several files the session shows another one before it knows whether they can go.
      const next = session.files.find((file) => !open.includes(file));
      const busy = (refused: readonly FileTab[]) => {
        const hasMoved = session.active !== before && session.active !== next;
        if (before && !hasMoved) session.activate(before);
        asked.busy?.(refused);
      };
      void session.closeAll(open, { ...asked, ...(asked.busy && { busy }) });
    },
  });
}

/** `null`: nothing is lost with these files but their pending changes. */
function questionOf(session: Session, files: readonly FileTab[]): Question | null {
  const piped = files.filter(({ info }) => info.input !== undefined);
  const indexed = session.saved ? files.filter(({ info }) => info.indexes !== undefined) : [];
  if (piped.length === 0 && indexed.length === 0) return null;
  const ask = (title: string, texts: HTMLElement[], label: string): Question => ({ title, texts, label });
  const say = (text: string) => h('p', {}, text);
  const only = files.length === 1 ? files[0] : undefined;

  if (piped.length === 0) {
    const first = say('');
    const after =
      only && isCopy(only.info)
        ? 'The copy is deleted too. The file that you dropped stays as it is.'
        : 'The file stays as it is.';
    const write = (what: string) => {
      first.textContent = `${what} (${formatBytes(only?.info.indexes ?? 0)}) ${what.endsWith('indexes') ? 'are' : 'is'} deleted. ${after}`;
    };
    if (!only) {
      return ask(
        `Take ${plural(files.length, 'file')} out of the session?`,
        [say(`${indexSentence(files, indexed)} The files stay as they are.`)],
        'Take out',
      );
    }
    write('Its indexes');
    const opened = (dialog: Dialog) => {
      // The list of files has their size only. Of a list of lines, the server tells the number.
      if (only.info.kind !== 'jsonl') return;
      session.client.request('index.list', { file: only.info.id, container: [] }).then(
        ({ fields }) => {
          if (!dialog.el.isConnected || fields.length === 0) return;
          write(fields.length === 1 ? 'Its index' : `Its ${indexesOf(fields.length)}`);
        },
        () => {},
      );
    };
    return { ...ask(`Take ${only.info.name} out of the session?`, [first], 'Take out'), opened };
  }

  const stops = piped.some(({ info }) => info.input === 'arriving');
  const others = files.length - piped.length;
  const sentences = indexed.length > 0 ? [say(indexSentence(files, indexed))] : [];
  const stay =
    others === 1
      ? 'The other file stays on the disk as it is.'
      : 'The other files stay on the disk as they are.';
  if (piped.length === 1) {
    const { name } = (piped[0] as FileTab).info;
    const stopped = stops ? 'bigjson stops reading standard input. ' : '';
    return ask(
      others === 0 ? `Close ${name}?` : `Close ${name} and ${plural(others, 'other file')}?`,
      [
        say(`${stopped}The copy of ${name} is deleted. What was piped in cannot be opened again.`),
        ...(others === 0 ? [] : [say(stay)]),
        ...sentences,
      ],
      'Close and delete',
    );
  }
  const piped_ = `Close ${formatCount(piped.length)} files that were piped in`;
  return ask(
    others === 0 ? `${piped_}?` : `${piped_} and ${plural(others, 'other file')}?`,
    [
      ...(stops ? [say('bigjson stops reading standard input.')] : []),
      say('Their copies are deleted. What was piped in cannot be opened again.'),
      ...sentences,
    ],
    'Close and delete',
  );
}

/** Why a file of the session is not open, as the second line of its row says it. */
function reasonOf({ why, message }: MissingFile): string {
  if (why === 'held') return 'not opened: somebody else made this session';
  if (why === 'not_found') return 'not found';
  if (why === 'no_permission') return 'may not be read';
  if (why === 'outside_root') return 'outside the folders of --root';
  return message;
}

interface MissingRow {
  item: HTMLLIElement;
  open: HTMLButtonElement;
  name: HTMLElement;
  reason: HTMLElement;
  more: HTMLButtonElement;
  file: MissingFile;
}

function mountFiles(session: Session, to: SidebarActions): void {
  const list = $('files');
  const search = $('file-search') as HTMLInputElement;
  const closeListed = $('close-listed') as HTMLButtonElement;
  const noMatch = h('li.side-note', {}, 'No matching file');
  let shown: FileTab | null = null;
  const count = $('file-count');
  const rows = new Map<FileTab, FileRow>();
  /** The rows of the files of the session that are not open, by their path. */
  const gone = new Map<string, MissingRow>();
  const tryMend = (path: string, how: MendHow) => {
    mendOnce(session, [path], how).catch((error: Error) => session.tell(error.message));
  };

  /** `Find it…` has picked a file. The picker stays with the reason when nothing is sent. */
  async function move(from: string, to: string): Promise<void> {
    if (await mendOnce(session, [from], 'move', to)) return;
    throw new RequestError('busy', sidebar.stillOpening);
  }

  function showMenu(row: MissingRow, anchor: HTMLElement): void {
    const { path, why } = row.file;
    openMenu(
      anchor,
      [
        { label: why === 'held' ? 'Open' : 'Try again', run: () => tryMend(path, 'open') },
        { label: 'Find it…', run: () => pickFile(session, path, (found) => move(path, found)) },
        '-',
        { label: 'Take out of the session', run: () => tryMend(path, 'remove') },
      ],
      { label: row.file.name },
    );
  }

  function makeMissing(file: MissingFile): MissingRow {
    const name = h('span.name');
    const reason = h('span.reason');
    const open = h('button.missing-open', { type: 'button', 'aria-haspopup': 'menu' }, name, reason);
    const more = h(
      'button.icon-btn.row-button.more',
      { type: 'button', 'aria-label': 'More', title: 'More', 'aria-haspopup': 'menu' },
      icon('more'),
    );
    const row: MissingRow = { item: h('li.file.missing', {}, open, more), open, name, reason, more, file };
    open.onclick = () => showMenu(row, open);
    more.onclick = () => showMenu(row, more);
    return row;
  }

  function makeRow(file: FileTab): FileRow {
    const name = h('span');
    const info = h('span.info');
    const changed = h('i.changed', {
      role: 'img',
      'aria-label': hasChanges,
      title: hasChanges,
      hidden: true,
    });
    const open = h(
      'button.open',
      { type: 'button', onclick: () => session.activate(file) },
      h('span.name', {}, name, changed),
      info,
    );
    const bar = h('i.progress');
    const more = h(
      'button.icon-btn.row-button.more',
      { type: 'button', 'aria-label': 'More', title: 'More', 'aria-haspopup': 'menu' },
      icon('more'),
    );
    more.onclick = () => {
      const isLines = file.info.kind === 'jsonl';
      const items: (MenuItem | '-')[] = [
        {
          label: isLines ? 'Reopen as JSON' : 'Reopen as JSONL',
          run: () => reloadFile(session, file, isLines ? 'json' : 'jsonl'),
        },
      ];
      const others = session.files.filter((other) => other !== file);
      if (others.length > 0) {
        items.push('-', { label: 'Close the others', run: () => closeFiles(session, others) });
      }
      items.push('-', {
        label: 'Indexes…',
        run: () => {
          session.activate(file);
          if (session.place && session.place.path.length > 0) session.zoomTo([]);
          // The panel closes when its key is pressed again, but never for a choice of a
          // menu: it knows one by the focus on the button of that menu.
          more.focus();
          to.openIndexes();
        },
      });
      openMenu(more, items, { align: 'right', label: 'More' });
    };
    const close = h(
      'button.icon-btn.row-button.close',
      { type: 'button', title: 'Close', onclick: () => closeFiles(session, [file]) },
      icon('close'),
    );
    return { item: h('li.file', {}, open, bar, more, close), open, name, info, changed, bar, close };
  }

  function showFiles(): void {
    const { files } = session;
    const missing = session.saved?.missing ?? [];
    count.textContent = String(files.length + missing.length);
    const before = listedItems();
    /** The place in the list of the row that had the focus and is gone. */
    let focused = -1;
    /** The path of a missing file whose row had the focus and is gone. */
    let lost: string | null = null;
    for (const [path, row] of gone) {
      if (missing.some((file) => file.path === path)) continue;
      if (row.item.contains(document.activeElement)) {
        focused = before.indexOf(row.item);
        lost = path;
      }
      row.item.remove();
      gone.delete(path);
    }
    for (const [file, row] of rows) {
      if (files.includes(file)) continue;
      if (row.item.contains(document.activeElement)) focused = before.indexOf(row.item);
      row.item.remove();
      rows.delete(file);
    }
    // A row is changed, never made again, so that the focus and a double click survive.
    files.forEach((file, index) => {
      const row = rows.get(file) ?? makeRow(file);
      rows.set(file, row);
      if (list.children[index] !== row.item) list.insertBefore(row.item, list.children[index] ?? null);
    });
    missing.forEach((file, index) => {
      const row = gone.get(file.path) ?? makeMissing(file);
      gone.set(file.path, row);
      row.file = file;
      row.name.textContent = file.name;
      row.reason.textContent = reasonOf(file);
      row.open.title = file.path;
      const at = files.length + index;
      if (list.children[at] !== row.item) list.insertBefore(row.item, list.children[at] ?? null);
    });
    showStates();
    showListed();
    const { active } = session;
    if (active !== shown) {
      shown = active;
      if (active) rows.get(active)?.item.scrollIntoView?.({ block: 'nearest' });
    }
    if (focused < 0) return;
    const listed = listedItems();
    // What was missing and is open now has the focus; else the next one that is listed.
    const found = lost === null ? undefined : files.find(({ info }) => info.path === lost);
    // The empty screen is shown already: the top bar listens first.
    if (!active && !found && listed.length === 0) {
      $('empty-open').focus();
      return;
    }
    // A search can hide the active file. Then the next one that it has found, or
    // the last one.
    const own = active && lost === null ? rows.get(active)?.item : found && rows.get(found)?.item;
    const next = own && listed.includes(own) ? own : (listed[focused] ?? listed.at(-1));
    (next?.querySelector<HTMLElement>('.open, .missing-open') ?? search).focus();
  }

  const listedItems = () =>
    [...list.querySelectorAll<HTMLElement>('li.file')].filter(({ hidden }) => !hidden);

  const isWanted = (name: string) => name.toLowerCase().includes(search.value.trim().toLowerCase());
  const matching = (): readonly FileTab[] => session.files.filter(({ info }) => isWanted(info.name));

  function showListed(): void {
    const { files } = session;
    search.hidden = files.length <= FILES_WITHOUT_SEARCH;
    if (search.hidden) search.value = '';
    const listed = new Set(matching());
    for (const [file, { item }] of rows) item.hidden = !listed.has(file);
    let found = 0;
    for (const { item, file } of gone.values()) {
      item.hidden = !(search.hidden || isWanted(file.name));
      if (!item.hidden) found += 1;
    }
    if (listed.size > 0 || found > 0 || files.length === 0) noMatch.remove();
    else list.append(noMatch);
    const hadFocus = document.activeElement === closeListed;
    closeListed.hidden = search.value.trim() === '' || listed.size === 0;
    closeListed.textContent = `Close ${plural(listed.size, 'file')}`;
    if (!hadFocus || !closeListed.hidden) return;
    if (search.hidden) rows.get(session.active ?? (files[0] as FileTab))?.open.focus();
    else search.focus();
  }

  function showStates(): void {
    for (const file of session.files) {
      const row = rows.get(file);
      if (!row) continue;
      const { info, indexed, found } = file;
      const isActive = file === session.active;
      row.item.classList.toggle('active', isActive);
      row.open.setAttribute('aria-current', String(isActive));
      row.open.title = info.path;
      row.name.textContent = info.name;
      row.changed.hidden = session.readOnly || file.pending.count === 0;
      row.close.setAttribute('aria-label', `Close ${info.name}`);
      // The index of the records comes first; then those of the fields.
      const building = indexed < 1 ? null : buildingText(session, file);
      const share =
        indexed < 1 ? Math.floor(indexed * 100) : Number(/(\d+)%$/.exec(building ?? '')?.[1] ?? 0);
      row.bar.style.width = share > 0 ? `${share}%` : '0';
      const state =
        indexed < 1
          ? `indexing ${share}%`
          : (building ?? `${shortCount(found)} records · ${formatBytes(info.size)}`);
      row.info.textContent = `${info.kind.toUpperCase()} · ${state}`;
    }
  }

  search.oninput = showListed;
  closeListed.onclick = () => closeFiles(session, matching());
  session.on('files session', showFiles);
  session.on('index indexes changes', showStates);
}

// ------------------------------------------------------------------ fields

function mountFields(session: Session): void {
  const list = $('fields');
  const count = $('field-count');
  const search = $('field-search') as HTMLInputElement;
  const card = fieldCard(session);

  function showFields(): void {
    card.close();
    const { place } = session;
    const profile = place?.profile ?? null;
    // Only an object with few members reports them. A larger one is profiled like a list.
    const isObject = Boolean(profile?.members);
    const wanted = search.value.trim().toLowerCase();
    const matches = (path: string) => path.toLowerCase().includes(wanted);

    const entries = isObject ? (profile?.members ?? []) : (profile?.fields ?? []);
    const items = isObject
      ? (profile?.members ?? []).flatMap((member, index) =>
          matches(member.key) ? [memberRow(member, index)] : [],
        )
      : (profile?.fields ?? []).filter((field) => matches(field.path)).map((field) => fieldRow(field));
    count.textContent = profile ? String(entries.length) : '';
    list.replaceChildren(...items);
    if (!place) return;
    if (items.length === 0) {
      list.append(h('li.side-note', {}, profile ? 'No matching field' : 'Reading a sample…'));
    }
    if (profile?.partly && !isObject)
      list.append(h('li.side-note', {}, 'Only a part of the fields is listed.'));
  }

  function row(name: string, badge: string, share: string, onclick: () => void): HTMLButtonElement {
    return h(
      'button.field',
      { type: 'button', onclick },
      h('span.path', {}, name),
      h(`span.type${badge === 'mix' ? '.mix' : ''}`, {}, badge),
      h('span.share', {}, share),
    );
  }

  function memberRow(member: Member, index: number): HTMLLIElement {
    const jump = () => session.goTo({ number: index + 1 });
    return h('li', {}, row(member.key, BADGES[member.type], '', jump));
  }

  function fieldRow(field: Field): HTMLLIElement {
    const types = field.types.filter(({ type }) => type !== 'null');
    const badge = types.length > 1 ? 'mix' : BADGES[types[0]?.type ?? 'null'];
    const exact = session.place?.profile?.whole ?? false;
    let share = '';
    if (field.presence < 1) share = exact ? formatPercent(field.presence) : formatShare(field.presence);
    const button = row(field.path, badge, share, () => insertPath(field.path));
    card.follow(button, field);
    return h('li', {}, button);
  }

  search.oninput = showFields;
  list.addEventListener('scroll', () => card.close());
  session.on('place profile files', showFields);
}

/** The card beside a field. It opens after a rest, and closes after a moment away. */
function fieldCard(session: Session) {
  let shown: HTMLElement | null = null;
  /** The field of the card that is shown. */
  let of: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const close = () => {
    clearTimeout(timer);
    shown?.remove();
    shown = null;
  };
  const leave = () => {
    clearTimeout(timer);
    timer = setTimeout(close, CARD_LEAVE);
  };

  function openNow(button: HTMLElement, field: Field): void {
    close();
    if (!button.isConnected) return;
    const el = h(
      'div.popover.field-card',
      { role: 'dialog', 'aria-label': `About ${field.path}`, tabIndex: -1 },
      ...content(session, field, close),
    );
    el.addEventListener('pointerenter', () => clearTimeout(timer));
    el.addEventListener('pointerleave', leave);
    el.addEventListener('focusout', (event) => {
      const next = event.relatedTarget as Node | null;
      if (next !== button && !el.contains(next)) leave();
    });
    el.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' && event.key !== 'ArrowLeft') return;
      event.preventDefault();
      event.stopPropagation();
      button.focus();
      close();
    });
    arrowKeys(el);
    shown = el;
    of = field.path;
    document.body.append(el);
    const at = button.getBoundingClientRect();
    // In a narrow window there is no room beside the sidebar: the card lies over the field.
    el.style.left = `${Math.max(8, Math.min(at.right + 6, window.innerWidth - el.offsetWidth - 8))}px`;
    el.style.top = `${Math.max(8, Math.min(at.top - 6, window.innerHeight - el.offsetHeight - 8))}px`;
  }

  function follow(button: HTMLButtonElement, field: Field): void {
    const enter = () => {
      clearTimeout(timer);
      timer = setTimeout(() => openNow(button, field), shown ? CARD_DELAY_AGAIN : CARD_DELAY);
    };
    button.addEventListener('pointerenter', enter);
    button.addEventListener('pointerleave', leave);
    button.addEventListener('focus', enter);
    button.addEventListener('blur', (event) => {
      // A click puts the path into the input and takes the focus there; a pointer
      // that rests on the field still gets its card.
      if (button.matches(':hover')) return;
      if (!shown?.contains(event.relatedTarget as Node | null)) leave();
    });
    button.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') close();
      if (event.key !== 'ArrowRight' || !shown) return;
      event.preventDefault();
      clearTimeout(timer);
      shown.focus();
    });
  }

  // The indexes can change while the card is open. Only their line is drawn again, and
  // only when it says something else: a button that has the focus keeps it.
  session.on('indexes session', () => {
    if (!shown || !of) return;
    const line = shown.querySelector<HTMLElement>('.card-index');
    const next = indexLine(session, of);
    if (line?.outerHTML === next?.outerHTML) return;
    const hadFocus = line?.contains(document.activeElement);
    if (!line) shown.append(next as HTMLElement);
    else if (next) line.replaceWith(next);
    else line.remove();
    if (!hadFocus) return;
    (next?.matches('button') ? next : shown).focus();
    // The browser has told that the focus left the card, which would close it.
    clearTimeout(timer);
  });

  return { close, follow };
}

/** Up to four suggestions of the field, and whether it is there when there are fewer than two. */
function conditionsOf({ path, inArray }: Field, suggestions: readonly Suggestion[]) {
  const found: (Suggestion | string)[] = suggestions
    .filter((each) => each.field === path && each.group !== 'values')
    .slice(0, CARD_CONDITIONS);
  if (found.length < 2) found.push(inArray ? `${path} is not null` : `exists(${path})`, `missing(${path})`);
  return found;
}

/** What the card says about the index of its field. `null`: nothing, and no element. */
function indexLine(session: Session, path: string): HTMLElement | null {
  const entry = indexEntry(session, path);
  entry?.classList.add('card-index');
  return entry;
}

/** What the card says. */
function content(session: Session, field: Field, close: () => void): HTMLElement[] {
  const place = session.place as Place;
  const { profile } = place;
  const exact = profile?.whole ?? false;
  const share = (value: number) => (exact ? formatPercent(value) : formatShare(value));
  const fact = (label: string, value: string) =>
    h('div.fact', {}, h('span', {}, label), h('span.mono', {}, value));
  const section = (title: string, parts: HTMLElement[]) =>
    parts.length > 0 ? [h('section', {}, h('h3', {}, title), ...parts)] : [];
  const example = (text: string, of: string) =>
    h(
      'button.example',
      {
        type: 'button',
        onclick: (event: MouseEvent) => {
          // The card goes, and the button with it: the focus goes to the filter.
          $('query').focus();
          close();
          void applyFilter(session, text, event.shiftKey);
        },
      },
      h('code', {}, cut(text, SHOWN)),
      h('span', {}, of),
    );

  const { numbers, format } = field;
  const about = numbers?.estimated ? '≈' : '';
  const facts: HTMLElement[] = numbers
    ? (
        [
          ['minimum', '', numbers.min],
          ['median', about, numbers.median],
          ['p95', about, numbers.p95],
          ['maximum', '', numbers.max],
        ] as const
      ).map(([label, sign, value]) => fact(label, sign + formatNumber(value)))
    : [];
  if (format) {
    const strings = field.types.find(({ type }) => type === 'string')?.share ?? 0;
    const of = strings < 1 ? 'of the strings ' : '';
    const sign = exact ? '' : '≈';
    facts.push(h('p.form-note', {}, `${sign}${formatPercent(format.share)} ${of}look like ${format.name}`));
  }
  const values = field.top
    .slice(0, CARD_VALUES)
    .map(({ value, share: of }) => example(`${field.path} == ${value}`, share(of)));
  const write = profile ? shareWriter(profile, totalOf(place)) : null;
  const conditions = conditionsOf(field, profile?.suggestions ?? []).map((each) =>
    typeof each === 'string' ? example(each, '') : example(each.text, write?.(each) ?? ''),
  );
  return [
    h('h2.mono', {}, field.path),
    ...section(
      'Types seen',
      field.types.map(({ type, share: of }) => fact(type, share(of))),
    ),
    ...section('In numbers', facts),
    ...section('Top values', values),
    ...section('Conditions', conditions),
    ...[indexLine(session, field.path)].filter((line) => line !== null),
  ];
}
