// The query of an export: a field of several lines with its colours, errors and
// completion list. What a text means, only the server knows, and whoever makes the
// field asks it.
import { CompletionList, cut, replaceText } from './completion.ts';
import { h, say } from './doors.ts';
import type { ExportFormat, QueryAnalyzeAnswer, TextRange } from './protocol/index.ts';
import { data, told } from './text.ts';
import * as filterBar from './texts/filter_bar.ts';

/** So long an unfinished query is not yet called an error, as in the filter bar. */
const PATIENCE = 800;
/**
 * A longer text is neither coloured nor checked while it is typed, as in the filter
 * bar: a copy of it in spans, on each key, would stop the page.
 */
const COLOURED_LENGTH = 20_000;
/** So much of a message of the server is shown. It can hold a token of 256 KiB. */
const SHOWN_MESSAGE = 300;
/** The lines that the field shows. */
const ROWS_MIN = 6;
const ROWS_MAX = 14;

export interface QueryField {
  /** Label, input, coloured copy and the line for the error. */
  readonly el: HTMLElement;
  /** Its lines end with `\n`, however they were given. */
  readonly text: string;
  /** Replaces the text as typing would, so that the browser's undo brings it back. */
  put(text: string): void;
  setFormat(format: ExportFormat): void;
  /**
   * The answer for the text and the format as they are now. `null` while it is not known. It
   * stays `null` for a text of more than 20,000 characters, and for a blank one unless the
   * user has asked for its completions.
   */
  readonly answer: QueryAnalyzeAnswer | null;
  /** Shows a refusal of the server at its place, until the text or the format changes. */
  refuse(message: string, span?: TextRange): void;
  setDisabled(isDisabled: boolean): void;
  focus(): void;
  /** Takes its listeners and its list away. */
  close(): void;
}

/** What is wrong with the text. No `at`: it is about no place. */
interface Wrong {
  message: string;
  at?: TextRange;
}

/** From 1, the column in UTF-16 units. The `\r` before a `\n` belongs to its line. */
export function lineAndColumn(text: string, at: number): { line: number; column: number } {
  const before = text.slice(0, at);
  return { line: before.split('\n').length, column: before.length - before.lastIndexOf('\n') };
}

export function queryField(options: {
  text: string;
  format: ExportFormat;
  analyze(text: string, cursor: number, format: ExportFormat): Promise<QueryAnalyzeAnswer | null>;
  /** The text or the answer has changed. */
  changed(): void;
}): QueryField {
  const { analyze, changed } = options;
  let { format } = options;
  const area = h('textarea.query-area', {
    ...{ id: 'export-query', placeholder: filterBar.queryPlaceholder, wrap: 'off', spellcheck: false },
    ...{ autocomplete: 'off', autocapitalize: 'off', 'aria-multiline': 'true' },
  });
  // As a property it is true or false, and any text counts as true.
  area.setAttribute('autocorrect', 'off');
  area.value = withLineFeeds(options.text);
  const copy = h('pre.query-copy', { 'aria-hidden': 'true' });
  const box = h('div.query-lines', {}, copy, area);
  const line = h('p.query-error', { role: 'alert', hidden: true });
  const label = h('label', { htmlFor: area.id }, filterBar.queryLabel);
  const el = h('div.query-edit', {}, h('div.query-head', {}, label), box, line);
  const listeners = new AbortController();
  const { signal } = listeners;

  /** The newest answer, and what it is about. */
  let analysis: { text: string; format: ExportFormat; answer: QueryAnalyzeAnswer } | null = null;
  /** The newest request, until it is answered. */
  let asked: symbol | null = null;
  let isListWanted = false;
  let frame: number | null = null;
  let refusal: Wrong | null = null;
  /** The user has left the field: a message is not held back any more. */
  let isImpatient = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** What the message under the field is about; `null` while there is none. */
  let shown: { text: string; format: ExportFormat } | null = null;
  /** `put` runs: the browser may tell of its text in several steps. */
  let isPutting = false;

  const completion = new CompletionList(
    area,
    {
      want() {
        isListWanted = true;
        request();
      },
      drop() {
        isListWanted = false;
      },
    },
    { id: 'query-completion', host: el },
  );

  // -------------------------------------------------------------- the server

  /** One request for the last text and caret of a frame. */
  function request(): void {
    frame ??= requestAnimationFrame(() => {
      frame = null;
      void analyse();
    });
  }

  const isPlain = () => area.value.length > COLOURED_LENGTH;
  const answerNow = () =>
    analysis?.text === area.value && analysis.format === format ? analysis.answer : null;

  async function analyse(): Promise<void> {
    const text = area.value;
    if (isPlain() || (!text.trim() && !isListWanted)) return;
    const wanted = Symbol('query');
    asked = wanted;
    const of = { text, format };
    const cursor = area.selectionStart;
    const answer = await analyze(text, cursor, format);
    if (asked !== wanted || signal.aborted) return;
    asked = null;
    if (area.value !== of.text || format !== of.format) return; // its own request comes
    if (!answer) {
      completion.close();
      // A message about another text or format does not stay.
      if (shown && (shown.text !== text || shown.format !== format)) hideError();
      return;
    }
    const isNew = answerNow() === null;
    analysis = { ...of, answer };
    paint();
    showError();
    if (isListWanted) completion.show(text, cursor, answer.completions);
    // The same text for another caret says nothing new about the query.
    if (isNew) changed();
  }

  // -------------------------------------------------------------- painting

  /** `undefined`: not known yet, and the earlier message stays. */
  function wrongNow(): Wrong | null | undefined {
    if (refusal) return refusal;
    if (!area.value.trim() || isPlain()) return null;
    const answer = answerNow();
    if (!answer?.error) return answer ? null : undefined;
    const { start, end, message } = answer.error;
    // An error that is about no place comes with the place 0 to 0.
    return end === 0 ? { message } : { message, at: { start, end } };
  }

  /** The field's own text is transparent; this coloured copy lies behind it. */
  function paint(): void {
    const text = area.value;
    area.rows = Math.max(ROWS_MIN, Math.min(countLines(text, ROWS_MAX), ROWS_MAX));
    area.classList.toggle('plain', isPlain());
    if (isPlain()) {
      copy.replaceChildren();
      return;
    }
    const at = wrongNow()?.at;
    const marked = at && visibleSpan(text, at);
    const parts: HTMLElement[] = [];
    let done = 0;
    const add = (to: number, type: string) => {
      if (to <= done) return;
      // What is wrong can be a part of a token, and the tokens may not be known yet.
      const edge = [marked?.start, marked?.end].find((at) => at !== undefined && at > done && at < to);
      const end = edge ?? to;
      const span = h('span', {}, data(text.slice(done, end)));
      span.className = type;
      if (marked && done >= marked.start && done < marked.end) span.classList.add('wrong');
      parts.push(span);
      done = end;
      add(to, type);
    };
    for (const { start, end, type } of answerNow()?.tokens ?? []) {
      add(start, '');
      add(end, `t-${type}`);
    }
    add(text.length, '');
    copy.replaceChildren(...parts);
    followScroll();
  }

  function followScroll(): void {
    copy.style.transform = `translate(${-area.scrollLeft}px, ${-area.scrollTop}px)`;
  }

  function showError(): void {
    const wrong = wrongNow();
    if (wrong === undefined) return;
    clearTimeout(timer);
    if (!wrong) {
      hideError();
      return;
    }
    const text = area.value;
    const about = { text, format };
    const show = () => {
      const { message, at } = wrong;
      const place = at && lineAndColumn(text, at.start);
      const said = printable(cut(message, SHOWN_MESSAGE));
      say(line, place ? filterBar.atLineColumn(place.column, place.line, said) : told(said));
      line.hidden = false;
      box.classList.add('invalid');
      shown = about;
    };
    // Half a query is not a mistake while it is still being typed. An error without a
    // length is one at the end, also when a comment follows.
    const { at } = wrong;
    const isAtEnd = at !== undefined && (at.start === at.end || at.start >= text.trimEnd().length - 1);
    if (!isAtEnd || isImpatient || wrong === refusal || document.activeElement !== area) {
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
    line.hidden = true;
    say(line, '');
    box.classList.remove('invalid');
  }

  // -------------------------------------------------------------- the field

  /** Another text or format stands there. */
  function renew(): void {
    if (isPlain()) completion.close(); // no answer will come for it
    clearTimeout(timer); // a message that still waits was about what stood there before
    if (refusal) {
      refusal = null;
      hideError();
    }
    paint();
    showError();
    if (area.value.trim() && !answerNow()) request();
  }

  function typed(): void {
    isImpatient = false;
    renew();
    changed();
  }

  area.addEventListener('input', () => isPutting || typed(), { signal });
  area.addEventListener('scroll', followScroll, { signal });
  area.addEventListener(
    'blur',
    () => {
      isImpatient = true;
      showError();
    },
    { signal },
  );
  // An answer that was lost, with the connection or to a newer request of somebody else.
  area.addEventListener(
    'focus',
    () => {
      if (area.value.trim() && !answerNow() && asked === null) request();
    },
    { signal },
  );
  paint();
  request();

  return {
    el,
    get text() {
      return area.value;
    },
    get answer() {
      return answerNow();
    },
    put(given) {
      const text = withLineFeeds(given);
      if (text === area.value) return;
      isPutting = true;
      area.focus();
      // Without the focus, as in a disabled field, the browser would write where it is.
      if (document.activeElement === area) replaceText(area, 0, area.value.length, text);
      else area.value = text;
      isPutting = false;
      completion.close(); // it is for who types
      typed();
    },
    setFormat(next) {
      if (next === format) return;
      const wasKnown = answerNow() !== null;
      format = next;
      renew();
      if (wasKnown) changed();
    },
    refuse(message, span) {
      refusal = span ? { message, at: span } : { message };
      paint();
      showError();
    },
    setDisabled(isDisabled) {
      area.disabled = isDisabled;
      // Not every browser tells that a field loses the focus in this way.
      if (isDisabled) completion.close();
    },
    focus: () => area.focus(),
    close() {
      listeners.abort();
      completion.remove();
      clearTimeout(timer);
      if (frame !== null) cancelAnimationFrame(frame);
    },
  };
}

/** As a `textarea` gives its text. The positions of the server are those in this one. */
const withLineFeeds = (text: string) => text.replace(/\r\n?/g, '\n');

/** Counts no further than `most`. */
function countLines(text: string, most: number): number {
  let lines = 1;
  for (let at = text.indexOf('\n'); at >= 0 && lines < most; at = text.indexOf('\n', at + 1)) lines += 1;
  return lines;
}

/** An error at the very end has no characters of its own: the word before it is underlined. */
function visibleSpan(text: string, { start, end }: TextRange): TextRange {
  if (end > start) return { start, end };
  const word = text.slice(0, start).trimEnd();
  let from = word.length;
  while (from > 0 && /\S/.test(word[from - 1] ?? '')) from -= 1;
  return { start: from, end: word.length };
}

/**
 * A message can hold what was typed, or a name of the file: without what is no sign on the
 * page, and without what turns the direction of the text around.
 */
const printable = (text: string) =>
  text.replace(/[\p{Cc}\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu, '\ufffd');
