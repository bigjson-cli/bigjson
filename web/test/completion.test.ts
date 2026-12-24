// @vitest-environment happy-dom
// The completion list under the filter input. What is offered, and in which
// order, is the server's: here the demo's.
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import { until } from './backend.ts';
import { settle } from './connect.ts';
import { closePages, openPage, press } from './panels-page.ts';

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
  const { session } = await openOn('lev');
  const setFilter = vi.spyOn(session, 'setFilter');
  expect(keydown('Tab')).toBe(true);
  expect(input().value).toBe('level ');
  expect(session.place?.draft).toBe('level ');
  // The operators of the field come next.
  await until(() => isOpen() && label(rows()[0] as HTMLElement) === '==', 'the operators');
  expect(keydown('Enter')).toBe(true);
  expect(input().value).toBe('level == ');
  expect(setFilter).not.toHaveBeenCalled();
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
  const { backend, session } = await openOn('lev');
  backend.reply = ({ op }) => (op === 'analyze' ? 'hold' : undefined);
  const setFilter = vi.spyOn(session, 'setFilter');
  type('level');
  expect(keydown('Tab')).toBe(false);
  expect(input().value).toBe('level');
  press('Enter', input());
  expect(setFilter).toHaveBeenCalledExactlyOnceWith('level');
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
