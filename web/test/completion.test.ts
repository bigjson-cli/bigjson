// @vitest-environment happy-dom
// The completion list under a field. What is offered, and in which
// order, is the server's: here the demo's.
import { afterEach, expect, it, vi } from 'vitest';
import { CompletionList } from '../src/completion.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import type { DemoOptions } from '../src/demo/server.ts';
import { $, h } from '../src/dom.ts';
import { data } from '../src/text.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages, openPage as openPanels, type Page } from './panels-page.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

const input = () => $('query') as HTMLInputElement;
const list = () => document.getElementById('completion') as HTMLElement;
const isOpen = () => input().getAttribute('aria-expanded') === 'true';
const rows = () => [...list().querySelectorAll<HTMLElement>('[role="option"]')];
const label = (row: HTMLElement) => row.querySelector('.text')?.textContent ?? '';
const selected = () => rows().findIndex((row) => row.getAttribute('aria-selected') === 'true');

function type(value: string): void {
  const field = input();
  field.focus();
  field.value = value;
  field.setSelectionRange(value.length, value.length);
  field.dispatchEvent(new InputEvent('input', { bubbles: true }));
}

const keydown = (key: string, more: KeyboardEventInit = {}) => {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...more });
  input().dispatchEvent(event);
  return event.defaultPrevented;
};

const opened = () => until(isOpen, 'the list');

/** The page with a field that has the list, wired as `codefield.ts` does it. */
async function openPage(options: DemoOptions): Promise<Page> {
  const page = await openPanels(options);
  const { session } = page;
  const field = h('input', { id: 'query' });
  document.querySelector('main')?.append(field);
  let isWanted = false;
  const ask = async () => {
    const text = field.value;
    const cursor = field.selectionStart ?? text.length;
    const answer = await session.analyze(text, cursor);
    if (answer && isWanted && field.value === text) made.show(text, cursor, answer.completions);
  };
  const made = new CompletionList(field, {
    want() {
      isWanted = true;
      void ask();
    },
    drop() {
      isWanted = false;
    },
  });
  session.on('place', () => made.close());
  return page;
}

async function openOn(value: string) {
  const page = await openPage({ samples: [events, orders] });
  type(value);
  await opened();
  return page;
}

it('opens while typing', async () => {
  const { session } = await openPage({ samples: [events] });
  expect(isOpen()).toBe(false);
  expect(input().getAttribute('role')).toBe('combobox');
  expect(input().getAttribute('aria-controls')).toBe('completion');
  type('lev');
  await opened();
  expect(list().getAttribute('role')).toBe('listbox');
  expect(list().hidden).toBe(false);
  expect(label(rows()[0] as HTMLElement)).toBe('level');
  expect(selected()).toBe(0);
  expect(input().getAttribute('aria-activedescendant')).toBe(rows()[0]?.id);
  expect(session.place?.filter).toBeNull();
  type('');
  await settle();
  expect(isOpen()).toBe(false);
  expect(list().hidden).toBe(true);
  expect(input().hasAttribute('aria-activedescendant')).toBe(false);
});

it('opens with arrow down on an empty input', async () => {
  await openPage({ samples: [events] });
  input().focus();
  expect(isOpen()).toBe(false);
  expect(keydown('ArrowDown')).toBe(true);
  await opened();
  expect(rows().length).toBeGreaterThan(3);
  keydown('Escape');
  expect(isOpen()).toBe(false);
  expect(keydown(' ', { ctrlKey: true })).toBe(true);
  await opened();
});

it('the arrows go round', async () => {
  await openOn('l');
  const count = rows().length;
  expect(count).toBeGreaterThan(1);
  expect(keydown('ArrowUp')).toBe(true);
  expect(selected()).toBe(count - 1);
  expect(input().getAttribute('aria-activedescendant')).toBe(rows()[count - 1]?.id);
  expect(keydown('ArrowDown')).toBe(true);
  expect(selected()).toBe(0);
});

it('tab and enter accept', async () => {
  await openOn('lev');
  expect(keydown('Tab')).toBe(true);
  expect(input().value).toBe('level ');
  // The operators of the field come next.
  await until(() => isOpen() && label(rows()[0] as HTMLElement) === '==', 'the operators');
  expect(keydown('Enter')).toBe(true);
  expect(input().value).toBe('level == ');
});

it('shift takes no key', async () => {
  await openOn('lev');
  expect(keydown('Tab', { shiftKey: true })).toBe(false);
  expect(keydown('ArrowDown', { shiftKey: true })).toBe(false);
  expect(selected()).toBe(0);
  expect(input().value).toBe('lev');
  expect(isOpen()).toBe(true);
});

it('a click keeps the focus', async () => {
  await openOn('lev');
  const row = rows()[0] as HTMLElement;
  // A press that is not prevented takes the focus to what was pressed.
  const down = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
  row.dispatchEvent(down);
  expect(down.defaultPrevented).toBe(true);
  row.click();
  expect(input().value).toBe('level ');
  expect(document.activeElement).toBe(input());
});

it('accepting is one step of undo', async () => {
  await openOn('lev');
  // happy-dom has no undo: the browser keeps one step for one `insertText`.
  const calls: [string, string, number | null, number | null][] = [];
  const insert = (command: string, _ui?: boolean, value = '') => {
    const { selectionStart, selectionEnd } = input();
    calls.push([command, value, selectionStart, selectionEnd]);
    input().setRangeText(value, selectionStart ?? 0, selectionEnd ?? 0, 'end');
    input().dispatchEvent(new InputEvent('input', { bubbles: true }));
    return true;
  };
  Object.defineProperty(document, 'execCommand', { configurable: true, value: insert });
  keydown('Tab');
  Reflect.deleteProperty(document, 'execCommand');
  expect(calls).toEqual([['insertText', 'level ', 0, 3]]);
  expect(input().value).toBe('level ');
});

it('a space after an accepted word is swallowed', async () => {
  await openOn('lev');
  keydown('Tab');
  const space = () => {
    const event = new InputEvent('beforeinput', { data: ' ', bubbles: true, cancelable: true });
    input().dispatchEvent(event);
    return event.defaultPrevented;
  };
  expect(space()).toBe(true);
  expect(space()).toBe(false);
});

it('closes when nothing fits', async () => {
  await openOn('lev');
  type('level == "error" zzzz');
  await until(() => !isOpen(), 'the closed list');
  expect(list().hidden).toBe(true);
});

it('closes on blur and when the container changes', async () => {
  const { session } = await openOn('lev');
  input().blur();
  expect(isOpen()).toBe(false);
  type('leve');
  await opened();
  session.activate(session.files[1] as NonNullable<typeof session.active>);
  expect(isOpen()).toBe(false);
});

it('an offer for an older text takes no key', async () => {
  const { backend } = await openOn('lev');
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  type('level');
  expect(keydown('Tab')).toBe(false);
  expect(input().value).toBe('level');
  // It is left to who has the field.
  expect(keydown('Enter')).toBe(false);
  expect(input().value).toBe('level');
});

it('a long label is cut, and accepted whole', async () => {
  const { backend } = await openPage({ samples: [events] });
  const long = `"${'v'.repeat(100_000)}"`;
  backend.reply = (request) =>
    request.op === 'analyze'
      ? {
          tokens: [],
          error: null,
          completions: [{ label: long, kind: 'value', detail: long, insert: long, from: 0, to: 1 }],
        }
      : undefined;
  type('v');
  await opened();
  expect((rows()[0]?.textContent ?? '').length).toBeLessThan(1_000);
  keydown('Enter');
  expect(input().value).toBe(long);
});

it('a key of the input method is left to it', async () => {
  await openOn('lev');
  expect(keydown('Enter', { isComposing: true })).toBe(false);
  expect(keydown('ArrowDown', { isComposing: true })).toBe(false);
  expect(input().value).toBe('lev');
  expect(isOpen()).toBe(true);
});

it('the list lies in the landmark of its field', async () => {
  await openOn('lev');
  expect(list().parentElement).toBe($('content'));
  // A field outside of each has it on the page, as before.
  const field = h('input');
  document.body.append(field);
  const other = new CompletionList(field, { want() {}, drop() {} }, { id: 'other' });
  expect(document.getElementById('other')?.parentElement).toBe(document.body);
  other.remove();
});

it('a closed list is no popover', async () => {
  await openPage({ samples: [events] });
  expect(document.querySelector('.popover')).toBeNull();
  type('lev');
  await opened();
  expect(document.querySelector('.popover')).toBe(list());
  keydown('Escape');
  expect(document.querySelector('.popover')).toBeNull();
  expect(list().hidden).toBe(true);
});

// ------------------------------------------------- a field of several lines

const LINES = '$\n  .map(r => r.a)\n  .fil';
const OFFER = {
  label: 'filter(',
  kind: 'method',
  detail: 'a step',
  insert: 'filter(',
  from: 22,
  to: 25,
} as const;

/** Lets go of the lists of the fields that a test has made. */
const fields: CompletionList[] = [];
afterEach(() => {
  for (const list of fields.splice(0)) list.remove();
});

/** A field at 100, 50 with lines of 20px, whose letters are all 8px wide. */
function fieldOf(value: string) {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    measureText: (text: string) => ({ width: text.length * 8 }),
  } as never);
  const area = h('textarea', { value: data(value) });
  Object.assign(area.style, { lineHeight: '20px', fontSize: '13px', padding: '6px 8px' });
  const rect = { left: 100, top: 50, bottom: 176, right: 500, width: 400, height: 126, x: 100, y: 50 };
  area.getBoundingClientRect = () => ({ ...rect, toJSON: () => rect });
  const host = h('div', {}, area);
  const around = h('div', {}, host);
  document.body.append(around);
  const heard: string[] = [];
  around.addEventListener('keydown', ({ key }) => heard.push(key));
  const source = { want: vi.fn(), drop: vi.fn() };
  const completion = new CompletionList(area, source, { id: 'of-the-field', host });
  fields.push(completion);
  const caret = (at: number) => {
    area.focus();
    area.setSelectionRange(at, at);
  };
  /** Whether the field took the key for itself. */
  const key = (name: string, more: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...more });
    area.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const list = () => document.getElementById('of-the-field') as HTMLElement;
  const offer = () => {
    caret(area.value.length);
    completion.show(area.value, area.value.length, [OFFER, { ...OFFER, label: 'find' }]);
  };
  return { area, host, completion, source, caret, key, list, offer, heard };
}

it('a list for a field of several lines', () => {
  const { area, host, completion, source, caret, key, list, offer, heard } = fieldOf(LINES);
  expect(list().parentElement).toBe(host);

  // Without a list each key does what it does in a field, but for `↓` on the last line.
  caret(LINES.indexOf('r.a'));
  for (const name of ['ArrowDown', 'ArrowUp', 'Enter', 'Tab', 'Escape']) expect(key(name), name).toBe(false);
  expect(source.want).not.toHaveBeenCalled();
  expect(heard).toEqual(['ArrowDown', 'ArrowUp', 'Enter', 'Tab', 'Escape']);
  caret(LINES.length);
  expect(key('ArrowDown')).toBe(true);
  expect(source.want).toHaveBeenCalledOnce();
  caret(3);
  expect(key(' ', { ctrlKey: true })).toBe(true);
  expect(source.want).toHaveBeenCalledTimes(2);

  // `↑` and `↓` go through the text, and any other way to another place asks again.
  for (const name of ['ArrowUp', 'ArrowDown', 'PageUp', 'Home']) {
    area.dispatchEvent(new KeyboardEvent('keyup', { key: name }));
  }
  expect(source.want).toHaveBeenCalledTimes(4);

  // On line 2, at the word that is replaced: 6px of padding and two lines, 8px and 7 letters.
  caret(LINES.indexOf('p(r'));
  const at = LINES.indexOf('p(r');
  completion.show(LINES, at, [{ ...OFFER, from: at, to: at }]);
  expect(completion.isOpen).toBe(true);
  expect(list().style.top).toBe(`${50 + 6 + 2 * 20 + 5}px`);
  expect(list().style.left).toBe(`${100 + 8 + 5 * 8 - 40}px`);

  // With it the keys are those of the list, and nothing around the field sees them.
  heard.length = 0;
  offer();
  expect(key('ArrowDown')).toBe(true);
  expect(key('Escape')).toBe(true);
  expect(completion.isOpen).toBe(false);
  expect(heard).toEqual([]);
  for (const name of ['Tab', 'Enter']) {
    area.value = LINES;
    offer();
    expect(key(name), name).toBe(true);
    expect(area.value).toBe(`${LINES.slice(0, -3)}filter(`);
  }
  // These two press a button of the dialog.
  for (const more of [{ ctrlKey: true }, { metaKey: true }]) {
    area.value = LINES;
    offer();
    expect(key('Enter', more)).toBe(false);
    expect(area.value).toBe(LINES);
    expect(completion.isOpen).toBe(false);
  }
  expect(heard).toEqual(['Enter', 'Enter']);

  // The empty text is asked for only by Ctrl+Space.
  source.want.mockClear();
  for (const blank of ['', ' \n ']) {
    area.value = blank;
    caret(blank.length);
    expect(key('ArrowDown')).toBe(false);
    area.click();
    area.dispatchEvent(new KeyboardEvent('keyup', { key: 'End' }));
    area.dispatchEvent(new InputEvent('input'));
  }
  expect(source.want).not.toHaveBeenCalled();
  expect(key(' ', { ctrlKey: true })).toBe(true);
  expect(source.want).toHaveBeenCalledOnce();
});

it('two lists do not meet', async () => {
  await openPage({ samples: [events] });
  const { area, list: own, offer } = fieldOf(LINES);
  type('lev');
  await opened();
  const ids = rows().map(({ id }) => id);
  offer();
  expect([input().getAttribute('aria-controls'), area.getAttribute('aria-controls')]).toEqual([
    'completion',
    'of-the-field',
  ]);
  expect(document.querySelectorAll('[role="listbox"]')).toHaveLength(2);
  const others = [...own().children].map(({ id }) => id);
  expect(others).toHaveLength(2);
  expect(new Set([...ids, ...others]).size).toBe(ids.length + 2);
  expect(others).toContain(area.getAttribute('aria-activedescendant'));
  // The focus is in the field now, so the other list has closed by itself.
  expect(isOpen()).toBe(false);
  expect(own().hidden).toBe(false);
});

it('the list stays beside the caret', () => {
  const { area, list, offer } = fieldOf(LINES);
  Object.defineProperty(list(), 'offsetHeight', { value: 100 });
  offer();
  const [top, left] = [50 + 6 + 3 * 20 + 5, 100 + 8 + 3 * 8 - 40];
  expect([list().style.top, list().style.left]).toEqual([`${top}px`, `${left}px`]);
  area.scrollTop = 30;
  area.scrollLeft = 10;
  area.dispatchEvent(new Event('scroll'));
  expect([list().style.top, list().style.left]).toEqual([`${top - 30}px`, `${left - 10}px`]);
  // A tab goes on to the next stop, eight letters apart.
  area.value = '\tab\t.x';
  area.scrollTop = 0;
  area.scrollLeft = 0;
  offer();
  expect(list().style.left).toBe(`${100 + 8 + 18 * 8 - 40}px`);

  // No room below the line: above it.
  area.value = LINES;
  vi.stubGlobal('innerHeight', 200);
  area.getBoundingClientRect = () => ({ left: 100, top: 100, bottom: 190 }) as DOMRect;
  offer();
  expect(list().style.top).toBe(`${100 + 6 + 2 * 20 - 5 - 100}px`);
});

it('a list that is taken away', () => {
  const { area, completion, source, key, list, offer } = fieldOf(LINES);
  offer();
  completion.remove();
  expect(list()).toBeNull();
  expect(completion.isOpen).toBe(false);
  source.drop.mockClear();
  expect(key('ArrowDown')).toBe(false);
  area.dispatchEvent(new InputEvent('input'));
  area.blur();
  expect(source.want).not.toHaveBeenCalled();
  expect(source.drop).not.toHaveBeenCalled();
});

it('a selection takes no completion', () => {
  const { area, completion, caret, key } = fieldOf('id\nid');
  caret(2);
  completion.show('id\nid', 2, [{ ...OFFER, from: 0, to: 2 }]);
  expect(completion.isOpen).toBe(true);
  area.setSelectionRange(2, 5); // Shift with an arrow
  expect(key('Enter')).toBe(false);
  expect(key('Tab')).toBe(false);
  (document.querySelector('#of-the-field .item') as HTMLElement).click();
  expect(area.value).toBe('id\nid');
  area.setSelectionRange(2, 2);
  expect(key('Enter')).toBe(true);
  expect(area.value).toBe('filter(\nid');
});
