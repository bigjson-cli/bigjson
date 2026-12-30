// The filter as code, in the popup: a field of several lines with its colours, the place of
// an error and the list of completions. What a text means, only the server knows. What is
// wrong stands in the foot of the popup.
import { CompletionList, replaceText } from './completion.ts';
import { h } from './doors.ts';
import type { PopupHost, PopupPart } from './filterpopup.ts';
import type { AnalyzeAnswer, TextRange } from './protocol/index.ts';
import { data } from './text.ts';
import * as filterBar from './texts/filter_bar.ts';
import * as filterPopup from './texts/filter_popup.ts';

/** A longer text is not coloured: a copy of it in spans, on each key, would stop the page. */
const COLOURED_LENGTH = 20_000;
/** Between a line and the list below or above it. */
const GAP = 5;
/** To the edge of the window. */
const MARGIN = 8;
/** The column of the badges, which hangs out to the left of the text. */
const BADGES = 40;

export function codeField({ draft }: PopupHost): PopupPart {
  const area = h('textarea.code-area', {
    ...{ placeholder: filterBar.placeholder, 'aria-label': filterPopup.asCode, spellcheck: false },
    ...{ autocomplete: 'off', autocapitalize: 'off', 'aria-multiline': 'true' },
  });
  // As a property it is true or false, and any text counts as true.
  area.setAttribute('autocorrect', 'off');
  const copy = h('pre.code-copy', { 'aria-hidden': 'true' });
  const box = h('div.code-lines', {}, copy, area);
  const host = h('div.code', {}, box);
  const listeners = new AbortController();
  const { signal } = listeners;

  /** The text of the draft that was looked at last. Its line ends can be others than those of the field. */
  let seen: string | null = null;
  /** What the field held when the draft and it were last the same. */
  let same = '';
  /** What the copy shows. */
  let painted: { text: string; answer: AnalyzeAnswer | null } | null = null;
  /** The newest question. */
  let asked: symbol | null = null;
  let isListWanted = false;
  /** Where the text begins that a completion replaces. */
  let listedAt = 0;

  const completion = new CompletionList(
    area,
    {
      want() {
        isListWanted = true;
        // Otherwise it was typed just now, and `input` asks.
        if (area.value === same) void ask();
      },
      drop() {
        isListWanted = false;
      },
    },
    { id: 'filter-completion', host },
  );

  const isPlain = () => area.value.length > COLOURED_LENGTH;
  const answerNow = () => (area.value === draft.text ? draft.answer : null);

  /** Gives the draft what stands in the field, and shows what may come at the caret. */
  async function ask(): Promise<void> {
    const mine = Symbol('code');
    asked = mine;
    const text = area.value;
    same = text;
    const cursor = area.selectionStart;
    const before = draft.answer;
    seen = text; // before the draft tells that it has changed
    const asking = draft.setText(text, cursor);
    paint();
    await asking;
    if (asked !== mine || signal.aborted) return;
    paint();
    const answer = answerNow();
    // Without a new answer, what is known is about another caret.
    if (!answer || answer === before || isPlain()) {
      completion.close();
      return;
    }
    if (!isListWanted) return;
    listedAt = answer.completions[0]?.from ?? cursor;
    completion.show(text, cursor, answer.completions);
    placeList();
  }

  // -------------------------------------------------------------- painting

  /** The field's own text is transparent; this coloured copy lies behind it. */
  function paint(): void {
    const text = area.value;
    const answer = answerNow();
    if (painted?.text === text && painted.answer === answer) return;
    painted = { text, answer };
    area.classList.toggle('plain', isPlain());
    if (isPlain()) {
      copy.replaceChildren();
      return;
    }
    const marked = answer?.error && visibleSpan(text, answer.error);
    const parts: HTMLElement[] = [];
    const add = (from: number, to: number, type: string) => {
      if (from >= to) return;
      const span = h('span', {}, data(text.slice(from, to)));
      span.className = type;
      if (marked && from >= marked.start && from < marked.end) span.classList.add('wrong');
      parts.push(span);
    };
    let done = 0;
    /** What is wrong can be a part of a token. */
    const addUpTo = (to: number, type: string) => {
      for (const edge of marked ? [marked.start, marked.end] : []) {
        if (edge <= done || edge >= to) continue;
        add(done, edge, type);
        done = edge;
      }
      add(done, to, type);
      done = Math.max(done, to);
    };
    for (const { start, end, type } of answer?.tokens ?? []) {
      addUpTo(start, '');
      addUpTo(end, `t-${type}`);
    }
    addUpTo(text.length, '');
    copy.replaceChildren(...parts);
  }

  /** `completion.ts` looks for the line in a field that does not wrap. This one does, and so does its copy. */
  function placeList(): void {
    if (!completion.isOpen) return;
    const list = host.querySelector<HTMLElement>('.completion');
    const at = list && rectAt(copy, listedAt);
    if (!at) return;
    const room = window.innerWidth - list.offsetWidth - MARGIN;
    const below = at.bottom + GAP;
    const above = at.top - GAP - list.offsetHeight;
    const isBelow = below + list.offsetHeight <= window.innerHeight - MARGIN;
    list.style.left = `${Math.max(MARGIN, Math.min(at.left - BADGES, room))}px`;
    list.style.top = `${isBelow || above < MARGIN ? below : above}px`;
  }

  // -------------------------------------------------------------- the field

  /** Another text stands in the draft: a step back, a filter of a list, or the layout. */
  function take(text: string): void {
    completion.close(); // it is for who types
    asked = null;
    const { value, selectionStart } = area;
    if (text === value) return;
    area.value = text;
    same = area.value;
    // Some browsers give the focus to a field whose caret is moved.
    if (document.activeElement !== area) return;
    const at = caretAfter(value, selectionStart, area.value);
    area.setSelectionRange(at, at);
  }

  function newLine(): void {
    const { value, selectionStart, selectionEnd } = area;
    const line = value.slice(value.lastIndexOf('\n', selectionStart - 1) + 1, selectionStart);
    const indentation = /^[ \t]*/.exec(line)?.[0] ?? '';
    const deeper = line.trimEnd().endsWith('(') ? '  ' : '';
    replaceText(area, selectionStart, selectionEnd, `\n${indentation}${deeper}`);
    completion.close(); // the next `Enter` is a line again
  }

  area.addEventListener('input', () => void ask(), { signal });
  // Behind the list, which takes the `Enter` that accepts.
  area.addEventListener(
    'keydown',
    (event) => {
      const { key, ctrlKey, metaKey, altKey, isComposing } = event;
      if (key !== 'Enter' || ctrlKey || metaKey || altKey || isComposing) return;
      event.preventDefault();
      newLine();
    },
    { signal },
  );
  document.addEventListener('scroll', placeList, { capture: true, passive: true, signal });

  function changed(): void {
    if (draft.text !== seen) {
      seen = draft.text;
      take(seen);
    }
    paint();
  }
  changed();

  return {
    host,
    changed,
    focus() {
      area.focus({ preventScroll: true });
      area.setSelectionRange(area.value.length, area.value.length);
    },
    close() {
      listeners.abort();
      completion.remove();
    },
  };
}

/** An error at the very end has no characters of its own: the word before it is underlined. */
function visibleSpan(text: string, { start, end }: TextRange): TextRange {
  if (end > start) return { start, end };
  const word = text.slice(0, start).trimEnd();
  return { start: word.search(/\S+$/), end: word.length };
}

/** Where the caret goes in another text: behind the same letter when only white space has moved, else behind what is new. */
function caretAfter(before: string, caret: number, after: string): number {
  const isBlank = (letter: string | undefined) => letter !== undefined && /\s/.test(letter);
  if (before.replace(/\s+/g, '') === after.replace(/\s+/g, '')) {
    let left = before.slice(0, caret).replace(/\s+/g, '').length;
    let at = 0;
    while (left > 0) {
      if (!isBlank(after[at])) left -= 1;
      at += 1;
    }
    return at;
  }
  let same = 0; // letters at the end of both
  const most = Math.min(before.length, after.length);
  while (same < most && before.at(-1 - same) === after.at(-1 - same)) same += 1;
  return after.length - same;
}

/** The place of a letter on the screen. A sign without a width is put there, and taken away again. */
function rectAt(copy: HTMLElement, offset: number): DOMRect | null {
  const texts = document.createTreeWalker(copy, NodeFilter.SHOW_TEXT);
  const mark = h('span', {}, data('\u200b')); // not a text: a sign without a width
  let left = offset;
  for (let node = texts.nextNode() as Text | null; node; node = texts.nextNode() as Text | null) {
    if (left <= node.data.length) {
      const range = document.createRange();
      range.setStart(node, left);
      range.insertNode(mark);
      break;
    }
    left -= node.data.length;
  }
  if (!mark.isConnected) {
    if (copy.textContent) return null;
    copy.append(mark);
  }
  const { parentElement } = mark;
  const rect = mark.getBoundingClientRect();
  mark.remove();
  parentElement?.normalize();
  return rect;
}
