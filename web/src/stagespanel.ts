// The stages of the container on the screen, as a tree in the sidebar.

import type { RequestError } from './client.ts';
import { $, icon } from './dom.ts';
import { type Dialog, h, openDialog, openMenu, type Popover, type StrictItem, say, sayAs } from './doors.ts';
import type { Place } from './files.ts';
import { formatCount } from './format.ts';
import type { StageId } from './protocol/index.ts';
import type { Session } from './session.ts';
import { focusView, noRepeats, shownLabel, shownText } from './stagebar.ts';
import { belowOf, chainOf, rowsOf, type Shown, wayTo } from './stages.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as sidebar from './texts/sidebar.ts';
import * as texts from './texts/stages.ts';
import * as statusBar from './texts/status_bar.ts';
import { NARROW } from './topbar.ts';

/** So much of a label and of a filter goes into an element: a filter can have 1 MiB. */
const LABEL_SHOWN = 200;
const TITLE_SHOWN = 1_000;
/** Each level is indented so far, up to so many levels. */
const INDENT = 14;
const INDENT_LEVELS = 6;

/** The keys that change something: held, they do it once. `F10` with Shift is one more. */
const ONCE = new Set(['Enter', ' ', 'F2', 'e', 'E', 'Delete', 'ContextMenu']);

/** A row of the tree as it is to be. */
interface Row {
  stage: Shown;
  level: number;
  label: Text;
  title: Text;
  /** `null`: nothing is below it. */
  isOpen: boolean | null;
  /** Among the rows with the same parent. */
  position: number;
  size: number;
}

interface Parts {
  row: HTMLLIElement;
  twist: HTMLElement;
  label: HTMLElement;
  count: HTMLElement;
  more: HTMLButtonElement;
}

/** A menu or a dialog about a row: it does not outlive what it is about. */
interface About {
  place: Place;
  stage: Shown;
  chain: string;
  /** Called while the stage is there. */
  look(): void;
  close(): void;
}

const isNarrow = () => matchMedia(NARROW).matches;
const isShut = () => $('main').classList.contains('no-side');

/** The tree in the sidebar. */
export function mountStagesPanel(session: Session): { focus(): void } {
  const panel = $('stages-panel');
  const tree = $('stage-tree');
  const total = $('stage-count');

  /** What the user has closed, by container. It stays as long as the page is open. */
  const closed = new WeakMap<Place, Set<Shown>>();
  /** The elements of the rows of the place on screen, by their stage. */
  const elements = new Map<Shown, Parts>();
  let drawnPlace: Place | null = null;
  let drawnStage: Shown = null;
  /** The row that is in the tab order. */
  let at: Shown = null;
  let about: About | null = null;
  /** The stages that this tab is deleting. */
  const deleting = new WeakMap<Place, Set<StageId>>();

  const closedOf = (place: Place) => {
    let known = closed.get(place);
    if (known) return known;
    known = new Set();
    closed.set(place, known);
    return known;
  };
  const stageOf = (row: Element): Shown => {
    const { stage } = (row as HTMLElement).dataset;
    return stage === 'null' ? null : (Number(stage) as StageId);
  };
  const rowsNow = () => [...tree.children] as HTMLLIElement[];
  const rowAt = (stage: Shown) => elements.get(stage)?.row ?? null;

  // ------------------------------------------------------------ the drawing

  function rowsOfPlace(place: Place): Row[] {
    const { stages } = place;
    const shut = closedOf(place);
    const rows: Row[] = [];
    const noTooltip = data(''); // not a text: nothing
    const top: Row = {
      ...{ stage: null, level: 1, label: filterBar.allRecords, title: noTooltip, isOpen: !shut.has(null) },
      ...{ position: 1, size: 1 },
    };
    rows.push(top);
    /** The rows with one parent, to number them. */
    const siblings = new Map<Shown, Row[]>();
    /** The level of the closed row whose inside is left out. */
    let hidden = shut.has(null) ? 1 : Number.POSITIVE_INFINITY;
    for (const { stage, level, hasChildren } of rowsOf(stages)) {
      const depth = level + 1;
      if (depth > hidden) continue;
      hidden = Number.POSITIVE_INFINITY;
      const isOpen = hasChildren ? !shut.has(stage.id) : null;
      if (isOpen === false) hidden = depth;
      const row: Row = {
        ...{ stage: stage.id, level: depth, isOpen, position: 1, size: 1 },
        label: data(shownLabel(stages, stage, LABEL_SHOWN, true)),
        title: data(shownText(stage.rest ? filterBar.restOf(stage.text) : stage.text, TITLE_SHOWN)),
      };
      const parent = stage.parent ?? null;
      let group = siblings.get(parent);
      if (!group) {
        group = [];
        siblings.set(parent, group);
      }
      group.push(row);
      rows.push(row);
    }
    for (const group of siblings.values()) {
      for (const [index, row] of group.entries()) {
        row.position = index + 1;
        row.size = group.length;
      }
    }
    return rows;
  }

  function makeElement(stage: Shown): Parts {
    const twist = h('span.twist', { 'aria-hidden': 'true' }, icon('chevron'));
    const label = h('span.label');
    const count = h('span.count');
    const more = h(
      'button.icon-btn.more',
      {
        type: 'button',
        'aria-label': common.more,
        title: common.more,
        'aria-haspopup': 'menu',
        tabIndex: -1,
      },
      icon('more'),
    );
    // The blank keeps the label and the count two words, as in the name of the row.
    const blank = data(' '); // not a text: a blank
    const row = h('li.stage', { role: 'treeitem', tabIndex: -1 }, twist, label, blank, count, more);
    row.dataset.stage = String(stage);
    return { row, twist, label, count, more };
  }

  const write = (element: HTMLElement, text: Text) => {
    if (element.textContent !== text) say(element, text);
  };

  function writeCount(place: Place, stage: Shown): void {
    const element = elements.get(stage);
    if (!element) return;
    const count = session.stages.countOf(place, stage);
    write(element.count, count === null ? filterBar.countUnknown : data(formatCount(count)));
    const known = count === null ? texts.countNotKnown : statusBar.records(count);
    sayAs(element.row, 'aria-label', texts.rowName(known, element.label.textContent ?? ''));
  }

  function writeRow(place: Place, row: Row): HTMLLIElement {
    const element = elements.get(row.stage) ?? makeElement(row.stage);
    elements.set(row.stage, element);
    const { row: li, label, twist } = element;
    write(label, row.label);
    sayAs(li, 'title', row.title);
    li.style.paddingLeft = `${4 + INDENT * Math.min(row.level - 1, INDENT_LEVELS)}px`;
    li.setAttribute('aria-level', String(row.level));
    li.setAttribute('aria-posinset', String(row.position));
    li.setAttribute('aria-setsize', String(row.size));
    if (row.isOpen === null) li.removeAttribute('aria-expanded');
    else li.setAttribute('aria-expanded', String(row.isOpen));
    twist.classList.toggle('none', row.isOpen === null);
    if (row.stage === place.stage) li.setAttribute('aria-current', 'true');
    else li.removeAttribute('aria-current');
    writeCount(place, row.stage);
    return li;
  }

  /** The row that takes the focus of one that goes: the next one that stays, else the one above. */
  function heirOf(before: readonly Shown[], gone: Shown, stays: ReadonlySet<Shown>): Shown {
    const from = before.indexOf(gone);
    const next = before.slice(from + 1).find((stage) => stays.has(stage));
    if (next !== undefined) return next;
    return before.slice(0, from).findLast((stage) => stays.has(stage)) ?? null;
  }

  function look(): void {
    if (!about) return;
    const { place, stage, chain } = about;
    const isThere =
      place === session.place &&
      (stage === null ? place.stages.length > 0 : place.stages.some(({ id }) => id === stage)) &&
      JSON.stringify(chainOf(place.stages, stage)) === chain;
    if (isThere) about.look();
    else {
      const gone = about;
      about = null;
      gone.close();
    }
  }

  function draw(): void {
    // First, as closing gives the focus back to its row.
    look();
    const { place } = session;
    const focused = document.activeElement;
    const focusedRow =
      focused instanceof HTMLElement && tree.contains(focused) ? focused.closest('li') : null;
    const hadFocus = focusedRow ? stageOf(focusedRow) : undefined;
    const isOnMore = focused instanceof HTMLButtonElement;
    const before = rowsNow().map(stageOf);
    if (place !== drawnPlace) {
      elements.clear();
      tree.replaceChildren();
    }
    if (!place || place.stages.length === 0) {
      drawnPlace = place;
      elements.clear();
      tree.replaceChildren();
      panel.hidden = true;
      // The rows are gone, and the focus must not go with them.
      if (hadFocus !== undefined) focusView(session);
      return;
    }
    const isMoved = place !== drawnPlace || place.stage !== drawnStage;
    drawnPlace = place;
    drawnStage = place.stage;
    if (isMoved) {
      // The stage on screen is always there to be seen.
      const shut = closedOf(place);
      if (place.stage !== null) shut.delete(null);
      for (const { id } of wayTo(place.stages, place.stage).slice(0, -1)) shut.delete(id);
    }
    panel.hidden = false;
    write(total, data(formatCount(place.stages.length)));
    const rows = rowsOfPlace(place);
    const stays = new Set(rows.map(({ stage }) => stage));
    for (const [stage, { row }] of elements) {
      if (stays.has(stage)) continue;
      row.remove();
      elements.delete(stage);
    }
    for (const [index, row] of rows.entries()) {
      const li = writeRow(place, row);
      // What stands right is not moved: a row that moves loses the focus.
      if (tree.children[index] !== li) tree.insertBefore(li, tree.children[index] ?? null);
    }

    let focus: Shown | undefined;
    if (hadFocus !== undefined) focus = stays.has(hadFocus) ? hadFocus : heirOf(before, hadFocus, stays);
    if (focus !== undefined) at = focus;
    else if (isMoved) at = place.stage;
    if (!stays.has(at)) at = stays.has(place.stage) ? place.stage : null;
    setTabStop();
    if (isMoved) rowAt(place.stage)?.scrollIntoView?.({ block: 'nearest' });
    if (focus === undefined) return;
    const element = elements.get(focus);
    const target = isOnMore ? element?.more : element?.row;
    if (target && document.activeElement !== target) target.focus();
  }

  function counts(): void {
    const { place } = session;
    if (!place || place !== drawnPlace) return;
    for (const stage of elements.keys()) writeCount(place, stage);
  }

  function setTabStop(): void {
    for (const [stage, { row }] of elements) row.tabIndex = stage === at ? 0 : -1;
  }

  function focusRow(stage: Shown): void {
    const row = rowAt(stage);
    if (!row) return;
    at = stage;
    setTabStop();
    row.focus();
  }

  function setOpen(stage: Shown, isOpen: boolean): void {
    const { place } = session;
    if (!place) return;
    if (isOpen) closedOf(place).delete(stage);
    else closedOf(place).add(stage);
    draw();
  }

  // ------------------------------------------------------------ the actions

  /** In a narrow window the sidebar lies over the records: it goes when a stage is chosen. */
  function leaveSidebar(): void {
    if (!isNarrow() || isShut()) return;
    session.view.focus();
    $('toggle-side').click();
  }

  /** It, or one above it, is on its way to be deleted: nothing more is done to it. */
  function isGoing(id: Shown): boolean {
    const { place } = session;
    if (!place) return false;
    return wayTo(place.stages, id).some((one) => deleting.get(place)?.has(one.id));
  }

  /** Both who call it have looked at `isGoing`: a delete of this tab cannot start in between. */
  function sendRemove(id: StageId): void {
    const { place } = session;
    if (!place) return;
    const ids = deleting.get(place) ?? new Set();
    deleting.set(place, ids.add(id));
    void session.stages.remove(id).finally(() => ids.delete(id));
  }

  function show(stage: Shown): void {
    if (isGoing(stage)) return;
    leaveSidebar();
    void session.stages.show(stage);
  }

  function showRest(id: StageId): void {
    if (isGoing(id)) return;
    leaveSidebar();
    // Asked twice, it is made once all the same, and the later choice is the one that counts:
    // to hold the second one back would lose it when another way was chosen in between.
    void session.stages.showRest(id);
  }

  async function edit(id: StageId): Promise<void> {
    if (isGoing(id)) return;
    leaveSidebar();
    const from = document.activeElement;
    const { place } = session;
    await session.stages.edit(id);
    // The filter is typed in the bar. Who has gone elsewhere meanwhile is not called back.
    const { activeElement } = document;
    const isWaiting =
      activeElement === from || activeElement === document.body || tree.contains(activeElement);
    if (isWaiting && session.place === place && place?.editing === id) $('query').focus();
  }

  /** A dialog or a menu that goes gives the focus back, maybe into a sidebar that is closed now. */
  function leaveShut(): void {
    const { activeElement } = document;
    const isIn = activeElement === document.body || tree.contains(activeElement);
    if (isShut() && isIn) focusView(session);
  }

  function guard(id: StageId, dialog: Dialog, onLook: () => void = () => {}): void {
    const { place } = session;
    if (!place) return;
    const chain = JSON.stringify(chainOf(place.stages, id));
    about = { place, stage: id, chain, look: onLook, close: dialog.close };
  }

  function rename(id: StageId): void {
    const { place } = session;
    const stage = place?.stages.find((one) => one.id === id);
    if (!stage || isGoing(id)) return;
    const value = data(stage.name ?? ''); // not a text: the name of the stage
    const field = h('input.text-input', { value, autocomplete: 'off', spellcheck: false });
    const complaint = h('p.form-note.bad', { role: 'alert', hidden: true });
    let isSending = false;
    const dialog = openDialog({
      title: texts.renameTitle,
      onClose: leaveShut,
      body: h(
        'div.form',
        {},
        h('label', {}, h('span', {}, common.name), field),
        h('p.form-note', {}, texts.renameHint),
        complaint,
      ),
      actions: [
        { label: common.cancel },
        {
          label: common.rename,
          primary: true,
          run: () => {
            if (isSending) return false;
            isSending = true;
            complaint.hidden = true;
            session.stages.rename(id, field.value).then(dialog.close, (error: RequestError) => {
              isSending = false;
              say(complaint, error.message);
              complaint.hidden = false;
            });
            return false;
          },
        },
      ],
    });
    guard(id, dialog);
    noRepeats(dialog.el, ['Enter']);
    field.select();
  }

  function remove(id: StageId): void {
    const { place } = session;
    const stage = place?.stages.find((one) => one.id === id);
    if (!place || !stage || isGoing(id)) return;
    if (belowOf(place.stages, id).length === 0) {
      sendRemove(id);
      return;
    }
    const said = h('p');
    const tell = () => {
      const count = belowOf(place.stages, id).length;
      const gone = count === 1 ? texts.belowOne : texts.belowMany(count);
      write(said, count === 0 ? sidebar.fileStays : texts.goneThenFileStays(gone));
    };
    tell();
    const label = shownLabel(place.stages, stage, LABEL_SHOWN);
    const dialog = openDialog({
      onClose: leaveShut,
      title: texts.deleteTitle(label),
      body: h('div.form', {}, said),
      actions: [
        { label: common.cancel },
        { label: common.doDelete, primary: true, run: () => sendRemove(id) },
      ],
    });
    // The name must not reorder the sentence around it.
    const mark = data('?'); // not a text: punctuation
    dialog.el.querySelector('h2')?.replaceChildren(texts.deleteBefore, h('bdi', {}, data(label)), mark);
    guard(id, dialog, tell);
    noRepeats(dialog.el, ['Enter']);
  }

  function openStageMenu(anchor: Element, stage: Shown): void {
    const { place } = session;
    if (!place) return;
    const items: (StrictItem | '-')[] = [{ label: texts.show, run: () => show(stage) }];
    if (stage !== null) {
      items.push(
        { label: texts.renameAction, run: () => rename(stage) },
        { label: texts.editFilter, run: () => void edit(stage) },
        { label: texts.showRest, run: () => showRest(stage) },
        '-',
        // At once: the browser allows a write to the clipboard only inside the click.
        { label: texts.copyAsFilter, run: () => void session.stages.copyAsFilter(stage) },
        '-',
        { label: texts.deleteAction, run: () => remove(stage) },
      );
    }
    const popover: Popover = openMenu(anchor, items, {
      align: 'right',
      label: common.more,
      onClose: leaveShut,
    });
    noRepeats(popover.el);
    if (stage !== null) popover.el.querySelector('.item:last-child')?.classList.add('danger');
    const chain = JSON.stringify(chainOf(place.stages, stage));
    about = { place, stage, chain, look: () => {}, close: () => popover.close() };
  }

  // --------------------------------------------------- the pointer and keys

  tree.addEventListener('click', (event) => {
    const target = event.target as Element;
    const row = target.closest('li');
    if (!row) return;
    const stage = stageOf(row);
    if (target.closest('.twist:not(.none)')) {
      const isOpen = row.getAttribute('aria-expanded') === 'true';
      setOpen(stage, !isOpen);
      return;
    }
    focusRow(stage);
    const more = target.closest('.more');
    if (more) openStageMenu(more, stage);
    else show(stage);
  });

  tree.addEventListener('focusin', (event) => {
    const row = (event.target as Element).closest('li');
    if (!row) return;
    at = stageOf(row);
    setTabStop();
  });

  tree.addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.key === 'Escape') {
      if (!isNarrow() || isShut()) return;
      event.preventDefault();
      leaveSidebar();
      return;
    }
    if (event.repeat && (ONCE.has(event.key) || (event.shiftKey && event.key === 'F10'))) {
      event.preventDefault(); // on the button `More` it would press it again
      return;
    }
    const row = event.target as HTMLElement;
    // The keys of the button `More` are those of a button.
    if (row.tagName !== 'LI') return;
    const stage = stageOf(row);
    const rows = rowsNow();
    const index = rows.indexOf(row as HTMLLIElement);
    const go = (to: number) => {
      const next = rows[Math.min(rows.length - 1, Math.max(0, to))];
      if (next) focusRow(stageOf(next));
    };
    const expanded = row.getAttribute('aria-expanded');
    /** `All records` can only be shown. */
    const own = (run: (id: StageId) => void) => (stage === null ? undefined : () => run(stage));
    const keys: Record<string, (() => void) | undefined> = {
      ArrowUp: () => go(index - 1),
      ArrowDown: () => go(index + 1),
      Home: () => go(0),
      End: () => go(rows.length - 1),
      ArrowRight: () => {
        if (expanded === 'false') setOpen(stage, true);
        else if (expanded === 'true') go(index + 1);
      },
      ArrowLeft: () => {
        if (expanded === 'true') setOpen(stage, false);
        else {
          const level = Number(row.getAttribute('aria-level'));
          const up = rows
            .slice(0, index)
            .findLastIndex((one) => Number(one.getAttribute('aria-level')) < level);
          if (up >= 0) go(up);
        }
      },
      Enter: () => show(stage),
      ' ': () => show(stage),
      F2: own(rename),
      e: own((id) => void edit(id)),
      E: own((id) => void edit(id)),
      Delete: own(remove),
      ContextMenu: () => openStageMenu(row, stage),
      F10: event.shiftKey ? () => openStageMenu(row, stage) : undefined,
    };
    const run = Object.hasOwn(keys, event.key) ? keys[event.key] : undefined;
    if (!run) return;
    event.preventDefault();
    run();
  });

  session.on('stages place files', draw);
  session.on('count index disk', counts);
  draw();

  return {
    focus() {
      const { place } = session;
      if (!place || place.stages.length === 0) return;
      if (isShut()) $('toggle-side').click();
      draw();
      focusRow(at);
    },
  };
}
