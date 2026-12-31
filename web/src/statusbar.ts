// The status bar, and "Go to".
import { $, h, say, sayAs } from './dom.ts';
import { isObject } from './files.ts';
import { formatBytes, formatPercent } from './format.ts';
import { FIELDS_MAX, mentions, notIndexed } from './indexpanel.ts';
import { closePopover, openPopover, togglePopover } from './layers.ts';
import { isGivenUp } from './marks.ts';
import type { ViewCount } from './protocol/index.ts';
import type { GoTarget, Session } from './session.ts';
import { data, joined, type Text } from './text.ts';
import * as common from './texts/common.ts';
import * as files from './texts/files_in_view.ts';
import * as pending from './texts/pending.ts';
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
  return joined(facts, ' · ');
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

  /** The number of records in the container on screen, as far as it is known. */
  function total(): number | null {
    const { active, place } = session;
    if (!active || !place) return null;
    const known = place.windows?.view.records;
    if (known !== null && known !== undefined) return known;
    if (place.path.length === 0) return active.found;
    return place.found > 0 ? place.found : null;
  }

  const counted = (count: number): Text =>
    session.showsKeys ? statusBar.members(count) : statusBar.records(count);

  /** Several files in view: their sums. */
  function showSums(): void {
    const { inView } = session;
    const kinds = new Set(inView.map(({ info }) => info.kind.toUpperCase()));
    say(format, data(kinds.size === 1 ? [...kinds].join('') : ''));
    const bytes = inView.reduce((sum, { info }) => sum + info.size, 0);
    const found = inView.map((file) => file.place.windows?.view.records ?? file.found);
    say(records, counted(found.reduce((sum, one) => sum + one, 0)));
    say(size, data(formatBytes(bytes)));
    const read = inView.reduce((sum, { info, indexed }) => sum + info.size * indexed, 0);
    const isRead = inView.every(({ indexed }) => indexed === 1);
    const percent = Math.min(99, Math.floor((100 * read) / Math.max(1, bytes)));
    say(index, isRead ? statusBar.indexed : statusBar.indexingPercent(percent));
  }

  function showFacts(): void {
    if (session.isOneOfSeveral) {
      showSums();
      return;
    }
    const { active, place } = session;
    const info = active?.info;
    say(format, data(info?.kind.toUpperCase() ?? ''));
    say(size, info ? data(formatBytes(info.size)) : '');
    const known = total();
    if (known === null) say(records, '');
    else say(records, counted(known));
    if (!active || !place) say(index, '');
    else if (place.path.length === 0) {
      const percent = Math.floor(active.indexed * 100);
      say(index, active.indexed < 1 ? statusBar.indexingPercent(percent) : statusBar.indexed);
    } else if (place.windows?.view.records != null) say(index, statusBar.indexed);
    else if (place.indexed === null) say(index, statusBar.indexing);
    else say(index, statusBar.indexingPercent(Math.floor(place.indexed * 100)));
  }

  /** Where the mouse is over the records, in the window. */
  let mouse: { x: number; y: number; over: Element } | null = null;

  /** With several files in view: the file and the record, or the key, under the mouse, else those of the first row. */
  function pointedPlace(): Text {
    const { active, view } = session;
    // The rows move under a mouse that stands still.
    const at = mouse && (document.elementFromPoint?.(mouse.x, mouse.y) ?? mouse.over);
    const line = at?.isConnected ? view.lineAt(at) : null;
    const place = line && session.placeOf(line);
    const file = place?.file ?? active;
    const record = line ? (place?.windows?.record(line.id) ?? null) : (view.top?.record ?? null);
    const name = file?.info.name ?? '';
    if (!record) return data(name);
    const isKey = isObject(place ?? session.place);
    if (record.number !== null) return (isKey ? files.keyOf : files.recordOf)(name, record.number);
    if (record.estimate === undefined || !view.top) return data(name);
    return pending.barOf(
      name,
      (isKey ? statusBar.memberAbout : statusBar.recordAbout)(record.estimate, view.top.fraction),
    );
  }

  const viewport = $('viewport');
  viewport.addEventListener('pointermove', ({ clientX: x, clientY: y, target }) => {
    if (!session.isOneOfSeveral) return;
    mouse = { x, y, over: target as Element };
    showPosition();
  });
  viewport.addEventListener('pointerleave', () => {
    mouse = null;
    if (session.isOneOfSeveral) showPosition();
  });

  function showPosition(): void {
    if (session.isOneOfSeveral) {
      const text = pointedPlace();
      if (position.textContent !== text) say(position, text);
      return;
    }
    const top = session.active ? session.view.top : null;
    let text: Text | '' = '';
    if (top) {
      const { number, estimate } = top.record;
      const isKey = isObject(session.place);
      const at = isKey ? statusBar.memberAt : statusBar.recordAt;
      const about = isKey ? statusBar.memberAbout : statusBar.recordAbout;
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

  /** Several files in view: what is counted of all of them. */
  function showSum(): void {
    const sum = session.countInView;
    // The files are counted for the list at the side, too, and go on. A search for records can be stopped.
    stop.hidden = !session.placesInView.some(({ windows }) => windows?.searching);
    progress.hidden = !sum?.isCounting;
    let text: Text | '' = '';
    if (sum?.isWhole) {
      const matches = statusBar.matches(sum.matched);
      const share = data(formatPercent(sum.matched / Math.max(1, sum.checked), 2));
      text = sum.hasFailed ? matches : joined([matches, share], ' · ');
    } else if (sum?.isCounting) {
      const all = session.inView.reduce((sum, { found }) => sum + found, 0);
      const percent = Math.min(99, Math.floor((100 * sum.checked) / Math.max(1, all)));
      progress.style.width = `${percent}%`;
      text = statusBar.counting(percent);
    }
    filter.hidden = !text && stop.hidden;
    say(count, text);
  }

  function showCount(): void {
    if (session.isOneOfSeveral) {
      showSum();
      return;
    }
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
    const helped =
      !session.isOneOfSeveral && facts?.done && !facts.cancelled && (facts.fromIndex ?? 0) >= INDEXES_HELPED;
    fromIndex.hidden = !helped;
    say(fromIndex, helped ? statusBar.indexMark : '');
    if (!helped) return;
    // What is built of an index answers, also of one that is not ready.
    const built = session.indexes?.fields.filter(({ share }) => share > 0) ?? [];
    const text = session.place?.filter?.text ?? '';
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
      const filter = JSON.stringify([active.info.path, place.path, place.filter.text]);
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
    unmarked.hidden = !session.placesInView.some(({ filter }) => filter && isGivenUp(filter));
  }

  /** A number is one of the file of the first row. The other places are those of all files in view. */
  function hintInFiles(known: number | null): Text {
    const { active, inView } = session;
    const name = active?.info.name ?? '';
    return known === null
      ? statusBar.goHintInFilesUnread(name, inView.length)
      : statusBar.goHintInFiles(known, name, inView.length);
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
    const note = h('p.form-note', {}, session.isOneOfSeveral ? hintInFiles(known) : hinted);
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
  session.on('count counts place files frame', showCount);
  session.on('frame filter place files', showUnmarked);
  session.on('frame place files', showPosition);
  session.on('count place files frame filter indexes session', () => {
    showFromIndex();
    showHint();
  });
  session.on('going', showGoing);
  return { goTo };
}
