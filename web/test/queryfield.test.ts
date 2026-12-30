// @vitest-environment happy-dom
// The query field of the export: colours, errors, completions and pasted texts. The answers
// come by hand, in the order that a test wants.
import { afterEach, expect, it, vi } from 'vitest';
import { h } from '../src/dom.ts';
import { openDialog, resetLayers } from '../src/layers.ts';
import type { ExportFormat, QueryAnalyzeAnswer, Token, TokenKind } from '../src/protocol/index.ts';
import { lineAndColumn, type QueryField, queryField } from '../src/queryfield.ts';
import { data } from '../src/text.ts';
import * as filterBar from '../src/texts/filter_bar.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';

interface Asked {
  text: string;
  cursor: number;
  format: ExportFormat;
  answer(answer: Partial<QueryAnalyzeAnswer> | null): void;
}

const fields: QueryField[] = [];
afterEach(() => {
  for (const field of fields.splice(0)) field.close();
  resetLayers();
  document.body.replaceChildren();
  Reflect.deleteProperty(document, 'execCommand');
  vi.useRealTimers();
});

const HTML = '<img src=x onerror=alert(1)>';

function open(text = '', format: ExportFormat = 'jsonl') {
  const asked: Asked[] = [];
  const changed = vi.fn();
  const field = queryField({
    ...{ text, format, changed },
    analyze: (text, cursor, format) =>
      new Promise((resolve) => {
        const answer: Asked['answer'] = (some) =>
          resolve(some && { tokens: [], error: null, completions: [], whole: false, ...some });
        asked.push({ text, cursor, format, answer });
      }),
  });
  fields.push(field);
  document.body.append(field.el);
  const one = <E extends HTMLElement>(selector: string) => field.el.querySelector(selector) as E;
  const area = one<HTMLTextAreaElement>('textarea');
  const copy = one('[aria-hidden="true"]');
  const line = one('[role="alert"]');
  return {
    ...{ field, asked, changed, area, copy },
    list: () => one('[role="listbox"]'),
    isListed: () => area.hasAttribute('aria-activedescendant'),
    message: () => (line.hidden ? '' : line.textContent),
    pieces: () => [...copy.children].map((span) => [span.textContent, span.className]),
    wrong: () => [...copy.querySelectorAll('.wrong')].map((span) => span.textContent).join(''),
    /** The request with this number, from 1, when it is there. */
    request: async (count: number): Promise<Asked> => {
      await until(() => asked.length >= count, `request ${count}`);
      return asked[count - 1] as Asked;
    },
    /** Types a text as a user does: all of it at once, the caret at its end. */
    type: (value: string) => {
      area.focus();
      area.value = value;
      area.setSelectionRange(value.length, value.length);
      area.dispatchEvent(new InputEvent('input', { bubbles: true }));
    },
    /** Whether the field took the key for itself. */
    key: (name: string, more: KeyboardEventInit = {}) => {
      const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...more });
      area.dispatchEvent(event);
      return event.defaultPrevented;
    },
  };
}

/** Tokens from pairs of a text and its kind, one behind the other. */
function tokensOf(parts: [string, TokenKind | ''][]): Token[] {
  let at = 0;
  return parts.flatMap(([text, type]) => {
    const start = at;
    at += text.length;
    return type ? [{ start, end: at, type }] : [];
  });
}

it('the text is coloured by the answer', async () => {
  const parts: [string, TokenKind | ''][] = [
    ['$', 'meta'],
    ['.', 'dot'],
    ['map', 'func'],
    ['(', 'punct'],
    ['r', 'name'],
    [' ', ''],
    ['=>', 'op'],
    [' ', ''],
    ['// a name\n', 'comment'],
    ['  ', ''],
    ['`a\nb', 'string'],
    ['${', 'punct'],
    ['r', 'name'],
    ['.', 'dot'],
    ['x', 'field'],
    ['}', 'punct'],
    ['`', 'string'],
    [')', 'punct'],
  ];
  const text = parts.map(([part]) => part).join('');
  const { field, area, copy, pieces, request, changed } = open(text);
  expect(area.value).toBe(text);
  expect(pieces()).toEqual([[text, '']]);
  const first = await request(1);
  expect(first).toMatchObject({ text, format: 'jsonl' });
  first.answer({ tokens: tokensOf(parts) });
  await until(() => field.answer !== null, 'the answer');
  expect(pieces()).toEqual(parts.map(([part, type]) => [part, type && `t-${type}`]));
  expect(copy.textContent).toBe(area.value);
  expect(changed).toHaveBeenCalledOnce();
  // What it is for whoever does not see it: a `textarea` has a role of its own, and ARIA allows no
  // `combobox` with several lines, nor `aria-expanded` without one.
  expect(['role', 'aria-multiline', 'aria-expanded'].filter((name) => area.hasAttribute(name))).toEqual([]);
  expect(
    ['aria-haspopup', 'aria-autocomplete', 'aria-controls'].map((name) => area.getAttribute(name)),
  ).toEqual(['listbox', 'list', 'query-completion']);
  const label = field.el.querySelector('label') as HTMLLabelElement;
  expect([label.textContent, label.htmlFor]).toEqual([filterBar.queryLabel, area.id]);
  expect(area.placeholder).toBe(filterBar.queryPlaceholder);
});

it('an empty field asks only when it is told to', async () => {
  const { field, asked, area, key, type, request, isListed, list } = open();
  area.focus();
  await settle();
  type('$');
  await request(1);
  type('');
  key('ArrowDown');
  area.click();
  field.setFormat('csv');
  await settle();
  expect(asked).toHaveLength(1);
  expect(field.answer).toBeNull();

  expect(key(' ', { ctrlKey: true })).toBe(true);
  const told = await request(2);
  expect(told).toMatchObject({ text: '', cursor: 0, format: 'csv' });
  const offer = { label: 'Start from the fields', kind: 'query', detail: '', from: 0, to: 0 } as const;
  told.answer({ completions: [{ ...offer, insert: '$.map(r => ({\n  a: r.a\n}))' }] });
  await until(isListed, 'the list');
  expect(list().textContent).toContain('Start from the fields');
  key('Tab');
  expect(field.text).toBe('$.map(r => ({\n  a: r.a\n}))');
});

it('an older answer is dropped', async () => {
  const { field, area, type, key, request, pieces, list, isListed } = open();
  type('$.a');
  const older = await request(1);
  type('$.ab');
  const newer = await request(2);
  expect(field.answer).toBeNull();
  newer.answer({ columns: ['new'] });
  await until(() => field.answer !== null, 'the answer');
  older.answer({ columns: ['old'], tokens: [{ start: 0, end: 3, type: 'error' }] });
  await settle();
  expect(field.answer?.columns).toEqual(['new']);
  expect(pieces()).toEqual([['$.ab', '']]);
  // In the right order the older one is just as old.
  type('$.b');
  const third = await request(3);
  type('$.bc');
  expect(field.answer).toBeNull();
  third.answer({ columns: ['old'] });
  (await request(4)).answer({});
  await until(() => field.answer !== null, 'the answer');

  // The same text for two places of the caret: the offers of the older one come too late.
  const offer = { kind: 'field', detail: '', insert: 'x', from: 2, to: 2 } as const;
  key(' ', { ctrlKey: true });
  const before = await request(5);
  area.setSelectionRange(2, 2);
  key(' ', { ctrlKey: true });
  (await request(6)).answer({ completions: [{ ...offer, label: 'here' }] });
  await until(isListed, 'the list');
  area.setSelectionRange(before.cursor, before.cursor);
  before.answer({ completions: [{ ...offer, label: 'there' }] });
  await settle();
  expect(list().querySelector('.text')?.textContent).toBe('here');
});

it('an error has its line and column', async () => {
  const { field, area, type, request, message, wrong, asked } = open();
  type('$.map(r => ({\n  time: x,\n}))');
  const start = area.value.indexOf('x');
  (await request(1)).answer({ error: { start, end: start + 1, message: 'Unknown name "x"' } });
  await until(() => message() !== '', 'the message');
  expect(message()).toBe(filterBar.atLineColumn(9, 2, 'Unknown name "x"'));
  expect(wrong()).toBe('x');
  expect(field.el.querySelector('.invalid')).not.toBeNull();

  // At the end of the text: the underline is there at once, the message waits.
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  const answered = async (count: number, error: QueryAnalyzeAnswer['error']) => {
    for (let turn = 0; turn < 200 && asked.length < count; turn++) await vi.advanceTimersByTimeAsync(0);
    expect(asked).toHaveLength(count);
    asked[count - 1]?.answer({ error });
    await vi.advanceTimersByTimeAsync(0);
  };
  type('$.map(r => r.a');
  await answered(2, { start: 14, end: 14, message: 'Missing ")"' });
  expect(wrong()).toBe('r.a');
  await vi.advanceTimersByTimeAsync(799);
  expect(message()).toBe(filterBar.atLineColumn(9, 2, 'Unknown name "x"')); // the earlier one stays
  await vi.advanceTimersByTimeAsync(1);
  expect(message()).toBe(filterBar.atLineColumn(15, 1, 'Missing ")"'));

  // The comment behind it does not make it an error in the middle.
  type('$.map(r => r.bc // to do');
  await answered(3, { start: 15, end: 15, message: 'Missing ")"' });
  expect(wrong()).toBe('r.bc');
  await vi.advanceTimersByTimeAsync(400);
  expect(message()).toBe(filterBar.atLineColumn(15, 1, 'Missing ")"'));
  type('$.map(r =>');
  await answered(4, { start: 10, end: 10, message: 'Expected a value after "=>"' });
  await vi.advanceTimersByTimeAsync(0);
  expect(wrong()).toBe('=>');
  expect(message()).toBe(filterBar.atLineColumn(15, 1, 'Missing ")"'));
  area.blur();
  expect(message()).toBe(filterBar.atLineColumn(11, 1, 'Expected a value after "=>"'));

  // The protocol gives 0 to 0 to an error that is about no place.
  type('$.map(r => r.c)');
  await answered(5, { start: 0, end: 0, message: 'This query is too long' });
  expect(message()).toBe('This query is too long');
  expect(wrong()).toBe('');
  type('');
  expect(message()).toBe('');
  expect(field.el.querySelector('.invalid')).toBeNull();
});

it('a refusal of the server stays until the text changes', async () => {
  const text = '$.map(r => ({a: 1, a: 2}))';
  const { field, type, request, message, wrong, changed } = open(text, 'csv');
  field.focus();
  field.refuse('Two columns have the name "a"', { start: 2, end: 5 });
  expect(message()).toBe(filterBar.atLineColumn(3, 1, 'Two columns have the name "a"'));
  expect(wrong()).toBe('map');
  expect(changed).not.toHaveBeenCalled();
  (await request(1)).answer({});
  await until(() => field.answer !== null, 'the answer');
  expect(message()).toBe(filterBar.atLineColumn(3, 1, 'Two columns have the name "a"'));
  type(`${text} `);
  expect(message()).toBe('');
  expect(wrong()).toBe('');

  field.refuse('The server is busy.');
  expect(message()).toBe('The server is busy.');
  expect(wrong()).toBe('');
  type('');
  expect(message()).toBe('');
  // Also about an empty text, and at the end of one without waiting.
  field.refuse('These records have too many fields for this.');
  expect(message()).toBe('These records have too many fields for this.');
  type('$.map(');
  field.refuse('Missing ")"', { start: 6, end: 6 });
  expect(message()).toBe(filterBar.atLineColumn(7, 1, 'Missing ")"'));
  // It was about the format of then.
  field.setFormat('json');
  expect(message()).toBe('');
});

it('the format is asked for again', async () => {
  const { field, asked, request, changed } = open('$.map(r => r.a)');
  (await request(1)).answer({});
  await until(() => field.answer !== null, 'the answer');
  changed.mockClear();
  field.setFormat('csv');
  expect(field.answer).toBeNull();
  const second = await request(2);
  expect(second).toMatchObject({ text: '$.map(r => r.a)', format: 'csv' });
  second.answer({ columns: ['a'] });
  await until(() => field.answer !== null, 'the answer');
  expect(field.answer?.columns).toEqual(['a']);
  field.setFormat('csv');
  await settle();
  expect(asked).toHaveLength(2);
  expect(changed).toHaveBeenCalledTimes(2); // not known any more, and known again
});

it('a pasted text is one step for the browser', async () => {
  const { field, area, changed, asked, isListed } = open('$.a');
  const calls: unknown[][] = [];
  const tell = () => area.dispatchEvent(new InputEvent('input', { bubbles: true }));
  const insert = (command: string, _ui?: boolean, value = '') => {
    const { selectionStart, selectionEnd } = area;
    calls.push([command, value, selectionStart, selectionEnd]);
    area.setRangeText(value, selectionStart, selectionEnd, 'end');
    for (const _ of value.split('\n')) tell(); // some tell of each line
    return true;
  };
  Object.defineProperty(document, 'execCommand', { configurable: true, value: insert });
  const text = '$.map(r => ({\n  a: r.a\n}))';
  field.put(text);
  expect(calls).toEqual([['insertText', text, 0, 3]]);
  expect(changed).toHaveBeenCalledOnce();
  expect([field.text, document.activeElement]).toEqual([text, area]);
  await until(() => asked.length > 0, 'the request');
  expect(asked.at(-1)?.text).toBe(text);
  asked.at(-1)?.answer({
    completions: [{ label: 'a', kind: 'field', detail: '', insert: 'a', from: 0, to: 0 }],
  });
  await settle();
  expect(isListed()).toBe(false); // nobody has typed

  // A browser that refuses the command, and a text with the line ends of Windows.
  Reflect.deleteProperty(document, 'execCommand');
  changed.mockClear();
  field.put('$.b\r\n');
  expect(field.text).toBe('$.b\n');
  expect(changed).toHaveBeenCalledOnce();
  field.put('$.b\r\n');
  expect(changed).toHaveBeenCalledOnce();
  field.put('');
  expect(field.text).toBe('');
});

it('a very long text is left plain', async () => {
  const { field, asked, area, copy, type, key } = open();
  type('a'.repeat(20_001));
  key(' ', { ctrlKey: true });
  await settle();
  expect(asked).toHaveLength(0);
  expect(copy.childNodes).toHaveLength(0);
  expect(area.classList.contains('plain')).toBe(true);
  expect(field.answer).toBeNull();
  type('a'.repeat(20_000));
  expect(area.classList.contains('plain')).toBe(false);
  await until(() => asked.length === 1, 'the request');
});

it('names are text', async () => {
  const { field, area, request, message, list, isListed } = open();
  area.focus();
  field.put(HTML);
  area.click();
  const all = { label: HTML, kind: 'field', detail: HTML, insert: HTML, from: 0, to: 0 } as const;
  (await request(1)).answer({
    tokens: [{ start: 0, end: HTML.length, type: 'error' }],
    error: { start: 0, end: 4, message: `Unexpected "${HTML}"` },
    completions: [all],
  });
  await until(isListed, 'the list');
  expect(message()).toBe(filterBar.atLineColumn(1, 1, `Unexpected "${HTML}"`));
  expect(list().querySelector('.text')?.textContent).toBe(HTML);
  expect(document.querySelector('img')).toBeNull();
});

it('lines and columns', () => {
  // The examples of `a_place_has_a_line_and_a_column` in the core.
  const examples: [string, number, [number, number]][] = [
    ['', 0, [1, 1]],
    ['abc', 0, [1, 1]],
    ['abc', 2, [1, 3]],
    ['abc', 3, [1, 4]],
    ['a\nbc', 1, [1, 2]],
    ['a\nbc', 2, [2, 1]],
    ['a\nbc', 4, [2, 3]],
    ['a\n\nb', 2, [2, 1]],
    ['a\n\nb', 3, [3, 1]],
    ['a\n', 2, [2, 1]],
    ['a\r\nb', 1, [1, 2]],
    ['a\r\nb', 2, [1, 3]],
    ['a\r\nb', 3, [2, 1]],
    ['a\rb', 2, [1, 3]],
    ['😀b', 2, [1, 3]],
    ['é\n😀b', 4, [2, 3]],
    ['😀b', 1, [1, 2]],
    ['a\nb', 9, [2, 2]],
  ];
  for (const [text, at, [line, column]] of examples) {
    expect(lineAndColumn(text, at), `${JSON.stringify(text)} at ${at}`).toEqual({ line, column });
  }
});

it('it scrolls with its copy', () => {
  const lines = Array.from({ length: 30 }, (_, n) => `// ${'long '.repeat(n)}`);
  const { area, copy, type } = open(lines.join('\n'));
  area.scrollTop = 120;
  area.scrollLeft = 40;
  area.dispatchEvent(new Event('scroll'));
  expect(copy.style.transform).toBe('translate(-40px, -120px)');
  // A shorter text scrolls the field without telling of it at once.
  area.scrollTop = 10;
  area.scrollLeft = 0;
  type('$');
  expect(copy.style.transform).toBe('translate(0px, -10px)');
});

it('a long message is cut, and shows no control characters', () => {
  const { field, message } = open('$\n$');
  field.refuse(`Unexpected "\u0007\u001b[31m\u202e\n${'x'.repeat(256 * 1024)}"`, { start: 2, end: 3 });
  expect(message()?.length).toBeLessThan(340);
  const place = filterBar.atLineColumn(1, 2, '');
  expect(message()?.endsWith(place)).toBe(true);
  expect(message()?.slice(0, -place.length)).toMatch(/^Unexpected "\ufffd\ufffd\[31m\ufffd\ufffdx+…$/);
});

it('it grows with its text', () => {
  const { area, type } = open();
  const rows = (lines: number) => {
    type('\n'.repeat(lines - 1));
    return Number(area.rows); // happy-dom gives a text
  };
  expect([1, 6, 10, 14, 30, 1].map(rows)).toEqual([6, 6, 10, 14, 14, 6]);
});

it('an escape closes the list first', async () => {
  const { field, type, key, request, isListed, list } = open();
  const dialog = openDialog({ title: data('Export'), body: h('div', {}, field.el), actions: [] });
  type('$.');
  const map = { label: 'map(', kind: 'method', detail: '', insert: 'map(', from: 2, to: 2 } as const;
  (await request(1)).answer({ completions: [map] });
  await until(isListed, 'the list');
  expect(dialog.el.contains(list())).toBe(true); // beside it, it would lie under it
  expect(key('Escape')).toBe(true);
  expect([isListed(), dialog.el.isConnected]).toEqual([false, true]);
  key('Escape');
  expect(dialog.el.isConnected).toBe(false);
});

it('an answer that did not come is asked for again', async () => {
  const { field, asked, area, request } = open('$.map(r => r)');
  area.focus();
  (await request(1)).answer(null);
  await settle();
  expect(asked).toHaveLength(1); // not on and on
  area.blur();
  area.focus();
  (await request(2)).answer({});
  await until(() => field.answer !== null, 'the answer');
  area.blur();
  area.focus();
  await settle();
  expect(asked).toHaveLength(2);
});

it('it is taken away with its list', async () => {
  const { field, asked, area, type, key, request, changed, message, isListed, list } = open();
  const offer = { label: 'map(', kind: 'method', detail: '', insert: 'map(', from: 2, to: 2 } as const;
  type('$.');
  const first = await request(1);
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  first.answer({ completions: [offer], error: { start: 2, end: 2, message: 'Expected a step' } });
  for (let turn = 0; turn < 200 && !isListed(); turn++) await vi.advanceTimersByTimeAsync(0);
  expect(isListed()).toBe(true);
  type('$.m');
  for (let turn = 0; turn < 200 && asked.length < 2; turn++) await vi.advanceTimersByTimeAsync(0);
  (await request(2)).answer({ error: { start: 3, end: 3, message: 'Expected a step' } });
  await vi.advanceTimersByTimeAsync(0);
  type('$.ma');
  for (let turn = 0; turn < 200 && asked.length < 3; turn++) await vi.advanceTimersByTimeAsync(0);
  (await request(3)).answer({ error: { start: 4, end: 4, message: 'Expected a step' } });
  await vi.advanceTimersByTimeAsync(0);
  key('ArrowDown'); // one more request, while a message waits
  for (let turn = 0; turn < 200 && asked.length < 4; turn++) await vi.advanceTimersByTimeAsync(0);
  const late = await request(4);
  changed.mockClear();
  field.close();
  expect(list()).toBeNull();
  late.answer({ completions: [offer] });
  await vi.advanceTimersByTimeAsync(2_000);
  expect(message()).toBe('');
  area.dispatchEvent(new InputEvent('input', { bubbles: true }));
  await vi.advanceTimersByTimeAsync(2_000);
  expect(changed).not.toHaveBeenCalled();
  expect(asked).toHaveLength(4);
});

it('a field that is disabled shows no list', async () => {
  const { field, area, type, request, isListed } = open();
  type('$.');
  const offer = { label: 'map(', kind: 'method', detail: '', insert: 'map(', from: 2, to: 2 } as const;
  (await request(1)).answer({ completions: [offer] });
  await until(isListed, 'the list');
  field.setDisabled(true);
  expect([area.disabled, isListed()]).toEqual([true, false]);
  field.setDisabled(false);
  field.put('$.a');
  expect([area.disabled, field.text]).toEqual([false, '$.a']);
});

it('nothing corrects what is typed', () => {
  // Browsers know `autocorrect` as a property that is true or false, and happy-dom does not.
  Object.defineProperty(HTMLElement.prototype, 'autocorrect', {
    configurable: true,
    set(this: HTMLElement, isOn: unknown) {
      this.setAttribute('autocorrect', isOn ? 'on' : 'off');
    },
  });
  try {
    const { area } = open();
    expect(area.getAttribute('autocorrect')).toBe('off');
    expect(area.getAttribute('autocapitalize') ?? area.autocapitalize).toBe('off');
    expect(area.getAttribute('spellcheck')).toBe('false');
  } finally {
    Reflect.deleteProperty(HTMLElement.prototype, 'autocorrect');
  }
});

const MAP = { label: 'map(', kind: 'method', detail: '', insert: 'map(', from: 2, to: 2 } as const;

it('a list does not outlive its text', async () => {
  const { type, key, request, isListed } = open();
  type('$.');
  (await request(1)).answer({ completions: [MAP] });
  await until(isListed, 'the list');
  type('$.m');
  (await request(2)).answer(null);
  await until(() => !isListed(), 'the end of the list');

  type('$.');
  (await request(3)).answer({ completions: [MAP] });
  await until(isListed, 'the list');
  type('m'.repeat(20_001));
  expect(isListed()).toBe(false);
  expect(key('ArrowUp')).toBe(false);
});

it('a message goes with its text and its format when no answer comes', async () => {
  const { field, type, request, message } = open('$.a(', 'csv');
  const error = { start: 2, end: 3, message: 'A table needs a query' };
  (await request(1)).answer({ error });
  await until(() => message() !== '', 'the message');
  field.setFormat('jsonl');
  expect(message()).not.toBe(''); // until more is known
  (await request(2)).answer(null);
  await until(() => message() === '', 'the end of the message');

  type('$.b(');
  (await request(3)).answer({ error });
  await until(() => message() !== '', 'the message');
  type('$.bc(');
  expect(message()).not.toBe('');
  (await request(4)).answer(null);
  await until(() => message() === '', 'the end of the message');
});

it('a text that is put into a disabled field goes nowhere else', () => {
  const { field, area, changed } = open('$.a');
  const other = h('input', { value: data('name') });
  document.body.append(other);
  // As a browser does it: the command is for whatever has the focus.
  const insert = (_: string, _ui?: boolean, value = '') => {
    const focused = document.activeElement;
    if (!(focused instanceof HTMLInputElement || focused instanceof HTMLTextAreaElement)) return false;
    focused.value = value;
    focused.dispatchEvent(new InputEvent('input', { bubbles: true }));
    return true;
  };
  Object.defineProperty(document, 'execCommand', { configurable: true, value: insert });
  field.setDisabled(true);
  other.focus();
  area.focus = () => {}; // a browser gives no focus to a disabled field
  field.put('$.b');
  expect([other.value, field.text]).toEqual(['name', '$.b']);
  expect(changed).toHaveBeenCalledOnce();
});

it('an answer after the end changes nothing', async () => {
  const { field, request, changed, pieces } = open('$.a');
  const late = await request(1);
  field.close();
  late.answer({ tokens: [{ start: 0, end: 1, type: 'meta' }] });
  await settle();
  expect(changed).not.toHaveBeenCalled();
  expect(field.answer).toBeNull();
  expect(pieces()).toEqual([['$.a', '']]);
});

it('a field that is closed at once asks for nothing', async () => {
  const { field, asked } = open('$.a');
  field.close();
  await settle();
  expect(asked).toHaveLength(0);
});
