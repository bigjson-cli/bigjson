// The filter bar: the input with its colours, errors and completion list. What a
// text means, only the server knows.
import { CompletionList, cut, replaceText } from './completion.ts';
import { $, icon } from './dom.ts';
import { h, openPopover, say, sayAs } from './doors.ts';
import type { Place } from './files.ts';
import { arrowKeys, closePopover, togglePopover } from './layers.ts';
import type { AnalyzeAnswer, HistoryEntry, Token, ViewCount } from './protocol/index.ts';
import type { Session } from './session.ts';
import { data, type Text, told } from './text.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as filters from './texts/filters.ts';

/** So long an unfinished condition is not yet called an error. */
const PATIENCE = 800;
/**
 * A longer text is neither coloured nor checked while it is typed: the input
 * shows it by itself. A copy of it in spans, on each key, would stop the page.
 */
const COLOURED_LENGTH = 20_000;
/** So much of a message of the server, and of a filter of the history, is shown. */
const SHOWN_MESSAGE = 300;

/** A refusal that the session does not keep, because nothing is wrong with the text itself. */
const failures = new WeakMap<Place, { draft: string; message: string }>();

/** A notice, and whether the line under the input tells it, so that no toast has to. */
interface Notice {
  message: string;
  isTaken: boolean;
}
const newestNotices = new WeakMap<Session, Notice>();
/** How many filters are being applied: so long a notice may turn out to be the reason of one. */
const applications = new WeakMap<Session, number>();

/** Calls `show` for each notice of the session, except those that the filter bar shows itself. */
export function showNotices(session: Session, show: (message: string) => void): void {
  session.on('notice', () => {
    if (session.notice === null) return;
    const notice: Notice = { message: session.notice, isTaken: false };
    newestNotices.set(session, notice);
    if (!applications.get(session)) {
      show(notice.message);
      return;
    }
    // Whether it is taken is known within this turn.
    setTimeout(() => {
      if (!notice.isTaken) show(notice.message);
    });
  });
}

/**
 * Applies a condition, or with `true` joins it to the applied filter. `enter`: the key in
 * the bar, which alone changes a stage that is edited. A refusal that is about no place in
 * the text is kept here, so that the bar can show it. The session tells such a reason as a
 * notice: see `showNotices`.
 */
export async function applyFilter(
  session: Session,
  text: string,
  how: boolean | 'enter' = false,
): Promise<void> {
  const { place } = session;
  if (!place) return;
  if (failures.delete(place)) session.emit('filter');
  let told: Notice | null = null;
  const stop = session.on('notice', () => {
    told = newestNotices.get(session) ?? null;
    // The reason of this call comes in the same turn as its result. Anything
    // told in an earlier turn is about something else.
    setTimeout(() => {
      told = null;
    });
  });
  applications.set(session, (applications.get(session) ?? 0) + 1);
  let applying: Promise<boolean>;
  if (how === 'enter') applying = session.enterFilter(text);
  else applying = how ? session.useCondition(text, true) : session.setFilter(text);
  const { draft } = place; // the text that is applied
  const isApplied = await applying;
  applications.set(session, (applications.get(session) ?? 1) - 1);
  stop();
  // Of a text that was changed meanwhile the line has nothing to tell.
  const reason = told as Notice | null;
  if (isApplied || place.draft !== draft || place.refused || !reason) return;
  failures.set(place, { draft, message: reason.message });
  // Another place is on screen: the line cannot be seen now, so the toast stays.
  reason.isTaken = session.place === place;
  session.emit('filter');
}

/** Puts a path where the caret is, with a space where one is needed. */
export function insertPath(path: string): void {
  const input = $('query') as HTMLInputElement;
  const { value } = input;
  const from = input.selectionStart ?? value.length;
  const to = input.selectionEnd ?? from;
  const before = from > 0 && !/[\s(,[]/.test(value[from - 1] ?? '') ? ' ' : '';
  const after = /^[\s),\]]/.test(value.slice(to)) ? '' : ' ';
  replaceText(input, from, to, before + path + after);
}

/** What is wrong with the text in the input. No place: the whole of it. */
interface Wrong {
  message: string;
  start?: number;
  end?: number;
}

export function mountFilterBar(session: Session, signal: AbortSignal): void {
  const input = $('query') as HTMLInputElement;
  const mirror = $('query-mirror');
  const box = $('query-box');
  const summary = $('filter-summary');
  const clearButton = $('filter-clear');
  const messageLine = $('filter-error');

  /** The newest answer, and what it is about. */
  let analysis: { place: Place; text: string; answer: AnalyzeAnswer } | null = null;
  /** The text for which an answer is wanted or has come, so that none is asked twice. */
  let asked: { place: Place; text: string } | null = null;
  let isListWanted = false;
  let frame: number | null = null;
  /** `Enter` or leaving the input: a message is not held back any more. */
  let isImpatient = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** What the message under the input is about; `null` while there is none. */
  let shown: { text: string; isFailure: boolean } | null = null;

  sayAs(input, 'placeholder', filterBar.placeholder);
  const completion = new CompletionList(input, {
    want() {
      isListWanted = true;
      asked = null;
      request();
    },
    drop() {
      isListWanted = false;
    },
  });

  // -------------------------------------------------------------- the server

  /** One request for the last text and caret of a frame. */
  function request(): void {
    if (frame !== null) return;
    frame = requestAnimationFrame(() => {
      frame = null;
      void analyse();
    });
  }

  async function analyse(): Promise<void> {
    const { place } = session;
    const text = input.value;
    if (!place || text.length > COLOURED_LENGTH || (!text.trim() && !isListWanted)) return;
    const wanted = { place, text };
    asked = wanted;
    const cursor = input.selectionStart ?? text.length;
    const answer = await session.analyze(text, cursor);
    const isDropped = !answer || session.place !== place || input.value !== text;
    // Nothing more comes for this request: the text may be asked again.
    if (isDropped && asked === wanted) asked = null;
    if (session.place !== place || input.value !== text) return;
    if (!answer) {
      // A message about another text does not stay.
      if (shown && shown.text !== text) hideError();
      return;
    }
    analysis = { place, text, answer };
    paint();
    showError();
    if (isListWanted) completion.show(text, cursor, answer.completions);
  }

  // -------------------------------------------------------------- painting

  /** The answer for what stands in the input. */
  const answerNow = () =>
    analysis && analysis.place === session.place && analysis.text === input.value ? analysis.answer : null;

  /** `undefined`: not known yet, and the earlier message stays. */
  function wrongNow(): Wrong | null | undefined {
    const { place } = session;
    if (!place) return null;
    if (place.refused) return place.refused;
    const failure = failures.get(place);
    if (failure?.draft === place.draft) return { message: failure.message };
    if (!input.value.trim() || input.value.length > COLOURED_LENGTH) return null;
    const answer = answerNow();
    return answer ? answer.error : undefined;
  }

  /** The input's own text is transparent; this coloured copy lies behind it. */
  function paint(): void {
    const text = input.value;
    const isPlain = text.length > COLOURED_LENGTH;
    input.classList.toggle('plain', isPlain);
    clearButton.hidden = !text && !session.place?.filter?.text;
    if (isPlain) {
      mirror.replaceChildren();
      return;
    }
    const wrong = wrongNow();
    const marked = wrong?.start === undefined ? null : visibleSpan(text, wrong.start, wrong.end ?? 0);
    const parts: HTMLElement[] = [];
    let at = 0;
    const add = (from: number, to: number, type: string) => {
      if (from >= to) return;
      const span = h('span', {}, data(text.slice(from, to)));
      span.className = type;
      if (marked && from < marked.end && to > marked.start) span.classList.add('wrong');
      parts.push(span);
    };
    const tokens: readonly Token[] = answerNow()?.tokens ?? [];
    for (const { start, end, type } of tokens) {
      add(at, start, '');
      add(Math.max(at, start), end, `t-${type}`);
      at = Math.max(at, end);
    }
    add(at, text.length, '');
    mirror.replaceChildren(...parts);
    followScroll();
  }

  function followScroll(): void {
    mirror.style.transform = `translateX(${-input.scrollLeft}px)`;
  }

  function showError(): void {
    const wrong = wrongNow();
    if (wrong === undefined) return;
    clearTimeout(timer);
    const show = () => {
      const message = wrong ? cut(wrong.message, SHOWN_MESSAGE) : '';
      const column = wrong?.start === undefined ? null : wrong.start + 1;
      say(messageLine, column === null ? told(message) : filterBar.atColumn(column, message));
      messageLine.hidden = !wrong;
      box.classList.toggle('invalid', Boolean(wrong));
      const { place } = session;
      shown = wrong && { text: input.value, isFailure: Boolean(place && failures.has(place)) };
    };
    // Half a condition is not a mistake while it is still being typed.
    const isUnfinished =
      wrong?.start !== undefined &&
      wrong.start >= input.value.trimEnd().length - 1 &&
      document.activeElement === input;
    if (!isUnfinished || isImpatient || session.place?.refused) {
      show();
      return;
    }
    // An open completion list already says what may come next.
    const wait = () => {
      timer = setTimeout(() => (completion.isOpen ? wait() : show()), PATIENCE);
    };
    wait();
  }

  function hideError(): void {
    clearTimeout(timer);
    shown = null;
    messageLine.hidden = true;
    say(messageLine, '');
    box.classList.remove('invalid');
  }

  function showSummary(): void {
    const { place } = session;
    // After a fault of the pass nothing is counting; the data view tells what happened.
    const count = place?.isBroken ? null : (place?.count ?? null);
    if (!place?.isDraft) say(summary, resultOf(count));
    else say(summary, place.applying === place.draft.trim() ? filterBar.applying : filterBar.enterToApply);
  }

  function showState(): void {
    const { place } = session;
    if (place && input.value !== place.draft) input.value = place.draft;
    const failure = place && failures.get(place);
    if (failure && failure.draft !== place.draft) failures.delete(place);
    // A refusal that is gone, or a message about another text once this one is
    // applied: neither waits for an answer.
    const isGone = shown?.isFailure && !(place && failures.has(place));
    const isOld = place && !place.isDraft && shown !== null && shown.text !== input.value;
    if (isGone || isOld) hideError();
    $('viewport').classList.toggle('stale', Boolean(place?.refused || (place && failures.has(place))));
    paint();
    showError();
    showSummary();
    const text = input.value;
    if (place && text.trim() && !answerNow() && !(asked?.place === place && asked.text === text)) request();
  }

  // -------------------------------------------------------------- the input

  input.addEventListener('input', () => {
    isImpatient = false;
    clearTimeout(timer); // a message that still waits was about the text before
    session.draftFilter(input.value);
  });
  input.addEventListener('scroll', followScroll);
  document.addEventListener('selectionchange', followScroll, { signal });
  input.addEventListener('blur', () => {
    isImpatient = true;
    showError();
  });
  input.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      completion.close();
      isImpatient = true;
      void applyFilter(session, input.value, 'enter');
      showError();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      completion.close();
      const applied = session.place?.filter?.text ?? '';
      session.callBackFilter();
      // The same key leaves the input when it shows the applied text already.
      if (input.value.trim() !== applied) putText(applied);
      else $('viewport').focus();
    }
  });

  /** Replaces the whole text as typing would, so that the browser's undo brings it back. */
  function putText(text: string): void {
    replaceText(input, 0, input.value.length, text);
    completion.close();
  }

  clearButton.onclick = () => {
    putText('');
    void applyFilter(session, '');
  };

  mountHistory(session);
  mountCheatSheet(session);
  session.on('filter', showState);
  session.on('count', showSummary);
  session.on('place', () => {
    completion.close();
    isImpatient = false;
    hideError();
    showState();
  });
}

/** A click on a filter of a list: it becomes the filter, with Shift it is added to it. */
function use(session: Session, text: string, event: MouseEvent): void {
  closePopover();
  void applyFilter(session, text, event.shiftKey);
}

// ----------------------------------------------------------------- history

function mountHistory(session: Session): void {
  const anchor = $('filter-history');
  let isAsking = false;

  async function open(): Promise<void> {
    if (isAsking) return;
    isAsking = true;
    const input = $('query') as HTMLInputElement;
    const focused = document.activeElement;
    const typed = input.value;
    const entries = await session.history();
    isAsking = false;
    // Who has typed on or gone elsewhere meanwhile is not called back.
    if (document.activeElement !== focused || input.value !== typed) return;

    const list = h('div.menu');
    /** The rows by their text, so that a button that has the focus stays. */
    const rows = new Map<string, HTMLElement>();
    let shown = entries;

    function rowOf({ text, starred }: HistoryEntry): HTMLElement {
      let row = rows.get(text);
      if (!row) {
        row = h(
          'div.item-row',
          {},
          h(
            'button.item',
            { type: 'button', onclick: (event: MouseEvent) => use(session, text, event) },
            h('span.text.mono', {}, data(cut(text, SHOWN_MESSAGE))),
          ),
          h(
            'button.icon-btn.star',
            {
              type: 'button',
              onclick: () => void star(text),
            },
            icon('star'),
          ),
        );
        rows.set(text, row);
      }
      const button = row.querySelector('.star') as HTMLElement;
      button.classList.toggle('on', starred);
      button.setAttribute('aria-pressed', String(starred));
      sayAs(button, 'aria-label', starred ? filterBar.removeStar : filterBar.star);
      sayAs(button, 'title', starred ? filterBar.removeStar : filterBar.keepAtTop);
      return row;
    }

    function fill(next: readonly HistoryEntry[]): void {
      shown = next;
      const focused = document.activeElement as HTMLElement | null;
      const hadFocus = list.contains(focused);
      // A sort keeps the order inside each half: newest first.
      const sorted = [...next].sort((a, b) => Number(b.starred) - Number(a.starred));
      const parts: HTMLElement[] = sorted.map(rowOf);
      if (next.length === 0) parts.push(h('div.empty-note', {}, filterBar.historyEmpty));
      if (next.some(({ starred }) => !starred)) {
        parts.push(
          h('hr'),
          h(
            'button.item',
            { type: 'button', onclick: () => void clear() },
            h('span.text', {}, filterBar.clearHistory),
          ),
        );
      }
      list.replaceChildren(...parts);
      if (!hadFocus) return;
      // A node that is moved loses the focus. One that is gone gives it to the list.
      if (focused?.isConnected) focused.focus();
      else (list.querySelector<HTMLElement>('button') ?? list.parentElement)?.focus();
    }

    async function change(run: () => Promise<void>): Promise<void> {
      await run(); // the session tells what was refused
      if (list.isConnected) fill(await session.history());
    }
    const star = (text: string) =>
      change(() => session.star(text, !shown.find((entry) => entry.text === text)?.starred));
    const clear = () => change(() => session.clearHistory());

    fill(entries);
    arrowKeys(list, 'button.item');
    openPopover(anchor, list, {
      align: 'right',
      width: 420,
      cls: 'has-menu',
      label: filterBar.recentFilters,
    });
  }

  anchor.onclick = () => togglePopover(anchor, () => void open());
}

// ------------------------------------------------------------- cheat sheet

function mountCheatSheet(session: Session): void {
  const anchor = $('filter-help');
  function open(): void {
    const groups = CHEAT_SHEET.map(([title, examples]) =>
      h(
        'section',
        {},
        h('h3', {}, title),
        ...examples.map(([text, meaning]) =>
          h(
            'button.example',
            {
              type: 'button',
              title: filterBar.clickToUse,
              onclick: (event: MouseEvent) => use(session, text, event),
            },
            h('code', {}, data(text)),
            h('span', {}, meaning),
          ),
        ),
      ),
    );
    const sheet = h('div.cheat', {}, ...groups);
    openPopover(anchor, sheet, { align: 'right', width: 680, label: filterBar.syntax, cls: 'syntax' });
  }
  anchor.onclick = () => togglePopover(anchor, open);
}

// not a text: the examples are the syntax of the filter language; what explains them is from the catalogue
const CHEAT_SHEET: [Text, [string, Text][]][] = [
  [
    filterBar.compare,
    [
      ['level == "error"', filterBar.equals],
      ['status != 200', filterBar.isNotOrMissing],
      ['latency_ms > 500', filterBar.alsoComparisons],
      ['ts >= 2026-12-15', filterBar.datesNeedNoQuotes],
    ],
  ],
  [
    filterBar.textGroup,
    [
      ['msg contains "timed out"', filterBar.icontainsIgnoresCase],
      ['path startswith "/v1/orders"', filterBar.alsoEndswith],
      ['msg matches /time(d)? ?out/i', filterBar.regularExpression],
      ['"connection reset"', filterBar.anywhere],
    ],
  ],
  [
    filterBar.sets,
    [
      ['status in [500, 502, 503]', filterBar.oneOfThese],
      ['service not in ["auth"]', filterBar.noneOfThese],
    ],
  ],
  [
    filterBar.existenceAndTypes,
    [
      ['missing(trace_id)', filterBar.alsoExists],
      ['user.plan == null', filterBar.presentButNull],
      ['latency_ms is string', filterBar.typeOfValue],
      ['type(tags) == "array"', filterBar.typeAsText],
      ['number(amount) > 100', filters.textAsNumber],
      ['json(payload).status == 500', filters.jsonInText],
    ],
  ],
  [
    filterBar.formats,
    [
      ['not (user.email is email)', filterBar.alsoUuid],
      ['trace_id is not uuid', filterBar.alsoIpv4],
    ],
  ],
  [
    filterBar.arrays,
    [
      ['items[*].price > 100', filterBar.anyElement],
      ['any(items, price > 100 and qty >= 2)', filterBar.oneElementBoth],
      ['count(items, qty > 1) >= 2', filterBar.howManyElements],
      ['tags contains "beta"', filterBar.holdsThisValue],
      ['len(tags) == 0', filterBar.valueLength],
      ['any(items, owner == $record.user)', filters.wholeRecord],
    ],
  ],
  [
    filterBar.combine,
    [
      ['level == "warn" or level == "error"', filterBar.either],
      ['not (level == "info")', filterBar.opposite],
      ['(status >= 500 or latency_ms > 5000) and service == "api"', filterBar.grouped],
    ],
  ],
  [
    filterBar.recordInfo,
    [
      ['$line > 500000', filterBar.recordNumber],
      ['$bytes > 900', filterBar.sizeOfRecord],
      ['$valid == false', filterBar.brokenLines],
      ['$raw contains "retry"', filterBar.rawText],
    ],
  ],
  [
    filterBar.calculateAndNames,
    [
      ['end_ms - start_ms > 1000', filterBar.numbersWithMinus],
      ['sum(items, price * qty) > 200', filters.addsUp],
      ['$key startswith "user_"', filterBar.nameInObject],
    ],
  ],
];

/** An error at the very end has no characters of its own: the last word is underlined. */
function visibleSpan(text: string, start: number, end: number): { start: number; end: number } {
  if (end > start) return { start, end };
  const last = text.trimEnd();
  return { start: Math.max(0, last.search(/\S+$/)), end: last.length };
}

function resultOf(count: ViewCount | null): Text | '' {
  if (!count || count.cancelled) return '';
  if (!count.done) return filterBar.soFar(count.matched);
  const share = count.matched / Math.max(1, count.checked);
  return filterBar.matches(count.matched, share);
}
