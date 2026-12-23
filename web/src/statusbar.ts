// The status bar, and "Go to".
import { $, h } from './dom.ts';
import type { Place } from './files.ts';
import { formatBytes, formatCount, formatPercent, plural } from './format.ts';
import { closePopover, openPopover, togglePopover } from './layers.ts';
import type { GoTarget, Session } from './session.ts';

export interface StatusBar {
  /** Opens "Go to", or closes it. Nothing without a file. */
  goTo(): void;
}

/** What was typed into "Go to"; `null` when it makes no sense. */
export function parseTarget(input: string): GoTarget | null {
  const clean = input
    .trim()
    .toLowerCase()
    .replace(/[,\s_]/g, '');
  if (clean === 'first') return 'first';
  if (clean === 'last' || clean === '100%') return 'last';
  const [, number, percent] = /^(\d+(?:\.\d+)?)(%?)$/.exec(clean) ?? [];
  if (number === undefined) return null;
  if (percent) return Number(number) > 100 ? null : { fraction: Number(number) / 100 };
  if (number.includes('.')) return null;
  return { number: Math.min(Number(number), Number.MAX_SAFE_INTEGER) };
}

export function mountStatusBar(session: Session): StatusBar {
  const format = $('st-format');
  const records = $('st-records');
  const size = $('st-size');
  const index = $('st-index');
  const position = $('st-position') as HTMLButtonElement;

  const waitingText = h('span');
  const cancel = h('button', { type: 'button', onclick: () => session.stopGoing() }, 'Cancel');
  const waiting = h('span.st-group.going', { hidden: true, role: 'status' });
  position.closest('.statusbar')?.querySelector('.grow')?.before(waiting);

  const isObject = () => session.place?.windows?.view.kind === 'object';

  /** The number of records in the container on screen, as far as it is known. */
  function total(): number | null {
    const { active, place } = session;
    if (!active || !place) return null;
    const known = place.windows?.view.records;
    if (known !== null && known !== undefined) return known;
    if (place.path.length === 0) return active.found;
    return place.found > 0 ? place.found : null;
  }

  /** How far the index of a container inside the file is. Its end is not always known before. */
  function inside(place: Place): string {
    const view = place.windows?.view;
    if (view && view.records !== null) return 'indexed';
    if (view?.end === null || view?.end === undefined || view.end <= view.start) return 'indexing';
    const share = Math.min(1, place.reached / (view.end - view.start));
    return `indexing ${Math.floor(share * 100)}%`;
  }

  function showFacts(): void {
    const { active, place } = session;
    const info = active?.info;
    format.textContent = info?.kind.toUpperCase() ?? '';
    size.textContent = info ? formatBytes(info.size) : '';
    const count = total();
    records.textContent = count === null ? '' : plural(count, isObject() ? 'member' : 'record');
    if (!active || !place) index.textContent = '';
    else if (place.path.length === 0) {
      index.textContent = active.indexed < 1 ? `indexing ${Math.floor(active.indexed * 100)}%` : 'indexed';
    } else index.textContent = inside(place);
  }

  function showPosition(): void {
    const top = session.active ? session.view.top : null;
    let text = '';
    if (top) {
      const { number, estimate } = top.record;
      const word = isObject() ? 'member' : 'record';
      let at = '';
      if (number !== null) at = `${word} ${formatCount(number)} · `;
      else if (estimate !== undefined) at = `${word} ≈${formatCount(estimate)} · `;
      text = `${at}${formatPercent(top.fraction)}`;
    }
    position.textContent = text;
  }

  function showGoing(): void {
    const { going } = session;
    waiting.hidden = !going;
    if (going) waitingText.textContent = `Looking for record ${formatCount(going.number)}…`;
    // Gone, not only hidden: an empty status bar has no text at all.
    waiting.replaceChildren(...(going ? [waitingText, cancel] : []));
  }

  function openGoTo(): void {
    const input = h('input.text-input', {
      placeholder: '1204331, 60%, first or last',
      'aria-label': 'Go to record',
      autocomplete: 'off',
      spellcheck: false,
    });
    const count = total();
    const limit = count === null ? '' : ` up to ${formatCount(count)}`;
    const note = h('p.form-note', {}, `A record number${limit}, a percentage, first or last`);
    const form = h(
      'form.goto',
      {
        onsubmit: (event: Event) => {
          event.preventDefault();
          const target = parseTarget(input.value);
          if (target === null) {
            note.textContent = 'Enter a number, a percentage, first or last';
            note.classList.add('bad');
            return;
          }
          closePopover(false);
          session.view.focus();
          session.goTo(target);
        },
      },
      input,
      note,
    );
    openPopover(position, form, { align: 'right', width: 280, label: 'Go to' });
  }

  const goTo = () => {
    if (session.active) togglePopover(position, openGoTo);
  };
  position.onclick = goTo;
  session.on('files index place', showFacts);
  session.on('frame place files', showPosition);
  session.on('going', showGoing);
  return { goTo };
}
