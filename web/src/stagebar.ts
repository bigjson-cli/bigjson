// The chain above the filter bar, and the button that makes the filter a stage.
import { cut } from './completion.ts';
import { $ } from './dom.ts';
import { h, openMenu, say, sayAs } from './doors.ts';
import { formatCount } from './format.ts';
import type { Popover } from './layers.ts';
import type { Stage, StageId } from './protocol/index.ts';
import type { Session } from './session.ts';
import { labelOf, type Shown, wayTo } from './stages.ts';
import { data, type Text } from './text.ts';
import * as filterBar from './texts/filter_bar.ts';
import { NARROW } from './topbar.ts';

/** So much of a label and of a filter goes into an element: a filter can have 1 MiB. */
const LABEL_SHOWN = 200;
const TITLE_SHOWN = 1_000;

/** What a reader takes for one sign: a letter with its accents, or a family that is one picture. */
const signs = new Intl.Segmenter();

/** As `cut`, but between two signs. A sign that is longer than all of it is cut through. */
function cutSigns(text: string, length: number): string {
  if (text.length <= length) return text;
  const at = signs.segment(text).containing(length)?.index ?? 0;
  return at > 0 ? `${text.slice(0, at)}…` : cut(text, length);
}

/**
 * A name or a filter as it stands on the page: cut, and without what is no sign there or
 * turns the direction of the text around it. The marks `U+061C`, `U+200E` and `U+200F`
 * stay, as names in Arabic or Hebrew hold them: they act only inside the part that they are
 * in, so where a name stands in a sentence it is isolated from the rest of it.
 */
export const shownText = (text: string, length: number): string =>
  cutSigns(text, length)
    .replace(/[\t\n\r]/g, ' ')
    .replace(/[\p{Cc}\u2028-\u202e\u2066-\u2069]/gu, '\ufffd');

/** A name of marks and spaces alone would be an empty place that nobody can see or click. */
const isBlankName = ({ name }: Stage): boolean =>
  name !== undefined && !/[^\s\p{Default_Ignorable_Code_Point}]/u.test(name);

const unnamed = (stage: Stage): Stage => {
  if (!isBlankName(stage)) return stage;
  const { name: _, ...others } = stage;
  return others;
};

/**
 * `labelOf` as it stands on the page. A name with nothing to see counts as no name, here
 * only: the stage keeps it.
 */
export function shownLabel(stages: readonly Stage[], stage: Stage, length: number, isInTree = false): string {
  const seen = stages.some(isBlankName) ? stages.map(unnamed) : stages;
  return shownText(labelOf(seen, unnamed(stage), isInTree), length);
}

/**
 * A key that is held presses nothing here again: what it presses changes something. A held
 * Space presses a button only when it is let go; where a field is inside, it is left to type.
 */
export function noRepeats(element: Element, keys: readonly string[] = ['Enter', ' ']): void {
  element.addEventListener('keydown', (event) => {
    const { key, repeat } = event as KeyboardEvent;
    if (repeat && keys.includes(key)) event.preventDefault();
  });
}

/** For the focus of something that goes. Without a file it is the button that opens one. */
export function focusView(session: Session): void {
  if (session.active) session.view.focus();
  else $('empty-open').focus();
}

/** A part of the chain. */
interface Part {
  stage: Shown;
  label: Text;
  /** `''`: none. */
  title: Text | '';
  count: Text | '';
}

/** The parts that go into the menu when there is no room. */
const middleOf = (parts: readonly Part[]) => parts.slice(1, -2);
/** What of parts stays the same while they are counted. */
const namesOf = (parts: readonly Part[]) => JSON.stringify(parts.map(({ count: _, ...one }) => one));

const textOf = (count: number | null): Text =>
  count === null ? filterBar.countUnknown : data(formatCount(count));

function partsOf(session: Session): Part[] {
  const { place } = session;
  if (!place || place.stages.length === 0) return [];
  const { stages } = place;
  // not a text: the part for all records has no tooltip and no count of its own
  const top: Part = { stage: null, label: filterBar.allRecords, title: '', count: '' };
  const way = wayTo(stages, place.stage).map((one): Part => {
    const title = one.rest ? filterBar.restOf(one.text) : one.text;
    return {
      stage: one.id,
      label: data(shownLabel(stages, one, LABEL_SHOWN)),
      title: data(shownText(title, TITLE_SHOWN)),
      count: '',
    };
  });
  return [top, ...way].map((part) => ({
    ...part,
    count: textOf(session.stages.countOf(place, part.stage)),
  }));
}

/** The chain, the button "Next stage", and `Ctrl Enter` in the bar. */
export function mountStageBar(session: Session, signal: AbortSignal): void {
  const nav = $('stage-chain');
  const list = h('div.chain-parts');
  const note = h('span.chain-editing', { role: 'status' });
  const next = $('next-stage') as HTMLButtonElement;
  const input = $('query') as HTMLInputElement;
  nav.replaceChildren(list, note);
  sayAs(next, 'title', filterBar.makeStage);

  /** What is drawn, without the counts, which are written into it. */
  let drawn = '';
  /** The menu of the middle parts, and of which parts it was made. */
  let menu: { popover: Popover; made: string } | null = null;
  /** The button `…`. It stays the same element, so that its menu can stay open. */
  const more: HTMLButtonElement = h(
    'button.chain-part.chain-more',
    { type: 'button', 'data-stage': 'more', 'aria-haspopup': 'menu', onclick: () => openMiddle() },
    filterBar.middleStages,
  );
  noRepeats(nav);
  noRepeats(next);

  const currentStage = (): Shown => session.place?.stage ?? null;

  function button(part: Part): HTMLButtonElement {
    return h(
      'button.chain-part',
      {
        type: 'button',
        'data-stage': String(part.stage),
        ...(part.title && { title: part.title }),
        ...(part.stage === currentStage() && { 'aria-current': 'true' }),
        onclick: () => void session.stages.show(part.stage),
      },
      h('span.label', {}, part.label),
      h('span.count', {}, data(part.count)),
    );
  }

  // not a text: the sign between two stages
  const separator = () => h('span.chain-sep', { 'aria-hidden': 'true' }, data('›'));

  function openMiddle(): void {
    const hidden = middleOf(partsOf(session));
    const popover = openMenu(
      more,
      hidden.map((part) => ({
        label: part.label,
        ...(part.count !== '' && { hint: part.count }),
        run: () => void session.stages.show(part.stage),
      })),
      {
        label: filterBar.stagesBetween,
        onClose: () => {
          menu = null;
        },
      },
    );
    noRepeats(popover.el);
    menu = { popover, made: namesOf(hidden) };
  }

  function fill(parts: readonly Part[], isShort: boolean): void {
    const [top, ...rest] = parts;
    const items: HTMLElement[] = [];
    if (top) items.push(button(top));
    let tail = rest;
    if (isShort) {
      tail = rest.slice(-2);
      sayAs(more, 'aria-label', filterBar.moreStages(middleOf(parts).length));
      items.push(separator(), more);
    }
    for (const part of tail) items.push(separator(), button(part));
    list.replaceChildren(...items);
  }

  /** `true` when nothing has to be drawn anew: only the counts may be other ones. */
  function writeCounts(parts: readonly Part[]): void {
    for (const element of list.querySelectorAll<HTMLElement>('button[data-stage]')) {
      const part = parts.find(({ stage }) => String(stage) === element.dataset.stage);
      const count = element.querySelector('.count');
      if (part && count && count.textContent !== part.count) say(count, part.count);
    }
    const hints = menu?.popover.el.querySelectorAll('.hint') ?? [];
    for (const [index, hint] of [...hints].entries()) {
      const count = middleOf(parts)[index]?.count;
      if (count !== undefined && hint.textContent !== count) say(hint, count);
    }
  }

  function draw(isResized = false): void {
    const parts = partsOf(session);
    const made = JSON.stringify([currentStage(), parts.map(({ count: _, ...one }) => one)]);
    nav.hidden = parts.length === 0;
    // A menu of parts that are others now, or of another place, does not stay.
    if (menu && namesOf(middleOf(parts)) !== menu.made) closeMenu();
    writeCounts(parts); // of what stands now, also in an open menu
    if (made === drawn && !isResized) {
      // The count of a part can make it wider.
      if (list.querySelector('.chain-more') === null && isTooWide()) redraw(parts);
      return;
    }
    drawn = made;
    redraw(parts);
  }

  const isTooWide = () => nav.scrollWidth > nav.clientWidth;

  /** It gives the focus back to its button. */
  function closeMenu(): void {
    menu?.popover.close();
  }

  function redraw(parts: readonly Part[]): void {
    const focused = document.activeElement;
    const isInMenu = menu?.popover.el.contains(focused) ?? false;
    let had = focused instanceof HTMLElement && list.contains(focused) ? focused.dataset.stage : null;
    if (isInMenu) had = 'more';
    list.classList.add('full');
    fill(parts, false);
    // With a top and two more, nothing is between them.
    if (parts.length > 3 && isTooWide()) fill(parts, true);
    list.classList.remove('full');
    if (!list.contains(more)) closeMenu(); // there is room for all of them now
    if (had === null || had === undefined || (isInMenu && menu)) return;
    if (nav.hidden) {
      focusView(session);
      return;
    }
    const buttons = [...list.querySelectorAll<HTMLElement>('button')];
    const successor = buttons.find((one) => one.dataset.stage === had) ?? buttons.at(-1);
    successor?.focus();
  }

  function showNext(): void {
    const { place } = session;
    const hadFocus = document.activeElement === next;
    next.disabled = !place || place.editing !== null || place.draft.trim() === '';
    // A button that is off cannot keep the focus. The next filter is typed in the bar.
    if (!hadFocus || !next.disabled) return;
    if (session.active) input.focus();
    else focusView(session);
  }

  function showEditing(): void {
    const { place } = session;
    const edited: StageId | null = place?.editing ?? null;
    const stage = place?.stages.find(({ id }) => id === edited);
    const parts =
      place && stage
        ? [
            filterBar.editing,
            h('bdi', {}, data(shownLabel(place.stages, stage, LABEL_SHOWN))),
            filterBar.editingKeys,
          ]
        : [];
    // Written only when it is another text: it would be read out again.
    const text = parts.map((part) => (typeof part === 'string' ? part : part.textContent)).join('');
    if (note.textContent !== text) note.replaceChildren(...parts);
  }

  next.onclick = () => void session.stages.next();

  // `N` is handled elsewhere, after this. A field takes each repeat.
  document.addEventListener(
    'keydown',
    (event) => {
      // not a text: a selector of elements
      const isField = (event.target as Element).matches?.('input, textarea, select, [contenteditable]');
      if (event.repeat && event.key.toLowerCase() === 'n' && !isField) event.preventDefault();
    },
    { capture: true, signal },
  );

  // A narrower window closes the sidebar, and the focus must not stay in it.
  matchMedia(NARROW).addEventListener(
    'change',
    () => {
      const isInTree = $('stages-panel').contains(document.activeElement);
      if (isInTree && $('main').classList.contains('no-side')) focusView(session);
    },
    { signal },
  );

  // Before the bar, which would apply the filter and nothing else.
  $('query-box').addEventListener(
    'keydown',
    (event) => {
      if (event.target !== input || event.key !== 'Enter' || event.isComposing) return;
      if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey) return;
      // With the list of completions open, `Enter` takes one, whatever is held with it.
      if (input.getAttribute('aria-expanded') === 'true') return;
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat) return;
      // As after `Enter`: no list of completions is to come for this text.
      input.dispatchEvent(new FocusEvent('blur'));
      void session.stages.next();
    },
    { capture: true },
  );

  session.on('stages filter place files', () => {
    draw();
    showEditing();
    showNext();
  });
  session.on('count index disk', () => draw());
  if (typeof ResizeObserver === 'function') {
    let width = -1;
    const observer = new ResizeObserver(() => {
      if (nav.clientWidth === width) return;
      width = nav.clientWidth;
      draw(true);
    });
    observer.observe(nav);
    signal.addEventListener('abort', () => observer.disconnect?.());
  }
  draw();
  showNext();
}
