// The filter bar: the input with its colours, errors and completion list. What a
// text means, only the server knows.
import { CompletionList, cut, replaceText } from './completion.ts';
import { $, h } from './dom.ts';
import type { Place } from './files.ts';
import { formatCount, formatPercent } from './format.ts';
import type { AnalyzeAnswer, Token, ViewCount } from './protocol/index.ts';
import type { Session } from './session.ts';

/** So long an unfinished condition is not yet called an error. */
const PATIENCE = 800;
/**
 * A longer text is neither coloured nor checked while it is typed: the input
 * shows it by itself. A copy of it in spans, on each key, would stop the page.
 */
const COLOURED_LENGTH = 20_000;
/** So much of a message of the server is shown. */
const SHOWN_MESSAGE = 300;

const PLACEHOLDER = 'Filter records, e.g. level == "error" and latency_ms > 500';

/** A refusal that the session does not keep, because nothing is wrong with the text itself. */
const failures = new WeakMap<Place, { draft: string; message: string }>();

/**
 * Applies a condition, or with `add` joins it to the applied filter. A refusal
 * that is about no place in the text is kept here, so that the bar can show it.
 */
export async function applyFilter(session: Session, text: string, add = false): Promise<void> {
  const { place } = session;
  if (!place) return;
  failures.delete(place);
  let told: string | null = null;
  const stop = session.on('notice', () => {
    told = session.notice;
  });
  const isApplied = await (add ? session.useCondition(text, true) : session.setFilter(text));
  stop();
  if (isApplied || told === null || place.refused) return;
  failures.set(place, { draft: place.draft, message: told });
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

  input.placeholder = PLACEHOLDER;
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
    asked = { place, text };
    const cursor = input.selectionStart ?? text.length;
    const answer = await session.analyze(text, cursor);
    if (!answer || session.place !== place || input.value !== text) return;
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
    clearButton.hidden = !text && !session.place?.filter;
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
      const span = h('span', {}, text.slice(from, to));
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
      let message = wrong ? cut(wrong.message, SHOWN_MESSAGE) : '';
      if (wrong?.start !== undefined) message += ` (column ${wrong.start + 1})`;
      messageLine.textContent = message;
      messageLine.hidden = !wrong;
      box.classList.toggle('invalid', Boolean(wrong));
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
    messageLine.hidden = true;
    messageLine.textContent = '';
    box.classList.remove('invalid');
  }

  function showSummary(): void {
    const { place } = session;
    summary.textContent = place?.isDraft ? 'Enter to apply' : resultOf(place?.count ?? null);
  }

  function showState(): void {
    const { place } = session;
    if (place && input.value !== place.draft) input.value = place.draft;
    const failure = place && failures.get(place);
    if (failure && failure.draft !== place.draft) {
      failures.delete(place);
      hideError(); // it was about another text
    }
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
      void applyFilter(session, input.value);
      showError();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      completion.close();
      if (session.place?.isDraft) putText(session.place.filter?.text ?? '');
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

  session.on('filter', showState);
  session.on('count', showSummary);
  session.on('place', () => {
    completion.close();
    isImpatient = false;
    hideError();
    showState();
  });
}

/** An error at the very end has no characters of its own: the last word is underlined. */
function visibleSpan(text: string, start: number, end: number): { start: number; end: number } {
  if (end > start) return { start, end };
  const last = text.trimEnd();
  return { start: Math.max(0, last.search(/\S+$/)), end: last.length };
}

function resultOf(count: ViewCount | null): string {
  if (!count || count.cancelled) return '';
  if (!count.done) return `${formatCount(count.matched)} so far`;
  const share = count.matched / Math.max(1, count.checked);
  return `${formatCount(count.matched)} match · ${formatPercent(share, 2)}`;
}
