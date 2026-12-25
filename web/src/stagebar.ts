// The chain above the filter bar, and the button that makes the filter a stage.
import { cut } from './completion.ts';
import { $, h } from './dom.ts';
import { formatCount } from './format.ts';
import { openMenu, type Popover } from './layers.ts';
import type { StageId } from './protocol/index.ts';
import type { Session } from './session.ts';
import { labelOf, type Shown, wayTo } from './stages.ts';

/** So much of a label and of a filter goes into an element: a filter can have 1 MiB. */
const LABEL_SHOWN = 200;
const TITLE_SHOWN = 1_000;

/** A part of the chain. */
interface Part {
  stage: Shown;
  label: string;
  /** `''`: none. */
  title: string;
  count: string;
}

const textOf = (count: number | null) => (count === null ? '…' : formatCount(count));

function partsOf(session: Session): Part[] {
  const { place } = session;
  if (!place || place.stages.length === 0) return [];
  const { stages } = place;
  const top: Part = { stage: null, label: 'All records', title: '', count: '' };
  const way = wayTo(stages, place.stage).map((one): Part => {
    const title = one.rest ? `The rest of ${one.text}` : one.text;
    return {
      stage: one.id,
      label: cut(labelOf(stages, one), LABEL_SHOWN),
      title: cut(title, TITLE_SHOWN),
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
  next.title = 'Make this filter a stage (N)';

  /** What is drawn, without the counts, which are written into it. */
  let drawn = '';
  /** The menu of the middle parts, and how its rows were made. */
  let menu: { popover: Popover; made: string } | null = null;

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
      h('span.count', {}, part.count),
    );
  }

  const separator = () => h('span.chain-sep', { 'aria-hidden': 'true' }, '›');

  function moreButton(hidden: readonly Part[]): HTMLButtonElement {
    const open = () => {
      const popover = openMenu(
        more,
        hidden.map((part) => ({
          label: part.label,
          hint: part.count,
          run: () => void session.stages.show(part.stage),
        })),
        { label: 'Stages between' },
      );
      menu = { popover, made: JSON.stringify(hidden) };
    };
    const more: HTMLButtonElement = h(
      'button.chain-part.chain-more',
      {
        type: 'button',
        'data-stage': 'more',
        'aria-haspopup': 'menu',
        'aria-label': `${formatCount(hidden.length)} more stages`,
        onclick: open,
      },
      '…',
    );
    return more;
  }

  function fill(parts: readonly Part[], isShort: boolean): void {
    const [top, ...rest] = parts;
    const items: HTMLElement[] = [];
    if (top) items.push(button(top));
    let tail = rest;
    if (isShort) {
      tail = rest.slice(-2);
      items.push(separator(), moreButton(rest.slice(0, -2)));
    }
    for (const part of tail) items.push(separator(), button(part));
    list.replaceChildren(...items);
  }

  /** `true` when nothing has to be drawn anew: only the counts may be other ones. */
  function writeCounts(parts: readonly Part[]): void {
    for (const element of list.querySelectorAll<HTMLElement>('button[data-stage]')) {
      const part = parts.find(({ stage }) => String(stage) === element.dataset.stage);
      const count = element.querySelector('.count');
      if (part && count && count.textContent !== part.count) count.textContent = part.count;
    }
  }

  function draw(isResized = false): void {
    const parts = partsOf(session);
    const made = JSON.stringify([currentStage(), parts.map(({ count: _, ...one }) => one)]);
    nav.hidden = parts.length === 0;
    // A menu of parts that are others now, or of another place, does not stay.
    if (menu && JSON.stringify(parts.slice(1, -2)) !== menu.made) closeMenu();
    if (made === drawn && !isResized) {
      writeCounts(parts);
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
    menu = null;
  }

  function redraw(parts: readonly Part[]): void {
    closeMenu(); // its button is drawn anew
    const focused = document.activeElement;
    const had = focused instanceof HTMLElement && list.contains(focused) ? focused.dataset.stage : null;
    list.classList.add('full');
    fill(parts, false);
    // With a top and two more, nothing is between them.
    if (parts.length > 3 && isTooWide()) fill(parts, true);
    list.classList.remove('full');
    if (had === null || had === undefined) return;
    if (nav.hidden) {
      $('viewport').focus();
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
    if (hadFocus && next.disabled) input.focus();
  }

  function showEditing(): void {
    const { place } = session;
    const edited: StageId | null = place?.editing ?? null;
    const stage = place?.stages.find(({ id }) => id === edited);
    const text =
      place && stage
        ? `Editing ${cut(labelOf(place.stages, stage), LABEL_SHOWN)} · Enter changes it, Esc leaves it`
        : '';
    if (note.textContent !== text) note.textContent = text;
  }

  next.onclick = () => void session.stages.next();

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
