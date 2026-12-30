// @vitest-environment happy-dom
// The filter as code: colours, the place of an error, the list of completions, new lines, and
// a text that somebody else has changed. The answers come by hand, in the order of the test.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { codeField } from '../src/codefield.ts';
import { FilterDraft } from '../src/filterdraft.ts';
import type { PopupHost, PopupPart } from '../src/filterpopup.ts';
import type { AnalyzeAnswer, Completion, Token, TokenKind } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';

interface Asked {
  text: string;
  cursor: number;
  answer(answer: Partial<AnalyzeAnswer> | null): void;
}

/** Types as a browser does. Without the command the caret of happy-dom would go to the end of the text. */
function insertText(_command: string, _ui: boolean, text = ''): boolean {
  const area = document.activeElement as HTMLTextAreaElement;
  const { value, selectionStart: from, selectionEnd: to } = area;
  area.value = value.slice(0, from) + text + value.slice(to);
  area.setSelectionRange(from + text.length, from + text.length);
  area.dispatchEvent(new InputEvent('input', { bubbles: true }));
  return true;
}

const parts: PopupPart[] = [];
beforeEach(() => {
  Object.defineProperty(document, 'execCommand', { configurable: true, value: insertText });
});
afterEach(() => {
  Reflect.deleteProperty(document, 'execCommand');
  for (const part of parts.splice(0)) part.close();
  document.body.replaceChildren();
});

const HTML = '<img src=x onerror=alert(1)>';

async function open(text = '') {
  const asked: Asked[] = [];
  let part: PopupPart | null = null;
  const draft = new FilterDraft({
    analyze: (text, cursor) =>
      new Promise((resolve) => {
        const answer: Asked['answer'] = (some) =>
          resolve(some && { tokens: [], error: null, completions: [], ...some });
        asked.push({ text, cursor, answer });
      }),
    changed: () => part?.changed(),
  });
  const started = draft.start(text);
  asked.shift()?.answer({ tokens: tokensOf(text) });
  await started;
  part = codeField({ draft } as unknown as PopupHost);
  parts.push(part);
  document.body.append(part.host);
  const area = part.host.querySelector('textarea') as HTMLTextAreaElement;
  const copy = part.host.querySelector('[aria-hidden="true"]') as HTMLElement;
  const list = part.host.querySelector('[role="listbox"]') as HTMLElement;
  return {
    ...{ part, draft, asked, area, copy, list },
    isListed: () => area.getAttribute('aria-expanded') === 'true',
    pieces: () => [...copy.children].map((span) => [span.textContent, span.className]),
    wrong: () => [...copy.querySelectorAll('.wrong')].map((span) => span.textContent).join(''),
    request: async (count: number): Promise<Asked> => {
      await until(() => asked.length >= count, `request ${count}`);
      return asked[count - 1] as Asked;
    },
    /** Types a text as a user does: all of it at once, the caret at its end or at `|`. */
    type: (value: string) => {
      const at = value.indexOf('|');
      const typed = value.replace('|', '');
      const caret = at < 0 ? typed.length : at;
      area.focus();
      area.value = typed;
      area.setSelectionRange(caret, caret);
      area.dispatchEvent(new InputEvent('input', { bubbles: true }));
    },
    /** Whether the field took the key for itself. */
    key: (name: string, more: KeyboardEventInit = {}) => {
      const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...more });
      area.dispatchEvent(event);
      return event.defaultPrevented;
    },
    /** The text with its caret. */
    shown: () => `${area.value.slice(0, area.selectionStart)}|${area.value.slice(area.selectionEnd)}`,
  };
}

/** Good enough for the layout: words, brackets, `and` and `or`. */
function tokensOf(text: string): Token[] {
  return [...text.matchAll(/"[^"]*"|[()]|[^\s()]+/g)].map(({ 0: word, index: start }) => {
    let type: TokenKind = 'field';
    if (word === 'and' || word === 'or') type = 'keyword';
    if (word === '(' || word === ')') type = 'punct';
    return { start, end: start + word.length, type };
  });
}

const field = (label: string, from: number, to: number): Completion => ({
  ...{ label, insert: `${label} `, kind: 'field', detail: '', from, to },
});

it('it is coloured when the answer is there', async () => {
  const { type, pieces, request, copy } = await open();
  type('a == 1');
  expect(pieces()).toEqual([['a == 1', '']]);
  (await request(1)).answer({
    tokens: [
      { start: 0, end: 1, type: 'field' },
      { start: 2, end: 4, type: 'op' },
      { start: 5, end: 6, type: 'number' },
    ],
  });
  await until(() => pieces().length > 1, 'the colours');
  expect(pieces()).toEqual([
    ['a', 't-field'],
    [' ', ''],
    ['==', 't-op'],
    [' ', ''],
    ['1', 't-number'],
  ]);
  expect(copy.textContent).toBe('a == 1');
});

it('an older answer paints nothing', async () => {
  const { type, pieces, request } = await open();
  type('old');
  type('newer');
  (await request(2)).answer({ tokens: [{ start: 0, end: 5, type: 'number' }] });
  await until(() => pieces()[0]?.[1] === 't-number', 'the colours');
  (await request(1)).answer({ tokens: [{ start: 0, end: 3, type: 'string' }] });
  await settle();
  expect(pieces()).toEqual([['newer', 't-number']]);
});

it('what is wrong is underlined', async () => {
  const { type, wrong, request, copy } = await open();
  const error = (start: number, end: number) => ({ message: 'Wrong', start, end });
  type('a = "x" b');
  // A part of a token, and what lies between two.
  (await request(1)).answer({ tokens: [{ start: 4, end: 7, type: 'string' }], error: error(5, 8) });
  await until(() => wrong() !== '', 'the underline');
  expect(wrong()).toBe('x" ');
  expect(copy.textContent).toBe('a = "x" b');
  // At the very end: the word before it.
  type('a == 1\nand level ==  ');
  expect(wrong()).toBe('');
  (await request(2)).answer({ error: error(19, 19) });
  await until(() => wrong() !== '', 'the underline');
  expect(wrong()).toBe('==');
});

it('the list offers what may come, and only for the newest caret', async () => {
  const { type, key, request, isListed, list, area, draft } = await open();
  type('le');
  type('lev');
  (await request(1)).answer({ completions: [field('length', 0, 2)] });
  await settle();
  expect(isListed()).toBe(false);
  (await request(2)).answer({ completions: [field('level', 0, 3)] });
  await until(isListed, 'the list');
  expect(list.textContent).toContain('level');
  expect(key('Enter')).toBe(true);
  expect(area.value).toBe('level ');
  expect(draft.text).toBe('level ');
});

it('a caret that moves asks again, and is no step', async () => {
  const { area, draft, asked, request, isListed } = await open('level == 1');
  area.focus();
  area.setSelectionRange(3, 3);
  area.click();
  const { text, cursor, answer } = await request(1);
  expect([text, cursor]).toEqual(['level == 1', 3]);
  answer({ completions: [field('level', 0, 5)] });
  await until(isListed, 'the list');
  void draft.undo();
  expect(draft.text).toBe('level == 1');
  expect(asked).toHaveLength(1);
});

it('a lost answer closes the list', async () => {
  const { type, request, isListed, key, area } = await open();
  type('le');
  (await request(1)).answer({ completions: [field('level', 0, 2)] });
  await until(isListed, 'the list');
  type('lev');
  (await request(2)).answer(null);
  await until(() => !isListed(), 'the list to go');
  // What is known of the text is about the caret of before.
  type('leve');
  (await request(3)).answer({ completions: [field('level', 0, 4)] });
  await until(isListed, 'the list');
  key('Escape');
  area.click();
  (await request(4)).answer(null);
  await settle();
  expect(isListed()).toBe(false);
});

it('Ctrl Space opens the list, also in an empty field', async () => {
  const { area, key, request, isListed } = await open();
  area.focus();
  expect(key(' ', { ctrlKey: true })).toBe(true);
  (await request(1)).answer({ completions: [field('level', 0, 0)] });
  await until(isListed, 'the list');
});

it('enter keeps the indentation', async () => {
  const { area, key, shown, type, draft } = await open();
  const enter = (before: string) => {
    type(before);
    expect(key('Enter')).toBe(true);
    expect(draft.text).toBe(area.value);
    return shown();
  };
  expect(enter('|')).toBe('\n|');
  expect(enter('a == 1|')).toBe('a == 1\n|');
  expect(enter('|a == 1')).toBe('\n|a == 1');
  expect(enter('and (|')).toBe('and (\n  |');
  expect(enter('and (\n  a == 1|\n)')).toBe('and (\n  a == 1\n  |\n)');
  expect(enter('and (\n  b == 1 or (  |\n)')).toBe('and (\n  b == 1 or (  \n    |\n)');
  // Within the blanks at the start of a line it goes no deeper than the caret stood.
  expect(enter('(\n |  a')).toBe('(\n \n |  a');
  // Over a selection.
  type('(\n  a == 1 and b == 2');
  area.setSelectionRange(10, 21);
  key('Enter');
  expect(shown()).toBe('(\n  a == 1\n  |');
  // Those with another key are not for the field.
  expect(key('Enter', { ctrlKey: true })).toBe(false);
  expect(key('Enter', { metaKey: true })).toBe(false);
  expect(key('Enter', { isComposing: true })).toBe(false);
});

it('a new line opens no list, or the next Enter would accept', async () => {
  const { key, type, request, isListed, shown } = await open();
  type('a == 1');
  (await request(1)).answer({});
  key('Enter');
  (await request(2)).answer({ completions: [field('and', 7, 7)] });
  await settle();
  expect(isListed()).toBe(false);
  key('Enter');
  expect(shown()).toBe('a == 1\n\n|');
});

it('a new line is typed as the browser types', async () => {
  const { type, key } = await open();
  const calls: unknown[][] = [];
  Object.defineProperty(document, 'execCommand', {
    configurable: true,
    value: (...call: unknown[]) => calls.push(call) > 0,
  });
  type('(');
  key('Enter');
  expect(calls).toEqual([['insertText', false, '\n  ']]);
});

it('a step back and a layout keep the caret at its place', async () => {
  const { area, draft, type, shown, request } = await open('a == 1 and b == 2');
  area.focus();
  area.setSelectionRange(12, 12);
  void draft.layOut();
  await until(() => area.value.includes('\n'), 'the layout');
  expect(shown()).toBe('a == 1\nand b| == 2');
  (await request(1)).answer({ tokens: tokensOf(area.value) });
  await settle();
  type('a == 1\nand bcd| == 2');
  void draft.undo();
  expect(shown()).toBe('a == 1\nand b| == 2');
  void draft.undo(true);
  expect(shown()).toBe('a == 1\nand bcd| == 2');
});

it('a text of the draft closes the list', async () => {
  const { draft, type, request, isListed, area } = await open();
  type('le');
  (await request(1)).answer({ completions: [field('level', 0, 2)] });
  await until(isListed, 'the list');
  void draft.undo();
  expect(isListed()).toBe(false);
  expect(area.value).toBe('');
  // An answer to what was typed before it comes too late.
  type('le');
  void draft.undo();
  (await request(3)).answer({ completions: [field('level', 0, 2)] });
  await settle();
  expect(isListed()).toBe(false);
});

it('the focus is not taken by a change', async () => {
  const { draft, area } = await open('a == 1 and b == 2');
  // Safari gives it to a field whose caret is moved.
  const move = vi.spyOn(area, 'setSelectionRange');
  void draft.layOut();
  await until(() => area.value.includes('\n'), 'the layout');
  expect(document.activeElement).not.toBe(area);
  expect(move).not.toHaveBeenCalled();
});

it('line ends of Windows are no edit', async () => {
  const { area, draft, part } = await open('a == 1\r\nand b == 2');
  part.changed();
  expect(draft.text).toBe('a == 1\r\nand b == 2');
  // The browser gives them as one sign.
  if (!area.value.includes('\r')) expect(area.value).toBe('a == 1\nand b == 2');
});

it('a very long text is left plain', async () => {
  const { type, area, copy, request, isListed } = await open();
  type('a'.repeat(20_001));
  expect(area.classList.contains('plain')).toBe(true);
  expect(copy.childNodes).toHaveLength(0);
  (await request(1)).answer({ completions: [field('level', 0, 2)] });
  await settle();
  expect(isListed()).toBe(false);
  type('a'.repeat(20_000));
  expect(area.classList.contains('plain')).toBe(false);
  expect(copy.textContent).toHaveLength(20_000);
});

it('names are text', async () => {
  const { type, request, isListed, list } = await open();
  type(HTML);
  (await request(1)).answer({
    tokens: [{ start: 0, end: HTML.length, type: 'error' }],
    completions: [field(HTML, 0, 2)],
  });
  await until(isListed, 'the list');
  expect(list.querySelector('.text')?.textContent).toBe(HTML);
  expect(document.querySelector('img')).toBeNull();
});

it('the list is placed by the copy, which wraps as the field does', async () => {
  const { type, request, isListed, list, copy } = await open();
  const seen: string[] = [];
  const own = HTMLElement.prototype.getBoundingClientRect;
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    if (this.textContent !== '\u200b') return own.call(this);
    seen.push(copy.textContent ?? '');
    return { left: 300, top: 100, bottom: 121 } as DOMRect;
  };
  type('a == 1 and le');
  (await request(1)).answer({ completions: [field('level', 11, 13)] });
  await until(isListed, 'the list');
  HTMLElement.prototype.getBoundingClientRect = own;
  expect(seen).toEqual(['a == 1 and \u200ble']);
  expect([list.style.left, list.style.top]).toEqual(['260px', '126px']);
  expect(copy.textContent).toBe('a == 1 and le');
});

it('nothing is left when it is closed', async () => {
  const { part, type, area, asked, request, isListed } = await open();
  type('le');
  part.close();
  (await request(1)).answer({ completions: [field('level', 0, 2)] });
  await settle();
  expect(isListed()).toBe(false);
  area.dispatchEvent(new InputEvent('input', { bubbles: true }));
  expect(asked).toHaveLength(1);
  expect(document.getElementById('filter-completion')).toBeNull();
});
