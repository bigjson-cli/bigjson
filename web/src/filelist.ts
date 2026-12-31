// The list of the open files: which of them are in view, how many records of each match, and the
// menu of each (design of the simple view, section 7). It knows no session: `FileListHost` gives
// it what it shows, and gets what is clicked.
import {
  allInView,
  type Chosen,
  canJoin,
  viewAll as chooseAll,
  viewOnly as chooseOnly,
  toggle,
  touched,
  viewRange,
} from './chosen.ts';
import { h, icon, say, sayAs } from './dom.ts';
import { type MenuItem, openMenu } from './layers.ts';
import type { FileId } from './protocol/index.ts';
import type { Says } from './tallies.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as texts from './texts/files_in_view.ts';
import { countUnknown } from './texts/filter_bar.ts';
import { findFile, openFiles } from './texts/layout.ts';
import { hasChanges } from './texts/pending.ts';
import * as sidebar from './texts/sidebar.ts';

/** With more open files than this, they can be found by name. */
const FILES_WITHOUT_SEARCH = 20;

/** An open file as its row shows it. */
export interface ListedFile {
  readonly id: FileId;
  readonly name: string;
  readonly path: string;
  /** One that is an object is viewed on its own. */
  readonly isList: boolean;
  /** Its members are counted in place of records. */
  readonly isObject: boolean;
  readonly records: number;
  /** In bytes. */
  readonly size: number;
  /** In the place of records and size: how far an index is. */
  readonly state: Text | null;
  /** How far it is, from 0 to 100. */
  readonly share: number;
  readonly hasChanges: boolean;
}

/** A file of the session that is not open. */
export interface MissingOne {
  readonly path: string;
  readonly name: string;
  readonly reason: Text;
}

type Items = (MenuItem | '-')[];

export interface FileListHost {
  readonly files: readonly ListedFile[];
  readonly missing: readonly MissingOne[];
  readonly chosen: Chosen;
  /** The matches of a file; `null`: nothing narrows the list. */
  says(id: FileId): Says | null;
  /** The same for all files together. */
  readonly all: Says | null;
  /** Another choice, or another last click. It calls the function that `mountFileList` gave. */
  choose(next: Chosen): void;
  /** Says it in the status bar. */
  tell(text: Text): void;
  close(files: readonly FileId[]): void;
  /** The `+` at the end of the heading. */
  openFiles(): void;
  /** `button` has opened the menu. */
  menuOf(id: FileId, button: HTMLElement): Items;
  menuOfMissing(path: string): Items;
  /** The row with the focus has gone, and there is no other one. */
  emptyList(): void;
}

/** Billions are written short: the full number does not fit the sidebar. */
const recordsAndSize = (count: number, size: number): Text =>
  count >= 1e9
    ? sidebar.billionsAndSize(+(count / 1e9).toFixed(1), size)
    : sidebar.recordsAndSize(count, size);

/** What the box and the name of a row show. */
interface Shown {
  readonly name: Text;
  readonly path: Text | null;
  /** Where fewer than two files can be in view together, there is no box. */
  readonly hasBox: boolean;
  readonly isIn: boolean | 'mixed';
  readonly isAlone: boolean;
  /** What a click on the box does, or why it does nothing. */
  readonly boxHint: Text;
  readonly isOff: boolean;
  readonly nameHint: Text;
  readonly says: Says | null;
  readonly info: Text;
  readonly share: number;
  readonly hasChanges: boolean;
}

/** A row with a box and a name: a file, or all of them. */
class Row {
  readonly box: HTMLButtonElement;
  readonly pick: HTMLButtonElement;
  readonly name = h('span.of-file');
  readonly #changed = h('i.changed', {
    ...{ role: 'img', 'aria-label': hasChanges, title: hasChanges, hidden: true },
  });
  readonly #matches = h('small.matches');
  readonly #info = h('small.info');
  readonly #bar = h('i.progress');
  readonly item: HTMLElement;
  /** What stands there now: a row that is the same is not written again. */
  #now = '';

  constructor(item: HTMLElement, onBox: (event: MouseEvent) => void, onName: (event: MouseEvent) => void) {
    this.item = item;
    this.box = h(
      'button.tickbox',
      { type: 'button', role: 'checkbox', onclick: onBox },
      h('i.tick', {}, icon('check')),
    );
    this.pick = h(
      'button.pick.open',
      { type: 'button', onclick: onName },
      h('span.name', {}, this.name, this.#changed),
      this.#info,
    );
    item.append(this.box, this.pick, this.#bar);
  }

  show(shown: Shown): void {
    const now = JSON.stringify(shown);
    if (now === this.#now) return;
    this.#now = now;
    const { box, pick, item } = this;
    const { says, isIn, isAlone, isOff } = shown;
    say(this.name, shown.name);
    if (shown.path) sayAs(this.name, 'title', shown.path);
    this.#changed.hidden = !shown.hasChanges;
    this.#bar.style.width = shown.share > 0 ? `${shown.share}%` : '0px';
    say(this.#info, shown.info);
    box.hidden = !shown.hasBox;
    box.setAttribute('aria-checked', String(isIn));
    sayAs(box, 'title', shown.boxHint);
    sayAs(box, 'aria-label', shown.path ? texts.inViewName(shown.name) : texts.allInView);
    if (isOff) box.setAttribute('aria-disabled', 'true');
    else box.removeAttribute('aria-disabled');
    sayAs(pick, 'title', shown.nameHint);
    if (isAlone) pick.setAttribute('aria-current', 'true');
    else pick.removeAttribute('aria-current');
    item.classList.toggle('on', isIn === true);
    item.classList.toggle('nil', says?.is === 'known' && says.matched === 0);
    if (says) {
      say(this.#matches, wordsOf(says));
      this.#info.before(this.#matches);
    } else this.#matches.remove();
  }
}

function wordsOf(says: Says): Text {
  if (says.is === 'failed') return texts.notCounted;
  if (says.is !== 'known') return countUnknown;
  return says.matched === 0 ? texts.matched(0) : texts.matchesWithSize(says.matched, says.bytes);
}

const iconButton = (cls: 'more' | 'close', props: Parameters<typeof h>[1]) =>
  h(`button.icon-btn.row-button.${cls}`, { type: 'button', ...props }, icon(cls));

let named = 0;

/** A reader says `More` and the name of the file, which stands in `name`. */
const moreButton = (name: HTMLElement) => {
  const { more } = common;
  const button = iconButton('more', { 'aria-label': more, title: more, 'aria-haspopup': 'menu' });
  named += 1;
  Object.assign(name, { id: `listed-name-${named}` });
  Object.assign(button, { id: `listed-more-${named}` });
  button.setAttribute('aria-labelledby', `${button.id} ${name.id}`);
  return button;
};

interface FileRow {
  readonly row: Row;
  readonly close: HTMLElement;
}
interface MissingRow {
  readonly item: HTMLElement;
  readonly open: HTMLElement;
  readonly name: HTMLElement;
  readonly reason: HTMLElement;
}

/** Fills `root`. The answer is to be called whenever the host has something else to show. */
export function mountFileList(root: HTMLElement, host: FileListHost): () => void {
  const heading = h('h2');
  const search = h('input.field-search', {
    id: 'file-search',
    ...{ type: 'search', placeholder: findFile, 'aria-label': findFile },
    ...{ autocomplete: 'off', spellcheck: false, hidden: true },
  });
  const allRow = h('div.listed.all-files');
  const list = h('ul', { 'aria-label': sidebar.files });
  const closeListed = h('button.btn.close-listed', { id: 'close-listed', type: 'button', hidden: true });
  const noMatch = h('li.side-note', { hidden: true }, sidebar.noFile);
  root.classList.add('file-list');
  const add = h(
    'button.icon-btn',
    {
      id: 'add-file',
      type: 'button',
      'aria-label': openFiles,
      title: openFiles,
      onclick: () => host.openFiles(),
    },
    icon('plus'),
  );
  root.append(
    h('div.file-head', {}, h('div.head-row', {}, h('div', {}, heading, allRow), add), search),
    ...[list, closeListed],
  );

  const rows = new Map<FileId, FileRow>();
  /** By their path. */
  const gone = new Map<string, MissingRow>();
  /** The file that was in view alone at last. */
  let alone: FileId | null = null;

  // -------------------------------------------------------------- the choice

  function choose(next: Chosen): void {
    if (next !== host.chosen) host.choose(next);
  }

  /**
   * Where there are no boxes, Space and a click with a key on a name are a plain click that shows
   * the file, also to who listens above the list. It never leads back.
   */
  function showOne(id: FileId): void {
    const { files } = host.chosen;
    if (files.length !== 1 || files[0] !== id) rows.get(id)?.row.pick.click();
  }

  function toggleOne(id: FileId): void {
    const { files, chosen } = host;
    // One object says why in its box.
    if (!files.find((file) => file.id === id)?.isList) return;
    const next = toggle(chosen, id, files);
    if (!next) host.tell(texts.oneStays);
    choose(next ?? touched(chosen, id));
  }

  function clicked(id: FileId, event: MouseEvent, isBox: boolean): void {
    // The second click of two would lead back.
    if (event.detail > 1 && !isBox) return;
    const isMore = isBox || event.shiftKey || event.ctrlKey || event.metaKey;
    if (!isMore) choose(chooseOnly(host.chosen, id));
    else if (!canJoin(host.files)) showOne(id);
    else if (event.shiftKey) choose(viewRange(host.chosen, id, host.files));
    else toggleOne(id);
  }

  const clickedAll = (event: MouseEvent, isBox: boolean) => {
    if (event.detail > 1 && !isBox) return;
    choose(chooseAll(host.chosen, host.files));
  };
  const all = new Row(
    allRow,
    (event) => clickedAll(event, true),
    (event) => clickedAll(event, false),
  );

  // ---------------------------------------------------------------- the rows

  function makeRow(id: FileId): FileRow {
    const row = new Row(
      h('li.listed.file'),
      (event) => clicked(id, event, true),
      (event) => clicked(id, event, false),
    );
    const more = moreButton(row.name);
    more.onclick = () => openMenu(more, host.menuOf(id, more), { align: 'right', label: common.more });
    const close = iconButton('close', { title: common.close, onclick: () => host.close([id]) });
    row.item.append(more, close);
    return { row, close };
  }

  function makeMissing({ path, name: named }: MissingOne): MissingRow {
    const [name, reason] = [h('span.name'), h('small.reason')];
    const more = moreButton(name);
    const open = h('button.pick.missing-open', { type: 'button', 'aria-haspopup': 'menu' }, name, reason);
    for (const button of [open, more]) {
      button.onclick = () => openMenu(button, host.menuOfMissing(path), { label: data(named) });
    }
    return { item: h('li.listed.file.missing', {}, open, more), open, name, reason };
  }

  function showAll(): void {
    const { files, chosen } = host;
    const lists = files.filter(({ isList }) => isList);
    const sum = (of: 'records' | 'size') => lists.reduce((all, file) => all + file[of], 0);
    const isIn = allInView(chosen, files);
    const hint = isIn === true ? texts.back : texts.viewAll;
    all.show({
      ...{ name: texts.allFiles, path: null, hasBox: true, isIn, isAlone: false, isOff: false },
      ...{ boxHint: hint, nameHint: hint, says: host.all, share: 0, hasChanges: false },
      info: recordsAndSize(sum('records'), sum('size')),
    });
  }

  function showFile(file: ListedFile, inView: ReadonlySet<FileId>, hasBox: boolean): void {
    const { id, isList, isObject, state, share } = file;
    const counted = isObject ? sidebar.membersAndSize : recordsAndSize;
    const { before } = host.chosen;
    const { row, close } = rows.get(id) as FileRow;
    const isIn = inView.has(id);
    const isAlone = isIn && inView.size === 1;
    const hintOfBox = isAlone ? texts.oneStays : isIn ? texts.removeFromView : texts.addToView;
    const hintOfOne = before ? texts.backToFiles(before.length) : texts.isInView;
    row.show({
      ...{
        name: data(file.name),
        path: data(file.path),
        hasBox,
        isIn,
        isAlone,
        isOff: !isList,
        share,
      },
      boxHint: isList ? hintOfBox : texts.oneObject,
      nameHint: isAlone ? hintOfOne : texts.viewOnly,
      ...{ says: host.says(id), hasChanges: file.hasChanges },
      info: state ?? counted(file.records, file.size),
    });
    const label = sidebar.closeNamed(file.name);
    if (close.getAttribute('aria-label') !== label) sayAs(close, 'aria-label', label);
  }

  const place = (item: HTMLElement, at: number) => {
    if (list.children[at] !== item) list.insertBefore(item, list.children[at] ?? null);
  };

  function show(): void {
    const { files, missing, chosen } = host;
    const focus = document.activeElement;
    const before = listedItems();
    /** The place in the list of the row that had the focus and goes. */
    let focused = -1;
    /** The path of a missing file whose row had the focus and goes. */
    let lost: string | null = null;
    const paths = new Set(missing.map(({ path }) => path));
    for (const [path, { item }] of gone) {
      if (paths.has(path)) continue;
      if (item.contains(focus)) [focused, lost] = [before.indexOf(item), path];
      item.remove();
      gone.delete(path);
    }
    const ids = new Set(files.map(({ id }) => id));
    for (const [id, { row }] of rows) {
      if (ids.has(id)) continue;
      if (row.item.contains(focus)) focused = before.indexOf(row.item);
      row.item.remove();
      rows.delete(id);
    }

    const hasChoice = canJoin(files);
    if (!hasChoice && allRow.contains(focus)) focused = 0;
    if (heading.hidden !== hasChoice) heading.hidden = hasChoice;
    if (allRow.hidden === hasChoice) allRow.hidden = !hasChoice;
    const title = files.length === 1 ? texts.fileHeading : sidebar.files;
    if (heading.textContent !== title) say(heading, title);
    if (root.classList.contains('one') === hasChoice) root.classList.toggle('one', !hasChoice);

    const isMany = files.length > 1;
    if (root.classList.contains('several') !== isMany) root.classList.toggle('several', isMany);

    if (hasChoice) showAll();
    const inView = new Set(chosen.files);
    // A row is changed, never made again, so that the focus and a double click survive.
    files.forEach((file, at) => {
      if (!rows.has(file.id)) rows.set(file.id, makeRow(file.id));
      showFile(file, inView, hasChoice);
      place((rows.get(file.id) as FileRow).row.item, at);
    });
    missing.forEach((file, at) => {
      const row = gone.get(file.path) ?? makeMissing(file);
      gone.set(file.path, row);
      if (row.name.textContent !== file.name) say(row.name, data(file.name));
      if (row.reason.textContent !== file.reason) say(row.reason, file.reason);
      if (row.open.title !== file.path) sayAs(row.open, 'title', data(file.path));
      place(row.item, files.length + at);
    });
    place(noMatch, files.length + missing.length);
    showListed();

    const [only = null] = chosen.files.length === 1 ? chosen.files : [];
    if (only !== alone && only !== null) rows.get(only)?.row.item.scrollIntoView?.({ block: 'nearest' });
    alone = only;
    if (focused >= 0) refocus(focused, lost);
    // Without a box, its focus is that of the name beside it.
    else if (!hasChoice) [...rows.values()].find(({ row }) => row.box === focus)?.row.pick.focus();
  }

  /** The row with the focus has gone. */
  function refocus(at: number, lost: string | null): void {
    const listed = listedItems();
    // What was missing and is open now has the focus; else the file that is in view alone, or the
    // next one that is listed.
    const opened = lost === null ? undefined : host.files.find(({ path }) => path === lost);
    const [only, ...more] = host.chosen.files;
    const id = opened?.id ?? (lost === null && more.length === 0 ? only : undefined);
    const own = id !== undefined && rows.get(id)?.row.item;
    const next = own && listed.includes(own) ? own : (listed[at] ?? listed.at(-1));
    if (next) next.querySelector<HTMLElement>('.pick')?.focus();
    else if (search.hidden) host.emptyList();
    else search.focus();
  }

  const listedItems = () => [...list.querySelectorAll<HTMLElement>('.file')].filter(({ hidden }) => !hidden);

  // ------------------------------------------------------------- Find a file

  const isWanted = ({ name }: { name: string }) =>
    name.toLowerCase().includes(search.value.trim().toLowerCase());

  function showListed(): void {
    const { files, missing } = host;
    const isShort = files.length <= FILES_WITHOUT_SEARCH;
    if (search.hidden !== isShort) search.hidden = isShort;
    if (isShort) search.value = '';
    const [listed, found] = [files.filter(isWanted), missing.filter(isWanted)];
    const [ids, paths] = [new Set(listed.map(({ id }) => id)), new Set(found.map(({ path }) => path))];
    const items = [
      ...[...rows].map(([id, { row }]) => [row.item, !ids.has(id)] as const),
      ...[...gone].map(([path, { item }]) => [item, !paths.has(path)] as const),
      [noMatch, search.value.trim() === '' || listed.length + found.length > 0] as const,
    ];
    for (const [item, isHidden] of items) if (item.hidden !== isHidden) item.hidden = isHidden;
    const hadFocus = document.activeElement === closeListed;
    const isOff = search.value.trim() === '' || listed.length === 0;
    if (closeListed.hidden !== isOff) closeListed.hidden = isOff;
    if (!isOff) say(closeListed, sidebar.closeFiles(listed.length));
    if (!hadFocus || !isOff) return;
    if (!search.hidden) search.focus();
    else rows.get(host.chosen.files[0] ?? (files[0]?.id as FileId))?.row.pick.focus();
  }

  search.oninput = showListed;
  closeListed.onclick = () => host.close(host.files.filter(isWanted).map(({ id }) => id));

  // -------------------------------------------------------------------- keys

  /** The file of a name. `null`: it is another element, or `All files`. */
  const fileOf = (target: EventTarget | null) =>
    [...rows].find(([, { row }]) => row.pick === target)?.[0] ?? null;

  root.addEventListener('keydown', (event) => {
    // not a text: a selector of elements
    const button = (event.target as Element).closest<HTMLElement>('.tickbox, .pick');
    if (!button) return;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step !== undefined) {
      const kind = button.matches('.tickbox') ? '.tickbox' : '.pick';
      const column = [...root.querySelectorAll<HTMLElement>(kind)].filter((one) => !one.closest('[hidden]'));
      event.preventDefault();
      column.at((column.indexOf(button) + step) % column.length)?.focus();
    } else if (event.key.toLowerCase() === 'a' && (event.ctrlKey || event.metaKey) && !event.shiftKey) {
      event.preventDefault();
      if (canJoin(host.files) && allInView(host.chosen, host.files) !== true)
        choose(chooseAll(host.chosen, host.files));
    } else if (event.key === ' ') {
      const id = fileOf(button);
      if (id === null) return;
      event.preventDefault();
      if (event.repeat) return;
      if (canJoin(host.files)) toggleOne(id);
      else showOne(id);
    }
  });
  root.addEventListener('keyup', (event) => {
    // Firefox makes a click of it, also when the key that went down was used.
    if (event.key === ' ' && fileOf(event.target) !== null) event.preventDefault();
  });
  // A click with Shift would select the words between two rows.
  root.addEventListener('mousedown', (event) => {
    if (event.shiftKey && !(event.target instanceof HTMLInputElement)) event.preventDefault();
  });

  return show;
}
