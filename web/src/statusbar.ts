// The status bar, and "Go to".
import { $, h } from './dom.ts';
import { formatBytes, formatCount, formatPercent, formatSeconds, plural } from './format.ts';
import { FIELDS_MAX, mentions, notIndexed } from './indexpanel.ts';
import { closePopover, openPopover, togglePopover } from './layers.ts';
import { isGivenUp } from './marks.ts';
import type { ViewCount } from './protocol/index.ts';
import type { GoTarget, Session } from './session.ts';
import { chainOf, conditionsOf } from './stages.ts';

/** A count that took longer than this is slow. In milliseconds. */
const SLOW_COUNT = 1_000;
/** From this part of the file on, the indexes get the credit. */
const INDEXES_HELPED = 0.5;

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

/** How far a count is, or what it has found. */
function describe({ matched, checked, share, done, cancelled, elapsed, skipped }: ViewCount): string {
  const facts: string[] = [];
  if (cancelled) facts.push(`counting stopped at ${formatPercent(share, 0)}`);
  else if (!done) facts.push(`counting… ${Math.floor(share * 100)}%`);
  else {
    const part = formatPercent(matched / Math.max(1, checked), 2);
    facts.push(`${formatCount(matched)} match`, part);
    facts.push(`counted in ${formatSeconds(elapsed)}`);
  }
  if (skipped > 0) facts.push(`${plural(skipped, 'record')} too large to test`);
  return facts.join(' · ');
}

/** Without a session, `addIndexes` asks for one first. */
export type StatusBarActions = { openIndexes(): void; addIndexes(fields: readonly string[]): void };

export function mountStatusBar(session: Session, to: StatusBarActions): StatusBar {
  const format = $('st-format');
  const records = $('st-records');
  const size = $('st-size');
  const index = $('st-index');
  const position = $('st-position') as HTMLButtonElement;

  const filter = $('st-filter');
  const count = $('st-count');
  const stop = $('st-cancel');
  const progress = $('count-progress');
  const fromIndex = $('st-from-index');
  const hint = $('st-index-hint') as HTMLButtonElement;
  /** The filters, each with its file and container, that an index was offered for, and the view on which it was. */
  const offered = new Map<string, number>();

  const unmarked = h('span', { hidden: true }, 'Matches of the pattern are not marked');
  stop.after(unmarked);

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

  function showFacts(): void {
    const { active, place } = session;
    const info = active?.info;
    format.textContent = info?.kind.toUpperCase() ?? '';
    size.textContent = info ? formatBytes(info.size) : '';
    const known = total();
    records.textContent = known === null ? '' : plural(known, isObject() ? 'member' : 'record');
    if (!active || !place) index.textContent = '';
    else if (place.path.length === 0) {
      index.textContent = active.indexed < 1 ? `indexing ${Math.floor(active.indexed * 100)}%` : 'indexed';
    } else if (place.windows?.view.records != null) index.textContent = 'indexed';
    else if (place.indexed === null) index.textContent = 'indexing';
    else index.textContent = `indexing ${Math.floor(place.indexed * 100)}%`;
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

  function showCount(): void {
    const facts = session.place?.count ?? null;
    const isRunning = facts !== null && !facts.done && !facts.cancelled;
    filter.hidden = !facts;
    // A search can go on when the count is done with, and is stopped here too.
    stop.hidden = !isRunning && !(facts && session.place?.windows?.searching);
    count.textContent = facts ? describe(facts) : '';
    progress.hidden = !isRunning;
    progress.style.width = isRunning ? `${100 * facts.share}%` : '0';
  }

  /** `· index`, when the indexes answered a good part of a count. */
  function showFromIndex(): void {
    const facts = session.place?.count;
    const helped = facts?.done && !facts.cancelled && (facts.fromIndex ?? 0) >= INDEXES_HELPED;
    fromIndex.hidden = !helped;
    fromIndex.textContent = helped ? '· index' : '';
    if (!helped) return;
    // What is built of an index answers, also of one that is not ready.
    const built = session.indexes?.fields.filter(({ share }) => share > 0) ?? [];
    const text = session.place ? conditionsOf(session.place) : '';
    const named = built.map(({ path }) => path).filter((path) => mentions(text, path));
    const which = named.length === 1 ? 'index' : 'indexes';
    fromIndex.title =
      named.length === 0 ? 'Answered from indexes' : `Answered from the ${which} on ${named.join(', ')}`;
  }

  /** The fields to offer an index for, after a slow count. None: no offer. */
  function wantedFields(): string[] {
    const { place, indexes } = session;
    const facts = place?.count;
    const applied = place?.filter;
    if (!facts?.done || facts.cancelled || facts.elapsed <= SLOW_COUNT || !applied) return [];
    // A small file and a list inside a record cannot be indexed. Without a session one is made.
    if (!indexes || indexes.refused === 'small' || indexes.refused === 'inside') return [];
    // What the view named when it was opened: an index may have been made since.
    return notIndexed(indexes, applied.unindexed).slice(0, FIELDS_MAX - indexes.fields.length);
  }

  /** `Index level`, once for each filter: on the view that it was offered on first. */
  function showHint(): void {
    let fields = wantedFields();
    const facts = session.place?.count;
    const { active, place } = session;
    if (fields.length > 0 && facts && active && place?.filter) {
      // A filter belongs to a container of a file.
      const filter = JSON.stringify([
        active.info.path,
        place.path,
        chainOf(place.stages, place.stage),
        place.filter.text,
      ]);
      if ((offered.get(filter) ?? facts.view) !== facts.view) fields = [];
      else offered.set(filter, facts.view);
    }
    const hadFocus = document.activeElement === hint;
    hint.hidden = fields.length === 0;
    hint.textContent = '';
    if (fields.length > 0) {
      hint.textContent = fields.length === 1 ? `Index ${fields[0]}` : `Index ${fields.length} fields`;
    }
    hint.onclick = () => to.addIndexes(fields);
    if (hadFocus && hint.hidden) $('viewport').focus();
  }

  function showUnmarked(): void {
    const applied = session.place?.filter;
    unmarked.hidden = !applied || !isGivenUp(applied);
  }

  function openGoTo(): void {
    const input = h('input.text-input', {
      placeholder: '1204331, 60%, first or last',
      'aria-label': 'Go to record',
      autocomplete: 'off',
      spellcheck: false,
    });
    const known = total();
    const limit = known === null ? '' : ` up to ${formatCount(known)}`;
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
  stop.onclick = () => session.stopCount();
  session.on('files index place', showFacts);
  session.on('count place files frame', showCount);
  session.on('frame filter place files', showUnmarked);
  session.on('frame place files', showPosition);
  session.on('count place files frame filter indexes session', () => {
    showFromIndex();
    showHint();
  });
  session.on('going', showGoing);
  return { goTo };
}
