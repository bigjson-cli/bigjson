// The popup of the filter: its frame, its two views of one draft, its foot, and `Apply`.
// What stands in the views and in the lists beside them is made by parts of their own.
import { codeField } from './codefield.ts';
import { cut } from './completion.ts';
import { icon, keyLabel } from './dom.ts';
import { h, openPopover, type Popover, say, toast } from './doors.ts';
import type { TabPlace } from './files.ts';
import type { DraftState, FilterDraft } from './filterdraft.ts';
import { filterLists } from './filterlists.ts';
import { wordsOf } from './filtertext.ts';
import { filterTree } from './filtertree.ts';
import type { ContainerPath } from './protocol/index.ts';
import { lineAndColumn } from './queryfield.ts';
import type { Session } from './session.ts';
import { data, type Text, told } from './text.ts';
import * as common from './texts/common.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as filterPopup from './texts/filter_popup.ts';
import * as layout from './texts/layout.ts';

/** So long an unfinished filter is not yet called an error, and an answer may take. */
const PATIENCE = 800;
/** So much of a message, and of a name in it, is shown. */
const SHOWN = 300;
/** The popup is so wide at most. */
const WIDTH = 920;
/** To both sides of the records, and below the button. */
const MARGIN = 8;
/** To the bottom of the records. */
const BOTTOM = 10;
/** The button of the bar. The bar says on it that the popup is open. */
const BUTTON = 'filter-button';

type View = 'code' | 'tree';

export interface FilterPopup {
  readonly isOpen: boolean;
  /** `field`: a new row for it, with the focus in its value. */
  open(options?: { field?: string }): void;
  /** The draft stays. */
  close(): void;
}

/** What the popup gives to its parts. Each part fills `host` and draws again when `changed` is called. */
export interface PopupPart {
  readonly host: HTMLElement;
  changed(): void;
  /** Gives the focus to its first box. */
  focus(): void;
  close(): void;
}

export interface PopupHost {
  readonly session: Session;
  readonly draft: FilterDraft;
  apply(): Promise<void>;
  showCode(): void;
}

/** Who makes what stands in the popup. */
export interface PopupParts {
  /** `field`: a new row for it, with the focus in its value. `onRow` is called when it is there. */
  tree(popup: PopupHost, options: { field?: string; onRow?: () => void }): PopupPart;
  /** The right side: its tabs and the list of the chosen one. */
  lists(popup: PopupHost): PopupPart;
}

/** What the foot says. */
interface Sentence {
  readonly text: Text | '';
  readonly tone: '' | 'error' | 'warn';
}

/** Why the server did not take a filter, and which text it was. */
interface Refusal {
  readonly text: string;
  readonly message: string;
  /** In this text. */
  readonly at: number | null;
  /** There was no connection: it counts until the server has read the text. */
  readonly isLost?: boolean;
}

interface Frame {
  readonly popover: Popover;
  close(): void;
  show(options: { field?: string }): void;
}

/** Those whose popup applies a filter now, and says in its foot why that did not go. */
const telling = new WeakSet<Session>();
/** Whether the popup looks after a notice of the session: then nobody else shows it. */
export const isToldInPopup = (session: Session): boolean => telling.has(session);

const PARTS: PopupParts = { tree: filterTree, lists: filterLists };

export function mountFilterPopup(session: Session, parts = PARTS): FilterPopup {
  let opened: Frame | null = null;

  function open(options: { field?: string } = {}): void {
    if (!session.place) return;
    if (opened) {
      opened.show(options);
      return;
    }
    opened = openFrame(session, parts, options, () => {
      opened = null;
      session.emit('filter');
    });
    session.emit('filter'); // the bar shows whether it is open
  }

  return {
    get isOpen() {
      return opened !== null;
    },
    open,
    close: () => opened?.close(),
  };
}

function openFrame(
  session: Session,
  parts: PopupParts,
  options: { field?: string },
  gone: () => void,
): Frame {
  const place = session.place as TabPlace;
  const draft = session.draftOf(place);
  const button = document.getElementById(BUTTON);

  let view: View = 'tree';
  let part: PopupPart | null = null;
  /** A field that was clicked and has no row yet: the text has an error, and is mended in Code first. */
  let wanted: string | undefined;
  /** The text that Code lays out when it is known, unless somebody types before. */
  let toLayOut: string | null = null;
  let refusal: Refusal | null = null;
  /** The newest `Apply` that is on its way. */
  let applying: { readonly text: string } | null = null;
  /** How many filters wait for their view. */
  let sending = 0;
  /** What was told meanwhile, in its order: nobody else shows it. */
  let kept: string[] = [];
  let isClosed = false;
  /** The words of the applied filter, when the session does not know them. */
  let asked: { filter: string; words: string } | null = null;
  let isAsking = false;
  /** Who waits until something is known of the draft. */
  let waiting: (() => void)[] = [];

  const popup: PopupHost = { session, draft, apply, showCode: () => showView('code') };

  // -------------------------------------------------------------- the frame

  const tabOf = (of: View, name: Text) =>
    h('button', { type: 'button', role: 'tab', id: `popup-${of}`, 'aria-controls': 'popup-edit' }, name);
  const tabs: Record<View, HTMLButtonElement> = {
    code: tabOf('code', filterPopup.code),
    tree: tabOf('tree', filterPopup.tree),
  };
  const tidy = h('button.btn', { type: 'button', title: filterPopup.tidyHint }, filterPopup.tidyUp);
  const cross = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': common.close, title: common.close, onclick: () => popover.close() },
    icon('close'),
  );
  const views = h('div.seg', { role: 'tablist', 'aria-label': filterPopup.view }, tabs.code, tabs.tree);
  const head = h('div.popup-head', {}, views, h('span.grow'), tidy, cross);
  const edit = h('div.popup-edit', { id: 'popup-edit', role: 'tabpanel' });
  const side = parts.lists(popup);
  const body = h('div.popup-body', {}, edit, h('div.popup-side', {}, side.host));
  const state = h('span.popup-state', { role: 'status' });
  const clear = h('button.btn', { type: 'button', onclick: empty }, filterPopup.clear);
  const key = h('kbd');
  const applyButton = h(
    'button.btn.primary',
    { type: 'button', onclick: () => void apply() },
    filterPopup.apply,
    key,
  );
  const foot = h('div.popup-foot', {}, state, clear, applyButton);

  const content = document.createDocumentFragment();
  content.append(head, body, foot);
  const popover = openPopover(button ?? h('i'), content, {
    ...{ cls: 'filter-popup', label: layout.filter, focus: false },
    // An `Esc` inside is for a list first: `pressed` gets what is left.
    // And a click on the files changes what is filtered, and not the filter.
    isKept: ({ type, target }) =>
      type === 'keydown'
        ? popover.el.contains(target as Node)
        : (target as Element).closest?.('#files') != null,
    onClose: closed,
  });
  const { el } = popover;

  /** Below the button, at the right edge of the records. */
  function position(): void {
    const records = document.getElementById('content')?.getBoundingClientRect();
    if (!records) return;
    const width = Math.min(WIDTH, records.width - 2 * MARGIN);
    const top = (button?.getBoundingClientRect().bottom ?? records.top) + MARGIN;
    el.style.width = `${width}px`;
    el.style.left = `${records.right - MARGIN - width}px`;
    el.style.top = `${top}px`;
    el.style.maxHeight = `${records.bottom - BOTTOM - top}px`;
  }

  // -------------------------------------------------------------- the views

  function showView(next: View, { field, isFocused = true }: { field?: string; isFocused?: boolean } = {}) {
    view = next;
    if (session.filterView !== view) session.setFilterView(view);
    part?.close();
    if (field !== undefined) wanted = field;
    const onRow = () => {
      wanted = undefined;
    };
    part =
      view === 'code'
        ? codeField(popup)
        : parts.tree(popup, wanted === undefined ? {} : { field: wanted, onRow });
    edit.replaceChildren(part.host);
    edit.setAttribute('aria-labelledby', tabs[view].id);
    for (const of of ['code', 'tree'] as const) {
      tabs[of].setAttribute('aria-selected', String(of === view));
      tabs[of].tabIndex = of === view ? 0 : -1;
    }
    tidy.hidden = view !== 'code';
    say(key, view === 'code' ? data(keyLabel('Enter')) : data('Enter')); // not a text: the names of keys
    toLayOut = view === 'code' ? draft.text : null;
    layOutOnce();
    showState();
    if (isFocused) part.focus();
  }

  /** Only when its answer is there: what is typed until then keeps the layout of who types. */
  function layOutOnce(): void {
    if (toLayOut === null) return;
    const isTyped = draft.text !== toLayOut;
    if (!isTyped && !draft.answer) return;
    toLayOut = null;
    if (!isTyped) void draft.layOut();
  }

  for (const of of ['code', 'tree'] as const) tabs[of].onclick = () => showView(of);
  views.addEventListener('keydown', (event) => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const next = view === 'code' ? 'tree' : 'code';
    showView(next, { isFocused: false });
    tabs[next].focus();
  });
  tidy.onclick = () => {
    void draft.layOut();
    part?.focus();
  };

  function empty(): void {
    void draft.setTree({ not: false, join: 'and', nodes: [] });
    part?.focus();
  }

  // --------------------------------------------------------------- the foot

  /** In Code a row that is not finished cannot be seen, and is no part of the text. */
  function stateNow(): DraftState {
    const { state: now, text, wrong } = draft;
    if (view === 'tree' || now.is !== 'unfinished') return now;
    if (!text.trim()) return { is: 'empty' };
    if (wrong) return { is: 'wrong', ...wrong };
    return draft.answer ? { is: 'right' } : { is: 'asking' };
  }

  /** `null`: not known yet. */
  function isApplied(): boolean | null {
    const text = place.applied.filter;
    if (draft.text.trim() === text) return true;
    if (!text || !draft.text.trim()) return false;
    if (place.known?.filter === text) return draft.isApplied(place.known.words);
    if (asked?.filter === text) return draft.isApplied(asked.words);
    void askWords(text);
    return null;
  }

  async function askWords(filter: string): Promise<void> {
    if (isAsking) return;
    isAsking = true;
    const list = session.place ?? place;
    const fields = { file: list.file.info.id, text: filter, cursor: 0 };
    const ask = (container: ContainerPath) => session.client.request('analyze', { ...fields, container });
    const answer = await session.ofList(list, ask).catch(() => null);
    isAsking = false;
    if (!answer || isClosed) return;
    asked = { filter, words: wordsOf(filter, answer.tokens) };
    showState();
  }

  /** Why the server has not read this text. `null`: nothing was refused. */
  const unread = (): string | null => (place.unread?.text === draft.text ? place.unread.message : null);

  /** `null`: not known yet. */
  function sentenceOf(now: DraftState): Sentence | null {
    if (refusal) return { text: withPlace(refusal.message, refusal.at), tone: 'error' };
    switch (now.is) {
      case 'asking': {
        const reason = unread();
        return reason === null ? null : { text: withPlace(reason, null), tone: 'error' };
      }
      case 'wrong': {
        // Of a row that is drawn, the place in the text says nothing.
        const isPlaced = now.end > 0 && (view === 'code' || !draft.tree);
        return { text: withPlace(now.message, isPlaced ? now.start : null), tone: 'error' };
      }
      case 'unfinished':
        return { text: missing(now.field, now.wants), tone: 'warn' };
      default: {
        const isSame = isApplied();
        if (isSame === null) return null;
        if (!isSame) return { text: filterPopup.notAppliedYet, tone: '' };
        return { text: now.is === 'empty' ? filterPopup.noFilter : filterPopup.applied, tone: '' };
      }
    }
  }

  function withPlace(message: string, at: number | null): Text {
    const said = shownOf(message);
    if (at === null) return told(said);
    const { line, column } = lineAndColumn(draft.text, at);
    return filterBar.atLineColumn(column, line, said);
  }

  let shown: Sentence = { text: '', tone: '' };
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** What the timer waits with, or what was told after it. */
  let held: string | null = null;
  /** The box was left, or `Apply` was wanted: nothing is held back any more. */
  let isImpatient = false;

  /** Said only when it is another sentence: it is read out. */
  function tell(sentence: Sentence): void {
    if (sentence.text !== shown.text) say(state, sentence.text);
    state.className = `popup-state ${sentence.tone}`.trim();
    el.classList.toggle('is-wrong', sentence.tone === 'error');
    shown = sentence;
  }

  /** A field with several lines has no `aria-expanded`: the list itself tells it for every box. */
  const isListOpen = (box: Element | null): boolean =>
    document.getElementById(box?.getAttribute('aria-controls') ?? '')?.hidden === false;

  const boxInUse = (): Element | null => {
    const active = document.activeElement;
    return active?.matches('input, textarea') && el.contains(active) ? active : null; // not a text: a selector
  };

  function showState(): void {
    const now = stateNow();
    if (now.is !== 'asking') {
      const isMissing = now.is === 'wrong' || now.is === 'unfinished';
      applyButton.disabled = isMissing;
      tidy.disabled = now.is === 'wrong';
    }
    clear.disabled = draft.state.is === 'empty';

    const sentence = sentenceOf(now);
    // Half a filter is no mistake while it is still being typed.
    const isAtEnd =
      now.is === 'wrong' &&
      now.end > 0 &&
      (now.start === now.end || now.start >= draft.text.trimEnd().length - 1);
    const isHalf = isAtEnd && !refusal && !isImpatient && boxInUse() !== null;
    const about = `${now.is} ${draft.text}`; // not a text: a key
    if (about !== held) stopWaiting();
    if (sentence && !isHalf) {
      stopWaiting();
      tell(sentence);
      return;
    }
    if (sentence && shown.tone !== 'error') tell({ text: filterPopup.notAppliedYet, tone: '' });
    if (held !== null) return;
    held = about;
    timer = setTimeout(function wait() {
      // An open list says already what may come next.
      if (sentence && isListOpen(boxInUse())) {
        timer = setTimeout(wait, PATIENCE);
        return;
      }
      if (sentence) tell(sentence);
      else {
        tell({ text: filterPopup.reading, tone: '' });
        // Once more: another question of this page may have ended this one.
        if (draft.state.is === 'asking') void draft.setText(draft.text);
      }
    }, PATIENCE);
  }

  function stopWaiting(): void {
    clearTimeout(timer);
    held = null;
  }

  // -------------------------------------------------------------- to apply it

  /** Until the server has said what the draft is. Not for ever: it can refuse the filter itself. */
  function known(): Promise<void> {
    if (stateNow().is !== 'asking') return Promise.resolve();
    return new Promise((resolve) => {
      waiting.push(resolve);
      setTimeout(resolve, PATIENCE);
    });
  }

  /** For another text a second `Apply` takes the place of the first. */
  async function apply(): Promise<void> {
    if (applying?.text === draft.text) return;
    const mine = { text: draft.text };
    applying = mine;
    /** Who has written on, or gone elsewhere, is not disturbed. */
    const isWanted = () => !isClosed && applying === mine && draft.text === mine.text;
    try {
      await known();
      if (!isWanted()) return;
      isImpatient = true;
      const now = stateNow().is;
      // Whether the text says what the tree shows, only its answer tells.
      if (now === 'asking' && draft.tree) {
        if (session.client.state !== 'open') {
          refusal = { text: mine.text, message: filterBar.notAppliedLost, at: null, isLost: true };
        }
        tell(sentenceOf(stateNow()) ?? { text: filterPopup.reading, tone: '' });
      } else if (now === 'wrong' || now === 'unfinished') showState();
      else await send(mine.text, isWanted);
    } finally {
      if (applying === mine) applying = null;
    }
  }

  async function send(text: string, isWanted: () => boolean): Promise<void> {
    // The same words in another layout are the same filter: no other view, and no second entry in Recent.
    const wanted = isApplied() ? place.applied.filter : text;
    refusal = null;
    sending += 1;
    telling.add(session);
    const isDone = await session.setFilter(wanted);
    sending -= 1;
    if (sending === 0 && !isClosed) telling.delete(session);
    const notices = kept;
    kept = [];
    // Why this filter was not applied was told last, and stands in the foot. The rest is told as always.
    const isOwn = !isDone && isWanted() && !place.refused;
    const notice = (isOwn && notices.pop()) || null;
    for (const one of notices) toast(told(one));
    if (!isWanted()) return;
    if (isDone) {
      popover.close(false);
      (document.getElementById(BUTTON) ?? document.getElementById('viewport'))?.focus();
      return;
    }
    const { refused } = place;
    const message = refused?.message ?? notice;
    // Without a reason another filter has taken its place.
    if (message !== null) {
      refusal = { text, message, at: refused?.start ?? null };
    }
    showState();
  }

  // --------------------------------------------------------------- the keys

  const isCommand = (event: KeyboardEvent) => (event.ctrlKey || event.metaKey) && !event.altKey;

  /**
   * The undo of a field knows only what was typed there, and would reach another field after it.
   * `true`: it was one of these keys.
   */
  function takeUndo(event: KeyboardEvent): boolean {
    const letter = event.key.toLowerCase();
    if (!isCommand(event) || (letter !== 'z' && letter !== 'y')) return false;
    event.preventDefault();
    void draft.undo(letter === 'y' || event.shiftKey);
    return true;
  }

  /** `Tab` stays in the popup: what comes behind it lies below it, where nobody sees the focus. */
  function goRound(event: KeyboardEvent): void {
    // not a text: a selector of elements
    const all = [...el.querySelectorAll<HTMLElement>('button, input, textarea, [tabindex]')];
    const stops = all.filter(
      (one) => one.tabIndex >= 0 && !one.matches(':disabled') && (one.checkVisibility?.() ?? true),
    );
    const [from, to] = event.shiftKey ? [stops[0], stops.at(-1)] : [stops.at(-1), stops[0]];
    const active = document.activeElement;
    if (active !== from && !(event.shiftKey && active === el)) return;
    event.preventDefault();
    to?.focus();
  }

  /** What nobody in the popup has taken. */
  function take(event: KeyboardEvent): void {
    event.stopPropagation(); // the keys of the page rest
    if (event.defaultPrevented || event.isComposing) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      popover.close();
    } else if (event.key === 'Enter' && isCommand(event) && !event.shiftKey) {
      event.preventDefault();
      if (!event.repeat) void apply();
    } else if (event.key === 'Tab' && !isCommand(event) && !event.altKey) {
      goRound(event);
    } else if (event.key.toLowerCase() === 's' && isCommand(event)) {
      event.preventDefault(); // the browser would save the page
    }
  }

  /**
   * An element with the focus that goes, or is switched off, leaves it on nothing. Then the keys
   * would be those of the page, and an undo would reach the pending changes.
   */
  function takeLost(event: KeyboardEvent): void {
    if (event.target !== document.body && event.target !== document.documentElement) return;
    el.focus({ preventScroll: true });
    if (event.key === 'Escape') return; // a card, or the popover, takes it
    event.stopPropagation();
    if (!takeUndo(event)) take(event);
  }

  el.addEventListener('keydown', takeUndo, { capture: true });
  el.addEventListener('keydown', take);
  window.addEventListener('keydown', takeLost, { capture: true });
  el.addEventListener(
    'beforeinput',
    (event) => {
      if (event.inputType !== 'historyUndo' && event.inputType !== 'historyRedo') return;
      event.preventDefault();
      void draft.undo(event.inputType === 'historyRedo');
    },
    { capture: true },
  );
  el.addEventListener(
    'input',
    () => {
      isImpatient = false;
    },
    { capture: true },
  );
  el.addEventListener('focusout', () => {
    isImpatient = true;
    if (!isClosed) showState();
  });

  // ------------------------------------------------------------- it changes

  function changed(): void {
    // Other files in view have the same filter. A list inside of a file has one of its own.
    if ((session.place as TabPlace | null)?.scope !== place.scope) {
      popover.close(false);
      return;
    }
    if (refusal && (refusal.text !== draft.text || (refusal.isLost && draft.answer))) refusal = null;
    showState(); // before the layout: the words of the applied filter are known now
    layOutOnce();
    part?.changed();
    side.changed();
    if (stateNow().is === 'asking') return;
    for (const resolve of waiting) resolve();
    waiting = [];
  }

  const stops = [
    session.on('filter place', changed),
    session.on('notice', () => {
      if (sending > 0 && session.notice !== null) kept.push(session.notice);
    }),
  ];
  window.addEventListener('resize', position);

  function closed(): void {
    isClosed = true;
    telling.delete(session);
    clearTimeout(timer);
    window.removeEventListener('resize', position);
    window.removeEventListener('keydown', takeLost, { capture: true });
    for (const stop of stops) stop();
    part?.close();
    side.close();
    gone();
    // It was opened by nothing that can have the focus.
    if (document.activeElement === document.body) document.getElementById(BUTTON)?.focus();
  }

  position();
  const show = ({ field }: { field?: string }) =>
    field === undefined ? part?.focus() : showView('tree', { field });
  showView(options.field === undefined ? session.filterView : 'tree', options);
  return { popover, close: () => popover.close(), show };
}

/** What is missing in a row. */
function missing(field: string, wants: 'field' | 'value' | 'other'): Text {
  if (wants === 'field') return filterPopup.chooseField;
  const name = shownOf(field);
  return wants === 'value' ? filterPopup.chooseValue(name) : filterPopup.chooseOther(name);
}

/**
 * A message can hold what was typed, or a name of the file: without what is no sign on the page,
 * and without what turns the direction of the text around.
 */
const shownOf = (message: string): string =>
  cut(message, SHOWN).replace(/[\p{Cc}\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu, '\ufffd');
