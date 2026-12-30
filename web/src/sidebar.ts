// The sidebar: the open files, the fields of the container on screen, and the
// card with the details of a field.
import { isHeld, mendOnce } from './banner.ts';
import { RequestError } from './client.ts';
import { cut } from './completion.ts';
import { $, icon } from './dom.ts';
import { type Dialog, h, openDialog, openMenu, type StrictItem, say, sayAs } from './doors.ts';
import type { FileTab, Place } from './files.ts';
import { applyFilter, insertPath } from './filterbar.ts';
import { formatNumber, formatPercent, formatShare } from './format.ts';
import { buildingOf, indexEntry } from './indexpanel.ts';
import { arrowKeys } from './layers.ts';
import { pickFile } from './openfiles.ts';
import type { Field, Member, MendHow, MissingFile, Suggestion, ValueType } from './protocol/index.ts';
import { askToDrop, dropChanges, reloadFile } from './saveas.ts';
import type { Session } from './session.ts';
import { isCopy } from './sessionspanel.ts';
import { shareWriter, totalOf } from './suggestbar.ts';
import { data, type Text, told } from './text.ts';
import * as common from './texts/common.ts';
import * as fileTexts from './texts/files.ts';
import * as filters from './texts/filters.ts';
import { hasChanges } from './texts/pending.ts';
import * as texts from './texts/sidebar.ts';
import * as statusBar from './texts/status_bar.ts';
import * as suggested from './texts/suggestions.ts';

const CARD_DELAY = 350; // ms of rest on a field before its card opens
const CARD_DELAY_AGAIN = 80; // the same, when a card is open already
const CARD_LEAVE = 200; // ms to get from the field to its card
const CARD_VALUES = 6;
const CARD_CONDITIONS = 4;
/** So much of a condition is shown. */
const SHOWN = 200;

/** With more open files than this, they can be found by name. */
const FILES_WITHOUT_SEARCH = 20;

const BADGES: Record<ValueType, Text> = {
  string: filters.typeStr,
  number: filters.typeNum,
  integer: filters.typeInt,
  boolean: filters.typeBool,
  array: filters.typeArr,
  object: filters.typeObj,
  null: filters.typeNull,
};

/** Billions are written short: the full number does not fit the sidebar. */
const recordsAndSize = (count: number, size: number): Text =>
  count >= 1e9 ? texts.billionsAndSize(+(count / 1e9).toFixed(1), size) : texts.recordsAndSize(count, size);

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

/**
 * What the question says about the indexes on fields that go with the files. Only
 * files that are in a session have any.
 */
function indexSentence(files: readonly FileTab[], indexed: readonly FileTab[]): Text {
  const size = indexed.reduce((sum, { info }) => sum + (info.indexes ?? 0), 0);
  if (files.length === 1) return texts.indexesOfFile(size);
  return texts.indexesOfSome(indexed.length, size);
}

/** What is lost with the files besides pending changes, and how that is asked. */
interface Question {
  title: Text;
  texts: HTMLElement[];
  label: Text;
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
      const { title, texts: lines, label, opened } = question;
      const dialog = openDialog({
        title,
        body: h('div.form', {}, ...(lost?.texts ?? []), ...lines),
        actions: [{ label: common.cancel }, { label, primary: true, run: yes }],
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
  const ask = (title: Text, lines: HTMLElement[], label: Text): Question => ({ title, texts: lines, label });
  const paragraph = (text: Text) => h('p', {}, text);
  const only = files.length === 1 ? files[0] : undefined;

  if (piped.length === 0) {
    const first = h('p');
    const after = only && isCopy(only.info) ? texts.copyDeletedToo : texts.fileStays;
    // Read each time it is written: the size can grow before the server has told the number.
    const size = () => only?.info.indexes ?? 0;
    if (!only) {
      return ask(
        texts.takeOutFiles(files.length),
        [paragraph(texts.filesStay(indexSentence(files, indexed)))],
        texts.takeOut,
      );
    }
    say(first, texts.indexesAndAfter(after, size()));
    const opened = (dialog: Dialog) => {
      // The list of files has their size only. Of a list of lines, the server tells the number.
      if (only.info.kind !== 'jsonl') return;
      session.client.request('index.list', { file: only.info.id, container: [] }).then(
        ({ fields }) => {
          if (!dialog.el.isConnected || fields.length === 0) return;
          const one = fields.length === 1;
          say(
            first,
            one
              ? texts.indexAndAfter(after, size())
              : texts.countIndexesAndAfter(after, fields.length, size()),
          );
        },
        () => {},
      );
    };
    return { ...ask(texts.takeOutFile(only.info.name), [first], texts.takeOut), opened };
  }

  const stops = piped.some(({ info }) => info.input === 'arriving');
  const others = files.length - piped.length;
  const sentences = indexed.length > 0 ? [paragraph(indexSentence(files, indexed))] : [];
  const stay = others === 1 ? texts.otherStays : texts.othersStay;
  if (piped.length === 1) {
    const { name } = (piped[0] as FileTab).info;
    return ask(
      others === 0 ? texts.closeFile(name) : texts.closeFileAndOthers(others, name),
      [
        paragraph(stops ? texts.stopsAndCopyGone(name) : texts.copyGone(name)),
        ...(others === 0 ? [] : [paragraph(stay)]),
        ...sentences,
      ],
      texts.closeAndDelete,
    );
  }
  const count = piped.length;
  return ask(
    others === 0 ? texts.closePiped(count) : texts.closePipedAndOthers(count, others),
    [...(stops ? [paragraph(texts.stopsReading)] : []), paragraph(texts.copiesGone), ...sentences],
    texts.closeAndDelete,
  );
}

/** Why a file of the session is not open, as the second line of its row says it. */
function reasonOf({ why, message }: MissingFile): Text {
  if (why === 'held') return texts.notOpened;
  if (why === 'link') return fileTexts.linkLeadsOut;
  if (why === 'not_found') return texts.notFound;
  if (why === 'no_permission') return texts.noPermission;
  if (why === 'outside_root') return texts.outsideRoot;
  return told(message);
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
  const noMatch = h('li.side-note', {}, texts.noFile);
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
    throw new RequestError('busy', texts.stillOpening);
  }

  function showMenu(row: MissingRow, anchor: HTMLElement): void {
    const { path } = row.file;
    openMenu(
      anchor,
      [
        { label: isHeld(row.file) ? texts.openMissing : common.tryAgain, run: () => tryMend(path, 'open') },
        { label: texts.findIt, run: () => pickFile(session, path, (found) => move(path, found)) },
        '-',
        { label: texts.takeOutOfSession, run: () => tryMend(path, 'remove') },
      ],
      { label: data(row.file.name) },
    );
  }

  function makeMissing(file: MissingFile): MissingRow {
    const name = h('span.name');
    const reason = h('span.reason');
    const open = h('button.missing-open', { type: 'button', 'aria-haspopup': 'menu' }, name, reason);
    const more = h(
      'button.icon-btn.row-button.more',
      { type: 'button', 'aria-label': common.more, title: common.more, 'aria-haspopup': 'menu' },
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
      { type: 'button', 'aria-label': common.more, title: common.more, 'aria-haspopup': 'menu' },
      icon('more'),
    );
    more.onclick = () => {
      const isLines = file.info.kind === 'jsonl';
      const items: (StrictItem | '-')[] = [
        {
          label: isLines ? texts.reopenJson : texts.reopenJsonl,
          run: () => reloadFile(session, file, isLines ? 'json' : 'jsonl'),
        },
      ];
      const others = session.files.filter((other) => other !== file);
      if (others.length > 0) {
        items.push('-', { label: texts.closeOthers, run: () => closeFiles(session, others) });
      }
      items.push('-', {
        label: texts.indexes,
        run: () => {
          session.activate(file);
          if (session.place && session.place.path.length > 0) session.zoomTo([]);
          // The panel closes when its key is pressed again, but never for a choice of a
          // menu: it knows one by the focus on the button of that menu.
          more.focus();
          to.openIndexes();
        },
      });
      openMenu(more, items, { align: 'right', label: common.more });
    };
    const close = h(
      'button.icon-btn.row-button.close',
      { type: 'button', title: common.close, onclick: () => closeFiles(session, [file]) },
      icon('close'),
    );
    return { item: h('li.file', {}, open, bar, more, close), open, name, info, changed, bar, close };
  }

  function showFiles(): void {
    const { files } = session;
    const missing = session.saved?.missing ?? [];
    say(count, data(String(files.length + missing.length)));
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
      say(row.name, data(file.name));
      say(row.reason, reasonOf(file));
      sayAs(row.open, 'title', data(file.path));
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
    // not a text: a selector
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
    say(closeListed, texts.closeFiles(listed.size));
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
      sayAs(row.open, 'title', data(info.path));
      say(row.name, data(info.name));
      row.changed.hidden = !session.canEdit || file.pending.count === 0;
      sayAs(row.close, 'aria-label', texts.closeNamed(info.name));
      // The index of the records comes first; then those of the fields.
      const building = indexed < 1 ? null : buildingOf(file);
      const share = indexed < 1 ? Math.floor(indexed * 100) : (building?.percent ?? 0);
      row.bar.style.width = share > 0 ? `${share}%` : '0';
      const state =
        indexed < 1 ? statusBar.indexingPercent(share) : (building?.text ?? recordsAndSize(found, info.size));
      say(row.info, texts.kindAndState(info.kind.toUpperCase(), state));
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
  /** The container and its fields that are listed. */
  let shown: { place: Place | null; profile: Place['profile'] } = { place: null, profile: null };

  /** The path of the field that has the focus, or whose card has it. */
  function focusedField(): string | null {
    const focused = document.activeElement;
    // not a text: a selector
    return (
      card.focused ?? (list.contains(focused) ? (focused?.querySelector('.path')?.textContent ?? null) : null)
    );
  }

  function showFields(): void {
    const { place } = session;
    const before = focusedField();
    if (place !== shown.place) card.close();
    // A file that grows has a new profile again and again: the card stays as long as its field.
    card.renew(() => listFields(place, before));
  }

  /** `before`: the path of the field that had the focus. */
  function listFields(place: Place | null, before: string | null): void {
    const profile = place?.profile ?? null;
    shown = { place, profile };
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
    say(count, profile ? data(String(entries.length)) : '');
    list.replaceChildren(...items);
    if (!place) return;
    if (items.length === 0) {
      list.append(h('li.side-note', {}, profile ? texts.noField : suggested.readingSample));
    }
    if (profile?.partly && !isObject) list.append(h('li.side-note', {}, texts.partly));
    if (before === null) return;
    // The rows are new ones. The field can be gone, too: then the next key is one of the page,
    // and no letter for a search. The list stays where the user has scrolled it to.
    const fields = [...list.querySelectorAll<HTMLElement>('.field')]; // not a text: a selector
    const same = fields.find((field) => field.querySelector('.path')?.textContent === before);
    // The focus in a card that stays is left there.
    if (!same || card.focused === null) (same ?? $('viewport')).focus({ preventScroll: true });
  }

  function row(name: Text, types: ValueType[], share: Text | null, onclick: () => void): HTMLButtonElement {
    const [type, ...others] = types;
    const isMixed = others.length > 0;
    return h(
      'button.field',
      { type: 'button', onclick },
      h('span.path', {}, name),
      h(`span.type${isMixed ? '.mix' : ''}`, {}, isMixed ? filters.typeMix : BADGES[type ?? 'null']),
      h('span.share', {}, share),
    );
  }

  function memberRow(member: Member, index: number): HTMLLIElement {
    const jump = () => session.goTo({ number: index + 1 });
    return h('li', {}, row(data(member.key), [member.type], null, jump));
  }

  function fieldRow(field: Field): HTMLLIElement {
    const types = field.types.map(({ type }) => type).filter((type) => type !== 'null');
    const exact = session.place?.profile?.whole ?? false;
    let share = '';
    if (field.presence < 1) share = exact ? formatPercent(field.presence) : formatShare(field.presence);
    const button = row(data(field.path), types, share === '' ? null : data(share), () =>
      insertPath(field.path),
    );
    card.follow(button, field);
    return h('li', {}, button);
  }

  search.oninput = showFields;
  list.addEventListener('scroll', () => card.close());
  session.on('place profile', showFields);
  session.on('files', () => {
    // Told also for a file that grows, or whose indexes do. The fields are the same then.
    const { place } = session;
    if (place !== shown.place || (place?.profile ?? null) !== shown.profile) showFields();
  });
}

/** A field that is listed. */
interface Row {
  button: HTMLButtonElement;
  field: Field;
}

/** The card beside a field. It opens after a rest, and closes after a moment away. */
function fieldCard(session: Session) {
  let shown: HTMLElement | null = null;
  /** The field of the card that is shown. */
  let of: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** The fields that are listed, by their paths. */
  const rows = new Map<string, Row>();
  /** The rows are drawn anew: what the browser tells of the focus then is nobody's doing. */
  let isHeld = false;

  const close = () => {
    clearTimeout(timer);
    shown?.remove();
    shown = null;
  };
  const leave = () => {
    if (isHeld) return;
    clearTimeout(timer);
    timer = setTimeout(close, CARD_LEAVE);
  };
  const enter = (path: string) => {
    if (isHeld) return;
    clearTimeout(timer);
    // Its row can be a new one, under a pointer that rests.
    if (shown?.isConnected && of === path) return;
    timer = setTimeout(() => openNow(path), shown ? CARD_DELAY_AGAIN : CARD_DELAY);
  };

  function openNow(path: string): void {
    close();
    const row = rows.get(path);
    if (!row?.button.isConnected) return;
    const { button, field } = row;
    const el = h(
      'div.popover.field-card',
      { role: 'dialog', 'aria-label': texts.about(field.path), tabIndex: -1 },
      ...content(session, field, close),
    );
    el.addEventListener('pointerenter', () => clearTimeout(timer));
    el.addEventListener('pointerleave', leave);
    el.addEventListener('focusout', (event) => {
      const next = event.relatedTarget as Node | null;
      if (next !== rows.get(path)?.button && !el.contains(next)) leave();
    });
    el.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' && event.key !== 'ArrowLeft') return;
      event.preventDefault();
      event.stopPropagation();
      rows.get(path)?.button.focus();
      close();
    });
    arrowKeys(el);
    shown = el;
    of = field.path;
    document.body.append(el);
    // In a narrow window there is no room beside the sidebar: the card lies over the field.
    const { right } = button.getBoundingClientRect();
    el.style.left = `${Math.max(8, Math.min(right + 6, window.innerWidth - el.offsetWidth - 8))}px`;
    setTop(el, button);
  }

  /** Beside its field, and as a whole in the window. */
  function setTop(card: HTMLElement, button: HTMLElement): void {
    const { top } = button.getBoundingClientRect();
    card.style.top = `${Math.max(8, Math.min(top - 6, window.innerHeight - card.offsetHeight - 8))}px`;
  }

  /** What the card says by the newest profile. The focus stays at its button, if it had one. */
  function drawAgain(card: HTMLElement, { button, field }: Row): void {
    const next = content(session, field, close);
    const textOf = (parts: Iterable<Element>) => [...parts].map((part) => part.outerHTML).join('');
    if (textOf(next) === textOf(card.children)) return;
    const buttons = () => [...card.querySelectorAll('button')];
    const at = buttons().indexOf(document.activeElement as HTMLButtonElement);
    card.replaceChildren(...next);
    setTop(card, button); // it can be higher now
    if (at >= 0) (buttons()[at] ?? card).focus({ preventScroll: true });
  }

  /** Runs `draw`, which lists the fields anew. The card is that of the new row then, if there is one. */
  function renew(draw: () => void): void {
    isHeld = true;
    rows.clear();
    draw();
    const row = of === null ? undefined : rows.get(of);
    if (shown && row) drawAgain(shown, row);
    else if (shown) close();
    isHeld = false;
  }

  function follow(button: HTMLButtonElement, field: Field): void {
    rows.set(field.path, { button, field });
    button.addEventListener('pointerenter', () => enter(field.path));
    button.addEventListener('pointerleave', leave);
    button.addEventListener('focus', () => enter(field.path));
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

  return {
    close,
    follow,
    renew,
    /** The field of the card, when the focus is in it. */
    get focused(): string | null {
      return shown?.contains(document.activeElement) ? of : null;
    },
  };
}

/** Up to four suggestions of the field, and whether it is there when there are fewer than two. */
function conditionsOf({ path, inArray }: Field, suggestions: readonly Suggestion[]) {
  const found: (Suggestion | string)[] = suggestions
    .filter((each) => each.field === path && each.group !== 'values')
    .slice(0, CARD_CONDITIONS);
  // not a text: these two are filters, in the syntax of the language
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
  const share = (value: number) => data(exact ? formatPercent(value) : formatShare(value));
  const fact = (label: Text, value: Text) =>
    h('div.fact', {}, h('span', {}, label), h('span.mono', {}, value));
  const section = (title: Text, parts: HTMLElement[]) =>
    parts.length > 0 ? [h('section', {}, h('h3', {}, title), ...parts)] : [];
  const example = (text: string, of: Text | null) =>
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
      h('code', {}, data(cut(text, SHOWN))),
      h('span', {}, of),
    );

  const { numbers, format } = field;
  const about = numbers?.estimated ? '≈' : '';
  const facts: HTMLElement[] = numbers
    ? (
        [
          [filters.minimum, '', numbers.min],
          [filters.median, about, numbers.median],
          [filters.p95, about, numbers.p95],
          [filters.maximum, '', numbers.max],
        ] as const
      ).map(([label, sign, value]) => fact(label, data(sign + formatNumber(value))))
    : [];
  if (format) {
    const strings = field.types.find(({ type }) => type === 'string')?.share ?? 0;
    const sign = exact ? '' : '≈';
    const like = strings < 1 ? texts.stringsLookLike : texts.lookLike;
    const part = data(`${sign}${formatPercent(format.share)}`); // not a text: a sign and a number
    facts.push(h('p.form-note', {}, like(format.name, part)));
  }
  const values = field.top
    .slice(0, CARD_VALUES)
    .map(({ value, share: of }) => example(`${field.path} == ${value}`, share(of)));
  const write = profile ? shareWriter(profile, totalOf(place)) : null;
  const conditions = conditionsOf(field, profile?.suggestions ?? []).map((each) =>
    typeof each === 'string' ? example(each, null) : example(each.text, data(write?.(each) ?? '')),
  );
  return [
    h('h2.mono', {}, data(field.path)),
    ...section(
      texts.typesSeen,
      field.types.map(({ type, share: of }) => fact(data(type), share(of))),
    ),
    ...section(texts.inNumbers, facts),
    ...section(texts.topValues, values),
    ...section(texts.conditions, conditions),
    ...[indexLine(session, field.path)].filter((line) => line !== null),
  ];
}
