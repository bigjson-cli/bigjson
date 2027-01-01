// The one floating group of actions. It follows the line under the pointer, else
// the current line. The data view handles everything else in a row.
import { conditionsFor, type Picked } from './conditions.ts';
import { $, h, icon, sayAs } from './dom.ts';
import { inFile, type LineKind, type LineRef, type Place } from './files.ts';
import { keyOf } from './folds.ts';
import { type Token, type TokenKind, tokensOf } from './jsontext.ts';
import { arrowKeys, closePopover, type MenuItem, openMenu, openPopover, togglePopover } from './layers.ts';
import { isOnPath, occurrenceOf } from './lines.ts';
import { pathText } from './paths.ts';
import type { Direction, OutlinePart, RecordId, SearchIn, Stub, ValuePath } from './protocol/index.ts';
import { nthOf, partsOf } from './render.ts';
import { focusSearch, searchInWords } from './searchbar.ts';
import { fieldOf, nameOf } from './searchfield.ts';
import type { Session } from './session.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as editing from './texts/editing.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as recordEditor from './texts/record_editor.ts';
import * as records from './texts/records.ts';
import * as suggestions from './texts/suggestions.ts';
import * as viewBar from './texts/view_bar.ts';
import type { Opened, Windows } from './windows.ts';

/** So many pixels at the end of a line are under the actions. It fades out there, too. */
const COVERED = 126;
/** So many pixels beside the actions belong to the scrollbar. */
const BESIDE = 18;
/** So long without scrolling before the actions come back. */
const SETTLE = 140;

/** Lines that stand for no value. */
const NO_VALUE: ReadonlySet<LineKind> = new Set([
  ...['waiting', 'more', 'gone', 'syntax-error', 'editor'],
] as LineKind[]);
/** Lines that only an array or object with something in it has. */
const FILLED: ReadonlySet<LineKind> = new Set(['open', 'close', 'folded', 'lazy']);

/** An item of the menu of a line. */
type RowItem = MenuItem & { isDanger?: true };

/** Lines of a record with something to unfold. In a line with a path it is a value inside. */
const UNFOLDS: ReadonlySet<LineKind> = new Set(['compact', 'open', 'close']);

const TOKEN = /\s*("(?:[^"\\]|\\.)*"?|[{}[\]:,]|[^\s{}[\]:,"]+)/y;

/**
 * Whether the value at a path in the text of a record is an array or object that
 * is not empty. When the text is cut behind its bracket, nobody knows: it counts as
 * filled. What is not in the text at all gives `false`.
 */
export function isFilled(text: string, path: ValuePath, isCut = false): boolean {
  let at = 0;
  const next = (): string => {
    TOKEN.lastIndex = at;
    const token = TOKEN.exec(text)?.[1] ?? '';
    at = token === '' ? text.length : TOKEN.lastIndex;
    return token;
  };
  /** Reads over the rest of the value that begins with `token`. */
  const skip = (token: string): void => {
    let depth = token === '{' || token === '[' ? 1 : 0;
    while (depth > 0) {
      const inner = next();
      if (inner === '') return;
      if (inner === '{' || inner === '[') depth += 1;
      if (inner === '}' || inner === ']') depth -= 1;
    }
  };

  let token = next();
  for (const step of path) {
    const isObject = token === '{';
    if (!isObject && token !== '[') return false;
    token = next();
    for (let position = 0; ; position++) {
      if (token === '' || token === '}' || token === ']') return false;
      let name: unknown = position;
      if (isObject) {
        try {
          name = JSON.parse(token);
        } catch {
          return false;
        }
        next(); // the colon
        token = next();
      }
      if (name === step) break;
      skip(token);
      if (next() !== ',') return false;
      token = next();
    }
  }
  if (token !== '{' && token !== '[') return false;
  const first = next();
  return first === '' ? isCut : first !== '}' && first !== ']';
}

/** A value of which only this is known. */
const partOf = ({ kind, children }: Pick<Stub, 'kind' | 'children'>): Picked => ({
  is: 'part',
  kind,
  children,
});
const isWhole = ({ kind, text, isCut }: Token) =>
  !isCut ||
  (kind === 'string' ? /^"(?:[^"\\]|\\.)*"$/s.test(text) : ['true', 'false', 'null'].includes(text));

/**
 * The value at a path, as it is written in a text or an outline. When it is in a
 * stub, or is one: the stub, and how many steps lead to it. Of a name that occurs
 * twice the last value counts.
 */
function valueIn(
  parts: string | readonly OutlinePart[],
  isCut: boolean,
  path: ValuePath,
): Picked | { stub: Stub; steps: number } | null {
  let found: ReturnType<typeof valueIn> = null;
  /** The array or object that is being read. */
  let opened: { token: Token; texts: string[]; hasStub: boolean } | null = null;
  for (const token of tokensOf(parts, isCut)) {
    const { kind, at, text } = token;
    if (opened) {
      opened.texts.push(text);
      if (kind === 'stub') opened.hasStub = true;
      if (kind !== 'close' || at !== opened.token.at) continue;
      if (!opened.hasStub) found = { is: 'text', text: opened.texts.join('') };
      opened = null;
    } else if (kind === 'stub') {
      if (isOnPath(at, path)) found = { stub: token.stub as Stub, steps: at.depth };
    } else if (at.depth !== path.length || !isOnPath(at, path)) {
      // another value
    } else if (kind === 'open') {
      opened = { token, texts: [text], hasStub: false };
      found = partOf({ kind: text === '[' ? 'array' : 'object', children: null });
    } else if (['string', 'number', 'bool', 'null'].includes(kind)) {
      found = isWhole(token) ? { is: 'text', text } : partOf({ kind: 'string', children: null });
    }
  }
  return found;
}

/** A value as it is known here, and how it is found by its path. */
export interface Found {
  /** `null`: it is behind the end of what is here. */
  readonly value: Picked | null;
  /** So many values stand at this path, because a name occurs more than once. A path names the last. */
  readonly times: number;
  /** A name on the way to it occurs more than once. */
  readonly isUnclear: boolean;
}

const VALUES: ReadonlySet<TokenKind> = new Set(['open', 'string', 'number', 'bool', 'null', 'stub']);

/** How many values stand at each step of a path. */
function countSteps(parts: string | readonly OutlinePart[], isCut: boolean, path: ValuePath): number[] {
  const counts: number[] = Array(path.length + 1).fill(0);
  for (const { kind, at } of tokensOf(parts, isCut)) {
    if (VALUES.has(kind) && isOnPath(at, path)) counts[at.depth] = (counts[at.depth] ?? 0) + 1;
  }
  return counts;
}

/** What is known here of a value. Nothing is asked of the server for it. */
export function findValue(session: Session, line: LineRef, path: ValuePath): Found {
  let times = 1;
  let isUnclear = false;
  const found = (value: Picked | null): Found => ({ value, times, isUnclear });
  const place = session.placeOf(line);
  const windows = place?.windows;
  const record = windows?.record(line.id);
  if (!windows || !record) return found(null);
  if (record.valid === false) return found({ is: 'broken' });
  if (line.kind === 'lazy' && line.path.length === 0) {
    const member = place?.profile?.members?.find(({ id }) => id === line.id);
    return found(partOf({ kind: 'array', children: member?.children ?? null }));
  }
  const readText = (parts: string | readonly OutlinePart[], isCut: boolean, steps: ValuePath) => {
    const counts = countSteps(parts, isCut, steps);
    times = Math.max(1, counts.at(-1) ?? 1);
    if (counts.slice(0, -1).some((count) => count > 1)) isUnclear = true;
    return valueIn(parts, isCut, steps);
  };
  const read = (opened: Opened, steps: ValuePath) => {
    if (opened.state === 'text') return readText(opened.text, opened.cut, steps);
    if (opened.state === 'outline') return readText(opened.outline.parts, opened.outline.cut, steps);
    return null;
  };
  // The lines of an open record were made from its opened text, so that is here.
  const isOpen = line.path.length > 0 || line.kind === 'open' || line.kind === 'close';
  let value = isOpen ? read(windows.opened(line.id), path) : readText(record.text, record.cut ?? false, path);
  let steps = path;
  while (value && 'stub' in value) {
    const { stub } = value;
    if (steps.length === value.steps && line.kind === 'stub') return found(partOf(stub));
    steps = steps.slice(value.steps);
    const inside = read(windows.opened(line.id, path.slice(0, path.length - steps.length)), steps);
    if (!inside) return found(partOf(stub));
    value = inside;
  }
  return found(value);
}

/** What `Edit` does with a value. */
export type Edits =
  /** A field in the line, with this text. */
  | { readonly as: 'field'; readonly text: string }
  /** Its text is not here as a whole: it is read first, and can be too long for a field. */
  | { readonly as: 'read' }
  /** The JSON editor of its record. */
  | { readonly as: 'record' }
  /** It says to zoom in. */
  | { readonly as: 'zoom' }
  /** The value is behind the end of what is here. */
  | { readonly as: 'unknown' };

/** Decides it for `Edit` itself, and for the menu, which has no second entry for the same. */
export function editsOf(session: Session, line: LineRef, path: ValuePath): Edits {
  if (line.kind === 'lazy') return { as: 'zoom' };
  const { value, times, isUnclear } = findValue(session, line, path);
  if (!value) return { as: 'unknown' };
  const isOther = occurrenceOf(line) !== times;
  const isPart = value.is === 'part' && value.kind !== 'string';
  const isFull = value.is === 'text' && /^[[{]/.test(value.text);
  if (value.is === 'broken' || isPart || isFull || isUnclear || isOther) return { as: 'record' };
  return value.is === 'text' ? { as: 'field', text: value.text } : { as: 'read' };
}

/** A value, and not a bracket of a list or object with something in it. */
function isValue(part: HTMLElement): boolean {
  if (!part.classList.contains('p')) return true;
  // With nothing between its brackets it is a value: they stand side by side.
  return part.nextElementSibling?.getAttribute('data-path') === part.dataset.path;
}

/** Where the name of a value in a closed record begins; without a name, the value. */
function startOf(value: HTMLElement): number {
  const name = value.previousElementSibling?.previousElementSibling;
  return name instanceof HTMLElement && name.classList.contains('k') ? name.offsetLeft : value.offsetLeft;
}

/**
 * Moves the text of a line that is not wrapped until a value in it can be seen. Of a value
 * that is wider than the line, the start is shown, with its name when that leaves it half of
 * the line. Not by scrolling: the browser would cut the text for the `…` first, and nothing
 * would be left to scroll to.
 */
function reveal(value: HTMLElement): void {
  const code = value.closest<HTMLElement>('.code');
  if (!code || code.closest('.wrap')) return;
  code.style.textIndent = '';
  const { offsetLeft, offsetWidth } = value;
  const room = code.clientWidth - COVERED;
  const beyond = offsetLeft + offsetWidth - room;
  if (beyond <= 0) return;
  const start = startOf(value);
  const most = offsetLeft - start > room / 2 ? offsetLeft : start;
  code.style.textIndent = `${-(offsetWidth > room ? most : beyond)}px`;
}

export function mountRowActions(session: Session): void {
  const viewport = $('viewport');
  let target: LineRef | null = null;
  /** A value picked inside a record that is shown on one line. */
  let picked: {
    line: LineRef;
    path: ValuePath;
    element: HTMLElement;
    /** Which of the parts of its line it is. */
    at: number;
    /**
     * The text of the line is moved for it. A click is on what can be seen already, so it is
     * so only when a key has moved the text before.
     */
    isRevealed: boolean;
  } | null = null;
  let settling: ReturnType<typeof setTimeout> | undefined;

  const search = h('button.icon-btn', { type: 'button' }, icon('search'));
  /** The field that the button names. Another record can stand in the row before it is drawn anew. */
  let namedField: SearchIn | null = null;
  const filter = h(
    'button.icon-btn',
    {
      type: 'button',
      'aria-label': records.filterByThis,
      title: records.filterByThis,
      'aria-haspopup': 'menu',
    },
    icon('filter'),
  );
  const copy = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': records.copyValue, title: records.copyValue },
    icon('copy'),
  );
  const restore = h('button.btn.restore', { type: 'button', hidden: true }, editing.restore);
  const more = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': common.more, title: common.more, 'aria-haspopup': 'menu' },
    icon('more'),
  );
  const group = h(
    'div.row-actions',
    { role: 'group', 'aria-label': records.lineActions, hidden: true },
    search,
    copy,
    filter,
    restore,
    more,
  );

  // `Space` and `Enter` press the button. For the records below they would be a page down.
  group.addEventListener('keydown', (event) => {
    if (event.key === ' ' || event.key === 'Enter') event.stopPropagation();
  });

  /** That of the line: several files can be in view, and their records have the same ids. */
  const placeNow = (): Place | null => (target ? session.placeOf(target) : session.place);
  const windows = (): Windows | null => placeNow()?.windows ?? null;
  const isSameRecord = (one: LineRef | undefined, other: LineRef): boolean =>
    one?.id === other.id && one.file === other.file;

  /** The value the actions are about: the picked one, else that of the line. */
  const pathOf = (line: LineRef): ValuePath =>
    line.kind === 'compact' && picked && isSameRecord(picked.line, line) ? picked.path : line.path;

  /** The field that a search from this line looks in. `null`: it is a whole record of a list. */
  function fieldNow(line: LineRef): SearchIn | null {
    const now = windows();
    return now && fieldOf(now.view.kind, pathOf(line), now.record(line.id)?.key);
  }

  const isMarkedDeleted = (line: LineRef | null): boolean =>
    line !== null && windows()?.record(line.id)?.state === 'deleted';

  function place(): void {
    const element = target && !settling && !session.view.waiting ? session.view.elementOf(target) : null;
    group.hidden = !element;
    if (!element) return;
    // Put in when first needed, and again when the data view has replaced the content.
    if (!group.isConnected) viewport.append(group);
    const isDeleted = isMarkedDeleted(target);
    search.hidden = isDeleted;
    namedField = target && fieldNow(target);
    const words = namedField ? searchInWords(nameOf(namedField)) : viewBar.searchRecord;
    for (const name of ['aria-label', 'title'] as const) sayAs(search, name, words);
    filter.hidden = isDeleted;
    restore.hidden = !isDeleted;
    // Beside the reason, the words `no longer matches` and the button of a long text, which stay seen.
    let notes = 0;
    // not a text: the classes of what stands beside a line
    for (const note of element.querySelectorAll<HTMLElement>('.why, .stray, .behind'))
      notes += note.offsetWidth;
    group.style.right = `${BESIDE + notes}px`;
    const view = viewport.getBoundingClientRect();
    const top = Math.max(0, element.getBoundingClientRect().top - view.top) - 2;
    group.style.top = `${top}px`;
    if (!element.closest('.wrap') || !coversPick()) return;
    // Below that line, or above it when it is the last one of the view.
    const { height } = group.getBoundingClientRect();
    const isRoom = top + 2 * height <= view.height;
    group.style.top = `${isRoom ? top + height : top - height}px`;
  }

  /** Whether the actions stand on a part of the picked value. Without `Wrap` its text is moved. */
  function coversPick(): boolean {
    const own = group.getBoundingClientRect();
    return [...(picked?.element.getClientRects() ?? [])].some(
      ({ right, top, bottom }) => right > own.left && top < own.bottom && bottom > own.top,
    );
  }

  function setTarget(line: LineRef | null): void {
    target = line && !NO_VALUE.has(line.kind) ? line : null;
    // Asks what stands above it, if nobody knows: the menu tells by that whether it is the first.
    // Not under a filter: that would search through the file.
    if (target && !placeNow()?.filter) windows()?.next(target.id, -1);
    place();
  }

  const current = () => session.view.current ?? session.place?.current ?? null;

  search.onclick = () => {
    if (!target) return;
    const text = placeNow()?.search ?? '';
    void session.setSearch(text, { isNow: true, searchIn: namedField });
    focusSearch();
  };

  filter.onclick = () => togglePopover(filter, openConditions);

  function openConditions(): void {
    if (!target) return;
    const path = pathOf(target);
    // What "Filter by this" is about: only what is here counts.
    const { value: picked } = findValue(session, target, path);
    const use = (text: string) => (event: MouseEvent) => {
      closePopover(false);
      session.view.focus(); // the button goes away with its line
      void session.useCondition(text, event.shiftKey);
    };
    const items = (picked ? conditionsFor(picked, path) : []).map((text) => {
      const condition = data(text); // not a text: syntax of a filter
      return h(
        'button.item',
        { type: 'button', role: 'menuitem', title: condition, onclick: use(text) },
        h('span.text.mono', {}, condition),
      );
    });
    const list = h(
      'div.menu',
      { role: 'menu' },
      items.length > 0
        ? h('p.menu-title', {}, filterBar.clickToUse)
        : h('p.empty-note', {}, records.clickValue),
      ...items,
    );
    arrowKeys(list);
    // As in every menu: Tab goes on from the button.
    list.addEventListener('keydown', (event) => {
      if (event.key === 'Tab') closePopover();
    });
    openPopover(filter, list, { cls: 'has-menu conditions', align: 'right', label: records.filterByThis });
  }

  copy.onclick = () => {
    if (!target) return;
    if (target.kind === 'lazy') session.tell(records.zoomToCopy);
    // Inside the click: the write to the clipboard has to start here.
    else session.copyValue(target.id, pathOf(target), 'value', ...inFile(target));
  };

  restore.onclick = () => {
    if (!target) return;
    session.view.focus(); // the button goes away
    session.editors?.editing.restore(target);
  };

  /** What changes a record. Off is what the server would refuse, and all of it while a save runs. */
  function changesOf(line: LineRef, path: ValuePath): RowItem[] {
    const view = windows()?.view;
    const record = windows()?.record(line.id);
    const rows = session.editors?.editing;
    if (!view || !record || !rows) return [];
    const now = placeNow();
    const isSaving = now !== null && session.changes.isSaving(now.file);
    const isDeleted = record.state === 'deleted';
    const isBroken = record.valid === false;
    const isInObject = view.kind === 'object';
    const edits = editsOf(session, line, path).as;
    const hasKey = path.length === 0 ? isInObject : typeof path.at(-1) === 'string';
    const item = (label: Text, isPossible: boolean, run: (line: LineRef) => void): MenuItem => ({
      label,
      disabled: isSaving || !isPossible,
      run() {
        session.view.focus(); // the button goes away with its line
        run(line);
      },
    });
    const rename = () => {
      const now = windows()?.record(line.id);
      // Of a record that is cut the text tells nothing of the names behind the cut: there it has to
      // be the same answer that brought it, and nothing newer may be known.
      const isSeen = !now?.cut || (!windows()?.isOutdated && windows()?.seenRev(line.id) === line.rev);
      // Which of several members with one name was clicked is known only of the text of before.
      if (now?.text === record.text && isSeen) rows.rename(line, path);
      else session.tell(recordEditor.menuOutdated);
    };
    // The value of the line or the picked one, as `Enter` does. Of a list that is too large for its
    // record it says to zoom in.
    const edit = {
      ...item(editing.edit, true, () => rows.edit(line, path, true)),
      // not a text: the name of a key
      hint: isSaving ? editing.saveFirst : data('Enter'),
    };
    // Only where `Edit` does something else, or nobody knows yet what it does.
    const hasRecord = edits !== 'record' && edits !== 'zoom';
    return [
      ...(isDeleted ? [] : [edit]),
      ...(!isDeleted && hasRecord ? [item(editing.editRecord, true, rows.editRecord)] : []),
      item(editing.renameKey, !isDeleted && hasKey, rename),
      ...(isAtStart(line.id) ? [item(editing.insertAbove, !isInObject, rows.insertAbove)] : []),
      item(editing.insertBelow, !isInObject, rows.insertBelow),
      item(editing.duplicateRecord, !isInObject && !isBroken && !isDeleted, rows.duplicate),
      isDeleted
        ? item(editing.restoreRecord, true, rows.restore)
        : { ...item(editing.deleteRecord, true, rows.remove), isDanger: true },
    ];
  }

  /** Nothing stands above it, also not hidden by a filter. */
  function isAtStart(id: RecordId): boolean {
    const isFirst = windows()?.record(id)?.number === 1;
    if (placeNow()?.filter && !isFirst) return false;
    const above = windows()?.next(id, -1);
    return above === 'end' || (above === 'pending' && isFirst);
  }

  /** Whether "Zoom in" leads somewhere from this value. */
  function canZoom(line: LineRef, path: ValuePath): boolean {
    if (FILLED.has(line.kind)) return true;
    if (line.kind === 'raw' || line.kind === 'value') return false;
    if (line.kind === 'stub') {
      const opened = windows()?.opened(line.id);
      return (
        opened?.state === 'outline' &&
        opened.outline.parts.some(
          (part) => typeof part !== 'string' && part.kind !== 'string' && keyOf(part.path) === keyOf(path),
        )
      );
    }
    // A closed record is not empty, or it would not fold.
    if (path.length === 0) return true;
    const record = windows()?.record(line.id);
    return record ? isFilled(record.text, path, record.cut) : false;
  }

  more.onclick = () => {
    const view = windows()?.view;
    if (!target || !view) return;
    const isPicked = target.kind === 'compact' && isSameRecord(picked?.line, target);
    // Kept as it is now: while the menu is open, the file can be read again or saved.
    const line = {
      ...session.changes.seen(target),
      ...(isPicked && picked && { nth: nthOf(picked.element) }),
    };
    const path = pathOf(line);
    // A member of an object is itself a field; a record of a list has no path.
    const key = view.kind === 'object' ? windows()?.record(line.id)?.key : undefined;
    const steps = key === undefined ? path : [key, ...path];
    const text = steps.length > 0 ? pathText(steps) : '';
    const shownPath = data(text); // not a text: a path
    const items: (RowItem | '-')[] = [
      { label: records.copyPath, hint: shownPath, disabled: text === '', run: () => session.copyText(text) },
      {
        label: records.copyRecord,
        disabled: line.kind === 'lazy' && line.path.length === 0,
        run: () => session.copyValue(line.id, [], 'json', ...inFile(line)),
      },
    ];
    const ofRecord = changesOf(line, path);
    if (ofRecord.length > 0) items.push('-', ...ofRecord);
    const views: MenuItem[] = [];
    if (path.length === 0 && UNFOLDS.has(line.kind)) {
      const unfold = () => {
        session.view.focus();
        session.toggleFold(line, true);
        session.view.sayCurrent?.();
      };
      const item: MenuItem = { label: records.unfoldFully, run: unfold };
      views.push(item);
    }
    if (canZoom(line, path)) {
      const zoomed: LineRef = {
        id: line.id,
        ...(line.file !== undefined && { file: line.file }),
        key: path === line.path ? line.key : keyOf(path),
        path,
        kind: line.kind,
        ...(line.rev !== undefined && { rev: line.rev }),
      };
      views.push({ label: suggestions.zoomIn, run: () => session.zoomIn(zoomed) });
    }
    const applied = placeNow()?.filter;
    if (applied) {
      const show = () => {
        session.view.focus();
        void session.showInContext(line);
      };
      const { text, search } = applied;
      const alone = search ? records.clearsSearch : records.clearsFilter;
      const hint = search && text ? records.clearsBoth : alone;
      views.push({ label: records.showInContext, hint, run: show });
    }
    if (views.length > 0) items.push('-', ...views);
    const menu = openMenu(more, items, { align: 'right', label: common.more });
    const buttons = menu.el.querySelectorAll('.item');
    const shown = items.filter((one): one is RowItem => one !== '-');
    buttons[shown.findIndex(({ isDanger }) => isDanger)]?.classList.add('danger');
  };

  function pick(line: LineRef, element: HTMLElement | null, isByKey = false): void {
    picked?.element.classList.remove('picked');
    const code = picked?.element.closest<HTMLElement>('.code');
    if (code && !(element && code.contains(element))) code.style.textIndent = '';
    const json = element?.dataset.path;
    const row = element?.closest('.row');
    if (!element || !json || !row) {
      picked = null;
      return;
    }
    const path = JSON.parse(json) as ValuePath;
    const isMoved = Boolean(element.closest<HTMLElement>('.code')?.style.textIndent);
    const at = partsOf(row).indexOf(element);
    picked = { line, path, element, at, isRevealed: isByKey || isMoved };
    element.classList.add('picked');
    if (isByKey) reveal(element);
  }

  /** A row that was drawn anew has another element for the value. */
  function pickAgain(): void {
    if (!picked || picked.element.isConnected) return;
    const { line, path, at, isRevealed } = picked;
    const row = session.view.elementOf(line);
    const part = row && partsOf(row)[at];
    if (part && part.dataset.path === keyOf(path)) pick(line, part, isRevealed);
  }

  /** Picks the next or the previous value of the current closed record. At the last one it stays. */
  function pickNeighbour(dir: Direction): boolean {
    const line = current();
    const row = line?.kind === 'compact' && !session.view.waiting ? session.view.elementOf(line) : null;
    if (!line || !row) return false;
    const parts = partsOf(row);
    // By its position: the row can have been drawn anew, and a name can occur twice. Without
    // `Wrap` the line can end before it by now.
    const isHere = isSameRecord(picked?.line, line);
    const from = picked && isHere ? Math.min(picked.at, parts.length) : dir > 0 ? -1 : parts.length;
    let at = from + dir;
    while (parts[at] && !isValue(parts[at] as HTMLElement)) at += dir;
    // At the end the same one again: it can be out of sight.
    const value = parts[at] ?? (isHere ? parts[from] : undefined);
    if (value) pick(line, value, true);
    setTarget(line);
    return true;
  }

  viewport.addEventListener('keydown', (event) => {
    const { key, target } = event;
    if (target !== viewport || event.metaKey || event.ctrlKey || event.altKey) return;
    if ((key === '.' || key === ',') && pickNeighbour(key === '.' ? 1 : -1)) event.preventDefault();
  });

  /** The menu was asked for by a key, and its line is not on the screen yet. */
  let isMenuWanted = false;
  /** The browser tells of the same key once more, to open a menu of its own. */
  let isMenuKey = false;

  function openMore(): void {
    clearTimeout(settling);
    settling = undefined;
    setTarget(current());
    isMenuWanted = target !== null && Boolean(group.hidden);
    if (isMenuWanted && target) session.view.showLine?.(target);
    else if (target) more.click();
  }

  viewport.addEventListener('keydown', (event) => {
    const { key, shiftKey, ctrlKey, altKey, metaKey } = event;
    isMenuKey = event.target === viewport && (key === 'ContextMenu' || (shiftKey && key === 'F10'));
    if (!isMenuKey || ctrlKey || altKey || metaKey) return;
    event.preventDefault();
    if (!session.view.waiting) openMore();
  });
  viewport.addEventListener('contextmenu', (event) => {
    if (isMenuKey) event.preventDefault();
    isMenuKey = false;
  });
  viewport.addEventListener('pointerdown', () => {
    isMenuKey = false;
  });

  viewport.addEventListener('pointermove', (event) => {
    const element = event.target as Element;
    if (element.closest('.row-actions') || (event as PointerEvent).buttons) return;
    const line = session.view.lineAt(element);
    if (line && (!target || !isSameRecord(target, line) || line.key !== target.key)) setTarget(line);
  });
  viewport.addEventListener('pointerleave', () => {
    if (!group.contains(document.activeElement)) setTarget(current());
  });
  viewport.addEventListener(
    'wheel',
    () => {
      clearTimeout(settling);
      settling = setTimeout(() => {
        settling = undefined;
        setTarget(current());
      }, SETTLE);
      place();
    },
    { passive: true },
  );
  viewport.addEventListener('click', (event) => {
    const element = event.target as Element;
    // The data view handles the parts that act.
    if (element.closest('.row-actions, [data-act]')) return;
    // A row that this click has expanded or collapsed is drawn anew, and its line is the current one.
    const line = session.view.lineAt(element);
    if (!line) return;
    pick(line, line.kind === 'compact' ? element.closest<HTMLElement>('[data-path]') : null);
    setTarget(line);
  });

  session.on('current', () => {
    const line = current();
    // The pick goes with its record, also when that is unfolded.
    if (picked && (!line || !isSameRecord(picked.line, line) || line.kind !== 'compact'))
      pick(picked.line, null);
    setTarget(line);
  });
  let width = 0;
  session.on('frame', () => {
    pickAgain();
    if (width !== viewport.clientWidth) {
      width = viewport.clientWidth;
      if (picked?.isRevealed) reveal(picked.element);
    }
    place(); // rows move and are drawn after the target is set
    if (!isMenuWanted || group.hidden) return;
    isMenuWanted = false;
    more.click();
  });
  session.on('place', () => {
    isMenuWanted = false;
    picked = null;
    setTarget(null);
  });
}
