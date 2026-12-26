// The status bar, and "Go to".
import { $ } from './dom.ts';
import { h, openPopover, say, sayAs } from './doors.ts';
import { formatBytes, formatPercent, plural } from './format.ts';
import { FIELDS_MAX, mentions, notIndexed } from './indexpanel.ts';
import { closePopover, togglePopover } from './layers.ts';
import { isGivenUp } from './marks.ts';
import type { ViewCount } from './protocol/index.ts';
import type { GoTarget, Session } from './session.ts';
import { chainOf, conditionsOf } from './stages.ts';
import { data, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as statusBar from './texts/status_bar.ts';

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
function describe({ matched, checked, share, done, cancelled, elapsed, skipped }: ViewCount): Text {
  const facts: Text[] = [];
  if (cancelled) facts.push(statusBar.stoppedAt(share));
  else if (!done) facts.push(statusBar.counting(Math.floor(share * 100)));
  else {
    const part = data(formatPercent(matched / Math.max(1, checked), 2));
    facts.push(statusBar.matches(matched), part);
    facts.push(statusBar.countedIn(elapsed));
  }
  if (skipped > 0) facts.push(statusBar.tooLarge(skipped));
  // The facts are whole texts and numbers; the dots only part them.
  return data(facts.join(' · '));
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

  const unmarked = h('span', { hidden: true }, statusBar.unmarked);
  stop.after(unmarked);

  const waitingText = h('span');
  const cancel = h('button', { type: 'button', onclick: () => session.stopGoing() }, common.cancel);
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
    say(format, data(info?.kind.toUpperCase() ?? ''));
    say(size, info ? data(formatBytes(info.size)) : '');
    const known = total();
    // Not in the catalogue yet: `cargo texts` cannot write a message that is a count and
    // nothing else as Rust that passes Clippy.
    say(records, known === null ? '' : data(plural(known, isObject() ? 'member' : 'record')));
    if (!active || !place) say(index, '');
    else if (place.path.length === 0) {
      const percent = Math.floor(active.indexed * 100);
      say(index, active.indexed < 1 ? statusBar.indexingPercent(percent) : statusBar.indexed);
    } else if (place.windows?.view.records != null) say(index, statusBar.indexed);
    else if (place.indexed === null) say(index, statusBar.indexing);
    else say(index, statusBar.indexingPercent(Math.floor(place.indexed * 100)));
  }

  function showPosition(): void {
    const top = session.active ? session.view.top : null;
    let text: Text | '' = '';
    if (top) {
      const { number, estimate } = top.record;
      const at = isObject() ? statusBar.memberAt : statusBar.recordAt;
      const about = isObject() ? statusBar.memberAbout : statusBar.recordAbout;
      if (number !== null) text = at(number, top.fraction);
      else if (estimate !== undefined) text = about(estimate, top.fraction);
      else text = data(formatPercent(top.fraction));
    }
    say(position, text);
  }

  function showGoing(): void {
    const { going } = session;
    waiting.hidden = !going;
    if (going) say(waitingText, statusBar.lookingFor(going.number));
    // Gone, not only hidden: an empty status bar has no text at all.
    waiting.replaceChildren(...(going ? [waitingText, cancel] : []));
  }

  function showCount(): void {
    const facts = session.place?.count ?? null;
    const isRunning = facts !== null && !facts.done && !facts.cancelled;
    filter.hidden = !facts;
    // A search can go on when the count is done with, and is stopped here too.
    stop.hidden = !isRunning && !(facts && session.place?.windows?.searching);
    say(count, facts ? describe(facts) : '');
    progress.hidden = !isRunning;
    progress.style.width = isRunning ? `${100 * facts.share}%` : '0';
  }

  /** `· index`, when the indexes answered a good part of a count. */
  function showFromIndex(): void {
    const facts = session.place?.count;
    const helped = facts?.done && !facts.cancelled && (facts.fromIndex ?? 0) >= INDEXES_HELPED;
    fromIndex.hidden = !helped;
    say(fromIndex, helped ? statusBar.indexMark : '');
    if (!helped) return;
    // What is built of an index answers, also of one that is not ready.
    const built = session.indexes?.fields.filter(({ share }) => share > 0) ?? [];
    const text = session.place ? conditionsOf(session.place) : '';
    const named = built.map(({ path }) => path).filter((path) => mentions(text, path));
    const answered = named.length === 1 ? statusBar.fromIndexOn : statusBar.fromIndexesOn;
    sayAs(fromIndex, 'title', named.length === 0 ? statusBar.fromIndexes : answered(named.join(', ')));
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
    say(hint, '');
    if (fields.length > 0) {
      const one = fields.length === 1;
      say(hint, one ? statusBar.indexField(String(fields[0])) : statusBar.indexFields(fields.length));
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
      placeholder: statusBar.goPlaceholder,
      'aria-label': statusBar.goToRecord,
      autocomplete: 'off',
      spellcheck: false,
    });
    const known = total();
    const hinted = known === null ? statusBar.goHint : statusBar.goHintUpTo(known);
    const note = h('p.form-note', {}, hinted);
    const form = h(
      'form.goto',
      {
        onsubmit: (event: Event) => {
          event.preventDefault();
          const target = parseTarget(input.value);
          if (target === null) {
            say(note, statusBar.goBad);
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
    openPopover(position, form, { align: 'right', width: 280, label: statusBar.goTo });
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
